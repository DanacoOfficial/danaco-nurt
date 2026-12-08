// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-exec/src/eval_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (eval_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::ast::BinOp;
use nurt_contracts::bound::{BoundArg, BoundHead, BoundMapEntry, BoundPipeline, BoundRef, Phase};
use nurt_contracts::error::ErrorCode;
use nurt_contracts::kinds::EffectKind;
use nurt_contracts::value::RecordKind;
use nurt_testkit::clock::VirtualClock;

use super::*;

fn field(name: &str) -> BoundExpr {
    BoundExpr::Field {
        name: name.to_owned(),
        of: None,
    }
}

fn reference(name: &str) -> BoundExpr {
    BoundExpr::Ref(BoundRef {
        name: name.to_owned(),
        fields: Vec::new(),
    })
}

fn stage(args: Vec<BoundArg>) -> BoundStage {
    BoundStage {
        name: "filter".to_owned(),
        effect: EffectKind::Read,
        phase: Phase::Transform,
        waits: false,
        args,
        span: None,
    }
}

#[test]
fn classifies_record_dependent_expressions() {
    let call = |function: &str, args: Vec<BoundExpr>| BoundExpr::Call {
        function: function.to_owned(),
        args,
    };
    assert!(is_per_record(&call("uuid", Vec::new())));
    assert!(is_per_record(&call("elapsed", Vec::new())));
    assert!(!is_per_record(&call("pid", Vec::new())));
    assert!(is_per_record(&call("lower", vec![field("name")])));
    assert!(!is_per_record(&call(
        "lower",
        vec![BoundExpr::Text { v: "A".to_owned() }]
    )));
    assert!(is_per_record(&BoundExpr::List {
        items: vec![BoundExpr::Int { v: 1 }, field("size")],
    }));
    assert!(is_per_record(&BoundExpr::Map {
        entries: vec![BoundMapEntry {
            k: "a".to_owned(),
            v: field("size"),
        }],
    }));
    assert!(is_per_record(&BoundExpr::Field {
        name: "x".to_owned(),
        of: Some(Box::new(field("meta"))),
    }));
    assert!(!is_per_record(&BoundExpr::Field {
        name: "x".to_owned(),
        of: Some(Box::new(reference("meta"))),
    }));
    assert!(!is_per_record(&reference("files")));
}

#[test]
fn binds_constants_expressions_pipelines_and_absent_values() {
    let binding = ExprBinding::with_seed(1);
    binding.define("limit", Value::Int(4));
    let clock = VirtualClock::new();
    let pipeline = BoundPipeline {
        head: BoundHead::Ref(BoundRef {
            name: "limit".to_owned(),
            fields: Vec::new(),
        }),
        stages: Vec::new(),
        span: None,
    };
    let condition = BoundExpr::Bin {
        op: BinOp::Gt,
        l: Box::new(field("size")),
        r: Box::new(reference("limit")),
    };
    let args = binding
        .bind(
            &stage(vec![
                BoundArg::given("where", condition.clone()),
                BoundArg::given("max", reference("limit")),
                BoundArg::from_default("label", BoundExpr::Null),
                BoundArg::given("check", BoundExpr::Sub { p: pipeline }),
            ]),
            &clock,
        )
        .unwrap();
    assert_eq!(args.expr("where"), Some(&condition));
    assert_eq!(args.value("max"), Some(&Value::Int(4)));
    assert_eq!(args.get("label"), Some(&ArgValue::Absent));
    assert!(args.is_defaulted("label"));
    assert!(args.pipeline("check").is_some());
}

#[test]
fn the_facts_of_the_program_reach_the_expressions_and_the_forks() {
    let binding = ExprBinding::with_seed(1);
    let clock = VirtualClock::new();
    let expr = BoundExpr::Call {
        function: "hostname".to_owned(),
        args: Vec::new(),
    };
    let without = binding.evaluate(&expr, None, &clock).err();
    assert_eq!(
        without.map(|error| error.code()),
        Some(ErrorCode::Unsupported)
    );
    binding.set_facts(Arc::new(nurt_types::FixedFacts::new(9, "host-9")));
    let expected = Value::Text("host-9".to_owned());
    assert_eq!(binding.evaluate(&expr, None, &clock).unwrap(), expected);
    assert_eq!(
        binding.forked().evaluate(&expr, None, &clock).unwrap(),
        expected
    );
}

