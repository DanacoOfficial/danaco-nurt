// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::insight
// Responsibility:   Conclusions that join the failure of a call with the facts of its session, each with the next program.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Conclusions from the facts of a session.
//!
//! A call that failed is compared with what the session already knows: the
//! same error as before, a file that the session changed and that the error
//! names, and a change of the session that precedes the failure of a run, a
//! test or a build. Each conclusion is one sentence and, when it points at a
//! next call, the program of that call, ready to send. The conclusions are
//! the detail `conclusions` of the error and the programs are its
//! `next_steps`; the facts are the ones kept before the call, so a call is
//! never compared with itself.

use nurt_contracts::error::Error;
use nurt_contracts::report::{Notable, NotableEntry, Report};

use crate::context::{ChangedFile, SessionFacts};
use crate::timing;

/// Name of the detail of the error that lists the conclusions.
pub(crate) const CONCLUSIONS: &str = "conclusions";

/// Kinds of operation whose failure a change of the session can explain.
const RUN_KINDS: [&str; 5] = [
    "run",
    "test.run",
    "project.check",
    "analyze.check",
    "verify",
];

/// A conclusion with the program of the next call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Insight {
    /// One sentence.
    pub(crate) conclusion: String,
    /// The program that the sentence points at.
    pub(crate) next: Option<String>,
}

/// A text as a literal of a program, in quotes.
fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The text of an error that can name a file: the message and what was found.
fn error_text(error: &Error) -> String {
    format!(
        "{} {}",
        error.message,
        error.found.as_deref().unwrap_or_default()
    )
}

/// Whether a failure with this code does not depend on the content of a file
/// that the session changed: a name that exists, a language without a grammar,
/// a time limit, a type or a syntax error of the program, an unknown name.
fn unrelated_to_content(code: &str) -> bool {
    matches!(
        code,
        "E_EXISTS" | "E_UNSUPPORTED_LANGUAGE" | "E_TIMEOUT" | "E_TYPE" | "E_SYNTAX"
    ) || code.starts_with("E_UNKNOWN_")
}

/// Whether a character can be part of a path or of a name in it.
fn is_path_char(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '-' | '/' | '\\' | '.')
}

/// Whether `text` names the path `path` as a whole: the path is not a part of
/// a longer path, so a directory that holds the file in the text is not named.
fn names_path(text: &str, path: &str) -> bool {
    !path.is_empty()
        && text.match_indices(path).any(|(start, _)| {
            let before = text[..start].chars().next_back();
            let mut after = text[start + path.len()..].chars();
            let continues = match after.next() {
                Some('.') => after.next().is_some_and(char::is_alphanumeric),
                Some(next) => is_path_char(next),
                None => false,
            };
            !before.is_some_and(is_path_char) && !continues
        })
}

/// The files that the errors of a known tool name in the detail `exec` of the
/// error (`diagnostics.first[].file`), as the tool wrote them.
fn diagnostic_files(error: &Error) -> Vec<String> {
    error
        .details
        .get("exec")
        .and_then(|exec| exec.get("diagnostics"))
        .and_then(|found| found.get("first"))
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.get("file").and_then(serde_json::Value::as_str))
        .map(|file| file.trim_start_matches("./").to_owned())
        .collect()
}

/// Whether a file that the session changed is the file `named` by a tool: the
/// same path, or a path that ends with it after a separator.
fn is_named(changed: &str, named: &str) -> bool {
    changed == named
        || changed
            .strip_suffix(named)
            .is_some_and(|rest| rest.ends_with('/') || rest.ends_with('\\'))
}

/// The file changed latest that the error names, in its text or in the
/// diagnostics of a known tool.
fn changed_named<'a>(before: &'a SessionFacts, error: &Error) -> Option<&'a ChangedFile> {
    if unrelated_to_content(error.code().as_str()) {
        return None;
    }
    let text = error_text(error);
    let named = diagnostic_files(error);
    before.changed.iter().rev().find(|file| {
        names_path(&text, &file.path) || named.iter().any(|name| is_named(&file.path, name))
    })
}

