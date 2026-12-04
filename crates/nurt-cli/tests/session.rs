// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/tests/session.rs
// Responsibility:   Invocations of the command line on an engine with a front end of recorded trees and virtual components.
// Dependencies:     nurt_contracts, nurt_core, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Invocations of the command line on an engine with a front end of recorded
//! trees and virtual components.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "assertions of a test file"
)]

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use nurt_cli::complete::Vocabulary;
use nurt_cli::exit;
use nurt_cli::repl::{EditorLines, Input, Interrupt, LineSource, PlainLines, Session, banner_for};
use nurt_cli::{EngineSource, Io, Terminal, run};
use nurt_contracts::ast::AstDocument;
use nurt_contracts::bound::BoundDocument;
use nurt_contracts::config::Config;
use nurt_contracts::env::Host;
use nurt_contracts::envelope::{Language, Response};
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::kinds::SyntaxVariant;
use nurt_core::config::ConfigSources;
use nurt_core::engine::{SkipReason, SkippedVolume, VolumeProbe};
use nurt_core::fixtures::FixtureFrontend;
use nurt_core::{Compiled, Corrected, Engine, EngineConfig, EngineError, Frontend};
use nurt_testkit::clock::VirtualClock;
use nurt_testkit::fixtures::empty_program;
use nurt_testkit::host::TestHost;

struct TestSource {
    frontend: FixtureFrontend,
    state: PathBuf,
}

