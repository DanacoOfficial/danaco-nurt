// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-syntax::tests::parse_index
// Responsibility:   Tests of the index of a list written right after a value.
// Dependencies:     nurt-syntax, nurt-contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `@xs[0]` is the call `at(@xs, 0)`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]

use nurt_syntax::parse::{ParseOptions, Variant, parse};
use nurt_syntax::print;

fn printed(text: &str) -> String {
    let document = parse(text, Variant::A, &ParseOptions::default())
        .unwrap_or_else(|error| panic!("{text}\n{error:?}"));
    print::print(&document, Variant::A).trim_end().to_owned()
}

#[test]
fn an_index_after_a_reference_is_a_call_of_at() {
    assert_eq!(
        printed("let xs = [1, 2]\nlet first = @xs[0]"),
        "let xs = evaluate [1, 2]\nlet first = evaluate at(@xs, 0)"
    );
}

#[test]
fn indexes_chain_with_fields() {
    assert_eq!(
        printed("let m = {a: [1, 2]}\nlet v = @m.a[-1]"),
        "let m = evaluate {a: [1, 2]}\nlet v = evaluate at(@m.a, -1)"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
