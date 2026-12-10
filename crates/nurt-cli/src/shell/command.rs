// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::shell::command
// Responsibility:   The words of the interactive shell: alias, unalias, prompt, edit_mode, bind, source, shell_history and fc.
// Dependencies:     scan
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The words of the interactive shell.
//!
//! A line whose first word is one of [`WORDS`] is read by the shell, not by the
//! engine. These words configure the session and are written in the startup
//! file in the same way:
//!
//! ```text
//! alias ll = "list -l"
//! unalias ll
//! prompt "{dir}{git: (|)} {sigil} "
//! prompt right "{time}"
//! edit_mode vi
//! bind "ctrl-x" clear-line
//! source "/home/user/extra.nurt"
//! shell_history 20
//! fc -l -5
//! ```

use super::completion::{Kind, Rule, Source};
use super::scan::{raw_words, unquote};

/// The first words that the shell reads itself.
pub const WORDS: &[&str] = &[
    "alias",
    "unalias",
    "prompt",
    "edit_mode",
    "bind",
    "source",
    "shell_history",
    "fc",
    "complete",
    "export",
    "unset",
];

/// The sources that `args:` of `complete` accepts, for a message.
const SOURCE_NAMES: &str =
    "files, directories, commands, git-branches, git-tags, git-remotes, ssh-hosts, variables";

/// A rule of completion as `complete PROGRAM key: value …` declares it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Declaration {
    /// The program that the rules are for.
    pub program: String,
    /// `for:`: the subcommand after which the rules apply.
    pub subcommand: Option<String>,
    /// `flag:`: flags, `-v` or `--verbose`.
    pub flags: Vec<String>,
    /// `words:`: fixed words separated by white space.
    pub words: Option<String>,
    /// `args:`: sources of words.
    pub sources: Vec<Source>,
    /// `description:`: the description shown beside the candidates.
    pub description: Option<String>,
    /// `save: true`: also append the declaration to the startup file of the
    /// account.
    pub save: bool,
}

impl Declaration {
    /// The rules that the declaration stands for. Fixed words without `for:`
    /// are the words of the first place, the place of the subcommand.
    #[must_use]
    pub fn rules(&self) -> Vec<Rule> {
        let rule = |first_only: bool, kind: Kind| Rule {
            program: self.program.clone(),
            subcommand: self.subcommand.clone(),
            first_only,
            kind,
            description: self.description.clone(),
        };
        let mut rules: Vec<Rule> = self
            .flags
            .iter()
            .map(|flag| rule(false, Kind::Flag(flag.clone())))
            .collect();
        if let Some(words) = &self.words {
            let list = words.split_whitespace().map(str::to_owned).collect();
            rules.push(rule(
                self.subcommand.is_none(),
                Kind::Source(Source::Words(list)),
            ));
        }
        rules.extend(
            self.sources
                .iter()
                .map(|source| rule(false, Kind::Source(source.clone()))),
        );
        rules
    }
}

/// What `complete` does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompleteCommand {
    /// Write the programs that have rules.
    Summary,
    /// Write the rules of a program.
    Show(String),
    /// Declare rules.
    Declare(Declaration),
    /// Import a completion file of fish, or every `.fish` file of a directory.
    Import(String),
    /// Read the flags of a program from its `--help` now.
    Learn(String),
    /// Allow or forbid reading `--help` while completing.
    LearnSwitch(bool),
    /// Remove the rules of a program.
    Remove(String),
    /// Write the words that sources give for a prefix.
    List {
        /// Fixed words.
        words: Option<String>,
        /// Sources of words.
        sources: Vec<Source>,
        /// The prefix that the words start with.
        prefix: String,
    },
}

/// What `prompt` does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptCommand {
    /// Write the formats in use.
    Show,
    /// Use `format` as the left prompt.
    Left(String),
    /// Use `format` as the right prompt.
    Right(String),
    /// Remove the right prompt.
    RightOff,
    /// Use the function `prompt` of the session for the left prompt.
    Function,
    /// Return to the default prompt.
    Reset,
}

/// What `bind` does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindCommand {
    /// Write the bindings and the names of the actions.
    List,
    /// Bind a key.
    Set {
        /// The key.
        key: String,
        /// The action: a name, or `insert` and the text.
        action: Vec<String>,
        /// The binding is for the normal state of the vi mode.
        normal: bool,
    },
}

