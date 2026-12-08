// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git/src/hooks_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (hooks_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::sync::Mutex;

use nurt_contracts::services::{ServiceChild, ServiceSpawnSpec};

use super::*;

struct ScriptedHost {
    exit_code: Option<i32>,
    timed_out: bool,
    seen: Mutex<Vec<ProgramSpec>>,
}

impl ScriptedHost {
    fn exiting(code: i32) -> Self {
        Self {
            exit_code: Some(code),
            timed_out: false,
            seen: Mutex::new(Vec::new()),
        }
    }
}

impl ProcessHost for ScriptedHost {
    fn resolve_program(&self, program: &str, _cwd: &Path) -> Result<PathBuf> {
        Ok(PathBuf::from(program))
    }

    fn run_program(&self, spec: &ProgramSpec, _cancel: &CancelToken) -> Result<ProgramOutcome> {
        self.seen.lock().unwrap().push(spec.clone());
        Ok(ProgramOutcome {
            program_path: PathBuf::from(&spec.program),
            exit_code: self.exit_code,
            timed_out: self.timed_out,
            stderr: b"line one\nline two\n".to_vec(),
            ..ProgramOutcome::default()
        })
    }

    fn spawn_service(&self, _spec: &ServiceSpawnSpec) -> Result<Box<dyn ServiceChild>> {
        Err(Error::new(
            ErrorCode::Unsupported,
            "services are not used by hooks",
        ))
    }
}

fn write_hook(dir: &Path, hook: Hook, executable: bool) {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(hook.file_name());
    std::fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if executable { 0o755 } else { 0o644 };
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    }
    #[cfg(not(unix))]
    let _ = executable;
}

#[test]
fn default_directory_is_hooks_in_the_common_directory() {
    let dir = HookDir::new(Path::new("/r/.git"), Some(Path::new("/r")), None, None);
    assert_eq!(dir.dir(), Path::new("/r/.git/hooks"));
    assert_eq!(dir.cwd(), Path::new("/r"));
    let bare = HookDir::new(Path::new("/srv/r.git"), None, Some(""), None);
    assert_eq!(bare.dir(), Path::new("/srv/r.git/hooks"));
    assert_eq!(bare.cwd(), Path::new("/srv/r.git"));
}

#[test]
fn hooks_path_expands_home_and_keeps_absolute_paths() {
    let home = Path::new("/home/user");
    let dir = HookDir::new(
        Path::new("/r/.git"),
        Some(Path::new("/r")),
        Some("~/hooks"),
        Some(home),
    );
    assert_eq!(dir.dir(), Path::new("/home/user/hooks"));
    let absolute = HookDir::new(
        Path::new("/r/.git"),
        Some(Path::new("/r")),
        Some("/opt/hooks"),
        None,
    );
    assert_eq!(absolute.dir(), Path::new("/opt/hooks"));
}

#[test]
fn relative_hooks_path_is_resolved_against_the_directory_hooks_run_in() {
    let dir = HookDir::new(
        Path::new("/r/.git"),
        Some(Path::new("/r")),
        Some(".githooks"),
        Some(Path::new("/home/user")),
    );
    assert_eq!(dir.dir(), Path::new("/r/.githooks"));
    let bare = HookDir::new(Path::new("/srv/r.git"), None, Some("custom"), None);
    assert_eq!(bare.dir(), Path::new("/srv/r.git/custom"));
    let no_home = HookDir::new(
        Path::new("/r/.git"),
        Some(Path::new("/r")),
        Some("~/h"),
        None,
    );
    assert_eq!(no_home.dir(), Path::new("/r/~/h"));
}

#[test]
fn hook_in_a_directory_with_spaces_is_found_and_run_by_its_full_path() {
    let temp = tempfile::tempdir().unwrap();
    let workdir = temp.path().join("my repo");
    let common = workdir.join(".git");
    write_hook(&common.join("hooks"), Hook::PostCommit, true);
    let dir = HookDir::new(&common, Some(workdir.as_path()), None, None);
    assert!(dir.has_any(&[Hook::PreCommit, Hook::PostCommit]));
    let host = ScriptedHost::exiting(0);
    let request = HookRequest::new(Hook::PostCommit, Duration::from_secs(1));
    let ran = run(&host, &dir, request, &CancelToken::new())
        .unwrap()
        .unwrap();
    assert_eq!(ran.program, common.join("hooks").join("post-commit"));
    let seen = host.seen.lock().unwrap();
    assert_eq!(seen[0].program, ran.program.display().to_string());
    assert_eq!(seen[0].cwd, workdir);
}

#[cfg(unix)]
#[test]
fn directory_named_like_a_hook_is_not_a_hook() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(temp.path().join("hooks").join("pre-commit")).unwrap();
    let dir = HookDir::new(temp.path(), Some(temp.path()), None, None);
    assert!(dir.find(Hook::PreCommit).is_none());
}

#[test]
fn failure_without_exit_code_or_signal_is_reported_as_abnormal() {
    let run = HookRun {
        hook: Hook::PrePush,
        program: PathBuf::from("h"),
        outcome: ProgramOutcome::default(),
    };
    assert!(!run.succeeded());
    let error = run.into_result(None).unwrap_err();
    assert_eq!(error.code(), ErrorCode::GitHook);
    assert!(error.data().message.contains("ended abnormally"));
}