#[test]
fn unknown_named_result_fails_binding() {
    let binding = ExprBinding::new();
    let clock = VirtualClock::new();
    let error = binding
        .bind(
            &stage(vec![BoundArg::given("max", reference("none"))]),
            &clock,
        )
        .err()
        .map(|error| error.code());
    assert_eq!(error, Some(ErrorCode::UnknownName));
}

#[test]
fn later_definition_replaces_snapshot_without_changing_earlier_reads() {
    let binding = ExprBinding::default();
    binding.define("n", Value::Int(1));
    let before = binding.names();
    binding.define("n", Value::Int(2));
    assert_eq!(before.get("n"), Some(&Value::Int(1)));
    assert_eq!(binding.named("n"), Some(Value::Int(2)));
    assert!(format!("{binding:?}").contains('n'));
}

#[test]
fn evaluates_per_record_through_the_contract_interface() {
    let binding = Arc::new(ExprBinding::new());
    let clock = Arc::new(VirtualClock::new());
    let ctx = ExecCtx::builder(clock, Arc::new(nurt_testkit::host::TestHost::linux()))
        .evaluator(binding)
        .build();
    let args = BoundArgs::new("filter").with("size", ArgValue::Expr(field("size")), false);
    let record = Record::new(RecordKind::Entry).with("size", Value::Int(9));
    let value = args.eval("size", Some(&record), &ctx).unwrap();
    assert_eq!(value, Some(Value::Int(9)));
}

/// `exists` of `path`, a POSIX path that gets the drive `C:` on Windows.
fn exists_call(path: &str) -> BoundExpr {
    BoundExpr::Call {
        function: "exists".to_owned(),
        args: vec![BoundExpr::Path {
            v: nurt_testkit::paths::abs(path),
        }],
    }
}

#[test]
fn exists_works_in_every_expression_and_asks_the_file_system_of_the_context() {
    use nurt_testkit::vfs::{VirtualFs, test_path};

    let clock = Arc::new(VirtualClock::new());
    let vfs = Arc::new(VirtualFs::new(clock.clone()));
    const PRESENT: &str = "/srv/present.txt";
    let present = test_path(PRESENT).unwrap();
    vfs.create_dir_all(&test_path("/srv").unwrap()).unwrap();
    vfs.write_file(&present, b"x").unwrap();
    let ctx = ExecCtx::builder(clock, Arc::new(nurt_testkit::host::TestHost::linux()))
        .fs(vfs)
        .build();
    let binding = ExprBinding::new();
    let eval = |expr: &BoundExpr| binding.eval(expr, None, &ctx);
    assert_eq!(eval(&exists_call(PRESENT)).unwrap(), Value::Bool(true));
    assert_eq!(
        eval(&exists_call("/srv/absent")).unwrap(),
        Value::Bool(false)
    );
    let negated = BoundExpr::Un {
        op: nurt_contracts::ast::UnOp::Not,
        x: Box::new(exists_call(PRESENT)),
    };
    assert_eq!(eval(&negated).unwrap(), Value::Bool(false));
    let inside_a_list = BoundExpr::List {
        items: vec![exists_call(PRESENT)],
    };
    assert_eq!(
        eval(&inside_a_list).unwrap(),
        Value::List(vec![Value::Bool(true)])
    );
}

#[test]
fn exists_without_a_file_system_names_the_missing_part() {
    let ctx = ExecCtx::builder(
        Arc::new(VirtualClock::new()),
        Arc::new(nurt_testkit::host::TestHost::linux()),
    )
    .build();
    let error = ExprBinding::new()
        .eval(&exists_call("/srv/a"), None, &ctx)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Config);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
