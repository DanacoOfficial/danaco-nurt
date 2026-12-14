// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/tests/shell_session.rs
// Responsibility:   The interactive shell: aliases, history references, startup files, prompt and edit settings.
// Dependencies:     nurt_cli, nurt_contracts, nurt_core, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The interactive shell: aliases, history references, startup files, prompt
//! and edit settings, on an engine with a front end of recorded trees.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "assertions of a test file"
)]

use std::path::PathBuf;
use std::sync::Arc;

use nurt_cli::EngineSource;
use nurt_cli::exit;
use nurt_cli::output::Style;
use nurt_cli::repl::{Input, LineSource, PromptView, Session};
use nurt_cli::shell::EditorSettings;
use nurt_cli::shell::keys::EditMode;
use nurt_contracts::ast::{AstDocument, Program};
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

fn source(temp: &tempfile::TempDir) -> TestSource {
    TestSource {
        frontend: FixtureFrontend::new()
            .with_bound("find \"/srv\"", empty_program())
            .with_trees(
                "define hi() { find \"/srv\" }",
                AstDocument::new(Program {
                    statements: Vec::new(),
                }),
                empty_program(),
            )
            .with_bound("define hi() { find \"/srv\" }\nhi()", empty_program()),
        state: temp.path().join("state"),
    }
}

/// Lines given in order; the prompts and the settings that the session
/// showed are kept.
struct Recorded {
    lines: Vec<String>,
    prompts: Vec<PromptView>,
    settings: Vec<EditorSettings>,
}

impl Recorded {
    fn new(lines: &[&str]) -> Self {
        Self {
            lines: lines.iter().map(|line| (*line).to_owned()).collect(),
            prompts: Vec::new(),
            settings: Vec::new(),
        }
    }
}

impl LineSource for Recorded {
    fn read_line(&mut self) -> Input {
        if self.lines.is_empty() {
            Input::End
        } else {
            Input::Line(self.lines.remove(0))
        }
    }

    fn show_prompt(&mut self, prompt: &PromptView) {
        self.prompts.push(prompt.clone());
    }

    fn configure(&mut self, settings: &EditorSettings) {
        self.settings.push(settings.clone());
    }
}

struct Run {
    out: String,
    err: String,
    code: u8,
    lines: Recorded,
}

fn run_interactive(lines: &[&str]) -> Run {
    let temp = tempfile::tempdir().unwrap();
    let engine = source(&temp).open().unwrap();
    let mut session = Session::new(&engine, Style::plain()).with_interactive(true);
    let mut recorded = Recorded::new(lines);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    session.run(&mut recorded, &mut out, &mut err).unwrap();
    Run {
        out: String::from_utf8(out).unwrap(),
        err: String::from_utf8(err).unwrap(),
        code: session.last_exit_code(),
        lines: recorded,
    }
}

#[test]
fn an_alias_stands_for_its_text_in_the_first_word_of_a_line() {
    let run = run_interactive(&["alias fs = \"find \\\"/srv\\\"\"", "fs"]);
    assert!(run.err.is_empty(), "{}", run.err);
    assert!(run.out.contains("E_UNSUPPORTED"), "{}", run.out);
    assert!(!run.out.contains("has no fixture"), "{}", run.out);
}

#[test]
fn the_alias_listing_reads_back_and_unalias_removes() {
    let run = run_interactive(&[
        "alias fs = \"find \\\"/srv\\\"\"",
        "alias",
        "unalias fs",
        "alias",
    ]);
    assert_eq!(run.out.trim(), "alias fs = \"find \\\"/srv\\\"\"");
    let missing = run_interactive(&["unalias nothing"]);
    assert!(
        missing.err.contains("not defined: nothing"),
        "{}",
        missing.err
    );
    assert_eq!(missing.code, exit::FAILURE);
}

#[test]
fn history_references_repeat_earlier_lines() {
    let run = run_interactive(&["find \"/srv\"", "!!", "!fi", "^srv^srv"]);
    let echoed = run
        .out
        .lines()
        .filter(|line| *line == "find \"/srv\"")
        .count();
    assert_eq!(echoed, 3, "{}", run.out);
    assert!(run.err.is_empty(), "{}", run.err);
    assert!(!run.out.contains("has no fixture"), "{}", run.out);
}

#[test]
fn a_missing_event_is_reported_and_nothing_runs() {
    let run = run_interactive(&["!9"]);
    assert!(run.err.contains("event not found"), "{}", run.err);
    assert_eq!(run.code, exit::FAILURE);
    assert!(run.out.is_empty());
}

#[test]
fn a_plain_session_does_not_read_history_references() {
    let temp = tempfile::tempdir().unwrap();
    let engine = source(&temp).open().unwrap();
    let mut session = Session::new(&engine, Style::plain());
    let mut lines = Recorded::new(&["!!"]);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    session.run(&mut lines, &mut out, &mut err).unwrap();
    assert!(!String::from_utf8(err).unwrap().contains("event not found"));
}

