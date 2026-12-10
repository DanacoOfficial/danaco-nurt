// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::builtins::declare
// Responsibility:   The builtins that declare variables: export, readonly, local, declare and unset.
// Dependencies:     expand, shell, vars
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The builtins that declare variables: `export`, `readonly`, `local`,
//! `declare` and `unset`.

use std::collections::BTreeMap;

use super::{
    assign_array_text, assign_reference, invalid_option, is_array_assignment, print_usage,
    split_assignment, split_reference,
};
use crate::dialect::Dialect;
use crate::expand::{arithmetic, quote_for_reuse};
use crate::flow::{Flow, Interrupt};
use crate::runtime::shell::Shell;
use crate::vars::{Value, Variable, is_valid_name};

/// Which builtin runs the shared logic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Declare,
    Local,
    Export,
    Readonly,
}

/// The attributes that the options ask for. `Some(true)` adds an attribute and
/// `Some(false)` removes it.
#[derive(Debug, Default)]
struct Wanted {
    array: bool,
    assoc: bool,
    integer: Option<bool>,
    lower: Option<bool>,
    upper: Option<bool>,
    capitalize: Option<bool>,
    readonly: Option<bool>,
    export: Option<bool>,
    nameref: Option<bool>,
    trace: Option<bool>,
    global: bool,
    functions: bool,
    function_names: bool,
    print: bool,
}

impl Wanted {
    /// Returns whether any attribute is requested.
    fn any_attribute(&self) -> bool {
        self.array
            || self.assoc
            || self.integer.is_some()
            || self.lower.is_some()
            || self.upper.is_some()
            || self.capitalize.is_some()
            || self.readonly.is_some()
            || self.export.is_some()
            || self.nameref.is_some()
            || self.trace.is_some()
    }

    /// Returns whether the variable matches the requested attributes.
    fn matches(&self, variable: &Variable) -> bool {
        let value = variable.value.as_ref();
        (!self.array || matches!(value, Some(Value::Indexed(_))))
            && (!self.assoc || matches!(value, Some(Value::Assoc(_))))
            && self.integer.is_none_or(|on| on == variable.integer)
            && self.lower.is_none_or(|on| on == variable.lower)
            && self.upper.is_none_or(|on| on == variable.upper)
            && self.capitalize.is_none_or(|on| on == variable.capitalize)
            && self.readonly.is_none_or(|on| on == variable.readonly)
            && self.export.is_none_or(|on| on == variable.exported)
            && self.nameref.is_none_or(|on| on == variable.nameref)
            && self.trace.is_none_or(|on| on == variable.trace)
    }
}

/// Parses the requested attributes and returns the remaining arguments.
fn parse_wanted(args: &[String], mode: Mode) -> Result<(Wanted, &[String]), String> {
    let mut wanted = Wanted::default();
    let mut index = 0;
    while let Some(argument) = args.get(index) {
        if argument == "--" {
            index += 1;
            break;
        }
        let (sign, letters) = match argument.split_at_checked(1) {
            Some(("-", letters)) => (true, letters),
            Some(("+", letters)) => (false, letters),
            _ => break,
        };
        if letters.is_empty() {
            break;
        }
        for letter in letters.chars() {
            match letter {
                'a' => wanted.array = sign,
                'A' => wanted.assoc = sign,
                'i' => wanted.integer = Some(sign),
                'l' => wanted.lower = Some(sign),
                'u' => wanted.upper = Some(sign),
                'c' => wanted.capitalize = Some(sign),
                'r' => wanted.readonly = Some(sign),
                'x' => wanted.export = Some(sign),
                'n' => {
                    if mode == Mode::Export {
                        wanted.export = Some(false);
                    } else {
                        wanted.nameref = Some(sign);
                    }
                }
                't' => wanted.trace = Some(sign),
                'g' => wanted.global = sign,
                'f' => wanted.functions = sign,
                'F' => {
                    wanted.functions = sign;
                    wanted.function_names = sign;
                }
                'p' => wanted.print = sign,
                other => {
                    return Err(format!(
                        "{}{other}: invalid option",
                        if sign { '-' } else { '+' }
                    ));
                }
            }
        }
        index += 1;
    }
    Ok((wanted, args.get(index..).unwrap_or_default()))
}

