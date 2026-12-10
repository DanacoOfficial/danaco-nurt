// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::tests::cmdlets
// Responsibility:   Behaviour of the utility, provider and management cmdlets on objects and on the programs they build.
// Dependencies:     nurt_ps_cmdlets, nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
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

#[path = "cmdlets/data_conversion_and_selection.rs"]
mod data_conversion_and_selection;
#[path = "cmdlets/content_and_web_cmdlets.rs"]
mod content_and_web_cmdlets;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
