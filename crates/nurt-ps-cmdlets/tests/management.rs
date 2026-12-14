// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::tests::management
// Responsibility:   Behaviour of the provider and management cmdlets: the programs they build and the objects they write.
// Dependencies:     nurt_ps_cmdlets, nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Behaviour of the provider and management cmdlets, checked against the
//! documentation of PowerShell 7.5: the exact programs of the Nurt command
//! language that reach the gateway (`-WhatIf` as a preview) and the objects
//! with the properties of the .NET types.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]
#![allow(
    unused_imports,
    dead_code,
    missing_docs,
    clippy::result_large_err,
    clippy::large_enum_variant,
    clippy::approx_constant,
    reason = "the tests of the PowerShell crates share fixtures and compare the full error record"
)]

use std::sync::Arc;

use nurt_ps_cmdlets::providers::{ProviderKind, parse_path};
use nurt_ps_cmdlets::testing::{
    FakeContext, FakeGateway, Outcome, object, on, property, registry, run_in, text, texts,
};
use nurt_ps_runtime::cmdlet::{VariableInfo, VariableOptions};
use nurt_ps_runtime::value::DateTimeKind;
use nurt_ps_runtime::{
    CallContext, Platform, PsDateTime, PsMember, RuntimeError, SessionAccess, Value,
};
use serde_json::json;

fn gw(context: &FakeContext) -> Arc<FakeGateway> {
    context.gateway.clone().expect("the context has a gateway")
}

fn note(value: &Value, name: &str) -> Option<Value> {
    match value {
        Value::Object(object) => match object.member(name) {
            Some(PsMember::NoteProperty { value, .. }) => Some(value),
            _ => None,
        },
        _ => None,
    }
}

fn type_name(value: &Value) -> String {
    match value {
        Value::Object(object) => object.type_names().first().cloned().unwrap_or_default(),
        other => other.type_name().unwrap_or_default(),
    }
}

fn no_failure(out: &Outcome) {
    assert!(
        out.failure.is_none(),
        "unexpected failure: {:?}",
        out.failure
    );
}

fn failure_of(out: &Outcome) -> &RuntimeError {
    out.failure.as_ref().expect("the cmdlet should fail")
}