/// Arguments of `fc`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FcArgs {
    /// `-l`: list the lines instead of editing them.
    pub list: bool,
    /// `-n`: list without numbers.
    pub no_numbers: bool,
    /// `-r`: list in reverse order.
    pub reverse: bool,
    /// `-s`: run the line again without editing it.
    pub rerun: bool,
    /// `-e editor`: the editor.
    pub editor: Option<String>,
    /// `old=new` of `-s`.
    pub substitution: Option<(String, String)>,
    /// First line: a number, a negative offset or a prefix.
    pub first: Option<String>,
    /// Last line: as the first.
    pub last: Option<String>,
}

/// A word of the shell with its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `alias`: write all aliases.
    AliasList,
    /// `alias name`: write one alias.
    AliasShow(String),
    /// `alias name = "text"`: define an alias.
    AliasSet {
        /// The name.
        name: String,
        /// The text.
        text: String,
    },
    /// `unalias name …`.
    Unalias(Vec<String>),
    /// `unalias -a`.
    UnaliasAll,
    /// `prompt …`.
    Prompt(PromptCommand),
    /// `edit_mode [name]`: write or change the edit mode.
    EditMode(Option<String>),
    /// `bind …`.
    Bind(BindCommand),
    /// `source path`.
    Source(String),
    /// `shell_history [count]`.
    History(Option<usize>),
    /// `fc …`.
    Fc(FcArgs),
    /// `complete …`.
    Complete(CompleteCommand),
    /// `export NAME=value ...`: set variables for the programs that the
    /// session starts.
    Export(Vec<(String, String)>),
    /// `export` without arguments: write the variables.
    ExportList,
    /// `unset NAME ...`: remove variables.
    Unset(Vec<String>),
}

/// Reads a line as a word of the shell.
///
/// Returns `None` when the first word is not one of [`WORDS`]; the line then
/// is a program for the engine.
#[must_use]
pub fn parse(line: &str) -> Option<Result<Command, String>> {
    let words = raw_words(line);
    let (first, rest) = words.split_first()?;
    if !WORDS.contains(first) || line.contains("|>") {
        return None;
    }
    let rest: Vec<String> = rest.iter().map(|word| unquote(word)).collect();
    Some(match *first {
        "alias" => alias(&rest),
        "unalias" => unalias(&rest),
        "prompt" => prompt(&rest).map(Command::Prompt),
        "edit_mode" => edit_mode(&rest),
        "bind" => bind(&rest).map(Command::Bind),
        "source" => one_argument("source", "a file", &rest).map(Command::Source),
        "shell_history" => history(&rest),
        "complete" => complete(&rest).map(Command::Complete),
        "export" => export(&rest),
        "unset" => unset(&rest),
        _ => fc(&rest).map(Command::Fc),
    })
}

/// Whether `name` can be the name of a variable.
#[must_use]
pub fn is_variable_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

/// Parses the export command.
fn export(rest: &[String]) -> Result<Command, String> {
    if rest.is_empty() {
        return Ok(Command::ExportList);
    }
    let mut pairs = Vec::new();
    for word in rest {
        let (name, value) = word
            .split_once('=')
            .filter(|(name, _)| is_variable_name(name))
            .ok_or_else(|| format!("`{word}` is not `NAME=value`"))?;
        pairs.push((name.to_owned(), unquote(value)));
    }
    Ok(Command::Export(pairs))
}

/// Parses the unset command.
fn unset(rest: &[String]) -> Result<Command, String> {
    if rest.is_empty() {
        return Err("`unset` needs the name of a variable".to_owned());
    }
    match rest.iter().find(|name| !is_variable_name(name)) {
        Some(bad) => Err(format!("`{bad}` is not the name of a variable")),
        None => Ok(Command::Unset(rest.to_vec())),
    }
}

/// Reads `key: value` pairs; every key must be one of `allowed`.
fn key_values(words: &[String], allowed: &[&str]) -> Result<Vec<(String, String)>, String> {
    let mut pairs = Vec::new();
    let mut index = 0;
    while let Some(word) = words.get(index) {
        let key = word
            .strip_suffix(':')
            .filter(|key| allowed.contains(key))
            .ok_or_else(|| format!("`{word}` is not a key; use {}", allowed.join(":, ") + ":"))?;
        let value = words
            .get(index + 1)
            .ok_or_else(|| format!("`{key}:` needs a value"))?;
        pairs.push((key.to_owned(), value.clone()));
        index += 2;
    }
    Ok(pairs)
}

