// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cmd/tests/parser.rs
// Responsibility:   Phase 2 of cmd.exe: escapes, operators, blocks, if, for and redirections, with the escapes table.
// Dependencies:     nurt_cmd, serde, toml
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Phase 2 of `cmd.exe`: escapes, operators, blocks, `if`, `for` and
//! redirections, through the public interface, and the table
//! `tests/cmd/units/escapes.toml`.

#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cognitive_complexity,
    reason = "tests report a failure by unwrapping and list their cases in one body"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use nurt_cmd::parse::ast::{
    Command, CommandKind, CompareOperator, Condition, ForKind, Line, Operator, Redirection,
    RedirectionKind,
};
use nurt_cmd::parse::lexer::strip_carets;
use nurt_cmd::parse::{ParseError, ParseOptions, parse_line};
use nurt_cmd::reader::read_text;
use serde::Deserialize;

// ---- the textual form of a tree, as defined in tests/cmd/units/escapes.toml ----

fn dump_redirections(redirections: &[Redirection]) -> String {
    redirections
        .iter()
        .map(|redirection| {
            let handle = redirection.handle;
            match &redirection.kind {
                RedirectionKind::Read(target) => format!("{{{handle}<{target}}}"),
                RedirectionKind::Write(target) => format!("{{{handle}>{target}}}"),
                RedirectionKind::Append(target) => format!("{{{handle}>>{target}}}"),
                RedirectionKind::DuplicateOutput(source) => format!("{{{handle}>&{source}}}"),
                RedirectionKind::DuplicateInput(source) => format!("{{{handle}<&{source}}}"),
                RedirectionKind::Close => format!("{{{handle}>&-}}"),
            }
        })
        .collect()
}

fn dump_condition(condition: &Condition) -> String {
    match condition {
        Condition::Compare {
            left,
            operator: CompareOperator::StringEqual,
            right,
        } => format!("{left}=={right}"),
        Condition::Compare {
            left,
            operator,
            right,
        } => format!("{left} {} {right}", operator.symbol()),
        Condition::Exist(operand) => format!("exist {operand}"),
        Condition::Defined(operand) => format!("defined {operand}"),
        Condition::ErrorLevel(operand) => format!("errorlevel {operand}"),
        Condition::CmdExtVersion(operand) => format!("cmdextversion {operand}"),
    }
}

fn dump_for_kind(kind: &ForKind) -> String {
    match kind {
        ForKind::Items => "items".to_owned(),
        ForKind::Directories => "dirs".to_owned(),
        ForKind::Numeric => "numeric".to_owned(),
        ForKind::Recursive { root: None } => "recurse".to_owned(),
        ForKind::Recursive { root: Some(root) } => format!("recurse:{root}"),
        ForKind::Lines { options: None } => "lines".to_owned(),
        ForKind::Lines {
            options: Some(options),
        } => format!("lines:{options}"),
    }
}

fn dump(command: &Command) -> String {
    let prefix = if command.silent { "@" } else { "" };
    let body = match &command.kind {
        CommandKind::Simple(simple) => format!(
            "[{}|{}]{}",
            simple.name,
            simple.arguments,
            dump_redirections(&simple.redirections)
        ),
        CommandKind::Rem(text) => format!("rem({text})"),
        CommandKind::Block(block) => {
            let commands: Vec<String> = block.commands.iter().map(dump).collect();
            format!(
                "block{{{}}}{}",
                commands.join(" ; "),
                dump_redirections(&block.redirections)
            )
        }
        CommandKind::Compound(compound) => format!(
            "({} {} {})",
            dump(&compound.left),
            compound.operator.symbol(),
            dump(&compound.right)
        ),
        CommandKind::If(branch) => {
            let flags = format!(
                "{}{}",
                if branch.case_insensitive { "/i " } else { "" },
                if branch.negated { "not " } else { "" }
            );
            let otherwise = branch
                .else_branch
                .as_ref()
                .map_or(String::new(), |command| format!("else({})", dump(command)));
            format!(
                "if{{{flags}{}}}({}){otherwise}",
                dump_condition(&branch.condition),
                dump(&branch.then_branch)
            )
        }
        CommandKind::For(command) => format!(
            "for{{{} %{} in {}}}({})",
            dump_for_kind(&command.kind),
            command.variable,
            command.set,
            dump(&command.body)
        ),
    };
    format!("{prefix}{body}")
}

