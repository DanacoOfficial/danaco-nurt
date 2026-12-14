// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/build_support/napi_symbols.rs
// Responsibility:   Scanner of the Node-API functions that nurt-napi exports under their C names.
// Dependencies:     std
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Scanner of the exported Node-API functions.
//!
//! The build script of `nurt-cli` and the test `tests/napi_exports.rs` include
//! this file with `#[path]`, so the list of the symbols that `nurt.exe` exports
//! is computed from the sources of `nurt-napi` and cannot differ from them.
//!
//! A function is exported when its definition starts a line with `pub extern
//! "C" fn` (or `pub unsafe extern "C" fn`) and the attribute `#[no_mangle]` or
//! `#[unsafe(no_mangle)]` precedes it. The scanner fails on an `extern "C"`
//! definition without the attribute, on the attribute without such a
//! definition, on a name outside the prefixes of Node-API and on a name that
//! two definitions share, because each of them would be a defect of the
//! export list.

use std::fs;
use std::path::Path;

/// Prefixes of the names that add-ons resolve from the running program.
pub(crate) const PREFIXES: [&str; 3] = ["napi_", "node_api_", "uv_"];

/// The sorted names of the exported functions of the Rust files in `directory`.
pub(crate) fn exported_functions(directory: &Path) -> Result<Vec<String>, String> {
    let entries =
        fs::read_dir(directory).map_err(|error| format!("{}: {error}", directory.display()))?;
    let mut files: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
        .collect();
    files.sort();
    let mut names = Vec::new();
    for file in files {
        let text =
            fs::read_to_string(&file).map_err(|error| format!("{}: {error}", file.display()))?;
        let found = scan(&text).map_err(|message| format!("{}: {message}", file.display()))?;
        names.extend(found);
    }
    names.sort();
    if let Some(name) = names.windows(2).find_map(|pair| match pair {
        [first, second] if first == second => Some(first),
        _ => None,
    }) {
        return Err(format!("the function `{name}` is defined twice"));
    }
    Ok(names)
}

/// The names of the exported functions in the text of one file.
pub(crate) fn scan(text: &str) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    let mut marked = false;
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        let number = index + 1;
        if line == "#[unsafe(no_mangle)]" || line == "#[no_mangle]" {
            marked = true;
            continue;
        }
        if line.is_empty() || line.starts_with("//") || line.starts_with("#[") {
            continue;
        }
        match (marked, definition_name(line)) {
            (true, Some(name)) => {
                if !PREFIXES.iter().any(|prefix| name.starts_with(prefix)) {
                    return Err(format!(
                        "line {number}: `{name}` is exported but has no Node-API prefix"
                    ));
                }
                names.push(name.to_owned());
            }
            (true, None) => {
                return Err(format!(
                    "line {number}: no_mangle is not followed by a public extern \"C\" function"
                ));
            }
            (false, Some(name)) => {
                return Err(format!(
                    "line {number}: the extern \"C\" function `{name}` has no no_mangle attribute"
                ));
            }
            (false, None) => {}
        }
        marked = false;
    }
    Ok(names)
}

/// The name of the function that the line defines, when it defines an
/// `extern "C"` function (not a function pointer type).
fn definition_name(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("pub ").unwrap_or(line);
    let rest = rest.strip_prefix("unsafe ").unwrap_or(rest);
    let rest = rest.strip_prefix("extern \"C\" fn ")?;
    let end = rest
        .find(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
        .unwrap_or(rest.len());
    let name = &rest[..end];
    (!name.is_empty()).then_some(name)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