/// Returns the source with the name.
fn source_named(name: &str) -> Result<Source, String> {
    Source::parse(name).ok_or_else(|| format!("`{name}` is not a source; use {SOURCE_NAMES}"))
}

const COMPLETE_USAGE: &str = "usage: complete | complete PROGRAM | complete PROGRAM [for: SUB] \
[flag: F] [words: \"a b\"] [args: SOURCE] [description: TEXT] [save: true] | complete import PATH | \
complete learn PROGRAM | complete learn on|off | complete remove PROGRAM | \
complete list [words: \"a b\"] [args: SOURCE] [prefix: TEXT]";

/// Parses the complete command.
fn complete(rest: &[String]) -> Result<CompleteCommand, String> {
    let Some((first, tail)) = rest.split_first() else {
        return Ok(CompleteCommand::Summary);
    };
    match (first.as_str(), tail) {
        ("import", [path]) => Ok(CompleteCommand::Import(path.clone())),
        ("learn", [switch]) if switch == "on" || switch == "off" => {
            Ok(CompleteCommand::LearnSwitch(switch == "on"))
        }
        ("learn", [program]) => Ok(CompleteCommand::Learn(program.clone())),
        ("remove", [program]) => Ok(CompleteCommand::Remove(program.clone())),
        ("import" | "learn" | "remove", _) => Err(COMPLETE_USAGE.to_owned()),
        ("list", pairs) => complete_list(pairs),
        (program, []) => Ok(CompleteCommand::Show(program.to_owned())),
        (program, pairs) => complete_declare(program, pairs),
    }
}

/// Parses the list form of the complete command.
fn complete_list(pairs: &[String]) -> Result<CompleteCommand, String> {
    let mut words = None;
    let mut sources = Vec::new();
    let mut prefix = String::new();
    for (key, value) in key_values(pairs, &["words", "args", "prefix"])? {
        match key.as_str() {
            "words" => words = Some(value),
            "args" => sources.push(source_named(&value)?),
            _ => prefix = value,
        }
    }
    if words.is_none() && sources.is_empty() {
        return Err(COMPLETE_USAGE.to_owned());
    }
    Ok(CompleteCommand::List {
        words,
        sources,
        prefix,
    })
}

/// Parses the declaration form of the complete command.
fn complete_declare(program: &str, pairs: &[String]) -> Result<CompleteCommand, String> {
    let mut declaration = Declaration {
        program: program.to_owned(),
        ..Declaration::default()
    };
    let keys = ["for", "flag", "words", "args", "description", "save"];
    for (key, value) in key_values(pairs, &keys)? {
        match key.as_str() {
            "for" => declaration.subcommand = Some(value),
            "flag" => declaration.flags.push(value),
            "words" => declaration.words = Some(value),
            "args" => declaration.sources.push(source_named(&value)?),
            "description" => declaration.description = Some(value),
            _ => declaration.save = value == "true",
        }
    }
    if declaration.flags.is_empty() && declaration.words.is_none() && declaration.sources.is_empty()
    {
        return Err(COMPLETE_USAGE.to_owned());
    }
    Ok(CompleteCommand::Declare(declaration))
}

/// Returns the single argument of the command.
fn one_argument(word: &str, what: &str, rest: &[String]) -> Result<String, String> {
    match rest {
        [one] => Ok(one.clone()),
        _ => Err(format!("`{word}` needs {what}")),
    }
}

/// The value written after `name=`: double-quoted or single-quoted text
/// loses its quotes, any other text is kept.
fn inline_value(value: &str) -> String {
    match value
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
    {
        Some(inner) => inner.to_owned(),
        None => unquote(value),
    }
}

