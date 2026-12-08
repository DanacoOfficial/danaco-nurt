// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-syntax/src/parse/c_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (c_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::ast::{Expr, Head, Pipeline, Statement};
use nurt_contracts::error::ErrorCode;

use super::*;
use crate::parse::{ParseOptions, Variant};

fn parse_c(text: &str) -> Result<Program, SyntaxError> {
    let options = ParseOptions::default();
    let mut parser = Parser::new(text, Variant::C, &options, false)?;
    parse_program(&mut parser)
}

fn program(text: &str) -> Program {
    parse_c(text).unwrap_or_else(|error| panic!("{text:?}: {error:?}"))
}

fn failure(text: &str) -> SyntaxError {
    match parse_c(text) {
        Ok(program) => panic!("{text:?} parses as {program:?}"),
        Err(error) => error,
    }
}

fn first_pipeline(program: &Program) -> &Pipeline {
    match &program.statements[0] {
        Statement::Pipeline(pipeline) => pipeline,
        Statement::Let(binding) => &binding.value,
        other => panic!("unexpected statement {other:?}"),
    }
}

fn head(text: &str) -> Stage {
    let program = program(text);
    match &first_pipeline(&program).head {
        Head::Stage(stage) => stage.clone(),
        other => panic!("head is not a stage: {other:?}"),
    }
}

fn names(stage: &Stage) -> Vec<&str> {
    stage
        .args
        .iter()
        .map(|arg| arg.name.as_deref().unwrap_or("<positional>"))
        .collect()
}

fn position(error: &SyntaxError) -> (u32, u32) {
    let at = error.at.expect("error has a position");
    (
        at.line.expect("error has a line"),
        at.column.expect("error has a column"),
    )
}

#[test]
fn stage_without_arguments_is_its_command_name() {
    let stage = head("remove");
    assert_eq!(stage.name, "remove");
    assert!(stage.args.is_empty());
}

