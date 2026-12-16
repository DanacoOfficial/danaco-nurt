// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-report/tests/headline_unsafe_entries.rs
// Responsibility:   The first line of an extraction that skipped the members whose path leaves the target directory.
// Dependencies:     nurt_contracts, nurt_report
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-14
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The first line of the result of an extraction names the members that it
//! skipped because their path leaves the target directory.

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::envelope::{OutputFormat, Verbosity};
use nurt_contracts::report::{Notable, NotableEntry, Report, ReportStatus};
use nurt_report::{RenderOptions, render};

fn first_line(report: &Report) -> String {
    let options = RenderOptions {
        verbosity: Verbosity::Normal,
        format: OutputFormat::Text,
        ..RenderOptions::default()
    };
    render(report, &options).lines().next().unwrap().to_owned()
}

fn escape(detail: &str) -> NotableEntry {
    NotableEntry {
        path: Some("archive:/a/b.zip!/../evil.txt".to_owned()),
        detail: Some(detail.to_owned()),
        ..NotableEntry::new(Notable::ArchivePathEscape)
    }
}

#[test]
fn a_skipped_member_is_named_in_the_first_line() {
    let mut report = Report::new(ReportStatus::Ok, "archive.extract");
    report.notable = vec![escape("parent_component")];
    let line = first_line(&report);
    assert!(line.contains("skipped 1 unsafe entry"), "{line}");
    assert!(line.contains("archive_path_escape"), "{line}");

    report.notable = vec![escape("parent_component"), escape("absolute_path")];
    let line = first_line(&report);
    assert!(line.contains("skipped 2 unsafe entries"), "{line}");
}

#[test]
fn a_member_extracted_with_allow_outside_is_not_called_skipped() {
    let mut report = Report::new(ReportStatus::Ok, "archive.extract");
    report.notable = vec![escape("parent_component, extracted with allow_outside")];
    let line = first_line(&report);
    assert!(!line.contains("skipped"), "{line}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