/// Parses the alias command.
fn alias(rest: &[String]) -> Result<Command, String> {
    let Some(name_word) = rest.first() else {
        return Ok(Command::AliasList);
    };
    let (name, inline) = match name_word.split_once('=') {
        Some((name, value)) => (name.to_owned(), Some(inline_value(value))),
        None => (name_word.clone(), None),
    };
    let tail: Vec<&str> = rest.iter().skip(1).map(String::as_str).collect();
    let text = match (inline, tail.as_slice()) {
        (Some(value), []) => Some(value),
        (Some(value), more) => Some(format!("{value} {}", more.join(" "))),
        (None, []) => None,
        (None, ["=", more @ ..]) => Some(more.join(" ")),
        (None, more) => Some(more.join(" ")),
    };
    match text {
        None => Ok(Command::AliasShow(name)),
        Some(text) if text.is_empty() => Err("alias needs a text after the name".to_owned()),
        Some(text) => Ok(Command::AliasSet {
            name,
            text: strip_single_quotes(&text).to_owned(),
        }),
    }
}

/// The text without the single quotes around it, as `alias ll='list -l'`
/// writes it; the scan of the line does not know single quotes, so the words
/// of such a text arrive separately.
fn strip_single_quotes(text: &str) -> &str {
    text.strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
        .unwrap_or(text)
}

/// Parses the unalias command.
fn unalias(rest: &[String]) -> Result<Command, String> {
    match rest {
        [] => Err("`unalias` needs a name or `-a`".to_owned()),
        [all] if all == "-a" => Ok(Command::UnaliasAll),
        names => Ok(Command::Unalias(names.to_vec())),
    }
}

/// Parses the prompt command.
fn prompt(rest: &[String]) -> Result<PromptCommand, String> {
    match rest {
        [] => Ok(PromptCommand::Show),
        [word] if word == "function" => Ok(PromptCommand::Function),
        [word] if word == "default" || word == "reset" => Ok(PromptCommand::Reset),
        [side, value] if side == "right" && (value == "off" || value.is_empty()) => {
            Ok(PromptCommand::RightOff)
        }
        [side, format] if side == "right" => Ok(PromptCommand::Right(format.clone())),
        [format] => Ok(PromptCommand::Left(format.clone())),
        _ => Err("usage: prompt [right] \"format\" | prompt function | prompt default".to_owned()),
    }
}

/// Parses the edit mode command.
fn edit_mode(rest: &[String]) -> Result<Command, String> {
    match rest {
        [] => Ok(Command::EditMode(None)),
        [name] => Ok(Command::EditMode(Some(name.clone()))),
        _ => Err("usage: edit_mode [emacs|vi]".to_owned()),
    }
}

/// Parses the bind command.
fn bind(rest: &[String]) -> Result<BindCommand, String> {
    let (normal, rest) = match rest.split_first() {
        Some((word, tail)) if word == "normal" => (true, tail),
        _ => (false, rest),
    };
    match rest {
        [] => Ok(BindCommand::List),
        [word] if word == "list" && !normal => Ok(BindCommand::List),
        [key, action @ ..] if !action.is_empty() => Ok(BindCommand::Set {
            key: key.clone(),
            action: action.to_vec(),
            normal,
        }),
        _ => Err("usage: bind [normal] \"key\" action | bind list".to_owned()),
    }
}

/// Parses the history command.
fn history(rest: &[String]) -> Result<Command, String> {
    match rest {
        [] => Ok(Command::History(None)),
        [count] => count
            .parse()
            .map(|count| Command::History(Some(count)))
            .map_err(|_| format!("`{count}` is not a number of lines")),
        _ => Err("usage: shell_history [count]".to_owned()),
    }
}

