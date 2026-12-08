// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/src/normalize/positions_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (positions_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn identity_maps_every_offset_to_itself() {
    let map = PositionMap::identity(4);
    for offset in 0..=4 {
        assert_eq!(map.to_original(offset), offset);
    }
}

#[test]
fn replacement_maps_inner_offsets_to_its_source_start() {
    let (text, map) = apply_edits("ab\u{a0}cd", &[Edit::new(2..4, " ")]);
    assert_eq!(text, "ab cd");
    assert_eq!(map.to_original(2), 2);
    assert_eq!(map.to_original(3), 4);
    assert_eq!(map.to_original(4), 5);
    assert_eq!(map.range_to_original(2..3), 2..4);
}

#[test]
fn deletion_keeps_following_offsets_in_place() {
    let (text, map) = apply_edits("fi\u{200b}nd", &[Edit::new(2..5, "")]);
    assert_eq!(text, "find");
    assert_eq!(map.to_original(2), 5);
    assert_eq!(map.range_to_original(0..4), 0..7);
}

#[test]
fn composed_maps_reach_the_text_as_written() {
    let (first, first_map) = apply_edits("a\u{a0}'x'", &[Edit::new(1..3, " ")]);
    assert_eq!(first, "a 'x'");
    let (second, second_map) = apply_edits(&first, &[Edit::new(2..5, "\"x\"")]);
    assert_eq!(second, "a \"x\"");
    let map = first_map.then(&second_map);
    assert_eq!(map.range_to_original(2..5), 3..6);
    assert_eq!(map.original_len(), 6);
    assert_eq!(map.corrected_len(), 5);
}

#[test]
fn insertion_maps_to_an_empty_source_range() {
    let (text, map) = apply_edits("(a", &[Edit::new(2..2, ")")]);
    assert_eq!(text, "(a)");
    assert_eq!(map.range_to_original(2..3), 2..2);
}

#[test]
fn offsets_past_the_end_map_to_the_end() {
    let (_, map) = apply_edits("ab\u{a0}cd", &[Edit::new(2..4, " ")]);
    assert_eq!(map.to_original(99), 6);
    assert_eq!(map.corrected_len(), 5);
    assert_eq!(map.original_len(), 6);
    assert_eq!(PositionMap::identity(0).to_original(3), 0);
}

#[test]
fn line_index_handles_crlf_and_positions_past_the_end() {
    let index = LineIndex::new("ab\r\ncd");
    let position = index.position(4..5);
    assert_eq!(
        (position.line, position.column, position.length),
        (2, 1, Some(1))
    );
    let past = index.position(100..200);
    assert_eq!((past.line, past.column, past.length), (2, 3, Some(0)));
    let empty = LineIndex::new("");
    assert_eq!(empty.position(0..0).column, 1);
}

#[test]
fn line_index_counts_multibyte_characters_and_floors_to_a_boundary() {
    let text = "ñüéw x";
    let index = LineIndex::new(text);
    assert_eq!(index.position(8..9).column, 6);
    let inside = index.position(1..3);
    assert_eq!((inside.line, inside.column), (1, 1));
}

#[test]
fn positions_count_characters_and_skip_byte_order_mark() {
    let text = "\u{feff}αβγδεζ x\nb";
    let index = LineIndex::new(text);
    let x = text.find('x').unwrap_or_default();
    assert_eq!(
        index.position(x..x + 1),
        TextPosition {
            line: 1,
            column: 8,
            length: Some(1)
        }
    );
    let b = text.len() - 1;
    let position = index.position(b..b + 1);
    assert_eq!((position.line, position.column), (2, 1));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
