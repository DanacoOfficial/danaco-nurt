// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::builtins
// Responsibility:   The table of builtin commands and the helpers that they share.
// Dependencies:     basic, control, declare, jobs, printf, read, set
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The table of builtin commands and the helpers that they share.

mod basic;
mod bind;
mod complete;
mod control;
mod declare;
mod help;
mod history;
mod jobcontrol;
mod printf;
mod read;
mod set;
mod testcmd;

use crate::dialect::Dialect;
use crate::expand::{assign_element, assign_scalar};
use crate::flow::Flow;
use crate::runtime::shell::Shell;
use crate::vars::is_valid_name;

pub(crate) use jobcontrol::state_text;
pub(crate) use set::{
    SHOPT_NAMES, bashopts_text, import_bashopts, import_shellopts, option_enabled, shellopts_text,
};

/// The function that implements a builtin: the shell, the name that was used
/// and the arguments after the name.
pub(crate) type BuiltinFn = fn(&mut Shell, &str, &[String]) -> Flow<i32>;

/// A builtin command.
#[derive(Clone, Copy)]
pub(crate) struct Builtin {
    /// The implementation.
    pub(crate) run: BuiltinFn,
    /// Whether POSIX calls the command a special builtin.
    pub(crate) special: bool,
}

struct Entry {
    name: &'static str,
    run: BuiltinFn,
    special: bool,
    bash_only: bool,
}

macro_rules! table {
    ($($name:literal => $run:path, $special:literal, $bash:literal;)*) => {
        const TABLE: &[Entry] = &[
            $(Entry { name: $name, run: $run, special: $special, bash_only: $bash },)*
        ];
    };
}

table! {
    ":" => basic::colon, true, false;
    "true" => basic::true_command, false, false;
    "false" => basic::false_command, false, false;
    "echo" => basic::echo, false, false;
    "printf" => basic::printf_command, false, false;
    "pwd" => basic::pwd, false, false;
    "cd" => basic::cd, false, false;
    "exit" => basic::exit, true, false;
    "logout" => basic::exit, false, true;
    "return" => basic::return_command, true, false;
    "break" => basic::break_command, true, false;
    "continue" => basic::continue_command, true, false;
    "shift" => basic::shift, true, false;
    "times" => basic::times, true, false;
    "pushd" => basic::pushd, false, true;
    "popd" => basic::popd, false, true;
    "dirs" => basic::dirs, false, true;
    "let" => basic::let_command, false, true;
    "test" => testcmd::test, false, false;
    "[" => testcmd::bracket, false, false;
    "export" => declare::export, true, false;
    "readonly" => declare::readonly, true, false;
    "unset" => declare::unset, true, false;
    "local" => declare::local, false, false;
    "declare" => declare::declare, false, true;
    "typeset" => declare::declare, false, true;
    "set" => set::set, true, false;
    "shopt" => set::shopt, false, true;
    "getopts" => read::getopts, false, false;
    "read" => read::read, false, false;
    "mapfile" => read::mapfile, false, true;
    "readarray" => read::mapfile, false, true;
    "alias" => control::alias, false, false;
    "unalias" => control::unalias, false, false;
    "eval" => control::eval, true, false;
    "." => control::source, true, false;
    "source" => control::source, false, true;
    "exec" => control::exec, true, false;
    "command" => control::command, false, false;
    "builtin" => control::builtin, false, true;
    "type" => control::type_command, false, false;
    "hash" => control::hash, false, false;
    "trap" => control::trap, true, false;
    "umask" => control::umask, false, false;
    "ulimit" => control::ulimit, false, false;
    "enable" => control::enable, false, true;
    "help" => help::help, false, true;
    "caller" => control::caller, false, true;
    "history" => history::history, false, true;
    "fc" => history::fc, false, true;
    "wait" => jobcontrol::wait, false, false;
    "kill" => jobcontrol::kill, false, false;
    "jobs" => jobcontrol::jobs, false, false;
    "fg" => jobcontrol::fg, false, false;
    "bg" => jobcontrol::bg, false, false;
    "disown" => jobcontrol::disown, false, true;
    "suspend" => jobcontrol::suspend, false, true;
    "compgen" => complete::compgen, false, true;
    "complete" => complete::complete, false, true;
    "compopt" => complete::compopt, false, true;
    "bind" => bind::bind, false, true;
}

