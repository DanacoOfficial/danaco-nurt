// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::lexer::tests
// Responsibility:   Tests of lexer.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::{
    Mode, Tokenizer, lex_number, negate_constant, number_from_word, tokenize,
    unescape_expandable,
};
use crate::literal::Constant;
use crate::token::{Redirection, RedirectionStream, Token, TokenKind, TokenValue};

/// Returns the tokens of the source for the tests.
fn tokens_of(source: &str) -> Vec<Token> {
    tokenize(source).0
}

/// Returns the kinds of the tokens of the source for the tests.
fn kinds(source: &str) -> Vec<TokenKind> {
    tokens_of(source).iter().map(|token| token.kind).collect()
}

/// Returns the constant of the number text for the tests.
fn number(text: &str) -> Option<Constant> {
    lex_number(text).and_then(|lexed| lexed.value)
}

/// Returns the text and the nested tokens of an expandable string for the tests.
fn expandable(token: Option<&Token>) -> (String, Vec<Token>) {
    match token.map(|t| &t.value) {
        Some(TokenValue::Expandable { value, nested }) => (value.clone(), nested.clone()),
        _ => (String::new(), Vec::new()),
    }
}

/// Covers the case: command with parameter and argument.
#[test]
fn command_with_parameter_and_argument() {
    let tokens = tokens_of("Get-ChildItem -Path foo.txt");
    let kinds: Vec<TokenKind> = tokens.iter().map(|t| t.kind).collect();
    assert_eq!(
        kinds,
        vec![
            TokenKind::Generic,
            TokenKind::Parameter,
            TokenKind::Generic,
            TokenKind::EndOfInput
        ]
    );
    assert_eq!(
        tokens[0].value,
        TokenValue::Text("Get-ChildItem".to_owned())
    );
    assert_eq!(
        tokens[1].value,
        TokenValue::Parameter {
            name: "Path".to_owned(),
            uses_colon: false
        }
    );
    assert!(tokens[1].flags.command_mode);
    assert!(tokens[1].flags.preceded_by_space);
}

/// Covers the case: parameter with colon takes the colon.
#[test]
fn parameter_with_colon_takes_the_colon() {
    let tokens = tokens_of("Get-Item -Name:x");
    assert_eq!(tokens[1].text, "-Name:");
    assert_eq!(
        tokens[1].value,
        TokenValue::Parameter {
            name: "Name".to_owned(),
            uses_colon: true
        }
    );
    assert_eq!(tokens[2].text, "x");
}

/// Covers the case: assignment and arithmetic.
#[test]
fn assignment_and_arithmetic() {
    assert_eq!(
        kinds("$x = 1 + 2"),
        vec![
            TokenKind::Variable,
            TokenKind::Equals,
            TokenKind::Number,
            TokenKind::Plus,
            TokenKind::Number,
            TokenKind::EndOfInput
        ]
    );
}

/// Covers the case: dash words are operators in expressions.
#[test]
fn dash_words_are_operators_in_expressions() {
    assert_eq!(
        kinds("1 -eq 2 -and 3 -ne 4"),
        vec![
            TokenKind::Number,
            TokenKind::Ieq,
            TokenKind::Number,
            TokenKind::And,
            TokenKind::Number,
            TokenKind::Ine,
            TokenKind::Number,
            TokenKind::EndOfInput
        ]
    );
    assert_eq!(
        kinds("'a b' -split ' '"),
        vec![
            TokenKind::StringLiteral,
            TokenKind::Isplit,
            TokenKind::StringLiteral,
            TokenKind::EndOfInput
        ]
    );
}

/// Covers the case: the same text depends on the mode.
#[test]
fn the_same_text_depends_on_the_mode() {
    let mut command = Tokenizer::new("-eq");
    assert_eq!(command.scan(Mode::Command).kind, TokenKind::Parameter);
    let mut expression = Tokenizer::new("-eq");
    assert_eq!(expression.scan(Mode::Expression).kind, TokenKind::Ieq);
    let mut statement = Tokenizer::new("if");
    assert_eq!(statement.scan(Mode::Statement).kind, TokenKind::If);
    let mut member = Tokenizer::new("if");
    assert_eq!(member.scan(Mode::Member).kind, TokenKind::Identifier);
    let mut argument = Tokenizer::new("if");
    assert_eq!(argument.scan(Mode::Command).kind, TokenKind::Generic);
}

