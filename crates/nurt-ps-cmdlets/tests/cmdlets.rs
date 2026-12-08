// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::tests::cmdlets
// Responsibility:   Behaviour of the utility, provider and management cmdlets on objects and on the programs they build.
// Dependencies:     nurt_ps_cmdlets, nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Behaviour of the cmdlets, checked against the documentation of
//! PowerShell 7.5: the objects they write, the text they produce and the
//! exact programs of the Nurt command language they send to the gateway.

#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]
#![allow(
    unused_imports,
    dead_code,
    missing_docs,
    clippy::result_large_err,
    clippy::large_enum_variant,
    clippy::approx_constant,
    reason = "the tests of the PowerShell crates share fixtures and compare the full error record"
)]

use nurt_ps_cmdlets::clixml::{from_clixml, to_clixml};
use nurt_ps_cmdlets::testing::{
    FakeContext, Outcome, object, on, property, registry, run, run_in, text, texts,
};
use nurt_ps_cmdlets::utility::{secure_string, secure_text};
use nurt_ps_runtime::cmdlet::VariableOptions;
use nurt_ps_runtime::value::DateTimeKind;
use nurt_ps_runtime::{
    CallContext, PsDateTime, PsHashtable, PsMember, PsTimeSpan, RuntimeError, SessionAccess, Value,
};
use serde_json::json;

fn ints(values: &[i32]) -> Vec<Value> {
    values.iter().map(|v| Value::Int32(*v)).collect()
}

fn strs(values: &[&str]) -> Vec<Value> {
    values.iter().map(|v| Value::from(*v)).collect()
}

fn table(entries: Vec<(&str, Value)>) -> Value {
    let table = PsHashtable::new(false);
    for (key, value) in entries {
        table.insert(Value::from(key), value);
    }
    Value::Hashtable(table)
}

fn note(value: &Value, name: &str) -> Option<Value> {
    match value {
        Value::Object(object) => match object.member(name) {
            Some(PsMember::NoteProperty { value, .. }) => Some(value),
            _ => None,
        },
        _ => None,
    }
}

fn s(out: &Outcome, index: usize) -> String {
    out.output
        .get(index)
        .and_then(|value| value.as_str())
        .unwrap_or("<not a string>")
        .to_owned()
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let shifted = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * shifted + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn date_ticks(y: i64, mo: i64, d: i64, h: i64, mi: i64, sec: i64) -> i64 {
    (days_from_civil(y, mo, d) + 719_162) * 864_000_000_000
        + (h * 3600 + mi * 60 + sec) * 10_000_000
}

fn date(y: i64, mo: i64, d: i64, h: i64, mi: i64, sec: i64) -> Value {
    Value::DateTime(PsDateTime::new(
        date_ticks(y, mo, d, h, mi, sec),
        DateTimeKind::Unspecified,
    ))
}

fn utc_date(y: i64, mo: i64, d: i64, h: i64, mi: i64, sec: i64) -> Value {
    Value::DateTime(PsDateTime::new(
        date_ticks(y, mo, d, h, mi, sec),
        DateTimeKind::Utc,
    ))
}

fn named(name: &str, number: i32) -> Value {
    object(vec![("Name", text(name)), ("N", Value::Int32(number))])
}

fn no_failure(out: &Outcome) {
    assert!(
        out.failure.is_none(),
        "unexpected failure: {:?}",
        out.failure
    );
}

fn failure_of(out: &Outcome) -> &RuntimeError {
    out.failure.as_ref().expect("the cmdlet should fail")
}

fn with_gateway(ctx: &FakeContext) -> std::sync::Arc<nurt_ps_cmdlets::testing::FakeGateway> {
    ctx.gateway.clone().expect("the context has a gateway")
}

// ---------------------------------------------------------------- Select-Object

#[test]
fn select_first_stops_the_upstream() {
    let mut out = run(
        "Select-Object",
        vec![("First", Value::Int32(2))],
        ints(&[1, 2, 3, 4]),
    );
    assert_eq!(out.texts(), vec!["1", "2"]);
    assert!(out.context.upstream_stopped);
}

#[test]
fn select_last_waits_for_the_end() {
    let mut out = run(
        "Select-Object",
        vec![("Last", Value::Int32(2))],
        ints(&[1, 2, 3, 4]),
    );
    assert_eq!(out.texts(), vec!["3", "4"]);
    assert!(!out.context.upstream_stopped);
}

#[test]
fn select_skip() {
    let mut out = run(
        "Select-Object",
        vec![("Skip", Value::Int32(2))],
        ints(&[1, 2, 3, 4]),
    );
    assert_eq!(out.texts(), vec!["3", "4"]);
}

#[test]
fn select_skip_last() {
    let mut out = run(
        "Select-Object",
        vec![("SkipLast", Value::Int32(1))],
        ints(&[1, 2, 3, 4]),
    );
    assert_eq!(out.texts(), vec!["1", "2", "3"]);
}

#[test]
fn select_property_keeps_the_requested_order() {
    let item = object(vec![
        ("Name", text("a")),
        ("Length", Value::Int32(3)),
        ("Extra", text("x")),
    ]);
    let mut out = run(
        "Select-Object",
        vec![("Property", texts(&["Length", "Name"]))],
        vec![item],
    );
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "Name"), "a");
    assert_eq!(property(&mut out.context, &value, "Length"), "3");
    assert_eq!(property(&mut out.context, &value, "Extra"), "<missing>");
    if let Value::Object(object) = &value {
        let names: Vec<String> = object
            .note_properties()
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(names, vec!["Length", "Name"]);
    } else {
        panic!("the result is not an object");
    }
}

#[test]
fn select_property_expands_wildcards() {
    let item = object(vec![
        ("Name", text("a")),
        ("Number", Value::Int32(3)),
        ("Extra", text("x")),
    ]);
    let mut out = run("Select-Object", vec![("Property", text("N*"))], vec![item]);
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "Name"), "a");
    assert_eq!(property(&mut out.context, &value, "Number"), "3");
    assert_eq!(property(&mut out.context, &value, "Extra"), "<missing>");
}

#[test]
fn select_expand_property_writes_the_values() {
    let mut out = run(
        "Select-Object",
        vec![("ExpandProperty", text("Name"))],
        vec![named("a", 1), named("b", 2)],
    );
    assert_eq!(out.texts(), vec!["a", "b"]);
}

#[test]
fn select_exclude_property() {
    let item = object(vec![("Name", text("a")), ("Extra", text("x"))]);
    let mut out = run(
        "Select-Object",
        vec![("ExcludeProperty", text("Extra"))],
        vec![item],
    );
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "Name"), "a");
    assert_eq!(property(&mut out.context, &value, "Extra"), "<missing>");
}

#[test]
fn select_unique_values() {
    let mut out = run(
        "Select-Object",
        vec![("Unique", on())],
        ints(&[1, 2, 2, 3, 1]),
    );
    assert_eq!(out.texts(), vec!["1", "2", "3"]);
}

#[test]
fn select_index_picks_positions() {
    let mut out = run(
        "Select-Object",
        vec![("Index", Value::array(ints(&[0, 2])))],
        strs(&["a", "b", "c", "d"]),
    );
    assert_eq!(out.texts(), vec!["a", "c"]);
}

#[test]
fn select_hashtable_property_without_expression_reads_the_named_property() {
    let spec = table(vec![("n", text("Name"))]);
    let mut out = run(
        "Select-Object",
        vec![("Property", spec)],
        vec![named("a", 1)],
    );
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "Name"), "a");
}

#[test]
fn select_first_with_property_projects_and_stops() {
    let mut out = run(
        "Select-Object",
        vec![("Property", text("Name")), ("First", Value::Int32(1))],
        vec![named("a", 1), named("b", 2)],
    );
    assert_eq!(out.output.len(), 1);
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "Name"), "a");
    assert!(out.context.upstream_stopped);
}

#[test]
fn select_marks_the_type_names() {
    let out = run(
        "Select-Object",
        vec![("Property", text("Name"))],
        vec![named("a", 1)],
    );
    match &out.output[0] {
        Value::Object(object) => assert_eq!(
            object.type_names()[0],
            "Selected.System.Management.Automation.PSCustomObject"
        ),
        other => panic!("not an object: {other:?}"),
    }
}

#[test]
fn select_missing_expand_property_is_a_non_terminating_error() {
    let out = run(
        "Select-Object",
        vec![("ExpandProperty", text("Nope"))],
        vec![named("a", 1)],
    );
    no_failure(&out);
    assert!(out.output.is_empty());
    assert_eq!(out.errors.len(), 1);
    assert_eq!(out.errors[0].error_id, "ExpandPropertyNotFound");
}

// ---------------------------------------------------------------- Sort-Object

#[test]
fn sort_numbers_ascending() {
    let mut out = run("Sort-Object", vec![], ints(&[3, 1, 2]));
    assert_eq!(out.texts(), vec!["1", "2", "3"]);
}

#[test]
fn sort_descending() {
    let mut out = run("Sort-Object", vec![("Descending", on())], ints(&[3, 1, 2]));
    assert_eq!(out.texts(), vec!["3", "2", "1"]);
}

#[test]
fn sort_by_property() {
    let mut out = run(
        "Sort-Object",
        vec![("Property", text("N"))],
        vec![named("c", 3), named("a", 1), named("b", 2)],
    );
    let names: Vec<String> = out
        .output
        .clone()
        .iter()
        .map(|v| property(&mut out.context, v, "Name"))
        .collect();
    assert_eq!(names, vec!["a", "b", "c"]);
}

#[test]
fn sort_unique_drops_equal_keys() {
    let mut out = run(
        "Sort-Object",
        vec![("Unique", on())],
        ints(&[2, 1, 2, 1, 3]),
    );
    assert_eq!(out.texts(), vec!["1", "2", "3"]);
}

#[test]
fn sort_top_takes_the_first_sorted() {
    let mut out = run(
        "Sort-Object",
        vec![("Top", Value::Int32(2))],
        ints(&[5, 3, 9, 1]),
    );
    assert_eq!(out.texts(), vec!["1", "3"]);
}

#[test]
fn sort_bottom_takes_the_last_sorted() {
    let mut out = run(
        "Sort-Object",
        vec![("Bottom", Value::Int32(2))],
        ints(&[5, 3, 9, 1]),
    );
    assert_eq!(out.texts(), vec!["5", "9"]);
}

#[test]
fn sort_strings_without_regard_to_case() {
    let mut out = run("Sort-Object", vec![], strs(&["b", "C", "a"]));
    assert_eq!(out.texts(), vec!["a", "b", "C"]);
}

#[test]
fn sort_puts_null_first() {
    let mut out = run(
        "Sort-Object",
        vec![],
        vec![Value::Int32(2), Value::Null, Value::Int32(1)],
    );
    assert_eq!(out.texts(), vec!["", "1", "2"]);
}

#[test]
fn sort_by_hashtable_key_with_direction() {
    let items = vec![
        object(vec![("G", text("a")), ("N", Value::Int32(1))]),
        object(vec![("G", text("a")), ("N", Value::Int32(2))]),
        object(vec![("G", text("b")), ("N", Value::Int32(3))]),
    ];
    let keys = Value::array(vec![
        text("G"),
        table(vec![
            ("Expression", text("N")),
            ("Descending", Value::Bool(true)),
        ]),
    ]);
    let mut out = run("Sort-Object", vec![("Property", keys)], items);
    let numbers: Vec<String> = out
        .output
        .clone()
        .iter()
        .map(|v| property(&mut out.context, v, "N"))
        .collect();
    assert_eq!(numbers, vec!["2", "1", "3"]);
}

// ---------------------------------------------------------------- Group-Object

