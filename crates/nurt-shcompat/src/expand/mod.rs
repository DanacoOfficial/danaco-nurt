// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::expand
// Responsibility:   Expansion of words: braces, tilde, parameters, substitutions, splitting and globbing.
// Dependencies:     arith, ast, brace, flow, glob, pattern, state, vars
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Expansion of words: braces, tilde, parameters, substitutions, splitting and
//! globbing, in the order of POSIX section 2.6 and of the bash manual.

mod builder;
mod param;

use builder::{Builder, Field};

use crate::arith::{ArithEnv, evaluate};
use crate::ast::{ArrayElement, List, Word, WordPart};
use crate::brace::expand_braces;
use crate::dialect::Dialect;
use crate::flow::{Flow, Interrupt};
use crate::glob::{GlobOptions, expand as glob_expand};
use crate::state::{State, effective_uid};
use crate::vars::Value;

pub(crate) use param::quote_for_reuse;

/// What the expansion needs from the shell that runs it.
pub(crate) trait Host {
    /// Returns the state of the shell.
    fn state(&mut self) -> &mut State;

    /// Runs `list` in a subshell and returns its standard output without the
    /// trailing line breaks.
    fn command_substitution(&mut self, list: &List) -> Flow<String>;

    /// Starts `list` as a process substitution and returns the path that
    /// names its pipe.
    fn process_substitution(&mut self, output: bool, list: &List) -> Flow<String>;
}

/// Expands `word` to one string: no splitting and no pathname expansion. The
/// fields of `"$@"` are joined with a space.
pub(crate) fn expand_word(host: &mut dyn Host, word: &Word) -> Flow<String> {
    let fields = expand_to_fields(host, word, false)?;
    let texts: Vec<String> = fields.iter().map(Field::text).collect();
    Ok(texts.join(" "))
}

/// Expands `word` to a pattern: the text of quoted parts has its wildcards
/// quoted with a backslash.
pub(crate) fn expand_pattern(host: &mut dyn Host, word: &Word) -> Flow<String> {
    let fields = expand_to_fields(host, word, false)?;
    let texts: Vec<String> = fields.iter().map(Field::pattern).collect();
    Ok(texts.join(" "))
}

/// Expands `word` to the replacement of a pattern substitution: a quoted `&`
/// or backslash stays literal because it is escaped.
pub(crate) fn expand_replacement(host: &mut dyn Host, word: &Word) -> Flow<String> {
    let fields = expand_to_fields(host, word, false)?;
    let texts: Vec<String> = fields.iter().map(Field::replacement).collect();
    Ok(texts.join(" "))
}

/// Expands `word` to a regular expression: the text of quoted parts matches
/// itself.
pub(crate) fn expand_regex(host: &mut dyn Host, word: &Word) -> Flow<String> {
    let fields = expand_to_fields(host, word, false)?;
    let texts: Vec<String> = fields.iter().map(Field::regex).collect();
    Ok(texts.join(" "))
}

/// Expands the words of a command line: braces, tilde, parameters,
/// substitutions, word splitting and pathname expansion.
pub(crate) fn expand_words(host: &mut dyn Host, words: &[Word]) -> Flow<Vec<String>> {
    let mut result = Vec::new();
    for word in words {
        result.extend(expand_argument(host, word)?);
    }
    Ok(result)
}

/// Expands one word of a command line into zero or more words.
pub(crate) fn expand_argument(host: &mut dyn Host, word: &Word) -> Flow<Vec<String>> {
    let braces = host.state().options.braceexpand && host.state().dialect == Dialect::Bash;
    let variants = if braces {
        expand_braces(word)
    } else {
        vec![word.clone()]
    };
    let mut result = Vec::new();
    for variant in &variants {
        let fields = expand_to_fields(host, variant, true)?;
        glob_fields(host, fields, &mut result)?;
    }
    Ok(result)
}

/// Expands the word into the fields.
fn expand_to_fields(host: &mut dyn Host, word: &Word, split: bool) -> Flow<Vec<Field>> {
    let ifs = host.state().ifs();
    let mut builder = Builder::new(split, ifs);
    expand_parts(host, &word.parts, false, &mut builder)?;
    Ok(builder.finish())
}

