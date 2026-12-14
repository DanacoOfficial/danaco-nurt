// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::builtins
// Responsibility:   Registry of the internal commands of the interpreter.
// Dependencies:     interp
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The internal commands of the interpreter.
//!
//! Every internal command is a function of the type [`Builtin`] registered in
//! the table [`BUILTINS`], which is sorted by name so that [`find`] can use a
//! binary search.
//!
//! # Adding a command
//!
//! A change that adds commands adds its own module file, declares it here
//! with one `mod` line, and adds one row per command name to [`BUILTINS`] at
//! the place that keeps the table sorted. Nothing else in this file changes.
//! A command receives
//!
//! * the interpreter, for the environment, the ERRORLEVEL and the frames;
//! * an [`Invocation`], which holds the name, the raw text after the name as
//!   the tree kept it (it begins with the character that ended the name,
//!   usually a blank) and the handles 0 to 9 after the redirections of the
//!   command, so output goes to `invocation.io` and not to the console.
//!
//! A command ends with one of `Interpreter::finish` (sets the ERRORLEVEL and
//! the status of the command), `Interpreter::finish_keep` (success that
//! leaves the ERRORLEVEL as it is) or a flow that ends a frame.

mod arith;
mod associations;
mod clock;
mod console;
pub(crate) mod core;
pub(crate) mod directory;
mod echo;
mod files;
pub(crate) mod flow;
mod locals;
mod set;
mod settings;
mod start;
mod system;

pub(crate) use system::{SystemState, version_banner};

use crate::interp::{Flow, Interpreter, Io};

/// What a command of the table knows about its call.
pub(crate) struct Invocation<'a> {
    /// The name of the command, as it was written. A function that serves
    /// several names (`cd` and `chdir`) reads it to tell them apart.
    #[allow(
        dead_code,
        reason = "read by the commands that share a function between names, which later changes add"
    )]
    pub(crate) name: &'a str,
    /// The text after the name, redirections removed.
    pub(crate) arguments: &'a str,
    /// The handles 0 to 9 of the command after its redirections.
    pub(crate) io: Io,
}

/// An internal command.
pub(crate) type Builtin = fn(&mut Interpreter, &Invocation<'_>) -> Flow;

/// The internal commands, sorted by name in lower case.
pub(crate) static BUILTINS: &[(&str, Builtin)] = &[
    ("assoc", associations::assoc),
    ("break", system::break_command),
    ("call", flow::call),
    ("cd", directory::cd),
    ("chcp", system::chcp),
    ("chdir", directory::cd),
    ("cls", console::cls),
    ("color", console::color),
    ("copy", files::copy),
    ("date", clock::date),
    ("del", files::del),
    ("dir", files::dir),
    ("echo", echo::echo),
    ("endlocal", locals::endlocal),
    ("erase", files::del),
    ("exit", flow::exit),
    ("ftype", associations::ftype),
    ("goto", flow::goto),
    ("md", files::md),
    ("mkdir", files::md),
    ("mklink", files::mklink),
    ("move", files::move_command),
    ("path", settings::path),
    ("pause", console::pause),
    ("popd", directory::popd),
    ("prompt", settings::prompt),
    ("pushd", directory::pushd),
    ("rd", files::rd),
    ("ren", files::ren),
    ("rename", files::ren),
    ("rmdir", files::rd),
    ("set", set::set),
    ("setlocal", locals::setlocal),
    ("shift", flow::shift),
    ("start", start::start),
    ("time", clock::time),
    ("title", console::title),
    ("type", files::type_command),
    ("ver", system::ver),
    ("verify", system::verify),
    ("vol", system::vol),
];

/// The command named `word`, without regard to case. `rest` is the text that
/// follows the word: a word that is followed by `.` and a letter or a digit
/// is the start of a file name (`type.exe`), not a command, except for `echo`
/// (`echo.text`).
pub(crate) fn find(word: &str, rest: &str) -> Option<Builtin> {
    let lower = word.to_ascii_lowercase();
    let index = BUILTINS
        .binary_search_by(|(name, _)| (*name).cmp(lower.as_str()))
        .ok()?;
    let file_name = lower != "echo"
        && rest
            .strip_prefix('.')
            .is_some_and(|after| after.starts_with(|c: char| c.is_ascii_alphanumeric()));
    if file_name {
        return None;
    }
    BUILTINS.get(index).map(|(_, builtin)| *builtin)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
