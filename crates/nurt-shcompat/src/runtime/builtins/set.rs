// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::builtins::set
// Responsibility:   The builtins `set` and `shopt` and the options of the shell.
// Dependencies:     declare, shell, state
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The builtins `set` and `shopt` and the options of the shell.

use super::declare::declaration_plain;
use crate::dialect::Dialect;
use crate::flow::Flow;
use crate::runtime::shell::Shell;
use crate::state::Options;

/// The options of `set -o` in alphabetical order, with the letter of the
/// short form.
const OPTIONS: &[(&str, Option<char>)] = &[
    ("allexport", Some('a')),
    ("braceexpand", Some('B')),
    ("emacs", None),
    ("errexit", Some('e')),
    ("errtrace", Some('E')),
    ("functrace", Some('T')),
    ("hashall", Some('h')),
    ("histexpand", Some('H')),
    ("history", None),
    ("ignoreeof", None),
    ("interactive-comments", None),
    ("keyword", Some('k')),
    ("monitor", Some('m')),
    ("noclobber", Some('C')),
    ("noexec", Some('n')),
    ("noglob", Some('f')),
    ("nolog", None),
    ("notify", Some('b')),
    ("nounset", Some('u')),
    ("onecmd", Some('t')),
    ("physical", Some('P')),
    ("pipefail", None),
    ("posix", None),
    ("privileged", Some('p')),
    ("verbose", Some('v')),
    ("vi", None),
    ("xtrace", Some('x')),
];

/// The options of `shopt`.
pub(crate) const SHOPT_NAMES: &[&str] = &[
    "array_expand_once",
    "assoc_expand_once",
    "autocd",
    "bash_source_fullpath",
    "cdable_vars",
    "cdspell",
    "checkhash",
    "checkjobs",
    "checkwinsize",
    "cmdhist",
    "compat31",
    "compat32",
    "compat40",
    "compat41",
    "compat42",
    "compat43",
    "compat44",
    "complete_fullquote",
    "direxpand",
    "dirspell",
    "dotglob",
    "execfail",
    "expand_aliases",
    "extdebug",
    "extglob",
    "extquote",
    "failglob",
    "force_fignore",
    "globasciiranges",
    "globskipdots",
    "globstar",
    "gnu_errfmt",
    "histappend",
    "histreedit",
    "histverify",
    "hostcomplete",
    "huponexit",
    "inherit_errexit",
    "interactive_comments",
    "lastpipe",
    "lithist",
    "localvar_inherit",
    "localvar_unset",
    "login_shell",
    "mailwarn",
    "no_empty_cmd_completion",
    "nocaseglob",
    "nocasematch",
    "noexpand_translation",
    "nullglob",
    "patsub_replacement",
    "progcomp",
    "progcomp_alias",
    "promptvars",
    "restricted_shell",
    "shift_verbose",
    "sourcepath",
    "varredir_close",
    "xpg_echo",
];

/// Reads the value of the shell option.
fn read_option(options: &Options, name: &str) -> Option<bool> {
    Some(match name {
        "allexport" => options.allexport,
        "braceexpand" => options.braceexpand,
        "errexit" => options.errexit,
        "errtrace" => options.errtrace,
        "functrace" => options.functrace,
        "hashall" => options.hashall,
        "ignoreeof" => options.ignoreeof,
        "keyword" => options.keyword,
        "monitor" => options.monitor,
        "noclobber" => options.noclobber,
        "noexec" => options.noexec,
        "noglob" => options.noglob,
        "nounset" => options.nounset,
        "onecmd" => options.onecmd,
        "physical" => options.physical,
        "pipefail" => options.pipefail,
        "posix" => options.posix,
        "privileged" => options.privileged,
        "verbose" => options.verbose,
        "xtrace" => options.xtrace,
        "emacs" | "histexpand" | "history" | "interactive-comments" | "nolog" | "notify" | "vi" => {
            options.shopt(&format!("set:{name}"))
        }
        _ => return None,
    })
}

/// Returns the value of `SHELLOPTS`: the options of `set -o` that are on,
/// separated by colons.
pub(crate) fn shellopts_text(options: &Options) -> String {
    OPTIONS
        .iter()
        .filter(|(name, _)| read_option(options, name) == Some(true))
        .map(|(name, _)| *name)
        .collect::<Vec<_>>()
        .join(":")
}