/// The builtins that do not print their help text for `--help`: they take
/// the word as an argument.
const NO_HELP: &[&str] = &["echo", ":", "true", "false", "test", "["];

/// Returns whether `--help` is among the leading options of a builtin.
fn asks_for_help(args: &[String]) -> bool {
    for argument in args {
        if argument == "--help" {
            return true;
        }
        if argument == "--" || argument == "-" || !argument.starts_with('-') {
            return false;
        }
    }
    false
}

/// Runs a builtin. In bash a builtin that gets `--help` among its options
/// prints its help text and returns the status 2.
pub(crate) fn invoke(found: &Builtin, shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    if shell.state.dialect == Dialect::Bash && asks_for_help(args) && !NO_HELP.contains(&name) {
        if name == "bind" && !shell.state.options.interactive {
            shell.builtin_error(name, "warning: line editing not enabled");
        }
        help::print_builtin_help(shell, name);
        return Ok(2);
    }
    (found.run)(shell, name, args)
}

/// Looks up a builtin by name for the dialect.
pub(crate) fn lookup(name: &str, dialect: Dialect) -> Option<Builtin> {
    TABLE
        .iter()
        .find(|entry| entry.name == name && (dialect == Dialect::Bash || !entry.bash_only))
        .map(|entry| Builtin {
            run: entry.run,
            special: entry.special,
        })
}

/// Returns the names of the builtins of the dialect, in table order.
pub(crate) fn names(dialect: Dialect) -> Vec<&'static str> {
    TABLE
        .iter()
        .filter(|entry| dialect == Dialect::Bash || !entry.bash_only)
        .map(|entry| entry.name)
        .collect()
}

/// Returns whether a builtin is a special builtin.
#[allow(
    dead_code,
    reason = "kept for the platform backends and the next stages of this module"
)]
pub(crate) fn is_special(name: &str, dialect: Dialect) -> bool {
    lookup(name, dialect).is_some_and(|builtin| builtin.special)
}

/// The reserved words of the shell.
pub(crate) const KEYWORDS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "case", "esac", "for", "select", "while", "until", "do",
    "done", "in", "function", "time", "{", "}", "!", "[[", "]]", "coproc",
];

/// Parses the leading options of a builtin: letters after one `-`, several
/// letters at once, ended by `--` or by the first word that is not an option.
///
/// Returns the letters in order and the remaining arguments, or the first
/// letter that is not in `allowed`.
pub(crate) fn parse_flags<'a>(
    args: &'a [String],
    allowed: &str,
) -> Result<(Vec<char>, &'a [String]), char> {
    let mut flags = Vec::new();
    let mut index = 0;
    while let Some(arg) = args.get(index) {
        if arg == "--" {
            index += 1;
            break;
        }
        let Some(letters) = arg.strip_prefix('-') else {
            break;
        };
        if letters.is_empty() {
            break;
        }
        for letter in letters.chars() {
            if !allowed.contains(letter) {
                return Err(letter);
            }
            flags.push(letter);
        }
        index += 1;
    }
    Ok((flags, args.get(index..).unwrap_or_default()))
}