#[test]
fn assignment_names_its_argument() {
    let stage = head(r#"code.symbols name="oldName" kind=function"#);
    assert_eq!(stage.name, "code.symbols");
    assert_eq!(names(&stage), ["name", "kind"]);
}

#[test]
fn keyword_before_equals_names_a_parameter() {
    let stage = head(r#"replace pattern="a" with="b" in=["/a"]"#);
    assert_eq!(names(&stage), ["pattern", "with", "in"]);
    assert!(matches!(&stage.args[1].value, Expr::Text { v, .. } if v == "b"));
}

#[test]
fn spaces_around_equals_are_accepted() {
    let stage = head(r#"find path = "/a" glob ="*" depth= 1"#);
    assert_eq!(names(&stage), ["path", "glob", "depth"]);
}

#[test]
fn keyword_with_spaced_equals_after_the_command_names_a_parameter() {
    let stage = head(r#"replace in = ["/a"] with="b""#);
    assert_eq!(names(&stage), ["in", "with"]);
}

#[test]
fn keyword_with_spaced_equals_after_a_value_is_an_operator() {
    let error = failure(r#"replace with="b" in = ["/a"]"#);
    assert_eq!(error.code, ErrorCode::Syntax);
    assert_eq!(position(&error), (1, 21));
}

#[test]
fn line_break_after_equals_is_ignored() {
    let stage = head("find path=\n  \"/a\" glob=\"*\"");
    assert_eq!(names(&stage), ["path", "glob"]);
}

#[test]
fn value_spans_several_tokens_up_to_the_next_assignment() {
    let stage = head("filter condition=size > 1mb and modified > ago(24h) hidden=true");
    assert_eq!(names(&stage), ["condition", "hidden"]);
}

#[test]
fn repeated_names_are_kept_for_binding() {
    assert_eq!(names(&head("first count=1 count=2")), ["count", "count"]);
}

#[test]
fn value_without_name_is_rejected_without_guessing() {
    let error = failure(r#"find "/srv/app""#);
    assert_eq!(error.code, ErrorCode::Syntax);
    assert_eq!(error.problem.as_deref(), Some("positional_argument"));
    assert_eq!(position(&error), (1, 6));
    assert_eq!(error.found.as_deref(), Some(r#""/srv/app""#));
    assert!(error.fix.is_empty());
}

#[test]
fn negative_number_after_a_space_is_a_value_without_name() {
    let error = failure("first count=20 -1");
    assert_eq!(error.problem.as_deref(), Some("positional_argument"));
    assert_eq!(position(&error), (1, 16));
    assert_eq!(error.found.as_deref(), Some("-1"));
}

#[test]
fn word_after_a_complete_value_is_a_value_without_name() {
    let error = failure("sort by=size desc");
    assert_eq!(error.problem.as_deref(), Some("positional_argument"));
    assert_eq!(error.found.as_deref(), Some("desc"));
}

#[test]
fn invalid_value_without_name_reports_its_first_token() {
    let error = failure("find +1");
    assert_eq!(error.problem.as_deref(), Some("positional_argument"));
    assert_eq!(error.found.as_deref(), Some("+"));
}

#[test]
fn colon_is_corrected_to_equals() {
    let error = failure(r#"find path: "/a" |> count"#);
    assert_eq!(error.problem.as_deref(), Some("colon_in_named_argument"));
    assert_eq!(position(&error), (1, 6));
    assert_eq!(error.fix, [r#"find path="/a" |> count"#]);
}

#[test]
fn colon_after_a_space_is_corrected_to_equals() {
    let error = failure(r#"find path : "/a""#);
    assert_eq!(error.problem.as_deref(), Some("colon_in_named_argument"));
    assert_eq!(error.fix, [r#"find path="/a""#]);
}

#[test]
fn colon_at_the_end_of_a_line_is_corrected_to_equals() {
    let error = failure("find path:\n");
    assert_eq!(error.fix, ["find path=\n"]);
}

#[test]
fn equals_without_value_is_rejected() {
    let error = failure("find path=");
    assert_eq!(error.problem.as_deref(), Some("missing_value"));
    let error = failure(r#"find path= glob="*""#);
    assert_eq!(error.problem.as_deref(), Some("missing_value"));
}

#[test]
fn group_with_command_and_assignment_is_a_sub_pipeline() {
    let stage = head(r#"verify check=(run command=["go"] cwd="/a")"#);
    let Expr::Sub { p, .. } = &stage.args[0].value else {
        panic!("{:?}", stage.args[0].value);
    };
    assert!(p.stages.is_empty());
}

#[test]
fn group_with_command_and_spaced_assignment_is_a_sub_pipeline() {
    let stage = head(r#"verify check=(run command = ["go"])"#);
    assert!(matches!(&stage.args[0].value, Expr::Sub { .. }));
}

#[test]
fn group_with_command_and_keyword_assignment_is_a_sub_pipeline() {
    let stage = head(r#"verify check=(replace in=["/a"] with="b")"#);
    assert!(matches!(&stage.args[0].value, Expr::Sub { .. }));
}

#[test]
fn group_with_a_pipe_is_a_sub_pipeline() {
    let stage = head(r#"verify check=(find path="/a" |> count)"#);
    let Expr::Sub { p, .. } = &stage.args[0].value else {
        panic!("{:?}", stage.args[0].value);
    };
    assert_eq!(p.stages.len(), 1);
}

#[test]
fn single_word_in_parentheses_is_an_identifier() {
    let stage = head("verify check=(remove)");
    assert!(matches!(&stage.args[0].value, Expr::Ident { v, .. } if v == "remove"));
}

#[test]
fn expression_in_parentheses_is_grouping() {
    for text in [
        "filter condition=(size > 1mb)",
        "filter condition=(name in [\"a\"])",
        "filter condition=(ago(1h))",
    ] {
        let stage = head(text);
        assert!(!matches!(&stage.args[0].value, Expr::Sub { .. }), "{text}");
    }
}

#[test]
fn stages_of_a_sub_pipeline_accept_only_assignments() {
    let error = failure(r#"verify check=(run ["go"] |> count)"#);
    assert_eq!(error.problem.as_deref(), Some("positional_argument"));
    assert_eq!(position(&error), (1, 19));
}

#[test]
fn stage_ends_at_a_separator_that_the_program_reports() {
    let error = failure(r#"find path="/a", glob="*""#);
    assert_eq!(error.problem.as_deref(), Some("comma_between_arguments"));
    assert_eq!(position(&error), (1, 15));
}

#[test]
fn named_argument_span_covers_name_and_value() {
    let stage = head(r#"find path = "/srv/app" depth=1"#);
    let span = |line, column, end_line, end_column| {
        Some(Span {
            line,
            column,
            end_line,
            end_column,
        })
    };
    assert_eq!(stage.args[0].span, span(1, 6, 1, 23));
    assert_eq!(stage.args[1].span, span(1, 24, 1, 31));
    assert_eq!(stage.span, span(1, 1, 1, 31));
}

#[test]
fn stage_syntax_delimits_arguments_by_whitespace() {
    assert!(SyntaxC.arguments_by_whitespace());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
