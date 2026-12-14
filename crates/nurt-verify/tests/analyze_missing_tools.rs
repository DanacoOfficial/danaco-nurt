// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-verify/tests/analyze_missing_tools.rs
// Responsibility:   A project whose tools are not installed never gets a pass or an empty result from `analyze.check` and `analyze.format`; tools in toolchain directories are found; the time of an analysis covers the whole run.
// Dependencies:     analyze_support, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A project whose tools are not installed never gets a pass or an empty
//! result from `analyze.check` and `analyze.format`; tools in toolchain
//! directories are found; the time of an analysis covers the whole run.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a failed precondition of a test is reported by a panic"
)]

mod analyze_support;

use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::error::{ErrorCode, Result};
use nurt_contracts::services::{FileListService, WalkIter, WalkSpec};
use nurt_contracts::value::Value;

use analyze_support::{DiskFiles, Workspace, apply, args, field, fixture_path, plan};

/// Time that the listing of the files takes before the first tool starts.
const LISTING_DELAY: Duration = Duration::from_millis(500);

/// Listing of the files of a large project: it takes a while.
struct SlowFiles;

impl FileListService for SlowFiles {
    fn walk<'a>(&'a self, spec: &WalkSpec) -> Result<WalkIter<'a>> {
        std::thread::sleep(LISTING_DELAY);
        static DISK: DiskFiles = DiskFiles;
        DISK.walk(spec)
    }
}

/// Source file that the imitated `gofmt` lists, because of the trailing space.
const UNFORMATTED: &str = "package main  \n";

/// Delay of the imitated `go vet` after its only line, in milliseconds.
const VET_DELAY_MS: i64 = 400;

fn go_project() -> Workspace {
    let workspace = Workspace::new();
    workspace
        .file("go.mod", "module example.com/p\n")
        .file("main.go", UNFORMATTED);
    workspace
}

#[test]
fn check_of_a_go_project_without_any_go_tool_is_an_error_and_not_a_pass() {
    let workspace = go_project();
    let error = apply(
        &workspace.context(),
        "analyze.check",
        &args("analyze.check", &[]),
    )
    .err()
    .unwrap();
    assert_eq!(error.code(), ErrorCode::ExternalMissing);
    assert_eq!(error.data().message, "no tool found for go");
    let problem = error.data().problem.as_deref().unwrap();
    assert!(problem.contains("go vet"), "{problem}");
    assert!(problem.contains("gofmt"), "{problem}");
    assert_eq!(error.data().fix, ["analyze.tools"]);
}

#[test]
fn check_with_one_go_tool_missing_is_incomplete_and_not_an_error() {
    let workspace = go_project();
    workspace.install("gofmt");
    let (output, _) = apply(
        &workspace.context(),
        "analyze.check",
        &args("analyze.check", &[]),
    )
    .unwrap();
    let header = output.header.unwrap();
    assert_eq!(field(&header, "status"), Some("incomplete"));
    assert_eq!(header.get("passed"), Some(&Value::Bool(false)));
}

#[test]
fn format_of_a_go_project_without_gofmt_is_an_error_and_not_nothing_matched() {
    let workspace = go_project();
    let ctx = workspace.context();
    let error = plan(&ctx, "analyze.format", &args("analyze.format", &[]))
        .err()
        .unwrap();
    assert_eq!(error.code(), ErrorCode::ExternalMissing);
    assert_eq!(error.data().message, "no tool found for go");
    assert_eq!(workspace.read("main.go"), UNFORMATTED);
}

#[test]
fn a_tool_in_the_bin_of_goroot_is_found_when_it_is_not_on_the_search_path() {
    let workspace = go_project();
    let goroot = tempfile::tempdir().unwrap();
    let bin = goroot.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    std::fs::copy(
        fixture_path(),
        bin.join(format!("gofmt{}", std::env::consts::EXE_SUFFIX)),
    )
    .unwrap();
    let ctx = workspace.context_with_vars(&[("GOROOT", goroot.path().as_os_str())]);
    let planned = plan(&ctx, "analyze.format", &args("analyze.format", &[])).unwrap();
    assert_eq!(planned.changes.len(), 1);
    let without = workspace.context();
    assert!(plan(&without, "analyze.format", &args("analyze.format", &[])).is_err());
}

#[test]
fn the_time_of_an_analysis_covers_the_listing_of_the_files() {
    let workspace = go_project();
    workspace.install("gofmt").install("go");
    let ctx = workspace.listed_by(Arc::new(SlowFiles));
    let (output, _) = apply(&ctx, "analyze.check", &args("analyze.check", &[])).unwrap();
    let header = output.header.unwrap();
    let Some(Value::Duration(duration)) = header.get("duration") else {
        panic!("the analysis has no duration");
    };
    assert!(
        duration.as_millis() >= num_traits::AsPrimitive::<i64>::as_(LISTING_DELAY.as_millis()),
        "the analysis took {} ms, the listing alone took {} ms",
        duration.as_millis(),
        LISTING_DELAY.as_millis()
    );
}

#[test]
fn the_time_of_an_analysis_covers_the_run_of_its_tools() {
    let workspace = go_project();
    workspace
        .file("go.vet.report", "main.go:1:1: suspicious\n")
        .file("go.vet.delay", &VET_DELAY_MS.to_string())
        .install("gofmt")
        .install("go");
    let (output, _) = apply(
        &workspace.context(),
        "analyze.check",
        &args("analyze.check", &[]),
    )
    .unwrap();
    let header = output.header.unwrap();
    let Some(Value::Duration(duration)) = header.get("duration") else {
        panic!("the analysis has no duration");
    };
    assert!(
        duration.as_millis() >= VET_DELAY_MS,
        "the analysis took {} ms, a tool alone took {VET_DELAY_MS} ms",
        duration.as_millis()
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
