// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/tests/login_entry.rs
// Responsibility:   The executable called as a shell: `-c`, `-l`, `-`, a program file as the first argument and the lines that other programs send.
// Dependencies:     nurt_cli, nurt_contracts, nurt_core, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The executable called as a shell, on an engine with a front end of
//! recorded trees.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "assertions of a test file"
)]

use std::path::PathBuf;
use std::sync::Arc;

use nurt_cli::exit;
use nurt_cli::shell::compat::PENDING;
use nurt_cli::{EngineSource, Io, Terminal, run};
use nurt_contracts::env::Host;
use nurt_core::config::ConfigSources;
use nurt_core::fixtures::FixtureFrontend;
use nurt_core::{Engine, EngineConfig, EngineError};
use nurt_testkit::clock::VirtualClock;
use nurt_testkit::fixtures::empty_program;
use nurt_testkit::host::TestHost;

struct TestSource {
    frontend: FixtureFrontend,
    state: PathBuf,
    session: Option<&'static str>,
}

impl TestSource {
    fn new(state: PathBuf, session: Option<&'static str>) -> Self {
        Self {
            frontend: FixtureFrontend::new().with_bound("find \"/srv\"", empty_program()),
            state,
            session,
        }
    }
}

impl EngineSource for TestSource {
    fn open(&self) -> Result<Engine, EngineError> {
        let sources = match self.session {
            Some(id) => ConfigSources::isolated().with_embedded(
                serde_json::json!({"session": {"id": id}})
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
            ),
            None => ConfigSources::isolated(),
        };
        Engine::open(
            EngineConfig::new(Arc::new(VirtualClock::new()), self.host())
                .with_sources(sources)
                .with_state_dir(&self.state)
                .with_frontend(Arc::new(self.frontend.clone())),
        )
    }

    fn host(&self) -> Arc<dyn Host> {
        Arc::new(TestHost::linux())
    }
}

struct Outcome {
    code: u8,
    out: String,
    err: String,
}

