// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::interpreters
// Responsibility:   Dispatch of an invocation to the compatibility interpreter of its personality.
// Dependencies:     nurt_interp_host
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Dispatch of an invocation to the compatibility interpreter of its
//! personality.
//!
//! The executable starts as `sh`, `bash`, `cmd`, `pwsh`, `node`, `npm` or
//! `npx` when it is started under that name, when the variable
//! `NURT_PERSONALITY` names the interpreter or when the first argument is that
//! name (`nurt bash -c "echo hi"`). [`run_process`] is the whole entry point of
//! the executable; [`run_subcommand`] serves the same names when they arrive
//! through the library.

use std::ffi::OsString;
use std::io::Write;

use nurt_interp_host::{Invocation, Personality};

use crate::app::CliError;
use crate::exit;

/// Names of the interpreters that are subcommands, in the order of the
/// documentation.
pub const NAMES: &[&str] = &["sh", "bash", "cmd", "pwsh", "node", "npm", "npx"];

/// Cargo feature that links the interpreter of a subcommand name, or `None`
/// for a name that is not an interpreter.
#[must_use]
pub fn feature_of(name: &str) -> Option<&'static str> {
    match name {
        "sh" | "bash" => Some("sh"),
        "cmd" => Some("cmd"),
        "pwsh" => Some("pwsh"),
        "node" | "npm" | "npx" => Some("node"),
        _ => None,
    }
}

/// Whether this build links the interpreter of a subcommand name.
#[must_use]
#[allow(
    clippy::match_like_matches_macro,
    reason = "the arms depend on the features of the build"
)]
/// Returns whether the interpreter is linked into the program.
pub fn is_linked(name: &str) -> bool {
    match name {
        "sh" | "bash" => cfg!(feature = "sh"),
        "cmd" => cfg!(feature = "cmd"),
        "pwsh" => cfg!(feature = "pwsh"),
        "node" | "npm" | "npx" => cfg!(feature = "node"),
        _ => false,
    }
}

/// Runs the interpreter of the personality of the invocation and returns the
/// exit code of the interpreter.
///
/// # Errors
///
/// Returns [`CliError::Unavailable`] when this build does not link the
/// interpreter and a usage error for [`Personality::Nurt`], which has no
/// interpreter.
pub fn dispatch(invocation: Invocation) -> Result<i32, CliError> {
    match invocation.personality {
        Personality::Nurt => Err(CliError::Usage(
            "no interpreter is selected for `nurt`".to_owned(),
        )),
        Personality::Sh | Personality::Bash => run_sh(invocation),
        Personality::Cmd => run_cmd(invocation),
        Personality::Pwsh => run_pwsh(invocation),
        Personality::Node => run_node(invocation),
        Personality::Npm | Personality::Npx => run_npm(invocation),
    }
}

/// The error of an interpreter that this build does not link.
#[cfg(not(all(feature = "sh", feature = "cmd", feature = "pwsh", feature = "node")))]
fn unavailable(invocation: &Invocation) -> CliError {
    CliError::Unavailable(invocation.personality.name().to_owned())
}

/// Runs the shell interpreter.
fn run_sh(invocation: Invocation) -> Result<i32, CliError> {
    #[cfg(feature = "sh")]
    {
        Ok(nurt_shcompat::run(invocation))
    }
    #[cfg(not(feature = "sh"))]
    {
        Err(unavailable(&invocation))
    }
}

/// Runs the `cmd` personality and returns its exit code, logging the file changes it makes.
///
/// # Errors
///
/// Returns [`CliError::Unavailable`] when this build lacks the `cmd` feature.
fn run_cmd(invocation: Invocation) -> Result<i32, CliError> {
    #[cfg(feature = "cmd")]
    {
        Ok(nurt_cmd::run_with_changes(
            invocation,
            crate::cmd_changes::logged_changes(),
        ))
    }
    #[cfg(not(feature = "cmd"))]
    {
        Err(unavailable(&invocation))
    }
}