/// Quotes the text with double quotes.
fn double_quote(text: &str) -> String {
    let mut result = String::from("\"");
    for c in text.chars() {
        if matches!(c, '"' | '\\' | '$' | '`') {
            result.push('\\');
        }
        result.push(c);
    }
    result.push('"');
    result
}

/// Quotes the value of the variable for the listing.
fn quote_value(text: &str) -> String {
    if text.chars().any(char::is_control) {
        quote_for_reuse(text)
    } else {
        double_quote(text)
    }
}

/// Quotes the key of the array when it is required.
fn quote_key(key: &str) -> String {
    if key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        key.to_owned()
    } else {
        double_quote(key)
    }
}

/// Returns the attribute letters of a variable in the order of `declare -p`.
fn attribute_letters(variable: &Variable) -> String {
    let mut letters = String::new();
    match variable.value {
        Some(Value::Indexed(_)) => letters.push('a'),
        Some(Value::Assoc(_)) => letters.push('A'),
        _ => {}
    }
    for (letter, on) in [
        ('i', variable.integer),
        ('n', variable.nameref),
        ('r', variable.readonly),
        ('t', variable.trace),
        ('x', variable.exported),
        ('c', variable.capitalize),
        ('l', variable.lower),
        ('u', variable.upper),
    ] {
        if on {
            letters.push(letter);
        }
    }
    letters
}

/// Writes the declaration of a variable as `declare -p` prints it.
pub(crate) fn declaration(name: &str, variable: &Variable) -> String {
    let letters = attribute_letters(variable);
    let flags = if letters.is_empty() {
        "--".to_owned()
    } else {
        format!("-{letters}")
    };
    match &variable.value {
        None => format!("declare {flags} {name}"),
        Some(Value::Indexed(map)) if variable.unassigned && map.is_empty() => {
            format!("declare {flags} {name}")
        }
        Some(Value::Assoc(pairs)) if variable.unassigned && pairs.is_empty() => {
            format!("declare {flags} {name}")
        }
        Some(Value::Scalar(text)) => format!("declare {flags} {name}={}", quote_value(text)),
        Some(Value::Indexed(map)) => {
            let items: Vec<String> = map
                .iter()
                .map(|(index, text)| format!("[{index}]={}", quote_value(text)))
                .collect();
            format!("declare {flags} {name}=({})", items.join(" "))
        }
        Some(Value::Assoc(pairs)) => {
            let items: Vec<String> = crate::vars::assoc_in_order(pairs)
                .into_iter()
                .map(|(key, text)| format!("[{}]={}", quote_key(key), quote_value(text)))
                .collect();
            format!("declare {flags} {name}=({} )", items.join(" "))
        }
    }
}

/// Returns the line of `declare -p` for a variable that the shell computes
/// when it is read, such as `RANDOM`.
fn special_declaration(shell: &mut Shell, name: &str) -> Option<String> {
    let integer = matches!(
        name,
        "RANDOM" | "SRANDOM" | "SECONDS" | "BASHPID" | "HISTCMD"
    );
    let plain = matches!(
        name,
        "LINENO" | "EPOCHSECONDS" | "EPOCHREALTIME" | "BASH_COMMAND" | "BASH_SUBSHELL"
    );
    if integer || plain {
        let value = shell.state.get_var(name).unwrap_or_default();
        let flags = if integer { "-i" } else { "--" };
        return Some(format!("declare {flags} {name}={}", quote_value(&value)));
    }
    match name {
        "FUNCNAME" => Some("declare -a FUNCNAME".to_owned()),
        _ => None,
    }
}

