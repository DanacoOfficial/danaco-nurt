// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::builtins::directory
// Responsibility:   The internal commands cd, chdir, pushd and popd.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The internal commands `cd`, `chdir`, `pushd` and `popd`.
//!
//! `cd` without an argument prints the current directory. `cd dir` and
//! `cd /d drive:dir` change it; the switch `/d` also changes the drive, which
//! the interpreter treats as part of the directory. The text after `cd` is
//! taken whole, so `cd Program Files` needs no quotes, and quotes are
//! removed. A missing directory writes `The system cannot find the path
//! specified.` and sets ERRORLEVEL 1; success leaves the ERRORLEVEL as it is.
//!
//! `pushd dir` saves the current directory on a stack and changes to `dir`;
//! `pushd` alone prints the stack, the most recent first. `popd` changes back
//! to the directory on top of the stack; with an empty stack it does nothing.

use std::path::{Path, PathBuf};

use crate::builtins::Invocation;
use crate::builtins::core::{native_path, trim_blanks, unquote};
use crate::interp::{Flow, Interpreter, LEVEL_FAILURE};

/// Message of a directory that does not exist.
pub(crate) const PATH_NOT_FOUND: &str = "The system cannot find the path specified.";

/// The current directory as `cmd.exe` writes it, without a trailing
/// separator except at the root.
pub(crate) fn shown_directory(path: &Path) -> String {
    let text = path.display().to_string();
    if text.len() > 1 && text.ends_with(['\\', '/']) && !text.ends_with(":\\") {
        text.trim_end_matches(['\\', '/']).to_owned()
    } else {
        text
    }
}

/// The directory named by `text`, resolved against the current directory.
pub(crate) fn resolve_directory(text: &str) -> PathBuf {
    let path = native_path(text);
    if path.is_absolute() {
        return path;
    }
    std::env::current_dir().map_or(path.clone(), |cwd| cwd.join(path))
}

/// Changes the current directory to `text`. Returns `false`, after the
/// message, when it does not exist.
fn change_directory(interpreter: &mut Interpreter, text: &str) -> bool {
    let target = resolve_directory(text);
    if target.is_dir() && std::env::set_current_dir(&target).is_ok() {
        return true;
    }
    interpreter.write_error(PATH_NOT_FOUND);
    false
}

/// `cd`, `chdir`: prints or changes the current directory.
pub(crate) fn cd(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let mut text = trim_blanks(invocation.arguments);
    if let Some(rest) = text.strip_prefix("/d").or_else(|| text.strip_prefix("/D")) {
        text = trim_blanks(rest);
    }
    let text = unquote(text);
    let text = text.trim_end_matches([' ', '\t']);
    if text.is_empty() {
        let current = std::env::current_dir().unwrap_or_default();
        invocation.io.write_line(1, &shown_directory(&current)).ok();
        return interpreter.finish_keep();
    }
    if change_directory(interpreter, text) {
        interpreter.finish_keep()
    } else {
        interpreter.finish(LEVEL_FAILURE)
    }
}

/// `pushd`: saves the current directory and changes to another one, or
/// prints the stack.
pub(crate) fn pushd(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let text = unquote(trim_blanks(invocation.arguments));
    let text = text.trim_end_matches([' ', '\t']);
    if text.is_empty() {
        for directory in interpreter.directory_stack.iter().rev() {
            invocation
                .io
                .write_line(1, &shown_directory(directory))
                .ok();
        }
        return interpreter.finish_keep();
    }
    let current = std::env::current_dir().unwrap_or_default();
    if change_directory(interpreter, text) {
        interpreter.directory_stack.push(current);
        interpreter.finish_keep()
    } else {
        interpreter.finish(LEVEL_FAILURE)
    }
}

/// `popd`: changes to the directory that the last `pushd` saved.
pub(crate) fn popd(interpreter: &mut Interpreter, _invocation: &Invocation<'_>) -> Flow {
    let Some(directory) = interpreter.directory_stack.pop() else {
        return interpreter.finish_keep();
    };
    if std::env::set_current_dir(&directory).is_ok() {
        interpreter.finish_keep()
    } else {
        interpreter.write_error(PATH_NOT_FOUND);
        interpreter.finish(LEVEL_FAILURE)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
