// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::bash::session::tests
// Responsibility:   Tests of session.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Covers the case: durations accept fractions and units.
#[test]
fn durations_accept_fractions_and_units() {
    assert_eq!(parse_duration("300"), Some(300_000));
    assert_eq!(parse_duration("1.5m"), Some(90_000));
    assert_eq!(parse_duration("2h"), Some(7_200_000));
    assert_eq!(parse_duration("1d"), Some(86_400_000));
    assert_eq!(parse_duration("5x"), None);
    assert_eq!(parse_duration("s"), None);
    assert_eq!(parse_duration("-1"), None);
}

/// Covers the case: durations reject malformed and huge values.
#[test]
fn durations_reject_malformed_and_huge_values() {
    assert_eq!(parse_duration("0"), Some(0));
    assert_eq!(parse_duration("0.0004"), Some(0));
    assert_eq!(parse_duration(""), None);
    assert_eq!(parse_duration("5ą"), None);
    assert_eq!(parse_duration("1e3"), None);
    assert_eq!(parse_duration("1.5.2"), None);
    assert_eq!(parse_duration("99999999999999999999"), None);
}

/// Builds a text expression for the tests.
fn text(v: &str) -> Expr {
    Expr::Text {
        v: v.to_owned(),
        span: None,
    }
}

/// Builds a piece with the stage name for the tests.
fn piece(name: &str) -> Piece {
    Piece {
        stages: vec![Stage {
            name: name.to_owned(),
            args: vec![positional(text("x"))],
            span: None,
        }],
        kind: EXEC_KIND.to_owned(),
        why: None,
    }
}

/// Covers the case: a program after a program reads standard input.
#[test]
fn a_program_after_a_program_reads_standard_input() {
    let read = read_lines(piece("run"));
    assert_eq!(read.stages.len(), 1);
    assert!(
        read.stages[0]
            .args
            .iter()
            .any(|arg| arg.name.as_deref() == Some("input"))
    );
}

/// Covers the case: a command of nurt after a program reads its lines.
#[test]
fn a_command_of_nurt_after_a_program_reads_its_lines() {
    let read = read_lines(piece("filter"));
    let names: Vec<&str> = read
        .stages
        .iter()
        .map(|stage| stage.name.as_str())
        .collect();
    assert_eq!(names, ["lines", "filter"]);
}

/// Covers the case: a command of nurt after lines is left as it is.
#[test]
fn a_command_of_nurt_after_lines_is_left_as_it_is() {
    let read = read_stdin(piece("filter"));
    assert_eq!(read.stages.len(), 1);
    assert_eq!(read.stages[0].args.len(), 1);
}

/// Covers the case: named arguments are not duplicated.
#[test]
fn named_arguments_are_not_duplicated() {
    let mut stage = Stage {
        name: "run".to_owned(),
        args: vec![named("cwd", text("/a"))],
        span: None,
    };
    append_args(
        &mut stage,
        vec![
            named("cwd", text("/b")),
            named("env", text("x")),
            positional(text("y")),
        ],
    );
    let names: Vec<Option<&str>> = stage.args.iter().map(|arg| arg.name.as_deref()).collect();
    assert_eq!(names, [Some("cwd"), Some("env"), None]);
    assert_eq!(stage.args[0].value, text("/a"));
}

/// Builds a stage that runs the program with the words for the tests.
fn program(words: &[&str], later: bool) -> Stage {
    let mut args = vec![positional(Expr::List {
        items: words.iter().map(|word| text(word)).collect(),
        span: None,
    })];
    if later {
        args.push(named(
            "input",
            Expr::Ident {
                v: "stdin".to_owned(),
                span: None,
            },
        ));
    }
    Stage {
        name: "run".to_owned(),
        args,
        span: None,
    }
}

/// Builds a piece that chains the programs for the tests.
fn chain(programs: &[&[&str]]) -> Piece {
    Piece {
        stages: programs
            .iter()
            .enumerate()
            .map(|(index, words)| program(words, index > 0))
            .collect(),
        kind: EXEC_KIND.to_owned(),
        why: None,
    }
}

/// Returns the written text of the piece for the tests.
fn written(piece: &Piece) -> String {
    super::super::tree::print_stage(&piece.stages[0])
}

/// Covers the case: a chain of plain programs is one line.
#[test]
fn a_chain_of_plain_programs_is_one_line() {
    let folded = fold_programs(chain(&[&["tar", "-cf", "-", "src"], &["gzip", "-9"]]));
    assert_eq!(folded.stages.len(), 1);
    assert_eq!(written(&folded), "run line: \"tar -cf - src | gzip -9\"");
}