/// Returns the value of `BASHOPTS`: the options of `shopt` that are on,
/// separated by colons.
pub(crate) fn bashopts_text(options: &Options) -> String {
    SHOPT_NAMES
        .iter()
        .filter(|name| options.shopt(name))
        .copied()
        .collect::<Vec<_>>()
        .join(":")
}

/// Turns on the options that a value of `SHELLOPTS` names, as a shell does with
/// the value that it inherits; unknown names are ignored.
pub(crate) fn import_shellopts(options: &mut Options, text: &str) {
    for name in text.split(':').filter(|name| !name.is_empty()) {
        let _ = write_option(options, name, true);
    }
}

/// Turns on the options that a value of `BASHOPTS` names; unknown names are
/// ignored.
pub(crate) fn import_bashopts(options: &mut Options, text: &str) {
    for name in text.split(':').filter(|name| SHOPT_NAMES.contains(name)) {
        options.set_shopt(name, true);
    }
}

/// Writes the value of the shell option.
fn write_option(options: &mut Options, name: &str, on: bool) -> bool {
    match name {
        "allexport" => options.allexport = on,
        "braceexpand" => options.braceexpand = on,
        "errexit" => options.errexit = on,
        "errtrace" => options.errtrace = on,
        "functrace" => options.functrace = on,
        "hashall" => options.hashall = on,
        "ignoreeof" => options.ignoreeof = on,
        "keyword" => options.keyword = on,
        "monitor" => options.monitor = on,
        "noclobber" => options.noclobber = on,
        "noexec" => options.noexec = on,
        "noglob" => options.noglob = on,
        "nounset" => options.nounset = on,
        "onecmd" => options.onecmd = on,
        "physical" => options.physical = on,
        "pipefail" => options.pipefail = on,
        "posix" => options.posix = on,
        "privileged" => options.privileged = on,
        "verbose" => options.verbose = on,
        "xtrace" => options.xtrace = on,
        "emacs" | "histexpand" | "history" | "interactive-comments" | "nolog" | "notify" | "vi" => {
            options.set_shopt(&format!("set:{name}"), on);
        }
        _ => return false,
    }
    true
}

/// Returns whether the option `name` of `set -o` is on; `None` when there is no
/// such option.
pub(crate) fn option_enabled(shell: &Shell, name: &str) -> Option<bool> {
    read_option(&shell.state.options, name)
}

/// Returns the name of the option for the letter.
fn option_for_letter(letter: char) -> Option<&'static str> {
    OPTIONS
        .iter()
        .find(|(_, short)| *short == Some(letter))
        .map(|(name, _)| *name)
}

/// The options that dash lists with `set -o`, in its order.
const DASH_OPTIONS: &[&str] = &[
    "errexit",
    "noglob",
    "ignoreeof",
    "interactive",
    "monitor",
    "noexec",
    "stdin",
    "xtrace",
    "verbose",
    "vi",
    "emacs",
    "noclobber",
    "allexport",
    "notify",
    "nounset",
    "nolog",
    "debug",
];

/// Lists the options in the form of dash: `-o` gives a heading and the names,
/// `+o` the commands that restore the settings.
fn print_dash_options(shell: &Shell, reusable: bool) {
    let options = &shell.state.options;
    if !reusable {
        shell.out("Current option settings\n");
    }
    for name in DASH_OPTIONS {
        let on = match *name {
            "interactive" => options.interactive,
            "stdin" => options.stdin_commands,
            "debug" => false,
            other => read_option(options, other).unwrap_or(false),
        };
        if reusable {
            shell.out(&format!("set {}o {name}\n", if on { '-' } else { '+' }));
        } else {
            shell.out(&format!("{name:<16}{}\n", if on { "on" } else { "off" }));
        }
    }
}