fn dump_line(line: &Line) -> String {
    match line {
        Line::Blank => "blank".to_owned(),
        Line::Label(name) => format!("label:{name}"),
        Line::Comment(text) => format!("comment:{text}"),
        Line::Command(command) => dump(command),
    }
}

fn parsed(text: &str) -> String {
    match parse_line(text, &ParseOptions::default()) {
        Ok(line) => dump_line(&line),
        Err(error) => format!("error: {error}"),
    }
}

// ---- a model of echo for the cases of the table ----

/// Phase 3 for the text of an `echo`, as far as the cases of the table need:
/// only when the text has a `!`; `^` escapes the next character and is
/// removed; `!name!` is the value of the variable, empty when undefined; a
/// `!` without partner is removed.
fn delayed_expansion(text: &str, variables: &BTreeMap<String, String>) -> String {
    if !text.contains('!') {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut index = 0;
    while index < chars.len() {
        match chars[index] {
            '^' => {
                if let Some(next) = chars.get(index + 1) {
                    out.push(*next);
                }
                index += 2;
            }
            '!' => {
                let close = chars[index + 1..].iter().position(|c| *c == '!');
                if let Some(distance) = close {
                    let name: String = chars[index + 1..index + 1 + distance].iter().collect();
                    out.push_str(variables.get(&name).map_or("", String::as_str));
                    index += distance + 2;
                } else {
                    index += 1;
                }
            }
            other => {
                out.push(other);
                index += 1;
            }
        }
    }
    out
}

/// Runs the echo commands of a tree against the model; every command that
/// succeeds returns true. Anything but `echo`, `rem` and the operators
/// `&`, `&&` and `||` is an error of the test.
fn run_echo(
    command: &Command,
    delayed: bool,
    variables: &BTreeMap<String, String>,
    out: &mut Vec<String>,
) -> Result<bool, String> {
    match &command.kind {
        CommandKind::Simple(simple) if simple.name.eq_ignore_ascii_case("echo") => {
            let text: String = simple.arguments.chars().skip(1).collect();
            let text = if delayed {
                delayed_expansion(&text, variables)
            } else {
                text
            };
            out.push(if text.is_empty() {
                "ECHO is on.".to_owned()
            } else {
                text
            });
            Ok(true)
        }
        CommandKind::Rem(_) => Ok(true),
        CommandKind::Compound(compound) => {
            let left = run_echo(&compound.left, delayed, variables, out)?;
            match compound.operator {
                Operator::Sequence => run_echo(&compound.right, delayed, variables, out),
                Operator::And if left => run_echo(&compound.right, delayed, variables, out),
                Operator::Or if !left => run_echo(&compound.right, delayed, variables, out),
                Operator::And | Operator::Or => Ok(left),
                Operator::Pipe => Err("pipes are not modelled".to_owned()),
            }
        }
        other => Err(format!("not modelled: {other:?}")),
    }
}

fn echoed(
    input: &str,
    delayed: bool,
    variables: &BTreeMap<String, String>,
) -> Result<String, String> {
    let line = parse_line(input, &ParseOptions::default()).map_err(|error| error.to_string())?;
    let Line::Command(command) = line else {
        return Err("not a command".to_owned());
    };
    let mut out = Vec::new();
    run_echo(&command, delayed, variables, &mut out)?;
    Ok(out.join("\n"))
}

// ---- the table ----

#[derive(Debug, Deserialize)]
struct Case {
    id: String,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    delayed: bool,
    #[serde(default)]
    env: BTreeMap<String, String>,
    input: String,
    expected: String,
}

#[derive(Debug, Deserialize)]
struct Suite {
    case: Vec<Case>,
}

fn load() -> Vec<Case> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("cmd")
        .join("units")
        .join("escapes.toml");
    let text = std::fs::read_to_string(&path).expect("the table can be read");
    toml::from_str::<Suite>(&text)
        .expect("the table is valid TOML of cases")
        .case
}

fn actual_result(case: &Case) -> String {
    match case.kind.as_deref().unwrap_or("echo") {
        "ast" => parsed(&case.input),
        "error" => match parse_line(&case.input, &ParseOptions::default()) {
            Ok(line) => format!("parsed: {}", dump_line(&line)),
            Err(error) => error.to_string(),
        },
        _ => match echoed(&case.input, case.delayed, &case.env) {
            Ok(text) | Err(text) => text,
        },
    }
}

