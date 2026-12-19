// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-remote/src/tests/engine.rs
// Responsibility:   Tests of the temporary engine: modes, triples, scripts and the reading of their answers.
// Dependencies:     nurt_remote::engine
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Covers the case: the modes are read by their names.
#[test]
fn modes_are_read_by_their_names() {
    for mode in [EngineMode::Auto, EngineMode::Installed, EngineMode::Upload] {
        assert_eq!(EngineMode::parse(mode.as_str()).unwrap(), mode);
    }
    assert_eq!(EngineMode::default(), EngineMode::Auto);
    let error = EngineMode::parse("always").unwrap_err();
    assert_eq!(error.code(), ErrorCode::UnknownValue);
}

/// Covers the case: every platform with a build maps to its triple and the others are refused.
#[test]
fn platforms_map_to_the_triples_of_the_builds() {
    assert_eq!(
        target_triple("Linux", "aarch64").unwrap(),
        "aarch64-unknown-linux-musl"
    );
    assert_eq!(
        target_triple("Linux", "arm64").unwrap(),
        "aarch64-unknown-linux-musl"
    );
    assert_eq!(
        target_triple("Darwin", "x86_64").unwrap(),
        "x86_64-apple-darwin"
    );
    for (os, arch) in [
        ("Linux", "armv7l"),
        ("Linux", "riscv64"),
        ("MINGW64_NT-10.0", "x86_64"),
    ] {
        let error = target_triple(os, arch).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Unsupported, "{os} {arch}");
        assert_eq!(error.problem.as_deref(), Some("engine_target"));
    }
}

/// Covers the case: quoting survives every character that sh treats specially.
#[test]
fn quoting_survives_the_special_characters_of_sh() {
    let text = "a b'c\"d$e`f\\g;h&i|j*k";
    let output = std::process::Command::new("sh")
        .arg("-c")
        .arg(format!("printf %s {}", sh_quote(text)))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(output.stdout).unwrap(), text);
}

/// Covers the case: every script is one line without an exclamation mark.
#[test]
fn every_script_is_one_line_without_an_exclamation_mark() {
    let scripts = [
        phase_installed("nurt"),
        phase_probe(),
        phase_upload("sha256sum", Duration::from_secs(3600)),
        phase_run("/tmp/nurt-rpc.abc", false),
        phase_run("/tmp/nurt-rpc.abc", true),
        phase_cleanup("/tmp/nurt-rpc.abc"),
    ];
    for script in scripts {
        assert!(!script.contains('\n'), "{script}");
        assert!(!script.contains('!'), "{script}");
    }
}

/// Covers the case: the platform and the programs are read from the answer of the probe.
#[test]
fn the_platform_is_read_from_the_probe() {
    let platform =
        read_platform("OS=Linux\nARCH=x86_64\nTOOLS= sh mktemp gzip chmod uname find wc shasum\n")
            .unwrap();
    assert_eq!(platform.os, "Linux");
    assert_eq!(platform.hash_tool(), Some("shasum"));
    assert_eq!(platform.missing_tool(), None);
    assert!(!platform.darwin());
    let poor = read_platform("OS=Darwin\nARCH=arm64\nTOOLS= sh uname\n").unwrap();
    assert!(poor.darwin());
    assert_eq!(poor.missing_tool(), Some("mktemp"));
    let error = read_platform("sh: uname: not found").unwrap_err();
    assert_eq!(error.code(), ErrorCode::ExternalFailed);
}

/// Covers the case: a host without a hash program misses sha256sum.
#[test]
fn a_host_without_a_hash_program_misses_sha256sum() {
    let platform = Platform {
        os: "Linux".to_owned(),
        arch: "x86_64".to_owned(),
        tools: TOOLS.iter().map(|tool| (*tool).to_owned()).collect(),
    };
    assert_eq!(platform.missing_tool(), Some("sha256sum"));
}

/// Covers the case: the answer of the upload is checked against the hash that was sent.
#[test]
fn the_answer_of_the_upload_is_checked() {
    let sha = "ab".repeat(32);
    let good = format!("DIR=/tmp/nurt-rpc.Xy12\nSHA={sha}\nOK=1\n");
    assert_eq!(read_upload(&good, &sha).unwrap(), "/tmp/nurt-rpc.Xy12");
    let corrupted = format!("DIR=/tmp/nurt-rpc.Xy12\nSHA={}\nOK=1\n", "cd".repeat(32));
    let error = read_upload(&corrupted, &sha).unwrap_err();
    assert_eq!(error.code(), ErrorCode::HashMismatch);
    assert_eq!(error.problem.as_deref(), Some("upload_corrupted"));
    assert_eq!(error.details["dir"], "/tmp/nurt-rpc.Xy12");
    let mode = format!("DIR=/tmp/nurt-rpc.Xy12\nSHA={sha}\nOK=0\n");
    assert_eq!(
        read_upload(&mode, &sha).unwrap_err().problem.as_deref(),
        Some("upload_mode")
    );
    for bad in [
        "DIR=/tmp/other\n",
        "DIR=tmp/nurt-rpc.a\n",
        "DIR=/tmp/../nurt-rpc.a\n",
        "",
    ] {
        assert_eq!(
            read_upload(bad, &sha).unwrap_err().code(),
            ErrorCode::ExternalFailed,
            "{bad}"
        );
    }
}