/// Prints a function: its listing, or with `names_only` its name; `in_list`
/// is set when all functions are listed, which gives the form `declare -f NAME`.
pub(crate) fn print_function(shell: &Shell, name: &str, names_only: bool, in_list: bool) -> bool {
    let Some(body) = shell.functions.get(name) else {
        return false;
    };
    if names_only {
        if in_list {
            shell.out(&format!("declare -f {name}\n"));
        } else {
            shell.out(&format!("{name}\n"));
        }
    } else {
        shell.out(&format!(
            "{}\n",
            crate::format::function_listing(name, body)
        ));
    }
    true
}

/// The variables that bash computes when they are read, with the line that
/// `declare -p` prints for them while the shell holds no value of its own.
const COMPUTED_DECLARATIONS: &[(&str, &str)] = &[
    ("BASHPID", "declare -i BASHPID"),
    ("BASH_ALIASES", "declare -A BASH_ALIASES=()"),
    ("BASH_ARGV0", "declare -- BASH_ARGV0"),
    ("BASH_CMDS", "declare -A BASH_CMDS=()"),
    ("BASH_COMMAND", "declare -- BASH_COMMAND"),
    ("BASH_LINENO", "declare -a BASH_LINENO=()"),
    ("BASH_MONOSECONDS", "declare -- BASH_MONOSECONDS"),
    ("BASH_SOURCE", "declare -a BASH_SOURCE=()"),
    ("BASH_SUBSHELL", "declare -- BASH_SUBSHELL"),
    ("DIRSTACK", "declare -a DIRSTACK=()"),
    ("EPOCHREALTIME", "declare -- EPOCHREALTIME"),
    ("EPOCHSECONDS", "declare -- EPOCHSECONDS"),
    ("FUNCNAME", "declare -a FUNCNAME"),
    ("HISTCMD", "declare -i HISTCMD"),
    ("LINENO", "declare -- LINENO"),
    ("RANDOM", "declare -i RANDOM"),
    ("SECONDS", "declare -- SECONDS"),
    ("SRANDOM", "declare -i SRANDOM"),
];

/// Lists the variables as the options select; `declare -p` of bash adds the
/// computed variables.
fn list_variables(shell: &Shell, wanted: &Wanted, mode: Mode) {
    let mut names = shell.state.vars.names();
    names.sort();
    let mut computed: Vec<(String, String)> = Vec::new();
    if shell.state.dialect == Dialect::Bash
        && mode == Mode::Declare
        && wanted.print
        && !wanted.any_attribute()
    {
        for (name, line) in COMPUTED_DECLARATIONS {
            if !names.iter().any(|known| known == name) {
                computed.push(((*name).to_owned(), (*line).to_owned()));
            }
        }
        if !names.iter().any(|known| known == "_") {
            computed.push((
                "_".to_owned(),
                format!("declare -- _={}", quote_value(&shell.state.last_argument)),
            ));
        }
    }
    names.extend(computed.iter().map(|(name, _)| name.clone()));
    names.sort();
    for name in names {
        if let Some((_, line)) = computed.iter().find(|(known, _)| *known == name) {
            shell.out(&format!("{line}\n"));
            continue;
        }
        let Some(variable) = shell.state.vars.snapshot(&name) else {
            continue;
        };
        let wanted_here = match mode {
            Mode::Export => variable.exported,
            Mode::Readonly => variable.readonly,
            _ => true,
        };
        if !wanted_here || !wanted.matches(&variable) {
            continue;
        }
        if shell.state.dialect == Dialect::Sh && matches!(mode, Mode::Export | Mode::Readonly) {
            // dash lists them as `export NAME='value'`.
            let word = if mode == Mode::Export {
                "export"
            } else {
                "readonly"
            };
            match variable.value.as_ref().and_then(Value::scalar) {
                Some(text) => shell.out(&format!(
                    "{word} {name}='{}'\n",
                    text.replace('\'', "'\\''")
                )),
                None => shell.out(&format!("{word} {name}\n")),
            }
            continue;
        }
        if mode == Mode::Declare && !wanted.print && !wanted.any_attribute() {
            shell.out(&format!("{}\n", declaration_plain(&name, &variable)));
        } else {
            shell.out(&format!("{}\n", declaration(&name, &variable)));
        }
    }
}

