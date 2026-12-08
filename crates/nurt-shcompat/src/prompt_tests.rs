// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-shcompat/src/prompt_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (prompt_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::{expand, moment, strftime};
use crate::dialect::Dialect;
use crate::state::State;

#[test]
fn converts_epoch_seconds_to_a_date() {
    let at = moment(0);
    assert_eq!((at.year, at.month, at.day, at.weekday), (1970, 1, 1, 4));
    let at = moment(1_000_000_000);
    assert_eq!(
        (at.year, at.month, at.day, at.hour, at.minute),
        (2001, 9, 9, 1, 46)
    );
    let at = moment(951_782_400);
    assert_eq!(
        (at.year, at.month, at.day, at.day_of_year),
        (2000, 2, 29, 60)
    );
}

#[test]
fn formats_time_specifications() {
    let at = moment(1_000_000_000);
    assert_eq!(strftime("%Y-%m-%d %H:%M:%S", &at), "2001-09-09 01:46:40");
    assert_eq!(strftime("%a %b %e %p %j %%", &at), "Sun Sep  9 AM 252 %");
    assert_eq!(strftime("%F %T %Z", &at), "2001-09-09 01:46:40 UTC");
}

#[test]
fn expands_prompt_escapes() {
    let mut state = State::new(Dialect::Bash, "bash");
    state
        .vars
        .set_scalar("PWD", "/home/user/work".to_owned())
        .unwrap();
    state
        .vars
        .set_scalar("HOME", "/home/user".to_owned())
        .unwrap();
    state
        .vars
        .set_scalar("HOSTNAME", "box.example.com".to_owned())
        .unwrap();
    state.job_count = 2;
    assert_eq!(
        expand(&state, "\\w \\W \\h \\H \\j \\\\ \\101 \\[x\\]"),
        "~/work work box box.example.com 2 \\ A x"
    );
    assert_eq!(expand(&state, "\\s \\v \\q"), "bash 5.3 \\q");
    assert_eq!(expand(&state, "\\D{%Y}").len(), 4);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