fn windows() -> FakeContext {
    let mut context = FakeContext::new();
    context.os = Platform::Windows;
    context
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let shifted = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * shifted + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn utc_date(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> Value {
    let ticks = (days_from_civil(y, mo, d) + 719_162) * 864_000_000_000
        + (h * 3600 + mi * 60 + s) * 10_000_000;
    Value::DateTime(PsDateTime::new(ticks, DateTimeKind::Utc))
}

fn file_record() -> serde_json::Value {
    json!({
        "path": "/tmp/a.txt", "name": "a.txt", "stem": "a", "extension": "txt",
        "parent": "/tmp", "type": "file", "size": 1200,
        "modified": "2026-11-21T09:12:00Z", "exists": true,
        "readonly": false, "hidden": false
    })
}

fn directory_record(path: &str, name: &str) -> serde_json::Value {
    json!({
        "path": path, "name": name, "type": "directory", "size": 4096,
        "modified": "2026-11-21T09:12:00Z", "exists": true, "depth": 1,
        "relative": name
    })
}

fn listing() -> Vec<serde_json::Value> {
    vec![
        json!({"path": "/tmp/a.txt", "name": "a.txt", "type": "file", "size": 3,
               "depth": 1, "relative": "a.txt", "modified": "2026-11-21T09:12:00Z"}),
        json!({"path": "/tmp/d", "name": "d", "type": "directory", "size": 4096,
               "depth": 1, "relative": "d", "modified": "2026-11-21T09:12:00Z"}),
    ]
}

fn names_of(out: &mut Outcome, name: &str) -> Vec<String> {
    out.output
        .clone()
        .iter()
        .map(|v| property(&mut out.context, v, name))
        .collect()
}

// ---------------------------------------------------------------- Remove-Item

#[test]
fn remove_item_builds_the_remove_command() {
    let context = FakeContext::new();
    gw(&context).answer_changed("remove", 1);
    let out = run_in(
        context,
        &registry(),
        "Remove-Item",
        vec![("Path", text("/tmp/x.txt"))],
        vec![],
    );
    no_failure(&out);
    assert_eq!(out.programs(), vec![r#"remove "/tmp/x.txt""#]);
    assert!(!out.calls()[0].preview);
    assert!(out.errors.is_empty());
    assert_eq!(
        out.context.asked,
        vec![("/tmp/x.txt".to_owned(), "Remove File".to_owned())]
    );
}

#[test]
fn remove_item_what_if_runs_a_preview() {
    let mut context = FakeContext::new();
    context.whatif = true;
    let out = run_in(
        context,
        &registry(),
        "Remove-Item",
        vec![("Path", text("/tmp/x.txt"))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"remove "/tmp/x.txt""#]);
    assert!(out.calls()[0].preview);
    assert!(out.errors.is_empty());
}

#[test]
fn remove_item_reports_a_missing_path() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Remove-Item",
        vec![("Path", text("/tmp/none.txt"))],
        vec![],
    );
    assert_eq!(out.errors.len(), 1);
    assert_eq!(out.errors[0].error_id, "PathNotFound");
    assert_eq!(
        out.errors[0].exception_type,
        "System.Management.Automation.ItemNotFoundException"
    );
}

#[test]
fn remove_item_recurse_asks_to_remove_a_directory() {
    let context = FakeContext::new();
    gw(&context).answer_changed("remove", 5);
    let out = run_in(
        context,
        &registry(),
        "Remove-Item",
        vec![("Path", text("/tmp/d")), ("Recurse", on()), ("Force", on())],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"remove "/tmp/d""#]);
    assert_eq!(out.context.asked[0].1, "Remove Directory");
}

#[test]
fn remove_item_several_paths_make_one_program() {
    let context = FakeContext::new();
    gw(&context).answer_changed("remove", 2);
    let out = run_in(
        context,
        &registry(),
        "Remove-Item",
        vec![("Path", texts(&["/a/x", "/b/y"]))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"remove ["/a/x", "/b/y"]"#]);
}

#[test]
fn remove_item_expands_wildcards_through_the_engine() {
    let context = FakeContext::new();
    let gateway = gw(&context);
    gateway.answer(
        "list",
        vec![
            json!({"name": "a.txt"}),
            json!({"name": "b.md"}),
            json!({"name": "c.txt"}),
        ],
    );
    gateway.answer("info", vec![json!({"exists": true})]);
    gateway.answer_changed("remove", 2);
    let out = run_in(
        context,
        &registry(),
        "Remove-Item",
        vec![("Path", text("/tmp/*.txt"))],
        vec![],
    );
    no_failure(&out);
    let programs = out.programs();
    assert_eq!(programs[0], r#"list "/tmp" hidden: true"#);
    assert_eq!(
        programs.last().map(String::as_str),
        Some(r#"remove ["/tmp/a.txt", "/tmp/c.txt"]"#)
    );
    assert_eq!(programs.len(), 4);
}

#[test]
fn remove_item_literal_path_is_not_a_pattern() {
    let context = FakeContext::new();
    gw(&context).answer_changed("remove", 1);
    let out = run_in(
        context,
        &registry(),
        "Remove-Item",
        vec![("LiteralPath", text("/tmp/[a].txt"))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"remove "/tmp/[a].txt""#]);
}

#[test]
fn remove_item_backtick_escapes_a_wildcard() {
    let context = FakeContext::new();
    gw(&context).answer_changed("remove", 1);
    let out = run_in(
        context,
        &registry(),
        "Remove-Item",
        vec![("Path", text("/tmp/a`*.txt"))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"remove "/tmp/a*.txt""#]);
}

#[test]
fn remove_item_expands_the_tilde() {
    let context = FakeContext::new();
    gw(&context).answer_changed("remove", 1);
    let out = run_in(
        context,
        &registry(),
        "Remove-Item",
        vec![("Path", text("~/old.txt"))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"remove "/home/user/old.txt""#]);
}

#[test]
fn remove_item_resolves_relative_paths_against_the_location() {
    let context = FakeContext::new();
    gw(&context).answer_changed("remove", 1);
    let out = run_in(
        context,
        &registry(),
        "Remove-Item",
        vec![("Path", text("rel.txt"))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"remove "/work/rel.txt""#]);
}

#[test]
fn remove_item_accepts_a_provider_qualified_path() {
    let context = FakeContext::new();
    gw(&context).answer_changed("remove", 1);
    let out = run_in(
        context,
        &registry(),
        "Remove-Item",
        vec![(
            "Path",
            text("Microsoft.PowerShell.Core\\FileSystem::/tmp/x"),
        )],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"remove "/tmp/x""#]);
}

#[test]
fn remove_item_on_windows_keeps_the_backslashes_of_the_path() {
    let context = windows();
    gw(&context).answer_changed("remove", 1);
    let out = run_in(
        context,
        &registry(),
        "Remove-Item",
        vec![("Path", text("C:\\a\\b.txt"))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"remove "C:\\a\\b.txt""#]);
}

#[test]
fn remove_item_declined_confirmation_runs_nothing() {
    let mut context = FakeContext::new();
    context.confirm = false;
    let out = run_in(
        context,
        &registry(),
        "Remove-Item",
        vec![("Path", text("/tmp/x"))],
        vec![],
    );
    assert!(out.programs().is_empty());
}

#[test]
fn remove_item_include_and_exclude_filter_by_name() {
    let context = FakeContext::new();
    let gateway = gw(&context);
    gateway.answer(
        "list",
        vec![json!({"name": "a.txt"}), json!({"name": "b.txt"})],
    );
    gateway.answer("info", vec![json!({"exists": true})]);
    gateway.answer_changed("remove", 1);
    let out = run_in(
        context,
        &registry(),
        "Remove-Item",
        vec![("Path", text("/tmp/*")), ("Exclude", text("b*"))],
        vec![],
    );
    assert_eq!(
        out.programs().last().map(String::as_str),
        Some(r#"remove "/tmp/a.txt""#)
    );
}

// ---------------------------------------------------------------- Copy-Item, Move-Item, Rename-Item

#[test]
fn copy_item_builds_the_copy_command() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Copy-Item",
        vec![("Path", text("/a/x.txt")), ("Destination", text("/b"))],
        vec![],
    );
    no_failure(&out);
    assert_eq!(out.programs(), vec![r#"copy "/a/x.txt" to: "/b""#]);
    assert_eq!(
        out.context.asked,
        vec![(
            "Item: /a/x.txt Destination: /b".to_owned(),
            "Copy File".to_owned()
        )]
    );
}

#[test]
fn copy_item_several_sources_make_one_program() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Copy-Item",
        vec![
            ("Path", texts(&["/a/1", "/a/2"])),
            ("Destination", text("/b")),
        ],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"copy ["/a/1", "/a/2"] to: "/b""#]);
}

#[test]
fn copy_item_what_if_runs_a_preview() {
    let mut context = FakeContext::new();
    context.whatif = true;
    let out = run_in(
        context,
        &registry(),
        "Copy-Item",
        vec![
            ("Path", text("/a/x")),
            ("Destination", text("/b/y")),
            ("PassThru", on()),
        ],
        vec![],
    );
    assert!(out.calls()[0].preview);
    assert!(out.output.is_empty());
}

#[test]
fn copy_item_needs_a_destination() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Copy-Item",
        vec![("Path", text("/a/x"))],
        vec![],
    );
    assert_eq!(failure_of(&out).error_id, "ParameterBindingException");
}

#[test]
fn copy_item_pass_thru_describes_the_copy() {
    let context = FakeContext::new();
    gw(&context).answer("info", vec![file_record()]);
    let out = run_in(
        context,
        &registry(),
        "Copy-Item",
        vec![
            ("Path", text("/a/x.txt")),
            ("Destination", text("/tmp/a.txt")),
            ("PassThru", on()),
        ],
        vec![],
    );
    assert_eq!(out.output.len(), 1);
    assert_eq!(type_name(&out.output[0]), "System.IO.FileInfo");
}

#[test]
fn move_item_builds_the_move_command() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Move-Item",
        vec![
            ("Path", text("/a/x.txt")),
            ("Destination", text("/b/y.txt")),
        ],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"move "/a/x.txt" to: "/b/y.txt""#]);
    assert_eq!(out.context.asked[0].1, "Move File");
}

#[test]
fn move_item_filters_sources_by_name() {
    let context = FakeContext::new();
    let gateway = gw(&context);
    gateway.answer(
        "list",
        vec![json!({"name": "a.txt"}), json!({"name": "b.log"})],
    );
    gateway.answer("info", vec![json!({"exists": true})]);
    let out = run_in(
        context,
        &registry(),
        "Move-Item",
        vec![
            ("Path", text("/tmp/*")),
            ("Destination", text("/b")),
            ("Include", text("*.log")),
        ],
        vec![],
    );
    assert_eq!(
        out.programs().last().map(String::as_str),
        Some(r#"move "/tmp/b.log" to: "/b""#)
    );
}

#[test]
fn rename_item_builds_the_rename_command() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Rename-Item",
        vec![("Path", text("/tmp/a.txt")), ("NewName", text("b.txt"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"rename path: "/tmp/a.txt" to: "b.txt""#]
    );
    assert_eq!(
        out.context.asked,
        vec![(
            "Item: /tmp/a.txt Destination: b.txt".to_owned(),
            "Rename File".to_owned()
        )]
    );
}

#[test]
fn rename_item_what_if_runs_a_preview() {
    let mut context = FakeContext::new();
    context.whatif = true;
    let out = run_in(
        context,
        &registry(),
        "Rename-Item",
        vec![("Path", text("/tmp/a.txt")), ("NewName", text("b.txt"))],
        vec![],
    );
    assert!(out.calls()[0].preview);
}

// ---------------------------------------------------------------- New-Item

#[test]
fn new_item_directory() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "New-Item",
        vec![("Path", text("/tmp/d")), ("ItemType", text("Directory"))],
        vec![],
    );
    no_failure(&out);
    assert_eq!(
        out.programs()[0],
        r#"create "/tmp/d" type: directory on_exists: error"#
    );
    assert_eq!(out.context.asked[0].1, "Create File");
}

#[test]
fn new_item_directory_with_force_accepts_an_existing_one() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "New-Item",
        vec![
            ("Path", text("/tmp/d")),
            ("ItemType", text("Directory")),
            ("Force", on()),
        ],
        vec![],
    );
    assert_eq!(out.programs()[0], r#"create "/tmp/d" type: directory"#);
}

#[test]
fn new_item_file() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "New-Item",
        vec![("Path", text("/tmp/f.txt")), ("ItemType", text("File"))],
        vec![],
    );
    assert_eq!(
        out.programs()[0],
        r#"create "/tmp/f.txt" type: file on_exists: error"#
    );
}

#[test]
fn new_item_file_with_a_value_writes_the_content() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "New-Item",
        vec![
            ("Path", text("/tmp/f.txt")),
            ("ItemType", text("File")),
            ("Value", text("hi")),
        ],
        vec![],
    );
    assert_eq!(out.programs()[0], r#"write "/tmp/f.txt" "hi" mode: create"#);
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "New-Item",
        vec![
            ("Path", text("/tmp/f.txt")),
            ("ItemType", text("File")),
            ("Value", text("hi")),
            ("Force", on()),
        ],
        vec![],
    );
    assert_eq!(
        out.programs()[0],
        r#"write "/tmp/f.txt" "hi" mode: overwrite"#
    );
}

#[test]
fn new_item_joins_name_to_path() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "New-Item",
        vec![
            ("Path", text("/tmp")),
            ("Name", text("n.txt")),
            ("ItemType", text("File")),
        ],
        vec![],
    );
    assert_eq!(
        out.programs()[0],
        r#"create "/tmp/n.txt" type: file on_exists: error"#
    );
}

#[test]
fn new_item_links() {
    let link = |kind: &str| -> String {
        let out = run_in(
            FakeContext::new(),
            &registry(),
            "New-Item",
            vec![
                ("Path", text("/tmp/l")),
                ("ItemType", text(kind)),
                ("Value", text("/tmp/target")),
            ],
            vec![],
        );
        out.programs()[0].clone()
    };
    assert_eq!(
        link("SymbolicLink"),
        r#"create "/tmp/l" type: link target: "/tmp/target""#
    );
    assert_eq!(
        link("HardLink"),
        r#"create "/tmp/l" type: link hard: true target: "/tmp/target""#
    );
    assert_eq!(
        link("Junction"),
        r#"create "/tmp/l" type: junction target: "/tmp/target""#
    );
}

#[test]
fn new_item_link_needs_a_target() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "New-Item",
        vec![("Path", text("/tmp/l")), ("ItemType", text("SymbolicLink"))],
        vec![],
    );
    assert!(out.failure.is_some());
}

#[test]
fn new_item_unknown_type_is_rejected() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "New-Item",
        vec![("Path", text("/tmp/l")), ("ItemType", text("Socket"))],
        vec![],
    );
    assert_eq!(
        failure_of(&out).error_id,
        "ParameterArgumentValidationError"
    );
}

#[test]
fn new_item_describes_the_created_item() {
    let context = FakeContext::new();
    gw(&context).answer("info", vec![directory_record("/tmp/d", "d")]);
    let mut out = run_in(
        context,
        &registry(),
        "New-Item",
        vec![("Path", text("/tmp/d")), ("ItemType", text("Directory"))],
        vec![],
    );
    assert_eq!(out.output.len(), 1);
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "PSIsContainer"), "True");
    assert_eq!(type_name(&value), "System.IO.DirectoryInfo");
}

#[test]
fn new_item_what_if_creates_nothing_and_writes_nothing() {
    let mut context = FakeContext::new();
    context.whatif = true;
    let out = run_in(
        context,
        &registry(),
        "New-Item",
        vec![("Path", text("/tmp/d")), ("ItemType", text("Directory"))],
        vec![],
    );
    assert_eq!(out.programs().len(), 1);
    assert!(out.calls()[0].preview);
    assert!(out.output.is_empty());
}

// ---------------------------------------------------------------- Get-ChildItem, Get-Item

fn listing_context() -> FakeContext {
    let context = FakeContext::new();
    let gateway = gw(&context);
    gateway.answer("info", vec![directory_record("/tmp", "tmp")]);
    gateway.answer("list", listing());
    context
}

#[test]
fn get_child_item_lists_a_directory() {
    let mut out = run_in(
        listing_context(),
        &registry(),
        "Get-ChildItem",
        vec![("Path", text("/tmp"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"info "/tmp""#, r#"list "/tmp" hidden: false"#]
    );
    assert_eq!(names_of(&mut out, "Name"), vec!["a.txt", "d"]);
    assert_eq!(type_name(&out.output[0]), "System.IO.FileInfo");
    assert_eq!(type_name(&out.output[1]), "System.IO.DirectoryInfo");
}

#[test]
fn get_child_item_force_shows_hidden_entries() {
    let out = run_in(
        listing_context(),
        &registry(),
        "Get-ChildItem",
        vec![("Path", text("/tmp")), ("Force", on())],
        vec![],
    );
    assert_eq!(out.programs()[1], r#"list "/tmp" hidden: true"#);
}

#[test]
fn get_child_item_name_writes_strings() {
    let out = run_in(
        listing_context(),
        &registry(),
        "Get-ChildItem",
        vec![("Path", text("/tmp")), ("Name", on())],
        vec![],
    );
    assert_eq!(out.output, vec![Value::from("a.txt"), Value::from("d")]);
}

#[test]
fn get_child_item_file_and_directory_switches() {
    let mut out = run_in(
        listing_context(),
        &registry(),
        "Get-ChildItem",
        vec![("Path", text("/tmp")), ("File", on())],
        vec![],
    );
    assert_eq!(names_of(&mut out, "Name"), vec!["a.txt"]);
    let mut out = run_in(
        listing_context(),
        &registry(),
        "Get-ChildItem",
        vec![("Path", text("/tmp")), ("Directory", on())],
        vec![],
    );
    assert_eq!(names_of(&mut out, "Name"), vec!["d"]);
}

#[test]
fn get_child_item_filter_include_and_exclude() {
    let mut out = run_in(
        listing_context(),
        &registry(),
        "Get-ChildItem",
        vec![("Path", text("/tmp")), ("Filter", text("*.txt"))],
        vec![],
    );
    assert_eq!(names_of(&mut out, "Name"), vec!["a.txt"]);
    let mut out = run_in(
        listing_context(),
        &registry(),
        "Get-ChildItem",
        vec![("Path", text("/tmp")), ("Exclude", text("*.txt"))],
        vec![],
    );
    assert_eq!(names_of(&mut out, "Name"), vec!["d"]);
    let mut out = run_in(
        listing_context(),
        &registry(),
        "Get-ChildItem",
        vec![("Path", text("/tmp")), ("Include", text("d"))],
        vec![],
    );
    assert_eq!(names_of(&mut out, "Name"), vec!["d"]);
}

#[test]
fn get_child_item_recurse_uses_find() {
    let context = FakeContext::new();
    let gateway = gw(&context);
    gateway.answer("info", vec![directory_record("/tmp", "tmp")]);
    gateway.answer(
        "find",
        vec![
            json!({"path": "/tmp/d/b.go", "name": "b.go", "type": "file", "depth": 2,
                    "relative": "d/b.go", "size": 1}),
        ],
    );
    let mut out = run_in(
        context,
        &registry(),
        "Get-ChildItem",
        vec![("Path", text("/tmp")), ("Recurse", on())],
        vec![],
    );
    assert_eq!(
        out.programs()[1],
        r#"find "/tmp" glob: "**" type: any hidden: false"#
    );
    assert_eq!(names_of(&mut out, "FullName"), vec!["/tmp/d/b.go"]);
}

#[test]
fn get_child_item_recurse_options_reach_the_command() {
    let context = listing_context();
    let out = run_in(
        context,
        &registry(),
        "Get-ChildItem",
        vec![
            ("Path", text("/tmp")),
            ("Recurse", on()),
            ("Filter", text("*.go")),
            ("Depth", Value::Int32(2)),
            ("FollowSymlink", on()),
            ("Force", on()),
        ],
        vec![],
    );
    assert_eq!(
        out.programs()[1],
        r#"find "/tmp" glob: "**/*.go" type: any hidden: true depth: 3 follow_links: true"#
    );
}

#[test]
fn get_child_item_recurse_name_gives_relative_paths() {
    let context = FakeContext::new();
    let gateway = gw(&context);
    gateway.answer("info", vec![directory_record("/tmp", "tmp")]);
    gateway.answer(
        "find",
        vec![json!({"path": "/tmp/d/b.go", "name": "b.go", "type": "file", "depth": 2, "relative": "d/b.go"})],
    );
    let out = run_in(
        context,
        &registry(),
        "Get-ChildItem",
        vec![("Path", text("/tmp")), ("Recurse", on()), ("Name", on())],
        vec![],
    );
    assert_eq!(out.output, vec![Value::from("d/b.go")]);
}

#[test]
fn get_child_item_on_a_file_returns_the_file() {
    let context = FakeContext::new();
    gw(&context).answer("info", vec![file_record()]);
    let mut out = run_in(
        context,
        &registry(),
        "Get-ChildItem",
        vec![("Path", text("/tmp/a.txt"))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"info "/tmp/a.txt""#]);
    assert_eq!(names_of(&mut out, "Name"), vec!["a.txt"]);
}

#[test]
fn get_child_item_missing_path_is_an_error() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Get-ChildItem",
        vec![("Path", text("/none"))],
        vec![],
    );
    assert_eq!(out.errors.len(), 1);
    assert_eq!(out.errors[0].error_id, "PathNotFound");
}

#[test]
fn get_child_item_without_a_path_lists_the_location() {
    let out = run_in(
        listing_context_for("/work"),
        &registry(),
        "Get-ChildItem",
        vec![],
        vec![],
    );
    assert_eq!(out.programs()[0], r#"info "/work""#);
}

fn listing_context_for(path: &str) -> FakeContext {
    let context = FakeContext::new();
    let gateway = gw(&context);
    gateway.answer("info", vec![directory_record(path, "work")]);
    gateway.answer("list", listing());
    context
}

#[test]
fn get_item_describes_a_file_like_fileinfo() {
    let context = FakeContext::new();
    gw(&context).answer("info", vec![file_record()]);
    let mut out = run_in(
        context,
        &registry(),
        "Get-Item",
        vec![("Path", text("/tmp/a.txt"))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"info "/tmp/a.txt""#]);
    let value = out.output[0].clone();
    assert_eq!(type_name(&value), "System.IO.FileInfo");
    for (name, expected) in [
        ("Name", "a.txt"),
        ("FullName", "/tmp/a.txt"),
        ("Length", "1200"),
        ("Extension", ".txt"),
        ("BaseName", "a"),
        ("DirectoryName", "/tmp"),
        ("Mode", "-a---"),
        ("Attributes", "Archive"),
        ("PSIsContainer", "False"),
        ("PSChildName", "a.txt"),
        (
            "PSPath",
            "Microsoft.PowerShell.Core\\FileSystem::/tmp/a.txt",
        ),
        (
            "PSParentPath",
            "Microsoft.PowerShell.Core\\FileSystem::/tmp",
        ),
        ("PSProvider", "Microsoft.PowerShell.Core\\FileSystem"),
        ("IsReadOnly", "False"),
        ("Exists", "True"),
        ("LastWriteTimeUtc", "11/21/2026 09:12:00"),
    ] {
        assert_eq!(property(&mut out.context, &value, name), expected, "{name}");
    }
    let directory = note(&value, "Directory").expect("Directory");
    assert_eq!(note(&directory, "FullName"), Some(Value::from("/tmp")));
    let drive = note(&value, "PSDrive").expect("PSDrive");
    assert_eq!(note(&drive, "Name"), Some(Value::from("/")));
}

#[test]
fn get_item_describes_a_directory_like_directoryinfo() {
    let context = FakeContext::new();
    gw(&context).answer("info", vec![directory_record("/tmp/d", "d")]);
    let mut out = run_in(
        context,
        &registry(),
        "Get-Item",
        vec![("Path", text("/tmp/d"))],
        vec![],
    );
    let value = out.output[0].clone();
    assert_eq!(type_name(&value), "System.IO.DirectoryInfo");
    assert_eq!(property(&mut out.context, &value, "Mode"), "d----");
    assert_eq!(
        property(&mut out.context, &value, "Attributes"),
        "Directory"
    );
    assert_eq!(property(&mut out.context, &value, "PSIsContainer"), "True");
    assert_eq!(property(&mut out.context, &value, "Length"), "<missing>");
}

#[test]
fn get_item_read_only_and_hidden_attributes() {
    let context = FakeContext::new();
    let mut record = file_record();
    record["readonly"] = json!(true);
    record["hidden"] = json!(true);
    gw(&context).answer("info", vec![record]);
    let mut out = run_in(
        context,
        &registry(),
        "Get-Item",
        vec![("Path", text("/tmp/a.txt"))],
        vec![],
    );
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "Mode"), "-arh-");
    assert_eq!(
        property(&mut out.context, &value, "Attributes"),
        "ReadOnly, Hidden, Archive"
    );
    assert_eq!(property(&mut out.context, &value, "IsReadOnly"), "True");
}

#[test]
fn get_item_missing_path() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Get-Item",
        vec![("Path", text("/tmp/none"))],
        vec![],
    );
    assert_eq!(out.errors[0].error_id, "PathNotFound");
    assert!(out.output.is_empty());
}

#[test]
fn get_item_link_properties() {
    let context = FakeContext::new();
    let mut record = file_record();
    record["type"] = json!("link");
    record["link_target"] = json!("/tmp/real");
    record["link_type"] = json!("symbolic");
    gw(&context).answer("info", vec![record]);
    let mut out = run_in(
        context,
        &registry(),
        "Get-Item",
        vec![("Path", text("/tmp/a.txt"))],
        vec![],
    );
    let value = out.output[0].clone();
    assert_eq!(
        property(&mut out.context, &value, "LinkTarget"),
        "/tmp/real"
    );
    assert_eq!(
        property(&mut out.context, &value, "LinkType"),
        "SymbolicLink"
    );
    assert_eq!(property(&mut out.context, &value, "Mode"), "la---");
}

// ---------------------------------------------------------------- Test-Path

fn test_path(
    path: &str,
    answer: Option<serde_json::Value>,
    extra: Vec<(&str, Value)>,
) -> Vec<Value> {
    let context = FakeContext::new();
    if let Some(record) = answer {
        gw(&context).answer("info", vec![record]);
    }
    let mut parameters = vec![("Path", text(path))];
    parameters.extend(extra);
    run_in(context, &registry(), "Test-Path", parameters, vec![]).output
}

#[test]
fn test_path_of_existing_and_missing_items() {
    assert_eq!(
        test_path("/tmp/a.txt", Some(file_record()), vec![]),
        vec![Value::Bool(true)]
    );
    assert_eq!(
        test_path("/tmp/none", None, vec![]),
        vec![Value::Bool(false)]
    );
}

#[test]
fn test_path_asks_the_engine_with_info() {
    let context = FakeContext::new();
    let out = run_in(
        context,
        &registry(),
        "Test-Path",
        vec![("Path", text("/tmp/x"))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"info "/tmp/x""#]);
}

#[test]
fn test_path_type_filters() {
    let leaf = || vec![("PathType", text("Leaf"))];
    let container = || vec![("PathType", text("Container"))];
    assert_eq!(
        test_path("/tmp/a.txt", Some(file_record()), leaf()),
        vec![Value::Bool(true)]
    );
    assert_eq!(
        test_path("/tmp/a.txt", Some(file_record()), container()),
        vec![Value::Bool(false)]
    );
    let directory = directory_record("/tmp/d", "d");
    assert_eq!(
        test_path("/tmp/d", Some(directory.clone()), container()),
        vec![Value::Bool(true)]
    );
    assert_eq!(
        test_path("/tmp/d", Some(directory), leaf()),
        vec![Value::Bool(false)]
    );
}

#[test]
fn test_path_is_valid_does_not_touch_the_system() {
    let context = FakeContext::new();
    let out = run_in(
        context,
        &registry(),
        "Test-Path",
        vec![("Path", texts(&["a/b", ""])), ("IsValid", on())],
        vec![],
    );
    assert_eq!(out.output, vec![Value::Bool(true), Value::Bool(false)]);
    assert!(out.programs().is_empty());
}

#[test]
fn test_path_newer_and_older_than() {
    let newer = vec![("NewerThan", utc_date(2026, 11, 1, 0, 0, 0))];
    assert_eq!(
        test_path("/tmp/a.txt", Some(file_record()), newer),
        vec![Value::Bool(true)]
    );
    let newer_future = vec![("NewerThan", utc_date(2026, 12, 1, 0, 0, 0))];
    assert_eq!(
        test_path("/tmp/a.txt", Some(file_record()), newer_future),
        vec![Value::Bool(false)]
    );
    let older = vec![("OlderThan", utc_date(2026, 11, 1, 0, 0, 0))];
    assert_eq!(
        test_path("/tmp/a.txt", Some(file_record()), older),
        vec![Value::Bool(false)]
    );
    let older_future = vec![("OlderThan", utc_date(2026, 12, 1, 0, 0, 0))];
    assert_eq!(
        test_path("/tmp/a.txt", Some(file_record()), older_future),
        vec![Value::Bool(true)]
    );
}

#[test]
fn test_path_of_several_paths() {
    let context = FakeContext::new();
    gw(&context).answer("info", vec![file_record()]);
    let out = run_in(
        context,
        &registry(),
        "Test-Path",
        vec![("Path", texts(&["/tmp/a", "/tmp/b"]))],
        vec![],
    );
    assert_eq!(out.output, vec![Value::Bool(true), Value::Bool(true)]);
}

// ---------------------------------------------------------------- Resolve-Path, Convert-Path

#[test]
fn resolve_path_returns_a_path_info() {
    let context = FakeContext::new();
    gw(&context).answer("info", vec![json!({"exists": true})]);
    let mut out = run_in(
        context,
        &registry(),
        "Resolve-Path",
        vec![("Path", text("/tmp/a"))],
        vec![],
    );
    let value = out.output[0].clone();
    assert_eq!(out.context.to_text(&value), "/tmp/a");
    assert_eq!(property(&mut out.context, &value, "ProviderPath"), "/tmp/a");
    assert_eq!(
        property(&mut out.context, &value, "Provider"),
        "Microsoft.PowerShell.Core\\FileSystem"
    );
    assert_eq!(property(&mut out.context, &value, "Drive"), "/");
    assert_eq!(type_name(&value), "System.Management.Automation.PathInfo");
}

#[test]
fn resolve_path_relative() {
    let context = FakeContext::new();
    gw(&context).answer("info", vec![json!({"exists": true})]);
    let out = run_in(
        context,
        &registry(),
        "Resolve-Path",
        vec![("Path", text("a")), ("Relative", on())],
        vec![],
    );
    assert_eq!(out.output, vec![Value::from("./a")]);
}

#[test]
fn resolve_path_of_a_missing_path_is_an_error() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Resolve-Path",
        vec![("Path", text("/nope"))],
        vec![],
    );
    assert_eq!(out.errors[0].error_id, "PathNotFound");
    assert!(out.output.is_empty());
}

#[test]
fn convert_path_gives_the_provider_path() {
    let context = FakeContext::new();
    gw(&context).answer("info", vec![json!({"exists": true})]);
    let out = run_in(
        context,
        &registry(),
        "Convert-Path",
        vec![("Path", text("~/x"))],
        vec![],
    );
    assert_eq!(out.output, vec![Value::from("/home/user/x")]);
}

// ---------------------------------------------------------------- Split-Path, Join-Path

fn split(path: &str, switch: Option<&str>) -> Vec<Value> {
    let mut parameters = vec![("Path", text(path))];
    if let Some(name) = switch {
        parameters.push((name, on()));
    }
    run_in(
        FakeContext::new(),
        &registry(),
        "Split-Path",
        parameters,
        vec![],
    )
    .output
}

#[test]
fn split_path_parts() {
    assert_eq!(split("/tmp/a.txt", None), vec![Value::from("/tmp")]);
    assert_eq!(
        split("/tmp/a.txt", Some("Parent")),
        vec![Value::from("/tmp")]
    );
    assert_eq!(
        split("/tmp/a.txt", Some("Leaf")),
        vec![Value::from("a.txt")]
    );
    assert_eq!(
        split("/tmp/a.txt", Some("LeafBase")),
        vec![Value::from("a")]
    );
    assert_eq!(
        split("/tmp/a.tar.gz", Some("Extension")),
        vec![Value::from(".gz")]
    );
    assert_eq!(
        split("/tmp/a.tar.gz", Some("LeafBase")),
        vec![Value::from("a.tar")]
    );
}

#[test]
fn split_path_qualifier_and_absolute() {
    assert_eq!(
        split("C:\\a\\b", Some("Qualifier")),
        vec![Value::from("C:")]
    );
    assert_eq!(
        split("C:\\a\\b", Some("NoQualifier")),
        vec![Value::from("\\a\\b")]
    );
    assert_eq!(split("C:\\a\\b", None), vec![Value::from("C:\\a")]);
    assert_eq!(split("/tmp", Some("IsAbsolute")), vec![Value::Bool(true)]);
    assert_eq!(split("tmp", Some("IsAbsolute")), vec![Value::Bool(false)]);
}

#[test]
fn split_path_without_a_qualifier_is_an_error() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Split-Path",
        vec![("Path", text("/tmp")), ("Qualifier", on())],
        vec![],
    );
    assert_eq!(out.errors[0].error_id, "ParsePathFormatError");
    assert!(out.output.is_empty());
}

#[test]
fn split_path_of_several_paths() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Split-Path",
        vec![("Path", texts(&["/a/b", "/c/d"])), ("Leaf", on())],
        vec![],
    );
    assert_eq!(out.output, vec![Value::from("b"), Value::from("d")]);
}

fn join(parameters: Vec<(&str, Value)>) -> Vec<Value> {
    run_in(
        FakeContext::new(),
        &registry(),
        "Join-Path",
        parameters,
        vec![],
    )
    .output
}

#[test]
fn join_path_uses_the_separator_of_the_platform() {
    assert_eq!(
        join(vec![("Path", text("/tmp")), ("ChildPath", text("a"))]),
        vec![Value::from("/tmp/a")]
    );
    assert_eq!(
        join(vec![("Path", text("/tmp/")), ("ChildPath", text("/a"))]),
        vec![Value::from("/tmp/a")]
    );
    let out = run_in(
        windows(),
        &registry(),
        "Join-Path",
        vec![("Path", text("C:\\t")), ("ChildPath", text("a"))],
        vec![],
    );
    assert_eq!(out.output, vec![Value::from("C:\\t\\a")]);
}

#[test]
fn join_path_additional_child_paths() {
    assert_eq!(
        join(vec![
            ("Path", text("/tmp")),
            ("ChildPath", text("a")),
            ("AdditionalChildPath", texts(&["b", "c"])),
        ]),
        vec![Value::from("/tmp/a/b/c")]
    );
}

#[test]
fn join_path_of_several_paths() {
    assert_eq!(
        join(vec![
            ("Path", texts(&["/a", "/b"])),
            ("ChildPath", text("x"))
        ]),
        vec![Value::from("/a/x"), Value::from("/b/x")]
    );
}

#[test]
fn join_path_resolve_checks_existence() {
    let context = FakeContext::new();
    gw(&context).answer("info", vec![json!({"exists": true})]);
    let out = run_in(
        context,
        &registry(),
        "Join-Path",
        vec![
            ("Path", text("/tmp")),
            ("ChildPath", text("a")),
            ("Resolve", on()),
        ],
        vec![],
    );
    assert_eq!(out.output, vec![Value::from("/tmp/a")]);
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Join-Path",
        vec![
            ("Path", text("/tmp")),
            ("ChildPath", text("a")),
            ("Resolve", on()),
        ],
        vec![],
    );
    assert!(out.output.is_empty());
    assert_eq!(out.errors[0].error_id, "PathNotFound");
}

// ---------------------------------------------------------------- providers

#[test]
fn provider_paths_are_parsed() {
    let mut context = FakeContext::new();
    let env = parse_path(&mut context, "Env:PATH");
    assert_eq!(
        (env.provider, env.drive.as_str(), env.path.as_str()),
        (ProviderKind::Environment, "Env", "PATH")
    );
    let variable = parse_path(&mut context, "variable:x");
    assert_eq!(variable.provider, ProviderKind::Variable);
    assert_eq!(variable.path, "x");
    let function = parse_path(&mut context, "Function:foo");
    assert_eq!(function.provider, ProviderKind::Function);
    let alias = parse_path(&mut context, "Alias:ls");
    assert_eq!(alias.provider, ProviderKind::Alias);
    let registry_path = parse_path(&mut context, "HKLM:\\SOFTWARE\\X");
    assert_eq!(
        (
            registry_path.provider,
            registry_path.drive.as_str(),
            registry_path.path.as_str()
        ),
        (ProviderKind::Registry, "HKLM", "SOFTWARE\\X")
    );
    let qualified = parse_path(&mut context, "Registry::HKEY_LOCAL_MACHINE\\SOFTWARE");
    assert_eq!(
        (
            qualified.provider,
            qualified.drive.as_str(),
            qualified.path.as_str()
        ),
        (ProviderKind::Registry, "HKLM", "SOFTWARE")
    );
    let certificate = parse_path(&mut context, "Cert:\\CurrentUser");
    assert_eq!(certificate.provider, ProviderKind::Certificate);
}

#[test]
fn file_system_paths_are_made_absolute() {
    let mut context = FakeContext::new();
    let home = parse_path(&mut context, "~/x");
    assert_eq!(
        (home.provider, home.path.as_str()),
        (ProviderKind::FileSystem, "/home/user/x")
    );
    let relative = parse_path(&mut context, "x/y");
    assert_eq!(relative.path, "/work/x/y");
    let here = parse_path(&mut context, ".");
    assert_eq!(here.path, "/work");
    let qualified = parse_path(&mut context, "Microsoft.PowerShell.Core\\FileSystem::/tmp");
    assert_eq!(
        (qualified.provider, qualified.path.as_str()),
        (ProviderKind::FileSystem, "/tmp")
    );
}

#[test]
fn environment_provider_lists_items() {
    let mut context = FakeContext::new();
    context.env.push(("EDITOR".to_owned(), "vim".to_owned()));
    let mut out = run_in(
        context,
        &registry(),
        "Get-ChildItem",
        vec![("Path", text("Env:"))],
        vec![],
    );
    assert_eq!(names_of(&mut out, "Name"), vec!["EDITOR", "HOME"]);
    assert!(out.programs().is_empty());
}

#[test]
fn environment_provider_names_only() {
    let mut context = FakeContext::new();
    context.env.push(("EDITOR".to_owned(), "vim".to_owned()));
    let out = run_in(
        context,
        &registry(),
        "Get-ChildItem",
        vec![("Path", text("Env:")), ("Name", on())],
        vec![],
    );
    assert_eq!(out.output, vec![Value::from("EDITOR"), Value::from("HOME")]);
}

#[test]
fn get_item_on_the_environment() {
    let mut out = run_in(
        FakeContext::new(),
        &registry(),
        "Get-Item",
        vec![("Path", text("Env:HOME"))],
        vec![],
    );
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "Name"), "HOME");
    assert_eq!(property(&mut out.context, &value, "Value"), "/home/user");
    let missing = run_in(
        FakeContext::new(),
        &registry(),
        "Get-Item",
        vec![("Path", text("Env:NOPE"))],
        vec![],
    );
    assert_eq!(missing.errors[0].error_id, "PathNotFound");
}