/// The form of `declare` without options: `name=value`.
pub(crate) fn declaration_plain(name: &str, variable: &Variable) -> String {
    match &variable.value {
        None => name.to_owned(),
        Some(Value::Scalar(text)) => format!("{name}={}", plain_quote(text)),
        Some(Value::Indexed(map)) => {
            let items: Vec<String> = map
                .iter()
                .map(|(index, text)| format!("[{index}]={}", double_quote(text)))
                .collect();
            format!("{name}=({})", items.join(" "))
        }
        Some(Value::Assoc(pairs)) => {
            let items: Vec<String> = crate::vars::assoc_in_order(pairs)
                .into_iter()
                .map(|(key, text)| format!("[{}]={}", quote_key(key), double_quote(text)))
                .collect();
            format!("{name}=({} )", items.join(" "))
        }
    }
}

/// Quotes a value as `set` and `declare` print it: bare when it is safe.
pub(crate) fn plain_quote(text: &str) -> String {
    if !text.is_empty()
        && text.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(
                    c,
                    '_' | '-' | '.' | '/' | ':' | '@' | '%' | '+' | ',' | '=' | '^' | '~'
                )
        })
    {
        text.to_owned()
    } else {
        quote_for_reuse(text)
    }
}

/// Applies the requested attributes to the variable.
fn apply_attributes(shell: &mut Shell, name: &str, wanted: &Wanted, early: bool) {
    let variable = shell.state.vars.attributes_mut(name);
    if early {
        if let Some(on) = wanted.integer {
            variable.integer = on;
        }
        if let Some(on) = wanted.lower {
            variable.lower = on;
            if on {
                variable.upper = false;
            }
        }
        if let Some(on) = wanted.upper {
            variable.upper = on;
            if on {
                variable.lower = false;
            }
        }
        if let Some(on) = wanted.capitalize {
            variable.capitalize = on;
        }
        if let Some(on) = wanted.trace {
            variable.trace = on;
        }
        if let Some(on) = wanted.export {
            variable.exported = on;
        }
        if wanted.array && variable.value.is_none() {
            variable.value = Some(Value::Indexed(BTreeMap::new()));
            variable.unassigned = true;
        } else if wanted.array
            && let Some(Value::Scalar(text)) = variable.value.clone()
        {
            let mut map = BTreeMap::new();
            map.insert(0, text);
            variable.value = Some(Value::Indexed(map));
        }
        if wanted.assoc {
            match variable.value.clone() {
                Some(Value::Assoc(_)) => {}
                Some(Value::Scalar(text)) => {
                    variable.value = Some(Value::Assoc(vec![("0".to_owned(), text)]));
                }
                Some(Value::Indexed(map)) => {
                    variable.value = Some(Value::Assoc(
                        map.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
                    ));
                }
                None => {
                    variable.value = Some(Value::Assoc(Vec::new()));
                    variable.unassigned = true;
                }
            }
        }
    } else if let Some(on) = wanted.readonly {
        variable.readonly = on;
    }
}

