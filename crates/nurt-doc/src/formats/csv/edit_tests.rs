// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-doc/src/formats/csv/edit_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (edit_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn apply(bytes: &str, splices: &[Splice]) -> String {
    let mut sorted = splices.to_vec();
    sorted.sort_by_key(|splice| std::cmp::Reverse(splice.range.start));
    let mut text = bytes.to_owned();
    for splice in sorted {
        text.replace_range(splice.range, &splice.text);
    }
    text
}

fn table(text: &str) -> Table {
    Table::parse(text.as_bytes(), true, None, b',').unwrap()
}

fn key() -> KeyPath {
    KeyPath::root()
}

#[test]
fn cell_is_quoted_only_when_required() {
    let text = "a,b\n1,\"x\"\n";
    let table = table(text);
    let target = Target::Cell { row: 0, column: 1 };
    let plain = set(
        &table,
        text.as_bytes(),
        &key(),
        target,
        &Value::Text("y".into()),
    )
    .unwrap();
    assert_eq!(apply(text, &plain), "a,b\n1,y\n");
    let comma = set(
        &table,
        text.as_bytes(),
        &key(),
        target,
        &Value::Text("p,q".into()),
    )
    .unwrap();
    assert_eq!(apply(text, &comma), "a,b\n1,\"p,q\"\n");
    let quote = set(
        &table,
        text.as_bytes(),
        &key(),
        target,
        &Value::Text("say \"hi\"".into()),
    )
    .unwrap();
    assert_eq!(apply(text, &quote), "a,b\n1,\"say \"\"hi\"\"\"\n");
}

