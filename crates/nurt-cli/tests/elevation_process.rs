// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/tests/elevation_process.rs
// Responsibility:   Privilege elevation through the `nurt` executable: the call parameters on the command line and on a stage, and the hidden subcommand `elevated-exec`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Privilege elevation through the `nurt` executable: the call parameters on
//! the command line and on a stage, and the hidden subcommand
//! `elevated-exec`. Tests that need root or a program that elevates without a
//! password are ignored with the reason and run on the pool machine.

// Test failures report through panics.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use nurt_contracts::envelope::Response;
use nurt_contracts::report::ReportStatus;

/// Path of the binary under test. A nextest archive runs outside the build
/// directory, so the path nextest sets at run time takes precedence over the
/// compile-time path, which exists only in the build directory.
fn bin() -> &'static str {
    static PATH: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        std::env::var("NEXTEST_BIN_EXE_nurt")
            .unwrap_or_else(|_| env!("CARGO_BIN_EXE_nurt").to_owned())
    })
}

/// Runs the executable in `home` with `stdin`, a clean environment that
/// keeps `PATH`, and the configuration file `config` when given.
fn nurt_in(home: &Path, args: &[&str], stdin: &str, config: Option<&str>) -> Output {
    let mut command = Command::new(bin());
    command
        .args(args)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", home)
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(text) = config {
        let file = home.join("nurt.toml");
        std::fs::write(&file, text).unwrap();
        command.env("NURT_CONFIG", &file);
    }
    let mut child = command.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

/// Like [`nurt_in`] in a new home directory, which is returned.
fn nurt(args: &[&str], stdin: &str, config: Option<&str>) -> (Output, tempfile::TempDir) {
    let home = tempfile::tempdir().unwrap();
    let output = nurt_in(home.path(), args, stdin, config);
    (output, home)
}

/// Whether every file and directory below `dir` belongs to the user that
/// runs the test, which is the account whose journal the elevated process
/// wrote.
#[cfg(unix)]
fn owned_by_the_account(dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let me = std::fs::metadata(dir).map(|meta| meta.uid()).unwrap_or(0);
    let Ok(entries) = std::fs::read_dir(dir) else {
        return true;
    };
    entries.flatten().all(|entry| {
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path);
        meta.as_ref().is_ok_and(|meta| meta.uid() == me)
            && (!path.is_dir() || path.is_symlink() || owned_by_the_account(&path))
    })
}

fn quoted(path: &Path) -> String {
    format!("\"{}\"", path.display().to_string().replace('\\', "/"))
}

fn response(output: &Output) -> Response {
    let text = String::from_utf8(output.stdout.clone()).unwrap();
    let response: Response = serde_json::from_str(&text).unwrap_or_else(|error| {
        panic!(
            "{error}: {text} / {}",
            String::from_utf8_lossy(&output.stderr)
        )
    });
    response.validate().unwrap();
    response
}

#[cfg(unix)]
fn request_for(program: &str, privilege: &str) -> String {
    serde_json::json!({
        "nurt": "1.0",
        "program": program,
        "options": {"privilege": privilege, "format": "json"}
    })
    .to_string()
}

#[test]
fn stage_parameter_account_is_accepted_by_the_language() {
    let dir = tempfile::tempdir().unwrap();
    let program = format!("find {} privilege: account", quoted(dir.path()));
    let (output, _home) = nurt(&["--format", "json", &program], "", None);
    assert_eq!(output.status.code(), Some(0));
    let response = response(&output);
    assert_eq!(response.report.status, ReportStatus::Ok);
    assert!(!response.report.elevated);
}

#[test]
fn command_line_option_accepts_the_three_values_and_rejects_others() {
    let dir = tempfile::tempdir().unwrap();
    let program = format!("find {}", quoted(dir.path()));
    let (output, _home) = nurt(&["--privilege", "account", "--json", &program], "", None);
    assert_eq!(output.status.code(), Some(0));
    let (output, _home) = nurt(&["--privilege", "root", &program], "", None);
    assert_ne!(output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&output.stderr).contains("not a privilege"));
}