impl EngineSource for TestSource {
    fn open(&self) -> Result<Engine, EngineError> {
        Engine::open(
            EngineConfig::new(Arc::new(VirtualClock::new()), self.host())
                .with_sources(ConfigSources::isolated())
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

fn source(temp: &tempfile::TempDir) -> TestSource {
    TestSource {
        frontend: FixtureFrontend::new()
            .with_bound("find \"/srv\"", empty_program())
            .with_bound("history limit: 5", empty_program())
            .with_bound("undo", empty_program())
            .with_bound("redo", empty_program())
            .with_error(
                "remvoe \"/tmp/a\"",
                Error::new(ErrorCode::UnknownCommand, "unknown command `remvoe`")
                    .with_fix("remove \"/tmp/a\""),
            ),
        state: temp.path().join("state"),
    }
}

fn invoke(source: &dyn EngineSource, args: &[&str], stdin: &str, terminal: Terminal) -> Outcome {
    let words: Vec<String> = args.iter().map(|word| (*word).to_owned()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut input = stdin.as_bytes();
    let code = run(
        &words,
        &mut Io {
            out: &mut out,
            err: &mut err,
            input: &mut input,
            terminal,
        },
        source,
    );
    Outcome {
        code,
        out: String::from_utf8(out).unwrap(),
        err: String::from_utf8(err).unwrap(),
    }
}

fn call(args: &[&str]) -> Outcome {
    let temp = tempfile::tempdir().unwrap();
    invoke(&source(&temp), args, "", Terminal::default())
}

#[test]
fn version_options_print_the_fixed_lines() {
    let version = env!("CARGO_PKG_VERSION");
    let short = call(&["-V"]);
    assert_eq!(
        (short.code, short.out.as_str()),
        (0, format!("nurt {version}\n").as_str())
    );
    let full = call(&["--version"]);
    assert_eq!(full.code, 0);
    let lines: Vec<&str> = full.out.lines().collect();
    assert!(lines[0].starts_with(&format!("nurt {version}")));
    assert_eq!(
        lines[1..],
        [
            "Copyright (c) 2026 Danaco Holding Group Sp. z o.o. All rights reserved.",
            "License: Apache-2.0"
        ]
    );
    let sub = call(&["version"]);
    assert_eq!((sub.code, sub.out), (0, full.out));
}

#[test]
fn help_option_starts_with_the_description() {
    let help = call(&["--help"]);
    let lines: Vec<&str> = help.out.lines().collect();
    assert_eq!(
        lines[0],
        "Command shell and language where every change can be undone."
    );
    assert!(lines[2].starts_with("Usage:"));
}

#[test]
fn help_subcommand_starts_with_the_introduction() {
    let help = call(&["help"]);
    assert!(help.out.starts_with(&format!(
        "Danaco Nurt {} - command shell and language where every change can be undone\n",
        env!("CARGO_PKG_VERSION")
    )));
    assert_eq!(help.code, 0);
}

#[test]
fn program_with_a_language_error_exits_nonzero_and_names_the_fix() {
    let outcome = call(&["remvoe", "\"/tmp/a\""]);
    assert_eq!(outcome.code, exit::FAILURE);
    assert!(outcome.out.contains("E_UNKNOWN_COMMAND"));
    // The first line says the code and the message of the error; no second
    // line repeats them.
    let first = outcome.out.lines().next().unwrap();
    assert!(
        first.starts_with("ERROR ") && first.contains("E_UNKNOWN_COMMAND"),
        "{}",
        outcome.out
    );
    assert!(
        !outcome.out.lines().any(|line| line.starts_with("error ")),
        "{}",
        outcome.out
    );
}

#[test]
fn program_words_are_joined_and_run_through_the_engine() {
    let outcome = call(&["find", "\"/srv\""]);
    let unsupported = exit::for_error_code(ErrorCode::Unsupported);
    assert_eq!(outcome.code, unsupported);
    assert!(outcome.out.contains("E_UNSUPPORTED"));
    let same = call(&["exec", "find \"/srv\""]);
    assert_eq!(same.out, outcome.out);
}

#[test]
fn json_format_prints_a_valid_response_document() {
    let outcome = call(&["exec", "--format", "json", "find \"/srv\""]);
    let response: Response = serde_json::from_str(&outcome.out).unwrap();
    response.validate().unwrap();
    assert!(outcome.out.contains("\"E_UNSUPPORTED\""));
}

#[test]
fn history_shortcut_runs_the_journal_command() {
    let outcome = call(&["history", "limit:", "5"]);
    assert!(outcome.out.contains("E_UNSUPPORTED"));
    assert!(!outcome.out.contains("E_UNKNOWN_COMMAND"));
}

#[test]
fn script_runs_the_file_in_script_mode() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("find.nurt");
    std::fs::write(&file, "#!/usr/bin/env nurt\nfind \"/srv\"\n").unwrap();
    let outcome = invoke(
        &source(&temp),
        &["script", file.to_str().unwrap()],
        "",
        Terminal::default(),
    );
    assert!(outcome.out.contains("E_UNSUPPORTED"));
    let missing = call(&["script", "/absent/file.nurt"]);
    assert_eq!(missing.code, exit::FAILURE);
    assert!(missing.err.contains("cannot read"));
}

#[test]
fn usage_errors_exit_with_two() {
    for args in [
        &["exec"][..],
        &["exec", "--bogus", "find"],
        &["exec", "--limit", "x", "find"],
        &["schema"],
        &["version", "extra"],
        &["doctor", "extra"],
        &["repl", "extra"],
        &["fmt"],
        &["ast"],
        &["catalog", "a", "b"],
        &["check"],
        &["check", "-e", "find", "file"],
        &["exec", "--cursor", "c_1", "find"],
    ] {
        let outcome = call(args);
        assert_eq!(outcome.code, exit::USAGE, "{args:?}");
        assert!(outcome.err.starts_with("nurt: "), "{args:?}");
    }
}

#[test]
fn unavailable_subcommands_exit_with_three() {
    for args in [
        &["serve", "--socket", "/run/nurt.sock"][..],
        &["catalog", "check-distance"],
        #[cfg(not(feature = "mcp-http"))]
        &["mcp", "--http", "127.0.0.1:0"],
    ] {
        let outcome = call(args);
        assert_eq!(outcome.code, exit::UNAVAILABLE, "{args:?}");
        assert!(
            outcome.err.contains("is not available in this build"),
            "{args:?}"
        );
        assert!(outcome.out.is_empty(), "{args:?}");
    }
}

#[test]
fn schema_prints_the_published_schema() {
    let report = call(&["schema", "report"]);
    assert_eq!(report.code, 0);
    assert!(report.out.contains("\"$schema\""));
    let tool = call(&["schema", "tool"]);
    assert_eq!(tool.code, 0);
    let unknown = call(&["schema", "bogus"]);
    assert_eq!(unknown.code, exit::FAILURE);
    assert!(unknown.err.contains("E_UNKNOWN_VALUE"));
}

#[test]
fn check_reports_the_error_of_the_program() {
    let outcome = call(&["check", "-e", "remvoe \"/tmp/a\""]);
    assert_eq!(outcome.code, exit::FAILURE);
    assert!(outcome.err.contains("E_UNKNOWN_COMMAND"));
    assert!(outcome.err.contains("fix: remove \"/tmp/a\""));
}

#[test]
fn fmt_and_ast_report_the_error_of_the_front_end() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("a.nurt");
    std::fs::write(&file, "find \"/srv\"").unwrap();
    let fmt = invoke(
        &source(&temp),
        &["fmt", file.to_str().unwrap()],
        "",
        Terminal::default(),
    );
    assert_eq!(fmt.code, exit::for_error_code(ErrorCode::Unsupported));
    let ast = call(&["ast", "--from", "a", "--to", "json", "find \"/srv\""]);
    assert_eq!(ast.code, exit::for_error_code(ErrorCode::Unsupported));
    let bad = call(&["ast", "--from", "yaml", "x"]);
    assert_eq!(bad.code, exit::USAGE);
}

#[test]
fn ast_converts_a_tree_between_json_and_cbor() {
    let tree = r#"{"nurt":"1.0","program":{"statements":[]}}"#;
    let temp = tempfile::tempdir().unwrap();
    let json = invoke(&source(&temp), &["ast", "-"], tree, Terminal::default());
    assert_eq!(json.code, 0);
    let parsed: serde_json::Value = serde_json::from_str(&json.out).unwrap();
    assert_eq!(parsed["nurt"], "1.0");
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut input = tree.as_bytes();
    let words: Vec<String> = ["ast", "--to", "cbor", "-"].map(str::to_owned).to_vec();
    let code = run(
        &words,
        &mut Io {
            out: &mut out,
            err: &mut err,
            input: &mut input,
            terminal: Terminal::default(),
        },
        &source(&temp),
    );
    assert_eq!(code, 0);
    let decoded: serde_json::Value = ciborium::from_reader(out.as_slice()).unwrap();
    assert_eq!(decoded["nurt"], "1.0");
    let invalid = invoke(&source(&temp), &["ast", "-"], "{", Terminal::default());
    assert_eq!(invalid.code, exit::FAILURE);
}

#[test]
fn catalog_lists_the_groups_and_help_topics_report_the_missing_components() {
    let catalog = call(&["catalog"]);
    assert_eq!(catalog.code, exit::SUCCESS);
    assert!(catalog.out.contains("nurt-catalog-result/1"));
    let topic = call(&["help", "remove"]);
    assert!(topic.err.contains("E_UNSUPPORTED"));
}

#[test]
fn doctor_lists_the_checks_of_the_installation() {
    let outcome = call(&["doctor"]);
    assert_eq!(outcome.code, 0);
    for name in ["version", "state directory", "journal"] {
        assert!(outcome.out.contains(name), "{name}");
    }
    for name in nurt_cli::args::SUBCOMMANDS {
        let row = format!("subcommand {name}");
        assert_eq!(
            outcome.out.contains(&row),
            !nurt_cli::integrations::is_connected(name),
            "{row}"
        );
    }
    assert!(outcome.out.contains("writable"));
}

#[test]
fn engine_open_failure_is_reported_with_its_exit_code() {
    let temp = tempfile::tempdir().unwrap();
    let blocker = temp.path().join("file");
    std::fs::write(&blocker, b"x").unwrap();
    let mut broken = source(&temp);
    broken.state = blocker.join("state");
    let outcome = invoke(&broken, &["doctor"], "", Terminal::default());
    assert_ne!(outcome.code, 0);
    assert!(!outcome.err.is_empty());
}

#[test]
fn banner_is_printed_only_on_an_interactive_terminal() {
    let interactive = Terminal {
        stdin: true,
        stdout: true,
        stderr: true,
    };
    let version = env!("CARGO_PKG_VERSION");
    let banner = banner_for(interactive).expect("an interactive terminal gets the banner");
    assert!(
        banner.starts_with("           \u{2584}\u{2588}\u{2588}\n"),
        "{banner}"
    );
    for text in [
        "Danaco Nurt",
        "Command shell and language where every change can be undone",
        &format!("nurt {version}"),
        "Type 'help' to get started.",
        "Copyright (c) 2026 Danaco Holding Group Sp. z o.o. All rights reserved.",
    ] {
        assert!(banner.contains(text), "{text}");
    }
    assert!(banner.ends_with("\u{2588}\u{2588}\u{2580}"), "{banner}");
    let script = Terminal {
        stdin: false,
        stdout: true,
        stderr: true,
    };
    let pipe = Terminal {
        stdin: true,
        stdout: false,
        stderr: true,
    };
    assert_eq!(banner_for(script), None);
    assert_eq!(banner_for(pipe), None);
    assert_eq!(banner_for(Terminal::default()), None);
}

#[test]
fn session_without_a_terminal_prints_no_banner() {
    let temp = tempfile::tempdir().unwrap();
    let outcome = invoke(&source(&temp), &["repl"], "exit\n", Terminal::default());
    assert_eq!(outcome.code, 0);
    assert!(outcome.out.is_empty());
    assert!(outcome.err.is_empty());
}

#[test]
fn session_runs_scripted_lines_and_controls_jobs() {
    let temp = tempfile::tempdir().unwrap();
    let script = "\nfind \"/srv\"\nhelp\nhelp find\nbg find \"/srv\"\njobs\nfg\nfg\nbg\nkill 9\nkill x\nbg find \"/srv\"\nkill\njobs\nexit\nfind \"/srv\"\n";
    let outcome = invoke(&source(&temp), &["repl"], script, Terminal::default());
    assert!(outcome.out.contains("Danaco Nurt"));
    assert!(outcome.out.contains("[1] started"));
    assert!(outcome.out.contains("[1] "));
    assert!(outcome.out.contains("[2] started"));
    assert!(outcome.out.contains("[2] cancelled"));
    assert!(outcome.err.contains("nurt: no such job"));
    assert!(outcome.err.contains("`x` is not a job number"));
    assert!(outcome.err.contains("`bg` needs a program"));
    assert!(outcome.err.contains("E_UNSUPPORTED"));
    assert_eq!(outcome.out.matches("E_UNSUPPORTED").count(), 2);
    assert_eq!(outcome.code, exit::for_error_code(ErrorCode::Unsupported));
}

struct Scripted(Vec<Input>);

impl LineSource for Scripted {
    fn read_line(&mut self) -> Input {
        if self.0.is_empty() {
            Input::End
        } else {
            self.0.remove(0)
        }
    }
}

/// Lines given in order, with the base directory that the session showed
/// before each of them was read.
struct Located {
    lines: Vec<String>,
    shown: Vec<Option<String>>,
    base: Option<String>,
}

impl Located {
    fn new(lines: &[&str]) -> Self {
        Self {
            lines: lines.iter().map(|line| (*line).to_owned()).collect(),
            shown: Vec::new(),
            base: None,
        }
    }
}

impl LineSource for Located {
    fn read_line(&mut self) -> Input {
        self.shown.push(self.base.clone());
        if self.lines.is_empty() {
            Input::End
        } else {
            Input::Line(self.lines.remove(0))
        }
    }

    fn show_base(&mut self, base: Option<&str>) {
        self.base = base.map(str::to_owned);
    }
}

#[test]
fn the_session_shows_its_base_directory_before_every_line_and_cd_changes_it() {
    let temp = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let root = work.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join("a/b")).unwrap();
    let engine = source(&temp).open().unwrap();
    let mut session =
        Session::new(&engine, nurt_cli::output::Style::plain()).with_base(Some(root.clone()));
    let mut lines = Located::new(&["cd a/b", "cd ..", "cd \"./b\"", "cd"]);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    session.run(&mut lines, &mut out, &mut err).unwrap();
    let shown = |path: PathBuf| Some(path.display().to_string());
    assert_eq!(
        lines.shown,
        vec![
            shown(root.clone()),
            shown(root.join("a/b")),
            shown(root.join("a")),
            shown(root.join("a/b")),
            shown(root.join("a/b")),
        ]
    );
    assert_eq!(
        String::from_utf8(out).unwrap(),
        format!("{}\n", root.join("a/b").display())
    );
    assert!(err.is_empty(), "{}", String::from_utf8_lossy(&err));
    assert_eq!(session.base(), Some(root.join("a/b").as_path()));
    assert_eq!(session.last_exit_code(), exit::SUCCESS);
}

#[test]
fn cd_to_a_missing_directory_keeps_the_base_directory_and_fails() {
    let temp = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let root = work.path().canonicalize().unwrap();
    let engine = source(&temp).open().unwrap();
    let mut session =
        Session::new(&engine, nurt_cli::output::Style::plain()).with_base(Some(root.clone()));
    let mut lines = Located::new(&["cd missing"]);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    session.run(&mut lines, &mut out, &mut err).unwrap();
    assert!(out.is_empty());
    let message = String::from_utf8(err).unwrap();
    assert!(
        message.starts_with("nurt: cd: `") && message.ends_with("` is not a directory\n"),
        "{message}"
    );
    assert_eq!(session.base(), Some(root.as_path()));
    assert_eq!(session.last_exit_code(), exit::FAILURE);
}

#[test]
fn a_session_without_a_base_directory_takes_only_an_absolute_directory() {
    let temp = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let root = work.path().canonicalize().unwrap();
    let engine = source(&temp).open().unwrap();
    let mut session = Session::new(&engine, nurt_cli::output::Style::plain());
    assert_eq!(session.base(), None);
    let absolute = format!("cd {}", root.display());
    let mut lines = Located::new(&["cd", "cd relative", absolute.as_str()]);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    session.run(&mut lines, &mut out, &mut err).unwrap();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "the session has no base directory\n"
    );
    assert!(
        String::from_utf8(err)
            .unwrap()
            .contains("is relative and the session has no base directory"),
    );
    assert_eq!(lines.shown[..3], [None, None, None]);
    assert_eq!(session.base(), Some(root.as_path()));
}