/// Prints the shell options.
fn print_options(shell: &Shell, reusable: bool) {
    if shell.state.dialect == Dialect::Sh {
        print_dash_options(shell, reusable);
        return;
    }
    for (name, _) in OPTIONS {
        let on = read_option(&shell.state.options, name).unwrap_or(false);
        if reusable {
            shell.out(&format!("set {}o {name}\n", if on { '-' } else { '+' }));
        } else {
            shell.out(&format!("{name:<15}\t{}\n", if on { "on" } else { "off" }));
        }
    }
}

/// The builtin `set`.
#[allow(
    clippy::cognitive_complexity,
    reason = "the function handles the forms of `set` one after another"
)]
/// Runs the set builtin.
pub(crate) fn set(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    if args.is_empty() {
        let mut names = shell.state.vars.names();
        names.sort();
        for variable_name in names {
            if let Some(variable) = shell.state.vars.snapshot(&variable_name)
                && variable.value.is_some()
            {
                shell.out(&format!(
                    "{}\n",
                    declaration_plain(&variable_name, &variable)
                ));
            }
        }
        // Bash lists the functions after the variables, except in POSIX mode.
        if shell.state.dialect == Dialect::Bash && !shell.state.options.posix {
            let mut functions: Vec<String> = shell.functions.keys().cloned().collect();
            functions.sort();
            for function in functions {
                super::declare::print_function(shell, &function, false, false);
            }
        }
        return Ok(0);
    }
    let mut positional: Option<Vec<String>> = None;
    let mut index = 0;
    while let Some(argument) = args.get(index) {
        if argument == "--" {
            positional = Some(args.get(index + 1..).unwrap_or_default().to_vec());
            break;
        }
        if argument == "-" {
            shell.state.options.xtrace = false;
            shell.state.options.verbose = false;
            if index + 1 < args.len() {
                positional = Some(args.get(index + 1..).unwrap_or_default().to_vec());
            }
            break;
        }
        let on = argument.starts_with('-');
        if (on || argument.starts_with('+')) && argument.len() > 1 {
            for letter in argument[1..].chars() {
                if letter == 'o' {
                    match args.get(index + 1) {
                        Some(option) if !option.starts_with('-') && !option.starts_with('+') => {
                            index += 1;
                            if !write_option(&mut shell.state.options, option, on) {
                                shell
                                    .builtin_error(name, &format!("{option}: invalid option name"));
                                return Ok(2);
                            }
                            if option == "posix" && shell.state.dialect == Dialect::Bash {
                                // Posix mode is mirrored in `POSIXLY_CORRECT`.
                                if on {
                                    shell
                                        .state
                                        .vars
                                        .set_scalar("POSIXLY_CORRECT", "y".to_owned())
                                        .ok();
                                } else {
                                    shell.state.vars.unset("POSIXLY_CORRECT").ok();
                                }
                            }
                        }
                        _ => print_options(shell, !on),
                    }
                } else if letter == 'r' {
                    // `set -r` makes the shell restricted; a restricted shell
                    // cannot turn the restriction off.
                    if on {
                        crate::runtime::entry::restrict(shell);
                    } else if shell.state.options.restricted {
                        shell.builtin_error(name, "+r: invalid option");
                        super::print_usage(shell, name);
                        return Ok(1);
                    }
                } else {
                    match option_for_letter(letter) {
                        Some(option) => {
                            write_option(&mut shell.state.options, option, on);
                        }
                        None => {
                            shell.builtin_error(
                                name,
                                &format!("{}{letter}: invalid option", if on { '-' } else { '+' }),
                            );
                            super::print_usage(shell, name);
                            return Ok(2);
                        }
                    }
                }
            }
            index += 1;
        } else {
            positional = Some(args.get(index..).unwrap_or_default().to_vec());
            break;
        }
    }
    if let Some(values) = positional {
        shell.state.positional = values;
    }
    Ok(0)
}