#[test]
fn configuration_can_forbid_elevation_for_a_call() {
    let dir = tempfile::tempdir().unwrap();
    let program = format!("find {} privilege: elevated", quoted(dir.path()));
    let (output, _home) = nurt(
        &["--format", "json", &program],
        "",
        Some("[privilege]\nallowed = false\n"),
    );
    let response = response(&output);
    let error = response.report.error.unwrap();
    assert_eq!(error.code().as_str(), "E_PRIVILEGE");
    assert_eq!(
        error.details.get("reason"),
        Some(&serde_json::json!("disabled_by_configuration"))
    );
}

#[test]
fn without_a_backend_the_call_ends_with_the_refusal_of_every_backend() {
    let dir = tempfile::tempdir().unwrap();
    let program = format!("find {}", quoted(dir.path()));
    let config = "[privilege]\nbackends = [\"doas\"]\n";
    let (output, _home) = nurt(
        &["--format", "json", "--privilege", "elevated", &program],
        "",
        Some(config),
    );
    let response = response(&output);
    let error = response.report.error.unwrap();
    assert_eq!(error.code().as_str(), "E_PRIVILEGE");
    assert!(error.details.get("backend").is_some());
    assert!(!error.next_steps.is_empty());
}

#[cfg(unix)]
fn running_as_root() -> bool {
    Command::new("id")
        .arg("-u")
        .output()
        .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).trim() == "0")
}

#[cfg(unix)]
#[test]
fn elevated_exec_refuses_a_process_that_is_not_the_administrator() {
    if running_as_root() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let request = request_for(&format!("find {}", quoted(dir.path())), "elevated");
    let (output, _home) = nurt(&["elevated-exec"], &request, None);
    assert_eq!(output.status.code(), Some(126));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("administrator"));
}

#[test]
fn elevated_exec_rejects_a_request_that_is_not_valid() {
    let (output, _home) = nurt(&["elevated-exec"], "not json", None);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
}

#[test]
fn elevated_exec_is_not_listed_among_the_subcommands() {
    let (output, _home) = nurt(&["--help"], "", None);
    assert!(!String::from_utf8_lossy(&output.stdout).contains("elevated-exec"));
}

#[cfg(unix)]
#[test]
#[ignore = "needs root"]
fn elevated_exec_as_the_administrator_answers_with_a_marked_report() {
    let dir = tempfile::tempdir().unwrap();
    let request = request_for(&format!("find {}", quoted(dir.path())), "elevated");
    let (output, _home) = nurt(&["elevated-exec"], &request, None);
    assert_eq!(output.status.code(), Some(0));
    let response = response(&output);
    assert!(response.report.elevated);
    assert_eq!(response.report.backend.as_deref(), Some("self"));
}

#[cfg(unix)]
#[test]
#[ignore = "needs sudo without a password"]
fn sudo_runs_an_elevated_read() {
    let dir = tempfile::tempdir().unwrap();
    let program = format!("find {} privilege: elevated", quoted(dir.path()));
    let config = "[privilege]\nbackends = [\"sudo\"]\n";
    let (output, _home) = nurt(&["--format", "json", &program], "", Some(config));
    let response = response(&output);
    assert_eq!(response.report.status, ReportStatus::Ok, "{response:?}");
    assert!(response.report.elevated);
    assert_eq!(response.report.backend.as_deref(), Some("sudo"));
}

