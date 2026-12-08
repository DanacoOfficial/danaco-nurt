// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/src/bash/awk_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (awk_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn print_lists() {
    assert_eq!(
        parse_program("{print $2}"),
        Some(Program {
            regex: None,
            condition: None,
            fields: vec![2]
        })
    );
    assert_eq!(
        parse_program("{ print $1, $3 }").map(|p| p.fields),
        Some(vec![1, 3])
    );
    assert_eq!(parse_program("{print}").map(|p| p.fields), Some(vec![0]));
    assert_eq!(parse_program("{print $NF}"), None);
    assert_eq!(parse_program("{printf $1}"), None);
    assert_eq!(parse_program("{sum += $1}"), None);
    assert_eq!(parse_program(""), None);
}

#[test]
fn patterns_and_conditions() {
    let program = parse_program("/error/ {print $1}").unwrap();
    assert_eq!(program.regex.as_deref(), Some("error"));
    let filtered = parse_program("$3 >= 100 {print $1}").unwrap();
    assert_eq!(
        filtered.condition,
        Some(Condition {
            field: 3,
            op: BinOp::Ge,
            value: Expr::Int { v: 100, span: None }
        })
    );
    let text = parse_program("$1 == \"GET\"").unwrap();
    assert_eq!(text.fields, vec![0]);
    assert_eq!(
        text.condition.unwrap().value,
        Expr::Text {
            v: "GET".to_owned(),
            span: None
        }
    );
    assert_eq!(parse_program("$0 > 1"), None);
    assert_eq!(parse_program("$1 > x"), None);
    assert_eq!(parse_program("/x"), None);
}

#[test]
fn awk_fields_are_cells_of_the_row_record() {
    assert_eq!(
        cell(3),
        Expr::Field {
            name: "f3".to_owned(),
            of: Some(Box::new(Expr::Ident {
                v: "cells".to_owned(),
                span: None
            })),
            span: None
        }
    );
}

#[test]
fn line_programs_select_one_line() {
    assert_eq!(line_program("NR==5"), Some(5));
    assert_eq!(line_program(" NR == 12 "), Some(12));
    assert_eq!(line_program("NR==0"), None);
    assert_eq!(line_program("NR==x"), None);
    assert_eq!(line_program("NR=="), None);
    assert_eq!(line_program("NR==99999999999999999999"), None);
    assert_eq!(line_program("{print}"), None);
}

#[test]
fn programs_with_multibyte_text_do_not_panic() {
    assert_eq!(
        parse_program("/żółć/ {print $1}").unwrap().regex.as_deref(),
        Some("żółć")
    );
    assert_eq!(parse_program("$1 == \"ą\"").unwrap().fields, vec![0]);
    assert_eq!(parse_program("ż"), None);
    assert_eq!(parse_program("$1 > ł"), None);
    assert_eq!(parse_program("{print $1,}"), None);
}

#[test]
fn separators() {
    assert_eq!(
        delimiter(None),
        Expr::Regex {
            v: r"\s+".to_owned(),
            flags: String::new(),
            span: None
        }
    );
    assert_eq!(
        delimiter(Some(",")),
        Expr::Text {
            v: ",".to_owned(),
            span: None
        }
    );
    assert_eq!(
        delimiter(Some("\\t")),
        Expr::Text {
            v: "\t".to_owned(),
            span: None
        }
    );
    assert_eq!(
        delimiter(Some("[,;]")),
        Expr::Regex {
            v: "[,;]".to_owned(),
            flags: String::new(),
            span: None
        }
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
