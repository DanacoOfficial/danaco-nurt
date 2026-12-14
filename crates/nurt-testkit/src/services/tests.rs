// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-testkit::services::tests
// Responsibility:   Tests of services.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::env::Clock;
use nurt_contracts::error::ErrorCode;
use nurt_contracts::services::{
    CodeService, DocFormatId, DocService, FileListService, GitChange, GitPathStatus,
    GitQueryService, LanguageId, LanguageInfo, ProcessHost, ProgramSpec, SerializeOptions,
    ServiceSpawnSpec, SyntaxCapture, SyntaxMatch, TextCodecService, TextEncoding, TextPosition,
    TextSpan, WalkSpec,
};
use nurt_contracts::stage::{CancelReason, CancelToken};

use super::{
    EmptyFileList, KILL_SIGNAL, ProgramScript, ScriptedProcessHost, StaticCodeService,
    StaticDocService, StaticGitQuery, UnavailableProcessHost, UnsupportedCodeService,
    UnsupportedDocService, Utf8TextCodec,
};
use crate::clock::VirtualClock;
use crate::vfs::{VirtualFs, test_path};

/// Creates the specification of a service for the tests.
fn spawn_spec(program: &str) -> ServiceSpawnSpec {
    ServiceSpawnSpec {
        program: program.to_owned(),
        args: Vec::new(),
        cwd: "/".into(),
        env: Vec::new(),
        inherit_env: true,
        temp_dir: None,
    }
}

/// Covers the case: document service detects nothing.
#[test]
fn document_service_detects_nothing() {
    assert!(UnsupportedDocService.formats().is_empty());
    assert_eq!(UnsupportedDocService.detect_format(None, b"{}"), None);
}

/// Covers the case: code service detects nothing.
#[test]
fn code_service_detects_nothing() {
    assert!(UnsupportedCodeService.languages().is_empty());
    assert_eq!(
        UnsupportedCodeService.language_of(Some(Path::new("main.rs")), b"fn main() {}"),
        None
    );
}

/// Covers the case: process host reports missing programs.
#[test]
fn process_host_reports_missing_programs() {
    let error = UnavailableProcessHost
        .resolve_program("git", Path::new("/"))
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ExternalMissing);
}

/// Covers the case: file list is empty.
#[test]
fn file_list_is_empty() {
    let entries = EmptyFileList.walk(&WalkSpec::new("/")).unwrap();
    assert_eq!(entries.count(), 0);
}

/// Covers the case: scripted run is cut by the time limit.
#[test]
fn scripted_run_is_cut_by_the_time_limit() {
    let clock = Arc::new(VirtualClock::new());
    let host = ScriptedProcessHost::new(clock.clone());
    host.script(
        ProgramScript::new("sleep")
            .stdout(Duration::from_secs(1), "early\n")
            .stdout(Duration::from_secs(9), "late\n")
            .runs_for(Duration::from_secs(10)),
    );
    let mut spec = ProgramSpec::new("sleep", vec!["10".to_owned()], "/");
    spec.timeout_ms = Some(2_000);
    let outcome = host.run_program(&spec, &CancelToken::new()).unwrap();
    assert!(outcome.timed_out);
    assert_eq!(outcome.exit_code, None);
    assert_eq!(outcome.stdout, b"early\n");
    assert_eq!(clock.monotonic(), Duration::from_secs(2));
}

/// Covers the case: scripted run applies file changes and limits output.
#[test]
fn scripted_run_applies_file_changes_and_limits_output() {
    let clock = Arc::new(VirtualClock::new());
    let fs = Arc::new(VirtualFs::new(clock.clone()));
    let removed = test_path("/project/old.txt").unwrap();
    let written = test_path("/project/out/new.txt").unwrap();
    fs.write_file(&removed, b"x").unwrap();
    let host = ScriptedProcessHost::new(clock).with_fs(fs.clone());
    host.script(
        ProgramScript::new("gen")
            .with_args(["all"])
            .stderr(Duration::ZERO, "warning: long text\n")
            .writes(written.clone(), "made")
            .removes(removed.clone())
            .exits_with(3)
            .once(),
    );
    let mut spec = ProgramSpec::new("gen", vec!["all".to_owned()], "/project");
    spec.detect_changes = true;
    spec.output_limit = Some(7);
    let outcome = host.run_program(&spec, &CancelToken::new()).unwrap();
    assert_eq!(outcome.exit_code, Some(3));
    assert_eq!(outcome.stderr, b"warning");
    assert!(outcome.stderr_truncated);
    assert_eq!(outcome.changed_paths.len(), 2);
    assert_eq!(fs.read_file(&written).unwrap(), b"made");
    assert!(!fs.exists(&removed));
    let again = host.run_program(&spec, &CancelToken::new()).unwrap_err();
    assert_eq!(again.code(), ErrorCode::ExternalMissing);
}

