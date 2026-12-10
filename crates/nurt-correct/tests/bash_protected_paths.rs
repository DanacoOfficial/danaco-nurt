// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/bash_protected_paths.rs
// Responsibility:   Refusal of the shell commands that remove or move a protected path.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Refusal of the shell commands that remove or move a protected path: the
//! correction ends with `E_INVALID_VALUE`, without a translation, a `fix` or a
//! next step. The commands are only translated here, never run.

// Test failures report through panics.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::error::{Error, ErrorCode};
use nurt_correct::bash::{TranslateContext, Translation, translate_with};

fn live(input: &str) -> Result<Translation, Error> {
    translate_with(input, &TranslateContext::default())
        .unwrap_or_else(|| panic!("not a bash habit: {input}"))
}

#[test]
fn the_removal_of_the_system_is_refused_without_a_translation() {
    for (line, problem) in [
        ("rm -rf /", "root"),
        ("rm -rf /*", "root"),
        ("rm -rf ~", "home"),
        ("rm -rf ~/", "home"),
        ("rm -rf $HOME", "home"),
        ("rm -rf ${HOME}", "home"),
        ("rm -rf /etc", "system_path"),
        ("rm -rf /usr/lib", "system_path"),
        ("sudo rm -rf /", "root"),
        ("sudo rm -rf /etc", "system_path"),
        ("doas rm -rf /*", "root"),
        ("rm -r -f -- /", "root"),
        ("mv -f /etc /tmp/etc", "system_path"),
    ] {
        let error = live(line)
            .err()
            .unwrap_or_else(|| panic!("{line}: translated"));
        assert_eq!(error.code(), ErrorCode::InvalidValue, "{line}: {error:?}");
        assert_eq!(error.problem.as_deref(), Some(problem), "{line}");
        assert!(error.fix.is_empty(), "{line}: {:?}", error.fix);
        assert!(
            error.next_steps.is_empty(),
            "{line}: {:?}",
            error.next_steps
        );
        assert!(
            !error.message.contains("privilege: elevated"),
            "{line}: {}",
            error.message
        );
    }
}

#[test]
fn a_path_below_a_system_directory_is_still_translated() {
    for (line, expected) in [
        ("rm -rf /etc/app.d", "remove \"/etc/app.d\""),
        ("rm -f /etc/app.conf", "remove \"/etc/app.conf\""),
    ] {
        let translation = live(line).unwrap_or_else(|error| panic!("{line}: {error:?}"));
        assert_eq!(translation.text(), expected, "{line}");
    }
}
