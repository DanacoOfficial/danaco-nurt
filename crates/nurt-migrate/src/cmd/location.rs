// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-migrate::cmd::location
// Responsibility:   Commands of cmd that change the current directory, and the directory that they name.
// Dependencies:     nurt_cmd, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Commands of `cmd` that change the current directory, and the directory
//! that they name.
//!
//! A program has no current directory; its paths are absolute, or relative to
//! the invocation parameter `base`. A change of the current directory has
//! therefore no translation. The segmentation of a batch file still reads the
//! literal target of the change with [`target`], so that the migration report
//! proposes that directory as the value of `base`.

use nurt_cmd::parse::ast::SimpleCommand;
use nurt_contracts::error::Error;

use super::Output;
use super::words::{Arguments, arguments, no_rule, path};

/// Commands that change the current directory, in lower case.
const COMMANDS: &[&str] = &["cd", "chdir", "pushd", "popd"];

/// Commands that name the new directory, in lower case.
const COMMANDS_WITH_TARGET: &[&str] = &["cd", "chdir", "pushd"];

/// Reports the change of the current directory as a command without a rule;
/// `None` for any other command.
pub(super) fn translate(
    name: &str,
    _arguments: &Arguments,
    _output: &mut Output,
) -> Option<Result<(), Error>> {
    COMMANDS.contains(&name).then(|| {
        Err(no_rule(&format!(
            "`{name}` changes the current directory, which a program does not have; give the invocation parameter base"
        )))
    })
}

/// The directory that a change of the current directory names, as an absolute
/// path of the program text, for `cd`, `chdir` and `pushd` with one literal
/// operand and the optional switch `/d`; `None` for any other command or an
/// operand that is relative or holds a variable.
pub(crate) fn target(command: &SimpleCommand) -> Option<String> {
    let (name, tail) = match command.name.find('/') {
        Some(at) => (command.name.get(..at)?, command.name.get(at..)?),
        None => (command.name.as_str(), ""),
    };
    if !COMMANDS_WITH_TARGET.contains(&name.to_ascii_lowercase().as_str()) {
        return None;
    }
    let parsed = arguments(&format!("{tail}{}", command.arguments));
    if parsed.switches.iter().any(|switch| switch != "d") {
        return None;
    }
    match parsed.operands.as_slice() {
        [operand] => path(operand).ok(),
        _ => None,
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