#[test]
#[allow(
    clippy::cognitive_complexity,
    reason = "the function handles the cases of the syntax or of the command one after another"
)]
/// Checks that number literals get the types that PowerShell assigns.
fn number_types_follow_powershell() {
    assert_eq!(number("42"), Some(Constant::Int32(42)));
    assert_eq!(number("0x1F"), Some(Constant::Int32(31)));
    assert_eq!(number("0xFFFFFFFF"), Some(Constant::Int32(-1)));
    assert_eq!(number("0b101"), Some(Constant::Int32(5)));
    assert_eq!(number("1kb"), Some(Constant::Int32(1024)));
    assert_eq!(number("2mb"), Some(Constant::Int32(2_097_152)));
    assert_eq!(number("3gb"), Some(Constant::Int64(3_221_225_472)));
    assert_eq!(number("2147483648"), Some(Constant::Int64(2_147_483_648)));
    assert_eq!(number("1.5"), Some(Constant::Double(1.5)));
    assert_eq!(number(".5"), Some(Constant::Double(0.5)));
    assert_eq!(number("1e3"), Some(Constant::Double(1000.0)));
    assert_eq!(number("1.5d"), Some(Constant::Decimal("1.5".to_owned())));
    assert_eq!(number("1.50d"), Some(Constant::Decimal("1.50".to_owned())));
    assert_eq!(number("1d"), Some(Constant::Decimal("1".to_owned())));
    assert_eq!(number("10n"), Some(Constant::BigInt("10".to_owned())));
    assert_eq!(number("5u"), Some(Constant::UInt32(5)));
    assert_eq!(number("7ul"), Some(Constant::UInt64(7)));
    assert_eq!(number("1y"), Some(Constant::SByte(1)));
    assert_eq!(number("255uy"), Some(Constant::Byte(255)));
    assert_eq!(number("5s"), Some(Constant::Int16(5)));
    assert_eq!(number("5us"), Some(Constant::UInt16(5)));
    assert_eq!(number("10l"), Some(Constant::Int64(10)));
}

/// Covers the case: invalid numbers have no value.
#[test]
fn invalid_numbers_have_no_value() {
    assert_eq!(number("256uy"), None);
    assert_eq!(number("1.5l"), None);
    assert_eq!(lex_number("abc").map(|n| n.len), None);
    assert_eq!(lex_number("1..5").map(|n| n.len), Some(1));
    assert_eq!(lex_number("1abc").map(|n| n.glued), Some(true));
    assert_eq!(lex_number("12 ").map(|n| n.glued), Some(false));
}

/// Covers the case: negation retypes the smallest int.
#[test]
fn negation_retypes_the_smallest_int() {
    assert_eq!(
        negate_constant(&Constant::Int64(2_147_483_648)),
        Some(Constant::Int32(i32::MIN))
    );
    assert_eq!(
        negate_constant(&Constant::Int32(5)),
        Some(Constant::Int32(-5))
    );
    assert_eq!(
        negate_constant(&Constant::Double(1.5)),
        Some(Constant::Double(-1.5))
    );
    assert_eq!(number_from_word("-3"), Some(Constant::Int32(-3)));
    assert_eq!(number_from_word("5x"), None);
}

/// Covers the case: command arguments that spell numbers are numbers.
#[test]
fn command_arguments_that_spell_numbers_are_numbers() {
    let tokens = tokens_of("foo 5 -3 abc");
    let kinds: Vec<TokenKind> = tokens.iter().map(|t| t.kind).collect();
    assert_eq!(
        kinds,
        vec![
            TokenKind::Generic,
            TokenKind::Number,
            TokenKind::Number,
            TokenKind::Generic,
            TokenKind::EndOfInput
        ]
    );
    assert_eq!(tokens[2].value, TokenValue::Number(Constant::Int32(-3)));
}

/// Covers the case: single quoted strings double the quote.
#[test]
fn single_quoted_strings_double_the_quote() {
    let tokens = tokens_of("'it''s'");
    assert_eq!(tokens[0].kind, TokenKind::StringLiteral);
    assert_eq!(tokens[0].value, TokenValue::Text("it's".to_owned()));
}

