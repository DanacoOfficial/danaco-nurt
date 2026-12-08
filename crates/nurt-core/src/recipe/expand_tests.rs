// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/src/recipe/expand_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (expand_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::bound::{BoundMapEntry, BoundPipeline, BoundProgram, Phase};
use nurt_contracts::kinds::EffectKind;

use super::*;

fn stage(name: &str, args: Vec<BoundArg>) -> BoundStage {
    BoundStage {
        name: name.to_owned(),
        effect: EffectKind::Read,
        phase: Phase::Source,
        waits: false,
        args,
        span: None,
    }
}

fn run_stage(name: &str) -> BoundStage {
    stage(
        COMMAND,
        vec![
            BoundArg::given(
                "action",
                BoundExpr::Enum {
                    v: "run".to_owned(),
                },
            ),
            BoundArg::given("name", BoundExpr::Text { v: name.to_owned() }),
        ],
    )
}

fn document(statements: Vec<BoundStatement>) -> BoundDocument {
    BoundDocument::new("rev", "rev", BoundProgram { statements })
}

fn pipeline(head: BoundStage, stages: Vec<BoundStage>) -> BoundStatement {
    BoundStatement::Pipeline(BoundPipeline {
        head: BoundHead::Stage(head),
        stages,
        span: None,
    })
}

#[test]
fn a_program_without_a_recipe_run_has_no_calls() {
    let bound = document(vec![pipeline(stage("find", Vec::new()), Vec::new())]);
    assert_eq!(find_calls(&bound).unwrap(), Calls::None);
    let listing = stage(
        COMMAND,
        vec![BoundArg::given(
            "action",
            BoundExpr::Enum {
                v: "list".to_owned(),
            },
        )],
    );
    assert_eq!(
        find_calls(&document(vec![pipeline(listing, Vec::new())])).unwrap(),
        Calls::None
    );
}

#[test]
fn the_whole_program_is_a_call_with_its_values() {
    let mut head = run_stage("clean");
    head.args.push(BoundArg::given(
        "with",
        BoundExpr::Map {
            entries: vec![
                BoundMapEntry {
                    k: "days".to_owned(),
                    v: BoundExpr::Int { v: 7 },
                },
                BoundMapEntry {
                    k: "limit".to_owned(),
                    v: BoundExpr::Size { v: 10_000_000 },
                },
                BoundMapEntry {
                    k: "wait".to_owned(),
                    v: BoundExpr::Dur { v: 600_000 },
                },
            ],
        },
    ));
    head.args.push(BoundArg::given(
        "scope",
        BoundExpr::Enum {
            v: "account".to_owned(),
        },
    ));
    let calls = find_calls(&document(vec![pipeline(head, Vec::new())])).unwrap();
    let Calls::Whole(call) = calls else {
        panic!("a call is expected");
    };
    assert_eq!(call.name, "clean");
    assert_eq!(call.scope, Some(Scope::Account));
    let with = call.with.unwrap();
    assert_eq!(with["days"], serde_json::json!(7));
    assert_eq!(with["limit"], serde_json::json!("10000000b"));
    assert_eq!(with["wait"], serde_json::json!("600000ms"));
}

#[test]
fn a_call_inside_a_larger_program_is_misplaced() {
    let after = document(vec![pipeline(
        run_stage("a"),
        vec![stage("count", Vec::new())],
    )]);
    assert_eq!(find_calls(&after).unwrap(), Calls::Misplaced);
    let two = document(vec![
        pipeline(run_stage("a"), Vec::new()),
        pipeline(stage("find", Vec::new()), Vec::new()),
    ]);
    assert_eq!(find_calls(&two).unwrap(), Calls::Misplaced);
    let later = document(vec![pipeline(
        stage("find", Vec::new()),
        vec![run_stage("a")],
    )]);
    assert_eq!(find_calls(&later).unwrap(), Calls::Misplaced);
}

#[test]
fn a_value_of_with_must_be_a_literal() {
    let error = json_of(
        "x",
        &BoundExpr::Field {
            name: "size".to_owned(),
            of: None,
        },
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Type);
    assert_eq!(json_of("x", &BoundExpr::Null).unwrap(), Json::Null);
    assert_eq!(
        json_of(
            "x",
            &BoundExpr::List {
                items: vec![
                    BoundExpr::Bool { v: true },
                    BoundExpr::Text { v: "a".to_owned() }
                ],
            }
        )
        .unwrap(),
        serde_json::json!([true, "a"])
    );
}

#[test]
fn the_header_names_the_recipes_that_ran() {
    let used = |name: &str, scope: Scope| Used {
        name: name.to_owned(),
        scope,
        file: PathBuf::from("/home/user/recipes.toml"),
    };
    assert_eq!(header(&[]), None);
    assert_eq!(
        header(&[used("a", Scope::Project)]).unwrap(),
        "recipe a (project)"
    );
    assert_eq!(
        header(&[used("a", Scope::Project), used("b", Scope::Account)]).unwrap(),
        "recipe a (project) > b (account)"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