#[test]
fn get_item_property_value_on_the_environment() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Get-ItemPropertyValue",
        vec![("Path", text("Env:HOME")), ("Name", text("Value"))],
        vec![],
    );
    assert_eq!(out.output, vec![Value::from("/home/user")]);
}

#[test]
fn test_path_on_the_environment() {
    assert_eq!(
        run_in(
            FakeContext::new(),
            &registry(),
            "Test-Path",
            vec![("Path", text("Env:HOME"))],
            vec![]
        )
        .output,
        vec![Value::Bool(true)]
    );
    assert_eq!(
        run_in(
            FakeContext::new(),
            &registry(),
            "Test-Path",
            vec![("Path", text("Env:NOPE"))],
            vec![]
        )
        .output,
        vec![Value::Bool(false)]
    );
}

#[test]
fn remove_item_on_the_environment() {
    let mut context = FakeContext::new();
    context.env.push(("EDITOR".to_owned(), "vim".to_owned()));
    let out = run_in(
        context,
        &registry(),
        "Remove-Item",
        vec![("Path", text("Env:EDITOR"))],
        vec![],
    );
    no_failure(&out);
    assert_eq!(out.context.env_var("EDITOR"), None);
    assert!(out.programs().is_empty());
}

#[test]
fn new_item_on_the_environment_sets_a_variable() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "New-Item",
        vec![("Path", text("Env:FOO")), ("Value", text("bar"))],
        vec![],
    );
    assert_eq!(out.context.env_var("FOO"), Some("bar".to_owned()));
    assert_eq!(out.output.len(), 1);
}

