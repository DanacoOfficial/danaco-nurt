// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-langserver/src/semantic_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (semantic_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::catalog::tests::sample;

/// Absolute line, character, length, type and modifiers of each token.
fn decoded(text: &str, variant: Variant, encoding: Encoding) -> Vec<(u32, u32, u32, u32, u32)> {
    let mut line = 0;
    let mut character = 0;
    tokens(text, variant, encoding, &sample())
        .into_iter()
        .map(|token| {
            if token.delta_line > 0 {
                character = 0;
            }
            line += token.delta_line;
            character += token.delta_start;
            (
                line,
                character,
                token.length,
                token.token_type,
                token.token_modifiers_bitset,
            )
        })
        .collect()
}

#[test]
fn marks_the_words_of_the_constructs_as_keywords() {
    let text = "when exists \"/a\" {\n  break\n} otherwise {\n  each (find \"/b\") as f {\n    continue\n  }\n}\ndefine put(a: path) {\n  find @a\n}\n";
    let found = decoded(text, Variant::A, Encoding::Utf16);
    let keywords: Vec<(u32, u32, u32)> = found
        .iter()
        .filter(|token| token.3 == KEYWORD)
        .map(|token| (token.0, token.1, token.2))
        .collect();
    assert_eq!(
        keywords,
        [
            (0, 0, 4),
            (0, 5, 6),
            (1, 2, 5),
            (2, 2, 9),
            (3, 2, 4),
            (3, 19, 2),
            (4, 4, 8),
            (7, 0, 6),
        ]
    );
    assert!(found.contains(&(7, 7, 3, FUNCTION, DECLARATION)));
}

#[test]
fn declares_a_legend_with_standard_types() {
    let legend = legend();
    assert_eq!(legend.token_types.len(), TOKEN_TYPES.len());
    assert_eq!(legend.token_types[FUNCTION as usize].as_str(), "function");
    assert_eq!(legend.token_types[COMMENT as usize].as_str(), "comment");
    assert_eq!(legend.token_modifiers[0].as_str(), "declaration");
}

#[test]
fn classifies_commands_labels_literals_and_operators() {
    let text = "find \"/srv\" glob: \"*.go\" |> filter size > 1mb |> git.status";
    assert_eq!(
        decoded(text, Variant::A, Encoding::Utf16),
        [
            (0, 0, 4, FUNCTION, 0),
            (0, 5, 6, STRING, 0),
            (0, 12, 4, PARAMETER, 0),
            (0, 18, 6, STRING, 0),
            (0, 25, 2, OPERATOR, 0),
            (0, 28, 6, FUNCTION, 0),
            (0, 40, 1, OPERATOR, 0),
            (0, 42, 3, NUMBER, 0),
            (0, 46, 2, OPERATOR, 0),
            (0, 49, 10, FUNCTION, 0),
        ]
    );
}

#[test]
fn classifies_references_bindings_keywords_and_comments() {
    let text = "let big = find \"/a\" # all\n@big |> filter not hidden\n";
    assert_eq!(
        decoded(text, Variant::A, Encoding::Utf16),
        [
            (0, 0, 3, KEYWORD, 0),
            (0, 4, 3, VARIABLE, DECLARATION),
            (0, 8, 1, OPERATOR, 0),
            (0, 10, 4, FUNCTION, 0),
            (0, 15, 4, STRING, 0),
            (0, 20, 5, COMMENT, 0),
            (1, 0, 4, VARIABLE, 0),
            (1, 5, 2, OPERATOR, 0),
            (1, 8, 6, FUNCTION, 0),
            (1, 15, 3, KEYWORD, 0),
        ]
    );
}

#[test]
fn classifies_only_catalog_names_inside_parentheses() {
    let text = "verify (count) |> filter (size > 1)";
    let functions: Vec<(u32, u32)> = decoded(text, Variant::A, Encoding::Utf16)
        .into_iter()
        .filter(|token| token.3 == FUNCTION)
        .map(|token| (token.1, token.2))
        .collect();
    assert_eq!(functions, [(0, 6), (8, 5), (18, 6)]);
    let call = decoded("sort(size, order: desc)", Variant::B, Encoding::Utf16);
    assert_eq!(call[0], (0, 0, 4, FUNCTION, 0));
    assert_eq!(call[1], (0, 11, 5, PARAMETER, 0));
}

#[test]
fn splits_tokens_that_span_lines_and_measures_in_the_encoding() {
    let text = "count r#\"a\r\nb\u{1f600}\"#";
    let utf16 = decoded(text, Variant::A, Encoding::Utf16);
    assert_eq!(utf16[1], (0, 6, 4, STRING, 0));
    assert_eq!(utf16[2], (1, 0, 5, STRING, 0));
    let utf32 = decoded(text, Variant::A, Encoding::Utf32);
    assert_eq!(utf32[2], (1, 0, 4, STRING, 0));
    assert_eq!(line_parts("a\n\nb", 0..4), [0..1, 2..2, 3..4]);
}

#[test]
fn ignores_a_hash_in_rejected_text() {
    let text = "count \"a # b";
    let found = decoded(text, Variant::A, Encoding::Utf16);
    assert!(found.iter().all(|token| token.3 != COMMENT), "{found:?}");
    assert!(comments("# one\n# two", &[]).len() == 2);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
