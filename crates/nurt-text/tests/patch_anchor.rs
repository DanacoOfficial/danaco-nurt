// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-text/tests/patch_anchor.rs
// Responsibility:   Anchoring of the hunks of a patch to the ends of the file, as git does it.
// Dependencies:     nurt_text, git (optional)
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Anchoring of the hunks of a patch. A hunk is tied to the start of the file
//! only when its old range starts at line 0 or 1, and to the end of the file
//! only when it has context before the change and none after it; a difference
//! between the context before and after the change anchors nothing. The cases
//! are compared with `git apply --check` when `git` is installed.

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(
    clippy::indexing_slicing,
    reason = "tests index data whose shape they build or check; an index out of range fails the test"
)]
use std::path::Path;
use std::process::{Command, Stdio};

use nurt_text::patch::{Patch, apply_hunks};

/// Applies the first file of `patch` to `text` without fuzz.
fn nurt_applies(text: &str, patch: &str) -> bool {
    let parsed = Patch::parse(patch).unwrap();
    apply_hunks(text, &parsed.files[0].hunks, 0).is_ok()
}

/// Whether `git apply --check` takes the patch, `None` without `git`.
fn git_accepts(dir: &Path, text: &str, patch: &str) -> Option<bool> {
    std::fs::write(dir.join("a.txt"), text).unwrap();
    std::fs::write(dir.join("x.diff"), patch).unwrap();
    let status = Command::new("git")
        .args(["apply", "--check", "-p1", "x.diff"])
        .current_dir(dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()?;
    Some(status.success())
}

fn file(lines: &[&str]) -> String {
    lines.iter().map(|line| format!("{line}\n")).collect()
}

fn patch(header: &str, body: &[&str]) -> String {
    format!("--- a/a.txt\n+++ b/a.txt\n{header}\n{}", file(body))
}

/// The cases: the text, the patch and whether git (and so Nurt) accepts it.
fn cases() -> Vec<(String, String, bool)> {
    let eight = file(&["a", "b", "c", "d", "e", "f", "g", "h"]);
    vec![
        // 3 lines of context above the change and 1 below, in the middle.
        (
            eight.clone(),
            patch("@@ -2,5 +2,5 @@", &[" b", " c", " d", "-e", "+E", " f"]),
            true,
        ),
        // 1 line above and 3 below, in the middle.
        (
            eight.clone(),
            patch("@@ -3,5 +3,5 @@", &[" c", "-d", "+D", " e", " f", " g"]),
            true,
        ),
        // A change at the end of the file with context only above it.
        (
            eight.clone(),
            patch("@@ -5,4 +5,4 @@", &[" e", " f", " g", "-h", "+H"]),
            true,
        ),
        // The same hunk placed where the file does not end: refused.
        (
            file(&["a", "b", "c", "d", "e", "f", "g", "h", "i"]),
            patch("@@ -5,4 +5,4 @@", &[" e", " f", " g", "-h", "+H"]),
            false,
        ),
        // A change at the start of the file with context only below it.
        (
            eight.clone(),
            patch("@@ -1,4 +1,4 @@", &["-a", "+A", " b", " c", " d"]),
            true,
        ),
        // Empty lines in the context, more of it above than below.
        (
            file(&["d", "", "", "e", "f", "g", "h"]),
            patch("@@ -1,5 +1,5 @@", &[" d", " ", " ", "-e", "+E", " f"]),
            true,
        ),
    ]
}

#[test]
fn unequal_context_does_not_anchor_a_hunk_in_the_middle_of_the_file() {
    let eight = file(&["a", "b", "c", "d", "e", "f", "g", "h"]);
    let three_and_one = patch("@@ -2,5 +2,5 @@", &[" b", " c", " d", "-e", "+E", " f"]);
    assert!(nurt_applies(&eight, &three_and_one));
    let one_and_three = patch("@@ -3,5 +3,5 @@", &[" c", "-d", "+D", " e", " f", " g"]);
    assert!(nurt_applies(&eight, &one_and_three));
}

#[test]
fn a_hunk_without_context_after_the_change_is_tied_to_the_end_of_the_file() {
    let (eight, at_the_end) = (
        file(&["a", "b", "c", "d", "e", "f", "g", "h"]),
        patch("@@ -5,4 +5,4 @@", &[" e", " f", " g", "-h", "+H"]),
    );
    assert!(nurt_applies(&eight, &at_the_end));
    let longer = file(&["a", "b", "c", "d", "e", "f", "g", "h", "i"]);
    assert!(!nurt_applies(&longer, &at_the_end));
}

#[test]
fn a_hunk_that_starts_at_line_one_is_tied_to_the_start_of_the_file() {
    let at_the_start = patch("@@ -1,4 +1,4 @@", &["-a", "+A", " b", " c", " d"]);
    assert!(nurt_applies(
        &file(&["a", "b", "c", "d", "e"]),
        &at_the_start
    ));
    assert!(!nurt_applies(
        &file(&["x", "a", "b", "c", "d", "e"]),
        &at_the_start
    ));
}

#[test]
fn nurt_agrees_with_git_apply_on_the_cases() {
    let dir = tempfile::tempdir().unwrap();
    for (index, (text, patch, expected)) in cases().into_iter().enumerate() {
        assert_eq!(nurt_applies(&text, &patch), expected, "case {index}");
        if let Some(git) = git_accepts(dir.path(), &text, &patch) {
            assert_eq!(
                git, expected,
                "git disagrees with the expectation of case {index}"
            );
        }
    }
}
