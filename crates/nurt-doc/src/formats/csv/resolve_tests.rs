// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-doc/src/formats/csv/resolve_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (resolve_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::services::DocFormatId;

use super::*;
use crate::formats::csv::{CsvDocument, CsvOptions};

fn document(text: &str, header: bool) -> CsvDocument {
    let options = CsvOptions {
        header,
        delimiter: None,
    };
    CsvDocument::parse(text.as_bytes(), &DocFormatId::CSV, &options).unwrap()
}

fn targets(document: &CsvDocument, key: &str, access: Access) -> Result<Vec<Target>, Error> {
    resolve(
        &document.table,
        &document.tree,
        &KeyPath::parse(key).unwrap(),
        access,
    )
}

fn code(error: &Error) -> &str {
    error.code().as_str()
}

#[test]
fn root_key_addresses_the_table() {
    let document = document("id,name\n1,ann\n", true);
    let found = resolve(
        &document.table,
        &document.tree,
        &KeyPath::root(),
        Access::Read,
    )
    .unwrap();
    assert_eq!(found, [Target::Table]);
    assert_eq!(
        canonical_key(&document.table, Target::Table),
        KeyPath::root()
    );
}

#[test]
fn recursive_key_lists_rows_followed_by_their_cells() {
    let document = document("a,b\n1,2,3\n4\n", true);
    let found = targets(&document, "**", Access::Read).unwrap();
    assert_eq!(
        found,
        [
            Target::Row(0),
            Target::Cell { row: 0, column: 0 },
            Target::Cell { row: 0, column: 1 },
            Target::Cell { row: 0, column: 2 },
            Target::Row(1),
            Target::Cell { row: 1, column: 0 },
            Target::Cell { row: 1, column: 1 },
        ]
    );
}

#[test]
fn a_segment_after_the_recursive_one_selects_the_cells_of_a_column() {
    let document = document("id,name\n1,ann\n2,bob\n", true);
    let names = [
        Target::Cell { row: 0, column: 1 },
        Target::Cell { row: 1, column: 1 },
    ];
    assert_eq!(targets(&document, "**.name", Access::Read).unwrap(), names);
    assert_eq!(targets(&document, "**[-1]", Access::Read).unwrap(), names);
    assert_eq!(targets(&document, "**[1]", Access::Read).unwrap(), names);
    assert_eq!(targets(&document, "**[*]", Access::Read).unwrap().len(), 4);
    let error = targets(&document, "**.missing", Access::Read).unwrap_err();
    assert_eq!(code(&error), "E_KEY_NOT_FOUND");
}

#[test]
fn new_row_cells_use_the_header_width() {
    let document = document("id,name\n1,ann\n", true);
    assert_eq!(
        targets(&document, "[1].name", Access::Write).unwrap(),
        [Target::NewRowCell { column: 1 }]
    );
    assert_eq!(
        targets(&document, "[1][*]", Access::Write).unwrap(),
        [
            Target::NewRowCell { column: 0 },
            Target::NewRowCell { column: 1 }
        ]
    );
    let error = targets(&document, "[1]", Access::Read).unwrap_err();
    assert_eq!(code(&error), "E_KEY_NOT_FOUND");
    let error = targets(&document, "[+]", Access::Read).unwrap_err();
    assert_eq!(code(&error), "E_KEY_NOT_FOUND");
}

#[test]
fn cell_indexes_past_the_row_exist_only_for_writing() {
    let document = document("id,name\n1,ann\n", true);
    let error = targets(&document, "[0][5]", Access::Read).unwrap_err();
    assert_eq!(code(&error), "E_KEY_NOT_FOUND");
    assert_eq!(
        targets(&document, "[0][5]", Access::Write).unwrap(),
        [Target::Cell { row: 0, column: 5 }]
    );
    assert_eq!(
        targets(&document, "[0][-1]", Access::Read).unwrap(),
        [Target::Cell { row: 0, column: 1 }]
    );
    let error = targets(&document, "[0][-3]", Access::Read).unwrap_err();
    assert_eq!(code(&error), "E_KEY_NOT_FOUND");
    let error = targets(&document, "[-2]", Access::Read).unwrap_err();
    assert_eq!(code(&error), "E_KEY_NOT_FOUND");
}

#[test]
fn cell_indexes_beyond_the_column_limit_are_rejected() {
    let document = document("id,name\n1,ann\n", true);
    let last = MAX_COLUMNS - 1;
    assert_eq!(
        targets(&document, &format!("[0][{last}]"), Access::Write).unwrap(),
        [Target::Cell {
            row: 0,
            column: last
        }]
    );
    for key in [
        format!("[0][{MAX_COLUMNS}]"),
        "[0][99999999999]".to_owned(),
        "[1][99999999999]".to_owned(),
    ] {
        let error = targets(&document, &key, Access::Write).unwrap_err();
        assert_eq!(code(&error), "E_KEY_NOT_FOUND", "{key}");
    }
}

#[test]
fn filters_select_rows_of_a_large_table() {
    let mut text = String::from("id,name\n");
    for row in 0..2000 {
        text.push_str(&format!("{},n{row}\n", row % 2));
    }
    let document = document(&text, true);
    let found = targets(&document, "[?id == \"1\"]", Access::Read).unwrap();
    assert_eq!(found.len(), 1000);
    assert_eq!(found[0], Target::Row(1));
    assert_eq!(found[999], Target::Row(1999));
}

#[test]
fn rejects_segments_without_meaning_in_a_table() {
    let document = document("id,name\n1,ann\n", true);
    for key in ["[0][+]", "[0].**", "name", "[0].name.first"] {
        let error = targets(&document, key, Access::Write).unwrap_err();
        assert_eq!(code(&error), "E_KEY_CONFLICT", "{key}");
    }
    let error = targets(&document, "[0].missing", Access::Read).unwrap_err();
    assert_eq!(code(&error), "E_KEY_NOT_FOUND");
    assert!(error.to_string().contains("columns: id, name"), "{error}");
}

#[test]
fn names_require_a_header() {
    let document = document("1,ann\n", false);
    let error = targets(&document, "[0].name", Access::Read).unwrap_err();
    assert_eq!(code(&error), "E_KEY_NOT_FOUND");
    assert_eq!(
        targets(&document, "[0][1]", Access::Read).unwrap(),
        [Target::Cell { row: 0, column: 1 }]
    );
}

#[test]
fn filters_select_matching_rows() {
    let document = document("id,name\n1,ann\n2,bob\n1,cy\n", true);
    assert_eq!(
        targets(&document, "[?id == \"1\"].name", Access::Read).unwrap(),
        [
            Target::Cell { row: 0, column: 1 },
            Target::Cell { row: 2, column: 1 }
        ]
    );
}

#[test]
fn canonical_keys_name_unique_columns_and_index_the_rest() {
    let document = document("id,id,\n1,2,3\n", true);
    let table = &document.table;
    let key = |target| canonical_key(table, target).to_string();
    assert_eq!(key(Target::Row(0)), "[0]");
    assert_eq!(key(Target::Cell { row: 0, column: 0 }), "[0][0]");
    assert_eq!(key(Target::Cell { row: 0, column: 2 }), "[0][2]");
    assert_eq!(key(Target::NewRow), "[1]");
    assert_eq!(key(Target::NewRowCell { column: 1 }), "[1][1]");
    let named = CsvDocument::parse(
        b"id,name\n1,ann\n",
        &DocFormatId::CSV,
        &CsvOptions::default(),
    )
    .unwrap();
    assert_eq!(
        canonical_key(&named.table, Target::NewRowCell { column: 1 }).to_string(),
        "[1].name"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
