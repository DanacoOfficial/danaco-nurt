// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps::tests::scripts
// Responsibility:   Runs the scripts of tests/data/scripts and compares their output.
// Dependencies:     nurt_ps, nurt_ps_syntax, nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Every `tests/data/scripts/*.ps1` runs in a fresh session of the whole engine
//! (the language, the base class library and the cmdlets) and its output
//! (what `pwsh -File` writes to standard output) must equal the text of the
//! file with the same name and the extension `.expected`. The expected texts
//! are the output of PowerShell 7.5 with the culture en-US. Where the output of
//! PowerShell on Windows differs (`AppendLine` adds `\r\n` there), the file
//! with the extension `.windows.expected` holds it and is used on Windows.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]
#![allow(
    unused_imports,
    dead_code,
    missing_docs,
    clippy::result_large_err,
    clippy::large_enum_variant,
    clippy::approx_constant,
    reason = "the tests of the PowerShell crates share fixtures and compare the full error record"
)]

use std::path::{Path, PathBuf};

use nurt_ps_runtime::{BufferHost, Session};

fn scripts_directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("data")
        .join("scripts")
}

fn run_script(path: &Path) -> Result<String, String> {
    let source = std::fs::read_to_string(path).map_err(|error| format!("cannot read: {error}"))?;
    let host = BufferHost::new();
    let mut options = nurt_ps::session_options(Box::new(host.clone()));
    options.location = Some(scripts_directory());
    options.environment = Some(vec![
        ("HOME".to_owned(), "/home/user".to_owned()),
        ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
        ("NURT_TEST".to_owned(), "value".to_owned()),
    ]);
    let mut session = Session::new(options);
    let parsed = nurt_ps_syntax::parse_input(&source);
    if !parsed.is_valid() {
        let messages: Vec<String> = parsed.errors.iter().map(ToString::to_string).collect();
        return Err(format!("syntax errors: {}", messages.join("; ")));
    }
    session.execute(&parsed, Vec::new());
    Ok(host.output_text().replace("\r\n", "\n"))
}

#[test]
fn scripts_produce_the_expected_output() {
    let directory = scripts_directory();
    let mut scripts: Vec<PathBuf> = match std::fs::read_dir(&directory) {
        Ok(entries) => entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "ps1"))
            .collect(),
        Err(error) => {
            panic!("cannot read {}: {error}", directory.display());
        }
    };
    scripts.sort();
    assert!(
        scripts.len() >= 120,
        "the corpus has {} scripts, 120 are required",
        scripts.len()
    );
    let mut failures: Vec<String> = Vec::new();
    for script in &scripts {
        let name = script
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let windows_path = script.with_extension("windows.expected");
        let expected_path = if cfg!(windows) && windows_path.is_file() {
            windows_path
        } else {
            script.with_extension("expected")
        };
        let expected = match std::fs::read_to_string(&expected_path) {
            Ok(text) => text.replace("\r\n", "\n"),
            Err(error) => {
                failures.push(format!("{name}: no expected output: {error}"));
                continue;
            }
        };
        match run_script(script) {
            Ok(actual) if actual == expected => {}
            Ok(actual) => failures.push(format!(
                "{name}:\n--- expected\n{expected}--- actual\n{actual}---"
            )),
            Err(message) => failures.push(format!("{name}: {message}")),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} scripts failed:\n{}",
        failures.len(),
        scripts.len(),
        failures.join("\n")
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
