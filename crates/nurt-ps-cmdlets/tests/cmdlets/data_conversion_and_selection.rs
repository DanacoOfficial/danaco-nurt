// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::tests::cmdlets::data_conversion_and_selection
// Responsibility:   Tests of the cmdlets that convert data (CSV, CLIXML, XML, HTML), select objects and draw random values.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
pub(super) fn csv_from_text_makes_objects_with_string_properties() {
    let mut out = run("ConvertFrom-Csv", vec![], strs(&["Name,Age", "a,1", "b,2"]));
    assert_eq!(out.output.len(), 2);
    let first = out.output[0].clone();
    assert_eq!(property(&mut out.context, &first, "Name"), "a");
    assert_eq!(note(&first, "Age"), Some(Value::from("1")));
}

#[test]
pub(super) fn csv_from_text_with_quotes_and_commas() {
    let mut out = run(
        "ConvertFrom-Csv",
        vec![],
        strs(&["Name,Note", "\"x\",\"a,\"\"b\"\"\""]),
    );
    let first = out.output[0].clone();
    assert_eq!(property(&mut out.context, &first, "Note"), "a,\"b\"");
}

#[test]
pub(super) fn csv_from_text_with_header_and_delimiter() {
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
pub(super) fn csv_export_writes_through_the_gateway() {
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
pub(super) fn csv_export_append_skips_the_header() {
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
pub(super) fn csv_export_what_if_runs_a_preview() {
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
pub(super) fn csv_import_reads_through_the_gateway() {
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
pub(super) fn csv_import_error_of_a_missing_file() {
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
pub(super) fn clixml_of_an_integer() {
    assert_eq!(
        to_clixml(&[Value::Int32(5)], 2),
        "<Objs Version=\"1.1.0.1\" xmlns=\"http://schemas.microsoft.com/powershell/2004/04\">\n  <I32>5</I32>\n</Objs>"
    );
}

#[test]
pub(super) fn clixml_escapes_text() {
    let document = to_clixml(&[text("a<b&c")], 2);
    assert!(document.contains("<S>a&lt;b&amp;c</S>"));
    let back = from_clixml(&document).expect("valid document");
    assert_eq!(back, vec![Value::from("a<b&c")]);
}

#[test]
pub(super) fn clixml_escapes_underscore_sequences() {
    let document = to_clixml(&[text("a_xb")], 2);
    assert!(document.contains("<S>a_x005F_xb</S>"));
    assert_eq!(
        from_clixml(&document).expect("valid"),
        vec![Value::from("a_xb")]
    );
}

#[test]
pub(super) fn clixml_of_a_custom_object() {
    let document = to_clixml(&[object(vec![("a", Value::Int32(1))])], 2);
    let expected = "<Objs Version=\"1.1.0.1\" xmlns=\"http://schemas.microsoft.com/powershell/2004/04\">\n  <Obj RefId=\"0\">\n    <TN RefId=\"0\"><T>System.Management.Automation.PSCustomObject</T><T>System.Object</T></TN>\n    <MS>\n      <I32 N=\"a\">1</I32>\n    </MS>\n  </Obj>\n</Objs>";
    assert_eq!(document, expected);
}

#[test]
pub(super) fn clixml_round_trip_of_objects_arrays_and_hashtables() {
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
pub(super) fn clixml_resolves_references() {
    let document = "<Objs Version=\"1.1.0.1\"><Obj RefId=\"0\"><MS><S N=\"a\">x</S></MS></Obj><Ref RefId=\"0\" /></Objs>";
    let values = from_clixml(document).expect("valid document");
    assert_eq!(values.len(), 2);
    assert_eq!(note(&values[1], "a"), Some(Value::from("x")));
}

#[test]
pub(super) fn clixml_rejects_other_documents() {
    assert!(from_clixml("<Foo />").is_err());
    assert!(from_clixml("<Objs><I32>x</I32></Objs>").is_err());
    assert!(from_clixml("<Objs>").is_err());
    let error = from_clixml("<Objs><Zzz /></Objs>").expect_err("unknown element");
    assert_eq!(error.exception_type, "System.Xml.XmlException");
}

#[test]
pub(super) fn clixml_deep_values_become_text_beyond_the_depth() {
    let deep = object(vec![(
        "a",
        object(vec![("b", object(vec![("c", Value::Int32(1))]))]),
    )]);
    let document = to_clixml(&[deep], 1);
    assert!(document.contains("<S N=\"b\">"));
}

#[test]
pub(super) fn export_clixml_writes_the_document() {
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
pub(super) fn import_clixml_reads_the_document() {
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
pub(super) fn convert_to_xml_as_stream_and_document() {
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
pub(super) fn string_data_to_hashtable() {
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
pub(super) fn string_data_with_a_delimiter_and_errors() {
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
pub(super) fn join_string_without_a_separator_concatenates() {
    let out = run("Join-String", vec![], ints(&[1, 2, 3]));
    assert_eq!(s(&out, 0), "123");
}

#[test]
pub(super) fn join_string_with_options() {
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
pub(super) fn html_table_fragment() {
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
pub(super) fn html_escapes_values_and_selects_properties() {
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
pub(super) fn html_list_mode() {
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
pub(super) fn html_document_has_title_and_body() {
    let mut out = run("ConvertTo-Html", vec![("Title", text("T"))], people());
    let lines = out.texts();
    assert!(lines.iter().any(|l| l == "<title>T</title>"));
    assert_eq!(lines.last().map(String::as_str), Some("</body></html>"));
}

#[test]
pub(super) fn markdown_to_html_object() {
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
pub(super) fn show_markdown_writes_plain_text() {
    let mut out = run(
        "Show-Markdown",
        vec![("InputObject", text("# Hi\n**b**"))],
        vec![],
    );
    assert_eq!(out.texts(), vec!["HI", "b"]);
}

// ---------------------------------------------------------------- Select-String

pub(super) fn lines_input() -> Vec<Value> {
    strs(&["foo bar", "baz", "FOO"])
}

#[test]
pub(super) fn select_string_matches_pipeline_lines_without_regard_to_case() {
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
pub(super) fn select_string_case_sensitive() {
    let out = run(
        "Select-String",
        vec![("Pattern", text("foo")), ("CaseSensitive", on())],
        lines_input(),
    );
    assert_eq!(out.output.len(), 1);
}

#[test]
pub(super) fn select_string_simple_match_is_literal() {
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
pub(super) fn select_string_not_match() {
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
pub(super) fn select_string_quiet_and_raw_and_list() {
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
pub(super) fn select_string_all_matches_and_groups() {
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
pub(super) fn select_string_context() {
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
pub(super) fn select_string_on_a_file_uses_the_search_command() {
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
pub(super) fn select_string_file_options_reach_the_command() {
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
pub(super) fn select_string_not_match_on_a_file_reads_the_content() {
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
pub(super) fn select_string_invalid_pattern() {
    let out = run("Select-String", vec![("Pattern", text("("))], strs(&["a"]));
    assert_eq!(failure_of(&out).error_id, "InvalidRegex");
}

// ---------------------------------------------------------------- dates

#[test]
pub(super) fn get_date_builds_a_date_from_parts() {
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
pub(super) fn get_date_rejects_impossible_dates() {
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
pub(super) fn get_date_formats_a_given_date() {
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
pub(super) fn get_date_uformat() {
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
pub(super) fn get_date_millisecond_and_as_utc() {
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
pub(super) fn get_date_without_parameters_is_now() {
    let out = run("Get-Date", vec![], vec![]);
    assert!(matches!(&out.output[0], Value::DateTime(_)));
}

#[test]
pub(super) fn new_timespan_from_parts_and_from_dates() {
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
pub(super) fn set_date_runs_clock_set() {
    let out = run(
        "Set-Date",
        vec![("Date", utc_date(2026, 12, 3, 10, 15, 30))],
        vec![],
    );
    no_failure(&out);
    assert_eq!(out.programs(), vec![r#"clock.set "2026-12-03T10:15:30Z""#]);
}

#[test]
pub(super) fn set_date_what_if_previews() {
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
pub(super) fn start_sleep_waits_and_writes_nothing() {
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

pub(super) fn drawn(out: &mut Outcome) -> Vec<i64> {
    out.texts()
        .iter()
        .map(|t| t.parse::<i64>().unwrap_or(-1))
        .collect()
}

#[test]
pub(super) fn random_numbers_stay_in_range() {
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
pub(super) fn random_with_a_seed_repeats() {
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
pub(super) fn random_single_value_range_and_errors() {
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
pub(super) fn random_doubles_and_default_numbers() {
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
pub(super) fn random_picks_from_input() {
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
pub(super) fn random_shuffle_keeps_every_item() {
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
pub(super) fn new_guid_makes_a_guid_text() {
    let out = run("New-Guid", vec![], vec![]);
    let guid = out.output[0].to_string();
    assert_eq!(guid.len(), 36);
    assert_eq!(guid.matches('-').count(), 4);
}

#[test]
pub(super) fn new_object_reports_an_unknown_type() {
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
pub(super) fn new_object_com_object_is_not_available() {
    let out = run(
        "New-Object",
        vec![("ComObject", text("Some.Application"))],
        vec![],
    );
    assert_eq!(failure_of(&out).nurt_code, Some("E_COM_UNSUPPORTED"));
}

// ---------------------------------------------------------------- host and session

#[test]
pub(super) fn read_host_reads_a_line() {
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
pub(super) fn read_host_as_secure_string() {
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
pub(super) fn get_host_reports_the_host() {
    let mut out = run("Get-Host", vec![], vec![]);
    let value = out.output[0].clone();
    assert_eq!(property(&mut out.context, &value, "Name"), "ConsoleHost");
    assert_eq!(property(&mut out.context, &value, "Version"), "7.5.0");
}

#[test]
pub(super) fn get_culture_is_en_us_by_default() {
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
pub(super) fn get_uptime_reads_the_host_record() {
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
pub(super) fn get_error_returns_the_newest_errors() {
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

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
