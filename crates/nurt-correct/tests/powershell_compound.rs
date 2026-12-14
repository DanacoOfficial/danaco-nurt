// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::tests::powershell_compound
// Responsibility:   Tests of the compound assignments, -like, -notlike and the unary -split of PowerShell.
// Dependencies:     nurt-correct, nurt-contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the PowerShell forms `$x += v` (and `-=`, `*=`, `/=`, `%=`),
//! `-like`, `-notlike` and `-split` written before its operand.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]

use nurt_correct::powershell::{Mode, TranslateContext, translate_with};

fn script() -> TranslateContext<'static> {
    TranslateContext {
        mode: Mode::Script,
        ..TranslateContext::default()
    }
}

fn text(input: &str) -> String {
    translate_with(input, &script())
        .unwrap_or_else(|| panic!("{input}: not a PowerShell habit"))
        .unwrap_or_else(|error| panic!("{input}: {error:?}"))
        .text()
}

#[test]
fn compound_assignments_become_a_let_of_the_operation() {
    assert_eq!(
        text("$i = 1\n$i += 2"),
        "let i = evaluate 1\nlet i = evaluate @i + 2"
    );
    assert_eq!(
        text("$i = 9\n$i -= 4"),
        "let i = evaluate 9\nlet i = evaluate @i - 4"
    );
    assert_eq!(
        text("$i = 3\n$i *= 5"),
        "let i = evaluate 3\nlet i = evaluate @i * 5"
    );
    assert_eq!(
        text("$i = 8\n$i /= 2"),
        "let i = evaluate 8\nlet i = evaluate @i / 2"
    );
    assert_eq!(
        text("$i = 7\n$i %= 3"),
        "let i = evaluate 7\nlet i = evaluate mod(@i, 3)"
    );
}

#[test]
fn the_right_side_of_a_compound_assignment_is_evaluated_first() {
    assert_eq!(
        text("$i = 2\n$i *= 1 + 3"),
        "let i = evaluate 2\nlet i = evaluate @i * (1 + 3)"
    );
}

#[test]
fn like_becomes_an_anchored_match_without_regard_to_case() {
    assert_eq!(
        text("$n = 'report.txt'\n$b = $n -like '*.txt'"),
        "let n = evaluate \"report.txt\"\nlet b = evaluate @n ~ /^.*\\.txt$/i"
    );
    assert_eq!(
        text("$n = 'a1'\n$b = $n -notlike 'a?'"),
        "let n = evaluate \"a1\"\nlet b = evaluate @n !~ /^a.$/i"
    );
}

#[test]
fn unary_split_splits_at_runs_of_white_space() {
    assert_eq!(
        text("$t = ' a  b '\n$w = -split $t"),
        "let t = evaluate \" a  b \"\nlet w = evaluate split(trim(@t), /\\s+/)"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