#[test]
fn clear_item_on_the_environment_empties_the_value() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Clear-Item",
        vec![("Path", text("Env:HOME"))],
        vec![],
    );
    assert_eq!(out.context.env_var("HOME"), Some(String::new()));
}

#[test]
fn clear_item_on_a_file_is_not_supported() {
    let context = FakeContext::new();
    let out = run_in(
        context,
        &registry(),
        "Clear-Item",
        vec![("Path", text("/tmp/a"))],
        vec![],
    );
    assert_eq!(
        failure_of(&out).exception_type,
        "System.NotSupportedException"
    );
}

#[test]
fn variable_provider_lists_and_removes_variables() {
    let mut context = FakeContext::new();
    context.variables.push(VariableInfo {
        name: "x".to_owned(),
        value: Value::Int32(1),
        options: VariableOptions::default(),
    });
    let mut out = run_in(
        context,
        &registry(),
        "Get-Item",
        vec![("Path", text("Variable:x"))],
        vec![],
    );
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "Value"), "1");
    assert_eq!(property(&mut out.context, &value, "Name"), "x");
    let context = out.context;
    let out = run_in(
        context,
        &registry(),
        "Remove-Item",
        vec![("Path", text("Variable:x"))],
        vec![],
    );
    assert!(SessionAccess::variables(&out.context, None).is_empty());
}