#[test]
fn interrupted_lines_do_not_end_the_session() {
    let temp = tempfile::tempdir().unwrap();
    let engine = source(&temp).open().unwrap();
    let mut session = Session::new(&engine, nurt_cli::output::Style::plain());
    let mut lines = Scripted(vec![
        Input::Interrupted,
        Input::Line("quit".to_owned()),
        Input::Line("find \"/srv\"".to_owned()),
    ]);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    session.run(&mut lines, &mut out, &mut err).unwrap();
    assert!(out.is_empty());
    assert_eq!(session.last_exit_code(), 0);
    assert_eq!(lines.0.len(), 1);
}

struct Failing;

impl LineSource for Failing {
    fn read_line(&mut self) -> Input {
        Input::End
    }

    fn failure(&self) -> Option<String> {
        Some("the terminal size cannot be read".to_owned())
    }
}

#[test]
fn a_failure_of_the_line_source_is_reported_on_the_error_output() {
    let temp = tempfile::tempdir().unwrap();
    let engine = source(&temp).open().unwrap();
    let mut session = Session::new(&engine, nurt_cli::output::Style::plain());
    let (mut out, mut err) = (Vec::new(), Vec::new());
    session.run(&mut Failing, &mut out, &mut err).unwrap();
    assert!(out.is_empty());
    assert_eq!(
        String::from_utf8(err).unwrap(),
        "nurt: the line editor stopped: the terminal size cannot be read\n"
    );
}