#[test]
fn same_value_changes_nothing() {
    let text = "a,b\n1,\"x\"\n";
    let table = table(text);
    let target = Target::Cell { row: 0, column: 1 };
    assert!(
        set(
            &table,
            text.as_bytes(),
            &key(),
            target,
            &Value::Text("x".into())
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn cell_past_the_end_of_a_short_row_extends_it() {
    let text = "a,b,c\n1\n";
    let table = table(text);
    let target = Target::Cell { row: 0, column: 2 };
    let splices = set(&table, text.as_bytes(), &key(), target, &Value::Int(3)).unwrap();
    assert_eq!(apply(text, &splices), "a,b,c\n1,,3\n");
}

#[test]
fn appended_row_follows_terminator_and_final_line_break() {
    let crlf = "a,b\r\n1,2\r\n\r\n";
    let table_crlf = table(crlf);
    let row = Value::List(vec![Value::Int(3), Value::Text("x y".into())]);
    let splices = set(&table_crlf, crlf.as_bytes(), &key(), Target::NewRow, &row).unwrap();
    assert_eq!(apply(crlf, &splices), "a,b\r\n1,2\r\n3,x y\r\n\r\n");
    let open = "a,b\n1,2";
    let table_open = table(open);
    let splices = set(&table_open, open.as_bytes(), &key(), Target::NewRow, &row).unwrap();
    assert_eq!(apply(open, &splices), "a,b\n1,2\n3,x y");
}

#[test]
fn row_map_is_written_in_column_order() {
    let text = "a,b\n1,2\n";
    let table = table(text);
    let mut fields = IndexMap::new();
    fields.insert("b".to_owned(), Value::Int(5));
    fields.insert("a".to_owned(), Value::Int(4));
    let splices = set(
        &table,
        text.as_bytes(),
        &key(),
        Target::NewRow,
        &Value::Map(fields),
    )
    .unwrap();
    assert_eq!(apply(text, &splices), "a,b\n1,2\n4,5\n");
}

#[test]
fn row_map_of_the_current_value_changes_nothing() {
    for text in ["a,b,c\n1\n1,2\n1,2,3,4\n", "a,a,,b\n1,2,3,4\n1\n"] {
        let table = table(text);
        for (row, record) in table.rows().iter().enumerate() {
            let value = table.row_value(record);
            let splices = set(&table, text.as_bytes(), &key(), Target::Row(row), &value).unwrap();
            assert!(splices.is_empty(), "{text:?} [{row}]: {splices:?}");
        }
    }
}

#[test]
fn map_with_unknown_column_is_rejected() {
    let text = "a,b\n1,2\n";
    let table = table(text);
    let mut fields = IndexMap::new();
    fields.insert("c".to_owned(), Value::Int(5));
    let error = set(
        &table,
        text.as_bytes(),
        &key(),
        Target::Row(0),
        &Value::Map(fields),
    )
    .unwrap_err();
    assert_eq!(error.code().as_str(), "E_KEY_NOT_FOUND");
}

#[test]
fn empty_table_with_header_gets_header_from_map() {
    let text = "";
    let table = table(text);
    let mut fields = IndexMap::new();
    fields.insert("id".to_owned(), Value::Int(1));
    let splices = set(
        &table,
        text.as_bytes(),
        &key(),
        Target::NewRow,
        &Value::Map(fields),
    )
    .unwrap();
    assert_eq!(apply(text, &splices), "id\n1\n");
}

#[test]
fn removing_rows_takes_their_terminator() {
    let text = "a\n1\n2";
    let table = table(text);
    let first = remove(&table, text.as_bytes(), &key(), Target::Row(0)).unwrap();
    assert_eq!(apply(text, &first), "a\n2");
    let last = remove(&table, text.as_bytes(), &key(), Target::Row(1)).unwrap();
    assert_eq!(apply(text, &last), "a\n1");
}

#[test]
fn removing_a_cell_empties_it_and_sole_cell_stays_a_record() {
    let text = "a,b\n1,2\nx\n";
    let table = table(text);
    let cell = remove(
        &table,
        text.as_bytes(),
        &key(),
        Target::Cell { row: 0, column: 0 },
    )
    .unwrap();
    assert_eq!(apply(text, &cell), "a,b\n,2\nx\n");
    let sole = remove(
        &table,
        text.as_bytes(),
        &key(),
        Target::Cell { row: 1, column: 0 },
    )
    .unwrap();
    assert_eq!(apply(text, &sole), "a,b\n1,2\n\"\"\n");
}

#[test]
fn row_list_shrinks_and_grows_the_row() {
    let text = "a,b,c\n1,2,3\n";
    let table = table(text);
    let shorter = Value::List(vec![Value::Int(1)]);
    let splices = set(&table, text.as_bytes(), &key(), Target::Row(0), &shorter).unwrap();
    assert_eq!(apply(text, &splices), "a,b,c\n1\n");
    let longer = Value::List((1..=4).map(Value::Int).collect());
    let splices = set(&table, text.as_bytes(), &key(), Target::Row(0), &longer).unwrap();
    assert_eq!(apply(text, &splices), "a,b,c\n1,2,3,4\n");
}

#[test]
fn quote_all_files_quote_new_cells() {
    let text = "\"a\",\"b\"\n\"1\",\"2\"\n";
    let table = table(text);
    let splices = set(
        &table,
        text.as_bytes(),
        &key(),
        Target::Cell { row: 0, column: 0 },
        &Value::Int(7),
    )
    .unwrap();
    assert_eq!(apply(text, &splices), "\"a\",\"b\"\n\"7\",\"2\"\n");
}

#[test]
fn whole_table_and_nested_values_are_rejected() {
    let text = "a\n1\n";
    let table = table(text);
    let error = set(&table, text.as_bytes(), &key(), Target::Table, &Value::Null).unwrap_err();
    assert_eq!(error.code().as_str(), "E_KEY_CONFLICT");
    let nested = Value::List(vec![]);
    let error = set(
        &table,
        text.as_bytes(),
        &key(),
        Target::Cell { row: 0, column: 0 },
        &nested,
    )
    .unwrap_err();
    assert_eq!(error.code().as_str(), "E_TYPE");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