fn invoke_on(source: &TestSource, args: &[&str], stdin: &str) -> Outcome {
    let words: Vec<String> = args.iter().map(|word| (*word).to_owned()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut input = stdin.as_bytes();
    let code = run(
        &words,
        &mut Io {
            out: &mut out,
            err: &mut err,
            input: &mut input,
            terminal: Terminal::default(),
        },
        source,
    );
    Outcome {
        code,
        out: String::from_utf8(out).unwrap(),
        err: String::from_utf8(err).unwrap(),
    }
}

fn invoke(args: &[&str], stdin: &str) -> Outcome {
    let temp = tempfile::tempdir().unwrap();
    invoke_on(
        &TestSource::new(temp.path().join("state"), None),
        args,
        stdin,
    )
}

fn reached_the_engine(outcome: &Outcome) -> bool {
    outcome.out.contains("E_UNSUPPORTED") && !outcome.out.contains("has no fixture")
}

#[test]
fn cd_and_export_are_kept_between_the_calls_of_a_session() {
    let temp = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let root = work.path().canonicalize().unwrap();
    std::fs::create_dir(root.join("sub")).unwrap();
    let state = temp.path().join("state");
    let source = TestSource::new(state.clone(), Some("agent-1"));
    let target = root.join("sub").display().to_string();
    let moved = invoke_on(&source, &["-c", &format!("cd {target}")], "");
    assert_eq!(moved.code, exit::SUCCESS, "{}", moved.err);
    assert_eq!(invoke_on(&source, &["-c", "cd"], "").out.trim(), target);
    let exported = invoke_on(&source, &["-c", "export CI=1 NAME=\"a b\""], "");
    assert_eq!(exported.code, exit::SUCCESS, "{}", exported.err);
    let listed = invoke_on(&source, &["-c", "export"], "");
    assert!(listed.out.contains("export CI=\"1\""), "{}", listed.out);
    assert!(listed.out.contains("export NAME=\"a b\""), "{}", listed.out);
    invoke_on(&source, &["-c", "unset CI"], "");
    let after = invoke_on(&source, &["-c", "export"], "");
    assert!(!after.out.contains("CI="), "{}", after.out);
    assert!(after.out.contains("NAME="), "{}", after.out);
    let other = TestSource::new(state, Some("agent-2"));
    assert_ne!(invoke_on(&other, &["-c", "cd"], "").out.trim(), target);
}

#[test]
fn aliases_are_kept_between_the_calls_of_a_session() {
    let temp = tempfile::tempdir().unwrap();
    let source = TestSource::new(temp.path().join("state"), Some("agent-3"));
    let defined = invoke_on(&source, &["-c", "alias fs = \"find \\\"/srv\\\"\""], "");
    assert_eq!(defined.code, exit::SUCCESS, "{}", defined.err);
    let used = invoke_on(&source, &["-c", "alias"], "");
    assert!(used.out.contains("alias fs = "), "{}", used.out);
}

#[test]
fn without_a_session_the_change_lasts_for_one_call_and_says_so() {
    let work = tempfile::tempdir().unwrap();
    let line = format!("cd {}", work.path().canonicalize().unwrap().display());
    let outcome = invoke(&["-c", &line], "");
    assert_eq!(outcome.code, exit::SUCCESS, "{}", outcome.err);
    assert!(
        outcome.err.contains("the change lasts only for this call"),
        "{}",
        outcome.err
    );
}

#[test]
fn the_option_c_runs_a_program_of_the_language() {
    let outcome = invoke(&["-c", "find \"/srv\""], "");
    assert!(reached_the_engine(&outcome), "{}", outcome.out);
    assert!(outcome.err.is_empty(), "{}", outcome.err);
}

#[test]
fn grouped_options_and_the_login_option_run_the_same_line() {
    for args in [
        vec!["-lc", "find \"/srv\""],
        vec!["--login", "-c", "find \"/srv\""],
        vec!["-l", "-c", "find \"/srv\""],
    ] {
        let outcome = invoke(&args, "");
        assert!(reached_the_engine(&outcome), "{args:?}: {}", outcome.out);
    }
}

#[test]
fn the_option_c_without_a_program_is_a_usage_error() {
    let outcome = invoke(&["-c"], "");
    assert_eq!(outcome.code, exit::USAGE);
    assert!(
        outcome.err.contains("`-c` needs a program"),
        "{}",
        outcome.err
    );
}

#[test]
fn shell_text_without_a_translation_waits_for_the_compatibility_interpreter() {
    let outcome = invoke(&["-c", "ls | wc -l"], "");
    assert_eq!(outcome.code, exit::FAILURE);
    assert!(outcome.err.contains(PENDING), "{}", outcome.err);
    assert!(outcome.err.contains("ls | wc -l"), "{}", outcome.err);
}

#[test]
fn a_program_of_the_language_that_fails_keeps_its_own_error() {
    let outcome = invoke(&["-c", "nurt-absent-command \"/srv\""], "");
    assert!(outcome.out.contains("has no fixture"), "{}", outcome.out);
    assert!(!outcome.err.contains(PENDING), "{}", outcome.err);
}

#[test]
fn a_dash_reads_the_program_from_the_standard_input() {
    let outcome = invoke(&["-"], "find \"/srv\"\n");
    assert!(reached_the_engine(&outcome), "{}", outcome.out);
}

#[test]
fn a_program_file_as_the_first_argument_runs_with_its_shebang_line() {
    let work = tempfile::tempdir().unwrap();
    let file = work.path().join("scan.nurt");
    std::fs::write(&file, "#!/usr/bin/env nurt\nfind \"/srv\"\n").unwrap();
    let outcome = invoke(&[file.to_str().unwrap()], "");
    assert!(reached_the_engine(&outcome), "{}", outcome.out);
    assert!(outcome.err.is_empty(), "{}", outcome.err);
}

#[test]
fn a_file_after_the_login_option_runs_as_a_file() {
    let work = tempfile::tempdir().unwrap();
    let file = work.path().join("scan.nurt");
    std::fs::write(&file, "find \"/srv\"\n").unwrap();
    let outcome = invoke(&["-l", file.to_str().unwrap()], "");
    assert!(reached_the_engine(&outcome), "{}", outcome.out);
}

#[test]
fn a_shell_script_given_to_the_stand_in_waits_for_the_compatibility_interpreter() {
    let outcome = invoke(&["--posix", "/srv/deploy.sh"], "");
    assert_eq!(outcome.code, exit::FAILURE);
    assert!(outcome.err.contains(PENDING), "{}", outcome.err);
}

#[cfg(unix)]
mod programs {
    use super::*;

    #[test]
    fn a_simple_command_starts_its_program_without_a_shell() {
        assert_eq!(invoke(&["-c", "true"], "").code, exit::SUCCESS);
        assert_eq!(invoke(&["-c", "false"], "").code, exit::FAILURE);
    }

    #[test]
    fn quoted_words_reach_the_program_as_single_arguments() {
        let work = tempfile::tempdir().unwrap();
        let target = work.path().join("a b");
        let line = format!("test -d '{}'", work.path().display());
        assert_eq!(invoke(&["-c", &line], "").code, exit::SUCCESS);
        let missing = format!("test -e '{}'", target.display());
        assert_eq!(invoke(&["-c", &missing], "").code, exit::FAILURE);
    }

    #[test]
    fn a_quoted_command_that_cannot_start_is_reported() {
        let outcome = invoke(&["-c", "nurt-absent-tool '/srv/x.git'"], "");
        assert_eq!(outcome.code, exit::FAILURE);
        assert!(outcome.err.contains("cannot start"), "{}", outcome.err);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