#[test]
fn a_session_goes_on_with_plain_input_when_the_line_editor_fails() {
    let temp = tempfile::tempdir().unwrap();
    let engine = source(&temp).open().unwrap();
    let mut session = Session::new(&engine, nurt_cli::output::Style::plain());
    let mut plain = Scripted(vec![
        Input::Line("help".to_owned()),
        Input::Line("exit".to_owned()),
        Input::Line("help".to_owned()),
    ]);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    session
        .run_with_plain_input(&mut Failing, &mut plain, &mut out, &mut err)
        .unwrap();
    assert!(!out.is_empty());
    assert_eq!(plain.0.len(), 1);
    let err = String::from_utf8(err).unwrap();
    let stopped = "nurt: the line editor stopped: the terminal size cannot be read\n";
    assert!(err.starts_with(stopped));
    assert!(err.contains("the session continues without the line editor"));
}

#[test]
fn plain_input_is_not_read_when_the_line_editor_ends_without_a_failure() {
    let temp = tempfile::tempdir().unwrap();
    let engine = source(&temp).open().unwrap();
    let mut session = Session::new(&engine, nurt_cli::output::Style::plain());
    let mut editor = Scripted(vec![Input::Line("exit".to_owned())]);
    let mut plain = Scripted(vec![Input::Line("help".to_owned())]);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    session
        .run_with_plain_input(&mut editor, &mut plain, &mut out, &mut err)
        .unwrap();
    assert!(out.is_empty());
    assert!(err.is_empty());
    assert_eq!(plain.0.len(), 1);
}

