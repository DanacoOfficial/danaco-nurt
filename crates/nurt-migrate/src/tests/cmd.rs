// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-migrate/src/tests/cmd.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (cmd).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_syntax::print::print;

use super::*;

/// Program text of the translation of a statement and its rule identifiers, or
/// the code of the error.
fn translated(statement: &str) -> Result<(String, Vec<String>), ErrorCode> {
    let translation = translate(statement).map_err(|error| error.code())?;
    let rules = translation
        .rules
        .iter()
        .map(|correction| correction.rule.clone())
        .collect();
    Ok((
        print(&translation.tree, Variant::A).trim_end().to_owned(),
        rules,
    ))
}

#[test]
fn translates_echo_and_state_commands() {
    let none = |rule: &str| Ok((String::new(), vec![rule.to_owned()]));
    assert_eq!(translated("@echo off"), none("C02"));
    assert_eq!(translated("setlocal"), none("C02"));
    assert_eq!(translated("cls"), none("C03"));
    assert_eq!(
        translated("echo Build \"finished\"\\"),
        Ok((
            "evaluate r#\"Build \"finished\"\\\"#".to_owned(),
            vec!["C01".to_owned()]
        ))
    );
    assert_eq!(
        translated("echo."),
        Ok(("evaluate \"\"".to_owned(), vec!["C01".to_owned()]))
    );
    for statement in ["echo %PATH%", "echo", "frobnicate x"] {
        assert_eq!(translated(statement), Err(ErrorCode::Uncorrectable));
    }
    let assumptions = translate("cls")
        .ok()
        .map(|translation| translation.assumptions);
    assert_eq!(assumptions.map(|list| list.len()), Some(1));
}

#[test]
fn translates_directory_commands() {
    let ok = |program: &str, rule: &str| Ok((program.to_owned(), vec![rule.to_owned()]));
    assert_eq!(
        translated("mkdir D:\\data\\out \"D:\\data\\tmp dir\""),
        ok(
            "create \"D:/data/out\" \"D:/data/tmp dir\" type: directory",
            "C04"
        )
    );
    assert_eq!(
        translated("RD/S/Q D:\\data\\build"),
        ok("remove \"D:/data/build\" on_missing: error", "C05")
    );
    let assumptions = translate("rmdir D:\\data\\old")
        .ok()
        .map(|translation| translation.assumptions.len());
    assert_eq!(assumptions, Some(1));
    assert_eq!(translated("md out"), Err(ErrorCode::PathRelative));
    assert_eq!(translated("md %TEMP%\\x"), Err(ErrorCode::Uncorrectable));
    assert_eq!(translated("rd /x D:\\data"), Err(ErrorCode::Uncorrectable));
    assert_eq!(translated("mkdir"), Err(ErrorCode::Uncorrectable));
}