#[test]
fn shell_history_and_fc_list_the_lines_of_the_session() {
    let run = run_interactive(&["find \"/srv\"", "shell_history", "fc -l -n 1 1"]);
    assert!(run.out.contains("    1  find \"/srv\""), "{}", run.out);
    assert!(run.out.contains("\tfind \"/srv\""), "{}", run.out);
}

#[test]
fn fc_s_runs_a_line_again() {
    let run = run_interactive(&["find \"/srv\"", "fc -s"]);
    let echoed = run
        .out
        .lines()
        .filter(|line| *line == "find \"/srv\"")
        .count();
    assert_eq!(echoed, 1, "{}", run.out);
    assert!(!run.out.contains("has no fixture"), "{}", run.out);
}

#[test]
fn a_function_defined_in_the_session_is_called_in_later_lines() {
    let run = run_interactive(&["define hi() { find \"/srv\" }", "hi()"]);
    assert!(run.err.is_empty(), "{}", run.err);
    assert!(run.out.contains("E_UNSUPPORTED"), "{}", run.out);
    assert!(!run.out.contains("has no fixture"), "{}", run.out);
}

#[test]
fn the_prompt_follows_the_format_and_the_last_exit_code() {
    let run = run_interactive(&[
        "prompt \"{code:[|]}{shell}> \"",
        "alias zz = \"find \\\"/srv\\\"\"",
        "find \"/nowhere\"",
        "prompt right \"{shell}\"",
        "find \"/srv\"",
    ]);
    let shown: Vec<Option<&str>> = run
        .lines
        .prompts
        .iter()
        .map(|view| view.left.as_deref())
        .collect();
    assert_eq!(shown[0], None);
    assert_eq!(shown[1], Some("nurt> "));
    assert_eq!(shown[2], Some("nurt> "));
    let failed = shown[3].unwrap();
    assert!(
        failed.starts_with('[') && failed.ends_with("]nurt> "),
        "{failed}"
    );
    assert_eq!(run.lines.prompts[4].right.as_deref(), Some("nurt"));
}

#[test]
fn an_invalid_prompt_format_keeps_the_old_prompt() {
    let run = run_interactive(&["prompt \"{nope}\""]);
    assert!(run.err.contains("unknown placeholder"), "{}", run.err);
    assert_eq!(run.code, exit::FAILURE);
}

#[test]
fn edit_mode_and_bind_reach_the_line_editor() {
    let run = run_interactive(&[
        "edit_mode vi",
        "bind \"ctrl-x\" clear-line",
        "edit_mode nano",
    ]);
    assert_eq!(run.lines.settings.len(), 2);
    assert_eq!(run.lines.settings[0].mode, EditMode::Vi);
    assert_eq!(run.lines.settings[1].bindings.list().len(), 1);
    assert!(run.err.contains("not an edit mode"), "{}", run.err);
}

#[test]
fn source_runs_the_statements_of_a_file_in_the_session() {
    let work = tempfile::tempdir().unwrap();
    let file = work.path().join("extra.nurt");
    std::fs::write(
        &file,
        "# aliases\nalias fs = \"find \\\"/srv\\\"\"\n\ndefine hi() { find \"/srv\" }\nfs\n",
    )
    .unwrap();
    let source_line = format!("source \"{}\"", file.display());
    let run = run_interactive(&[source_line.as_str(), "hi()"]);
    // The alias runs `find`, which the test engine refuses: the failing
    // statement is named with its line and the file goes on.
    assert_eq!(
        run.err.lines().collect::<Vec<_>>(),
        [format!(
            "nurt: {}:5: the statement ended with exit code 1",
            file.display()
        )],
        "{}",
        run.err
    );
    assert!(run.out.contains("E_UNSUPPORTED"), "{}", run.out);
    assert!(!run.out.contains("has no fixture"), "{}", run.out);
}

#[test]
fn source_of_a_missing_file_fails() {
    let run = run_interactive(&["source \"/nonexistent/x.nurt\""]);
    assert!(run.err.contains("source: cannot read"), "{}", run.err);
    assert_eq!(run.code, exit::FAILURE);
}

#[test]
fn a_bash_habit_that_configures_the_session_is_translated_and_echoed() {
    let run = run_interactive(&["set -o vi", "alias gs='find \"/srv\"'", "gs"]);
    assert!(run.err.is_empty(), "{}", run.err);
    assert!(run.out.contains("edit_mode vi"), "{}", run.out);
    assert!(
        run.out.contains("alias gs = \"find \\\"/srv\\\"\""),
        "{}",
        run.out
    );
    assert!(run.out.contains("E_UNSUPPORTED"), "{}", run.out);
    assert!(!run.out.contains("has no fixture"), "{}", run.out);
    assert_eq!(run.lines.settings[0].mode, EditMode::Vi);
}