#[test]
fn plain_lines_end_at_the_end_of_the_input() {
    let mut input: &[u8] = b"one\r\ntwo";
    let mut lines = PlainLines::new(&mut input);
    assert_eq!(lines.read_line(), Input::Line("one".to_owned()));
    assert_eq!(lines.read_line(), Input::Line("two".to_owned()));
    assert_eq!(lines.read_line(), Input::End);
}

struct Gate {
    state: Mutex<(bool, bool)>,
    changed: Condvar,
}

impl Gate {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new((false, false)),
            changed: Condvar::new(),
        })
    }

    fn enter_and_wait(&self) {
        let mut state = self.state.lock().unwrap();
        state.0 = true;
        self.changed.notify_all();
        while !state.1 {
            state = self.changed.wait(state).unwrap();
        }
    }

    fn wait_entered(&self) {
        let mut state = self.state.lock().unwrap();
        while !state.0 {
            state = self.changed.wait(state).unwrap();
        }
    }

    fn open(&self) {
        self.state.lock().unwrap().1 = true;
        self.changed.notify_all();
    }
}

struct Gated {
    inner: FixtureFrontend,
    gate: Arc<Gate>,
}

impl Frontend for Gated {
    fn parse(
        &self,
        text: &str,
        variant: Option<SyntaxVariant>,
        config: &Config,
    ) -> Result<AstDocument, Error> {
        self.inner.parse(text, variant, config)
    }