/// Covers the case: scripted run respects arguments and cancellation.
#[test]
fn scripted_run_respects_arguments_and_cancellation() {
    let host = ScriptedProcessHost::new(Arc::new(VirtualClock::new()));
    host.script(
        ProgramScript::new("git")
            .with_args(["status"])
            .at_path("/opt/git"),
    );
    assert_eq!(
        host.resolve_program("git", Path::new("/")).unwrap(),
        Path::new("/opt/git")
    );
    let other = ProgramSpec::new("git", vec!["log".to_owned()], "/");
    assert!(host.run_program(&other, &CancelToken::new()).is_err());
    let cancel = CancelToken::new();
    cancel.cancel(CancelReason::Requested);
    let spec = ProgramSpec::new("git", vec!["status".to_owned()], "/");
    assert!(host.run_program(&spec, &cancel).unwrap().cancelled);
}

/// Covers the case: scripted child streams output over time.
#[test]
fn scripted_child_streams_output_over_time() {
    let clock = Arc::new(VirtualClock::new());
    let host = ScriptedProcessHost::new(clock.clone());
    host.script(
        ProgramScript::new("server")
            .stdout(Duration::from_secs(2), "ready\n")
            .stdout(Duration::from_secs(5), "done\n")
            .runs_for(Duration::from_secs(6))
            .exits_with(0),
    );
    let mut child = host.spawn_service(&spawn_spec("server")).unwrap();
    let pid = child.pid();
    child.take_stdin().unwrap().write_all(b"ping").unwrap();
    assert_eq!(host.stdin_of(pid), b"ping");
    assert_eq!(child.try_wait().unwrap(), None);
    let mut stdout = child.take_stdout().unwrap();
    let mut buffer = [0_u8; 64];
    let count = stdout.read(&mut buffer).unwrap();
    assert_eq!(&buffer[..count], b"ready\n");
    assert_eq!(clock.monotonic(), Duration::from_secs(2));
    assert_eq!(child.wait_timeout(Duration::from_secs(1)).unwrap(), None);
    let exit = child
        .wait_timeout(Duration::from_secs(10))
        .unwrap()
        .unwrap();
    assert_eq!(exit.exit_code, Some(0));
    assert_eq!(clock.monotonic(), Duration::from_secs(6));
    let mut rest = String::new();
    stdout.read_to_string(&mut rest).unwrap();
    assert_eq!(rest, "done\n");
    assert_eq!(host.spawned().len(), 1);
}

/// Covers the case: scripted child stops on kill.
#[test]
fn scripted_child_stops_on_kill() {
    let host = ScriptedProcessHost::new(Arc::new(VirtualClock::new()));
    host.script(
        ProgramScript::new("lsp")
            .stdout(Duration::from_secs(1), "x")
            .runs_for(Duration::from_secs(100)),
    );
    let mut child = host.spawn_service(&spawn_spec("lsp")).unwrap();
    let mut stdout = child.take_stdout().unwrap();
    child.kill_tree().unwrap();
    let exit = child.try_wait().unwrap().unwrap();
    assert_eq!(exit.signal, Some(KILL_SIGNAL));
    assert_eq!(stdout.read(&mut [0_u8; 4]).unwrap(), 0);
    assert!(child.take_stdout().is_none());
}

