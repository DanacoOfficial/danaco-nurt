// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps::tests::run
// Responsibility:   Exit codes of nurt_ps::run for the options of pwsh.
// Dependencies:     nurt_ps, nurt_interp_host, base64
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Exit codes of [`nurt_ps::run`]: the contract of the personality is the
//! code of the process.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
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

use std::ffi::OsString;
use std::path::PathBuf;

use base64::Engine as _;
use nurt_interp_host::{Invocation, Personality};

fn invocation(args: &[&str]) -> Invocation {
    Invocation {
        personality: Personality::Pwsh,
        program: OsString::from("pwsh"),
        args: args.iter().map(OsString::from).collect(),
        raw_command_line: None,
    }
}

fn exit_of(args: &[&str]) -> i32 {
    nurt_ps::run(invocation(args))
}

fn script_file(name: &str, text: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("nurt-ps-{}-{name}", std::process::id()));
    std::fs::write(&path, text).unwrap();
    path
}

fn encode(text: &str) -> String {
    let mut bytes = Vec::new();
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[test]
fn version_exits_with_zero() {
    assert_eq!(exit_of(&["-Version"]), 0);
    assert_eq!(exit_of(&["-v"]), 0);
}

#[test]
fn help_exits_with_zero() {
    assert_eq!(exit_of(&["-?"]), 0);
    assert_eq!(exit_of(&["-Help"]), 0);
}

#[test]
fn an_unknown_option_exits_with_64() {
    assert_eq!(exit_of(&["-Frobnicate"]), 64);
}

#[test]
fn a_bad_format_exits_with_64() {
    assert_eq!(exit_of(&["-OutputFormat", "json", "-c", "1"]), 64);
}

#[test]
fn a_missing_script_exits_with_64() {
    assert_eq!(exit_of(&["-File", "/definitely/not/here.ps1"]), 64);
}

#[test]
fn a_bad_working_directory_exits_with_64() {
    assert_eq!(
        exit_of(&["-WorkingDirectory", "/definitely/not/here", "-c", "1"]),
        64
    );
}

#[test]
fn command_success_exits_with_zero() {
    assert_eq!(
        exit_of(&["-NoProfile", "-NonInteractive", "-Command", "1 + 1"]),
        0
    );
}

#[test]
fn command_exit_keeps_the_number() {
    assert_eq!(exit_of(&["-NoProfile", "-c", "exit 7"]), 7);
}

#[test]
fn command_with_a_terminating_error_exits_with_one() {
    assert_eq!(exit_of(&["-NoProfile", "-c", "throw 'boom'"]), 1);
}

#[test]
fn command_with_a_syntax_error_exits_with_one() {
    assert_eq!(exit_of(&["-NoProfile", "-c", "if ("]), 1);
}

#[test]
fn command_joins_the_rest_of_the_line() {
    assert_eq!(exit_of(&["-NoProfile", "-c", "exit", "3"]), 3);
}

#[test]
fn execution_policy_is_ignored() {
    assert_eq!(
        exit_of(&["-ExecutionPolicy", "Bypass", "-NoProfile", "-c", "exit 4"]),
        4
    );
}

#[test]
fn encoded_command_runs() {
    let encoded = encode("exit 9");
    assert_eq!(exit_of(&["-NoProfile", "-EncodedCommand", &encoded]), 9);
}

#[test]
fn an_invalid_encoded_command_exits_with_64() {
    assert_eq!(exit_of(&["-EncodedCommand", "***"]), 64);
}

#[test]
fn file_exits_with_the_number_of_exit() {
    let path = script_file("exit.ps1", "exit 5\n");
    let code = exit_of(&["-NoProfile", "-File", path.to_str().unwrap()]);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(code, 5);
}

#[test]
fn file_binds_the_arguments_to_the_parameters() {
    let path = script_file(
        "params.ps1",
        "param([string]$Name, [int]$Code)\nif ($Name -ne 'alpha') { exit 1 }\nexit $Code\n",
    );
    let code = exit_of(&[
        "-NoProfile",
        "-File",
        path.to_str().unwrap(),
        "-Name",
        "alpha",
        "-Code",
        "6",
    ]);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(code, 6);
}

#[test]
fn a_bare_script_path_runs_as_file() {
    let path = script_file("bare.ps1", "exit 8\n");
    let code = exit_of(&["-NoProfile", path.to_str().unwrap()]);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(code, 8);
}

#[test]
fn a_script_with_a_terminating_error_exits_with_one() {
    let path = script_file("throw.ps1", "throw 'stop'\n");
    let code = exit_of(&["-NoProfile", "-File", path.to_str().unwrap()]);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(code, 1);
}

#[test]
fn xml_output_exits_like_text_output() {
    assert_eq!(
        exit_of(&[
            "-NoProfile",
            "-OutputFormat",
            "xml",
            "-c",
            "'alpha'; exit 2"
        ]),
        2
    );
    assert_eq!(
        exit_of(&["-NoProfile", "-OutputFormat:xml", "-c", "throw 'x'"]),
        1
    );
}

#[test]
fn working_directory_is_applied() {
    let directory = std::env::temp_dir();
    let code = exit_of(&[
        "-NoProfile",
        "-WorkingDirectory",
        directory.to_str().unwrap(),
        "-c",
        "exit 0",
    ]);
    assert_eq!(code, 0);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
