// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-code/src/structural/tests/mod.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::services::{TextPosition, TextSpan};

use super::*;

fn span(start: u64, end: u64, line: u32, column: u32) -> TextSpan {
    TextSpan {
        bytes: ByteRange::new(start, end),
        start: TextPosition { line, column },
        end: TextPosition { line, column },
    }
}

#[test]
fn templates_split_into_text_and_metavariables() {
    assert_eq!(
        parse_template("f($A, $$$REST) $5 $x"),
        [
            Piece::Text("f("),
            Piece::Var("A"),
            Piece::Text(", "),
            Piece::Var("REST"),
            Piece::Text(") $5 $x"),
        ]
    );
    assert_eq!(parse_template("$$A"), [Piece::Text("$"), Piece::Var("A")]);
    assert_eq!(parse_template("$$$$A"), [Piece::Text("$"), Piece::Var("A")]);
    assert_eq!(parse_template("$"), [Piece::Text("$")]);
}

#[test]
fn indentation_is_stripped_only_as_far_as_the_line_has_it() {
    assert_eq!(strip_indent("        x", "    "), "    x");
    assert_eq!(strip_indent("  x", "    "), "x");
    assert_eq!(strip_indent("\tx", "\t"), "x");
}

#[test]
fn undefined_metavariables_are_replaced_by_nothing() {
    let found = SyntaxMatch {
        span: span(0, 1, 1, 1),
        node_kind: "identifier".to_owned(),
        text: "a".to_owned(),
        captures: Vec::new(),
    };
    assert_eq!(render_template(&found, "[$A]"), "[]");
}

#[test]
fn inferred_indentation_uses_the_closing_line_of_the_match() {
    let found = SyntaxMatch {
        span: span(4, 20, 2, 5),
        node_kind: "block".to_owned(),
        text: "{\n        x;\n    }".to_owned(),
        captures: Vec::new(),
    };
    let indents = MatchIndents { found: &found };
    assert_eq!(indents.of_match(), "    ");
    assert_eq!(indents.of_later_line(7), Some("        ".to_owned()));
    assert_eq!(indents.of_later_line(4), None);
    assert_eq!(render_template(&found, "a\nb"), "a\n    b");
}

fn found_at(source: &str, start: usize, end: usize, line: u32) -> SyntaxMatch {
    SyntaxMatch {
        span: span(start as u64, end as u64, line, 1),
        node_kind: "node".to_owned(),
        text: source[start..end].to_owned(),
        captures: Vec::new(),
    }
}

#[test]
fn matches_inside_or_overlapping_an_earlier_match_are_skipped() {
    let source = "abcdefgh";
    let found = [
        found_at(source, 4, 7, 1),
        found_at(source, 0, 5, 1),
        found_at(source, 1, 2, 1),
        found_at(source, 5, 8, 1),
    ];
    let edits = replacement_edits(source.as_bytes(), &found, "_");
    let ranges: Vec<(u64, u64)> = edits
        .iter()
        .map(|edit| (edit.bytes.start, edit.bytes.end))
        .collect();
    assert_eq!(ranges, [(0, 5), (5, 8)]);
    assert!(replacement_edits(source.as_bytes(), &[], "_").is_empty());
}

#[test]
fn captured_lines_keep_their_tab_indentation_relative_to_the_capture() {
    let source = "\tcall(\n\t\tfirst,\n\t\tsecond)\n";
    let start = 1;
    let end = source.find(')').unwrap() + 1;
    let arg_start = source.find("first").unwrap();
    let arg_end = source.find("second").unwrap() + "second".len();
    let mut found = found_at(source, start, end, 1);
    found.captures.push(SyntaxCapture {
        name: "ARGS".to_owned(),
        spans: vec![span(arg_start as u64, arg_end as u64, 2, 3)],
        text: source[arg_start..arg_end].to_owned(),
    });
    let edits = replacement_edits(source.as_bytes(), &[found], "wrapped(\n\t$ARGS\n)");
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].bytes, ByteRange::new(1, end as u64));
    assert_eq!(edits[0].text, "wrapped(\n\t\tfirst,\n\t\tsecond\n\t)");
}

#[test]
fn dominant_line_ending_decides_the_endings_of_the_replacement() {
    assert!(dominant_line_ending_is_crlf(b"a\r\nb\r\nc\n"));
    assert!(!dominant_line_ending_is_crlf(b"a\r\nb\nc\n"));
    assert!(!dominant_line_ending_is_crlf(b"a\nb\n"));
    assert!(!dominant_line_ending_is_crlf(b""));
    assert!(!dominant_line_ending_is_crlf(b"\n\r\n"));
    assert_eq!(to_crlf("a\nb\r\nc"), "a\r\nb\r\nc");
    let source = "x\r\ny\r\nabcdefgh\r\n";
    let start = source.find("abc").unwrap();
    let found = found_at(source, start, start + 3, 3);
    let edits = replacement_edits(source.as_bytes(), &[found], "p\nq");
    assert_eq!(edits[0].text, "p\r\nq");
    let lf = "x\ny\nabcdefgh\n";
    let found = found_at(lf, start - 2, start + 1, 3);
    let edits = replacement_edits(lf.as_bytes(), &[found], "p\nq");
    assert_eq!(edits[0].text, "p\nq");
}

#[test]
fn captured_text_keeps_multibyte_characters_and_carriage_returns() {
    let source = "  f(\"é\",\r\n    \"λ\")\r\n";
    let start = 2;
    let end = source.find(')').unwrap() + 1;
    let arg_start = source.find('"').unwrap();
    let arg_end = end - 1;
    let mut found = found_at(source, start, end, 1);
    found.captures.push(SyntaxCapture {
        name: "ARGS".to_owned(),
        spans: vec![span(arg_start as u64, arg_end as u64, 1, 5)],
        text: source[arg_start..arg_end].to_owned(),
    });
    let edits = replacement_edits(source.as_bytes(), &[found], "g($ARGS)");
    assert_eq!(edits[0].text, "g(\"é\",\r\n    \"λ\")");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