/// Shared body of `declare`, `typeset`, `local`, `readonly` and `export`.
#[allow(
    clippy::cognitive_complexity,
    reason = "the function handles the options and the operands of the declaration builtins one after another"
)]
/// Runs the shared part of the declare builtins.
fn declare_core(shell: &mut Shell, name: &str, args: &[String], mode: Mode) -> Flow<i32> {
    if mode == Mode::Local && shell.frames.is_empty() {
        shell.builtin_error(name, "can only be used in a function");
        return Ok(1);
    }
    let (mut wanted, rest) = match parse_wanted(args, mode) {
        Ok(parsed) => parsed,
        Err(message) => {
            shell.builtin_error(name, &message);
            print_usage(shell, name);
            return Ok(2);
        }
    };
    match mode {
        Mode::Export if wanted.export.is_none() => wanted.export = Some(true),
        Mode::Readonly => wanted.readonly = Some(true),
        _ => {}
    }
    if wanted.functions {
        return Ok(declare_functions(shell, name, &wanted, rest, mode));
    }
    if rest.is_empty() {
        if mode != Mode::Local {
            list_variables(shell, &wanted, mode);
        }
        return Ok(0);
    }
    if wanted.print {
        let mut status = 0;
        for argument in rest {
            match shell.state.vars.snapshot(argument) {
                Some(variable) => shell.out(&format!("{}\n", declaration(argument, &variable))),
                None => {
                    if let Some(text) = special_declaration(shell, argument) {
                        shell.out(&format!("{text}\n"));
                    } else {
                        shell.builtin_error(name, &format!("{argument}: not found"));
                        status = 1;
                    }
                }
            }
        }
        return Ok(status);
    }
    let local = mode == Mode::Local
        || (mode == Mode::Declare && !wanted.global && !shell.frames.is_empty());
    let mut status = 0;
    for argument in rest {
        if mode == Mode::Local && argument == "-" {
            // `local -` restores the options of the shell when the function returns.
            let options = shell.state.options.clone();
            if let Some(frame) = shell.frames.last_mut() {
                frame.saved_options = Some(options);
            }
            continue;
        }
        let (reference, append, value) = split_assignment(argument);
        let (variable_name, subscript) = split_reference(reference);
        if !is_valid_name(variable_name) || (subscript.is_some() && value.is_none()) {
            shell.builtin_error(name, &format!("`{argument}': not a valid identifier"));
            status = 1;
            continue;
        }
        if local
            && !shell.state.vars.is_local(variable_name)
            && shell
                .state
                .vars
                .get(variable_name)
                .is_some_and(|variable| variable.readonly)
        {
            shell.builtin_error(name, &format!("{variable_name}: readonly variable"));
            status = 1;
            continue;
        }
        if local && !shell.state.vars.is_local(variable_name) {
            shell.state.vars.declare_local(variable_name);
        }
        let variable_name = variable_name.to_owned();
        if value.is_some()
            && shell
                .state
                .vars
                .get(&variable_name)
                .is_some_and(|variable| variable.readonly)
        {
            // `declare` and `local` name the builtin in the message; `export`
            // and `readonly` do not.
            if matches!(mode, Mode::Export | Mode::Readonly) {
                shell.error(&format!("{variable_name}: readonly variable"));
            } else {
                shell.builtin_error(name, &format!("{variable_name}: readonly variable"));
            }
            status = 1;
            continue;
        }
        let kind = shell
            .state
            .vars
            .get(&variable_name)
            .and_then(|existing| existing.value.as_ref())
            .map(|value| match value {
                Value::Scalar(_) => 's',
                Value::Indexed(_) => 'i',
                Value::Assoc(_) => 'a',
            });
        if wanted.assoc && kind == Some('i') {
            shell.builtin_error(
                name,
                &format!("{variable_name}: cannot convert indexed to associative array"),
            );
            status = 1;
            continue;
        }
        if wanted.array && kind == Some('a') {
            shell.builtin_error(
                name,
                &format!("{variable_name}: cannot convert associative to indexed array"),
            );
            status = 1;
            continue;
        }
        if wanted.nameref == Some(true) && value == Some(variable_name.as_str()) {
            shell.builtin_error(
                name,
                &format!("{variable_name}: nameref variable self references not allowed"),
            );
            status = 1;
            continue;
        }
        apply_attributes(shell, &variable_name, &wanted, true);
        if let Some(text) = value {
            let assigned = if is_array_assignment(argument) {
                assign_array_text(shell, argument)?
            } else if wanted.nameref == Some(true) {
                shell
                    .state
                    .vars
                    .set_value(&variable_name, Value::Scalar(text.to_owned()))
                    .is_ok()
            } else {
                assign_reference(shell, reference, text.to_owned(), append)?
            };
            if !assigned {
                status = 1;
            }
        }
        if wanted.nameref == Some(true) {
            shell.state.vars.attributes_mut(&variable_name).nameref = true;
        } else if wanted.nameref == Some(false) {
            shell.state.vars.attributes_mut(&variable_name).nameref = false;
        }
        apply_attributes(shell, &variable_name, &wanted, false);
    }
    Ok(status)
}