/// Runs the PowerShell interpreter.
fn run_pwsh(invocation: Invocation) -> Result<i32, CliError> {
    #[cfg(feature = "pwsh")]
    {
        Ok(nurt_ps::run(invocation))
    }
    #[cfg(not(feature = "pwsh"))]
    {
        Err(unavailable(&invocation))
    }
}

/// Runs the JavaScript interpreter.
fn run_node(invocation: Invocation) -> Result<i32, CliError> {
    #[cfg(feature = "node")]
    {
        Ok(nurt_nodehost::run(invocation))
    }
    #[cfg(not(feature = "node"))]
    {
        Err(unavailable(&invocation))
    }
}

/// Runs the `npm` personality and returns its exit code, logging the changes of a recognised project run.
///
/// # Errors
///
/// Returns [`CliError::Unavailable`] when this build lacks the `node` feature.
fn run_npm(invocation: Invocation) -> Result<i32, CliError> {
    #[cfg(feature = "node")]
    {
        let logged = nurt_npm::logged_project(&invocation)
            .map_or(crate::npm_log::NpmRun::Direct, |project| {
                crate::npm_log::run_logged(&invocation, &project)
            });
        if let crate::npm_log::NpmRun::Recorded(code) = logged {
            return Ok(code);
        }
        let code = nurt_npm::run(invocation);
        logged.finish();
        Ok(code)
    }
    #[cfg(not(feature = "node"))]
    {
        Err(unavailable(&invocation))
    }
}

/// Runs the subcommand `nurt <name> <args>` that arrives through the library.
///
/// # Errors
///
/// Returns the error of [`dispatch`].
pub fn run_subcommand(name: &str, args: &[String]) -> Result<u8, CliError> {
    let personality = Personality::from_name(std::ffi::OsStr::new(name))
        .filter(|personality| *personality != Personality::Nurt)
        .ok_or_else(|| CliError::Unavailable(name.to_owned()))?;
    let invocation = Invocation {
        personality,
        program: OsString::from(name),
        args: args.iter().map(OsString::from).collect(),
        raw_command_line: None,
    };
    let code = dispatch(invocation)?;
    Ok(u8::try_from(code & 0xFF).unwrap_or(exit::FAILURE))
}

/// Runs the executable for an invocation of an interpreter and returns the
/// exit code of the process.
///
/// A build without the interpreter prints "not available in this build" to
/// the error stream and returns the code of an unavailable subcommand.
#[must_use]
pub fn run_process(invocation: Invocation) -> i32 {
    match dispatch(invocation) {
        Ok(code) => code,
        Err(CliError::Unavailable(name)) => {
            writeln!(
                std::io::stderr(),
                "nurt: {name} is not available in this build"
            )
            .ok();
            i32::from(exit::UNAVAILABLE)
        }
        Err(CliError::Usage(message)) => {
            writeln!(std::io::stderr(), "nurt: {message}").ok();
            i32::from(exit::USAGE)
        }
        Err(CliError::Failure(message)) => {
            writeln!(std::io::stderr(), "nurt: {message}").ok();
            i32::from(exit::FAILURE)
        }
        Err(error) => {
            writeln!(std::io::stderr(), "nurt: {error:?}").ok();
            i32::from(exit::FAILURE)
        }
    }
}

/// Selects the interpreter for the running process: the personality chosen by
/// the program name and the variable `NURT_PERSONALITY`, or by the first
/// argument when the executable runs as `nurt`. `None` selects the language of
/// Nurt.
#[must_use]
pub fn select_for_process() -> Option<Invocation> {
    select(Invocation::from_process())
}

