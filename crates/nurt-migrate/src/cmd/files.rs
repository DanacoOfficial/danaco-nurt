// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-migrate::cmd::files
// Responsibility:   Rules for the commands of cmd that copy, move, delete, rename and read files.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Rules for the commands of `cmd` that copy, move, delete, rename and read
//! files.
//!
//! | Rule | Commands | Program |
//! |---|---|---|
//! | `C06` | `copy` | `copy "a" to: "b" preserve: false`, or `into:` when the destination ends with `\` |
//! | `C07` | `move` | `move "a" to: "b"`, or `into:` when the destination ends with `\` |
//! | `C08` | `del`, `erase` | `remove <paths>` |
//! | `C09` | `ren`, `rename` | `move "a" to: "<directory of a>/<new name>"` |
//! | `C10` | `type` | `read <paths>` |
//! | `C12` | `dir` | `list "path"` |
//!
//! A wildcard in the last part of a source path becomes a `find` with `glob:`
//! that is piped into the command. A wildcard in a directory name, a source
//! with `+` (concatenation) and a path with a variable have no rule.

use nurt_contracts::error::Error;

use super::Output;
use super::words::{
    Arguments, Word, check_switches, no_rule, path, quote, quoted_paths, reject_variables,
};

/// A path operand in the form of the program text.
struct Target {
    /// The path with `/` and without a trailing separator.
    path: String,
    /// Whether the operand names a directory by a trailing separator.
    directory: bool,
}

/// Translates a command that works on files; `None` for any other command.
pub(super) fn translate(
    name: &str,
    arguments: &Arguments,
    output: &mut Output,
) -> Option<Result<(), Error>> {
    match name {
        "copy" => Some(transfer("copy", "C06", name, arguments, output)),
        "move" => Some(transfer("move", "C07", name, arguments, output)),
        "del" | "erase" => Some(delete(name, arguments, output)),
        "ren" | "rename" => Some(rename(name, arguments, output)),
        "type" => Some(read(name, arguments, output)),
        "dir" => Some(list(name, arguments, output)),
        _ => None,
    }
}

/// Reads an operand as a path of the program text.
fn target(word: &Word) -> Result<Target, Error> {
    let directory = word.text.ends_with(['\\', '/']);
    let text = path(word)?;
    let kept = if text.len() > 3 {
        text.trim_end_matches('/')
    } else {
        text.as_str()
    };
    Ok(Target {
        path: kept.to_owned(),
        directory,
    })
}

/// Splits a path whose last part holds a wildcard into the directory and the
/// pattern; `None` for a path without a wildcard.
///
/// # Errors
///
/// Returns `E_UNCORRECTABLE` for a wildcard in a directory name.
fn split_pattern(path: &str) -> Result<Option<(String, String)>, Error> {
    if !path.contains(['*', '?']) {
        return Ok(None);
    }
    let (directory, pattern) = path.rsplit_once('/').unwrap_or_default();
    if directory.contains(['*', '?']) {
        return Err(no_rule("a wildcard in the name of a directory has no rule"));
    }
    let directory = match directory {
        "" => "/".to_owned(),
        drive if drive.ends_with(':') => format!("{drive}/"),
        other => other.to_owned(),
    };
    Ok(Some((directory, pattern.to_owned())))
}

/// The `find` that lists the files of a wildcard path in its directory.
fn find_text(directory: &str, pattern: &str) -> String {
    format!(
        "find {} glob: {} depth: 1 hidden: false",
        quote(directory),
        quote(pattern)
    )
}