/// Expands the parts of the word into the fields.
fn expand_parts(
    host: &mut dyn Host,
    parts: &[WordPart],
    quoted: bool,
    builder: &mut Builder,
) -> Flow<()> {
    for part in parts {
        match part {
            WordPart::Literal(text) => builder.push_text(text, quoted),
            WordPart::SingleQuoted(text) | WordPart::Escaped(text) | WordPart::AnsiC(text) => {
                builder.push_text(text, true);
            }
            WordPart::DoubleQuoted(inner) => {
                let before = builder.at_lists;
                expand_parts(host, inner, true, builder)?;
                if builder.at_lists == before {
                    builder.mark_exists();
                }
            }
            WordPart::Tilde(prefix) => match expand_tilde(host, prefix) {
                Some(home) => builder.push_text(&home, true),
                None => builder.push_text(&format!("~{prefix}"), false),
            },
            WordPart::Param(expansion) => param::expand_param(host, expansion, quoted, builder)?,
            WordPart::CommandSub(list) => {
                let text = host.command_substitution(list)?;
                builder.push_expansion(&text, quoted);
            }
            WordPart::Arith(expression) => {
                let text = expand_word(host, expression)?;
                let value = arithmetic(host, &text)?;
                builder.push_expansion(&value.to_string(), quoted);
            }
            WordPart::ProcessSub { output, list } => {
                let path = host.process_substitution(*output, list)?;
                builder.push_text(&path, true);
            }
            WordPart::ArrayLiteral {
                name,
                append,
                elements,
            } => {
                let pairs = expand_array_elements(host, elements)?;
                builder.push_text(&param::encode_array(name, *append, &pairs), true);
            }
            WordPart::BadSubstitution(text) => {
                let state = host.state();
                state.report(&format!("{text}: bad substitution"));
                state.abort_under_errexit = true;
                return Err(Interrupt::Discard(1));
            }
        }
    }
    Ok(())
}

/// Expands the elements of an array assignment into pairs of an optional key
/// and a value. An element without a key goes through word splitting and
/// pathname expansion and can give several values.
pub(crate) fn expand_array_elements(
    host: &mut dyn Host,
    elements: &[ArrayElement],
) -> Flow<Vec<(Option<String>, String)>> {
    let mut result = Vec::new();
    for element in elements {
        match &element.key {
            Some(key) => {
                let key = expand_word(host, key)?;
                let value = expand_word(host, &element.value)?;
                result.push((Some(key), value));
            }
            None => {
                for value in expand_argument(host, &element.value)? {
                    result.push((None, value));
                }
            }
        }
    }
    Ok(result)
}

/// Returns the field of the matching entry of the user database.
fn passwd_field(matches: impl Fn(&[&str]) -> bool) -> Option<String> {
    let passwd = std::fs::read_to_string("/etc/passwd").ok()?;
    passwd.lines().find_map(|line| {
        let fields: Vec<&str> = line.split(':').collect();
        let home = fields.get(5)?;
        matches(&fields).then(|| (*home).to_owned())
    })
}

/// Expands the tilde prefix to the home directory.
fn expand_tilde(host: &mut dyn Host, prefix: &str) -> Option<String> {
    let state = host.state();
    match prefix {
        "" => state.vars.get_scalar("HOME").or_else(|| {
            passwd_field(|fields| {
                fields
                    .get(2)
                    .is_some_and(|uid| *uid == effective_uid().to_string())
            })
        }),
        "+" => state.vars.get_scalar("PWD"),
        "-" => state.vars.get_scalar("OLDPWD"),
        user => passwd_field(|fields| fields.first().is_some_and(|name| *name == user)),
    }
}

/// Builds the glob options from the state of the shell.
fn glob_options(state: &State) -> GlobOptions {
    let ignore: Vec<String> = state
        .vars
        .get_scalar("GLOBIGNORE")
        .filter(|value| !value.is_empty())
        .map(|value| value.split(':').map(str::to_owned).collect())
        .unwrap_or_default();
    GlobOptions {
        dotglob: state.options.shopt("dotglob") || !ignore.is_empty(),
        nocase: state.options.shopt("nocaseglob"),
        extglob: state.options.shopt("extglob"),
        globstar: state.options.shopt("globstar"),
        ignore,
    }
}