#[test]
fn group_counts_equal_values() {
    let mut out = run("Group-Object", vec![], ints(&[1, 2, 2, 3, 3, 3]));
    assert_eq!(out.output.len(), 3);
    let rows: Vec<(String, String)> = out
        .output
        .clone()
        .iter()
        .map(|v| {
            (
                property(&mut out.context, v, "Name"),
                property(&mut out.context, v, "Count"),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            ("1".to_owned(), "1".to_owned()),
            ("2".to_owned(), "2".to_owned()),
            ("3".to_owned(), "3".to_owned())
        ]
    );
}

#[test]
fn group_by_property_collects_the_members() {
    let items = vec![named("a", 1), named("b", 1), named("c", 2)];
    let mut out = run("Group-Object", vec![("Property", text("N"))], items);
    assert_eq!(out.output.len(), 2);
    let first = out.output[0].clone();
    assert_eq!(property(&mut out.context, &first, "Name"), "1");
    assert_eq!(property(&mut out.context, &first, "Count"), "2");
    match note(&first, "Group") {
        Some(Value::Array(group)) => assert_eq!(group.len(), 2),
        other => panic!("no group: {other:?}"),
    }
}

#[test]
fn group_no_element_has_no_group_property() {
    let mut out = run("Group-Object", vec![("NoElement", on())], ints(&[1, 1]));
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "Count"), "2");
    assert_eq!(property(&mut out.context, &value, "Group"), "<missing>");
}

#[test]
fn group_as_hashtable() {
    let out = run(
        "Group-Object",
        vec![("AsHashTable", on())],
        ints(&[1, 2, 2]),
    );
    assert_eq!(out.output.len(), 1);
    match &out.output[0] {
        Value::Hashtable(found) => {
            assert_eq!(found.len(), 2);
            match found.get(&Value::Int32(2)) {
                Some(Value::Array(items)) => assert_eq!(items.len(), 2),
                other => panic!("no group for 2: {other:?}"),
            }
        }
        other => panic!("not a hashtable: {other:?}"),
    }
}

#[test]
fn group_ignores_case_unless_asked() {
    let out = run("Group-Object", vec![], strs(&["a", "A", "b"]));
    assert_eq!(out.output.len(), 2);
    let out = run(
        "Group-Object",
        vec![("CaseSensitive", on())],
        strs(&["a", "A", "b"]),
    );
    assert_eq!(out.output.len(), 3);
}

// ---------------------------------------------------------------- Measure-Object

fn number_of(out: &mut Outcome, name: &str) -> f64 {
    let value = out.output[0].clone();
    property(&mut out.context, &value, name)
        .parse::<f64>()
        .unwrap_or(f64::NAN)
}

#[test]
fn measure_counts_by_default() {
    let mut out = run("Measure-Object", vec![], ints(&[1, 2, 3]));
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "Count"), "3");
    assert_eq!(property(&mut out.context, &value, "Sum"), "");
}

#[test]
fn measure_sum() {
    let mut out = run("Measure-Object", vec![("Sum", on())], ints(&[1, 2, 3]));
    assert!((number_of(&mut out, "Sum")).total_cmp(&6.0).is_eq());
    assert!((number_of(&mut out, "Count")).total_cmp(&3.0).is_eq());
}

#[test]
fn measure_average() {
    let mut out = run(
        "Measure-Object",
        vec![("Average", on())],
        ints(&[1, 2, 3, 4]),
    );
    assert!((number_of(&mut out, "Average")).total_cmp(&2.5).is_eq());
}

#[test]
fn measure_maximum_and_minimum() {
    let mut out = run(
        "Measure-Object",
        vec![("Maximum", on()), ("Minimum", on())],
        ints(&[4, 9, 2]),
    );
    assert!((number_of(&mut out, "Maximum")).total_cmp(&9.0).is_eq());
    assert!((number_of(&mut out, "Minimum")).total_cmp(&2.0).is_eq());
}

#[test]
fn measure_standard_deviation_is_the_sample_deviation() {
    let mut out = run(
        "Measure-Object",
        vec![("StandardDeviation", on())],
        ints(&[2, 4, 4, 4, 5, 5, 7, 9]),
    );
    let deviation = number_of(&mut out, "StandardDeviation");
    assert!(
        (deviation - 2.138_089_935_299_395).abs() < 1e-9,
        "{deviation}"
    );
}

#[test]
fn measure_all_stats() {
    let mut out = run("Measure-Object", vec![("AllStats", on())], ints(&[1, 2, 3]));
    assert!((number_of(&mut out, "Sum")).total_cmp(&6.0).is_eq());
    assert!((number_of(&mut out, "Average")).total_cmp(&2.0).is_eq());
    assert!((number_of(&mut out, "Maximum")).total_cmp(&3.0).is_eq());
    assert!((number_of(&mut out, "Minimum")).total_cmp(&1.0).is_eq());
    assert!(
        (number_of(&mut out, "StandardDeviation"))
            .total_cmp(&1.0)
            .is_eq()
    );
}

#[test]
fn measure_property_sum() {
    let items = vec![
        object(vec![("Length", Value::Int64(10))]),
        object(vec![("Length", Value::Int64(32))]),
    ];
    let mut out = run(
        "Measure-Object",
        vec![("Property", text("Length")), ("Sum", on())],
        items,
    );
    assert!((number_of(&mut out, "Sum")).total_cmp(&42.0).is_eq());
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "Property"), "Length");
}

#[test]
fn measure_text_statistics() {
    let mut out = run(
        "Measure-Object",
        vec![("Line", on()), ("Word", on()), ("Character", on())],
        strs(&["a b", "c"]),
    );
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "Lines"), "2");
    assert_eq!(property(&mut out.context, &value, "Words"), "3");
    assert_eq!(property(&mut out.context, &value, "Characters"), "4");
}

#[test]
fn measure_reports_non_numeric_input() {
    let out = run("Measure-Object", vec![("Sum", on())], strs(&["x"]));
    assert_eq!(out.errors.len(), 1);
    assert_eq!(out.errors[0].error_id, "NonNumericInputObject");
}

#[test]
fn measure_type_names() {
    let out = run("Measure-Object", vec![], ints(&[1]));
    match &out.output[0] {
        Value::Object(object) => assert_eq!(
            object.type_names()[0],
            "Microsoft.PowerShell.Commands.GenericMeasureInfo"
        ),
        other => panic!("not an object: {other:?}"),
    }
}

// ---------------------------------------------------------------- Compare-Object

fn pairs(out: &mut Outcome) -> Vec<String> {
    out.output
        .clone()
        .iter()
        .map(|v| {
            format!(
                "{} {}",
                property(&mut out.context, v, "InputObject"),
                property(&mut out.context, v, "SideIndicator")
            )
        })
        .collect()
}

#[test]
fn compare_lists_differences_difference_side_first() {
    let mut out = run(
        "Compare-Object",
        vec![
            ("ReferenceObject", Value::array(ints(&[1, 2, 3]))),
            ("DifferenceObject", Value::array(ints(&[2, 3, 4]))),
        ],
        vec![],
    );
    assert_eq!(pairs(&mut out), vec!["4 =>", "1 <="]);
}

#[test]
fn compare_include_equal() {
    let mut out = run(
        "Compare-Object",
        vec![
            ("ReferenceObject", Value::array(ints(&[1, 2, 3]))),
            ("DifferenceObject", Value::array(ints(&[2, 3, 4]))),
            ("IncludeEqual", on()),
        ],
        vec![],
    );
    let mut found = pairs(&mut out);
    found.sort();
    assert_eq!(found, vec!["1 <=", "2 ==", "3 ==", "4 =>"]);
}

#[test]
fn compare_exclude_different() {
    let mut out = run(
        "Compare-Object",
        vec![
            ("ReferenceObject", Value::array(ints(&[1, 2, 3]))),
            ("DifferenceObject", Value::array(ints(&[2, 3, 4]))),
            ("IncludeEqual", on()),
            ("ExcludeDifferent", on()),
        ],
        vec![],
    );
    let mut found = pairs(&mut out);
    found.sort();
    assert_eq!(found, vec!["2 ==", "3 =="]);
}

#[test]
fn compare_pass_thru_marks_the_objects() {
    let out = run(
        "Compare-Object",
        vec![
            ("ReferenceObject", Value::array(ints(&[1]))),
            ("DifferenceObject", Value::array(ints(&[2]))),
            ("PassThru", on()),
        ],
        vec![],
    );
    assert_eq!(out.output.len(), 2);
    assert_eq!(
        note(&out.output[0], "SideIndicator").map(|v| v.to_string()),
        Some("=>".to_owned())
    );
}

#[test]
fn compare_by_property() {
    let mut out = run(
        "Compare-Object",
        vec![
            (
                "ReferenceObject",
                Value::array(vec![named("a", 1), named("b", 2)]),
            ),
            (
                "DifferenceObject",
                Value::array(vec![named("b", 9), named("c", 3)]),
            ),
            ("Property", text("Name")),
        ],
        vec![],
    );
    let found: Vec<String> = out
        .output
        .clone()
        .iter()
        .map(|v| {
            format!(
                "{} {}",
                property(&mut out.context, v, "Name"),
                property(&mut out.context, v, "SideIndicator")
            )
        })
        .collect();
    assert_eq!(found, vec!["c =>", "a <="]);
}

#[test]
fn compare_from_the_pipeline() {
    let mut out = run(
        "Compare-Object",
        vec![("ReferenceObject", Value::array(ints(&[1, 2])))],
        ints(&[2, 3]),
    );
    assert_eq!(pairs(&mut out), vec!["3 =>", "1 <="]);
}

// ---------------------------------------------------------------- Tee-Object, Get-Unique

#[test]
fn tee_stores_in_a_variable_and_passes_through() {
    let mut out = run("Tee-Object", vec![("Variable", text("v"))], ints(&[1, 2]));
    assert_eq!(out.texts(), vec!["1", "2"]);
    match CallContext::get_variable(&out.context, "v") {
        Some(Value::Array(items)) => assert_eq!(items.len(), 2),
        other => panic!("variable v: {other:?}"),
    }
}

#[test]
fn tee_writes_a_file_through_the_gateway() {
    let out = run(
        "Tee-Object",
        vec![("FilePath", text("/tmp/o.txt"))],
        ints(&[1, 2]),
    );
    no_failure(&out);
    assert_eq!(out.output.len(), 2);
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "1\n2\n" mode: overwrite"#]
    );
    assert!(!out.calls()[0].preview);
    assert_eq!(
        out.calls()[0].base.as_deref(),
        Some(std::path::Path::new("/work"))
    );
}

#[test]
fn tee_append_uses_the_append_mode() {
    let out = run(
        "Tee-Object",
        vec![("FilePath", text("/tmp/o.txt")), ("Append", on())],
        strs(&["x"]),
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "x\n" mode: append"#]
    );
}

#[test]
fn get_unique_removes_adjacent_repeats() {
    let mut out = run("Get-Unique", vec![], ints(&[1, 1, 2, 2, 3, 1]));
    assert_eq!(out.texts(), vec!["1", "2", "3", "1"]);
}

#[test]
fn get_unique_case_insensitive_as_string() {
    let mut out = run(
        "Get-Unique",
        vec![("AsString", on()), ("CaseInsensitive", on())],
        strs(&["a", "A", "b"]),
    );
    assert_eq!(out.texts(), vec!["a", "b"]);
}

// ---------------------------------------------------------------- ConvertTo-Json

fn nested() -> Value {
    object(vec![
        ("Name", text("a")),
        ("Value", object(vec![("X", Value::Int32(1))])),
    ])
}

#[test]
fn json_of_a_nested_object_is_indented_by_two_spaces() {
    let out = run("ConvertTo-Json", vec![], vec![nested()]);
    assert_eq!(
        s(&out, 0),
        "{\n  \"Name\": \"a\",\n  \"Value\": {\n    \"X\": 1\n  }\n}"
    );
}