/// The builtin `shopt`.
#[allow(
    clippy::cognitive_complexity,
    reason = "the function handles the cases of the syntax or of the command one after another"
)]
/// Runs the shopt builtin.
pub(crate) fn shopt(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let mut set_on = false;
    let mut set_off = false;
    let mut quiet = false;
    let mut reusable = false;
    let mut option_mode = false;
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
                's' => set_on = true,
                'u' => set_off = true,
                'q' => quiet = true,
                'p' => reusable = true,
                'o' => option_mode = true,
                other => return Ok(super::invalid_option(shell, name, other)),
            }
        }
        index += 1;
    }
    let names = args.get(index..).unwrap_or_default();
    if set_on && set_off {
        shell.builtin_error(name, "cannot set and unset shell options simultaneously");
        return Ok(1);
    }
    let known = |option: &str| -> bool {
        if option_mode {
            OPTIONS.iter().any(|(candidate, _)| *candidate == option)
        } else {
            SHOPT_NAMES.contains(&option)
        }
    };
    let state_of = |shell: &Shell, option: &str| -> bool {
        if option_mode {
            read_option(&shell.state.options, option).unwrap_or(false)
        } else {
            shell.state.options.shopt(option)
        }
    };
    if names.is_empty() {
        let table: Vec<&str> = if option_mode {
            OPTIONS.iter().map(|(candidate, _)| *candidate).collect()
        } else {
            SHOPT_NAMES.to_vec()
        };
        let mut status = 0;
        for option in table {
            let on = state_of(shell, option);
            if (set_on && !on) || (set_off && on) {
                continue;
            }
            if !on {
                status = 1;
            }
            if quiet {
                continue;
            }
            shell.out(&shopt_line(option, on, reusable, option_mode, true));
        }
        return Ok(if set_on || set_off { 0 } else { status });
    }
    let mut status = 0;
    for option in names {
        if !known(option) {
            shell.builtin_error(name, &format!("{option}: invalid shell option name"));
            status = 1;
            continue;
        }
        if set_on || set_off {
            if option_mode {
                write_option(&mut shell.state.options, option, set_on);
            } else {
                shell.state.options.set_shopt(option, set_on);
            }
            continue;
        }
        let on = state_of(shell, option);
        if !on {
            status = 1;
        }
        if quiet {
            continue;
        }
        shell.out(&shopt_line(option, on, reusable, option_mode, false));
    }
    Ok(status)
}

/// Returns the line that `shopt` prints for an option: the table form, or with
/// `-p` the command that sets the option again. The table of the options of
/// `set` is narrower when the whole list is printed than for a named option.
fn shopt_line(option: &str, on: bool, reusable: bool, option_mode: bool, listing: bool) -> String {
    if reusable && option_mode {
        return format!("set {}o {option}\n", if on { '-' } else { '+' });
    }
    let state = if on { "on" } else { "off" };
    if reusable {
        format!("shopt -{} {option}\n", if on { 's' } else { 'u' })
    } else if option_mode && listing {
        format!("{option:<15}\t{state}\n")
    } else {
        format!("{option:<20}\t{state}\n")
    }
}

#[cfg(test)]
mod tests {
    use super::{OPTIONS, SHOPT_NAMES, option_for_letter, read_option, write_option};
    use crate::dialect::Dialect;
    use crate::state::Options;

    /// Covers the case: maps letters to option names.
    #[test]
    fn maps_letters_to_option_names() {
        assert_eq!(option_for_letter('e'), Some("errexit"));
        assert_eq!(option_for_letter('x'), Some("xtrace"));
        assert_eq!(option_for_letter('B'), Some("braceexpand"));
        assert_eq!(option_for_letter('z'), None);
    }

    /// Covers the case: reads and writes options.
    #[test]
    fn reads_and_writes_options() {
        let mut options = Options::new(Dialect::Bash);
        assert_eq!(read_option(&options, "errexit"), Some(false));
        assert!(write_option(&mut options, "errexit", true));
        assert_eq!(read_option(&options, "errexit"), Some(true));
        assert!(write_option(&mut options, "vi", true));
        assert_eq!(read_option(&options, "vi"), Some(true));
        assert!(!write_option(&mut options, "nonesuch", true));
        assert_eq!(read_option(&options, "nonesuch"), None);
    }

    /// Covers the case: every listed option is known.
    #[test]
    fn every_listed_option_is_known() {
        let options = Options::new(Dialect::Bash);
        for (name, _) in OPTIONS {
            assert!(read_option(&options, name).is_some(), "{name}");
        }
        let mut sorted = SHOPT_NAMES.to_vec();
        sorted.sort_unstable();
        assert_eq!(sorted, SHOPT_NAMES);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