#[cfg(unix)]
#[test]
#[ignore = "needs sudo without a password"]
fn sudo_writes_a_system_file_and_undo_removes_it() {
    let target = "/etc/nurt-test-priv.conf";
    Command::new("sudo")
        .args(["-n", "rm", "-f", target])
        .status()
        .ok();
    let config = "[privilege]\nbackends = [\"sudo\"]\n";
    let write = format!("write \"{target}\" \"a=1\\n\" mode: create privilege: elevated");
    let home = tempfile::tempdir().unwrap();
    let output = nurt_in(home.path(), &["--format", "json", &write], "", Some(config));
    let written = response(&output);
    assert_eq!(written.report.status, ReportStatus::Ok, "{written:?}");
    assert!(written.report.elevated);
    let op = written.report.op.expect("an entry of the account journal");
    assert!(Path::new(target).exists());
    let listed = nurt_in(
        home.path(),
        &["--format", "json", "history"],
        "",
        Some(config),
    );
    let text = String::from_utf8_lossy(&listed.stdout).into_owned();
    assert!(text.contains("elevated:sudo"), "{text}");
    assert!(
        owned_by_the_account(home.path()),
        "the journal below the home of the account holds a file of another owner"
    );
    let undo = format!("undo {op}");
    let output = nurt_in(home.path(), &["--format", "json", &undo], "", Some(config));
    let undone = response(&output);
    assert_eq!(undone.report.status, ReportStatus::Ok, "{undone:?}");
    assert!(undone.report.elevated);
    assert!(!Path::new(target).exists());
    assert!(
        owned_by_the_account(home.path()),
        "the undo left a file of another owner in the journal"
    );
    Command::new("sudo")
        .args(["-n", "rm", "-f", target])
        .status()
        .ok();
}

#[cfg(unix)]
#[test]
#[ignore = "needs doas"]
fn doas_runs_an_elevated_read() {
    let dir = tempfile::tempdir().unwrap();
    let program = format!("find {} privilege: elevated", quoted(dir.path()));
    let config = "[privilege]\nbackends = [\"doas\"]\n";
    let (output, _home) = nurt(&["--format", "json", &program], "", Some(config));
    let response = response(&output);
    assert_eq!(response.report.backend.as_deref(), Some("doas"));
}

#[cfg(unix)]
#[test]
#[ignore = "needs run0 with a polkit rule that allows it without a password"]
fn run0_runs_an_elevated_read() {
    let dir = tempfile::tempdir().unwrap();
    let program = format!("find {} privilege: elevated", quoted(dir.path()));
    let config = "[privilege]\nbackends = [\"run0\"]\n";
    let (output, _home) = nurt(&["--format", "json", &program], "", Some(config));
    let response = response(&output);
    assert_eq!(response.report.backend.as_deref(), Some("run0"));
}

#[cfg(unix)]
fn has_program(name: &str) -> bool {
    Command::new("sh")
        .args(["-c", &format!("command -v {name}")])
        .output()
        .is_ok_and(|output| output.status.success())
}

#[cfg(unix)]
fn shell(command: &str) -> bool {
    Command::new("sh")
        .args(["-c", command])
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(unix)]
fn run_json(home: &Path, program: &str) -> Response {
    let output = nurt_in(home, &["--format", "json", program], "", None);
    response(&output)
}

#[cfg(unix)]
#[test]
#[ignore = "needs root, apt and network access to a Debian repository"]
fn package_install_with_privilege_elevated_is_undone_by_removal() {
    if !has_program("apt-get") || !has_program("dpkg") || !running_as_root() {
        return;
    }
    let package = "hello";
    shell(&format!("apt-get remove -y {package} > /dev/null 2>&1"));
    let home = tempfile::tempdir().unwrap();
    let installed = run_json(
        home.path(),
        &format!("package.install [\"{package}\"] manager: apt privilege: elevated"),
    );
    assert_eq!(installed.report.status, ReportStatus::Ok, "{installed:?}");
    assert!(installed.report.elevated);
    assert!(shell(&format!("dpkg -s {package} > /dev/null 2>&1")));
    let op = installed.report.op.expect("an entry number");
    let undone = run_json(home.path(), &format!("undo {op}"));
    assert_eq!(undone.report.status, ReportStatus::Ok, "{undone:?}");
    assert!(!shell(&format!("dpkg -s {package} > /dev/null 2>&1")));
}

