// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-migrate/src/tests/cmd.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (cmd).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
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

#[test]
fn translates_file_commands() {
    let ok = |program: &str, rule: &str| Ok((program.to_owned(), vec![rule.to_owned()]));
    assert_eq!(
        translated("copy /y D:\\a\\f.txt D:\\b\\g.txt"),
        ok(
            "copy \"D:/a/f.txt\" to: \"D:/b/g.txt\" preserve: false",
            "C06"
        )
    );
    assert_eq!(
        translated("copy D:\\a\\f.txt D:\\b\\"),
        ok("copy \"D:/a/f.txt\" into: \"D:/b\" preserve: false", "C06")
    );
    assert_eq!(
        translated("move /y D:\\old D:\\new"),
        ok("move \"D:/old\" to: \"D:/new\"", "C07")
    );
    assert_eq!(
        translated("del /q D:\\logs\\a.log D:\\logs\\b.log"),
        ok("remove \"D:/logs/a.log\" \"D:/logs/b.log\"", "C08")
    );
    assert_eq!(
        translated("erase D:\\tmp\\*.tmp"),
        ok(
            "find \"D:/tmp\" glob: \"*.tmp\" depth: 1 hidden: false\n|> remove",
            "C08"
        )
    );
    assert_eq!(
        translated("ren D:\\a\\old.txt new.txt"),
        ok("move \"D:/a/old.txt\" to: \"D:/a/new.txt\"", "C09")
    );
    assert_eq!(
        translated("type D:\\a\\f.txt"),
        ok("read \"D:/a/f.txt\"", "C10")
    );
    let replaced = translate("copy D:\\a\\f.txt D:\\b\\g.txt")
        .ok()
        .map(|translation| translation.assumptions.len());
    assert_eq!(replaced, Some(1));
    for statement in [
        "copy D:\\a+D:\\b D:\\c",
        "copy /z D:\\a D:\\b",
        "ren D:\\a\\x.txt D:\\b\\y.txt",
        "del D:\\tmp\\",
        "del D:\\*\\a.txt",
    ] {
        assert_eq!(translated(statement), Err(ErrorCode::Uncorrectable));
    }
    assert_eq!(translated("copy a b"), Err(ErrorCode::PathRelative));
}

#[test]
fn translates_listings_and_names_the_reason_of_a_command_without_rule() {
    let ok = |program: &str| Ok((program.to_owned(), vec!["C12".to_owned()]));
    assert_eq!(translated("dir D:\\data"), ok("list \"D:/data\""));
    assert_eq!(
        translated("dir D:\\data\\*.log"),
        ok("find \"D:/data\" glob: \"*.log\" depth: 1 hidden: false")
    );
    assert_eq!(translated("dir /b D:\\data"), Err(ErrorCode::Uncorrectable));
    assert_eq!(translated("dir"), Err(ErrorCode::Uncorrectable));
    let problem = |statement: &str| {
        translate(statement)
            .err()
            .and_then(|error| error.data().problem.clone())
    };
    assert_eq!(
        problem("set NAME=value"),
        Some("`set`: the variables of a batch file have no translation rule".to_owned())
    );
    assert_eq!(
        problem("frobnicate"),
        Some("`frobnicate` is not a command of the cmd habit table".to_owned())
    );
}

#[test]
fn translates_operators_and_redirections() {
    let ok = |program: &str, rules: &[&str]| {
        Ok((
            program.to_owned(),
            rules.iter().map(|rule| (*rule).to_owned()).collect(),
        ))
    };
    assert_eq!(
        translated("mkdir D:\\a && copy /y D:\\x.txt D:\\a\\"),
        ok(
            "create \"D:/a\" type: directory\ncopy \"D:/x.txt\" into: \"D:/a\" preserve: false",
            &["C04", "C06"]
        )
    );
    assert_eq!(
        translated("echo a & echo b"),
        // cmd prints the blank that precedes the operator, as the program does.
        ok("evaluate \"a \"\nevaluate \"b\"", &["C01", "C01"])
    );
    assert_eq!(
        translated("echo hello > D:\\out.txt"),
        ok(
            "write \"D:/out.txt\" \"hello \\n\" mode: overwrite",
            &["C11"]
        )
    );
    assert_eq!(
        translated("echo x>>D:\\log.txt"),
        ok("write \"D:/log.txt\" \"x\\n\" mode: append", &["C11"])
    );
    assert_eq!(
        translated("del D:\\a.tmp >nul 2>&1"),
        ok("remove \"D:/a.tmp\"", &["C08"])
    );
    let notes = |statement: &str| {
        translate(statement)
            .ok()
            .map(|translation| translation.assumptions.len())
    };
    assert_eq!(notes("echo a & echo b"), Some(1));
    assert_eq!(notes("echo a && echo b"), Some(0));
    assert_eq!(notes("echo x > D:\\f"), Some(1));
    for statement in [
        "rd D:\\a || echo x",
        "type D:\\f | find \"x\"",
        "copy D:\\a D:\\b > D:\\log",
    ] {
        assert_eq!(translated(statement), Err(ErrorCode::Uncorrectable));
    }
    assert_eq!(translated("echo x > out.txt"), Err(ErrorCode::PathRelative));
}
