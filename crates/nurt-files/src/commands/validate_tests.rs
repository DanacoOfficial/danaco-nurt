// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-files/src/commands/validate_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (validate_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::path::Path;
use std::sync::Arc;

use nurt_contracts::keypath::KeyPath;
use nurt_contracts::services::{
    ByteRange, DocFormatId, DocFormatInfo, DocItem, DocService, SerializeOptions, Services,
    TextPosition, TextSpan,
};
use nurt_contracts::stage::ArgValue;
use nurt_contracts::value::Record;
use nurt_testkit::ctx::TestContext;

use super::*;
use crate::commands::edit::fixture::abs;

/// Document service that knows `.json` files and reports one error for
/// unbalanced braces and one for every `!`.
struct BraceChecker;

fn issue(kind: &str, message: &str, offset: u64) -> SyntaxIssue {
    let position = TextPosition { line: 1, column: 1 };
    SyntaxIssue {
        severity: IssueSeverity::Error,
        message: message.to_owned(),
        span: TextSpan {
            bytes: ByteRange::new(offset, offset),
            start: position,
            end: position,
        },
        kind: Some(kind.to_owned()),
    }
}

impl DocService for BraceChecker {
    fn formats(&self) -> Vec<DocFormatInfo> {
        Vec::new()
    }

    fn detect_format(&self, path: Option<&Path>, _bytes: &[u8]) -> Option<DocFormatId> {
        path.filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .map(|_| DocFormatId::JSON)
    }

    fn read_keys(
        &self,
        _bytes: &[u8],
        _format: &DocFormatId,
        _key: &KeyPath,
        _depth: Option<u32>,
    ) -> Result<Vec<DocItem>> {
        Ok(Vec::new())
    }

    fn check_syntax(&self, bytes: &[u8], _format: &DocFormatId) -> Result<Vec<SyntaxIssue>> {
        let open = bytes.iter().filter(|byte| **byte == b'{').count();
        let close = bytes.iter().filter(|byte| **byte == b'}').count();
        let mut issues = Vec::new();
        if open != close {
            issues.push(issue("unbalanced", "unbalanced braces", 0));
        }
        for (offset, _) in bytes.iter().enumerate().filter(|(_, byte)| **byte == b'!') {
            issues.push(issue("unexpected", "unexpected `!`", offset as u64));
        }
        let mut warning = issue("style", "trailing space", 0);
        warning.severity = IssueSeverity::Warning;
        if bytes.ends_with(b" ") {
            issues.push(warning);
        }
        Ok(issues)
    }

    fn serialize_records(
        &self,
        _records: &[Record],
        _format: &DocFormatId,
        _options: &SerializeOptions,
    ) -> Result<Vec<u8>> {
        Ok(Vec::new())
    }
}

fn checked() -> TestContext {
    TestContext::new().with_services(Services::new().with_doc(Arc::new(BraceChecker)))
}

fn arg(value: Value) -> BoundArgs {
    BoundArgs::new("edit").with(VALIDATE, ArgValue::Value(value), false)
}

#[test]
fn validate_defaults_to_reject_and_reads_every_value() {
    assert_eq!(
        validate_param(&BoundArgs::new("edit")).unwrap(),
        Validate::Reject
    );
    for (name, expected) in [
        ("off", Validate::Off),
        ("warn", Validate::Warn),
        ("reject", Validate::Reject),
    ] {
        assert_eq!(
            validate_param(&arg(Value::Enum(name.to_owned()))).unwrap(),
            expected
        );
    }
    let unknown = validate_param(&arg(Value::Text("strict".to_owned()))).unwrap_err();
    assert_eq!(unknown.code(), ErrorCode::UnknownValue);
    let wrong = validate_param(&arg(Value::Bool(true))).unwrap_err();
    assert_eq!(wrong.code(), ErrorCode::Type);
}

#[test]
fn a_new_syntax_error_rejects_the_change() {
    let test = checked();
    let path = abs("/data/config.json");
    let error = check_change(
        &test.ctx(),
        "edit",
        &path,
        b"{\"a\": 1}",
        b"{\"a\": 1",
        Validate::Reject,
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::RolledBack);
    assert_eq!(error.problem.as_deref(), Some("validate_failed"));
    assert_eq!(error.sample.len(), 1);
    assert!(error.sample[0].ends_with("unbalanced braces [json]"));
    let cause = error.cause.as_ref().unwrap();
    assert_eq!(cause.code(), ErrorCode::DocParse);
    assert_eq!(
        cause.location.as_ref().map(|location| location.line),
        Some(Some(1))
    );
}