#[test]
fn alias_provider_shows_the_definition() {
    let mut context = FakeContext::new();
    context
        .alias_table
        .push(("ll".to_owned(), "Get-ChildItem".to_owned()));
    let mut out = run_in(
        context,
        &registry(),
        "Get-Item",
        vec![("Path", text("Alias:ll"))],
        vec![],
    );
    let value = out.output[0].clone();
    assert_eq!(
        property(&mut out.context, &value, "Definition"),
        "Get-ChildItem"
    );
}

#[test]
fn certificate_provider_is_not_available() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Get-ChildItem",
        vec![("Path", text("Cert:\\CurrentUser"))],
        vec![],
    );
    assert_eq!(failure_of(&out).nurt_code, Some("E_NOT_IMPLEMENTED"));
}

#[test]
fn registry_provider_is_not_available_outside_windows() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Get-ChildItem",
        vec![("Path", text("HKLM:\\SOFTWARE"))],
        vec![],
    );
    assert_eq!(failure_of(&out).nurt_code, Some("E_PLATFORM"));
    assert!(out.programs().is_empty());
}

#[test]
fn get_ps_provider_lists_the_providers_of_the_platform() {
    let mut out = run_in(
        FakeContext::new(),
        &registry(),
        "Get-PSProvider",
        vec![],
        vec![],
    );
    assert_eq!(
        names_of(&mut out, "Name"),
        vec!["Alias", "Environment", "FileSystem", "Function", "Variable"]
    );
    let mut out = run_in(windows(), &registry(), "Get-PSProvider", vec![], vec![]);
    assert_eq!(
        names_of(&mut out, "Name"),
        vec![
            "Alias",
            "Environment",
            "FileSystem",
            "Registry",
            "Function",
            "Variable"
        ]
    );
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Get-PSProvider",
        vec![("PSProvider", text("File*"))],
        vec![],
    );
    assert_eq!(out.output.len(), 1);
}

