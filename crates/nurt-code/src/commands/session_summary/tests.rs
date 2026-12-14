// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-code::commands::session_summary::tests
// Responsibility:   Tests of the module session_summary.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::stage::ArgValue;

use super::*;

/// Builds the bound arguments for the tests.
fn args(given: &[(&str, Value)]) -> BoundArgs {
    let mut args = BoundArgs::new(COMMAND);
    for name in ["since", "path", "glob", "agent", "format"] {
        args.insert(name, ArgValue::Absent, true);
    }
    for (name, value) in given {
        args.insert(*name, ArgValue::Value(value.clone()), false);
    }
    args
}

/// Covers the case: reads the arguments and defaults to markdown.
#[test]
fn reads_the_arguments_and_defaults_to_markdown() {
    let none = parse(&args(&[])).unwrap();
    assert_eq!(none.form, Form::Markdown);
    assert_eq!(
        (none.since, none.path, none.glob, none.agent),
        (None, None, None, None)
    );
    let given = parse(&args(&[
        ("since", Value::Text("task".to_owned())),
        ("glob", Value::Glob("*.rs".to_owned())),
        ("agent", Value::Text("agent-a".to_owned())),
        ("format", Value::Enum("json".to_owned())),
        ("path", Value::Path("/home/user/app".to_owned())),
    ]))
    .unwrap();
    assert_eq!(given.since, Some(Since::Mark("task".to_owned())));
    assert_eq!(given.glob.as_deref(), Some("*.rs"));
    assert_eq!(given.agent.as_deref(), Some("agent-a"));
    assert_eq!(given.form, Form::Json);
    assert_eq!(given.path.as_deref(), Some("/home/user/app"));
    let number = parse(&args(&[("since", Value::Int(4))])).unwrap();
    assert_eq!(number.since, Some(Since::Op(OpId(4))));
}

/// Covers the case: rejects values that are not valid.
#[test]
fn rejects_values_that_are_not_valid() {
    for (name, value) in [
        ("since", Value::Int(-1)),
        ("since", Value::Text(" ".to_owned())),
        ("format", Value::Enum("html".to_owned())),
    ] {
        let error = parse(&args(&[(name, value)])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue, "{name}");
    }
    let wrong = parse(&args(&[("since", Value::Bool(true))])).unwrap_err();
    assert_eq!(wrong.code(), ErrorCode::Type);
    assert_eq!(matcher("[").unwrap_err().code(), ErrorCode::InvalidValue);
}

/// Covers the case: describes a source stage without input.
#[test]
fn describes_a_source_stage_without_input() {
    let descriptor = SessionSummary::new().descriptor();
    assert_eq!(descriptor.command, COMMAND);
    assert!(descriptor.source);
    assert!(SessionSummary::new().as_read().is_some());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
