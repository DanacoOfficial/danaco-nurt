// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::paths
// Responsibility:   File system paths of the cmdlets: joining, wildcard expansion and queries through the engine.
// Dependencies:     nurt_ps_runtime, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! File system paths of the cmdlets: joining, wildcard expansion with
//! `*`, `?`, `[a-z]` and the backtick escape, and queries through the engine
//! (`list` and `info`).

use nurt_ps_runtime::{CmdletContext, RuntimeError};

use crate::objects::path_root;
use crate::program::Prog;
use crate::support::{jbool, jstr, run_nurt};
use crate::values::{has_wildcard, unescape_wildcard, wildcard_match};

/// A path text after resolution and wildcard expansion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Expanded {
    /// Absolute paths; for a path with wildcards the existing matches.
    pub(crate) paths: Vec<String>,
    /// The absolute path pattern.
    pub(crate) pattern: String,
    /// Whether the text had wildcards.
    pub(crate) wildcard: bool,
}

/// Joins a child name to a directory with the separator the directory uses.
pub(crate) fn join_path(directory: &str, child: &str) -> String {
    if directory.is_empty() {
        return child.to_owned();
    }
    if directory.ends_with('/') || directory.ends_with('\\') {
        return format!("{directory}{child}");
    }
    let separator = if directory.contains('\\') && !directory.contains('/') {
        '\\'
    } else {
        '/'
    };
    format!("{directory}{separator}{child}")
}

/// The entries of a directory, hidden ones included when `hidden`; an
/// absent directory has no entries.
pub(crate) fn list_dir(
    cx: &mut dyn CmdletContext,
    directory: &str,
    hidden: bool,
) -> Result<Vec<serde_json::Value>, RuntimeError> {
    let program = Prog::new("list").arg(directory).opt_bool("hidden", hidden);
    match run_nurt(cx, &program.text(), false) {
        Ok(result) => Ok(result.records),
        Err(error) if error.error_id == "PathNotFound" => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// The `entry` record of a path with `exists` filled in.
pub(crate) fn entry_info(
    cx: &mut dyn CmdletContext,
    path: &str,
) -> Result<Option<serde_json::Value>, RuntimeError> {
    let program = Prog::new("info").arg(path);
    let result = match run_nurt(cx, &program.text(), false) {
        Ok(result) => result,
        Err(error) if error.error_id == "PathNotFound" => return Ok(None),
        Err(error) => return Err(error),
    };
    for record in result.records {
        if jbool(&record, "exists").unwrap_or(true) {
            return Ok(Some(record));
        }
    }
    Ok(None)
}

/// Resolves a path text of the file system and expands its wildcards.
pub(crate) fn expand_one(
    cx: &mut dyn CmdletContext,
    text: &str,
    literal: bool,
) -> Result<Expanded, RuntimeError> {
    let absolute = cx.resolve_path(text).to_string_lossy().into_owned();
    if literal || !has_wildcard(&absolute) {
        let path = if literal {
            absolute.clone()
        } else {
            unescape_wildcard(&absolute)
        };
        return Ok(Expanded {
            paths: vec![path],
            pattern: absolute,
            wildcard: false,
        });
    }
    let root = path_root(&absolute);
    let remainder = absolute[root.len().min(absolute.len())..].to_owned();
    let components: Vec<String> = remainder
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    let mut current: Vec<String> = vec![if root.is_empty() {
        cx.location().to_string_lossy().into_owned()
    } else {
        root
    }];
    for component in &components {
        let mut next: Vec<String> = Vec::new();
        if has_wildcard(component) {
            for directory in &current {
                for entry in list_dir(cx, directory, true)? {
                    let name = jstr(&entry, "name").unwrap_or_default();
                    if wildcard_match(component, &name) {
                        next.push(join_path(directory, &name));
                    }
                }
            }
        } else {
            let literal_name = unescape_wildcard(component);
            for directory in &current {
                next.push(join_path(directory, &literal_name));
            }
        }
        current = next;
        if current.is_empty() {
            break;
        }
    }
    let mut existing: Vec<String> = Vec::new();
    for path in current {
        if entry_info(cx, &path)?.is_some() {
            existing.push(path);
        }
    }
    existing.sort_by_key(|path| path.to_lowercase());
    Ok(Expanded {
        paths: existing,
        pattern: absolute,
        wildcard: true,
    })
}

/// Resolves every path text; `literal` disables wildcards.
pub(crate) fn expand_all(
    cx: &mut dyn CmdletContext,
    texts: &[String],
    literal: bool,
) -> Result<Vec<Expanded>, RuntimeError> {
    let mut all = Vec::new();
    for text in texts {
        all.push(expand_one(cx, text, literal)?);
    }
    Ok(all)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