    fn correct(
        &self,
        text: &str,
        variant: Option<SyntaxVariant>,
        config: &Config,
    ) -> Result<Corrected, Error> {
        self.inner.correct(text, variant, config)
    }

    fn bind(&self, ast: &AstDocument, config: &Config) -> Result<BoundDocument, Error> {
        self.inner.bind(ast, config)
    }

    fn print(&self, ast: &AstDocument, variant: SyntaxVariant) -> Result<String, Error> {
        self.inner.print(ast, variant)
    }

    fn describe(&self, subject: &str, language: Language) -> Result<serde_json::Value, Error> {
        self.inner.describe(subject, language)
    }

    fn help(&self, topic: &str, language: Language) -> Result<String, Error> {
        self.inner.help(topic, language)
    }

    fn compile(
        &self,
        text: &str,
        variant: Option<SyntaxVariant>,
        config: &Config,
    ) -> Result<Compiled, Error> {
        self.gate.enter_and_wait();
        self.inner.compile(text, variant, config)
    }
}

#[test]
fn interrupt_cancels_the_running_program_and_the_session_continues() {
    let temp = tempfile::tempdir().unwrap();
    let gate = Gate::new();
    let frontend = Gated {
        inner: FixtureFrontend::new().with_bound("find \"/srv\"", empty_program()),
        gate: Arc::clone(&gate),
    };
    let engine = Engine::open(
        EngineConfig::new(Arc::new(VirtualClock::new()), Arc::new(TestHost::linux()))
            .with_sources(ConfigSources::isolated())
            .with_state_dir(temp.path().join("state"))
            .with_frontend(Arc::new(frontend)),
    )
    .unwrap();
    let interrupt = Interrupt::new();
    let mut session =
        Session::new(&engine, nurt_cli::output::Style::plain()).with_interrupt(interrupt.clone());
    let mut lines = Scripted(vec![
        Input::Line("find \"/srv\"".to_owned()),
        Input::Line("find \"/srv\"".to_owned()),
    ]);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    std::thread::scope(|scope| {
        scope.spawn(|| {
            gate.wait_entered();
            interrupt.raise();
            while interrupt.is_raised() {
                std::thread::yield_now();
            }
            std::thread::sleep(Duration::from_millis(200));
            gate.open();
        });
        session.run(&mut lines, &mut out, &mut err).unwrap();
    });
    let out = String::from_utf8(out).unwrap();
    assert_eq!(out.matches("E_CANCELLED").count(), 1, "{out}");
    assert_eq!(out.matches("E_UNSUPPORTED").count(), 1, "{out}");
    assert!(lines.0.is_empty());
    assert_eq!(
        session.last_exit_code(),
        exit::for_error_code(ErrorCode::Unsupported)
    );
}

#[test]
fn undo_and_redo_shortcuts_run_the_journal_commands() {
    for name in ["undo", "redo"] {
        let outcome = call(&[name]);
        assert!(
            outcome.out.contains("E_UNSUPPORTED"),
            "{name}: {}",
            outcome.out
        );
        assert!(!outcome.out.contains("E_UNKNOWN_COMMAND"), "{name}");
    }
}

#[test]
fn check_accepts_a_program_from_the_command_line_a_file_and_the_input() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("find.nurt");
    std::fs::write(&file, "find \"/srv\"").unwrap();
    let line = invoke(
        &source(&temp),
        &["check", "-e", "find \"/srv\""],
        "",
        Terminal::default(),
    );
    assert_eq!(line.code, exit::SUCCESS, "{}", line.err);
    assert!(line.out.starts_with("ok\ncorrections: "), "{}", line.out);
    let path = file.to_str().unwrap();
    let from_file = invoke(&source(&temp), &["check", path], "", Terminal::default());
    assert_eq!((from_file.code, &from_file.out), (exit::SUCCESS, &line.out));
    let piped = invoke(
        &source(&temp),
        &["check", "-"],
        "find \"/srv\"",
        Terminal::default(),
    );
    assert_eq!((piped.code, &piped.out), (exit::SUCCESS, &line.out));
}

