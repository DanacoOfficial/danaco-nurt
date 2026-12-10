// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-code/src/spans/tests/mod.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn kinds_of_comments_and_strings_are_recognized() {
    for kind in [
        "line_comment",
        "block_comment",
        "Comment",
        "string_literal",
        "raw_string_literal",
        "template_string",
        "interpreted_string_literal",
        "double_quote_scalar",
        "heredoc_body",
        "char_literal",
    ] {
        assert!(class_of_kind(kind).is_some(), "{kind}");
    }
    for kind in [
        "identifier",
        "call_expression",
        "string_content_x",
        "plain_scalar",
    ] {
        assert!(class_of_kind(kind).is_none(), "{kind}");
    }
}

#[test]
fn class_at_finds_the_span_of_an_offset() {
    let spans = [
        ClassifiedSpan {
            bytes: ByteRange::new(2, 4),
            class: SpanClass::String,
        },
        ClassifiedSpan {
            bytes: ByteRange::new(6, 9),
            class: SpanClass::Comment,
        },
    ];
    assert_eq!(class_at(&spans, 0), SpanClass::Code);
    assert_eq!(class_at(&spans, 3), SpanClass::String);
    assert_eq!(class_at(&spans, 4), SpanClass::Code);
    assert_eq!(class_at(&spans, 8), SpanClass::Comment);
}

/// Depth of the nesting that would overflow the stack of a test thread
/// in a walk by recursion.
const DEEP: usize = 300_000;

fn parse(language: tree_sitter::Language, source: &[u8]) -> Tree {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).unwrap();
    parser.parse(source, None).unwrap()
}

#[test]
fn deeply_nested_source_is_classified_without_recursion() {
    let source = format!("{}1{}", "[".repeat(DEEP), "]".repeat(DEEP));
    let tree = parse(tree_sitter_json::LANGUAGE.into(), source.as_bytes());
    assert!(classify_spans(&tree).is_empty());
    let tokens = tokens(&tree);
    assert_eq!(tokens.len(), 2 * DEEP + 1);
    assert_eq!(tokens[DEEP].kind, "number");
    assert_eq!(
        tokens[DEEP].bytes,
        ByteRange::new(DEEP as u64, DEEP as u64 + 1)
    );
}

#[test]
fn comments_and_strings_are_found_in_source_order() {
    let source = b"let a = \"x\"; // note\nlet b = 'c'; /* block */\n";
    let tree = parse(tree_sitter_rust::LANGUAGE.into(), source);
    let spans = classify_spans(&tree);
    let found: Vec<(SpanClass, &[u8])> = spans
        .iter()
        .map(|span| {
            let range = num_traits::AsPrimitive::<usize>::as_(span.bytes.start)
                ..num_traits::AsPrimitive::<usize>::as_(span.bytes.end);
            (span.class, &source[range])
        })
        .collect();
    assert_eq!(
        found,
        [
            (SpanClass::String, &b"\"x\""[..]),
            (SpanClass::Comment, &b"// note"[..]),
            (SpanClass::String, &b"'c'"[..]),
            (SpanClass::Comment, &b"/* block */"[..]),
        ]
    );
}

#[test]
fn interpolations_of_a_template_string_are_code_with_their_own_strings() {
    let source = b"const a = `x ${f(\"in\")} y`;\n";
    let tree = parse(tree_sitter_javascript::LANGUAGE.into(), source);
    let spans = classify_spans(&tree);
    let text: Vec<&[u8]> = spans
        .iter()
        .map(|span| {
            &source[num_traits::AsPrimitive::<usize>::as_(span.bytes.start)
                ..num_traits::AsPrimitive::<usize>::as_(span.bytes.end)]
        })
        .collect();
    assert_eq!(text, [&b"`x "[..], &b"\"in\""[..], &b" y`"[..]]);
    assert_eq!(spans[0].class, SpanClass::String);
    assert_eq!(class_at(&spans, 14), SpanClass::Code);
}

/// Texts of the strings and comments of PHP source.
fn php_spans(source: &str) -> Vec<(SpanClass, String)> {
    let tree = parse(tree_sitter_php::LANGUAGE_PHP.into(), source.as_bytes());
    classify_spans(&tree)
        .iter()
        .map(|span| {
            let range = num_traits::AsPrimitive::<usize>::as_(span.bytes.start)
                ..num_traits::AsPrimitive::<usize>::as_(span.bytes.end);
            (span.class, source[range].to_owned())
        })
        .collect()
}