/// Covers the case: the state directory is read from the standard error of the run.
#[test]
fn the_state_directory_is_read_from_the_run() {
    assert_eq!(
        read_state_dir("STATE=/home/deploy/.local/state/nurt\n").as_deref(),
        Some("/home/deploy/.local/state/nurt")
    );
    assert_eq!(read_state_dir("warning\n"), None);
}

/// Runs `script` with `sh` in `home` with `input` and returns the exit code, the output and the errors.
fn run_sh(script: &str, home: &std::path::Path, input: &[u8]) -> (i32, String, String) {
    use std::io::Write;
    let mut child = std::process::Command::new("sh")
        .arg("-c")
        .arg(script)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home)
        .env("TMPDIR", home.join("tmp"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let output = child.wait_with_output().unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// Compresses `bytes` with the system gzip.
fn gzip(bytes: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut child = std::process::Command::new("gzip")
        .arg("-c")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    child.wait_with_output().unwrap().stdout
}

/// Covers the case: the phases upload, run and remove an engine with the real sh.
#[cfg(target_os = "linux")]
#[test]
fn the_phases_upload_run_and_remove_an_engine() {
    let home = std::env::temp_dir().join(format!("nurt-remote-phases-{}", std::process::id()));
    std::fs::create_dir_all(home.join("tmp")).unwrap();
    let engine = b"#!/bin/sh\ncat > \"$HOME/seen\"\necho '{\"answer\":1}'\n";
    let sha = {
        let output = std::process::Command::new("sha256sum")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                use std::io::Write;
                child.stdin.take().unwrap().write_all(engine)?;
                child.wait_with_output()
            })
            .unwrap();
        String::from_utf8(output.stdout).unwrap()[..64].to_owned()
    };

    let (code, probe, _) = run_sh(&phase_installed("nurt-absent-program"), &home, b"");
    assert_eq!(code, MISSING_ENGINE);
    let platform = read_platform(&probe).unwrap();
    assert_eq!(platform.os, "Linux");
    let tool = platform.hash_tool().unwrap();

    let (code, answer, errors) = run_sh(
        &phase_upload(tool, Duration::from_secs(3600)),
        &home,
        &gzip(engine),
    );
    assert_eq!(code, 0, "{errors}");
    let dir = read_upload(&answer, &sha).unwrap();
    assert!(dir.starts_with(home.join("tmp").to_str().unwrap()), "{dir}");

    let (code, answer, errors) = run_sh(&phase_run(&dir, false), &home, b"request\n");
    assert_eq!(code, 0, "{errors}");
    assert_eq!(answer.trim(), "{\"answer\":1}");
    let state = read_state_dir(&errors).unwrap();
    assert!(std::path::Path::new(&state).is_dir(), "{state}");
    assert_eq!(
        std::fs::read_to_string(home.join("seen")).unwrap(),
        "request\n"
    );
    assert!(
        !std::path::Path::new(&dir).exists(),
        "the directory is removed"
    );

    std::fs::create_dir_all(home.join("tmp").join("nurt-rpc.stale")).unwrap();
    let (code, answer, _) = run_sh(&phase_upload(tool, Duration::ZERO), &home, &gzip(engine));
    assert_eq!(code, 0);
    let dir = read_upload(&answer, &sha).unwrap();
    assert!(
        !home.join("tmp").join("nurt-rpc.stale").exists(),
        "an abandoned directory goes"
    );
    let (code, _, _) = run_sh(&phase_cleanup(&dir), &home, b"");
    assert_eq!(code, 0);
    assert!(!std::path::Path::new(&dir).exists());
    std::fs::remove_dir_all(&home).unwrap();
}

/// Covers the case: a host with nurt runs it in the phase A.
#[cfg(unix)]
#[test]
fn the_phase_a_runs_an_installed_engine() {
    let (code, answer, _) = run_sh(
        &phase_installed("printf").replace(" serve --stdio --framing ndjson", " served"),
        &std::env::temp_dir(),
        b"",
    );
    assert_eq!(code, 0);
    assert_eq!(answer, "served");
}

/// Covers the case: an account without a writable home has no state directory.
#[cfg(target_os = "linux")]
#[test]
fn an_account_without_a_writable_home_has_no_state_directory() {
    let script = phase_run("/nonexistent/nurt-rpc.x", false).replace(
        "h=$(getent passwd \"$(id -u)\" 2>/dev/null | cut -d: -f6)",
        "h=/nonexistent",
    );
    let (code, _, errors) = run_sh(&script, std::path::Path::new("/nonexistent"), b"");
    assert_eq!(code, NO_STATE_DIR);
    assert!(errors.contains("NO_STATE_DIR"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