/// Whether the failure comes from a process that ran: the error holds the
/// detail `exec`. A call that stopped before it ran anything, such as a bound
/// type error, is not explained by the files that the session changed.
fn process_ran(error: &Error) -> bool {
    error
        .details
        .get("exec")
        .is_some_and(|exec| !exec.is_null())
}

/// The conclusions about a failed call, from the facts kept before it. Empty
/// for a call that did not fail.
pub(crate) fn of_failure(before: &SessionFacts, report: &Report) -> Vec<Insight> {
    let Some(error) = &report.error else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let code = error.code().as_str();
    if let Some(earlier) = before
        .failed
        .iter()
        .rev()
        .find(|failed| failed.code == code && failed.message == error.message)
    {
        found.push(Insight {
            conclusion: format!(
                "The same error {code} ended call {} of the session.",
                earlier.call
            ),
            next: Some("@failed |> first 5".to_owned()),
        });
    }
    if let Some(file) = changed_named(before, error) {
        found.push(Insight {
            conclusion: format!(
                "The failure names {}, which the session changed in call {}.",
                file.path, file.call
            ),
            next: Some(format!(
                "session.changes path: {} diff: true",
                quote(&file.path)
            )),
        });
    } else if RUN_KINDS.contains(&report.kind.as_str())
        && process_ran(error)
        && let Some(last) = before.changed.last()
    {
        found.push(Insight {
            conclusion: format!(
                "The session changed {} before this failure; the last is {} (call {}).",
                plural_files(before.changed.len()),
                last.path,
                last.call
            ),
            next: Some("session.changes diff: true".to_owned()),
        });
    }
    found
}

/// A duration in milliseconds as seconds with one decimal: `6.8 s`.
fn seconds(millis: u64) -> String {
    format!("{}.{} s", millis / 1000, millis % 1000 / 100)
}

/// The conclusion about the duration of a run, check or test run that took
/// much longer than the earlier one of its kind in the session, whether or
/// not it failed; `None` for any other call. The next program shows what the
/// session changed since the earlier run, or else the facts of the session.
pub(crate) fn of_timing(before: &SessionFacts, report: &Report) -> Option<Insight> {
    let now = timing::of_report(before.calls + 1, report)?;
    let found = timing::growth(&before.timings, &now)?;
    let changed = before
        .changed
        .iter()
        .any(|file| file.call > found.earlier.call);
    Some(Insight {
        conclusion: format!(
            "The {} took {}, {}% longer than call {} of the same kind ({}).",
            now.kind,
            seconds(now.elapsed_ms),
            found.percent,
            found.earlier.call,
            seconds(found.earlier.elapsed_ms)
        ),
        next: Some(
            if changed {
                "session.changes diff: true"
            } else {
                "context"
            }
            .to_owned(),
        ),
    })
}

/// Adds the conclusion to the report as the entry `session_conclusion` of
/// `notable`: the sentence, and after `; next: ` the program of the next step.
pub(crate) fn attach_notable(report: &mut Report, insight: Option<Insight>) {
    let Some(insight) = insight else {
        return;
    };
    let mut entry = NotableEntry::new(Notable::SessionConclusion);
    let sentence = insight.conclusion.trim_end_matches('.');
    entry.detail = Some(match insight.next {
        Some(next) => format!("{sentence}; next: {next}"),
        None => sentence.to_owned(),
    });
    report.notable.push(entry);
}

/// `1 file` or `3 files`.
fn plural_files(count: usize) -> String {
    if count == 1 {
        "1 file".to_owned()
    } else {
        format!("{count} files")
    }
}

