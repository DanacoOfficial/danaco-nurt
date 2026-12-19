// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-remote/src/tests/engine_session.rs
// Responsibility:   Tests of the phases over a local shell that plays the login shell of a host.
// Dependencies:     nurt_testkit
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use nurt_contracts::services::{
    ProcessHost, ProgramInput, ProgramOutcome, ProgramSpec, ServiceChild, ServiceSpawnSpec,
};
use nurt_testkit::ctx::TestContext;

use super::*;
use crate::args::{Via, WinAuth};

/// A fake engine: it reads the session and answers `initialize` and `run`.
const ENGINE: &str = "#!/bin/sh\ncat > \"$HOME/session\"\necho '{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"version\":\"0.0.0-test\"}}'\necho '{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"report\":{\"status\":\"ok\",\"kind\":\"read\",\"op\":7}}}'\n";

/// The process host of the tests: a run of `ssh` runs its remote words with
/// the local `sh`, as the login shell of a host does, in the home `home`.
struct LocalShell {
    home: PathBuf,
    scripts: Mutex<Vec<String>>,
}

impl ProcessHost for LocalShell {
    /// Returns the program as it is named.
    fn resolve_program(&self, program: &str, _cwd: &Path) -> Result<PathBuf> {
        Ok(PathBuf::from(program))
    }

    /// Runs the remote words of a run of `ssh` with the local `sh` and
    /// returns their exit code and streams.
    fn run_program(&self, spec: &ProgramSpec, _cancel: &CancelToken) -> Result<ProgramOutcome> {
        assert_eq!(spec.program, "ssh");
        let host = spec.args.iter().position(|arg| arg == "--").unwrap() + 1;
        let line = spec.args[host + 1..].join(" ");
        self.scripts.lock().unwrap().push(line.clone());
        let mut child = std::process::Command::new("sh")
            .arg("-c")
            .arg(&line)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &self.home)
            .env("TMPDIR", self.home.join("tmp"))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let input = match &spec.stdin {
            ProgramInput::Bytes(bytes) => bytes.clone(),
            _ => Vec::new(),
        };
        let mut stdin = child.stdin.take().unwrap();
        let _ = stdin.write_all(&input);
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        Ok(ProgramOutcome {
            program_path: PathBuf::from("ssh"),
            exit_code: output.status.code(),
            stdout: output.stdout,
            stderr: output.stderr,
            ..ProgramOutcome::default()
        })
    }

    /// Fails with `E_UNSUPPORTED`: the tests start no services.
    fn spawn_service(&self, _spec: &ServiceSpawnSpec) -> Result<Box<dyn ServiceChild>> {
        Err(Error::new(ErrorCode::Unsupported, "no services"))
    }
}

/// The home, the shell and the engine file of one test.
struct World {
    home: PathBuf,
    shell: Arc<LocalShell>,
    engine: PathBuf,
}