/// Translates `copy` and `move` of one source to one destination.
fn transfer(
    verb: &str,
    rule: &str,
    name: &str,
    arguments: &Arguments,
    output: &mut Output,
) -> Result<(), Error> {
    check_switches(name, arguments, &["y", "v"])?;
    let [source, destination] = arguments.operands.as_slice() else {
        return Err(no_rule(&format!(
            "`{name}` needs one source and one destination"
        )));
    };
    if source.text.contains('+') {
        return Err(no_rule("the concatenation of files has no rule"));
    }
    let source = target(source)?;
    let destination = target(destination)?;
    let tail = if verb == "copy" {
        " preserve: false"
    } else {
        ""
    };
    let program = match split_pattern(&source.path)? {
        Some((directory, pattern)) => format!(
            "{} |> {verb} into: {}{tail}",
            find_text(&directory, &pattern),
            quote(&destination.path)
        ),
        None => {
            let place = if destination.directory { "into" } else { "to" };
            format!(
                "{verb} {} {place}: {}{tail}",
                quote(&source.path),
                quote(&destination.path)
            )
        }
    };
    if !arguments.has("y") {
        output.assume(format!(
            "`{name}` without /y asks before it replaces a file; the program replaces it without asking"
        ));
    }
    output.rule(rule, name, verb);
    output.line(program);
    Ok(())
}

/// Translates `del` and `erase`: the files are removed; `/f` and `/q` have no
/// effect on a program.
fn delete(name: &str, arguments: &Arguments, output: &mut Output) -> Result<(), Error> {
    check_switches(name, arguments, &["f", "q"])?;
    if arguments.operands.is_empty() {
        return Err(no_rule(&format!("`{name}` has no path")));
    }
    let mut plain = Vec::new();
    let mut found = Vec::new();
    for word in &arguments.operands {
        let target = target(word)?;
        if target.directory {
            return Err(no_rule(&format!(
                "`{name}` of a directory removes its files, which has no rule"
            )));
        }
        match split_pattern(&target.path)? {
            Some((directory, pattern)) => {
                found.push(format!("{} |> remove", find_text(&directory, &pattern)));
            }
            None => plain.push(quote(&target.path)),
        }
    }
    output.rule("C08", name, "remove");
    if !plain.is_empty() {
        output.line(format!("remove {}", plain.join(" ")));
    }
    for program in found {
        output.line(program);
    }
    Ok(())
}

/// Translates `ren` and `rename`: the new name stays in the directory of the
/// file.
fn rename(name: &str, arguments: &Arguments, output: &mut Output) -> Result<(), Error> {
    check_switches(name, arguments, &[])?;
    let [source, new_name] = arguments.operands.as_slice() else {
        return Err(no_rule(&format!("`{name}` needs a path and a new name")));
    };
    reject_variables(&new_name.text)?;
    if new_name.text.contains(['\\', '/', ':', '*', '?']) {
        return Err(no_rule(
            "the new name is not a name without a path or a wildcard",
        ));
    }
    let source = target(source)?;
    if source.path.contains(['*', '?']) {
        return Err(no_rule("a wildcard in the path has no rule for a rename"));
    }
    let directory = source
        .path
        .rsplit_once('/')
        .map_or("", |(directory, _)| directory);
    let destination = format!("{directory}/{}", new_name.text);
    output.rule("C09", name, "move");
    output.line(format!(
        "move {} to: {}",
        quote(&source.path),
        quote(&destination)
    ));
    Ok(())
}

/// Translates `dir` without switches: the content of a directory, or the
/// files of a directory that match a wildcard.
fn list(name: &str, arguments: &Arguments, output: &mut Output) -> Result<(), Error> {
    check_switches(name, arguments, &[])?;
    let [word] = arguments.operands.as_slice() else {
        return Err(no_rule(&format!("`{name}` needs one path")));
    };
    let target = target(word)?;
    let program = match split_pattern(&target.path)? {
        Some((directory, pattern)) => find_text(&directory, &pattern),
        None => format!("list {}", quote(&target.path)),
    };
    output.rule("C12", name, "list");
    output.line(program);
    Ok(())
}

/// Translates `type`: the files are read.
fn read(name: &str, arguments: &Arguments, output: &mut Output) -> Result<(), Error> {
    check_switches(name, arguments, &[])?;
    let paths = quoted_paths(name, arguments)?;
    output.rule("C10", name, "read");
    output.line(format!("read {paths}"));
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