/// Adds the conclusions to the error of the report: the sentences as the
/// detail `conclusions` and the programs at the end of `next_steps`.
pub(crate) fn attach(report: &mut Report, insights: Vec<Insight>) {
    let Some(error) = report.error.as_mut() else {
        return;
    };
    if insights.is_empty() {
        return;
    }
    let sentences: Vec<&str> = insights.iter().map(|i| i.conclusion.as_str()).collect();
    error
        .details
        .insert(CONCLUSIONS.to_owned(), serde_json::json!(sentences));
    for next in insights.into_iter().filter_map(|insight| insight.next) {
        if !error.next_steps.contains(&next) {
            error.next_steps.push(next);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::{ChangedFile, FailedCall};
    use nurt_contracts::error::ErrorCode;
    use nurt_contracts::report::ReportStatus;

    /// A failed report of `kind` with the message of an error.
    fn failed(kind: &str, message: &str) -> Report {
        let mut report = Report::new(ReportStatus::Failed, kind);
        report.error = Some(Error::new(ErrorCode::StageFailed, message));
        report
    }

    /// Facts with one changed file and one failed call.
    fn facts() -> SessionFacts {
        SessionFacts {
            calls: 2,
            changed: vec![ChangedFile {
                path: "/work/src/a.rs".to_owned(),
                action: "modify".to_owned(),
                call: 1,
            }],
            failed: vec![FailedCall {
                call: 2,
                program: "run".to_owned(),
                code: "E_STAGE_FAILED".to_owned(),
                message: "boom".to_owned(),
            }],
            ..SessionFacts::default()
        }
    }

    /// The same error as an earlier call is named with its call.
    #[test]
    fn the_same_error_is_named() {
        let found = of_failure(&facts(), &failed("find", "boom"));
        assert_eq!(found.len(), 1);
        assert!(found[0].conclusion.contains("call 2"), "{found:?}");
        assert_eq!(found[0].next.as_deref(), Some("@failed |> first 5"));
    }

    /// An error that names a changed file points at the changes of the file.
    #[test]
    fn a_changed_file_in_the_error_is_named() {
        let found = of_failure(&facts(), &failed("run", "error in /work/src/a.rs line 3"));
        assert_eq!(found.len(), 1);
        assert!(found[0].conclusion.contains("/work/src/a.rs"));
        assert_eq!(
            found[0].next.as_deref(),
            Some("session.changes path: \"/work/src/a.rs\" diff: true")
        );
    }

    /// A file that a test failure of a known tool names, as a path relative to the project, is the file that the session changed.
    #[test]
    fn a_file_of_the_diagnostics_is_tied_to_the_change_of_the_session() {
        let mut report = failed("test.run", "2 tests failed");
        if let Some(error) = report.error.as_mut() {
            error.details.insert(
                "exec".to_owned(),
                serde_json::json!({"diagnostics": {"tool": "cargo", "errors": 1, "warnings": 0,
                    "first": [{"file": "./src/a.rs", "line": 4, "message": "boom"}]}}),
            );
        }
        let found = of_failure(&facts(), &report);
        assert_eq!(found.len(), 1);
        assert!(found[0].conclusion.contains("/work/src/a.rs"), "{found:?}");
        assert!(found[0].conclusion.contains("call 1"));
        assert!(is_named("/work/src/a.rs", "src/a.rs"));
        assert!(!is_named("/work/xsrc/a.rs", "src/a.rs"));
    }

    /// A failed report of `kind` whose process ran and failed.
    fn failed_run(kind: &str, message: &str) -> Report {
        let mut report = failed(kind, message);
        if let Some(error) = report.error.as_mut() {
            error
                .details
                .insert("exec".to_owned(), serde_json::json!({"exit_code": 1}));
        }
        report
    }

    /// A directory that holds the changed file is not named by a path below it.
    #[test]
    fn a_directory_that_is_a_prefix_of_the_path_is_not_named() {
        let mut before = facts();
        before.changed[0].path = "/work/src".to_owned();
        let report = failed("code.outline", "cannot read /work/src/a.rs");
        assert!(of_failure(&before, &report).is_empty());
        assert!(names_path(
            "error in /work/src/a.rs line 3",
            "/work/src/a.rs"
        ));
        assert!(names_path("cannot write /work/src/a.rs.", "/work/src/a.rs"));
        assert!(names_path("`/work/src/a.rs`: refused", "/work/src/a.rs"));
        assert!(!names_path("error in /work/src/a.rs2", "/work/src/a.rs"));
        assert!(!names_path("error in /srv/work/src/a.rs", "/work/src/a.rs"));
        assert!(!names_path("error in /work/src/a.rs.bak", "/work/src/a.rs"));
    }

    /// A failure that does not depend on the content of a file names no file.
    #[test]
    fn a_failure_unrelated_to_content_names_no_file() {
        for code in [
            ErrorCode::Exists,
            ErrorCode::UnsupportedLanguage,
            ErrorCode::Type,
            ErrorCode::Syntax,
        ] {
            let mut report = Report::new(ReportStatus::Failed, "write");
            report.error = Some(Error::new(code, "error in /work/src/a.rs"));
            assert!(of_failure(&facts(), &report).is_empty(), "{code:?}");
        }
    }

    /// A failed call that ran no process is not tied to the last change.
    #[test]
    fn a_failed_run_that_ran_nothing_is_not_tied_to_the_last_change() {
        let found = of_failure(&facts(), &failed("run", "`fields` takes a list"));
        assert!(found.is_empty(), "{found:?}");
    }

    /// A failed run with no file in its error is tied to the last change.
    #[test]
    fn a_failed_run_is_tied_to_the_last_change() {
        let found = of_failure(&facts(), &failed_run("project.check", "build failed"));
        assert_eq!(found.len(), 1);
        assert!(
            found[0]
                .conclusion
                .starts_with("The session changed 1 file")
        );
        assert_eq!(found[0].next.as_deref(), Some("session.changes diff: true"));
    }

    /// A run that took much longer than the earlier one gets the entry `session_conclusion` with the program that shows what changed since.
    #[test]
    fn a_slower_run_gets_a_conclusion_with_its_next_program() {
        use crate::timing::Timing;
        let mut before = facts();
        before.timings.push(Timing {
            call: 1,
            kind: "run".to_owned(),
            elapsed_ms: 4_000,
        });
        let mut report = Report::new(ReportStatus::Ok, "run");
        let exec = nurt_contracts::value::Record::new(nurt_contracts::value::RecordKind::Exec)
            .with(
                "elapsed",
                nurt_contracts::value::Value::Duration(
                    nurt_contracts::value::Duration::from_millis(7_300),
                ),
            );
        report.exec = Some(exec);
        let found = of_timing(&before, &report).expect("conclusion");
        assert_eq!(
            found.conclusion,
            "The run took 7.3 s, 82% longer than call 1 of the same kind (4.0 s)."
        );
        assert_eq!(found.next.as_deref(), Some("context"));
        attach_notable(&mut report, Some(found));
        let entry = &report.notable[0];
        assert_eq!(entry.code, Notable::SessionConclusion);
        assert_eq!(
            entry.detail.as_deref(),
            Some(
                "The run took 7.3 s, 82% longer than call 1 of the same kind (4.0 s); next: context"
            )
        );
    }

    /// A call that did not fail, or a failure of another kind of call without
    /// a named file, has no conclusion.
    #[test]
    fn nothing_to_conclude_gives_nothing() {
        let ok = Report::new(ReportStatus::Ok, "run");
        assert!(of_failure(&facts(), &ok).is_empty());
        assert!(of_failure(&facts(), &failed("find", "other")).is_empty());
    }

    /// The conclusions and the programs go to the error without repeating.
    #[test]
    fn the_conclusions_are_attached_to_the_error() {
        let mut report = failed_run("project.check", "build failed");
        let found = of_failure(&facts(), &report);
        attach(&mut report, found.clone());
        attach(&mut report, found);
        let error = report.error.as_ref().unwrap();
        assert_eq!(error.next_steps, ["session.changes diff: true"]);
        assert!(error.details.contains_key(CONCLUSIONS));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
