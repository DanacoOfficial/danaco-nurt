// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-sys/src/defender/stage_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (stage_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use nurt_contracts::stage::ArgValue;

fn args(command: &str, values: &[(&str, Value)]) -> BoundArgs {
    values
        .iter()
        .fold(BoundArgs::new(command), |args, (name, value)| {
            args.with(*name, ArgValue::Value(value.clone()), false)
        })
}

fn word(text: &str) -> Value {
    Value::Text(text.to_owned())
}

#[test]
fn an_exclusion_reads_the_kind_the_action_and_the_value() {
    let given = args(
        EXCLUSION,
        &[
            ("value", word("C:/build")),
            ("kind", word("path")),
            ("action", word("remove")),
        ],
    );
    let request = exclusion_request(&given).unwrap();
    assert_eq!(request.value, "C:\\build");
    assert!(!request.add);
}

#[test]
fn a_scan_is_quick_by_default_and_checks_its_path() {
    let (kind, path) = scan_request(&args(SCAN, &[])).unwrap();
    assert_eq!((kind, path), (ScanKind::Quick, None));
    assert!(check_command(SCAN, &args(SCAN, &[("kind", word("custom"))])).is_err());
}

#[test]
fn the_source_of_an_update_is_a_known_word() {
    assert_eq!(
        update_source(&args(UPDATE, &[("source", word("mmpc"))])).unwrap(),
        Some(3)
    );
    assert!(update_source(&args(UPDATE, &[("source", word("web"))])).is_err());
}

#[test]
fn there_are_four_stages() {
    assert_eq!(stages().len(), 4);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