#[test]
fn json_compress() {
    let out = run("ConvertTo-Json", vec![("Compress", on())], vec![nested()]);
    assert_eq!(s(&out, 0), r#"{"Name":"a","Value":{"X":1}}"#);
}

#[test]
fn json_of_an_array_value() {
    let out = run(
        "ConvertTo-Json",
        vec![],
        vec![Value::array(ints(&[1, 2, 3]))],
    );
    assert_eq!(s(&out, 0), "[\n  1,\n  2,\n  3\n]");
}

#[test]
fn json_of_pipeline_objects_is_an_array() {
    let out = run("ConvertTo-Json", vec![("Compress", on())], ints(&[1, 2, 3]));
    assert_eq!(s(&out, 0), "[1,2,3]");
}

#[test]
fn json_scalars() {
    assert_eq!(
        s(&run("ConvertTo-Json", vec![], vec![text("hi")]), 0),
        "\"hi\""
    );
    assert_eq!(
        s(&run("ConvertTo-Json", vec![], vec![Value::Int32(5)]), 0),
        "5"
    );
    assert_eq!(
        s(&run("ConvertTo-Json", vec![], vec![Value::Bool(true)]), 0),
        "true"
    );
    assert_eq!(
        s(&run("ConvertTo-Json", vec![], vec![Value::Null]), 0),
        "null"
    );
    assert_eq!(
        s(&run("ConvertTo-Json", vec![], vec![Value::Double(1.5)]), 0),
        "1.5"
    );
    assert_eq!(
        s(&run("ConvertTo-Json", vec![], vec![Value::Double(2.0)]), 0),
        "2.0"
    );
}

#[test]
fn json_escapes_strings() {
    let out = run("ConvertTo-Json", vec![], vec![text("a\"b\\c\n\t")]);
    assert_eq!(s(&out, 0), r#""a\"b\\c\n\t""#);
}

#[test]
fn json_keeps_non_ascii_text_by_default() {
    let out = run(
        "ConvertTo-Json",
        vec![],
        vec![text("za\u{17c}\u{f3}\u{142}\u{107}")],
    );
    assert_eq!(s(&out, 0), "\"za\u{17c}\u{f3}\u{142}\u{107}\"");
}

#[test]
fn json_escape_handling_html_and_non_ascii() {
    let out = run(
        "ConvertTo-Json",
        vec![("EscapeHandling", text("EscapeHtml"))],
        vec![text("<a>")],
    );
    assert_eq!(s(&out, 0), r#""\u003ca\u003e""#);
    let out = run(
        "ConvertTo-Json",
        vec![("EscapeHandling", text("EscapeNonAscii"))],
        vec![text("\u{105}")],
    );
    assert_eq!(s(&out, 0), r#""\u0105""#);
}

#[test]
fn json_empty_containers() {
    assert_eq!(
        s(
            &run("ConvertTo-Json", vec![], vec![Value::array(vec![])]),
            0
        ),
        "[]"
    );
    assert_eq!(
        s(&run("ConvertTo-Json", vec![], vec![table(vec![])]), 0),
        "{}"
    );
}

#[test]
fn json_hashtable() {
    let out = run(
        "ConvertTo-Json",
        vec![],
        vec![table(vec![("k", Value::Int32(1))])],
    );
    assert_eq!(s(&out, 0), "{\n  \"k\": 1\n}");
}

#[test]
fn json_as_array_wraps_a_single_object() {
    let item = object(vec![("X", Value::Int32(1))]);
    let out = run("ConvertTo-Json", vec![("AsArray", on())], vec![item]);
    assert_eq!(s(&out, 0), "[\n  {\n    \"X\": 1\n  }\n]");
}

#[test]
fn json_depth_default_warns_about_truncation() {
    let deep = object(vec![(
        "a",
        object(vec![(
            "b",
            object(vec![("c", object(vec![("d", Value::Int32(1))]))]),
        )]),
    )]);
    let out = run("ConvertTo-Json", vec![], vec![deep.clone()]);
    assert_eq!(out.warnings.len(), 1);
    assert!(out.warnings[0].contains("truncated as serialization has exceeded the set depth of 2"));
    let out = run(
        "ConvertTo-Json",
        vec![("Depth", Value::Int32(5))],
        vec![deep],
    );
    assert!(out.warnings.is_empty());
    assert!(s(&out, 0).contains("\"d\": 1"));
}

#[test]
fn json_dates_are_iso_text() {
    let out = run(
        "ConvertTo-Json",
        vec![],
        vec![date(2026, 12, 3, 10, 15, 30)],
    );
    assert_eq!(s(&out, 0), "\"2026-12-03T10:15:30\"");
    let out = run(
        "ConvertTo-Json",
        vec![],
        vec![utc_date(2026, 12, 3, 10, 15, 30)],
    );
    assert_eq!(s(&out, 0), "\"2026-12-03T10:15:30Z\"");
}

#[test]
fn json_writes_nothing_without_input() {
    let out = run("ConvertTo-Json", vec![], vec![]);
    assert!(out.output.is_empty());
}

// ---------------------------------------------------------------- ConvertFrom-Json

#[test]
fn from_json_reads_an_object_with_int64_numbers() {
    let out = run(
        "ConvertFrom-Json",
        vec![("InputObject", text(r#"{"a":1,"b":"x","c":true,"d":null}"#))],
        vec![],
    );
    no_failure(&out);
    assert_eq!(note(&out.output[0], "a"), Some(Value::Int64(1)));
    assert_eq!(note(&out.output[0], "b"), Some(Value::from("x")));
    assert_eq!(note(&out.output[0], "c"), Some(Value::Bool(true)));
    assert_eq!(note(&out.output[0], "d"), Some(Value::Null));
}

#[test]
fn from_json_reads_doubles() {
    let out = run(
        "ConvertFrom-Json",
        vec![("InputObject", text(r#"{"v":1.5}"#))],
        vec![],
    );
    assert_eq!(note(&out.output[0], "v"), Some(Value::Double(1.5)));
}

#[test]
fn from_json_reads_large_integers_as_big_integers() {
    let out = run(
        "ConvertFrom-Json",
        vec![("InputObject", text(r#"{"v":12345678901234567890}"#))],
        vec![],
    );
    match note(&out.output[0], "v") {
        Some(Value::BigInt(number)) => assert_eq!(number.to_string(), "12345678901234567890"),
        other => panic!("not a big integer: {other:?}"),
    }
}

#[test]
fn from_json_enumerates_arrays_unless_asked() {
    let out = run(
        "ConvertFrom-Json",
        vec![("InputObject", text("[1,2]"))],
        vec![],
    );
    assert_eq!(out.output.len(), 2);
    let out = run(
        "ConvertFrom-Json",
        vec![("InputObject", text("[1,2]")), ("NoEnumerate", on())],
        vec![],
    );
    assert_eq!(out.output.len(), 1);
    assert!(matches!(&out.output[0], Value::Array(items) if items.len() == 2));
}

#[test]
fn from_json_as_hashtable() {
    let out = run(
        "ConvertFrom-Json",
        vec![
            ("InputObject", text(r#"{"a":{"b":1}}"#)),
            ("AsHashtable", on()),
        ],
        vec![],
    );
    match &out.output[0] {
        Value::Hashtable(outer) => match outer.get_str("a") {
            Some(Value::Hashtable(inner)) => assert_eq!(inner.get_str("b"), Some(Value::Int64(1))),
            other => panic!("inner: {other:?}"),
        },
        other => panic!("not a hashtable: {other:?}"),
    }
}

#[test]
fn from_json_dates_become_date_times() {
    let mut out = run(
        "ConvertFrom-Json",
        vec![("InputObject", text(r#"{"d":"2026-12-03T10:15:30Z"}"#))],
        vec![],
    );
    let found = note(&out.output[0], "d").expect("property d");
    assert!(matches!(found, Value::DateTime(_)));
    assert_eq!(out.context.to_text(&found), "12/03/2026 10:15:30");
}

#[test]
fn from_json_joins_pipeline_lines() {
    let out = run("ConvertFrom-Json", vec![], strs(&["{\"a\":", "1}"]));
    no_failure(&out);
    assert_eq!(note(&out.output[0], "a"), Some(Value::Int64(1)));
}

#[test]
fn from_json_rejects_invalid_text() {
    let out = run(
        "ConvertFrom-Json",
        vec![("InputObject", text("{bad"))],
        vec![],
    );
    assert_eq!(failure_of(&out).exception_type, "System.ArgumentException");
}

#[test]
fn from_json_null_is_null() {
    let out = run(
        "ConvertFrom-Json",
        vec![("InputObject", text("null"))],
        vec![],
    );
    assert_eq!(out.output, vec![Value::Null]);
}

// ---------------------------------------------------------------- CSV

fn people() -> Vec<Value> {
    vec![
        object(vec![("Name", text("a")), ("Age", Value::Int32(1))]),
        object(vec![("Name", text("b")), ("Age", Value::Int32(2))]),
    ]
}

#[test]
fn csv_quotes_every_field_by_default() {
    let mut out = run("ConvertTo-Csv", vec![], people());
    assert_eq!(
        out.texts(),
        vec!["\"Name\",\"Age\"", "\"a\",\"1\"", "\"b\",\"2\""]
    );
}

#[test]
fn csv_no_header() {
    let mut out = run("ConvertTo-Csv", vec![("NoHeader", on())], people());
    assert_eq!(out.texts(), vec!["\"a\",\"1\"", "\"b\",\"2\""]);
}

#[test]
fn csv_delimiter() {
    let mut out = run("ConvertTo-Csv", vec![("Delimiter", text(";"))], people());
    assert_eq!(out.texts()[0], "\"Name\";\"Age\"");
}

#[test]
fn csv_use_quotes_as_needed() {
    let items = vec![object(vec![
        ("Name", text("a,b")),
        ("Age", Value::Int32(1)),
    ])];
    let mut out = run(
        "ConvertTo-Csv",
        vec![("UseQuotes", text("AsNeeded"))],
        items,
    );
    assert_eq!(out.texts(), vec!["Name,Age", "\"a,b\",1"]);
}

#[test]
fn csv_use_quotes_never() {
    let mut out = run(
        "ConvertTo-Csv",
        vec![("UseQuotes", text("Never"))],
        people(),
    );
    assert_eq!(out.texts(), vec!["Name,Age", "a,1", "b,2"]);
}

#[test]
fn csv_quote_fields() {
    let mut out = run(
        "ConvertTo-Csv",
        vec![("QuoteFields", text("Name"))],
        people(),
    );
    assert_eq!(out.texts(), vec!["\"Name\",Age", "\"a\",1", "\"b\",2"]);
}

#[test]
fn csv_type_information() {
    let mut out = run(
        "ConvertTo-Csv",
        vec![("IncludeTypeInformation", on())],
        people(),
    );
    assert_eq!(
        out.texts()[0],
        "#TYPE System.Management.Automation.PSCustomObject"
    );
}

#[test]
fn csv_doubles_quotes_inside_fields() {
    let items = vec![object(vec![("Note", text("say \"hi\""))])];
    let mut out = run("ConvertTo-Csv", vec![], items);
    assert_eq!(out.texts(), vec!["\"Note\"", "\"say \"\"hi\"\"\""]);
}

#[test]
fn csv_from_text_makes_objects_with_string_properties() {
    let mut out = run("ConvertFrom-Csv", vec![], strs(&["Name,Age", "a,1", "b,2"]));
    assert_eq!(out.output.len(), 2);
    let first = out.output[0].clone();
    assert_eq!(property(&mut out.context, &first, "Name"), "a");
    assert_eq!(note(&first, "Age"), Some(Value::from("1")));
}

#[test]
fn csv_from_text_with_quotes_and_commas() {
    let mut out = run(
        "ConvertFrom-Csv",
        vec![],
        strs(&["Name,Note", "\"x\",\"a,\"\"b\"\"\""]),
    );
    let first = out.output[0].clone();
    assert_eq!(property(&mut out.context, &first, "Note"), "a,\"b\"");
}

#[test]
fn csv_from_text_with_header_and_delimiter() {
    let mut out = run(
        "ConvertFrom-Csv",
        vec![("Header", texts(&["X", "Y"])), ("Delimiter", text(";"))],
        strs(&["1;2"]),
    );
    let first = out.output[0].clone();
    assert_eq!(property(&mut out.context, &first, "X"), "1");
    assert_eq!(property(&mut out.context, &first, "Y"), "2");
}

#[test]
fn csv_export_writes_through_the_gateway() {
    let out = run(
        "Export-Csv",
        vec![("Path", text("/tmp/o.csv"))],
        vec![people().remove(0)],
    );
    no_failure(&out);
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.csv" "\"Name\",\"Age\"\n\"a\",\"1\"\n" mode: overwrite"#]
    );
}

#[test]
fn csv_export_append_skips_the_header() {
    let out = run(
        "Export-Csv",
        vec![("Path", text("/tmp/o.csv")), ("Append", on())],
        vec![people().remove(1)],
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.csv" "\"b\",\"2\"\n" mode: append"#]
    );
}

#[test]
fn csv_export_what_if_runs_a_preview() {
    let mut context = FakeContext::new();
    context.whatif = true;
    let out = run_in(
        context,
        &registry(),
        "Export-Csv",
        vec![("Path", text("/tmp/o.csv"))],
        people(),
    );
    assert!(out.calls()[0].preview);
    assert_eq!(out.context.asked.len(), 1);
}

#[test]
fn csv_import_reads_through_the_gateway() {
    let context = FakeContext::new();
    with_gateway(&context).answer("read", vec![json!({"text": "Name,Age\na,1\n"})]);
    let mut out = run_in(
        context,
        &registry(),
        "Import-Csv",
        vec![("Path", text("/tmp/in.csv"))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"read "/tmp/in.csv""#]);
    let first = out.output[0].clone();
    assert_eq!(property(&mut out.context, &first, "Name"), "a");
}

#[test]
fn csv_import_error_of_a_missing_file() {
    let context = FakeContext::new();
    with_gateway(&context).fail(
        "read",
        RuntimeError::new(
            "System.Management.Automation.ItemNotFoundException",
            "Cannot find path.",
        )
        .with_id("PathNotFound"),
    );
    let out = run_in(
        context,
        &registry(),
        "Import-Csv",
        vec![("Path", text("/tmp/none.csv"))],
        vec![],
    );
    assert_eq!(failure_of(&out).error_id, "PathNotFound");
}

// ---------------------------------------------------------------- XML and CLIXML

#[test]
fn clixml_of_an_integer() {
    assert_eq!(
        to_clixml(&[Value::Int32(5)], 2),
        "<Objs Version=\"1.1.0.1\" xmlns=\"http://schemas.microsoft.com/powershell/2004/04\">\n  <I32>5</I32>\n</Objs>"
    );
}

#[test]
fn clixml_escapes_text() {
    let document = to_clixml(&[text("a<b&c")], 2);
    assert!(document.contains("<S>a&lt;b&amp;c</S>"));
    let back = from_clixml(&document).expect("valid document");
    assert_eq!(back, vec![Value::from("a<b&c")]);
}

#[test]
fn clixml_escapes_underscore_sequences() {
    let document = to_clixml(&[text("a_xb")], 2);
    assert!(document.contains("<S>a_x005F_xb</S>"));
    assert_eq!(
        from_clixml(&document).expect("valid"),
        vec![Value::from("a_xb")]
    );
}

#[test]
fn clixml_of_a_custom_object() {
    let document = to_clixml(&[object(vec![("a", Value::Int32(1))])], 2);
    let expected = "<Objs Version=\"1.1.0.1\" xmlns=\"http://schemas.microsoft.com/powershell/2004/04\">\n  <Obj RefId=\"0\">\n    <TN RefId=\"0\"><T>System.Management.Automation.PSCustomObject</T><T>System.Object</T></TN>\n    <MS>\n      <I32 N=\"a\">1</I32>\n    </MS>\n  </Obj>\n</Objs>";
    assert_eq!(document, expected);
}

#[test]
fn clixml_round_trip_of_objects_arrays_and_hashtables() {
    let values = vec![
        object(vec![("a", Value::Int32(1)), ("b", text("x"))]),
        Value::array(ints(&[1, 2])),
        table(vec![("k", Value::Int64(7))]),
        Value::Bool(true),
        Value::Double(1.5),
        Value::Null,
    ];
    let back = from_clixml(&to_clixml(&values, 4)).expect("valid document");
    assert_eq!(back.len(), 6);
    assert_eq!(note(&back[0], "a"), Some(Value::Int32(1)));
    assert_eq!(note(&back[0], "b"), Some(Value::from("x")));
    assert!(matches!(&back[1], Value::Array(items) if items.len() == 2));
    match &back[2] {
        Value::Hashtable(found) => assert_eq!(found.get_str("k"), Some(Value::Int64(7))),
        other => panic!("not a hashtable: {other:?}"),
    }
    assert_eq!(back[3], Value::Bool(true));
    assert_eq!(back[4], Value::Double(1.5));
    assert_eq!(back[5], Value::Null);
}

#[test]
fn clixml_resolves_references() {
    let document = "<Objs Version=\"1.1.0.1\"><Obj RefId=\"0\"><MS><S N=\"a\">x</S></MS></Obj><Ref RefId=\"0\" /></Objs>";
    let values = from_clixml(document).expect("valid document");
    assert_eq!(values.len(), 2);
    assert_eq!(note(&values[1], "a"), Some(Value::from("x")));
}

#[test]
fn clixml_rejects_other_documents() {
    assert!(from_clixml("<Foo />").is_err());
    assert!(from_clixml("<Objs><I32>x</I32></Objs>").is_err());
    assert!(from_clixml("<Objs>").is_err());
    let error = from_clixml("<Objs><Zzz /></Objs>").expect_err("unknown element");
    assert_eq!(error.exception_type, "System.Xml.XmlException");
}

#[test]
fn clixml_deep_values_become_text_beyond_the_depth() {
    let deep = object(vec![(
        "a",
        object(vec![("b", object(vec![("c", Value::Int32(1))]))]),
    )]);
    let document = to_clixml(&[deep], 1);
    assert!(document.contains("<S N=\"b\">"));
}

#[test]
fn export_clixml_writes_the_document() {
    let out = run(
        "Export-Clixml",
        vec![("Path", text("/tmp/o.xml"))],
        ints(&[7]),
    );
    no_failure(&out);
    let program = &out.programs()[0];
    assert!(program.starts_with(r#"write "/tmp/o.xml" "<Objs Version=\"1.1.0.1\""#));
    assert!(program.ends_with(" mode: overwrite"));
}

#[test]
fn import_clixml_reads_the_document() {
    let context = FakeContext::new();
    with_gateway(&context).answer(
        "read",
        vec![json!({"text": "<Objs Version=\"1.1.0.1\"><I32>7</I32><S>x</S></Objs>"})],
    );
    let out = run_in(
        context,
        &registry(),
        "Import-Clixml",
        vec![("Path", text("/tmp/o.xml"))],
        vec![],
    );
    assert_eq!(out.output, vec![Value::Int32(7), Value::from("x")]);
    assert_eq!(out.programs(), vec![r#"read "/tmp/o.xml""#]);
}

#[test]
fn convert_to_xml_as_stream_and_document() {
    let out = run(
        "ConvertTo-Xml",
        vec![("As", text("Stream"))],
        vec![text("hi")],
    );
    assert_eq!(s(&out, 0), "<Object Type=\"System.String\">hi</Object>");
    let out = run("ConvertTo-Xml", vec![], vec![text("hi")]);
    assert_eq!(
        s(&out, 0),
        "<?xml version=\"1.0\"?>\n<Objects>\n  <Object Type=\"System.String\">hi</Object>\n</Objects>"
    );
    let out = run(
        "ConvertTo-Xml",
        vec![("As", text("Stream")), ("NoTypeInformation", on())],
        vec![text("hi")],
    );
    assert_eq!(s(&out, 0), "<Object>hi</Object>");
}

// ---------------------------------------------------------------- text conversions

#[test]
fn string_data_to_hashtable() {
    let out = run(
        "ConvertFrom-StringData",
        vec![("StringData", text("a=1\nb = two words\n# c=3"))],
        vec![],
    );
    no_failure(&out);
    match &out.output[0] {
        Value::Hashtable(found) => {
            assert_eq!(found.len(), 2);
            assert_eq!(found.get_str("a"), Some(Value::from("1")));
            assert_eq!(found.get_str("b"), Some(Value::from("two words")));
        }
        other => panic!("not a hashtable: {other:?}"),
    }
}

#[test]
fn string_data_with_a_delimiter_and_errors() {
    let out = run(
        "ConvertFrom-StringData",
        vec![("StringData", text("a:1")), ("Delimiter", text(":"))],
        vec![],
    );
    assert!(matches!(&out.output[0], Value::Hashtable(found) if found.len() == 1));
    let out = run(
        "ConvertFrom-StringData",
        vec![("StringData", text("novalue"))],
        vec![],
    );
    assert!(out.failure.is_some());
    let out = run(
        "ConvertFrom-StringData",
        vec![("StringData", text("a=1\na=2"))],
        vec![],
    );
    assert!(out.failure.is_some());
}

#[test]
fn join_string_without_a_separator_concatenates() {
    let out = run("Join-String", vec![], ints(&[1, 2, 3]));
    assert_eq!(s(&out, 0), "123");
}

#[test]
fn join_string_with_options() {
    let out = run(
        "Join-String",
        vec![("Separator", text(", "))],
        ints(&[1, 2, 3]),
    );
    assert_eq!(s(&out, 0), "1, 2, 3");
    let out = run(
        "Join-String",
        vec![("Separator", text(",")), ("SingleQuote", on())],
        strs(&["a", "b"]),
    );
    assert_eq!(s(&out, 0), "'a','b'");
    let out = run(
        "Join-String",
        vec![
            ("Separator", text(",")),
            ("OutputPrefix", text("[")),
            ("OutputSuffix", text("]")),
        ],
        strs(&["a", "b"]),
    );
    assert_eq!(s(&out, 0), "[a,b]");
    let out = run(
        "Join-String",
        vec![("FormatString", text("<{0}>"))],
        strs(&["a", "b"]),
    );
    assert_eq!(s(&out, 0), "<a><b>");
    let out = run(
        "Join-String",
        vec![("Property", text("Name"))],
        vec![named("x", 1), named("y", 2)],
    );
    assert_eq!(s(&out, 0), "xy");
}

#[test]
fn html_table_fragment() {
    let mut out = run("ConvertTo-Html", vec![("Fragment", on())], people());
    assert_eq!(
        out.texts(),
        vec![
            "<table>",
            "<colgroup><col/><col/></colgroup>",
            "<tr><th>Name</th><th>Age</th></tr>",
            "<tr><td>a</td><td>1</td></tr>",
            "<tr><td>b</td><td>2</td></tr>",
            "</table>"
        ]
    );
}

#[test]
fn html_escapes_values_and_selects_properties() {
    let items = vec![object(vec![
        ("Name", text("<a&b>")),
        ("Age", Value::Int32(1)),
    ])];
    let mut out = run(
        "ConvertTo-Html",
        vec![("Fragment", on()), ("Property", text("Name"))],
        items,
    );
    assert_eq!(out.texts()[3], "<tr><td>&lt;a&amp;b&gt;</td></tr>");
}

#[test]
fn html_list_mode() {
    let mut out = run(
        "ConvertTo-Html",
        vec![("Fragment", on()), ("As", text("List"))],
        vec![people().remove(0)],
    );
    assert_eq!(
        out.texts(),
        vec![
            "<table>",
            "<tr><td>Name:</td><td>a</td></tr>",
            "<tr><td>Age:</td><td>1</td></tr>",
            "</table>"
        ]
    );
}

#[test]
fn html_document_has_title_and_body() {
    let mut out = run("ConvertTo-Html", vec![("Title", text("T"))], people());
    let lines = out.texts();
    assert!(lines.iter().any(|l| l == "<title>T</title>"));
    assert_eq!(lines.last().map(String::as_str), Some("</body></html>"));
}

#[test]
fn markdown_to_html_object() {
    let out = run(
        "ConvertFrom-Markdown",
        vec![("InputObject", text("# Hi\n\ntext"))],
        vec![],
    );
    let mut context = out.context;
    let html = property(&mut context, &out.output[0], "Html");
    assert_eq!(html, "<h1 id=\"hi\">Hi</h1>\n<p>text</p>\n");
}

#[test]
fn show_markdown_writes_plain_text() {
    let mut out = run(
        "Show-Markdown",
        vec![("InputObject", text("# Hi\n**b**"))],
        vec![],
    );
    assert_eq!(out.texts(), vec!["HI", "b"]);
}

// ---------------------------------------------------------------- Select-String

fn lines_input() -> Vec<Value> {
    strs(&["foo bar", "baz", "FOO"])
}

#[test]
fn select_string_matches_pipeline_lines_without_regard_to_case() {
    let mut out = run(
        "Select-String",
        vec![("Pattern", text("foo"))],
        lines_input(),
    );
    assert_eq!(out.output.len(), 2);
    let first = out.output[0].clone();
    assert_eq!(property(&mut out.context, &first, "Line"), "foo bar");
    assert_eq!(property(&mut out.context, &first, "LineNumber"), "1");
    assert_eq!(
        property(&mut out.context, &first, "Filename"),
        "InputStream"
    );
    assert_eq!(property(&mut out.context, &first, "IgnoreCase"), "True");
    let second = out.output[1].clone();
    assert_eq!(property(&mut out.context, &second, "LineNumber"), "3");
}

#[test]
fn select_string_case_sensitive() {
    let out = run(
        "Select-String",
        vec![("Pattern", text("foo")), ("CaseSensitive", on())],
        lines_input(),
    );
    assert_eq!(out.output.len(), 1);
}

#[test]
fn select_string_simple_match_is_literal() {
    let out = run(
        "Select-String",
        vec![("Pattern", text("a.c")), ("SimpleMatch", on())],
        strs(&["abc", "a.c"]),
    );
    assert_eq!(out.output.len(), 1);
    let out = run(
        "Select-String",
        vec![("Pattern", text("a.c"))],
        strs(&["abc", "a.c"]),
    );
    assert_eq!(out.output.len(), 2);
}

#[test]
fn select_string_not_match() {
    let mut out = run(
        "Select-String",
        vec![("Pattern", text("foo")), ("NotMatch", on())],
        lines_input(),
    );
    let first = out.output[0].clone();
    assert_eq!(property(&mut out.context, &first, "Line"), "baz");
    assert_eq!(out.output.len(), 1);
}

#[test]
fn select_string_quiet_and_raw_and_list() {
    let out = run(
        "Select-String",
        vec![("Pattern", text("foo")), ("Quiet", on())],
        lines_input(),
    );
    assert_eq!(out.output, vec![Value::Bool(true)]);
    let out = run(
        "Select-String",
        vec![("Pattern", text("nomatch")), ("Quiet", on())],
        lines_input(),
    );
    assert!(out.output.is_empty());
    let mut out = run(
        "Select-String",
        vec![("Pattern", text("foo")), ("Raw", on())],
        lines_input(),
    );
    assert_eq!(out.texts(), vec!["foo bar", "FOO"]);
    let out = run(
        "Select-String",
        vec![("Pattern", text("foo")), ("List", on())],
        lines_input(),
    );
    assert_eq!(out.output.len(), 1);
}

#[test]
fn select_string_all_matches_and_groups() {
    let out = run(
        "Select-String",
        vec![
            ("Pattern", text("(a)X")),
            ("AllMatches", on()),
            ("CaseSensitive", on()),
        ],
        strs(&["aXbaXc"]),
    );
    match note(&out.output[0], "Matches") {
        Some(Value::Array(found)) => {
            assert_eq!(found.len(), 2);
            let first = found.to_vec()[0].clone();
            assert_eq!(note(&first, "Value"), Some(Value::from("aX")));
            assert_eq!(note(&first, "Index"), Some(Value::Int32(0)));
        }
        other => panic!("no matches: {other:?}"),
    }
}

#[test]
fn select_string_context() {
    let out = run(
        "Select-String",
        vec![
            ("Pattern", text("c")),
            ("Context", Value::array(ints(&[1, 1]))),
        ],
        strs(&["a", "b", "c", "d", "e"]),
    );
    let context = note(&out.output[0], "Context").expect("context");
    match note(&context, "PreContext") {
        Some(Value::Array(items)) => assert_eq!(items.to_vec(), vec![Value::from("b")]),
        other => panic!("pre-context: {other:?}"),
    }
    match note(&context, "PostContext") {
        Some(Value::Array(items)) => assert_eq!(items.to_vec(), vec![Value::from("d")]),
        other => panic!("post-context: {other:?}"),
    }
}

#[test]
fn select_string_on_a_file_uses_the_search_command() {
    let context = FakeContext::new();
    with_gateway(&context).answer(
        "search",
        vec![
            json!({"path": "/tmp/a.txt", "no": 3, "column": 1, "start": 10, "end": 13,
                    "text": "foo", "line": "foo bar", "etag": "x"}),
        ],
    );
    let mut out = run_in(
        context,
        &registry(),
        "Select-String",
        vec![("Pattern", text("foo")), ("Path", text("/tmp/a.txt"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"search "foo" "/tmp/a.txt" mode: regex case_sensitive: false"#]
    );
    let first = out.output[0].clone();
    assert_eq!(property(&mut out.context, &first, "LineNumber"), "3");
    assert_eq!(property(&mut out.context, &first, "Line"), "foo bar");
    assert_eq!(property(&mut out.context, &first, "Filename"), "a.txt");
    assert_eq!(property(&mut out.context, &first, "Path"), "/tmp/a.txt");
}

#[test]
fn select_string_file_options_reach_the_command() {
    let out = run(
        "Select-String",
        vec![
            ("Pattern", text("a.b")),
            ("Path", text("/tmp/a.txt")),
            ("SimpleMatch", on()),
            ("CaseSensitive", on()),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"search "a.b" "/tmp/a.txt" mode: literal case_sensitive: true"#]
    );
}

#[test]
fn select_string_not_match_on_a_file_reads_the_content() {
    let context = FakeContext::new();
    with_gateway(&context).answer("read", vec![json!({"text": "foo\nbar\n"})]);
    let mut out = run_in(
        context,
        &registry(),
        "Select-String",
        vec![
            ("Pattern", text("foo")),
            ("Path", text("/tmp/a.txt")),
            ("NotMatch", on()),
        ],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"read "/tmp/a.txt""#]);
    let first = out.output[0].clone();
    assert_eq!(property(&mut out.context, &first, "Line"), "bar");
    assert_eq!(property(&mut out.context, &first, "LineNumber"), "2");
}

#[test]
fn select_string_invalid_pattern() {
    let out = run("Select-String", vec![("Pattern", text("("))], strs(&["a"]));
    assert_eq!(failure_of(&out).error_id, "InvalidRegex");
}

// ---------------------------------------------------------------- dates

#[test]
fn get_date_builds_a_date_from_parts() {
    let out = run(
        "Get-Date",
        vec![
            ("Year", Value::Int32(2020)),
            ("Month", Value::Int32(2)),
            ("Day", Value::Int32(29)),
            ("Hour", Value::Int32(13)),
            ("Minute", Value::Int32(4)),
            ("Second", Value::Int32(5)),
            ("Format", text("yyyy-MM-dd HH:mm:ss")),
        ],
        vec![],
    );
    assert_eq!(s(&out, 0), "2020-02-29 13:04:05");
}

#[test]
fn get_date_rejects_impossible_dates() {
    let out = run(
        "Get-Date",
        vec![
            ("Year", Value::Int32(2021)),
            ("Month", Value::Int32(2)),
            ("Day", Value::Int32(30)),
        ],
        vec![],
    );
    assert_eq!(
        failure_of(&out).exception_type,
        "System.ArgumentOutOfRangeException"
    );
    let out = run(
        "Get-Date",
        vec![("Hour", Value::Int32(24)), ("Year", Value::Int32(2020))],
        vec![],
    );
    assert!(out.failure.is_some());
}

#[test]
fn get_date_formats_a_given_date() {
    let given = date(2026, 12, 3, 10, 15, 30);
    let format = |pattern: &str| -> String {
        let out = run(
            "Get-Date",
            vec![("Date", given.clone()), ("Format", text(pattern))],
            vec![],
        );
        s(&out, 0)
    };
    assert_eq!(format("dddd, dd MMMM yyyy"), "Thursday, 03 December 2026");
    assert_eq!(format("yyyy-MM-ddTHH:mm:ssZ"), "2026-12-03T10:15:30Z");
    assert_eq!(format("h:mm tt"), "10:15 AM");
    assert_eq!(format("yy/M/d"), "26/12/3");
    assert_eq!(format("MMM"), "Dec");
    assert_eq!(format("o"), "2026-12-03T10:15:30.0000000");
    assert_eq!(format("s"), "2026-12-03T10:15:30");
    assert_eq!(format("d"), "12/03/2026");
    assert_eq!(format("HH:mm:ss.fff"), "10:15:30.000");
}

#[test]
fn get_date_uformat() {
    let given = date(2026, 12, 3, 10, 15, 30);
    let format = |pattern: &str| -> String {
        let out = run(
            "Get-Date",
            vec![("Date", given.clone()), ("UFormat", text(pattern))],
            vec![],
        );
        s(&out, 0)
    };
    assert_eq!(format("%Y-%m-%d %H:%M:%S"), "2026-12-03 10:15:30");
    assert_eq!(format("%A %B"), "Thursday December");
    assert_eq!(format("%a %b %e"), "Thu Dec  3");
    assert_eq!(format("%j"), "337");
    assert_eq!(format("%y%m%d"), "261203");
}

#[test]
fn get_date_millisecond_and_as_utc() {
    let out = run(
        "Get-Date",
        vec![
            ("Date", utc_date(2026, 12, 3, 10, 15, 30)),
            ("Millisecond", Value::Int32(123)),
            ("Format", text("fff")),
            ("AsUTC", on()),
        ],
        vec![],
    );
    assert_eq!(s(&out, 0), "123");
    let out = run(
        "Get-Date",
        vec![("Date", utc_date(2026, 12, 3, 10, 15, 30)), ("AsUTC", on())],
        vec![],
    );
    match &out.output[0] {
        Value::DateTime(found) => {
            assert_eq!(found.ticks, date_ticks(2026, 12, 3, 10, 15, 30));
            assert_eq!(found.kind(), DateTimeKind::Utc);
        }
        other => panic!("not a date: {other:?}"),
    }
}

#[test]
fn get_date_without_parameters_is_now() {
    let out = run("Get-Date", vec![], vec![]);
    assert!(matches!(&out.output[0], Value::DateTime(_)));
}

#[test]
fn new_timespan_from_parts_and_from_dates() {
    let out = run(
        "New-TimeSpan",
        vec![("Days", Value::Int32(1)), ("Hours", Value::Int32(2))],
        vec![],
    );
    assert_eq!(
        out.output,
        vec![Value::TimeSpan(PsTimeSpan::from_ticks(
            864_000_000_000 + 72_000_000_000
        ))]
    );
    let out = run(
        "New-TimeSpan",
        vec![
            ("Start", utc_date(2026, 12, 3, 10, 0, 0)),
            ("End", utc_date(2026, 12, 3, 11, 0, 0)),
        ],
        vec![],
    );
    assert_eq!(
        out.output,
        vec![Value::TimeSpan(PsTimeSpan::from_ticks(36_000_000_000))]
    );
}

#[test]
fn set_date_runs_clock_set() {
    let out = run(
        "Set-Date",
        vec![("Date", utc_date(2026, 12, 3, 10, 15, 30))],
        vec![],
    );
    no_failure(&out);
    assert_eq!(out.programs(), vec![r#"clock.set "2026-12-03T10:15:30Z""#]);
}

#[test]
fn set_date_what_if_previews() {
    let mut context = FakeContext::new();
    context.whatif = true;
    let out = run_in(
        context,
        &registry(),
        "Set-Date",
        vec![("Date", utc_date(2026, 12, 3, 10, 15, 30))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"clock.set "2026-12-03T10:15:30Z""#]);
    assert!(out.calls()[0].preview);
    assert!(out.output.is_empty());
}

#[test]
fn start_sleep_waits_and_writes_nothing() {
    let started = std::time::Instant::now();
    let out = run(
        "Start-Sleep",
        vec![("Milliseconds", Value::Int32(30))],
        vec![],
    );
    no_failure(&out);
    assert!(out.output.is_empty());
    assert!(started.elapsed() >= std::time::Duration::from_millis(30));
    let out = run(
        "Start-Sleep",
        vec![("Seconds", Value::Double(-1.0))],
        vec![],
    );
    assert!(out.failure.is_some());
}

// ---------------------------------------------------------------- Get-Random, New-Guid, New-Object

fn drawn(out: &mut Outcome) -> Vec<i64> {
    out.texts()
        .iter()
        .map(|t| t.parse::<i64>().unwrap_or(-1))
        .collect()
}

#[test]
fn random_numbers_stay_in_range() {
    let mut out = run(
        "Get-Random",
        vec![("Maximum", Value::Int32(10)), ("Count", Value::Int32(50))],
        vec![],
    );
    let numbers = drawn(&mut out);
    assert_eq!(numbers.len(), 50);
    assert!(numbers.iter().all(|n| (0..10).contains(n)));
    let mut out = run(
        "Get-Random",
        vec![
            ("Minimum", Value::Int32(5)),
            ("Maximum", Value::Int32(8)),
            ("Count", Value::Int32(50)),
        ],
        vec![],
    );
    assert!(drawn(&mut out).iter().all(|n| (5..8).contains(n)));
}

#[test]
fn random_with_a_seed_repeats() {
    let parameters = || {
        vec![
            ("SetSeed", Value::Int32(42)),
            ("Maximum", Value::Int32(1000)),
            ("Count", Value::Int32(8)),
        ]
    };
    let mut first = run("Get-Random", parameters(), vec![]);
    let mut second = run("Get-Random", parameters(), vec![]);
    assert_eq!(first.texts(), second.texts());
}

#[test]
fn random_single_value_range_and_errors() {
    let mut out = run("Get-Random", vec![("Maximum", Value::Int32(1))], vec![]);
    assert_eq!(out.texts(), vec!["0"]);
    let out = run(
        "Get-Random",
        vec![("Minimum", Value::Int32(5)), ("Maximum", Value::Int32(5))],
        vec![],
    );
    assert!(out.failure.is_some());
}

#[test]
fn random_doubles_and_default_numbers() {
    let out = run(
        "Get-Random",
        vec![
            ("Minimum", Value::Double(0.0)),
            ("Maximum", Value::Double(1.0)),
        ],
        vec![],
    );
    match &out.output[0] {
        Value::Double(number) => assert!((0.0..1.0).contains(number)),
        other => panic!("not a double: {other:?}"),
    }
    let out = run("Get-Random", vec![], vec![]);
    assert!(matches!(&out.output[0], Value::Int32(number) if *number >= 0));
}

#[test]
fn random_picks_from_input() {
    let mut out = run(
        "Get-Random",
        vec![("Count", Value::Int32(3))],
        ints(&[1, 2, 3]),
    );
    let mut numbers = drawn(&mut out);
    numbers.sort_unstable();
    assert_eq!(numbers, vec![1, 2, 3]);
    let mut out = run(
        "Get-Random",
        vec![("InputObject", Value::array(ints(&[7, 8, 9])))],
        vec![],
    );
    assert_eq!(out.output.len(), 1);
    let one = drawn(&mut out)[0];
    assert!([7, 8, 9].contains(&one));
}

#[test]
fn random_shuffle_keeps_every_item() {
    let mut out = run(
        "Get-Random",
        vec![("Shuffle", on())],
        ints(&[1, 2, 3, 4, 5]),
    );
    let mut numbers = drawn(&mut out);
    numbers.sort_unstable();
    assert_eq!(numbers, vec![1, 2, 3, 4, 5]);
}

#[test]
fn new_guid_makes_a_guid_text() {
    let out = run("New-Guid", vec![], vec![]);
    let guid = out.output[0].to_string();
    assert_eq!(guid.len(), 36);
    assert_eq!(guid.matches('-').count(), 4);
}

#[test]
fn new_object_reports_an_unknown_type() {
    let out = run(
        "New-Object",
        vec![("TypeName", text("Nope.Missing"))],
        vec![],
    );
    assert_eq!(failure_of(&out).error_id, "TypeNotFound");
    assert!(
        failure_of(&out)
            .message
            .contains("Cannot find type [Nope.Missing]")
    );
}

#[test]
fn new_object_com_object_is_not_available() {
    let out = run(
        "New-Object",
        vec![("ComObject", text("Some.Application"))],
        vec![],
    );
    assert_eq!(failure_of(&out).nurt_code, Some("E_COM_UNSUPPORTED"));
}

// ---------------------------------------------------------------- host and session

#[test]
fn read_host_reads_a_line() {
    let mut context = FakeContext::new();
    context.host_ui.lines = vec!["abc".to_owned()];
    let out = run_in(
        context,
        &registry(),
        "Read-Host",
        vec![("Prompt", text("Name"))],
        vec![],
    );
    assert_eq!(out.output, vec![Value::from("abc")]);
}

#[test]
fn read_host_as_secure_string() {
    let mut context = FakeContext::new();
    context.host_ui.lines = vec!["secret".to_owned()];
    let out = run_in(
        context,
        &registry(),
        "Read-Host",
        vec![("AsSecureString", on())],
        vec![],
    );
    assert_eq!(secure_text(&out.output[0]).as_deref(), Some("secret"));
    assert_eq!(note(&out.output[0], "Length"), Some(Value::Int32(6)));
}

#[test]
fn get_host_reports_the_host() {
    let mut out = run("Get-Host", vec![], vec![]);
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "Name"), "ConsoleHost");
    assert_eq!(property(&mut out.context, &value, "Version"), "7.5.0");
}

#[test]
fn get_culture_is_en_us_by_default() {
    let mut out = run("Get-Culture", vec![], vec![]);
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "Name"), "en-US");
    let mut out = run("Get-UICulture", vec![], vec![]);
    let value = out.output[0].clone();
    assert_eq!(
        property(&mut out.context, &value, "TwoLetterISOLanguageName"),
        "en"
    );
}

#[test]
fn get_uptime_reads_the_host_record() {
    let context = FakeContext::new();
    with_gateway(&context).answer("host", vec![json!({"uptime": 3_600_000.0})]);
    let out = run_in(context, &registry(), "Get-Uptime", vec![], vec![]);
    assert_eq!(out.programs(), vec!["host"]);
    assert_eq!(
        out.output,
        vec![Value::TimeSpan(PsTimeSpan::from_ticks(36_000_000_000))]
    );
}

#[test]
fn get_error_returns_the_newest_errors() {
    let mut context = FakeContext::new();
    context
        .set_variable(
            "Error",
            Value::array(strs(&["newest", "older"])),
            &VariableOptions::default(),
        )
        .expect("variable");
    let out = run_in(context, &registry(), "Get-Error", vec![], vec![]);
    assert_eq!(out.output, vec![Value::from("newest")]);
    let mut context = FakeContext::new();
    context
        .set_variable(
            "Error",
            Value::array(strs(&["newest", "older"])),
            &VariableOptions::default(),
        )
        .expect("variable");
    let out = run_in(
        context,
        &registry(),
        "Get-Error",
        vec![("Newest", Value::Int32(2))],
        vec![],
    );
    assert_eq!(out.output.len(), 2);
}

#[test]
fn type_data_is_recorded_and_listed() {
    let out = run(
        "Update-TypeData",
        vec![
            ("TypeName", text("My.Type")),
            ("MemberType", text("NoteProperty")),
            ("MemberName", text("n")),
            ("Value", Value::Int32(1)),
        ],
        vec![],
    );
    no_failure(&out);
    let mut out = run_in(out.context, &registry(), "Get-TypeData", vec![], vec![]);
    assert_eq!(out.output.len(), 1);
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "TypeName"), "My.Type");
}

#[test]
fn format_data_lists_known_types() {
    let out = run(
        "Get-FormatData",
        vec![("TypeName", text("System.IO.FileInfo"))],
        vec![],
    );
    assert_eq!(out.output.len(), 1);
    let out = run(
        "Get-FormatData",
        vec![("TypeName", text("Nothing.Here"))],
        vec![],
    );
    assert!(out.output.is_empty());
}

// ---------------------------------------------------------------- secure strings, execution policy

#[test]
fn secure_string_from_plain_text() {
    let out = run(
        "ConvertTo-SecureString",
        vec![
            ("String", text("abc")),
            ("AsPlainText", on()),
            ("Force", on()),
        ],
        vec![],
    );
    assert_eq!(secure_text(&out.output[0]).as_deref(), Some("abc"));
    assert!(secure_text(&Value::from("abc")).is_none());
    assert_eq!(secure_text(&secure_string("x")).as_deref(), Some("x"));
}

#[test]
fn secure_string_round_trip_with_a_key() {
    let key = Value::array((1..=16).map(Value::Int32).collect());
    let secret = secure_string("p4ss");
    let sealed = run(
        "ConvertFrom-SecureString",
        vec![("SecureString", secret), ("Key", key.clone())],
        vec![],
    );
    no_failure(&sealed);
    let sealed_text = s(&sealed, 0);
    assert!(sealed_text.starts_with("nurt-ss1|"));
    let opened = run(
        "ConvertTo-SecureString",
        vec![("String", text(&sealed_text)), ("Key", key)],
        vec![],
    );
    assert_eq!(secure_text(&opened.output[0]).as_deref(), Some("p4ss"));
}

#[test]
fn secure_string_rejects_bad_keys() {
    let short = Value::array(ints(&[1, 2, 3]));
    let out = run(
        "ConvertFrom-SecureString",
        vec![("SecureString", secure_string("a")), ("Key", short)],
        vec![],
    );
    assert_eq!(
        failure_of(&out).exception_type,
        "System.Security.Cryptography.CryptographicException"
    );
    let key = Value::array((1..=16).map(Value::Int32).collect());
    let other = Value::array((2..=17).map(Value::Int32).collect());
    let sealed = run(
        "ConvertFrom-SecureString",
        vec![("SecureString", secure_string("a")), ("Key", key)],
        vec![],
    );
    let wrong = run(
        "ConvertTo-SecureString",
        vec![("String", text(&s(&sealed, 0))), ("Key", other)],
        vec![],
    );
    assert!(wrong.failure.is_some());
}

#[test]
fn execution_policy_is_bypass() {
    let out = run("Get-ExecutionPolicy", vec![], vec![]);
    assert_eq!(out.output, vec![Value::from("Bypass")]);
    let out = run(
        "Set-ExecutionPolicy",
        vec![("ExecutionPolicy", text("RemoteSigned"))],
        vec![],
    );
    no_failure(&out);
    assert!(out.output.is_empty());
    let out = run(
        "Set-ExecutionPolicy",
        vec![("ExecutionPolicy", text("Whatever"))],
        vec![],
    );
    assert!(out.failure.is_some());
    let out = run("Get-ExecutionPolicy", vec![("List", on())], vec![]);
    assert_eq!(out.output.len(), 5);
}

// ---------------------------------------------------------------- content of files

#[test]
fn get_content_splits_lines() {
    let context = FakeContext::new();
    with_gateway(&context).answer("read", vec![json!({"text": "l1\nl2\n"})]);
    let mut out = run_in(
        context,
        &registry(),
        "Get-Content",
        vec![("Path", text("/tmp/a.txt"))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"read "/tmp/a.txt""#]);
    assert_eq!(out.texts(), vec!["l1", "l2"]);
}

#[test]
fn get_content_raw_is_one_string() {
    let context = FakeContext::new();
    with_gateway(&context).answer("read", vec![json!({"text": "l1\nl2\n"})]);
    let out = run_in(
        context,
        &registry(),
        "Get-Content",
        vec![("Path", text("/tmp/a.txt")), ("Raw", on())],
        vec![],
    );
    assert_eq!(out.output, vec![Value::from("l1\nl2\n")]);
}

#[test]
fn get_content_tail_reads_the_last_lines() {
    let context = FakeContext::new();
    with_gateway(&context).answer("read", vec![json!({"text": "l2\nl3\n"})]);
    let mut out = run_in(
        context,
        &registry(),
        "Get-Content",
        vec![("Path", text("/tmp/a.txt")), ("Tail", Value::Int32(2))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"read "/tmp/a.txt" last: 2"#]);
    assert_eq!(out.texts(), vec!["l2", "l3"]);
}

#[test]
fn get_content_total_count_reads_the_first_lines() {
    let context = FakeContext::new();
    with_gateway(&context).answer("lines", vec![json!({"text": "a"}), json!({"text": "b"})]);
    let mut out = run_in(
        context,
        &registry(),
        "Get-Content",
        vec![
            ("Path", text("/tmp/a.txt")),
            ("TotalCount", Value::Int32(2)),
        ],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"lines "/tmp/a.txt" |> first 2"#]);
    assert_eq!(out.texts(), vec!["a", "b"]);
}

#[test]
fn get_content_read_count_groups_lines() {
    let context = FakeContext::new();
    with_gateway(&context).answer("read", vec![json!({"text": "a\nb\nc\n"})]);
    let out = run_in(
        context,
        &registry(),
        "Get-Content",
        vec![("Path", text("/tmp/a.txt")), ("ReadCount", Value::Int32(2))],
        vec![],
    );
    assert_eq!(out.output.len(), 2);
    assert!(matches!(&out.output[0], Value::Array(items) if items.len() == 2));
    assert!(matches!(&out.output[1], Value::Array(items) if items.len() == 1));
}

#[test]
fn get_content_delimiter_and_bytes() {
    let context = FakeContext::new();
    with_gateway(&context).answer("read", vec![json!({"text": "a;b;c"})]);
    let mut out = run_in(
        context,
        &registry(),
        "Get-Content",
        vec![("Path", text("/tmp/a.txt")), ("Delimiter", text(";"))],
        vec![],
    );
    assert_eq!(out.texts(), vec!["a", "b", "c"]);
    let context = FakeContext::new();
    with_gateway(&context).answer("read", vec![json!({"text": "A"})]);
    let out = run_in(
        context,
        &registry(),
        "Get-Content",
        vec![("Path", text("/tmp/a.txt")), ("AsByteStream", on())],
        vec![],
    );
    assert_eq!(out.output, vec![Value::Byte(65)]);
}

#[test]
fn get_content_encoding_reaches_the_command() {
    let out = run(
        "Get-Content",
        vec![("Path", text("/tmp/a.txt")), ("Encoding", text("utf8"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"read "/tmp/a.txt" encoding: "utf-8""#]
    );
}

#[test]
fn get_content_expands_wildcards_through_the_engine() {
    let context = FakeContext::new();
    let gateway = with_gateway(&context);
    gateway.answer(
        "list",
        vec![json!({"name": "a.txt"}), json!({"name": "b.md"})],
    );
    gateway.answer("info", vec![json!({"exists": true})]);
    gateway.answer("read", vec![json!({"text": "x\n"})]);
    let mut out = run_in(
        context,
        &registry(),
        "Get-Content",
        vec![("Path", text("/tmp/*.txt"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"list "/tmp" hidden: true"#,
            r#"info "/tmp/a.txt""#,
            r#"read "/tmp/a.txt""#
        ]
    );
    assert_eq!(out.texts(), vec!["x"]);
}

#[test]
fn get_content_literal_path_does_not_expand() {
    let out = run(
        "Get-Content",
        vec![("LiteralPath", text("/tmp/[a]*.txt"))],
        vec![],
    );
    assert_eq!(out.programs(), vec![r#"read "/tmp/[a]*.txt""#]);
}

#[test]
fn get_content_wildcard_without_matches_is_an_error() {
    let out = run("Get-Content", vec![("Path", text("/tmp/*.none"))], vec![]);
    assert_eq!(out.errors.len(), 1);
    assert_eq!(out.errors[0].error_id, "PathNotFound");
}

#[test]
fn set_content_writes_with_a_trailing_newline() {
    let out = run(
        "Set-Content",
        vec![("Path", text("/tmp/o.txt")), ("Value", text("hello"))],
        vec![],
    );
    no_failure(&out);
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "hello\n" mode: overwrite"#]
    );
}

#[test]
fn set_content_variants() {
    let out = run(
        "Set-Content",
        vec![
            ("Path", text("/tmp/o.txt")),
            ("Value", text("hello")),
            ("NoNewline", on()),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "hello" mode: overwrite"#]
    );
    let out = run(
        "Set-Content",
        vec![("Path", text("/tmp/o.txt")), ("Value", texts(&["a", "b"]))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "a\nb\n" mode: overwrite"#]
    );
    let out = run(
        "Set-Content",
        vec![
            ("Path", text("/tmp/o.txt")),
            ("Value", text("x")),
            ("Encoding", text("utf8")),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "x\n" mode: overwrite encoding: "utf-8" bom: false"#]
    );
    let out = run(
        "Set-Content",
        vec![
            ("Path", text("/tmp/o.txt")),
            ("Value", text("x")),
            ("Encoding", text("ascii")),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "x\n" mode: overwrite encoding: "us-ascii""#]
    );
}

#[test]
fn set_content_takes_the_value_from_the_pipeline() {
    let out = run(
        "Set-Content",
        vec![("Path", text("/tmp/o.txt"))],
        strs(&["a", "b"]),
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "a\nb\n" mode: overwrite"#]
    );
}

#[test]
fn set_content_what_if_runs_a_preview() {
    let mut context = FakeContext::new();
    context.whatif = true;
    let out = run_in(
        context,
        &registry(),
        "Set-Content",
        vec![("Path", text("/tmp/o.txt")), ("Value", text("x"))],
        vec![],
    );
    assert!(out.calls()[0].preview);
    assert_eq!(
        out.context.asked,
        vec![("/tmp/o.txt".to_owned(), "Set Content".to_owned())]
    );
}

#[test]
fn set_content_declined_confirmation_runs_nothing() {
    let mut context = FakeContext::new();
    context.confirm = false;
    let out = run_in(
        context,
        &registry(),
        "Set-Content",
        vec![("Path", text("/tmp/o.txt")), ("Value", text("x"))],
        vec![],
    );
    assert!(out.programs().is_empty());
}

#[test]
fn add_content_appends() {
    let out = run(
        "Add-Content",
        vec![("Path", text("/tmp/o.txt")), ("Value", text("more"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "more\n" mode: append"#]
    );
}

#[test]
fn add_content_on_windows_uses_crlf() {
    let mut context = FakeContext::new();
    context.os = nurt_ps_runtime::Platform::Windows;
    let out = run_in(
        context,
        &registry(),
        "Add-Content",
        vec![("Path", text("C:/t/o.txt")), ("Value", text("x"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "C:/t/o.txt" "x\r\n" mode: append"#]
    );
}

#[test]
fn clear_content_empties_an_existing_file() {
    let context = FakeContext::new();
    with_gateway(&context).answer("info", vec![json!({"exists": true})]);
    let out = run_in(
        context,
        &registry(),
        "Clear-Content",
        vec![("Path", text("/tmp/o.txt"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"info "/tmp/o.txt""#,
            r#"write "/tmp/o.txt" "" mode: overwrite"#
        ]
    );
}

#[test]
fn clear_content_of_a_missing_file_is_an_error() {
    let out = run("Clear-Content", vec![("Path", text("/tmp/o.txt"))], vec![]);
    assert_eq!(out.errors.len(), 1);
    assert_eq!(out.errors[0].error_id, "PathNotFound");
    assert_eq!(out.programs(), vec![r#"info "/tmp/o.txt""#]);
}

#[test]
fn out_file_writes_one_line_per_object() {
    let out = run(
        "Out-File",
        vec![("FilePath", text("/tmp/o.txt"))],
        strs(&["a", "b"]),
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "a\nb\n" mode: overwrite"#]
    );
}

#[test]
fn out_file_modes() {
    let out = run(
        "Out-File",
        vec![("FilePath", text("/tmp/o.txt")), ("Append", on())],
        strs(&["a"]),
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "a\n" mode: append"#]
    );
    let out = run(
        "Out-File",
        vec![("FilePath", text("/tmp/o.txt")), ("NoClobber", on())],
        strs(&["a"]),
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "a\n" mode: create"#]
    );
    let out = run(
        "Out-File",
        vec![("FilePath", text("/tmp/o.txt")), ("NoNewline", on())],
        strs(&["a", "b"]),
    );
    assert_eq!(
        out.programs(),
        vec![r#"write "/tmp/o.txt" "a\nb" mode: overwrite"#]
    );
}

#[test]
fn out_file_what_if() {
    let mut context = FakeContext::new();
    context.whatif = true;
    let out = run_in(
        context,
        &registry(),
        "Out-File",
        vec![("FilePath", text("/tmp/o.txt"))],
        strs(&["a"]),
    );
    assert!(out.calls()[0].preview);
}

#[test]
fn file_hash_builds_the_hash_command() {
    let context = FakeContext::new();
    with_gateway(&context).answer(
        "hash",
        vec![json!({"path": "/tmp/a.txt", "hash": "sha256:ab12"})],
    );
    let mut out = run_in(
        context,
        &registry(),
        "Get-FileHash",
        vec![("Path", text("/tmp/a.txt"))],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"hash "/tmp/a.txt" algorithm: sha256"#]
    );
    let first = out.output[0].clone();
    assert_eq!(property(&mut out.context, &first, "Algorithm"), "SHA256");
    assert_eq!(property(&mut out.context, &first, "Hash"), "AB12");
    assert_eq!(property(&mut out.context, &first, "Path"), "/tmp/a.txt");
}

#[test]
fn file_hash_algorithms() {
    for (name, engine) in [("SHA1", "sha1"), ("MD5", "md5"), ("SHA512", "sha512")] {
        let out = run(
            "Get-FileHash",
            vec![("Path", text("/tmp/a.txt")), ("Algorithm", text(name))],
            vec![],
        );
        assert_eq!(
            out.programs(),
            vec![format!(r#"hash "/tmp/a.txt" algorithm: {engine}"#)]
        );
    }
    let out = run(
        "Get-FileHash",
        vec![("Path", text("/tmp/a.txt")), ("Algorithm", text("SHA384"))],
        vec![],
    );
    assert!(out.failure.is_some());
}

#[test]
fn file_hash_error_of_the_engine_becomes_a_path_error() {
    let context = FakeContext::new();
    with_gateway(&context).fail(
        "hash",
        RuntimeError::new(
            "System.Management.Automation.ItemNotFoundException",
            "Cannot find path '/tmp/none' because it does not exist.",
        )
        .with_id("PathNotFound"),
    );
    let out = run_in(
        context,
        &registry(),
        "Get-FileHash",
        vec![("Path", text("/tmp/none"))],
        vec![],
    );
    assert_eq!(failure_of(&out).error_id, "PathNotFound");
}

#[test]
fn content_cmdlets_need_the_engine() {
    let mut context = FakeContext::new();
    context.gateway = None;
    let out = run_in(
        context,
        &registry(),
        "Get-Content",
        vec![("Path", text("/tmp/a.txt"))],
        vec![],
    );
    assert_eq!(failure_of(&out).error_id, "EngineUnavailable");
}

// ---------------------------------------------------------------- web cmdlets

fn answer_json(body: &str, content_type: &str) -> serde_json::Value {
    json!({
        "url": "https://x.test/api",
        "status": 200,
        "headers": {"content-type": content_type, "x-id": "7"},
        "body": body,
        "bytes": body.len(),
        "final_url": "https://x.test/api"
    })
}

fn web_context(answer: serde_json::Value) -> FakeContext {
    let context = FakeContext::new();
    with_gateway(&context).answer("http.request", vec![answer]);
    context
}

#[test]
fn rest_method_parses_json() {
    let context = web_context(answer_json(r#"{"a":1}"#, "application/json"));
    let out = run_in(
        context,
        &registry(),
        "Invoke-RestMethod",
        vec![("Uri", text("https://x.test/api"))],
        vec![],
    );
    no_failure(&out);
    assert_eq!(
        out.programs(),
        vec![r#"http.request "https://x.test/api" method: get"#]
    );
    assert_eq!(note(&out.output[0], "a"), Some(Value::Int64(1)));
}

#[test]
fn rest_method_enumerates_json_arrays() {
    let context = web_context(answer_json("[1,2,3]", "application/json; charset=utf-8"));
    let out = run_in(
        context,
        &registry(),
        "Invoke-RestMethod",
        vec![("Uri", text("https://x.test/api"))],
        vec![],
    );
    assert_eq!(
        out.output,
        vec![Value::Int64(1), Value::Int64(2), Value::Int64(3)]
    );
}

#[test]
fn rest_method_returns_text_for_other_types() {
    let context = web_context(answer_json("plain", "text/plain"));
    let out = run_in(
        context,
        &registry(),
        "Invoke-RestMethod",
        vec![("Uri", text("https://x.test/api"))],
        vec![],
    );
    assert_eq!(out.output, vec![Value::from("plain")]);
}

#[test]
fn rest_method_sets_the_status_and_header_variables() {
    let context = web_context(answer_json("{}", "application/json"));
    let out = run_in(
        context,
        &registry(),
        "Invoke-RestMethod",
        vec![
            ("Uri", text("https://x.test/api")),
            ("StatusCodeVariable", text("code")),
            ("ResponseHeadersVariable", text("hdr")),
        ],
        vec![],
    );
    assert_eq!(
        CallContext::get_variable(&out.context, "code"),
        Some(Value::Int32(200))
    );
    match CallContext::get_variable(&out.context, "hdr") {
        Some(Value::Hashtable(found)) => assert!(found.get_str("X-Id").is_some()),
        other => panic!("headers: {other:?}"),
    }
}

#[test]
fn web_request_builds_headers_method_and_body() {
    let context = web_context(answer_json("ok", "text/plain"));
    let headers = table(vec![("A", text("b"))]);
    let out = run_in(
        context,
        &registry(),
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/api")),
            ("Method", text("Post")),
            ("Headers", headers),
            ("ContentType", text("application/json")),
            ("Body", text(r#"{"a":1}"#)),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"http.request "https://x.test/api" method: post headers: {"A": "b", "Content-Type": "application/json"} body: "{\"a\":1}""#
        ]
    );
}

#[test]
fn web_request_form_encodes_a_hashtable_body() {
    let context = web_context(answer_json("ok", "text/plain"));
    let body = table(vec![("a", Value::Int32(1)), ("b", text("x y"))]);
    let out = run_in(
        context,
        &registry(),
        "Invoke-RestMethod",
        vec![
            ("Uri", text("https://x.test/api")),
            ("Method", text("Post")),
            ("Body", body),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"http.request "https://x.test/api" method: post headers: {"Content-Type": "application/x-www-form-urlencoded"} body: "a=1&b=x+y""#
        ]
    );
}

#[test]
fn web_request_options() {
    let context = web_context(answer_json("ok", "text/plain"));
    let out = run_in(
        context,
        &registry(),
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/api")),
            ("UserAgent", text("nurt")),
            ("TimeoutSec", Value::Int32(5)),
            ("SkipCertificateCheck", on()),
            ("MaximumRedirection", Value::Int32(0)),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"http.request "https://x.test/api" method: get headers: {"User-Agent": "nurt"} timeout: 5s verify_tls: false follow_redirects: false"#
        ]
    );
}

#[test]
fn web_request_bearer_and_basic_authentication() {
    let context = web_context(answer_json("ok", "text/plain"));
    let out = run_in(
        context,
        &registry(),
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/api")),
            ("Authentication", text("Bearer")),
            ("Token", secure_string("tok")),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"http.request "https://x.test/api" method: get headers: {"Authorization": "Bearer tok"}"#
        ]
    );
    let credential = object(vec![
        ("UserName", text("u")),
        ("Password", secure_string("p")),
    ]);
    let context = web_context(answer_json("ok", "text/plain"));
    let out = run_in(
        context,
        &registry(),
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/api")),
            ("Credential", credential),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![
            r#"http.request "https://x.test/api" method: get headers: {"Authorization": "Basic dTpw"}"#
        ]
    );
}

#[test]
fn web_request_response_object() {
    let context = web_context(answer_json("hello", "text/plain"));
    let mut out = run_in(
        context,
        &registry(),
        "Invoke-WebRequest",
        vec![("Uri", text("https://x.test/api"))],
        vec![],
    );
    let response = out.output[0].clone();
    assert_eq!(property(&mut out.context, &response, "StatusCode"), "200");
    assert_eq!(
        property(&mut out.context, &response, "StatusDescription"),
        "OK"
    );
    assert_eq!(property(&mut out.context, &response, "Content"), "hello");
    assert_eq!(
        property(&mut out.context, &response, "RawContent"),
        "HTTP/1.1 200 OK\nContent-Type: text/plain\nX-Id: 7\n\nhello"
    );
    assert_eq!(
        property(&mut out.context, &response, "RawContentLength"),
        "5"
    );
    match note(&response, "Headers") {
        Some(Value::Hashtable(found)) => assert!(found.get_str("Content-Type").is_some()),
        other => panic!("headers: {other:?}"),
    }
}

#[test]
fn web_request_http_errors() {
    let mut answer = answer_json("missing", "text/plain");
    answer["status"] = json!(404);
    let out = run_in(
        web_context(answer.clone()),
        &registry(),
        "Invoke-WebRequest",
        vec![("Uri", text("https://x.test/api"))],
        vec![],
    );
    let error = failure_of(&out);
    assert_eq!(
        error.exception_type,
        "Microsoft.PowerShell.Commands.HttpResponseException"
    );
    assert_eq!(
        error.message,
        "Response status code does not indicate success: 404 (Not Found)."
    );
    let mut out = run_in(
        web_context(answer),
        &registry(),
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/api")),
            ("SkipHttpErrorCheck", on()),
        ],
        vec![],
    );
    no_failure(&out);
    let response = out.output[0].clone();
    assert_eq!(property(&mut out.context, &response, "StatusCode"), "404");
}

#[test]
fn web_request_download_uses_http_download() {
    let out = run(
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/a.zip")),
            ("OutFile", text("/tmp/a.zip")),
        ],
        vec![],
    );
    no_failure(&out);
    assert_eq!(
        out.programs(),
        vec![r#"http.download "https://x.test/a.zip" "/tmp/a.zip""#]
    );
    assert!(out.output.is_empty());
}

#[test]
fn web_request_download_what_if_previews() {
    let mut context = FakeContext::new();
    context.whatif = true;
    let out = run_in(
        context,
        &registry(),
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/a.zip")),
            ("OutFile", text("/tmp/a.zip")),
        ],
        vec![],
    );
    assert!(out.calls()[0].preview);
}

#[test]
fn web_request_pass_thru_download_saves_through_the_request() {
    let context = web_context(answer_json("", "application/zip"));
    let out = run_in(
        context,
        &registry(),
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/api")),
            ("OutFile", text("/tmp/a.zip")),
            ("PassThru", on()),
        ],
        vec![],
    );
    assert_eq!(
        out.programs(),
        vec![r#"http.request "https://x.test/api" method: get save: "/tmp/a.zip""#]
    );
    assert_eq!(out.output.len(), 1);
}

#[test]
fn web_request_unsupported_options() {
    let out = run(
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/api")),
            ("Form", table(vec![("a", text("b"))])),
        ],
        vec![],
    );
    assert!(failure_of(&out).message.contains("-Form"));
    let out = run(
        "Invoke-WebRequest",
        vec![
            ("Uri", text("https://x.test/api")),
            ("Method", text("Merge")),
        ],
        vec![],
    );
    assert!(out.failure.is_some());
}

#[test]
fn web_request_what_if_sends_nothing() {
    let mut context = FakeContext::new();
    context.whatif = true;
    let out = run_in(
        context,
        &registry(),
        "Invoke-RestMethod",
        vec![("Uri", text("https://x.test/api"))],
        vec![],
    );
    assert!(out.programs().is_empty());
}

// ---------------------------------------------------------------- registration

#[test]
fn every_utility_cmdlet_is_registered_with_its_aliases() {
    let registry = registry();
    for name in [
        "Select-Object",
        "Sort-Object",
        "Group-Object",
        "Measure-Object",
        "Compare-Object",
        "Tee-Object",
        "Get-Unique",
        "ConvertTo-Json",
        "ConvertFrom-Json",
        "ConvertTo-Csv",
        "ConvertFrom-Csv",
        "Export-Csv",
        "Import-Csv",
        "ConvertTo-Xml",
        "Export-Clixml",
        "Import-Clixml",
        "ConvertFrom-StringData",
        "ConvertTo-Html",
        "ConvertFrom-Markdown",
        "Show-Markdown",
        "Select-String",
        "Get-Date",
        "Set-Date",
        "New-TimeSpan",
        "Get-Random",
        "New-Guid",
        "New-Object",
        "Get-FileHash",
        "Start-Sleep",
        "Read-Host",
        "Get-Host",
        "Get-Culture",
        "Get-UICulture",
        "Get-Uptime",
        "Join-String",
        "Get-Error",
        "Get-TypeData",
        "Update-TypeData",
        "Get-FormatData",
        "Invoke-RestMethod",
        "Invoke-WebRequest",
        "Out-File",
        "Set-Content",
        "Add-Content",
        "Clear-Content",
        "Get-Content",
        "ConvertTo-SecureString",
        "ConvertFrom-SecureString",
        "Get-ExecutionPolicy",
        "Set-ExecutionPolicy",
    ] {
        assert!(registry.get(name).is_some(), "{name} is not registered");
    }
    assert_eq!(registry.alias_target("select"), Some("Select-Object"));
    assert_eq!(registry.alias_target("group"), Some("Group-Object"));
    assert_eq!(registry.alias_target("measure"), Some("Measure-Object"));
    assert_eq!(registry.alias_target("gc"), Some("Get-Content"));
    assert_eq!(registry.alias_target("sls"), Some("Select-String"));
    assert_eq!(registry.alias_target("irm"), Some("Invoke-RestMethod"));
    assert_eq!(registry.alias_target("iwr"), Some("Invoke-WebRequest"));
    assert_eq!(registry.alias_target("sleep"), None);
    assert_eq!(registry.alias_target("sort"), None);
}

#[test]
fn windows_only_aliases_exist_on_windows() {
    let mut windows = nurt_ps_runtime::CommandRegistry::new();
    nurt_ps_cmdlets::register(&mut windows, nurt_ps_runtime::Platform::Windows);
    assert_eq!(windows.alias_target("sort"), Some("Sort-Object"));
    assert_eq!(windows.alias_target("sleep"), Some("Start-Sleep"));
    assert_eq!(windows.alias_target("tee"), Some("Tee-Object"));
    assert_eq!(windows.alias_target("compare"), Some("Compare-Object"));
    assert_eq!(windows.alias_target("cat"), Some("Get-Content"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