/// The interpreter that runs for an invocation, or `None` when the language
/// of Nurt answers.
///
/// A start as `sh`, `dash`, `ash` or `bash` in a build without the feature
/// `sh` stays with the language: its shell entry answers the names of the
/// shells. The other interpreters have no such entry and end with "not
/// available in this build".
#[must_use]
pub fn select(invocation: Invocation) -> Option<Invocation> {
    match invocation.personality {
        Personality::Nurt => invocation.subcommand_form(),
        Personality::Sh | Personality::Bash if !is_linked("sh") => None,
        _ => Some(invocation),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: every name has a feature and a personality.
    #[test]
    fn every_name_has_a_feature_and_a_personality() {
        for name in NAMES {
            assert!(feature_of(name).is_some(), "{name}");
            let personality = Personality::from_name(std::ffi::OsStr::new(name)).unwrap();
            assert_ne!(personality, Personality::Nurt, "{name}");
        }
        assert_eq!(feature_of("nurt"), None);
        assert_eq!(feature_of("powershell"), None);
        assert!(!is_linked("nurt"));
    }

    /// Covers the case: linking follows the features.
    #[test]
    fn linking_follows_the_features() {
        assert_eq!(is_linked("sh"), cfg!(feature = "sh"));
        assert_eq!(is_linked("bash"), cfg!(feature = "sh"));
        assert_eq!(is_linked("cmd"), cfg!(feature = "cmd"));
        assert_eq!(is_linked("pwsh"), cfg!(feature = "pwsh"));
        assert_eq!(is_linked("node"), cfg!(feature = "node"));
        assert_eq!(is_linked("npm"), cfg!(feature = "node"));
        assert_eq!(is_linked("npx"), cfg!(feature = "node"));
    }

    /// Builds the invocation from the words.
    fn invocation(words: &[&str]) -> Invocation {
        Invocation::from_arguments(words.iter().map(OsString::from), None, None)
    }

    /// Covers the case: the language keeps the names that are not interpreters.
    #[test]
    fn the_language_keeps_the_names_that_are_not_interpreters() {
        assert!(select(invocation(&["nurt", "find", "/"])).is_none());
        assert!(select(invocation(&["nurt"])).is_none());
        assert!(select(invocation(&["-bash"])).is_none());
    }

    /// Covers the case: a name or a first argument selects the interpreter.
    #[test]
    fn a_name_or_a_first_argument_selects_the_interpreter() {
        let by_name = select(invocation(&["/usr/bin/pwsh", "-c"])).unwrap();
        assert_eq!(by_name.personality, Personality::Pwsh);
        let by_argument = select(invocation(&["nurt", "npm", "run"])).unwrap();
        assert_eq!(by_argument.personality, Personality::Npm);
        assert_eq!(by_argument.args, [OsString::from("run")]);
    }

    /// Covers the case: the shell names stay with the language without the interpreter.
    #[test]
    fn the_shell_names_stay_with_the_language_without_the_interpreter() {
        for name in ["sh", "bash", "dash", "ash"] {
            let selected = select(invocation(&[name, "-c", "true"]));
            assert_eq!(selected.is_some(), cfg!(feature = "sh"), "{name}");
        }
    }

    /// Covers the case: the other interpreters are selected whether linked or not.
    #[test]
    fn the_other_interpreters_are_selected_whether_linked_or_not() {
        for name in ["cmd", "pwsh", "node", "npm", "npx"] {
            assert!(select(invocation(&[name])).is_some(), "{name}");
        }
    }

    /// Covers the case: nurt personality has no interpreter.
    #[test]
    fn nurt_personality_has_no_interpreter() {
        let invocation = Invocation::from_arguments([OsString::from("nurt")], None, None);
        assert!(matches!(dispatch(invocation), Err(CliError::Usage(_))));
    }

    /// Covers the case: unknown subcommand names are unavailable.
    #[test]
    fn unknown_subcommand_names_are_unavailable() {
        assert_eq!(
            run_subcommand("zsh", &[]),
            Err(CliError::Unavailable("zsh".to_owned()))
        );
        assert_eq!(
            run_subcommand("nurt", &[]),
            Err(CliError::Unavailable("nurt".to_owned()))
        );
    }

    /// Covers the case: interpreter without its feature is unavailable.
    #[cfg(not(feature = "sh"))]
    #[test]
    fn interpreter_without_its_feature_is_unavailable() {
        assert_eq!(
            run_subcommand("bash", &[]),
            Err(CliError::Unavailable("bash".to_owned()))
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