#[test]
fn a_powershell_habit_is_translated_too() {
    let run = run_interactive(&[
        "Set-PSReadLineOption -EditMode Vi",
        "Set-Alias gs 'find \"/srv\"'",
    ]);
    assert!(run.out.contains("edit_mode vi"), "{}", run.out);
    assert!(run.out.contains("alias gs = "), "{}", run.out);
    assert_eq!(run.lines.settings[0].mode, EditMode::Vi);
}

#[test]
fn complete_declares_lists_and_removes_rules() {
    let run = run_interactive(&[
        "complete git words: \"status stash\"",
        "complete git",
        "complete",
        "complete list words: \"alpha beta\" prefix: \"b\"",
        "complete remove git",
        "complete",
    ]);
    assert!(run.err.is_empty(), "{}", run.err);
    assert!(
        run.out.contains("complete git words: \"status stash\""),
        "{}",
        run.out
    );
    assert!(run.out.contains("git  1 rules"), "{}", run.out);
    assert!(run.out.lines().any(|line| line == "beta"), "{}", run.out);
    assert!(
        run.out.contains("1 rules of `git` were removed"),
        "{}",
        run.out
    );
}

#[test]
fn complete_imports_a_file_of_fish_and_reports_what_it_skipped() {
    let work = tempfile::tempdir().unwrap();
    let file = work.path().join("tool.fish");
    std::fs::write(
        &file,
        "complete -c tool -s q -l quiet -d 'Be quiet'\ncomplete -c tool -a '(ls)'\n",
    )
    .unwrap();
    // The path is written with `/` separators, as a program writes it; a `\`
    // in quotes starts an escape.
    let import = format!(
        "complete import \"{}\"",
        file.to_string_lossy().replace('\\', "/")
    );
    let run = run_interactive(&[import.as_str(), "complete tool"]);
    assert!(run.err.is_empty(), "{}", run.err);
    assert!(
        run.out
            .contains("2 rules were imported from 1 files; 1 statements were not imported"),
        "{}",
        run.out
    );
    assert!(
        run.out
            .contains("complete tool flag: \"--quiet\" description: \"Be quiet\""),
        "{}",
        run.out
    );
}

#[test]
fn complete_reports_a_bad_declaration() {
    let run = run_interactive(&["complete git args: nothing"]);
    assert!(run.err.contains("is not a source"), "{}", run.err);
    assert_eq!(run.code, exit::FAILURE);
}

#[test]
fn source_translates_a_bash_rc_file_and_counts_what_it_skips() {
    let work = tempfile::tempdir().unwrap();
    let file = work.path().join(".bashrc");
    std::fs::write(
        &file,
        "alias gs='find \"/srv\"'\nPS1='\\u> '\nexport PATH=/x\nif true; then\n  :\nfi\nset -o vi\n",
    )
    .unwrap();
    let line = format!("source \"{}\"", file.display());
    let run = run_interactive(&[line.as_str(), "gs"]);
    assert!(
        run.err
            .contains("2 statements have no translation, the first at line 3: export PATH=/x"),
        "{}",
        run.err
    );
    assert!(run.out.contains("E_UNSUPPORTED"), "{}", run.out);
    assert!(!run.out.contains("has no fixture"), "{}", run.out);
    assert_eq!(run.lines.settings[0].mode, EditMode::Vi);
    assert!(run.lines.prompts.last().unwrap().left.is_some());
}

#[cfg(unix)]
mod startup {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    use super::*;

    fn startup_file(mode: u32) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let file = dir.path().join("init.nurt");
        std::fs::write(
            &file,
            "alias fs = \"find \\\"/srv\\\"\"\nprompt \"{shell} $ \"\nedit_mode vi\n",
        )
        .unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
        (dir, file)
    }

    #[test]
    fn a_private_startup_file_is_read_before_the_first_line() {
        let (dir, file) = startup_file(0o600);
        let uid = std::fs::metadata(dir.path()).unwrap().uid();
        let temp = tempfile::tempdir().unwrap();
        let engine = source(&temp).open().unwrap();
        let mut session = Session::new(&engine, Style::plain()).with_interactive(true);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        session
            .run_startup(&[file], Some(uid), &mut out, &mut err)
            .unwrap();
        assert!(err.is_empty(), "{}", String::from_utf8_lossy(&err));
        assert_eq!(session.shell().aliases.get("fs"), Some("find \"/srv\""));
        assert_eq!(session.shell().editor_settings().mode, EditMode::Vi);
    }

    #[test]
    fn a_startup_file_that_others_can_write_is_not_read() {
        let (dir, file) = startup_file(0o666);
        let uid = std::fs::metadata(dir.path()).unwrap().uid();
        let temp = tempfile::tempdir().unwrap();
        let engine = source(&temp).open().unwrap();
        let mut session = Session::new(&engine, Style::plain()).with_interactive(true);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        session
            .run_startup(&[file], Some(uid), &mut out, &mut err)
            .unwrap();
        let message = String::from_utf8(err).unwrap();
        assert!(message.contains("not read"), "{message}");
        assert!(
            message.contains("written by the group or by others"),
            "{message}"
        );
        assert!(session.shell().aliases.is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