#[test]
fn only_the_last_lines_of_standard_error_are_kept() {
    let stderr: String = (1..=30).map(|number| format!("line {number}\n")).collect();
    let run = HookRun {
        hook: Hook::PreCommit,
        program: PathBuf::from("h"),
        outcome: ProgramOutcome {
            exit_code: Some(2),
            stderr: stderr.into_bytes(),
            ..ProgramOutcome::default()
        },
    };
    let error = run.into_result(None).unwrap_err();
    let sample = error.data().sample.clone();
    assert_eq!(sample.len(), ERROR_SAMPLE_LINES);
    assert_eq!(sample[0], "line 11");
    assert_eq!(sample[ERROR_SAMPLE_LINES - 1], "line 30");
}

#[test]
fn missing_hook_is_not_run() {
    let temp = tempfile::tempdir().unwrap();
    let dir = HookDir::new(temp.path(), Some(temp.path()), None, None);
    let host = ScriptedHost::exiting(0);
    let request = HookRequest::new(Hook::PreCommit, Duration::from_secs(5));
    let ran = run(&host, &dir, request, &CancelToken::new()).unwrap();
    assert!(ran.is_none());
    assert!(host.seen.lock().unwrap().is_empty());
    assert!(!dir.has_any(&[Hook::PreCommit, Hook::CommitMsg]));
}

#[cfg(unix)]
#[test]
fn hook_without_execute_permission_is_skipped() {
    let temp = tempfile::tempdir().unwrap();
    write_hook(&temp.path().join("hooks"), Hook::CommitMsg, false);
    let dir = HookDir::new(temp.path(), Some(temp.path()), None, None);
    assert!(dir.find(Hook::CommitMsg).is_none());
}

#[test]
fn executable_hook_runs_with_arguments_environment_and_limit() {
    let temp = tempfile::tempdir().unwrap();
    write_hook(&temp.path().join("hooks"), Hook::CommitMsg, true);
    let dir = HookDir::new(temp.path(), Some(temp.path()), None, None);
    let host = ScriptedHost::exiting(0);
    let mut request = HookRequest::new(Hook::CommitMsg, Duration::from_millis(1500));
    request.args = vec!["/tmp/msg".to_owned()];
    request.env = vec![EnvVar {
        name: "GIT_INDEX_FILE".to_owned(),
        value: Some("/r/.git/index".to_owned()),
    }];
    let ran = run(&host, &dir, request, &CancelToken::new())
        .unwrap()
        .unwrap();
    assert!(ran.succeeded());
    let seen = host.seen.lock().unwrap();
    assert_eq!(seen[0].args, vec!["/tmp/msg".to_owned()]);
    assert_eq!(seen[0].timeout_ms, Some(1500));
    assert_eq!(seen[0].cwd, temp.path());
    assert_eq!(seen[0].env[0].name, "GIT_INDEX_FILE");
    assert!(ran.into_result(None).is_ok());
}

#[test]
fn failing_hook_becomes_git_hook_error_with_fix_and_output() {
    let run = HookRun {
        hook: Hook::PreCommit,
        program: PathBuf::from("/r/.git/hooks/pre-commit"),
        outcome: ProgramOutcome {
            exit_code: Some(1),
            stderr: b"lint failed\n".to_vec(),
            ..ProgramOutcome::default()
        },
    };
    let error = run
        .into_result(Some(
            "git.commit \"/r\" message: \"x\" hooks: false".to_owned(),
        ))
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::GitHook);
    let data = error.data();
    assert_eq!(data.problem.as_deref(), Some("pre-commit"));
    assert_eq!(data.sample, vec!["lint failed".to_owned()]);
    assert!(data.fix[0].ends_with("hooks: false"));
    assert!(
        data.message
            .starts_with("the pre-commit hook exited with code 1")
    );
}

#[test]
fn timed_out_and_cancelled_hooks_map_to_their_codes() {
    let base = HookRun {
        hook: Hook::CommitMsg,
        program: PathBuf::from("h"),
        outcome: ProgramOutcome {
            timed_out: true,
            ..ProgramOutcome::default()
        },
    };
    assert_eq!(
        base.clone().into_result(None).unwrap_err().code(),
        ErrorCode::Timeout
    );
    let mut cancelled = base;
    cancelled.outcome.timed_out = false;
    cancelled.outcome.cancelled = true;
    assert_eq!(
        cancelled.into_result(None).unwrap_err().code(),
        ErrorCode::Cancelled
    );
}

#[test]
fn hook_ended_by_signal_reports_the_signal() {
    let run = HookRun {
        hook: Hook::PostCommit,
        program: PathBuf::from("h"),
        outcome: ProgramOutcome {
            signal: Some(9),
            ..ProgramOutcome::default()
        },
    };
    let error = run.into_result(None).unwrap_err();
    assert!(error.data().message.contains("signal 9"));
    assert_eq!(Hook::PrePush.to_string(), "pre-push");
}

#[test]
fn scripted_host_failure_is_returned_as_outcome() {
    let temp = tempfile::tempdir().unwrap();
    write_hook(&temp.path().join("hooks"), Hook::PreCommit, true);
    let dir = HookDir::new(temp.path(), Some(temp.path()), None, None);
    let host = ScriptedHost {
        exit_code: None,
        timed_out: true,
        seen: Mutex::new(Vec::new()),
    };
    let request = HookRequest::new(Hook::PreCommit, Duration::from_secs(1));
    let ran = run(&host, &dir, request, &CancelToken::new())
        .unwrap()
        .unwrap();
    assert!(!ran.succeeded());
    assert_eq!(
        ran.into_result(None).unwrap_err().code(),
        ErrorCode::Timeout
    );
    assert!(host.resolve_program("x", temp.path()).is_ok());
    let spawn = ServiceSpawnSpec {
        program: "x".to_owned(),
        args: Vec::new(),
        cwd: temp.path().to_path_buf(),
        env: Vec::new(),
        inherit_env: true,
        temp_dir: None,
    };
    assert!(host.spawn_service(&spawn).is_err());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