#[test]
fn the_escapes_table_has_the_expected_results() {
    let cases = load();
    let escape_cases = cases
        .iter()
        .filter(|case| case.kind.as_deref().unwrap_or("echo") == "echo")
        .count();
    assert!(escape_cases >= 80, "only {escape_cases} echo cases");
    let mut seen = BTreeSet::new();
    let mut failures = Vec::new();
    for case in &cases {
        if !seen.insert(case.id.clone()) {
            failures.push(format!("{}: duplicate id", case.id));
        }
        let actual = actual_result(case);
        if actual != case.expected {
            failures.push(format!(
                "{}: input {:?} (delayed {}) expected {:?} actual {:?}",
                case.id, case.input, case.delayed, case.expected, actual
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

// ---- direct tests ----

fn command(text: &str) -> Command {
    match parse_line(text, &ParseOptions::default()).unwrap() {
        Line::Command(command) => command,
        other => unreachable!("not a command: {other:?}"),
    }
}

#[test]
fn blank_label_and_comment_lines() {
    assert_eq!(parsed(""), "blank");
    assert_eq!(parsed(" \t "), "blank");
    assert_eq!(parsed(":start"), "label:start");
    assert_eq!(parsed("  :start rest of line"), "label:start");
    assert_eq!(parsed(":end,x"), "label:end");
    assert_eq!(parsed(":: a comment & more"), "comment: a comment & more");
}

#[test]
fn the_at_sign_marks_a_silent_command() {
    assert!(command("@echo off").silent);
    assert!(command("@@echo off").silent);
    assert!(!command("echo off").silent);
    let compound = command("echo a & @echo b");
    assert!(!compound.silent);
    assert_eq!(dump(&compound), "([echo| a ] & @[echo| b])");
    assert_eq!(dump(&command("@if a==a echo x")), "@if{a==a}([echo| x])");
}

#[test]
fn the_name_and_the_arguments_are_kept_literally() {
    let CommandKind::Simple(simple) = command("  dir/w  C:\\Program^ Files  \"a b\"").kind else {
        unreachable!("not a simple command");
    };
    assert_eq!(simple.name, "dir/w");
    assert_eq!(simple.arguments, "  C:\\Program Files  \"a b\"");
    assert_eq!(simple.command_line(), "dir/w  C:\\Program Files  \"a b\"");
    let CommandKind::Simple(simple) = command("\"C:\\Program Files\\x.exe\" /a").kind else {
        unreachable!("not a simple command");
    };
    assert_eq!(simple.name, "\"C:\\Program Files\\x.exe\"");
    assert_eq!(simple.arguments, " /a");
}

#[test]
fn separators_end_the_name() {
    assert_eq!(parsed("echo,hello"), "[echo|,hello]");
    assert_eq!(parsed("echo;hello"), "[echo|;hello]");
    assert_eq!(parsed("echo=hello"), "[echo|=hello]");
    assert_eq!(parsed("echo.hello"), "[echo.hello|]");
    assert_eq!(parsed("cd.."), "[cd..|]");
    assert_eq!(parsed(";, echo x"), "[echo| x]");
}

#[test]
fn redirections_are_removed_from_the_text_and_listed() {
    assert_eq!(parsed("echo a>out"), "[echo| a]{1>out}");
    assert_eq!(parsed("echo hi >nul"), "[echo| hi ]{1>nul}");
    assert_eq!(parsed("echo hi 2>nul"), "[echo| hi ]{2>nul}");
    assert_eq!(parsed("echo hi2>nul"), "[echo| hi2]{1>nul}");
    assert_eq!(parsed(">out echo hi"), "[echo| hi]{1>out}");
    assert_eq!(parsed("echo a >out b"), "[echo| a  b]{1>out}");
    assert_eq!(parsed("echo a>out>>log"), "[echo| a]{1>out}{1>>log}");
    assert_eq!(parsed("sort <in.txt"), "[sort| ]{0<in.txt}");
    assert_eq!(parsed("cmd 3>&2"), "[cmd| ]{3>&2}");
    assert_eq!(parsed("cmd >&2"), "[cmd| ]{1>&2}");
    assert_eq!(parsed("cmd 2>&1 1>&-"), "[cmd|  ]{2>&1}{1>&-}");
    assert_eq!(parsed("cmd <&0"), "[cmd| ]{0<&0}");
    assert_eq!(parsed("cmd >\"my file.txt\""), "[cmd| ]{1>\"my file.txt\"}");
    assert_eq!(parsed("cmd 9<in 8>out"), "[cmd|  ]{9<in}{8>out}");
    assert_eq!(parsed("2>&1 echo x"), "[echo| x]{2>&1}");
}

#[test]
fn a_digit_is_a_handle_only_as_a_word_of_its_own() {
    assert_eq!(parsed("echo a2>out"), "[echo| a2]{1>out}");
    assert_eq!(parsed("echo2>out"), "[echo2|]{1>out}");
    assert_eq!(parsed("echo 12>out"), "[echo| 12]{1>out}");
    assert_eq!(parsed("echo \"2\">out"), "[echo| \"2\"]{1>out}");
}

#[test]
fn a_redirection_without_target_is_a_syntax_error() {
    assert_eq!(
        parsed("echo a >"),
        "error: The syntax of the command is incorrect."
    );
    assert_eq!(
        parsed("echo a >&"),
        "error: The syntax of the command is incorrect."
    );
    assert_eq!(
        parsed("echo a >>&1"),
        "error: The syntax of the command is incorrect."
    );
}

#[test]
fn operators_have_the_priorities_of_cmd() {
    assert_eq!(parsed("a & b"), "([a| ] & [b|])");
    assert_eq!(parsed("a && b || c"), "(([a| ] && [b| ]) || [c|])");
    assert_eq!(parsed("a | b & c"), "(([a| ] | [b| ]) & [c|])");
    assert_eq!(parsed("a & b | c"), "([a| ] & ([b| ] | [c|]))");
    assert_eq!(parsed("a & b && c"), "([a| ] & ([b| ] && [c|]))");
    assert_eq!(parsed("a || b & c"), "(([a| ] || [b| ]) & [c|])");
    assert_eq!(
        parsed("a && b & c && d"),
        "(([a| ] && [b| ]) & ([c| ] && [d|]))"
    );
    assert_eq!(parsed("a | b | c"), "(([a| ] | [b| ]) | [c|])");
    assert_eq!(parsed("a && b | c"), "([a| ] && ([b| ] | [c|]))");
    assert_eq!(parsed("a&b"), "([a|] & [b|])");
}

#[test]
fn a_trailing_ampersand_is_accepted_and_other_trailing_operators_are_not() {
    assert_eq!(parsed("echo a &"), "[echo| a ]");
    assert_eq!(
        parsed("echo a &&"),
        "error: The syntax of the command is incorrect."
    );
    assert_eq!(
        parsed("echo a ||"),
        "error: The syntax of the command is incorrect."
    );
    assert_eq!(
        parsed("echo a |"),
        "error: The syntax of the command is incorrect."
    );
}

#[test]
fn an_operator_without_a_command_is_unexpected() {
    assert_eq!(parsed("& echo"), "error: & was unexpected at this time.");
    assert_eq!(parsed("&& echo"), "error: && was unexpected at this time.");
    assert_eq!(parsed("| echo"), "error: | was unexpected at this time.");
    assert_eq!(parsed("|| echo"), "error: || was unexpected at this time.");
    assert_eq!(
        parsed("echo a & & echo b"),
        "error: & was unexpected at this time."
    );
}

#[test]
fn blocks_hold_commands_separated_by_line_feeds_and_operators() {
    assert_eq!(parsed("( a )"), "block{[a| ]}");
    assert_eq!(parsed("(a & b)"), "block{([a| ] & [b|])}");
    assert_eq!(parsed("(\na\nb\n)"), "block{[a|] ; [b|]}");
    assert_eq!(parsed("(\n  a\n\n  b\n)"), "block{[a|] ; [b|]}");
    assert_eq!(parsed("()"), "block{}");
    assert_eq!(parsed("((a))"), "block{block{[a|]}}");
    assert_eq!(parsed("(a) >out"), "block{[a|]}{1>out}");
    assert_eq!(parsed("(a) 2>err <in"), "block{[a|]}{2>err}{0<in}");
    assert_eq!(parsed("(a) & (b)"), "(block{[a|]} & block{[b|]})");
    assert_eq!(parsed("(a) | (b)"), "(block{[a|]} | block{[b|]})");
}

#[test]
fn label_and_comment_lines_inside_a_block_are_dropped() {
    assert_eq!(parsed("(\n:inner\na\n:: note\nb\n)"), "block{[a|] ; [b|]}");
}

#[test]
fn a_closing_parenthesis_ends_a_command_only_inside_a_block() {
    assert_eq!(parsed("echo a)"), "[echo| a)]");
    assert_eq!(parsed("echo (a)"), "[echo| (a)]");
    assert_eq!(parsed("(echo a)"), "block{[echo| a]}");
    assert_eq!(
        parsed("(echo (a)) & b"),
        "error: ) was unexpected at this time."
    );
    assert_eq!(parsed("(echo ^(a^))"), "block{[echo| (a)]}");
    assert_eq!(parsed("(echo \"a)\")"), "block{[echo| \"a)\"]}");
}

#[test]
fn unbalanced_blocks_are_errors() {
    assert_eq!(
        parsed("(echo a"),
        "error: The syntax of the command is incorrect."
    );
    assert_eq!(parsed("(echo a))"), "error: ) was unexpected at this time.");
    assert_eq!(
        parsed("(\necho a\n"),
        "error: The syntax of the command is incorrect."
    );
}

#[test]
fn if_with_every_form_of_condition() {
    assert_eq!(parsed("if a==b echo x"), "if{a==b}([echo| x])");
    assert_eq!(
        parsed("if \"a b\"==\"a b\" echo x"),
        "if{\"a b\"==\"a b\"}([echo| x])"
    );
    assert_eq!(parsed("if a == b echo x"), "if{a==b}([echo| x])");
    assert_eq!(parsed("if not a==b echo x"), "if{not a==b}([echo| x])");
    assert_eq!(parsed("if /i a==B echo x"), "if{/i a==B}([echo| x])");
    assert_eq!(
        parsed("if /I not a==B echo x"),
        "if{/i not a==B}([echo| x])"
    );
    assert_eq!(
        parsed("if not /i a==B echo x"),
        "if{/i not a==B}([echo| x])"
    );
    assert_eq!(
        parsed("if exist \"C:\\a b\" echo x"),
        "if{exist \"C:\\a b\"}([echo| x])"
    );
    assert_eq!(
        parsed("if not exist f.txt echo x"),
        "if{not exist f.txt}([echo| x])"
    );
    assert_eq!(parsed("if defined v echo x"), "if{defined v}([echo| x])");
    assert_eq!(
        parsed("if errorlevel 1 echo x"),
        "if{errorlevel 1}([echo| x])"
    );
    assert_eq!(
        parsed("if cmdextversion 2 echo x"),
        "if{cmdextversion 2}([echo| x])"
    );
    assert_eq!(parsed("if 1 equ 1 echo x"), "if{1 equ 1}([echo| x])");
    assert_eq!(parsed("if 1 NEQ 2 echo x"), "if{1 neq 2}([echo| x])");
    assert_eq!(parsed("if 1 lss 2 echo x"), "if{1 lss 2}([echo| x])");
    assert_eq!(parsed("if 1 leq 2 echo x"), "if{1 leq 2}([echo| x])");
    assert_eq!(parsed("if 2 gtr 1 echo x"), "if{2 gtr 1}([echo| x])");
    assert_eq!(parsed("if 2 geq 1 echo x"), "if{2 geq 1}([echo| x])");
    assert_eq!(parsed("IF EXIST a ECHO x"), "if{exist a}([ECHO| x])");
}

#[test]
fn the_body_of_if_takes_every_operator_to_its_right() {
    assert_eq!(
        parsed("if a==a echo 1 & echo 2"),
        "if{a==a}(([echo| 1 ] & [echo| 2]))"
    );
    assert_eq!(
        parsed("if a==a echo 1 && echo 2 || echo 3"),
        "if{a==a}((([echo| 1 ] && [echo| 2 ]) || [echo| 3]))"
    );
    assert_eq!(
        parsed("echo 0 & if a==a echo 1 & echo 2"),
        "([echo| 0 ] & if{a==a}(([echo| 1 ] & [echo| 2])))"
    );
    assert_eq!(
        parsed("echo 0 | if a==a echo 1"),
        "([echo| 0 ] | if{a==a}([echo| 1]))"
    );
}

#[test]
fn else_is_recognized_only_after_a_block() {
    assert_eq!(
        parsed("if a==b (echo x) else (echo y)"),
        "if{a==b}(block{[echo| x]})else(block{[echo| y]})"
    );
    assert_eq!(
        parsed("if a==b (echo x) else echo y"),
        "if{a==b}(block{[echo| x]})else([echo| y])"
    );
    assert_eq!(
        parsed("if a==b echo x else echo y"),
        "if{a==b}([echo| x else echo y])"
    );
    assert_eq!(
        parsed("if a==b (echo x) else if c==d (echo y) else (echo z)"),
        "if{a==b}(block{[echo| x]})else(if{c==d}(block{[echo| y]})else(block{[echo| z]}))"
    );
    assert_eq!(
        parsed("if a==b (\n  echo x\n) else (\n  echo y\n)"),
        "if{a==b}(block{[echo| x]})else(block{[echo| y]})"
    );
    assert_eq!(
        parsed("IF a==b (echo x) ELSE (echo y)"),
        "if{a==b}(block{[echo| x]})else(block{[echo| y]})"
    );
}

#[test]
fn an_incomplete_if_is_a_syntax_error() {
    let message = "error: The syntax of the command is incorrect.";
    assert_eq!(parsed("if"), message);
    assert_eq!(parsed("if a==b"), message);
    assert_eq!(parsed("if a=="), message);
    assert_eq!(parsed("if exist"), message);
    assert_eq!(parsed("if a==b (echo x) else"), message);
    assert_eq!(
        parsed("if a foo b echo x"),
        "error: foo was unexpected at this time."
    );
}

#[test]
fn for_in_each_form() {
    assert_eq!(
        parsed("for %i in (a b c) do echo %i"),
        "for{items %i in a b c}([echo| %i])"
    );
    assert_eq!(
        parsed("for %%i in (a b c) do echo %%i"),
        "for{items %i in a b c}([echo| %%i])"
    );
    assert_eq!(
        parsed("for /d %i in (*) do echo %i"),
        "for{dirs %i in *}([echo| %i])"
    );
    assert_eq!(
        parsed("for /l %i in (1,1,3) do (echo %i)"),
        "for{numeric %i in 1,1,3}(block{[echo| %i]})"
    );
    assert_eq!(
        parsed("for /r %i in (*.txt) do echo %i"),
        "for{recurse %i in *.txt}([echo| %i])"
    );
    assert_eq!(
        parsed("for /r C:\\src %i in (*.rs) do echo %i"),
        "for{recurse:C:\\src %i in *.rs}([echo| %i])"
    );
    assert_eq!(
        parsed("for /f %i in (list.txt) do echo %i"),
        "for{lines %i in list.txt}([echo| %i])"
    );
    assert_eq!(
        parsed("for /f \"tokens=1,2 delims=,\" %i in (list.txt) do echo %i"),
        "for{lines:\"tokens=1,2 delims=,\" %i in list.txt}([echo| %i])"
    );
    assert_eq!(
        parsed("for /F \"usebackq\" %a in (`dir /b`) do @echo %a"),
        "for{lines:\"usebackq\" %a in `dir /b`}(@[echo| %a])"
    );
    assert_eq!(
        parsed("FOR %I IN (a) DO echo %I"),
        "for{items %I in a}([echo| %I])"
    );
}

#[test]
fn the_set_of_for_is_kept_as_written() {
    assert_eq!(
        parsed("for %i in (\"a b\" c^,d ^(e^)) do echo %i"),
        "for{items %i in \"a b\" c^,d ^(e^)}([echo| %i])"
    );
    assert_eq!(
        parsed("for %i in (a (b) c) do echo %i"),
        "error: The syntax of the command is incorrect."
    );
    assert_eq!(
        parsed("for /f %i in (\"a)b\") do echo %i"),
        "for{lines %i in \"a)b\"}([echo| %i])"
    );
}

#[test]
fn the_body_of_for_takes_every_operator_to_its_right() {
    assert_eq!(
        parsed("for %i in (a) do echo %i & echo end"),
        "for{items %i in a}(([echo| %i ] & [echo| end]))"
    );
    assert_eq!(
        parsed("for %i in (a) do (echo %i) & echo end"),
        "for{items %i in a}((block{[echo| %i]} & [echo| end]))"
    );
    assert_eq!(
        parsed("for %i in (a) do if %i==a (echo y) else (echo n)"),
        "for{items %i in a}(if{%i==a}(block{[echo| y]})else(block{[echo| n]}))"
    );
}

#[test]
fn an_incomplete_for_is_a_syntax_error() {
    let message = "error: The syntax of the command is incorrect.";
    assert_eq!(parsed("for"), message);
    assert_eq!(parsed("for %i"), message);
    assert_eq!(parsed("for %i in"), message);
    assert_eq!(parsed("for %i in a do echo"), message);
    assert_eq!(parsed("for %i in (a) echo %i"), message);
    assert_eq!(parsed("for %i in (a) do"), message);
    assert_eq!(parsed("for %i in (a"), message);
    assert_eq!(parsed("for /x %i in (a) do echo"), message);
    assert_eq!(parsed("for i in (a) do echo"), message);
}

#[test]
fn rem_keeps_the_rest_of_the_line_without_analysis() {
    assert_eq!(parsed("rem hello & echo x"), "rem( hello & echo x)");
    assert_eq!(parsed("REM"), "rem()");
    assert_eq!(parsed("rem > out | x ) ("), "rem( > out | x ) ()");
    assert_eq!(parsed("echo a & rem b & c"), "([echo| a ] & rem( b & c))");
    assert_eq!(
        parsed("(\nrem x )\necho a\n)"),
        "block{rem( x ) ; [echo| a]}"
    );
    assert_eq!(parsed("remark"), "[remark|]");
}

#[test]
fn keywords_are_recognized_only_at_the_start_of_a_command() {
    assert_eq!(parsed("echo if a==b"), "[echo| if a==b]");
    assert_eq!(parsed("echo for %i in (a) do"), "[echo| for %i in (a) do]");
    assert_eq!(parsed("echo rem"), "[echo| rem]");
    assert_eq!(
        parsed("echo a & if a==a echo b"),
        "([echo| a ] & if{a==a}([echo| b]))"
    );
    assert_eq!(parsed("ifx a==b"), "[ifx| a==b]");
}

#[test]
fn without_command_extensions_the_new_forms_are_refused() {
    let options = ParseOptions { extensions: false };
    let refused = |text: &str| parse_line(text, &options).is_err();
    assert!(refused("if defined v echo x"));
    assert!(refused("if cmdextversion 2 echo x"));
    assert!(refused("if 1 equ 1 echo x"));
    assert!(refused("for /l %i in (1,1,3) do echo %i"));
    assert!(refused("for /d %i in (*) do echo %i"));
    assert!(!refused("if a==b echo x"));
    assert!(!refused("if exist a echo x"));
    assert!(!refused("if errorlevel 1 echo x"));
    assert!(!refused("for %i in (a) do echo %i"));
}

#[test]
fn strip_carets_applies_the_escape_rules_to_any_text() {
    assert_eq!(strip_carets("a^&b"), "a&b");
    assert_eq!(strip_carets("a^^b"), "a^b");
    assert_eq!(strip_carets("\"a^&b\""), "\"a^&b\"");
    assert_eq!(strip_carets("end^"), "end");
    assert_eq!(strip_carets("^\"a&b^\""), "\"a&b\"");
    assert_eq!(strip_carets("\"a^\nb^c"), "\"a^\nbc");
    assert_eq!(strip_carets(""), "");
}

#[test]
fn parse_error_messages_are_those_of_cmd() {
    assert_eq!(
        ParseError::UnexpectedToken("&&".to_owned()).to_string(),
        "&& was unexpected at this time."
    );
    assert_eq!(
        ParseError::Syntax.to_string(),
        "The syntax of the command is incorrect."
    );
}

#[test]
fn every_line_of_a_script_goes_from_the_reader_through_the_parser() {
    let script = read_text(
        "@echo off\r\n:start\r\nif exist a.txt (\r\n  echo found\r\n) else (\r\n  echo none\r\n)\r\n\
         for %%i in (1 2) do echo %%i\r\necho a^\r\n&echo b\r\n:: done\r\n",
    );
    let lines: Vec<String> = script
        .lines()
        .iter()
        .map(|line| {
            let text = line.text.replace("%%", "%");
            parsed(&text)
        })
        .collect();
    assert_eq!(
        lines,
        [
            "@[echo| off]",
            "label:start",
            "if{exist a.txt}(block{[echo| found]})else(block{[echo| none]})",
            "for{items %i in 1 2}([echo| %i])",
            "[echo| a&echo b]",
            "comment: done",
        ]
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