/// Parses the arguments of the fc command.
fn fc(rest: &[String]) -> Result<FcArgs, String> {
    let mut args = FcArgs::default();
    let mut words = rest.iter().peekable();
    let mut positional = Vec::new();
    while let Some(word) = words.next() {
        match word.as_str() {
            "-l" => args.list = true,
            "-n" => args.no_numbers = true,
            "-r" => args.reverse = true,
            "-s" => args.rerun = true,
            "-e" => {
                let editor = words
                    .next()
                    .ok_or_else(|| "`fc -e` needs the name of an editor".to_owned())?;
                args.editor = Some(editor.clone());
            }
            other if args.rerun && other.contains('=') && args.substitution.is_none() => {
                let (old, new) = other.split_once('=').unwrap_or_default();
                args.substitution = Some((old.to_owned(), new.to_owned()));
            }
            other => positional.push(other.to_owned()),
        }
    }
    let mut positional = positional.into_iter();
    args.first = positional.next();
    args.last = positional.next();
    if positional.next().is_some() {
        return Err(
            "usage: fc [-e editor] [-lnr] [first [last]] | fc -s [old=new] [first]".to_owned(),
        );
    }
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses the line as a command for the tests.
    fn read(line: &str) -> Command {
        parse(line).expect("a word of the shell").expect("valid")
    }

    /// Covers the case: programs are not words of the shell.
    #[test]
    fn programs_are_not_words_of_the_shell() {
        assert!(parse("list \"/a\"").is_none());
        assert!(parse("alias |> count").is_none());
        assert!(parse("").is_none());
        assert!(parse("aliases").is_none());
    }

    /// Covers the case: alias forms are read.
    #[test]
    fn alias_forms_are_read() {
        assert_eq!(read("alias"), Command::AliasList);
        assert_eq!(read("alias ll"), Command::AliasShow("ll".to_owned()));
        let set = Command::AliasSet {
            name: "ll".to_owned(),
            text: "list -l".to_owned(),
        };
        assert_eq!(read("alias ll \"list -l\""), set);
        assert_eq!(read("alias ll = \"list -l\""), set);
        assert_eq!(read("alias ll=\"list -l\""), set);
        assert_eq!(read("alias ll='list -l'"), set);
        assert_eq!(read("alias ll list -l"), set);
        assert!(parse("alias ll =").unwrap().is_err());
    }

    /// Covers the case: unalias takes names or all.
    #[test]
    fn unalias_takes_names_or_all() {
        assert_eq!(
            read("unalias a b"),
            Command::Unalias(vec!["a".into(), "b".into()])
        );
        assert_eq!(read("unalias -a"), Command::UnaliasAll);
        assert!(parse("unalias").unwrap().is_err());
    }

    /// Covers the case: prompt forms are read.
    #[test]
    fn prompt_forms_are_read() {
        assert_eq!(read("prompt"), Command::Prompt(PromptCommand::Show));
        assert_eq!(
            read("prompt \"{dir} > \""),
            Command::Prompt(PromptCommand::Left("{dir} > ".to_owned()))
        );
        assert_eq!(
            read("prompt right \"{time}\""),
            Command::Prompt(PromptCommand::Right("{time}".to_owned()))
        );
        assert_eq!(
            read("prompt right off"),
            Command::Prompt(PromptCommand::RightOff)
        );
        assert_eq!(
            read("prompt function"),
            Command::Prompt(PromptCommand::Function)
        );
        assert_eq!(
            read("prompt default"),
            Command::Prompt(PromptCommand::Reset)
        );
        assert!(parse("prompt a b c").unwrap().is_err());
    }

    /// Covers the case: bind and edit mode are read.
    #[test]
    fn bind_and_edit_mode_are_read() {
        assert_eq!(read("bind"), Command::Bind(BindCommand::List));
        assert_eq!(
            read("bind \"ctrl-x\" insert \"git status\""),
            Command::Bind(BindCommand::Set {
                key: "ctrl-x".to_owned(),
                action: vec!["insert".to_owned(), "git status".to_owned()],
                normal: false,
            })
        );
        assert_eq!(
            read("bind normal \"x\" undo"),
            Command::Bind(BindCommand::Set {
                key: "x".to_owned(),
                action: vec!["undo".to_owned()],
                normal: true,
            })
        );
        assert!(parse("bind \"ctrl-x\"").unwrap().is_err());
        assert_eq!(
            read("edit_mode vi"),
            Command::EditMode(Some("vi".to_owned()))
        );
        assert_eq!(read("edit_mode"), Command::EditMode(None));
    }

    /// Covers the case: source and history are read.
    #[test]
    fn source_and_history_are_read() {
        assert_eq!(
            read("source \"/a b/init.nurt\""),
            Command::Source("/a b/init.nurt".to_owned())
        );
        assert!(parse("source").unwrap().is_err());
        assert_eq!(read("shell_history 5"), Command::History(Some(5)));
        assert_eq!(read("shell_history"), Command::History(None));
        assert!(parse("shell_history x").unwrap().is_err());
    }

    /// Covers the case: complete forms are read.
    #[test]
    fn complete_forms_are_read() {
        assert_eq!(
            read("complete"),
            Command::Complete(CompleteCommand::Summary)
        );
        assert_eq!(
            read("complete git"),
            Command::Complete(CompleteCommand::Show("git".to_owned()))
        );
        assert_eq!(
            read("complete import \"/a/git.fish\""),
            Command::Complete(CompleteCommand::Import("/a/git.fish".to_owned()))
        );
        assert_eq!(
            read("complete learn rg"),
            Command::Complete(CompleteCommand::Learn("rg".to_owned()))
        );
        assert_eq!(
            read("complete learn off"),
            Command::Complete(CompleteCommand::LearnSwitch(false))
        );
        assert_eq!(
            read("complete remove git"),
            Command::Complete(CompleteCommand::Remove("git".to_owned()))
        );
        assert!(parse("complete import").unwrap().is_err());
        assert!(parse("complete learn a b").unwrap().is_err());
    }

    /// Covers the case: complete declarations become rules.
    #[test]
    fn complete_declarations_become_rules() {
        let Command::Complete(CompleteCommand::Declare(declaration)) = read(
            "complete git for: checkout flag: \"--detach\" words: \"main dev\" args: git-branches description: \"Switch\" save: true",
        ) else {
            panic!("a declaration");
        };
        assert_eq!(declaration.program, "git");
        assert_eq!(declaration.subcommand.as_deref(), Some("checkout"));
        assert!(declaration.save);
        let rules = declaration.rules();
        assert_eq!(rules.len(), 3);
        assert!(
            rules
                .iter()
                .all(|rule| rule.subcommand.as_deref() == Some("checkout")
                    && !rule.first_only
                    && rule.description.as_deref() == Some("Switch"))
        );
        let Command::Complete(CompleteCommand::Declare(plain)) =
            read("complete svc words: \"start stop\"")
        else {
            panic!("a declaration");
        };
        let rules = plain.rules();
        assert_eq!(rules.len(), 1);
        assert!(rules[0].first_only);
    }

    /// Covers the case: complete list and bad declarations.
    #[test]
    fn complete_list_and_bad_declarations() {
        assert_eq!(
            read("complete list words: \"a b\" args: files prefix: \"b\""),
            Command::Complete(CompleteCommand::List {
                words: Some("a b".to_owned()),
                sources: vec![Source::Files],
                prefix: "b".to_owned(),
            })
        );
        assert!(parse("complete list prefix: x").unwrap().is_err());
        assert!(parse("complete git args: nothing").unwrap().is_err());
        assert!(parse("complete git bogus: 1").unwrap().is_err());
        assert!(parse("complete git flag:").unwrap().is_err());
        assert!(parse("complete git for: x").unwrap().is_err());
    }

    /// Covers the case: export and unset are read.
    #[test]
    fn export_and_unset_are_read() {
        assert_eq!(
            read("export CI=1 NAME=\"a b\""),
            Command::Export(vec![
                ("CI".to_owned(), "1".to_owned()),
                ("NAME".to_owned(), "a b".to_owned()),
            ])
        );
        assert_eq!(read("export"), Command::ExportList);
        assert_eq!(
            read("unset A B"),
            Command::Unset(vec!["A".to_owned(), "B".to_owned()])
        );
        assert!(parse("export CI").unwrap().is_err());
        assert!(parse("export 1A=x").unwrap().is_err());
        assert!(parse("unset").unwrap().is_err());
        assert!(parse("unset a-b").unwrap().is_err());
    }

    /// Covers the case: fc forms are read.
    #[test]
    fn fc_forms_are_read() {
        assert_eq!(read("fc"), Command::Fc(FcArgs::default()));
        let Command::Fc(list) = read("fc -l -n -5 -1") else {
            panic!("fc");
        };
        assert!(list.list && list.no_numbers);
        assert_eq!(
            (list.first.as_deref(), list.last.as_deref()),
            (Some("-5"), Some("-1"))
        );
        let Command::Fc(rerun) = read("fc -s a=b git") else {
            panic!("fc");
        };
        assert_eq!(rerun.substitution, Some(("a".to_owned(), "b".to_owned())));
        assert_eq!(rerun.first.as_deref(), Some("git"));
        let Command::Fc(edit) = read("fc -e nano 3") else {
            panic!("fc");
        };
        assert_eq!(edit.editor.as_deref(), Some("nano"));
        assert!(parse("fc -e").unwrap().is_err());
        assert!(parse("fc 1 2 3").unwrap().is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