#[test]
fn errors_present_before_the_change_do_not_reject_it() {
    let test = checked();
    let path = abs("/data/config.json");
    check_change(
        &test.ctx(),
        "edit",
        &path,
        b"{\"a\": 1",
        b"{\"a\": 2",
        Validate::Reject,
    )
    .unwrap();
    let found = added_issues(&test.ctx(), &path, b"{!}", b"{!!} ").unwrap();
    assert_eq!(found.checker, "json");
    assert_eq!(found.issues.len(), 1);
    assert_eq!(found.issues[0].kind.as_deref(), Some("unexpected"));
}

#[test]
fn warn_reports_new_errors_and_keeps_the_change() {
    let test = checked();
    let path = abs("/data/config.json");
    check_change(&test.ctx(), "replace", &path, b"{}", b"{!}", Validate::Warn).unwrap();
    let events = test.events().take();
    assert_eq!(events.len(), 1);
    let Event::Log(log) = &events[0] else {
        panic!("expected a log event, got {:?}", events[0]);
    };
    assert_eq!(log.level, LogLevel::Warn);
    assert_eq!(log.source.as_deref(), Some("replace"));
    assert!(log.message.contains("1 syntax error"));
}

#[test]
fn off_and_unknown_formats_are_not_validated() {
    let test = checked();
    let json = abs("/data/config.json");
    check_change(&test.ctx(), "edit", &json, b"{}", b"{", Validate::Off).unwrap();
    let text = abs("/data/notes.txt");
    check_change(&test.ctx(), "edit", &text, b"{}", b"{", Validate::Reject).unwrap();
    assert_eq!(added_issues(&test.ctx(), &text, b"{}", b"{"), None);
}

#[test]
fn contexts_without_checkers_are_not_validated() {
    let test = TestContext::new();
    let path = abs("/data/config.json");
    assert_eq!(added_issues(&test.ctx(), &path, b"{}", b"{"), None);
    check_change(&test.ctx(), "edit", &path, b"{}", b"{", Validate::Reject).unwrap();
    let bare = TestContext::new().with_services(Services::new());
    assert_eq!(added_issues(&bare.ctx(), &path, b"{}", b"{"), None);
}

#[test]
fn warn_lists_only_the_first_errors() {
    let test = checked();
    let path = abs("/data/config.json");
    let after = format!("{{}}{}", "!".repeat(ISSUES_SHOWN + 4));
    check_change(
        &test.ctx(),
        "edit",
        &path,
        b"{}",
        after.as_bytes(),
        Validate::Warn,
    )
    .unwrap();
    let events = test.events().take();
    let Event::Log(log) = &events[0] else {
        panic!("expected a log event, got {:?}", events[0]);
    };
    assert!(log.message.contains("12 syntax errors"));
    assert_eq!(log.message.matches("unexpected").count(), ISSUES_SHOWN);
}

#[test]
fn every_earlier_error_cancels_one_new_error_only() {
    let one = issue("unexpected", "unexpected `!`", 0);
    let new = added(std::slice::from_ref(&one), vec![one.clone(), one.clone()]);
    assert_eq!(new.len(), 1);
    let other = issue("unbalanced", "unbalanced braces", 0);
    let new = added(std::slice::from_ref(&one), vec![other.clone()]);
    assert_eq!(new, [other]);
    assert!(added(&[], Vec::new()).is_empty());
}

#[test]
fn rejection_lists_at_most_the_shown_errors() {
    let path = abs("/data/a.json");
    let issues = (0..20)
        .map(|n| issue("unexpected", "unexpected `!`", n))
        .collect();
    let error = rejection(
        &path,
        &AddedIssues {
            checker: "json".to_owned(),
            issues,
        },
    );
    assert_eq!(error.sample.len(), ISSUES_SHOWN);
    assert!(error.message.contains("20 syntax errors"));
    assert_eq!(error.actual, Some(serde_json::json!(20)));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
