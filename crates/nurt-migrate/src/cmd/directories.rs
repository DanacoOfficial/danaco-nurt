// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-migrate::cmd::directories
// Responsibility:   Rules for the commands of cmd that create and remove directories.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Rules for the commands of `cmd` that create and remove directories.
//!
//! | Rule | Commands | Program |
//! |---|---|---|
//! | `C04` | `mkdir`, `md` | `create <paths> type: directory` |
//! | `C05` | `rmdir`, `rd` | `remove <paths> on_missing: error`; without `/s` the command removes an empty directory only, which is stated as an assumption |

use nurt_contracts::error::Error;

use super::Output;
use super::words::{Arguments, check_switches, quoted_paths};

/// Translates a command that creates or removes directories; `None` for any
/// other command.
pub(super) fn translate(
    name: &str,
    arguments: &Arguments,
    output: &mut Output,
) -> Option<Result<(), Error>> {
    match name {
        "mkdir" | "md" => Some(make(name, arguments, output)),
        "rmdir" | "rd" => Some(remove(name, arguments, output)),
        _ => None,
    }
}

/// Translates `mkdir` and `md`: the directories and their missing parents are
/// created.
fn make(name: &str, arguments: &Arguments, output: &mut Output) -> Result<(), Error> {
    check_switches(name, arguments, &[])?;
    let paths = quoted_paths(name, arguments)?;
    output.rule("C04", name, "create");
    output.line(format!("create {paths} type: directory"));
    Ok(())
}

/// Translates `rmdir` and `rd`: `/s` removes the tree, `/q` only suppresses
/// the question and has no effect on a program.
fn remove(name: &str, arguments: &Arguments, output: &mut Output) -> Result<(), Error> {
    check_switches(name, arguments, &["s", "q"])?;
    let paths = quoted_paths(name, arguments)?;
    output.rule("C05", name, "remove");
    if !arguments.has("s") {
        output.assume(format!(
            "`{name}` without /s removes an empty directory only; the program removes the directory with its content"
        ));
    }
    output.line(format!("remove {paths} on_missing: error"));
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