#[test]
fn check_prints_the_check_document_in_json() {
    let temp = tempfile::tempdir().unwrap();
    let outcome = invoke(
        &source(&temp),
        &["check", "-e", "find \"/srv\"", "--json"],
        "",
        Terminal::default(),
    );
    assert_eq!(outcome.code, exit::SUCCESS, "{}", outcome.err);
    let document: serde_json::Value = serde_json::from_str(&outcome.out).unwrap();
    assert_eq!(document["format"], "nurt-check/1");
    let same = invoke(
        &source(&temp),
        &["check", "--format", "json", "-e", "find \"/srv\""],
        "",
        Terminal::default(),
    );
    assert_eq!(same.out, outcome.out);
}

#[test]
fn check_of_a_missing_file_is_a_failure() {
    let outcome = call(&["check", "/absent/dir/program.nurt"]);
    assert_eq!(outcome.code, exit::FAILURE);
    assert!(
        outcome
            .err
            .contains("cannot read `/absent/dir/program.nurt`")
    );
    assert!(outcome.out.is_empty());
}

#[test]
fn script_reads_the_standard_input_when_the_file_is_a_dash() {
    let temp = tempfile::tempdir().unwrap();
    let outcome = invoke(
        &source(&temp),
        &["script", "-"],
        "#!/usr/bin/env nurt\nfind \"/srv\"\n",
        Terminal::default(),
    );
    assert!(outcome.out.contains("E_UNSUPPORTED"), "{}", outcome.out);
}

#[test]
fn script_needs_exactly_one_file_and_known_options() {
    for args in [
        &["script"][..],
        &["script", "a.nurt", "b.nurt"],
        &["script", "a.nurt", "--variant", "b"],
        &["script", "a.nurt", "--cursor", "c_1"],
        &["script", "a.nurt", "--limit"],
    ] {
        let outcome = call(args);
        assert_eq!(outcome.code, exit::USAGE, "{args:?}");
    }
}

#[test]
fn notations_of_ast_are_checked_before_the_input_is_read() {
    for args in [
        &["ast", "--from", "cbor", "x"][..],
        &["ast", "--to", "yaml", "x"],
        &["ast", "--from", "json", "a", "b"],
        &["ast", "--from"],
    ] {
        let outcome = call(args);
        assert_eq!(outcome.code, exit::USAGE, "{args:?}");
        assert!(outcome.out.is_empty(), "{args:?}");
    }
}

#[test]
fn an_unknown_catalog_entry_is_a_failure_naming_it() {
    let outcome = call(&["catalog", "no-such-command"]);
    assert_eq!(outcome.code, exit::FAILURE);
    assert!(
        outcome
            .err
            .contains("the catalog has no entry `no-such-command`")
    );
}

#[test]
fn options_after_the_first_word_of_a_program_belong_to_the_program() {
    for args in [
        &["exec", "find", "--preview"][..],
        &["exec", "--", "--preview"],
        &["--preview", "find", "--json"],
    ] {
        let outcome = call(args);
        assert_ne!(outcome.code, exit::USAGE, "{args:?}");
    }
}

#[test]
fn a_cursor_without_a_program_is_read_as_a_further_page() {
    let outcome = call(&["exec", "--cursor", "c_1", "--limit", "5"]);
    assert_ne!(outcome.code, exit::USAGE, "{}", outcome.err);
    assert!(!outcome.out.is_empty());
}

#[test]
fn every_output_format_prints_the_error_of_the_program() {
    for format in ["text", "markdown", "compact"] {
        let outcome = call(&["exec", "--format", format, "find \"/srv\""]);
        assert_eq!(
            outcome.code,
            exit::for_error_code(ErrorCode::Unsupported),
            "{format}"
        );
        assert!(
            outcome.out.contains("E_UNSUPPORTED"),
            "{format}: {}",
            outcome.out
        );
    }
}

#[test]
fn doctor_lists_the_features_of_the_build() {
    let outcome = call(&["doctor"]);
    let row = outcome
        .out
        .lines()
        .find(|line| line.trim_start().starts_with("features"))
        .unwrap();
    for (feature, linked) in [
        ("mcp", cfg!(feature = "mcp")),
        ("lsp", cfg!(feature = "lsp")),
        ("migrate", cfg!(feature = "migrate")),
        ("service", cfg!(feature = "service")),
        ("journal", cfg!(feature = "journal")),
    ] {
        assert_eq!(row.contains(feature), linked, "{feature}: {row}");
    }
}