/// Returns the usage text that bash prints for a builtin, or `None` when the
/// builtin has none.
pub(crate) fn usage_text(name: &str) -> Option<&'static str> {
    Some(match name {
        "set" => "set [-abefhkmnptuvxBCEHPT] [-o option-name] [--] [-] [arg ...]",
        "command" => "command [-pVv] command [arg ...]",
        "declare" | "typeset" => {
            "declare [-aAfFgiIlnrtux] [name[=value] ...] or declare -p [-aAfFilnrtux] [name ...]"
        }
        "local" => "local [option] name[=value] ...",
        "export" => "export [-fn] [name[=value] ...] or export -p",
        "readonly" => "readonly [-aAf] [name[=value] ...] or readonly -p",
        "unset" => "unset [-f] [-v] [-n] [name ...]",
        "read" => {
            "read [-Eers] [-a array] [-d delim] [-i text] [-n nchars] [-N nchars] [-p prompt] [-t timeout] [-u fd] [name ...]"
        }
        "." => ". [-p path] filename [arguments]",
        "source" => "source [-p path] filename [arguments]",
        "getopts" => "getopts optstring name [arg ...]",
        "cd" => "cd [-L|[-P [-e]]] [-@] [dir]",
        "pwd" => "pwd [-LP]",
        "printf" => "printf [-v var] format [arguments]",
        "eval" => "eval [arg ...]",
        "trap" => "trap [-lp] [[action] signal_spec ...]",
        "wait" => "wait [-fn] [-p var] [id ...]",
        "kill" => "kill [-s sigspec | -n signum | -sigspec] pid | jobspec ... or kill -l [sigspec]",
        "type" => "type [-afptP] name [name ...]",
        "hash" => "hash [-lr] [-p pathname] [-dt] [name ...]",
        "umask" => "umask [-p] [-S] [mode]",
        "alias" => "alias [-p] [name[=value] ... ]",
        "unalias" => "unalias [-a] name [name ...]",
        "mapfile" | "readarray" => {
            "mapfile [-d delim] [-n count] [-O origin] [-s count] [-t] [-u fd] [-C callback] [-c quantum] [array]"
        }
        "shopt" => "shopt [-pqsu] [-o] [optname ...]",
        "jobs" => "jobs [-lnprs] [jobspec ...] or jobs -x command [args]",
        "fg" => "fg [job_spec]",
        "bg" => "bg [job_spec ...]",
        "disown" => "disown [-h] [-ar] [jobspec ... | pid ...]",
        "pushd" => "pushd [-n] [+N | -N | dir]",
        "popd" => "popd [-n] [+N | -N]",
        "dirs" => "dirs [-clpv] [+N] [-N]",
        "exec" => "exec [-cl] [-a name] [command [argument ...]] [redirection ...]",
        "builtin" => "builtin [shell-builtin [arg ...]]",
        "enable" => "enable [-a] [-dnps] [-f filename] [name ...]",
        "ulimit" => "ulimit [-SHabcdefiklmnpqrstuvxPRT] [limit]",
        "caller" => "caller [expr]",
        "complete" => {
            "complete [-abcdefgjksuv] [-pr] [-DEI] [-o option] [-A action] [-G globpat] [-W wordlist] [-F function] [-C command] [-X filterpat] [-P prefix] [-S suffix] [name ...]"
        }
        "compgen" => {
            "compgen [-V varname] [-abcdefgjksuv] [-o option] [-A action] [-G globpat] [-W wordlist] [-F function] [-C command] [-X filterpat] [-P prefix] [-S suffix] [word]"
        }
        "compopt" => "compopt [-o|+o option] [-DEI] [name ...]",
        "bind" => {
            "bind [-lpsvPSVX] [-m keymap] [-f filename] [-q name] [-u name] [-r keyseq] [-x keyseq:shell-command] [keyseq:readline-function or readline-command]"
        }
        "history" => {
            "history [-c] [-d offset] [n] or history -anrw [filename] or history -ps arg [arg...]"
        }
        "fc" => "fc [-e ename] [-lnr] [first] [last] or fc -s [pat=rep] [command]",
        "help" => "help [-dms] [pattern ...]",
        _ => return None,
    })
}

/// Prints the line `name: usage: ...` that bash adds after a usage error; the
/// line has no program name and no line number in front of it.
pub(crate) fn print_usage(shell: &Shell, name: &str) {
    if shell.state.dialect != Dialect::Bash {
        return;
    }
    if let Some(text) = usage_text(name) {
        shell.err_text(&format!("{name}: usage: {text}\n"));
    }
}

/// Reports an option that a builtin does not know and returns the status 2.
pub(crate) fn invalid_option(shell: &Shell, name: &str, option: char) -> i32 {
    shell.builtin_error(name, &format!("-{option}: invalid option"));
    print_usage(shell, name);
    2
}

/// Splits `name=value` and `name+=value`. Returns the name, whether the
/// operator appends, and the value when there is an operator.
pub(crate) fn split_assignment(argument: &str) -> (&str, bool, Option<&str>) {
    match argument.find('=') {
        Some(index) => {
            let (name, value) = (&argument[..index], &argument[index + 1..]);
            match name.strip_suffix('+') {
                Some(base) => (base, true, Some(value)),
                None => (name, false, Some(value)),
            }
        }
        None => (argument, false, None),
    }
}