/// Declares or lists the functions.
fn declare_functions(
    shell: &mut Shell,
    name: &str,
    wanted: &Wanted,
    rest: &[String],
    mode: Mode,
) -> i32 {
    if mode == Mode::Export {
        let mut status = 0;
        for function in rest {
            if !shell.functions.contains_key(function) {
                shell.builtin_error(name, &format!("{function}: not a function"));
                status = 1;
            } else if wanted.export == Some(false) {
                shell.exported_functions.remove(function);
            } else {
                shell.exported_functions.insert(function.clone());
            }
        }
        return status;
    }
    if mode == Mode::Readonly && !rest.is_empty() {
        let mut status = 0;
        for function in rest {
            if shell.functions.contains_key(function) {
                shell.readonly_functions.insert(function.clone());
            } else {
                shell.builtin_error(name, &format!("{function}: not a function"));
                status = 1;
            }
        }
        return status;
    }
    if rest.is_empty() {
        let mut names: Vec<String> = shell.functions.keys().cloned().collect();
        names.sort();
        for function in names {
            if mode == Mode::Readonly && !shell.readonly_functions.contains(&function) {
                continue;
            }
            print_function(shell, &function, wanted.function_names, true);
        }
        return 0;
    }
    let mut status = 0;
    for function in rest {
        if !print_function(shell, function, wanted.function_names, false) {
            status = 1;
        }
    }
    status
}

/// The builtin `export`.
pub(crate) fn export(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    declare_core(shell, name, args, Mode::Export)
}

/// The builtin `readonly`.
pub(crate) fn readonly(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    declare_core(shell, name, args, Mode::Readonly)
}

/// The builtin `local`.
pub(crate) fn local(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    declare_core(shell, name, args, Mode::Local)
}

/// The builtins `declare` and `typeset`.
pub(crate) fn declare(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    declare_core(shell, name, args, Mode::Declare)
}