#[test]
fn php_variables_and_expressions_in_double_quoted_strings_are_code() {
    let source = "<?php\n$a = \"x $b y {$c['k']} z $d->e\"; // done\n";
    let spans = php_spans(source);
    let strings: Vec<&str> = spans
        .iter()
        .filter(|(class, _)| *class == SpanClass::String)
        .map(|(_, text)| text.as_str())
        .collect();
    assert_eq!(strings[0], "\"x ");
    assert!(strings.contains(&" y {"), "{strings:?}");
    assert!(strings.contains(&"'k'"), "{strings:?}");
    assert!(strings.contains(&"} z "), "{strings:?}");
    for variable in ["$b", "$c", "$d"] {
        assert!(
            strings.iter().all(|text| !text.contains(variable)),
            "{variable} in {strings:?}"
        );
    }
    assert!(spans.contains(&(SpanClass::Comment, "// done".to_owned())));
}

#[test]
fn php_heredoc_interpolations_are_code_and_nowdoc_is_text() {
    let source = "<?php\n$a = <<<EOT\nhello $name and {$obj->x}\nEOT;\n$b = <<<'RAW'\nno $interpolation\nRAW;\n";
    let spans = php_spans(source);
    let start_of = |needle: &str| source.find(needle).unwrap();
    let class_of = |needle: &str| {
        let at = start_of(needle) as u64;
        let tree = parse(tree_sitter_php::LANGUAGE_PHP.into(), source.as_bytes());
        class_at(&classify_spans(&tree), at)
    };
    assert_eq!(class_of("hello"), SpanClass::String);
    assert_eq!(class_of("$name"), SpanClass::Code);
    assert_eq!(class_of("$obj"), SpanClass::Code);
    assert_eq!(class_of("no $interpolation"), SpanClass::String);
    assert_eq!(class_of("$interpolation"), SpanClass::String);
    assert!(spans.iter().all(|(_, text)| !text.contains("$name")));
}

#[test]
fn php_shell_command_text_is_a_string_with_code_holes() {
    let source = "<?php\n$o = `ls $dir`;\n";
    let spans = php_spans(source);
    assert!(
        spans
            .iter()
            .any(|(class, text)| *class == SpanClass::String && text.starts_with("`ls "))
    );
    assert!(spans.iter().all(|(_, text)| !text.contains("$dir")));
}

#[test]
fn line_index_reports_lines_and_indentation() {
    let index = LineIndex::new(b"a\r\n\tb c\nlast");
    assert_eq!(index.line_text(0), "a");
    assert_eq!(index.indentation(5), "\t");
    assert_eq!(index.position(100).line, 3);
    assert_eq!(index.span(3, 4).start.column, 1);
}

#[test]
fn line_index_counts_scalar_values_in_multibyte_lines_with_crlf() {
    let source = "é\nλx\r\n".as_bytes();
    let index = LineIndex::new(source);
    let at = |offset| {
        let position = index.position(offset);
        (position.line, position.column)
    };
    assert_eq!(at(0), (1, 1));
    assert_eq!(at(2), (1, 2));
    assert_eq!(at(3), (2, 1));
    assert_eq!(at(5), (2, 2));
    assert_eq!(at(6), (2, 3));
    assert_eq!(at(8), (3, 1));
    assert_eq!(at(99), (3, 1));
    assert_eq!(index.line_text(0), "é");
    assert_eq!(index.line_text(4), "λx");
    assert_eq!(index.line_text(8), "");
    let span = index.span(3, 6);
    assert_eq!((span.start.column, span.end.column), (1, 3));
}

#[test]
fn line_index_of_empty_text_has_one_empty_line() {
    let index = LineIndex::new(b"");
    let position = index.position(10);
    assert_eq!((position.line, position.column), (1, 1));
    assert_eq!(index.line_text(10), "");
    assert_eq!(index.indentation(0), "");
}

#[test]
fn indentation_is_the_leading_spaces_and_tabs_of_the_line() {
    let index = LineIndex::new(b"  \tx\n\ty\nz\n   \n");
    assert_eq!(index.indentation(0), "  \t");
    assert_eq!(index.indentation(6), "\t");
    assert_eq!(index.indentation(9), "");
    assert_eq!(index.indentation(11), "   ");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