/// Splits a reference `name[subscript]` into the name and the subscript.
pub(crate) fn split_reference(reference: &str) -> (&str, Option<&str>) {
    if let Some(open) = reference.find('[')
        && let Some(subscript) = reference[open + 1..].strip_suffix(']')
    {
        return (&reference[..open], Some(subscript));
    }
    (reference, None)
}

/// Returns whether `reference` is a valid variable name, with or without a
/// subscript.
pub(crate) fn is_valid_reference(reference: &str) -> bool {
    let (name, _) = split_reference(reference);
    is_valid_name(name)
}

/// Assigns a value to `name` or to `name[subscript]`. Returns `false` after
/// printing an error.
pub(crate) fn assign_reference(
    shell: &mut Shell,
    reference: &str,
    value: String,
    append: bool,
) -> Flow<bool> {
    match split_reference(reference) {
        (name, Some(subscript)) => assign_element(shell, name, subscript, value, append),
        (name, None) => assign_scalar(shell, name, value, append),
    }
}

/// Assigns the text of a compound array assignment `name=(...)` or
/// `name+=(...)`. Returns `false` after printing an error.
pub(crate) fn assign_array_text(shell: &mut Shell, text: &str) -> Flow<bool> {
    let program = match crate::parser::parse(text, Dialect::Bash) {
        Ok(program) => program,
        Err(error) => {
            shell.error(&error.message);
            return Ok(false);
        }
    };
    let assignment = program
        .items
        .first()
        .and_then(|item| item.and_or.first.commands.first())
        .and_then(|command| match command {
            crate::ast::Command::Simple(simple) => simple.assignments.first().cloned(),
            _ => None,
        });
    match assignment {
        Some(assignment) => {
            let evaluated = shell.evaluate_assignment(&assignment)?;
            shell.perform_assignment(&evaluated)
        }
        None => Ok(false),
    }
}

/// Returns whether `text` has the form of a compound array assignment.
pub(crate) fn is_array_assignment(text: &str) -> bool {
    let (name, _, value) = split_assignment(text);
    is_valid_name(name) && value.is_some_and(|v| v.starts_with('(') && v.ends_with(')'))
}

#[cfg(test)]
mod tests {
    use super::{
        is_array_assignment, is_special, lookup, names, parse_flags, split_assignment,
        split_reference,
    };
    use crate::dialect::Dialect;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn finds_builtins_by_dialect() {
        assert!(lookup("echo", Dialect::Sh).is_some());
        assert!(lookup("declare", Dialect::Sh).is_none());
        assert!(lookup("declare", Dialect::Bash).is_some());
        assert!(lookup("nonesuch", Dialect::Bash).is_none());
        assert!(is_special("exit", Dialect::Sh));
        assert!(!is_special("echo", Dialect::Sh));
        assert!(names(Dialect::Bash).len() > names(Dialect::Sh).len());
    }

    #[test]
    fn parses_option_letters() {
        let args = strings(&["-ab", "-c", "word", "-d"]);
        let (flags, rest) = parse_flags(&args, "abc").unwrap();
        assert_eq!(flags, ['a', 'b', 'c']);
        assert_eq!(rest, ["word", "-d"]);
        let args = strings(&["--", "-a"]);
        let (flags, rest) = parse_flags(&args, "a").unwrap();
        assert!(flags.is_empty());
        assert_eq!(rest, ["-a"]);
        assert_eq!(parse_flags(&strings(&["-z"]), "ab"), Err('z'));
        let args = strings(&["-"]);
        assert_eq!(parse_flags(&args, "a").unwrap().1, ["-"]);
    }

    #[test]
    fn splits_assignments_and_references() {
        assert_eq!(split_assignment("a=1"), ("a", false, Some("1")));
        assert_eq!(split_assignment("a+=1"), ("a", true, Some("1")));
        assert_eq!(split_assignment("a"), ("a", false, None));
        assert_eq!(split_assignment("a=b=c"), ("a", false, Some("b=c")));
        assert_eq!(split_reference("a[1]"), ("a", Some("1")));
        assert_eq!(split_reference("a"), ("a", None));
        assert!(is_array_assignment("a=(1 2)"));
        assert!(!is_array_assignment("a=1"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