/// Covers the case: typographic quotes and dashes act as ascii.
#[test]
fn typographic_quotes_and_dashes_act_as_ascii() {
    let tokens = tokens_of("\u{2018}a\u{2019}");
    assert_eq!(tokens[0].value, TokenValue::Text("a".to_owned()));
    assert_eq!(
        kinds("1 \u{2013}eq 2"),
        vec![
            TokenKind::Number,
            TokenKind::Ieq,
            TokenKind::Number,
            TokenKind::EndOfInput
        ]
    );
}

/// Covers the case: double quoted strings resolve escapes.
#[test]
fn double_quoted_strings_resolve_escapes() {
    let tokens = tokens_of("\"a`tb`n`0`u{41}\"");
    let (value, nested) = expandable(tokens.first());
    assert_eq!(value, "a\tb\n\0A");
    assert!(nested.is_empty());
    let tokens = tokens_of("\"say \"\"hi\"\"\"");
    let (value, _) = expandable(tokens.first());
    assert_eq!(value, "say \"hi\"");
}

/// Covers the case: double quoted strings embed variables.
#[test]
fn double_quoted_strings_embed_variables() {
    let tokens = tokens_of("\"x $y z\"");
    let (value, nested) = expandable(tokens.first());
    assert_eq!(value, "x $y z");
    assert_eq!(nested.len(), 1);
    assert_eq!(nested[0].kind, TokenKind::Variable);
    assert_eq!(nested[0].text, "$y");
    assert_eq!(nested[0].span.start.offset, 3);
}

/// Covers the case: double quoted strings embed subexpressions.
#[test]
fn double_quoted_strings_embed_subexpressions() {
    let tokens = tokens_of("\"v=$(1 + (2))!\"");
    let (_, nested) = expandable(tokens.first());
    assert_eq!(nested.len(), 1);
    assert_eq!(nested[0].kind, TokenKind::DollarParen);
    assert_eq!(nested[0].text, "$(1 + (2))");
}

/// Covers the case: escaped dollar is not a variable.
#[test]
fn escaped_dollar_is_not_a_variable() {
    let tokens = tokens_of("\"cost `$5\"");
    let (value, nested) = expandable(tokens.first());
    assert_eq!(value, "cost $5");
    assert!(nested.is_empty());
}

/// Covers the case: here strings end only at the start of a line.
#[test]
fn here_strings_end_only_at_the_start_of_a_line() {
    let tokens = tokens_of("@'\nabc\ndef\n'@");
    assert_eq!(tokens[0].kind, TokenKind::HereStringLiteral);
    assert_eq!(tokens[0].value, TokenValue::Text("abc\ndef".to_owned()));
    let tokens = tokens_of("@'\na '@ b\n'@");
    assert_eq!(tokens[0].value, TokenValue::Text("a '@ b".to_owned()));
    let tokens = tokens_of("@\"\nhi $x\n\"@");
    assert_eq!(tokens[0].kind, TokenKind::HereStringExpandable);
    let (value, nested) = expandable(tokens.first());
    assert_eq!(value, "hi $x");
    assert_eq!(nested.len(), 1);
}

/// Covers the case: comments are tokens.
#[test]
fn comments_are_tokens() {
    assert_eq!(
        kinds("# hi\n1"),
        vec![
            TokenKind::Comment,
            TokenKind::NewLine,
            TokenKind::Number,
            TokenKind::EndOfInput
        ]
    );
    let tokens = tokens_of("<# a\nb #> 1");
    assert_eq!(tokens[0].kind, TokenKind::Comment);
    assert_eq!(tokens[0].text, "<# a\nb #>");
    assert_eq!(tokens[1].kind, TokenKind::Number);
    assert_eq!(tokens[1].span.start.line, 2);
}