/// Covers the case: a word that needs a quote is quoted in the line.
#[test]
fn a_word_that_needs_a_quote_is_quoted_in_the_line() {
    let folded = fold_programs(chain(&[&["grep", "a b"], &["wc", "-l"]]));
    assert_eq!(written(&folded), "run line: \"grep 'a b' | wc -l\"");
}

/// Covers the case: a word without a form in the line makes the list.
#[test]
fn a_word_without_a_form_in_the_line_makes_the_list() {
    let folded = fold_programs(chain(&[&["echo", "it's \"x\""], &["cat"]]));
    assert_eq!(folded.stages.len(), 1);
    let text = written(&folded);
    let compact: String = text.split_whitespace().collect();
    assert!(compact.starts_with("run[[\"echo\""), "{text}");
}

/// Covers the case: a chain with options of its own stays a chain.
#[test]
fn a_chain_with_options_of_its_own_stays_a_chain() {
    let mut piece = chain(&[&["a"], &["b"]]);
    piece.stages[0].args.push(named(
        "merge_stderr",
        Expr::Bool {
            v: true,
            span: None,
        },
    ));
    assert_eq!(fold_programs(piece).stages.len(), 2);
    let mut elsewhere = chain(&[&["a"], &["b"]]);
    elsewhere.stages[1].args.push(named("cwd", text("/other")));
    assert_eq!(fold_programs(elsewhere).stages.len(), 2);
}

/// Covers the case: the options of the whole pipe stay on the folded stage.
#[test]
fn the_options_of_the_whole_pipe_stay_on_the_folded_stage() {
    let mut piece = chain(&[&["a", "x"], &["b", "y"]]);
    piece.stages[0].args.push(named("cwd", text("/srv")));
    piece.stages[1]
        .args
        .push(named("stdout", text("/srv/out.txt")));
    let folded = fold_programs(piece);
    assert_eq!(folded.stages.len(), 1);
    let names: Vec<Option<&str>> = folded.stages[0]
        .args
        .iter()
        .map(|arg| arg.name.as_deref())
        .collect();
    assert_eq!(names, [Some("line"), Some("cwd"), Some("stdout")]);
}

/// Covers the case: a stage that is not a program is not folded.
#[test]
fn a_stage_that_is_not_a_program_is_not_folded() {
    let mut piece = chain(&[&["a"], &["b"]]);
    piece.stages.push(Stage {
        name: "count".to_owned(),
        args: Vec::new(),
        span: None,
    });
    assert_eq!(fold_programs(piece).stages.len(), 3);
}

/// Covers the case: an empty pipeline has an unnamed head.
#[test]
fn an_empty_pipeline_has_an_unnamed_head() {
    let built = pipeline(&[]);
    assert!(matches!(&built.head, Head::Stage(stage) if stage.name.is_empty()));
    assert!(built.stages.is_empty());
}

/// Covers the case: absolute paths accept both separators.
#[test]
fn absolute_paths_accept_both_separators() {
    assert!(is_absolute("C:\\x"));
    assert!(!is_absolute("C:"));
    assert!(!is_absolute(""));
    assert_eq!(trim_trailing_slash("//"), "/");
    assert_eq!(join_path("/srv/zażółć", "./ą/"), "/srv/zażółć/ą");
}

/// Covers the case: paths are joined without normalisation.
#[test]
fn paths_are_joined_without_normalisation() {
    assert_eq!(join_path("/srv/app", "./src/"), "/srv/app/src");
    assert_eq!(join_path("/srv/app", "."), "/srv/app");
    assert_eq!(join_path("/", "etc"), "/etc");
    assert_eq!(join_path("/srv/app", "../x"), "/srv/app/../x");
    assert_eq!(trim_trailing_slash("/"), "/");
    assert_eq!(trim_trailing_slash("/srv//"), "/srv");
    assert!(is_absolute("C:/x"));
    assert!(is_absolute("c:\\x"));
    assert!(!is_absolute("x/y"));
}

/// Covers the case: alternatives join with the primary of the other side.
#[test]
fn alternatives_join_with_the_primary_of_the_other_side() {
    let piece = |name: &str| Piece {
        stages: vec![Stage {
            name: name.to_owned(),
            args: Vec::new(),
            span: None,
        }],
        kind: "line".to_owned(),
        why: None,
    };
    let left = Variants(vec![piece("a"), piece("b")]);
    let right = Variants(vec![piece("c"), piece("d")]);
    let joined = left.then(right);
    let names: Vec<String> = joined
        .0
        .iter()
        .map(|piece| {
            piece
                .stages
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    assert_eq!(names, ["a c", "b c", "a d"]);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