/// Expands the fields with the glob patterns.
fn glob_fields(host: &mut dyn Host, fields: Vec<Field>, out: &mut Vec<String>) -> Flow<()> {
    let state = host.state();
    let options = glob_options(state);
    let noglob = state.options.noglob;
    let nullglob = state.options.shopt("nullglob");
    let failglob = state.options.shopt("failglob");
    for field in fields {
        let text = field.text();
        if noglob || !field.has_wildcard(options.extglob) {
            out.push(text);
            continue;
        }
        let matches = glob_expand(&field.pattern(), &options);
        if !matches.is_empty() {
            out.extend(matches);
        } else if failglob {
            state.report(&format!("no match: {text}"));
            return Err(Interrupt::Discard(1));
        } else if !nullglob {
            out.push(text);
        }
    }
    Ok(())
}

struct Arith<'a> {
    host: &'a mut dyn Host,
}

impl Arith<'_> {
    /// Evaluates the index of the array.
    fn index_of(&mut self, name: &str, text: &str) -> Result<i64, String> {
        let index = evaluate(
            &mut Arith {
                host: &mut *self.host,
            },
            text,
        )?;
        if index >= 0 {
            return Ok(index);
        }
        match self.host.state().vars.max_index(name) {
            Some(max) if max + 1 + index >= 0 => Ok(max + 1 + index),
            _ => Err(format!("{name}[{text}]: bad array subscript")),
        }
    }

    /// Returns whether the variable is an associative array.
    fn is_assoc(&mut self, name: &str) -> bool {
        matches!(
            self.host
                .state()
                .vars
                .get(name)
                .and_then(|v| v.value.as_ref()),
            Some(Value::Assoc(_))
        )
    }
}

impl ArithEnv for Arith<'_> {
    /// Reads the variable with the optional subscript.
    fn get_var(&mut self, name: &str, subscript: Option<&str>) -> Result<String, String> {
        let Some(text) = subscript else {
            let state = self.host.state();
            return match state.get_var(name) {
                Some(value) => Ok(value),
                None if state.options.nounset => Err(format!("{name}: unbound variable")),
                None => Ok(String::new()),
            };
        };
        if self.is_assoc(name) {
            return Ok(self
                .host
                .state()
                .vars
                .element_by_key(name, text)
                .unwrap_or_default());
        }
        let index = self.index_of(name, text)?;
        Ok(self
            .host
            .state()
            .vars
            .element_by_index(name, index)
            .unwrap_or_default())
    }

    /// Returns the canonical form of the subscript.
    fn canonical_subscript(&mut self, name: &str, text: &str) -> Result<String, String> {
        if self.is_assoc(name) {
            return Ok(text.to_owned());
        }
        self.index_of(name, text).map(|index| index.to_string())
    }

    /// Writes the numeric value to the variable.
    fn set_var(&mut self, name: &str, subscript: Option<&str>, value: i64) -> Result<(), String> {
        let text = value.to_string();
        match subscript {
            None => match assign_scalar(self.host, name, text, false) {
                Ok(true) => Ok(()),
                // The refusal was reported already, for example a read-only variable.
                Ok(false) => Err(String::new()),
                Err(_) => Err(format!("{name}: assignment interrupted")),
            },
            Some(sub) if self.is_assoc(name) => self.host.state().vars.set_key(name, sub, text),
            Some(sub) => {
                let index = self.index_of(name, sub)?;
                self.host.state().vars.set_index(name, index, text)
            }
        }
    }
}

/// Evaluates an arithmetic expression. A failure prints the message and
/// abandons the current command.
pub(crate) fn arithmetic(host: &mut dyn Host, text: &str) -> Flow<i64> {
    arithmetic_prefixed(host, text, "")
}