/// Covers the case: static documents serve registered and built in answers.
#[test]
fn static_documents_serve_registered_and_built_in_answers() {
    let key = nurt_contracts::keypath::KeyPath::parse("a").unwrap();
    let doc = StaticDocService::json().with_items(DocFormatId::JSON, &key, Vec::new());
    assert_eq!(
        doc.detect_format(Some(Path::new("x.JSON")), b"not json"),
        Some(DocFormatId::JSON)
    );
    assert_eq!(doc.detect_format(None, b"not json"), None);
    let issues = doc
        .check_syntax(b"{\n  \"a\": }", &DocFormatId::JSON)
        .unwrap();
    assert_eq!(issues[0].span.start.line, 2);
    assert!(
        doc.check_syntax(b"[1]", &DocFormatId::JSON)
            .unwrap()
            .is_empty()
    );
    let bytes = doc
        .serialize_records(&[], &DocFormatId::JSON, &SerializeOptions::default())
        .unwrap();
    assert_eq!(bytes, b"[]");
    let error = doc
        .read_keys(b"", &DocFormatId::YAML, &key, None)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Unsupported);
}

/// Covers the case: static code renders templates and rejects unknown languages.
#[test]
fn static_code_renders_templates_and_rejects_unknown_languages() {
    let rust = LanguageId::new("rust").unwrap();
    let span = TextSpan {
        bytes: nurt_contracts::services::ByteRange::new(0, 3),
        start: TextPosition { line: 1, column: 1 },
        end: TextPosition { line: 1, column: 4 },
    };
    let found = SyntaxMatch {
        span,
        node_kind: "call".to_owned(),
        text: "f(a, b, c)".to_owned(),
        captures: vec![
            SyntaxCapture {
                name: "X".to_owned(),
                spans: vec![span],
                text: "a".to_owned(),
            },
            SyntaxCapture {
                name: "XS".to_owned(),
                spans: vec![span],
                text: "b, c".to_owned(),
            },
        ],
    };
    let code = StaticCodeService::new()
        .with_language(LanguageInfo {
            id: rust.clone(),
            name: "Rust".to_owned(),
            extensions: vec!["rs".to_owned()],
            grammar_version: None,
        })
        .with_matches(&rust, "f($X, $$$XS)", vec![found.clone()]);
    let pattern = code.compile_pattern("f($X, $$$XS)", &rust).unwrap();
    assert_eq!(code.syntax_search(b"", pattern.as_ref()).unwrap().len(), 1);
    assert_eq!(
        code.render_template(&found, "g($$$XS, $X)").unwrap(),
        "g(b, c, a)"
    );
    let mut literal = found.clone();
    literal.captures[1].text = "$X".to_owned();
    assert_eq!(
        code.render_template(&literal, "g($$$XS, $X)").unwrap(),
        "g($X, a)",
        "the text of a capture is not scanned for further captures"
    );
    let python = LanguageId::new("python").unwrap();
    assert_eq!(
        code.outline(b"", &python, None).unwrap_err().code(),
        ErrorCode::UnsupportedLanguage
    );
    assert_eq!(
        code.compile_pattern(" ", &rust).unwrap_err().code(),
        ErrorCode::PatternSyntax
    );
}

/// Covers the case: static git lists changed status only by default.
#[test]
fn static_git_lists_changed_status_only_by_default() {
    let status = |path: &str, worktree| GitPathStatus {
        path: path.to_owned(),
        index: GitChange::Unmodified,
        worktree,
        original_path: None,
    };
    let git = StaticGitQuery::new("/repo").with_status(vec![
        status("a", GitChange::Modified),
        status("b", GitChange::Unmodified),
    ]);
    let root = Path::new("/repo");
    assert_eq!(git.status(root, &[]).unwrap().len(), 1);
    assert_eq!(git.status(root, &["b".to_owned()]).unwrap().len(), 1);
}

/// Covers the case: text codec rejects other encodings.
#[test]
fn text_codec_rejects_other_encodings() {
    let latin = TextEncoding {
        label: "windows-1252".to_owned(),
        bom: false,
    };
    assert_eq!(
        Utf8TextCodec.decode(b"a", &latin).unwrap_err().code(),
        ErrorCode::Encoding
    );
    assert_eq!(
        Utf8TextCodec
            .decode(&[0xFF], &TextEncoding::utf8())
            .unwrap_err()
            .code(),
        ErrorCode::Encoding
    );
    assert_eq!(
        Utf8TextCodec.detect(b"a\nb\r\n").line_ending,
        nurt_contracts::services::LineEnding::Mixed
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