impl World {
    /// Creates the home `name` of one test with its engine file.
    fn new(name: &str) -> Self {
        let home =
            std::env::temp_dir().join(format!("nurt-remote-session-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("tmp")).unwrap();
        let engine = home.join("engine-file");
        std::fs::write(&engine, ENGINE).unwrap();
        let shell = Arc::new(LocalShell {
            home: home.clone(),
            scripts: Mutex::new(Vec::new()),
        });
        Self {
            home,
            shell,
            engine,
        }
    }

    /// Builds a context whose process host is the local shell.
    fn ctx(&self) -> ExecCtx {
        TestContext::new()
            .with_process_host(self.shell.clone())
            .builder()
            .build()
    }

    /// Returns the options of the mode `mode` with the engine file of the test.
    fn options(&self, mode: EngineMode) -> EngineOptions {
        EngineOptions {
            mode,
            source: SourceOptions {
                file: Some(self.engine.clone()),
                dir: None,
                max_bytes: 1 << 20,
            },
            stale_after: Duration::from_secs(3600),
            transfer_wait: Duration::from_secs(30),
        }
    }

    /// Counts the temporary directories of engines left in the home.
    fn engine_dirs(&self) -> usize {
        std::fs::read_dir(self.home.join("tmp"))
            .unwrap()
            .filter(|entry| {
                entry
                    .as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(super::super::DIR_PREFIX)
            })
            .count()
    }

    /// Counts the runs of `ssh` so far.
    fn connections(&self) -> usize {
        self.shell.scripts.lock().unwrap().len()
    }
}

impl Drop for World {
    /// Removes the home of the test.
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

/// The target `web01` whose engine program is `nurt`.
fn target(nurt: &str) -> Target {
    Target {
        host: "web01".to_owned(),
        via: Via::Ssh,
        user: None,
        port: None,
        identity: None,
        domain: String::new(),
        password: None,
        auth: WinAuth::Ntlm,
        verify_tls: true,
        accept_new_host: false,
        nurt: nurt.to_owned(),
        wait: Duration::from_secs(30),
    }
}

/// The words that start the installed engine `nurt`.
fn installed(nurt: &str) -> Vec<String> {
    vec![nurt.to_owned(), "serve".to_owned(), "--stdio".to_owned()]
}

/// Covers the case: `auto` without `nurt` uploads, runs and removes a temporary engine.
#[cfg(target_os = "linux")]
#[test]
fn auto_without_nurt_uploads_runs_and_removes_an_engine() {
    let world = World::new("auto");
    let nurt = "nurt-absent-program";
    let served = serve(
        &world.ctx(),
        &target(nurt),
        &world.options(EngineMode::Auto),
        "session\n",
        &installed(nurt),
    )
    .unwrap();
    assert_eq!(served.outcome.code, Some(0));
    let answer = protocol::answer(&String::from_utf8_lossy(&served.outcome.stdout)).unwrap();
    assert_eq!(answer.op, Some(7));
    let uploaded = served.uploaded.unwrap();
    assert_eq!(uploaded.version.as_deref(), Some("0.0.0-test"));
    assert_eq!(uploaded.sha256, source::sha256_hex(ENGINE.as_bytes()));
    assert_eq!(uploaded.origin, source::Origin::File);
    let state = uploaded.state.unwrap();
    assert!(state.starts_with(world.home.to_str().unwrap()), "{state}");
    assert!(Path::new(&state).is_dir());
    assert_eq!(
        std::fs::read_to_string(world.home.join("session")).unwrap(),
        "session\n"
    );
    assert_eq!(
        world.engine_dirs(),
        0,
        "the directory of the engine is removed"
    );
    assert_eq!(world.connections(), 3);
}

/// Covers the case: `auto` with `nurt` runs it in one connection and uploads nothing.
#[cfg(target_os = "linux")]
#[test]
fn auto_with_nurt_runs_it_in_one_connection() {
    let world = World::new("installed");
    let nurt = world.engine.to_str().unwrap().to_owned();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&world.engine, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let served = serve(
        &world.ctx(),
        &target(&nurt),
        &world.options(EngineMode::Auto),
        "s\n",
        &installed(&nurt),
    )
    .unwrap();
    assert!(served.uploaded.is_none());
    assert_eq!(world.connections(), 1);
    assert!(String::from_utf8_lossy(&served.outcome.stdout).contains("\"op\":7"));
}

/// Covers the case: `upload` probes, uploads and runs in three connections.
#[cfg(target_os = "linux")]
#[test]
fn upload_probes_uploads_and_runs() {
    let world = World::new("upload");
    let served = serve(
        &world.ctx(),
        &target("nurt"),
        &world.options(EngineMode::Upload),
        "s\n",
        &installed("nurt"),
    )
    .unwrap();
    assert!(served.uploaded.is_some());
    assert_eq!(world.connections(), 3);
    let scripts = world.shell.scripts.lock().unwrap().clone();
    assert!(scripts[0].contains("uname -s"));
    assert!(scripts[1].contains("gzip -dc"));
    assert!(scripts[2].contains("serve --stdio --framing ndjson"));
}

/// Covers the case: a file that is no program is refused before any upload.
#[cfg(target_os = "linux")]
#[test]
fn a_file_that_is_no_program_is_refused_before_the_upload() {
    let world = World::new("refused");
    std::fs::write(&world.engine, "plain text").unwrap();
    let error = serve(
        &world.ctx(),
        &target("nurt"),
        &world.options(EngineMode::Upload),
        "s\n",
        &installed("nurt"),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    assert_eq!(world.connections(), 1, "only the probe ran");
    assert_eq!(world.engine_dirs(), 0);
}

/// Covers the case: an installed engine that fails with another code is not replaced by an upload.
#[cfg(target_os = "linux")]
#[test]
fn a_failing_installed_engine_is_not_replaced() {
    let world = World::new("broken");
    let broken = world.home.join("broken-nurt");
    std::fs::write(&broken, "#!/bin/sh\necho broken >&2\nexit 3\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&broken, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let nurt = broken.to_str().unwrap().to_owned();
    let served = serve(
        &world.ctx(),
        &target(&nurt),
        &world.options(EngineMode::Auto),
        "s\n",
        &installed(&nurt),
    )
    .unwrap();
    assert_eq!(served.outcome.code, Some(3));
    assert!(served.uploaded.is_none());
    assert_eq!(world.connections(), 1);
}

/// Covers the case: a login shell without `sh` runs the installed words.
#[test]
fn a_shell_without_sh_is_recognised() {
    let windows = Outcome {
        code: Some(1),
        stdout: Vec::new(),
        stderr: b"'sh' is not recognized as an internal or external command,".to_vec(),
    };
    assert!(shell_without_sh(&windows));
    let answered = Outcome {
        code: Some(1),
        stdout: b"{\"jsonrpc\":\"2.0\"}\n".to_vec(),
        stderr: windows.stderr.clone(),
    };
    assert!(!shell_without_sh(&answered));
    let linux = Outcome {
        code: Some(127),
        stdout: Vec::new(),
        stderr: b"sh: nurt: not found".to_vec(),
    };
    assert!(!shell_without_sh(&linux));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