/// Covers the case: special variables.
#[test]
fn special_variables() {
    let tokens = tokens_of("$$ $? $^ $_");
    let names: Vec<String> = tokens
        .iter()
        .filter_map(|t| match &t.value {
            TokenValue::Variable(path) => Some(path.name.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(names, vec!["$", "?", "^", "_"]);
}

/// Covers the case: qualified and braced variables.
#[test]
fn qualified_and_braced_variables() {
    let tokens = tokens_of("$env:PATH ${a b}");
    match &tokens[0].value {
        TokenValue::Variable(path) => {
            assert_eq!(path.drive.as_deref(), Some("env"));
            assert_eq!(path.name, "PATH");
        }
        other => assert_eq!(other, &TokenValue::None),
    }
    match &tokens[1].value {
        TokenValue::Variable(path) => {
            assert!(path.braced);
            assert_eq!(path.name, "a b");
        }
        other => assert_eq!(other, &TokenValue::None),
    }
}

/// Covers the case: splatted variable.
#[test]
fn splatted_variable() {
    assert_eq!(
        kinds("foo @args"),
        vec![
            TokenKind::Generic,
            TokenKind::SplattedVariable,
            TokenKind::EndOfInput
        ]
    );
}

/// Covers the case: redirections.
#[test]
fn redirections() {
    let redirection = |source: &str| -> Option<Redirection> {
        tokens_of(source).iter().find_map(|t| match t.value {
            TokenValue::Redirection(r) => Some(r),
            _ => None,
        })
    };
    assert_eq!(
        redirection("foo 2>&1"),
        Some(Redirection::Merge {
            from: RedirectionStream::Error,
            to: RedirectionStream::Output
        })
    );
    assert_eq!(
        redirection("foo > out"),
        Some(Redirection::File {
            from: RedirectionStream::Output,
            append: false
        })
    );
    assert_eq!(
        redirection("foo *>> out"),
        Some(Redirection::File {
            from: RedirectionStream::All,
            append: true
        })
    );
    assert_eq!(
        redirection("foo 3> out"),
        Some(Redirection::File {
            from: RedirectionStream::Warning,
            append: false
        })
    );
}

/// Covers the case: labels and keywords.
#[test]
fn labels_and_keywords() {
    assert_eq!(
        kinds(":outer foreach ($i in 1..3) {}"),
        vec![
            TokenKind::Label,
            TokenKind::Foreach,
            TokenKind::LParen,
            TokenKind::Variable,
            TokenKind::In,
            TokenKind::Number,
            TokenKind::DotDot,
            TokenKind::Number,
            TokenKind::RParen,
            TokenKind::LCurly,
            TokenKind::RCurly,
            TokenKind::EndOfInput
        ]
    );
}

/// Covers the case: if elseif else chain.
#[test]
fn if_elseif_else_chain() {
    assert_eq!(
        kinds("if ($a) { 1 } elseif ($b) { 2 } else { 3 }"),
        vec![
            TokenKind::If,
            TokenKind::LParen,
            TokenKind::Variable,
            TokenKind::RParen,
            TokenKind::LCurly,
            TokenKind::Number,
            TokenKind::RCurly,
            TokenKind::ElseIf,
            TokenKind::LParen,
            TokenKind::Variable,
            TokenKind::RParen,
            TokenKind::LCurly,
            TokenKind::Number,
            TokenKind::RCurly,
            TokenKind::Else,
            TokenKind::LCurly,
            TokenKind::Number,
            TokenKind::RCurly,
            TokenKind::EndOfInput
        ]
    );
}

/// Covers the case: line continuation joins lines.
#[test]
fn line_continuation_joins_lines() {
    assert_eq!(
        kinds("foo `\nbar"),
        vec![
            TokenKind::Generic,
            TokenKind::LineContinuation,
            TokenKind::Generic,
            TokenKind::EndOfInput
        ]
    );
}

/// Covers the case: pipeline chains and call operator.
#[test]
fn pipeline_chains_and_call_operator() {
    assert_eq!(
        kinds("a && b || c"),
        vec![
            TokenKind::Generic,
            TokenKind::AndAnd,
            TokenKind::Generic,
            TokenKind::OrOr,
            TokenKind::Generic,
            TokenKind::EndOfInput
        ]
    );
    assert_eq!(
        kinds("& \"a b\" x"),
        vec![
            TokenKind::Ampersand,
            TokenKind::StringExpandable,
            TokenKind::Generic,
            TokenKind::EndOfInput
        ]
    );
}

/// Covers the case: ternary and null operators.
#[test]
fn ternary_and_null_operators() {
    assert_eq!(
        kinds("$a ? 1 : 2"),
        vec![
            TokenKind::Variable,
            TokenKind::QuestionMark,
            TokenKind::Number,
            TokenKind::Colon,
            TokenKind::Number,
            TokenKind::EndOfInput
        ]
    );
    assert_eq!(
        kinds("$a ?? $b"),
        vec![
            TokenKind::Variable,
            TokenKind::QuestionQuestion,
            TokenKind::Variable,
            TokenKind::EndOfInput
        ]
    );
    assert_eq!(
        kinds("$a ??= 1"),
        vec![
            TokenKind::Variable,
            TokenKind::QuestionQuestionEquals,
            TokenKind::Number,
            TokenKind::EndOfInput
        ]
    );
}

/// Covers the case: member access names are identifiers.
#[test]
fn member_access_names_are_identifiers() {
    assert_eq!(
        kinds("$a.class"),
        vec![
            TokenKind::Variable,
            TokenKind::Dot,
            TokenKind::Identifier,
            TokenKind::EndOfInput
        ]
    );
    assert_eq!(
        kinds("[int]::MaxValue"),
        vec![
            TokenKind::LBracket,
            TokenKind::Identifier,
            TokenKind::RBracket,
            TokenKind::ColonColon,
            TokenKind::Identifier,
            TokenKind::EndOfInput
        ]
    );
}

/// Covers the case: increment and compound assignment.
#[test]
fn increment_and_compound_assignment() {
    assert_eq!(
        kinds("$a++"),
        vec![
            TokenKind::Variable,
            TokenKind::PlusPlus,
            TokenKind::EndOfInput
        ]
    );
    assert_eq!(
        kinds("$a -= 1"),
        vec![
            TokenKind::Variable,
            TokenKind::MinusEquals,
            TokenKind::Number,
            TokenKind::EndOfInput
        ]
    );
}

/// Covers the case: stop parsing symbol is a parameter.
#[test]
fn stop_parsing_symbol_is_a_parameter() {
    let tokens = tokens_of("echo --% a b");
    assert_eq!(tokens[1].kind, TokenKind::Parameter);
    assert_eq!(tokens[1].text, "--%");
    let mut tokenizer = Tokenizer::new("a b | c");
    let token = tokenizer.scan_verbatim();
    assert_eq!(token.text, "a b");
    assert_eq!(tokenizer.peek_char(), Some('|'));
}

/// Covers the case: columns count utf16 units.
#[test]
fn columns_count_utf16_units() {
    let tokens = tokens_of("'\u{1F600}' x");
    assert_eq!(tokens[1].span.start.offset, 7);
    assert_eq!(tokens[1].span.start.column, 6);
    assert_eq!(tokens[1].span.start.line, 1);
}

/// Covers the case: lines are counted for every line break style.
#[test]
fn lines_are_counted_for_every_line_break_style() {
    let tokens = tokens_of("a\r\nb\rc\nd");
    let lines: Vec<u32> = tokens
        .iter()
        .filter(|t| t.kind == TokenKind::Generic)
        .map(|t| t.span.start.line)
        .collect();
    assert_eq!(lines, vec![1, 2, 3, 4]);
}

/// Covers the case: unterminated constructs are incomplete input.
#[test]
fn unterminated_constructs_are_incomplete_input() {
    let errors = tokenize("'abc").1;
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].id, "TerminatorExpectedAtEndOfString");
    assert!(errors[0].incomplete_input);
    let errors = tokenize("\"abc").1;
    assert_eq!(errors[0].id, "TerminatorExpectedAtEndOfString");
    let errors = tokenize("@'\nabc").1;
    assert_eq!(errors[0].id, "IncompleteHereString");
    assert!(errors[0].incomplete_input);
    let errors = tokenize("<# x").1;
    assert_eq!(errors[0].id, "IncompleteComment");
    let errors = tokenize("\"$(1").1;
    assert!(
        errors
            .iter()
            .any(|e| e.id == "MissingEndParenthesisInSubexpression")
    );
}

/// Covers the case: here string header must end the line.
#[test]
fn here_string_header_must_end_the_line() {
    let errors = tokenize("@'abc'@").1;
    assert_eq!(errors[0].id, "UnexpectedCharactersAfterHereStringHeader");
    assert!(!errors[0].incomplete_input);
}

/// Covers the case: bad number is reported.
#[test]
fn bad_number_is_reported() {
    let errors = tokenize("$y -eq 1abc").1;
    assert!(errors.iter().any(|e| e.id == "BadNumericConstant"));
    let errors = tokenize("$y -eq 300uy").1;
    assert!(errors.iter().any(|e| e.id == "BadNumericConstant"));
}

/// Covers the case: scanning always makes progress.
#[test]
fn scanning_always_makes_progress() {
    let source = "\\ ~ ^ \u{0} \u{2603} ` $ @ 0x 1e ... ?. ?[ -- :";
    let tokens = tokens_of(source);
    assert_eq!(tokens.last().map(|t| t.kind), Some(TokenKind::EndOfInput));
    let mut covered = 0u32;
    for token in &tokens {
        assert!(token.span.start.offset >= covered);
        covered = token.span.end.offset;
    }
}

/// Covers the case: checkpoints restore position and errors.
#[test]
fn checkpoints_restore_position_and_errors() {
    let mut tokenizer = Tokenizer::new("a 'b");
    let first = tokenizer.scan(Mode::Statement);
    let saved = tokenizer.checkpoint();
    let second = tokenizer.scan(Mode::Command);
    assert_eq!(second.kind, TokenKind::StringLiteral);
    assert_eq!(tokenizer.errors().len(), 1);
    tokenizer.rewind(saved);
    assert!(tokenizer.errors().is_empty());
    let again = tokenizer.scan(Mode::Command);
    assert_eq!(again, second);
    assert_eq!(first.kind, TokenKind::Generic);
}

/// Covers the case: next significant skips comments.
#[test]
fn next_significant_skips_comments() {
    let mut tokenizer = Tokenizer::new("<# c #>x");
    let token = tokenizer.next_significant(Mode::Statement);
    assert_eq!(token.text, "x");
    assert!(token.flags.preceded_by_space);
    assert_eq!(tokenizer.trivia().len(), 1);
}

/// Covers the case: ranges keep positions of the whole source.
#[test]
fn ranges_keep_positions_of_the_whole_source() {
    let source = "x = $(a b)";
    let mut tokenizer = Tokenizer::with_range(source, 6, 9);
    let token = tokenizer.scan(Mode::Statement);
    assert_eq!(token.text, "a");
    assert_eq!(token.span.start.offset, 6);
    assert_eq!(token.span.start.column, 7);
    let token = tokenizer.scan(Mode::Command);
    assert_eq!(token.text, "b");
    assert_eq!(tokenizer.scan(Mode::Command).kind, TokenKind::EndOfInput);
}

/// Covers the case: type names are scanned as one token.
#[test]
fn type_names_are_scanned_as_one_token() {
    let mut tokenizer = Tokenizer::new("System.Collections.Generic.List[string]]x");
    let token = tokenizer.scan_type_name();
    assert_eq!(
        token.map(|t| t.text),
        Some("System.Collections.Generic.List[string]".to_owned())
    );
    assert_eq!(tokenizer.peek_char(), Some(']'));
    let mut empty = Tokenizer::new("]");
    assert!(empty.scan_type_name().is_none());
}

/// Covers the case: unescape resolves escape sequences.
#[test]
fn unescape_resolves_escape_sequences() {
    assert_eq!(unescape_expandable("a`tb", false), "a\tb");
    assert_eq!(unescape_expandable("`u{1F600}", false), "\u{1F600}");
    assert_eq!(unescape_expandable("\"\"", false), "\"");
    assert_eq!(unescape_expandable("\"\"", true), "\"\"");
}

/// Covers the case: dot source and paths.
#[test]
fn dot_source_and_paths() {
    assert_eq!(
        kinds(". ./a.ps1"),
        vec![TokenKind::Dot, TokenKind::Generic, TokenKind::EndOfInput]
    );
    assert_eq!(
        kinds(".\\run.ps1 -x 1"),
        vec![
            TokenKind::Generic,
            TokenKind::Parameter,
            TokenKind::Number,
            TokenKind::EndOfInput
        ]
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