/// Evaluates an arithmetic expression like [`arithmetic`]; the message of a
/// failure starts with `prefix`, for example `((: ` or `let: `.
///
/// An unbound variable under `set -u` ends the shell instead of abandoning the
/// command, as it does in a plain expansion.
pub(crate) fn arithmetic_prefixed(host: &mut dyn Host, text: &str, prefix: &str) -> Flow<i64> {
    let outcome = evaluate(&mut Arith { host: &mut *host }, text);
    match outcome {
        Ok(value) => Ok(value),
        Err(message) => {
            let state = host.state();
            if message.ends_with(": unbound variable") {
                state.report(&message);
                return Err(param::fatal(state));
            }
            if !message.is_empty() {
                state.report(&format!("{prefix}{message}"));
            }
            if state.dialect == Dialect::Sh && !state.options.interactive {
                // A POSIX shell ends after an arithmetic error.
                return Err(Interrupt::Exit(2));
            }
            Err(Interrupt::Discard(1))
        }
    }
}

/// Assigns a scalar variable: applies the `integer` attribute, `+=`, the
/// special variables and `allexport`.
///
/// Returns `Ok(false)` after printing an error when the assignment is refused,
/// for example for a read-only variable.
pub(crate) fn assign_scalar(
    host: &mut dyn Host,
    name: &str,
    value: String,
    append: bool,
) -> Flow<bool> {
    let integer = host.state().vars.get(name).is_some_and(|v| v.integer);
    let value = if integer {
        let number = arithmetic(host, &value)?;
        if append {
            let current = host
                .state()
                .vars
                .get_scalar(name)
                .and_then(|text| text.trim().parse::<i64>().ok())
                .unwrap_or(0);
            current.wrapping_add(number).to_string()
        } else {
            number.to_string()
        }
    } else if append {
        let mut current = host.state().vars.get_scalar(name).unwrap_or_default();
        current.push_str(&value);
        current
    } else {
        value
    };
    let state = host.state();
    match name {
        "RANDOM" => {
            if let Ok(seed) = value.trim().parse::<u64>() {
                state.seed_random(seed);
            }
            return Ok(true);
        }
        "SECONDS" => {
            if let Ok(seconds) = value.trim().parse::<i64>() {
                state.set_seconds(seconds);
            }
            return Ok(true);
        }
        "LINENO" => return Ok(true),
        "BASH_ARGV0" if state.dialect == Dialect::Bash => {
            // Assigning the variable renames the shell: it changes `$0`.
            state.arg0 = value;
            return Ok(true);
        }
        "OPTIND" => state.getopts_position = 0,
        _ => {}
    }
    match state.vars.set_scalar(name, value) {
        Ok(()) => {
            if state.options.allexport {
                state.vars.attributes_mut(name).exported = true;
            }
            Ok(true)
        }
        Err(message) => {
            state.report(&message);
            Ok(false)
        }
    }
}

/// Assigns element `subscript` of the array `name`. The subscript is the
/// expanded text between the brackets.
///
/// Returns `Ok(false)` after printing an error when the assignment is refused.
pub(crate) fn assign_element(
    host: &mut dyn Host,
    name: &str,
    subscript: &str,
    value: String,
    append: bool,
) -> Flow<bool> {
    let integer = host.state().vars.get(name).is_some_and(|v| v.integer);
    let mut arith = Arith { host: &mut *host };
    let assoc = arith.is_assoc(name);
    if assoc && subscript.is_empty() {
        host.state()
            .report(&format!("{name}[{subscript}]: bad array subscript"));
        return Ok(false);
    }
    let index = if assoc {
        0
    } else {
        match arith.index_of(name, subscript) {
            Ok(index) => index,
            Err(message) => {
                host.state().report(&message);
                return Ok(false);
            }
        }
    };
    let current = if assoc {
        host.state().vars.element_by_key(name, subscript)
    } else {
        host.state().vars.element_by_index(name, index)
    };
    let value = if integer {
        let number = arithmetic(host, &value)?;
        if append {
            let before = current
                .and_then(|text| text.trim().parse::<i64>().ok())
                .unwrap_or(0);
            before.wrapping_add(number).to_string()
        } else {
            number.to_string()
        }
    } else if append {
        let mut before = current.unwrap_or_default();
        before.push_str(&value);
        before
    } else {
        value
    };
    let state = host.state();
    let result = if assoc {
        state.vars.set_key(name, subscript, value)
    } else {
        state.vars.set_index(name, index, value)
    };
    match result {
        Ok(()) => Ok(true),
        Err(message) => {
            state.report(&message);
            Ok(false)
        }
    }
}