/// The builtin `unset`.
#[allow(
    clippy::cognitive_complexity,
    reason = "the function handles the cases of the syntax or of the command one after another"
)]
/// Runs the unset builtin.
pub(crate) fn unset(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let mut functions = false;
    let mut namerefs = false;
    let mut variables_only = false;
    let mut index = 0;
    while let Some(argument) = args.get(index) {
        if argument == "--" {
            index += 1;
            break;
        }
        let Some(letters) = argument.strip_prefix('-') else {
            break;
        };
        if letters.is_empty() {
            break;
        }
        for letter in letters.chars() {
            match letter {
                'f' => functions = true,
                'v' => {
                    functions = false;
                    variables_only = true;
                }
                'n' => {
                    functions = false;
                    namerefs = true;
                }
                other => return Ok(invalid_option(shell, name, other)),
            }
        }
        index += 1;
    }
    let mut status = 0;
    for argument in args.get(index..).unwrap_or_default() {
        if functions {
            if shell.readonly_functions.contains(argument) {
                shell.builtin_error(
                    name,
                    &format!("{argument}: cannot unset: readonly function"),
                );
                status = 1;
                continue;
            }
            shell.functions.remove(argument);
            shell.function_sources.remove(argument);
            shell.exported_functions.remove(argument);
            continue;
        }
        let (variable_name, subscript) = split_reference(argument);
        if namerefs
            && subscript.is_none()
            && shell
                .state
                .vars
                .snapshot(variable_name)
                .is_some_and(|variable| variable.nameref)
        {
            // `unset -n` removes the name reference, not its target.
            if let Err(message) = shell.state.vars.unset_exact(variable_name) {
                shell.builtin_error(name, &message);
                status = 1;
            }
            continue;
        }
        if !is_valid_name(variable_name) {
            if variables_only || shell.state.dialect != Dialect::Bash {
                shell.builtin_error(name, &format!("`{argument}': not a valid identifier"));
                status = 1;
            } else {
                // Without `-v` bash takes a name that is no identifier for
                // the name of a function and succeeds when there is none.
                shell.functions.remove(argument);
                shell.function_sources.remove(argument);
                shell.exported_functions.remove(argument);
            }
            continue;
        }
        match subscript {
            Some(sub) if sub == "@" || sub == "*" => {
                let emptied = match shell
                    .state
                    .vars
                    .get(variable_name)
                    .and_then(|variable| variable.value.as_ref())
                {
                    Some(Value::Indexed(_)) => Some(Value::Indexed(BTreeMap::new())),
                    Some(Value::Assoc(_)) => Some(Value::Assoc(Vec::new())),
                    _ => None,
                };
                // The elements go and the array stays.
                if let Some(empty) = emptied {
                    if let Err(message) = shell.state.vars.set_value(variable_name, empty) {
                        shell.builtin_error(name, &message);
                        status = 1;
                    }
                } else if let Err(message) = shell.state.vars.unset(variable_name) {
                    shell.builtin_error(name, &message);
                    status = 1;
                }
            }
            Some(sub) => {
                let assoc = matches!(
                    shell
                        .state
                        .vars
                        .get(variable_name)
                        .and_then(|variable| variable.value.as_ref()),
                    Some(Value::Assoc(_))
                );
                let result = if assoc {
                    shell.state.vars.unset_element(variable_name, None, sub)
                } else {
                    let mut position = match arithmetic(shell, sub) {
                        Ok(position) => position,
                        Err(Interrupt::Discard(_)) => {
                            status = 1;
                            continue;
                        }
                        Err(other) => return Err(other),
                    };
                    if position < 0 {
                        position += shell.state.vars.max_index(variable_name).unwrap_or(-1) + 1;
                    }
                    shell
                        .state
                        .vars
                        .unset_element(variable_name, Some(position), "")
                };
                if let Err(message) = result {
                    shell.builtin_error(name, &message);
                    status = 1;
                }
            }
            None => {
                if !shell.state.vars.is_set(variable_name)
                    && shell.functions.contains_key(variable_name)
                    && shell.state.dialect == Dialect::Bash
                {
                    shell.functions.remove(variable_name);
                    shell.function_sources.remove(variable_name);
                    shell.exported_functions.remove(variable_name);
                } else if let Err(message) = shell.state.vars.unset(variable_name) {
                    shell.builtin_error(name, &message);
                    status = 1;
                }
            }
        }
    }
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::{declaration, plain_quote, quote_value};
    use crate::vars::{Value, Variable};
    use std::collections::BTreeMap;

    /// Covers the case: writes declarations as declare p does.
    #[test]
    fn writes_declarations_as_declare_p_does() {
        let scalar = Variable::scalar("a b", true);
        assert_eq!(declaration("x", &scalar), "declare -x x=\"a b\"");
        let mut map = BTreeMap::new();
        map.insert(0, "one".to_owned());
        map.insert(2, "two".to_owned());
        let array = Variable {
            value: Some(Value::Indexed(map)),
            readonly: true,
            ..Variable::default()
        };
        assert_eq!(
            declaration("a", &array),
            "declare -ar a=([0]=\"one\" [2]=\"two\")"
        );
        let assoc = Variable {
            value: Some(Value::Assoc(vec![("k".to_owned(), "v".to_owned())])),
            ..Variable::default()
        };
        assert_eq!(declaration("m", &assoc), "declare -A m=([k]=\"v\" )");
        let unset = Variable {
            integer: true,
            ..Variable::default()
        };
        assert_eq!(declaration("n", &unset), "declare -i n");
        assert_eq!(
            declaration("p", &Variable::scalar("v", false)),
            "declare -- p=\"v\""
        );
    }

    /// Covers the case: quotes values for printing.
    #[test]
    fn quotes_values_for_printing() {
        assert_eq!(quote_value("a\"b$c"), "\"a\\\"b\\$c\"");
        assert_eq!(quote_value("a\nb"), "$'a\\nb'");
        assert_eq!(plain_quote("simple-1.0"), "simple-1.0");
        assert_eq!(plain_quote("two words"), "'two words'");
        assert_eq!(plain_quote(""), "''");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