// ---------------------------------------------------------------- registry

const KEY: &str = "HKCU:\\Software\\Example";

#[test]
fn get_item_property_reads_a_registry_value() {
    let context = windows();
    gw(&context).answer(
        "read",
        vec![json!({"path": "registry:/HKCU/Software/Example", "name": "Mode", "type": "dword", "value": 3})],
    );
    let mut out = run_in(
        context,
        &registry(),
        "Get-ItemProperty",
        vec![("Path", text(KEY)), ("Name", text("Mode"))],
        vec![],
    );
    no_failure(&out);
    assert_eq!(
        out.programs(),
        vec![r#"read "registry:/HKCU/Software/Example/Mode""#]
    );
    let value = out.output[0].clone();
    assert_eq!(note(&value, "Mode"), Some(Value::Int32(3)));
    assert_eq!(
        property(&mut out.context, &value, "PSPath"),
        "Microsoft.PowerShell.Core\\Registry::HKEY_CURRENT_USER\\Software\\Example"
    );
    assert_eq!(property(&mut out.context, &value, "PSChildName"), "Example");
}

#[test]
fn get_item_property_without_names_lists_the_values_of_the_key() {
    let context = windows();
    gw(&context).answer(
        "list",
        vec![
            json!({"name": "Mode", "type": "dword", "value": 3}),
            json!({"name": "Title", "type": "string", "value": "x"}),
            json!({"name": "Sub", "type": "directory"}),
        ],
    );
    let out = run_in(
        context,
        &registry(),
        "Get-ItemProperty",
        vec![("Path", text(KEY))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"list "registry:/HKCU/Software/Example""#]
    );
    assert_eq!(note(&out.output[0], "Mode"), Some(Value::Int32(3)));
    assert_eq!(note(&out.output[0], "Title"), Some(Value::from("x")));
    assert_eq!(note(&out.output[0], "Sub"), None);
}

#[test]
fn get_item_property_of_a_missing_value_is_an_error() {
    let out = run_in(
        windows(),
        &registry(),
        "Get-ItemProperty",
        vec![("Path", text(KEY)), ("Name", text("Nope"))],
        vec![],
    );
    assert_eq!(out.errors.len(), 1);
    assert!(
        out.errors[0]
            .message
            .contains("Property Nope does not exist")
    );
}

#[test]
fn get_item_property_value_returns_the_value_only() {
    let context = windows();
    gw(&context).answer(
        "read",
        vec![json!({"name": "Mode", "type": "dword", "value": 3})],
    );
    let out = run_in(
        context,
        &registry(),
        "Get-ItemPropertyValue",
        vec![("Path", text(KEY)), ("Name", text("Mode"))],
        vec![],
    );
    assert_eq!(out.output, vec![Value::Int32(3)]);
}

#[test]
fn set_item_property_writes_a_registry_value() {
    let out = run_in(
        windows(),
        &registry(),
        "Set-ItemProperty",
        vec![
            ("Path", text(KEY)),
            ("Name", text("Mode")),
            ("Value", Value::Int32(3)),
            ("Type", text("DWord")),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"write "registry:/HKCU/Software/Example/Mode" "3" value_type: dword mode: overwrite"#
        ]
    );
    assert_eq!(
        out.context.asked,
        vec![(
            "Item: HKCU:\\Software\\Example Property: Mode".to_owned(),
            "Set Property".to_owned()
        )]
    );
}

#[test]
fn set_item_property_infers_the_type() {
    let program = |value: Value| -> String {
        run_in(
            windows(),
            &registry(),
            "Set-ItemProperty",
            vec![("Path", text(KEY)), ("Name", text("V")), ("Value", value)],
            vec![],
        )
        .programs()[0]
            .clone()
    };
    assert!(program(Value::Int32(1)).contains("value_type: dword"));
    assert!(program(Value::Int64(1)).contains("value_type: qword"));
    assert!(program(text("a")).contains("value_type: string"));
    let multi = program(texts(&["a", "b"]));
    assert!(multi.contains("value_type: multi_string"));
    assert!(multi.contains(r#""a\nb""#));
}

#[test]
fn set_item_property_what_if_runs_a_preview() {
    let mut context = windows();
    context.whatif = true;
    let out = run_in(
        context,
        &registry(),
        "Set-ItemProperty",
        vec![
            ("Path", text(KEY)),
            ("Name", text("Mode")),
            ("Value", text("x")),
        ],
        vec![],
    );
    assert!(out.calls()[0].preview);
}

#[test]
fn set_item_property_changes_file_attributes() {
    let program = |name: &str, value: Value| -> String {
        run_in(
            FakeContext::new(),
            &registry(),
            "Set-ItemProperty",
            vec![
                ("Path", text("/tmp/a.txt")),
                ("Name", text(name)),
                ("Value", value),
            ],
            vec![],
        )
        .programs()[0]
            .clone()
    };
    assert_eq!(
        program("IsReadOnly", Value::Bool(true)),
        r#"attributes "/tmp/a.txt" readonly: true"#
    );
    assert_eq!(
        program("LastWriteTime", utc_date(2026, 12, 3, 10, 15, 30)),
        r#"attributes "/tmp/a.txt" modified: "2026-12-03T10:15:30Z""#
    );
    assert_eq!(
        program("Attributes", text("ReadOnly, Hidden")),
        r#"attributes "/tmp/a.txt" readonly: true hidden: true"#
    );
}

#[test]
fn set_item_property_rejects_unknown_file_properties() {
    let out = run_in(
        FakeContext::new(),
        &registry(),
        "Set-ItemProperty",
        vec![
            ("Path", text("/tmp/a.txt")),
            ("Name", text("Length")),
            ("Value", Value::Int32(1)),
        ],
        vec![],
    );
    assert_eq!(failure_of(&out).error_id, "SetPropertyNotSupported");
}

#[test]
fn new_item_property_creates_a_value() {
    let out = run_in(
        windows(),
        &registry(),
        "New-ItemProperty",
        vec![
            ("Path", text(KEY)),
            ("Name", text("Mode")),
            ("PropertyType", text("DWord")),
            ("Value", Value::Int32(3)),
        ],
        vec![],
    );
    assert_eq!(
        out.programs()[0],
        r#"write "registry:/HKCU/Software/Example/Mode" "3" value_type: dword mode: create"#
    );
    let out = run_in(
        windows(),
        &registry(),
        "New-ItemProperty",
        vec![
            ("Path", text(KEY)),
            ("Name", text("Mode")),
            ("PropertyType", text("String")),
            ("Value", text("x")),
            ("Force", on()),
        ],
        vec![],
    );
    assert_eq!(
        out.programs()[0],
        r#"write "registry:/HKCU/Software/Example/Mode" "x" value_type: string mode: overwrite"#
    );
}

#[path = "management/registry_process_and_service.rs"]
mod registry_process_and_service;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