/// Assigns a compound array value to `name`.
///
/// An indexed array takes the keys as arithmetic subscripts and numbers the
/// elements without a key from the previous index. An associative array takes
/// the elements without a key as alternating keys and values. With `append`
/// the elements are added to the existing array.
///
/// Returns `Ok(false)` after printing an error when the assignment is refused.
#[allow(
    clippy::cognitive_complexity,
    reason = "the function handles the cases of the syntax or of the command one after another"
)]
/// Assigns the pairs to the array variable.
pub(crate) fn assign_array(
    host: &mut dyn Host,
    name: &str,
    pairs: Vec<(Option<String>, String)>,
    append: bool,
) -> Flow<bool> {
    let integer = host.state().vars.get(name).is_some_and(|v| v.integer);
    let current = host
        .state()
        .vars
        .get(name)
        .and_then(|variable| variable.value.clone());
    let assoc = matches!(current, Some(Value::Assoc(_)));
    let mut values = Vec::with_capacity(pairs.len());
    for (key, value) in pairs {
        let value = if integer {
            arithmetic(host, &value)?.to_string()
        } else {
            value
        };
        let value = host.state().vars.apply_case(name, value);
        values.push((key, value));
    }
    let new_value = if assoc {
        let mut entries = match current {
            Some(Value::Assoc(existing)) if append => existing,
            _ => Vec::new(),
        };
        let mut pending: Option<String> = None;
        let mixed = values.iter().any(|(key, _)| key.is_some())
            && values.iter().any(|(key, _)| key.is_none());
        let mut refused = false;
        for (key, value) in values {
            if mixed && key.is_none() {
                host.state().report(&format!(
                    "{name}: {value}: must use subscript when assigning associative array"
                ));
                refused = true;
                continue;
            }
            let (key, value) = match (key, pending.take()) {
                (Some(key), _) => (key, value),
                (None, Some(key)) => (key, value),
                (None, None) => {
                    pending = Some(value);
                    continue;
                }
            };
            match entries.iter_mut().find(|(existing, _)| *existing == key) {
                Some(entry) => entry.1 = value,
                None => entries.push((key, value)),
            }
        }
        if let Some(key) = pending {
            match entries.iter_mut().find(|(existing, _)| *existing == key) {
                Some(entry) => entry.1 = String::new(),
                None => entries.push((key, String::new())),
            }
        }
        if refused {
            let state = host.state();
            return match state.vars.set_value(name, Value::Assoc(entries)) {
                Ok(()) => Ok(false),
                Err(message) => {
                    state.report(&message);
                    Ok(false)
                }
            };
        }
        Value::Assoc(entries)
    } else {
        let mut map = match current {
            Some(Value::Indexed(existing)) if append => existing,
            Some(Value::Scalar(text)) if append => {
                let mut map = std::collections::BTreeMap::new();
                map.insert(0, text);
                map
            }
            _ => std::collections::BTreeMap::new(),
        };
        let mut next = map.keys().next_back().map_or(0, |last| last + 1);
        for (key, value) in values {
            let index = match key {
                Some(text) => arithmetic(host, &text)?,
                None => next,
            };
            map.insert(index, value);
            next = index + 1;
        }
        Value::Indexed(map)
    };
    let state = host.state();
    match state.vars.set_value(name, new_value) {
        Ok(()) => Ok(true),
        Err(message) => {
            state.report(&message);
            Ok(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Host, arithmetic, assign_element, assign_scalar, expand_argument, expand_pattern,
        expand_word, expand_words,
    };
    use crate::ast::{Command, List, Word};
    use crate::dialect::Dialect;
    use crate::flow::{Flow, Interrupt};
    use crate::parser::parse;
    use crate::state::State;

    struct TestHost {
        state: State,
    }

    impl TestHost {
        /// Creates the host with the dialect for the tests.
        fn new(dialect: Dialect) -> Self {
            let mut state = State::new(dialect, "test");
            state.vars.set_scalar("IFS", " \t\n".to_owned()).unwrap();
            Self { state }
        }

        /// Sets the scalar variable for the tests.
        fn set(&mut self, name: &str, value: &str) {
            self.state.vars.set_scalar(name, value.to_owned()).unwrap();
        }

        /// Sets the array variable for the tests.
        fn array(&mut self, name: &str, values: &[&str]) {
            for (index, value) in values.iter().enumerate() {
                self.state
                    .vars
                    .set_index(name, i64::try_from(index).unwrap(), (*value).to_owned())
                    .unwrap();
            }
        }
    }

    impl Host for TestHost {
        /// Returns the state of the shell for the tests.
        fn state(&mut self) -> &mut State {
            &mut self.state
        }

        /// Returns the fixed result of the command substitution for the tests.
        fn command_substitution(&mut self, _list: &List) -> Flow<String> {
            Ok("substituted".to_owned())
        }

        /// Returns the fixed path of the process substitution for the tests.
        fn process_substitution(&mut self, _output: bool, _list: &List) -> Flow<String> {
            Ok("/dev/fd/63".to_owned())
        }
    }

    /// Parses the text into the words for the tests.
    fn words(text: &str, dialect: Dialect) -> Vec<Word> {
        let program = parse(&format!("echo {text}"), dialect).unwrap();
        match &program.items[0].and_or.first.commands[0] {
            Command::Simple(simple) => simple.words[1..].to_vec(),
            other => panic!("unexpected {other:?}"),
        }
    }

    /// Expands the text with the host for the tests.
    fn expand(host: &mut TestHost, text: &str) -> Vec<String> {
        let words = words(text, Dialect::Bash);
        expand_words(host, &words).unwrap()
    }

    /// Covers the case: expands parameters and quotes.
    #[test]
    fn expands_parameters_and_quotes() {
        let mut host = TestHost::new(Dialect::Bash);
        host.set("a", "x y");
        assert_eq!(expand(&mut host, "$a"), ["x", "y"]);
        assert_eq!(expand(&mut host, "\"$a\""), ["x y"]);
        assert_eq!(
            expand(&mut host, "'$a' pre${a}post"),
            ["$a", "prex", "ypost"]
        );
        assert_eq!(expand(&mut host, "\"\" ''"), ["", ""]);
        assert_eq!(expand(&mut host, "$unset"), Vec::<String>::new());
        assert_eq!(expand(&mut host, "\"$unset\""), [""]);
    }

    /// Covers the case: expands positional parameters.
    #[test]
    fn expands_positional_parameters() {
        let mut host = TestHost::new(Dialect::Bash);
        host.state.positional = vec!["a b".to_owned(), "c".to_owned()];
        assert_eq!(expand(&mut host, "$@"), ["a", "b", "c"]);
        assert_eq!(expand(&mut host, "\"$@\""), ["a b", "c"]);
        assert_eq!(expand(&mut host, "\"$*\""), ["a b c"]);
        assert_eq!(expand(&mut host, "\"x$@y\""), ["xa b", "cy"]);
        assert_eq!(expand(&mut host, "$# $1 ${2}"), ["2", "a", "b", "c"]);
        host.state.positional.clear();
        assert_eq!(expand(&mut host, "\"$@\""), Vec::<String>::new());
        assert_eq!(expand(&mut host, "\"$*\""), [""]);
    }

    /// Covers the case: expands arrays.
    #[test]
    fn expands_arrays() {
        let mut host = TestHost::new(Dialect::Bash);
        host.array("arr", &["one", "two words", "three"]);
        assert_eq!(
            expand(&mut host, "\"${arr[@]}\""),
            ["one", "two words", "three"]
        );
        assert_eq!(expand(&mut host, "\"${arr[*]}\""), ["one two words three"]);
        assert_eq!(expand(&mut host, "${arr[1]}"), ["two", "words"]);
        assert_eq!(
            expand(&mut host, "${#arr[@]} ${#arr[1]} ${#arr}"),
            ["3", "9", "3"]
        );
        assert_eq!(
            expand(&mut host, "${arr[-1]} ${!arr[@]}"),
            ["three", "0", "1", "2"]
        );
        assert_eq!(expand(&mut host, "\"${arr[@]:1}\""), ["two words", "three"]);
    }

    /// Covers the case: applies default assign error and alternative.
    #[test]
    fn applies_default_assign_error_and_alternative() {
        let mut host = TestHost::new(Dialect::Bash);
        host.set("empty", "");
        host.set("full", "v");
        assert_eq!(
            expand(&mut host, "${u:-d} ${empty:-d} ${empty-d} ${full:-d}"),
            ["d", "d", "v"]
        );
        assert_eq!(
            expand(&mut host, "${u:+alt} ${full:+alt} ${empty+alt}"),
            ["alt", "alt"]
        );
        assert_eq!(
            expand(&mut host, "${n:=assigned} ${n}"),
            ["assigned", "assigned"]
        );
        assert_eq!(host.state.vars.get_scalar("n").as_deref(), Some("assigned"));
        let words = words("${missing:?stop}", Dialect::Bash);
        assert_eq!(expand_words(&mut host, &words), Err(Interrupt::Exit(1)));
    }

    /// Covers the case: trims replaces and changes case.
    #[test]
    fn trims_replaces_and_changes_case() {
        let mut host = TestHost::new(Dialect::Bash);
        host.set("p", "/usr/local/bin/tool.tar.gz");
        assert_eq!(expand(&mut host, "${p##*/}"), ["tool.tar.gz"]);
        assert_eq!(expand(&mut host, "${p%/*}"), ["/usr/local/bin"]);
        assert_eq!(expand(&mut host, "${p%%.*}"), ["/usr/local/bin/tool"]);
        assert_eq!(expand(&mut host, "${p#*/}"), ["usr/local/bin/tool.tar.gz"]);
        assert_eq!(
            expand(&mut host, "${p/local/LOCAL}"),
            ["/usr/LOCAL/bin/tool.tar.gz"]
        );
        assert_eq!(
            expand(&mut host, "${p//o/0}"),
            ["/usr/l0cal/bin/t00l.tar.gz"]
        );
        assert_eq!(
            expand(&mut host, "${p/#\\/usr/X}"),
            ["X/local/bin/tool.tar.gz"]
        );
        assert_eq!(
            expand(&mut host, "${p/%gz/Z}"),
            ["/usr/local/bin/tool.tar.Z"]
        );
        host.set("w", "hello World");
        assert_eq!(
            expand(&mut host, "${w^^} ${w,,} ${w^} ${w,}"),
            [
                "HELLO", "WORLD", "hello", "world", "Hello", "World", "hello", "World"
            ]
        );
    }

    /// Covers the case: takes substrings.
    #[test]
    fn takes_substrings() {
        let mut host = TestHost::new(Dialect::Bash);
        host.set("s", "abcdef");
        assert_eq!(
            expand(&mut host, "${s:2} ${s:1:3} ${s: -2} ${s:0:-1}"),
            ["cdef", "bcd", "ef", "abcde"]
        );
        host.state.positional = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
        assert_eq!(expand(&mut host, "\"${@:2}\" ${*:1:1}"), ["b", "c", "a"]);
    }

    /// Covers the case: handles indirection and transforms.
    #[test]
    fn handles_indirection_and_transforms() {
        let mut host = TestHost::new(Dialect::Bash);
        host.set("name", "target");
        host.set("target", "value");
        assert_eq!(expand(&mut host, "${!name}"), ["value"]);
        host.set("q", "it's");
        assert_eq!(expand(&mut host, "${q@Q}"), ["'it'\\''s'"]);
        assert_eq!(
            expand(&mut host, "${name@U} ${name@u}"),
            ["TARGET", "Target"]
        );
    }

    /// Covers the case: expands substitutions and arithmetic.
    #[test]
    fn expands_substitutions_and_arithmetic() {
        let mut host = TestHost::new(Dialect::Bash);
        host.set("n", "4");
        assert_eq!(
            expand(&mut host, "$(cmd) `cmd` \"$(cmd) x\""),
            ["substituted", "substituted", "substituted x"]
        );
        assert_eq!(
            expand(&mut host, "$((n * 2 + 1)) $(( n ** 2 ))"),
            ["9", "16"]
        );
        assert_eq!(expand(&mut host, "<(cmd)"), ["/dev/fd/63"]);
        assert_eq!(arithmetic(&mut host, "n + 1"), Ok(5));
    }

    /// Covers the case: expands braces before parameters.
    #[test]
    fn expands_braces_before_parameters() {
        let mut host = TestHost::new(Dialect::Bash);
        host.set("x", "1 2");
        assert_eq!(expand(&mut host, "{a,b}$x"), ["a1", "2", "b1", "2"]);
        assert_eq!(expand(&mut host, "{1..3}"), ["1", "2", "3"]);
        let mut sh = TestHost::new(Dialect::Sh);
        let words = words("{a,b}", Dialect::Sh);
        assert_eq!(expand_words(&mut sh, &words).unwrap(), ["{a,b}"]);
    }

    /// Covers the case: expands tilde and special parameters.
    #[test]
    fn expands_tilde_and_special_parameters() {
        let mut host = TestHost::new(Dialect::Bash);
        host.set("HOME", "/home/user");
        assert_eq!(
            expand(&mut host, "~ ~/x \"~\""),
            ["/home/user", "/home/user/x", "~"]
        );
        host.state.status = 3;
        assert_eq!(expand(&mut host, "$? $0"), ["3", "test"]);
    }

    /// Covers the case: expands patterns with quoted wildcards.
    #[test]
    fn expands_patterns_with_quoted_wildcards() {
        let mut host = TestHost::new(Dialect::Bash);
        host.set("v", "a*");
        let words = words("\"$v\"* $v", Dialect::Bash);
        assert_eq!(expand_pattern(&mut host, &words[0]).unwrap(), "a\\**");
        assert_eq!(expand_pattern(&mut host, &words[1]).unwrap(), "a*");
        assert_eq!(expand_word(&mut host, &words[0]).unwrap(), "a**");
    }

    /// Covers the case: splits on a custom ifs.
    #[test]
    fn splits_on_a_custom_ifs() {
        let mut host = TestHost::new(Dialect::Bash);
        host.set("IFS", ":");
        host.set("v", "a:b::c");
        assert_eq!(expand(&mut host, "$v"), ["a", "b", "", "c"]);
        assert_eq!(expand(&mut host, "\"$*\""), [""]);
    }

    /// Covers the case: assigns scalars elements and attributes.
    #[test]
    fn assigns_scalars_elements_and_attributes() {
        let mut host = TestHost::new(Dialect::Bash);
        assert_eq!(
            assign_scalar(&mut host, "v", "a".to_owned(), false),
            Ok(true)
        );
        assert_eq!(
            assign_scalar(&mut host, "v", "b".to_owned(), true),
            Ok(true)
        );
        assert_eq!(host.state.vars.get_scalar("v").as_deref(), Some("ab"));
        host.state.vars.attributes_mut("n").integer = true;
        assert_eq!(
            assign_scalar(&mut host, "n", "2+3".to_owned(), false),
            Ok(true)
        );
        assert_eq!(host.state.vars.get_scalar("n").as_deref(), Some("5"));
        assert_eq!(
            assign_element(&mut host, "arr", "2", "x".to_owned(), false),
            Ok(true)
        );
        assert_eq!(
            assign_element(&mut host, "arr", "2", "y".to_owned(), true),
            Ok(true)
        );
        assert_eq!(
            host.state.vars.element_by_index("arr", 2).as_deref(),
            Some("xy")
        );
        host.state.vars.attributes_mut("v").readonly = true;
        assert_eq!(
            assign_scalar(&mut host, "v", "z".to_owned(), false),
            Ok(false)
        );
    }

    /// Covers the case: single argument expansion keeps unmatched patterns.
    #[test]
    fn single_argument_expansion_keeps_unmatched_patterns() {
        let mut host = TestHost::new(Dialect::Bash);
        let words = words("/nonexistent-directory-for-test/*.zzz", Dialect::Bash);
        assert_eq!(
            expand_argument(&mut host, &words[0]).unwrap(),
            ["/nonexistent-directory-for-test/*.zzz"]
        );
        host.state.options.set_shopt("nullglob", true);
        assert!(expand_argument(&mut host, &words[0]).unwrap().is_empty());
        host.state.options.set_shopt("nullglob", false);
        host.state.options.noglob = true;
        assert_eq!(expand_argument(&mut host, &words[0]).unwrap().len(), 1);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