#[test]
fn jobs_lists_the_background_programs_with_their_numbers() {
    let temp = tempfile::tempdir().unwrap();
    let script = "bg find \"/srv\"\nbg find \"/srv\"\njobs\nkill 1\njobs\nexit\n";
    let outcome = invoke(&source(&temp), &["repl"], script, Terminal::default());
    assert!(
        outcome.out.contains("[1] started\n[2] started\n"),
        "{}",
        outcome.out
    );
    let listed: Vec<&str> = outcome
        .out
        .lines()
        .filter(|line| line.ends_with("find \"/srv\""))
        .collect();
    assert_eq!(listed.len(), 3, "{}", outcome.out);
    assert!(outcome.out.contains("[1] cancelled"));
    assert!(listed.iter().any(|line| line.starts_with("[2] ")));
}

#[test]
fn jobs_are_named_with_or_without_a_percent_sign_and_waited_for() {
    let temp = tempfile::tempdir().unwrap();
    let script = "bg find \"/srv\"\nbg find \"/srv\"\nwait %1\nfg %2\nwait\nkill %7\nexit\n";
    let outcome = invoke(&source(&temp), &["repl"], script, Terminal::default());
    assert_eq!(
        outcome.out.matches("E_UNSUPPORTED").count(),
        2,
        "{}",
        outcome.out
    );
    assert_eq!(
        outcome.err.matches("nurt: no such job").count(),
        1,
        "{}",
        outcome.err
    );
}

#[test]
fn session_help_with_a_topic_reports_the_error_of_the_front_end() {
    let temp = tempfile::tempdir().unwrap();
    let outcome = invoke(
        &source(&temp),
        &["repl"],
        "help remove\nexit extra words\nfind \"/srv\"\n",
        Terminal::default(),
    );
    assert!(outcome.err.contains("E_UNSUPPORTED"));
    assert!(outcome.out.is_empty());
    assert_eq!(outcome.code, exit::SUCCESS);
}

#[test]
fn editor_lines_are_created_for_an_engine_catalog() {
    let temp = tempfile::tempdir().unwrap();
    let engine = source(&temp).open().unwrap();
    let vocabulary = Vocabulary::from_engine(&engine);
    let _ = EditorLines::without_history(&vocabulary);
    assert!(EditorLines::new(&vocabulary, temp.path().join("history.txt")).is_ok());
}

/// Source whose engine skips one recorded volume that did not answer.
struct SilentSource(TestSource);

impl EngineSource for SilentSource {
    fn open(&self) -> Result<Engine, EngineError> {
        let lookup = |path: &nurt_contracts::fs::AbsPath| {
            Err(nurt_contracts::fs::FsError::new(
                nurt_contracts::fs::FsErrorKind::Io,
                "volume",
                Some(path.as_path()),
            ))
        };
        let skipped = SkippedVolume::new(
            nurt_contracts::fs::AbsPath::for_test("/mnt/silent"),
            SkipReason::NoAnswer {
                limit: Duration::from_millis(1500),
            },
        );
        let probe = VolumeProbe::with_lookup(
            Arc::new(lookup),
            &nurt_contracts::config::SpaceConfig::default(),
        )
        .with_skipped(vec![skipped]);
        Engine::open(
            EngineConfig::new(Arc::new(VirtualClock::new()), self.host())
                .with_sources(ConfigSources::isolated())
                .with_state_dir(&self.0.state)
                .with_frontend(Arc::new(self.0.frontend.clone()))
                .with_volume_probe(Arc::new(probe)),
        )
    }

    fn host(&self) -> Arc<dyn Host> {
        self.0.host()
    }
}

#[test]
fn skipped_volume_is_a_warning_on_the_error_stream_also_when_quiet() {
    let temp = tempfile::tempdir().unwrap();
    let silent = SilentSource(source(&temp));
    for args in [
        &["exec", "find \"/srv\""][..],
        &["exec", "--verbosity", "quiet", "find \"/srv\""],
    ] {
        let outcome = invoke(&silent, args, "", Terminal::default());
        assert_eq!(outcome.err.matches("/mnt/silent").count(), 1, "{args:?}");
        assert!(outcome.err.starts_with("nurt: "), "{args:?}");
        assert!(!outcome.out.contains("/mnt/silent"), "{args:?}");
    }
    let plain = invoke(
        &source(&temp),
        &["exec", "find \"/srv\""],
        "",
        Terminal::default(),
    );
    assert!(!plain.err.contains("skipped"));
}

#[test]
fn doctor_names_the_skipped_volumes() {
    let temp = tempfile::tempdir().unwrap();
    let silent = SilentSource(source(&temp));
    let outcome = invoke(&silent, &["doctor"], "", Terminal::default());
    assert!(outcome.out.contains("volumes"), "{}", outcome.out);
    assert!(outcome.out.contains("/mnt/silent"), "{}", outcome.out);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