/// Removes the test unit when the test ends, also when an assertion fails.
#[cfg(unix)]
struct UnitGuard {
    unit: &'static str,
    file: String,
}

#[cfg(unix)]
impl Drop for UnitGuard {
    fn drop(&mut self) {
        shell(&format!(
            "systemctl stop {unit}; systemctl disable {unit}; rm -f {file}; systemctl daemon-reload; systemctl reset-failed {unit}",
            unit = self.unit,
            file = self.file
        ));
    }
}

#[cfg(unix)]
#[test]
#[ignore = "needs root and systemd"]
fn service_start_and_stop_with_privilege_elevated_are_undone() {
    if !has_program("systemctl") || !running_as_root() || !Path::new("/run/systemd/system").exists()
    {
        return;
    }
    let unit = "nurt-test-priv";
    let file = format!("/etc/systemd/system/{unit}.service");
    let _guard = UnitGuard {
        unit,
        file: file.clone(),
    };
    std::fs::write(
        &file,
        "[Unit]\nDescription=nurt test unit\n[Service]\nExecStart=/bin/sleep 3600\n",
    )
    .unwrap();
    assert!(shell("systemctl daemon-reload"));
    let active = || shell(&format!("systemctl is-active --quiet {unit}"));
    let home = tempfile::tempdir().unwrap();
    let call = |verb: &str| {
        run_json(
            home.path(),
            &format!("services name: \"{unit}.service\" |> {verb} privilege: elevated"),
        )
    };
    let started = call("start");
    assert_eq!(started.report.status, ReportStatus::Ok, "{started:?}");
    assert!(active());
    let op = started.report.op.expect("an entry number");
    let undone = run_json(home.path(), &format!("undo {op}"));
    assert_eq!(undone.report.status, ReportStatus::Ok, "{undone:?}");
    assert!(!active());
    let started = call("start");
    assert_eq!(started.report.status, ReportStatus::Ok, "{started:?}");
    let stopped = call("stop");
    assert_eq!(stopped.report.status, ReportStatus::Ok, "{stopped:?}");
    assert!(!active());
    let op = stopped.report.op.expect("an entry number");
    let undone = run_json(home.path(), &format!("undo {op}"));
    assert_eq!(undone.report.status, ReportStatus::Ok, "{undone:?}");
    assert!(active());
}

#[cfg(unix)]
#[test]
#[ignore = "needs root and systemd"]
fn service_enable_with_privilege_elevated_is_undone_to_the_previous_start_type() {
    if !has_program("systemctl") || !running_as_root() || !Path::new("/run/systemd/system").exists()
    {
        return;
    }
    let unit = "nurt-test-priv-enable";
    let file = format!("/etc/systemd/system/{unit}.service");
    let _guard = UnitGuard {
        unit,
        file: file.clone(),
    };
    std::fs::write(
        &file,
        "[Unit]\nDescription=nurt test unit\n[Service]\nExecStart=/bin/sleep 3600\n[Install]\nWantedBy=multi-user.target\n",
    )
    .unwrap();
    assert!(shell("systemctl daemon-reload"));
    assert!(shell(&format!("systemctl disable {unit} > /dev/null 2>&1")));
    let enabled = |expected: &str| {
        let output = Command::new("systemctl")
            .args(["is-enabled", unit])
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).trim() == expected
    };
    assert!(enabled("disabled"));
    let home = tempfile::tempdir().unwrap();
    let changed = run_json(
        home.path(),
        &format!("services name: \"{unit}.service\" |> enable privilege: elevated"),
    );
    assert_eq!(changed.report.status, ReportStatus::Ok, "{changed:?}");
    assert!(enabled("enabled"));
    let op = changed.report.op.expect("an entry number");
    let undone = run_json(home.path(), &format!("undo {op}"));
    assert_eq!(undone.report.status, ReportStatus::Ok, "{undone:?}");
    assert!(enabled("disabled"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
