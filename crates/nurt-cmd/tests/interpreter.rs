// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cmd/tests/interpreter.rs
// Responsibility:   Interpreter of batch files and command lines through the public interface.
// Dependencies:     nurt_cmd, tempfile
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The interpreter through its public interface: a script is given as text
//! and the output is read from buffers.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests report a failure by unwrapping"
)]

use std::sync::{Arc, Mutex};

use nurt_cmd::env::{Environment, NoDynamicVariables};
use nurt_cmd::expand::expand_delayed;
use nurt_cmd::interp::{
    CommandLauncher, Interpreter, Io, LaunchOutcome, LaunchRequest, RunResult, SharedBuffer,
};

/// What a run produced.
struct Outcome {
    result: RunResult,
    out: String,
    err: String,
    interpreter: Interpreter,
}

/// Joins script lines with CRLF.
fn script(lines: &[&str]) -> String {
    let mut text = lines.join("\r\n");
    text.push_str("\r\n");
    text
}

/// An environment with the prompt `$G`, so that echo shows `>`.
fn prompt_environment() -> Environment {
    let mut environment = Environment::new();
    environment.set("PROMPT", "$G").unwrap();
    environment
}

fn run_with(lines: &[&str], input: &str, arguments: &str, environment: Environment) -> Outcome {
    let captured = Io::captured(input);
    let mut interpreter = Interpreter::new(environment, captured.io);
    let result = interpreter.run_text(&script(lines), "demo.cmd", arguments);
    Outcome {
        result,
        out: captured.stdout.text(),
        err: captured.stderr.text(),
        interpreter,
    }
}

fn run(lines: &[&str]) -> Outcome {
    run_with(lines, "", "", prompt_environment())
}

fn line_run(line: &str) -> Outcome {
    let captured = Io::captured("");
    let mut interpreter = Interpreter::new(prompt_environment(), captured.io);
    let result = interpreter.run_command_line(line);
    Outcome {
        result,
        out: captured.stdout.text(),
        err: captured.stderr.text(),
        interpreter,
    }
}

// ---- echo ----

#[test]
fn echo_prints_text() {
    let outcome = run(&["@echo off", "echo hello world"]);
    assert_eq!(outcome.out, "hello world\r\n");
    assert_eq!(outcome.result.exit_code, 0);
}

#[test]
fn echo_on_shows_prompt_and_command() {
    let outcome = run(&["echo a"]);
    assert_eq!(outcome.out, ">echo a\r\na\r\n");
}

#[test]
fn echo_off_is_shown_then_silences() {
    let outcome = run(&["echo off", "echo a"]);
    assert_eq!(outcome.out, ">echo off\r\na\r\n");
}

#[test]
fn at_sign_hides_one_command() {
    let outcome = run(&["@echo a", "echo b"]);
    assert_eq!(outcome.out, "a\r\n>echo b\r\nb\r\n");
}

#[test]
fn echo_without_text_reports_state() {
    let outcome = run(&["@echo", "@echo off", "echo", "echo on", "echo"]);
    assert_eq!(
        outcome.out,
        "ECHO is on.\r\nECHO is off.\r\n>echo\r\nECHO is on.\r\n"
    );
}

#[test]
fn echo_dot_colon_paren_write_a_line() {
    let outcome = run(&["@echo off", "echo.", "echo:", "echo(", "echo.x", "echo:y"]);
    assert_eq!(outcome.out, "\r\n\r\n\r\nx\r\ny\r\n");
}

#[test]
fn echo_keeps_all_blanks_after_the_first() {
    let outcome = run(&["@echo off", "echo   a"]);
    assert_eq!(outcome.out, "  a\r\n");
}

#[test]
fn echo_state_is_restored_at_the_end_of_a_file() {
    let outcome = run(&["@echo off"]);
    assert!(outcome.interpreter.echo());
}

// ---- set ----

#[test]
fn set_assigns_and_percent_expands() {
    let outcome = run(&["@echo off", "set x=hello", "echo %x%"]);
    assert_eq!(outcome.out, "hello\r\n");
    assert_eq!(outcome.interpreter.environment().get("X"), Some("hello"));
}

#[test]
fn set_keeps_blanks_of_name_and_value() {
    let outcome = run(&["@echo off", "set a b = c", "echo [%a b %]"]);
    assert_eq!(outcome.out, "[ c]\r\n");
}

#[test]
fn set_quoted_ignores_text_after_the_quote() {
    let outcome = run(&["@echo off", "set \"x=1\" trailing", "echo [%x%]"]);
    assert_eq!(outcome.out, "[1]\r\n");
}

#[test]
fn set_without_value_removes_the_variable() {
    let outcome = run(&["@echo off", "set x=1", "set x=", "echo [%x%]"]);
    assert_eq!(outcome.out, "[]\r\n");
}

#[test]
fn set_lists_variables_in_order() {
    let mut environment = Environment::new();
    environment.set("B", "2").unwrap();
    environment.set("a", "1").unwrap();
    let outcome = run_with(&["@set"], "", "", environment);
    assert_eq!(outcome.out, "a=1\r\nB=2\r\n");
}

#[test]
fn set_prefix_lists_matching_variables() {
    let mut environment = Environment::new();
    environment.set("PA", "1").unwrap();
    environment.set("PB", "2").unwrap();
    environment.set("QC", "3").unwrap();
    let outcome = run_with(&["@set p"], "", "", environment);
    assert_eq!(outcome.out, "PA=1\r\nPB=2\r\n");
}

#[test]
fn set_prefix_without_match_fails() {
    let outcome = run(&["@set nothing", "@echo %errorlevel%"]);
    assert_eq!(outcome.err, "Environment variable nothing not defined\r\n");
    assert_eq!(outcome.out, "1\r\n");
}

#[test]
fn set_a_in_a_file_does_not_print_an_assignment() {
    let outcome = run(&["@echo off", "set /a x=3+4*2", "echo %x%"]);
    assert_eq!(outcome.out, "11\r\n");
}

#[test]
fn set_a_in_a_file_prints_an_expression_without_assignment() {
    let outcome = run(&["@set /a 1+2"]);
    assert_eq!(outcome.out, "3\r\n");
}

#[test]
fn set_a_on_a_command_line_prints_the_result() {
    let outcome = line_run("set /a x=2+3");
    assert_eq!(outcome.out, "5\r\n");
    assert_eq!(outcome.interpreter.environment().get("x"), Some("5"));
}

#[test]
fn set_a_error_goes_to_standard_error() {
    let outcome = run(&["@set /a 1/0"]);
    assert_eq!(outcome.err, "Divide by zero error.\r\n");
    assert_ne!(outcome.result.error_level, 0);
}

#[test]
fn set_p_reads_a_line_from_standard_input() {
    let outcome = run_with(
        &["@set /p v=Name: ", "@echo [%v%]"],
        "abc\r\n",
        "",
        prompt_environment(),
    );
    assert_eq!(outcome.out, "Name: [abc]\r\n");
}

#[test]
fn set_p_at_end_of_input_sets_errorlevel_1() {
    let outcome = run(&["@set /p v=ask: ", "@echo %errorlevel%"]);
    assert_eq!(outcome.out, "ask: 1\r\n");
}

// ---- if ----

#[test]
fn if_compares_strings() {
    let outcome = run(&[
        "@echo off",
        "if \"a\"==\"a\" echo yes",
        "if \"a\"==\"b\" echo no",
        "if not \"a\"==\"b\" echo notb",
    ]);
    assert_eq!(outcome.out, "yes\r\nnotb\r\n");
}

#[test]
fn if_i_ignores_case() {
    let outcome = run(&[
        "@echo off",
        "if /i ABC==abc echo same",
        "if ABC==abc echo case",
    ]);
    assert_eq!(outcome.out, "same\r\n");
}

#[test]
fn if_compares_numbers_only_when_both_are_numbers() {
    let outcome = run(&[
        "@echo off",
        "if 10 gtr 9 echo num",
        "if \"10\" gtr \"9\" echo str",
        "if 0x10 equ 16 echo hex",
    ]);
    assert_eq!(outcome.out, "num\r\nhex\r\n");
}

#[test]
fn if_defined_tests_a_variable() {
    let outcome = run(&[
        "@echo off",
        "set x=1",
        "if defined x echo d",
        "if defined y echo u",
        "if not defined y echo nd",
    ]);
    assert_eq!(outcome.out, "d\r\nnd\r\n");
}

#[test]
fn if_exist_tests_files_and_wildcards() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("data.txt");
    std::fs::write(&file, "x").unwrap();
    let file_text = file.to_string_lossy().into_owned();
    let wildcard = format!("{}/*.txt", directory.path().to_string_lossy());
    let exist = format!("if exist \"{file_text}\" echo found");
    let missing = format!("if not exist \"{file_text}x\" echo missing");
    let pattern = format!("if exist \"{wildcard}\" echo pattern");
    let outcome = run(&["@echo off", &exist, &missing, &pattern]);
    assert_eq!(outcome.out, "found\r\nmissing\r\npattern\r\n");
}

#[test]
fn if_errorlevel_is_greater_or_equal() {
    let outcome = run(&[
        "@echo off",
        "nosuch 2>nul",
        "if errorlevel 9009 echo big",
        "if errorlevel 9010 echo bigger",
        "if not errorlevel 9010 echo notbigger",
    ]);
    assert_eq!(outcome.out, "big\r\nnotbigger\r\n");
}

#[test]
fn if_else_runs_one_branch() {
    let outcome = run(&[
        "@echo off",
        "if 1==2 (echo a) else (echo b)",
        "if 1==1 (echo c) else (echo d)",
    ]);
    assert_eq!(outcome.out, "b\r\nc\r\n");
}

#[test]
fn if_runs_a_multi_line_block() {
    let outcome = run(&["@echo off", "if 1==1 (", "echo one", "echo two", ")"]);
    assert_eq!(outcome.out, "one\r\ntwo\r\n");
}

#[test]
fn if_cmdextversion_tests_the_version() {
    let outcome = run(&[
        "@echo off",
        "if cmdextversion 2 echo ext",
        "if cmdextversion 3 echo no",
    ]);
    assert_eq!(outcome.out, "ext\r\n");
}

// ---- goto ----

#[test]
fn goto_skips_lines() {
    let outcome = run(&["@echo off", "goto skip", "echo bad", ":skip", "echo good"]);
    assert_eq!(outcome.out, "good\r\n");
}

#[test]
fn goto_eof_ends_the_file() {
    let outcome = run(&["@echo off", "echo a", "goto :eof", "echo b"]);
    assert_eq!(outcome.out, "a\r\n");
}

#[test]
fn goto_label_is_not_case_sensitive() {
    let outcome = run(&["@echo off", "goto END", "echo bad", ":end", "echo ok"]);
    assert_eq!(outcome.out, "ok\r\n");
}

#[test]
fn goto_missing_label_ends_the_file_with_errorlevel_1() {
    let outcome = run(&["@echo off", "goto nowhere", "echo not reached"]);
    assert_eq!(outcome.out, "");
    assert_eq!(
        outcome.err,
        "The system cannot find the batch label specified - nowhere\r\n"
    );
    assert_eq!(outcome.result.error_level, 1);
}

#[test]
fn goto_builds_a_loop() {
    let outcome = run(&[
        "@echo off",
        "set /a n=0",
        ":again",
        "set /a n+=1",
        "if %n% lss 3 goto again",
        "echo n=%n%",
    ]);
    assert_eq!(outcome.out, "n=3\r\n");
}

// ---- call ----

#[test]
fn call_label_has_its_own_arguments() {
    let outcome = run(&[
        "@echo off",
        "call :sub one two",
        "echo back %errorlevel%",
        "goto :eof",
        ":sub",
        "echo args %1 %2",
        "exit /b 3",
    ]);
    assert_eq!(outcome.out, "args one two\r\nback 3\r\n");
}

#[test]
fn call_label_returns_at_the_end_of_the_file() {
    let outcome = run(&[
        "@echo off",
        "call :show a",
        "call :show b",
        "goto :eof",
        ":show",
        "echo [%1]",
    ]);
    assert_eq!(outcome.out, "[a]\r\n[b]\r\n");
}

#[test]
fn call_expands_percent_a_second_time() {
    let outcome = run(&["@echo off", "set x=1", "set n=x", "call echo %%%n%%%"]);
    assert_eq!(outcome.out, "1\r\n");
}

#[test]
fn call_missing_label_continues_with_errorlevel_1() {
    let outcome = run(&["@echo off", "call :nolabel", "echo after %errorlevel%"]);
    assert_eq!(
        outcome.err,
        "The system cannot find the batch label specified - nolabel\r\n"
    );
    assert_eq!(outcome.out, "after 1\r\n");
}

#[test]
fn call_nests_deeply() {
    let outcome = run(&[
        "@echo off",
        "set /a n=0",
        "call :r",
        "echo done %n%",
        "goto :eof",
        ":r",
        "set /a n+=1",
        "if %n% lss 200 call :r",
    ]);
    assert_eq!(outcome.out, "done 200\r\n");
}

// ---- exit and ERRORLEVEL ----

#[test]
fn exit_b_ends_the_file_with_a_code() {
    let outcome = run(&["@echo off", "exit /b 7", "echo no"]);
    assert_eq!(outcome.out, "");
    assert_eq!(outcome.result.exit_code, 7);
    assert_eq!(outcome.result.error_level, 7);
    assert!(!outcome.result.exited);
}

#[test]
fn exit_ends_the_interpreter() {
    let outcome = run(&["@echo off", "echo a", "exit 5", "echo b"]);
    assert_eq!(outcome.out, "a\r\n");
    assert_eq!(outcome.result.exit_code, 5);
    assert!(outcome.result.exited);
}

#[test]
fn exit_inside_a_call_ends_everything() {
    let outcome = run(&[
        "@echo off",
        "call :f",
        "echo no",
        "goto :eof",
        ":f",
        "exit 9",
    ]);
    assert_eq!(outcome.out, "");
    assert_eq!(outcome.result.exit_code, 9);
    assert!(outcome.result.exited);
}

#[test]
fn exit_b_without_a_code_keeps_the_errorlevel() {
    let outcome = run(&["@echo off", "nosuch 2>nul", "exit /b"]);
    assert_eq!(outcome.result.exit_code, 9009);
}

#[test]
fn errorlevel_variable_is_dynamic() {
    let outcome = run(&[
        "@echo off",
        "call :f",
        "echo %errorlevel%",
        "goto :eof",
        ":f",
        "exit /b 12",
    ]);
    assert_eq!(outcome.out, "12\r\n");
}

#[test]
fn a_defined_errorlevel_variable_wins() {
    let outcome = run(&["@echo off", "set errorlevel=5", "echo %errorlevel%"]);
    assert_eq!(outcome.out, "5\r\n");
}

#[test]
fn a_command_that_is_not_found_sets_9009() {
    let outcome = run(&["@nosuch arg"]);
    assert_eq!(
        outcome.err,
        "'nosuch' is not recognized as an internal or external command,\r\noperable program or batch file.\r\n"
    );
    assert_eq!(outcome.result.error_level, 9009);
}

// ---- shift and arguments ----

#[test]
fn shift_moves_arguments_and_keeps_percent_star() {
    let outcome = run_with(
        &["@echo off", "echo %1 %2", "shift", "echo %1 %2 %*"],
        "",
        "a b c",
        prompt_environment(),
    );
    assert_eq!(outcome.out, "a b\r\nb c a b c\r\n");
}

#[test]
fn shift_n_starts_at_the_given_argument() {
    let outcome = run_with(
        &["@echo off", "shift /2", "echo %1 %2"],
        "",
        "a b c",
        prompt_environment(),
    );
    assert_eq!(outcome.out, "a c\r\n");
}

#[test]
fn arguments_keep_their_quotes() {
    let outcome = run_with(
        &["@echo off", "echo [%1] [%2]"],
        "",
        "one \"two three\"",
        prompt_environment(),
    );
    assert_eq!(outcome.out, "[one] [\"two three\"]\r\n");
}

// ---- setlocal ----

#[test]
fn endlocal_restores_the_environment() {
    let outcome = run(&[
        "@echo off",
        "set x=1",
        "setlocal",
        "set x=2",
        "echo %x%",
        "endlocal",
        "echo %x%",
    ]);
    assert_eq!(outcome.out, "2\r\n1\r\n");
}

#[test]
fn a_subroutine_ends_its_setlocal_on_return() {
    let outcome = run(&[
        "@echo off",
        "set x=1",
        "call :f",
        "echo %x%",
        "goto :eof",
        ":f",
        "setlocal",
        "set x=2",
    ]);
    assert_eq!(outcome.out, "1\r\n");
}

#[test]
fn the_end_of_a_file_ends_its_setlocal() {
    let outcome = run(&["setlocal", "set x=1"]);
    assert_eq!(outcome.interpreter.environment().get("x"), None);
}

#[test]
fn endlocal_without_setlocal_does_nothing() {
    let outcome = run(&["@echo off", "set x=1", "endlocal", "echo %x%"]);
    assert_eq!(outcome.out, "1\r\n");
}

#[test]
fn endlocal_with_set_keeps_a_value_read_before() {
    let outcome = run(&[
        "@echo off",
        "setlocal",
        "set y=kept",
        "endlocal & set x=%y%",
        "echo [%x%] [%y%]",
    ]);
    assert_eq!(outcome.out, "[kept] []\r\n");
}

#[test]
fn setlocal_allows_32_levels_and_refuses_the_33rd() {
    let mut lines: Vec<&str> = vec!["@setlocal"; 32];
    lines.push("@echo %errorlevel%");
    let within = run(&lines);
    assert_eq!(within.out, "0\r\n");
    let mut lines: Vec<&str> = vec!["@setlocal"; 33];
    lines.push("@echo %errorlevel%");
    let beyond = run(&lines);
    assert_eq!(beyond.out, "1\r\n");
    assert_eq!(beyond.err, "The syntax of the command is incorrect.\r\n");
}

#[test]
fn setlocal_with_an_unknown_option_fails() {
    let outcome = run(&["@setlocal bogus", "@echo %errorlevel%"]);
    assert_eq!(outcome.out, "1\r\n");
    assert_eq!(outcome.err, "The syntax of the command is incorrect.\r\n");
}

#[test]
fn endlocal_returns_delayed_expansion_to_its_old_state() {
    let outcome = run(&[
        "@echo off",
        "setlocal EnableDelayedExpansion",
        "set x=1",
        "echo !x!",
        "endlocal",
        "set x=2",
        "echo !x!",
    ]);
    assert_eq!(outcome.out, "1\r\n!x!\r\n");
}

// ---- delayed expansion ----

#[test]
fn delayed_expansion_is_off_by_default() {
    let outcome = run(&["@echo off", "set x=1", "echo !x!"]);
    assert_eq!(outcome.out, "!x!\r\n");
}

#[test]
fn delayed_expansion_sees_changes_inside_a_block() {
    let outcome = run(&[
        "@echo off",
        "setlocal EnableDelayedExpansion",
        "set x=1",
        "if 1==1 (",
        "set x=2",
        "echo !x! %x%",
        ")",
    ]);
    assert_eq!(outcome.out, "2 1\r\n");
}

#[test]
fn delayed_expansion_substitutes_and_cuts() {
    let outcome = run(&[
        "@echo off",
        "setlocal EnableDelayedExpansion",
        "set \"s=hello\"",
        "echo !s:l=L! !s:~1,3!",
    ]);
    assert_eq!(outcome.out, "heLLo ell\r\n");
}

#[test]
fn delayed_expansion_keeps_an_escaped_exclamation_mark() {
    let outcome = run(&["@echo off", "setlocal EnableDelayedExpansion", "echo hi^^!"]);
    assert_eq!(outcome.out, "hi!\r\n");
}

#[test]
fn delayed_expansion_drops_an_unclosed_exclamation_mark() {
    let outcome = run(&["@echo off", "setlocal EnableDelayedExpansion", "echo a!b"]);
    assert_eq!(outcome.out, "ab\r\n");
}

#[test]
fn delayed_expansion_can_be_enabled_by_the_host() {
    let captured = Io::captured("");
    let mut interpreter = Interpreter::new(prompt_environment(), captured.io);
    interpreter.set_delayed_expansion(true);
    interpreter.run_command_line("set x=1& echo !x!");
    assert_eq!(captured.stdout.text(), "1\r\n");
}

#[test]
fn expand_delayed_follows_the_rules_of_the_specification() {
    let mut environment = Environment::new();
    environment.set("v", "a-b-c").unwrap();
    let expand = |text: &str, extensions: bool| {
        expand_delayed(text, &environment, &NoDynamicVariables, extensions).unwrap()
    };
    assert_eq!(expand("no marks ^ here", true), "no marks ^ here");
    assert_eq!(expand("!v!", true), "a-b-c");
    assert_eq!(expand("!V:-=+!", true), "a+b+c");
    assert_eq!(expand("!v:*-=!", true), "b-c");
    assert_eq!(expand("!v:~-1!", true), "c");
    assert_eq!(expand("!v:-=+!", false), "");
    assert_eq!(expand("\"^!v!\"", true), "\"^a-b-c\"");
    assert_eq!(expand("!missing!x", true), "x");
    assert_eq!(expand("a!", true), "a");
}

// ---- command lines ----

#[test]
fn a_command_line_keeps_an_undefined_variable() {
    let outcome = line_run("echo %nope%");
    assert_eq!(outcome.out, "%nope%\r\n");
}

#[test]
fn a_command_line_is_not_displayed() {
    let outcome = line_run("echo shown once");
    assert_eq!(outcome.out, "shown once\r\n");
}

#[test]
fn exit_b_on_a_command_line_ends_the_interpreter() {
    let outcome = line_run("exit /b 4");
    assert_eq!(outcome.result.exit_code, 4);
    assert!(outcome.result.exited);
}

#[test]
fn setlocal_ends_with_a_command_line_but_stays_at_the_prompt() {
    let captured = Io::captured("");
    let mut interpreter = Interpreter::new(prompt_environment(), captured.io);
    interpreter.run_command_line("set x=1& setlocal& set x=2");
    assert_eq!(interpreter.environment().get("x"), Some("1"));
    interpreter.run_interactive_line("setlocal");
    interpreter.run_interactive_line("set x=3");
    assert_eq!(interpreter.environment().get("x"), Some("3"));
    interpreter.run_interactive_line("endlocal");
    assert_eq!(interpreter.environment().get("x"), Some("1"));
}

// ---- operators and blocks ----

#[test]
fn and_or_follow_the_status_of_the_left_side() {
    let outcome = run(&[
        "@echo off",
        "nosuch 2>nul && echo A || echo B",
        "set x=1 && echo C || echo D",
    ]);
    assert_eq!(outcome.out, "B\r\nC \r\n");
}

#[test]
fn ampersand_runs_both_commands() {
    let outcome = run(&["@echo off", "echo a & echo b"]);
    assert_eq!(outcome.out, "a \r\nb\r\n");
}

#[test]
fn a_block_runs_its_commands_in_order() {
    let outcome = run(&["@echo off", "(echo a & echo b)", "(", "echo c", ")"]);
    assert_eq!(outcome.out, "a \r\nb\r\nc\r\n");
}

#[test]
fn rem_ignores_operators() {
    let outcome = run(&["@echo off", "rem a & echo b", "echo c"]);
    assert_eq!(outcome.out, "c\r\n");
}

#[test]
fn labels_and_comments_do_nothing() {
    let outcome = run(&["@echo off", ":label", ":: comment", "echo ok"]);
    assert_eq!(outcome.out, "ok\r\n");
}

#[test]
fn a_block_shows_each_command_when_echo_is_on() {
    let outcome = run(&["(", "echo a", "echo b", ")"]);
    assert_eq!(outcome.out, ">echo a\r\na\r\n>echo b\r\nb\r\n");
}

// ---- redirections ----

/// The path of `name` in `directory`, written for a script with forward
/// slashes, which Windows accepts.
fn in_directory(directory: &tempfile::TempDir, name: &str) -> String {
    format!(
        "{}/{name}",
        directory.path().to_string_lossy().replace('\\', "/")
    )
}

#[test]
fn redirection_writes_a_file() {
    let directory = tempfile::tempdir().unwrap();
    let path = in_directory(&directory, "out.txt");
    let line = format!("echo a>\"{path}\"");
    let outcome = run(&["@echo off", &line]);
    assert_eq!(outcome.out, "");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "a\r\n");
}

#[test]
fn redirection_appends_to_a_file() {
    let directory = tempfile::tempdir().unwrap();
    let path = in_directory(&directory, "log.txt");
    let first = format!("echo one>\"{path}\"");
    let second = format!("echo two>>\"{path}\"");
    run(&["@echo off", &first, &second]);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\r\ntwo\r\n");
}

#[test]
fn redirection_of_a_group_covers_all_its_commands() {
    let directory = tempfile::tempdir().unwrap();
    let path = in_directory(&directory, "group.txt");
    let line = format!("(echo a& echo b)>\"{path}\"");
    let outcome = run(&["@echo off", &line, "echo after"]);
    assert_eq!(outcome.out, "after\r\n");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "a\r\nb\r\n");
}

#[test]
fn redirection_to_nul_discards_output() {
    let outcome = run(&["@echo off", "echo hidden>nul", "echo shown"]);
    assert_eq!(outcome.out, "shown\r\n");
}

#[test]
fn a_device_name_counts_with_an_extension() {
    let outcome = run(&["@echo off", "echo hidden>nul.txt", "echo shown"]);
    assert_eq!(outcome.out, "shown\r\n");
}

#[test]
fn redirection_to_con_reaches_the_console() {
    let outcome = run(&["@echo off", "echo text>con"]);
    assert_eq!(outcome.out, "text\r\n");
}

#[test]
fn handle_1_can_go_to_standard_error() {
    let outcome = run(&["@echo off", "echo oops>&2"]);
    assert_eq!(outcome.out, "");
    assert_eq!(outcome.err, "oops\r\n");
}

#[test]
fn handle_2_can_go_to_standard_output() {
    let outcome = run(&["@echo off", "nosuch 2>&1"]);
    assert_eq!(
        outcome.out,
        "'nosuch' is not recognized as an internal or external command,\r\noperable program or batch file.\r\n"
    );
    assert_eq!(outcome.err, "");
}

#[test]
fn redirections_apply_from_left_to_right() {
    let message = "'nosuch' is not recognized as an internal or external command,\r\noperable program or batch file.\r\n";
    let directory = tempfile::tempdir().unwrap();
    let first = in_directory(&directory, "first.txt");
    let second = in_directory(&directory, "second.txt");
    let before = format!("nosuch 2>&1 >\"{first}\"");
    let after = format!("nosuch >\"{second}\" 2>&1");
    let outcome = run(&["@echo off", &before, &after]);
    assert_eq!(outcome.out, message);
    assert_eq!(outcome.err, "");
    assert_eq!(std::fs::read_to_string(&first).unwrap(), "");
    assert_eq!(std::fs::read_to_string(&second).unwrap(), message);
}

#[test]
fn input_redirection_feeds_set_p() {
    let directory = tempfile::tempdir().unwrap();
    let path = in_directory(&directory, "in.txt");
    std::fs::write(&path, "line one\r\nline two\r\n").unwrap();
    let line = format!("set /p v=<\"{path}\"");
    let outcome = run(&["@echo off", &line, "echo [%v%]"]);
    assert_eq!(outcome.out, "[line one]\r\n");
}

#[test]
fn a_missing_input_file_skips_the_command() {
    let directory = tempfile::tempdir().unwrap();
    let path = in_directory(&directory, "missing.txt");
    let line = format!("echo x<\"{path}\"");
    let outcome = run(&["@echo off", &line, "echo %errorlevel%"]);
    assert_eq!(
        outcome.err,
        "The system cannot find the file specified.\r\n"
    );
    assert_eq!(outcome.out, "1\r\n");
}

#[test]
fn a_missing_directory_for_output_is_reported() {
    let directory = tempfile::tempdir().unwrap();
    let path = in_directory(&directory, "no/such/out.txt");
    let line = format!("echo x>\"{path}\"");
    let outcome = run(&["@echo off", &line, "echo %errorlevel%"]);
    assert_eq!(
        outcome.err,
        "The system cannot find the path specified.\r\n"
    );
    assert_eq!(outcome.out, "1\r\n");
}

#[test]
fn the_expanded_variable_names_the_target() {
    let directory = tempfile::tempdir().unwrap();
    let path = in_directory(&directory, "var.txt");
    let set = format!("set \"f={path}\"");
    let outcome = run(&["@echo off", &set, "echo viavar>\"%f%\""]);
    assert_eq!(outcome.out, "");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "viavar\r\n");
}

// ---- pipes ----

#[test]
fn a_pipe_feeds_the_left_output_to_the_right_input() {
    let outcome = run(&["@echo off", "echo data| set /p v=got:"]);
    assert_eq!(outcome.out, "got:");
}

#[test]
fn a_pipe_discards_the_environment_changes_of_both_sides() {
    let outcome = run(&["@echo off", "set a=1| set b=2", "echo [%a%] [%b%]"]);
    assert_eq!(outcome.out, "[] []\r\n");
}

#[test]
fn a_pipe_takes_the_status_of_its_last_command() {
    let outcome = run(&["@echo off", "echo one| echo two", "echo three"]);
    assert_eq!(outcome.out, "two\r\nthree\r\n");
}

// ---- programs, tracing and encodings ----

/// A launcher that records its requests and reports an exit code.
struct Recorder {
    seen: Mutex<Vec<(String, String, bool)>>,
}

impl CommandLauncher for Recorder {
    fn launch(&self, _interpreter: &mut Interpreter, request: &LaunchRequest<'_>) -> LaunchOutcome {
        self.seen.lock().unwrap().push((
            request.name.to_owned(),
            request.arguments.to_owned(),
            request.via_call,
        ));
        let _ = request.io.write_line(1, "launched");
        LaunchOutcome::Finished(3)
    }
}

/// A launcher whose program ends the interpreter.
struct Quitter;

impl CommandLauncher for Quitter {
    fn launch(
        &self,
        _interpreter: &mut Interpreter,
        _request: &LaunchRequest<'_>,
    ) -> LaunchOutcome {
        LaunchOutcome::Exit(8)
    }
}

#[test]
fn the_launcher_receives_what_is_not_an_internal_command() {
    let recorder = Arc::new(Recorder {
        seen: Mutex::new(Vec::new()),
    });
    let captured = Io::captured("");
    let mut interpreter = Interpreter::new(prompt_environment(), captured.io);
    interpreter.set_launcher(recorder.clone());
    let text = script(&["@prog.exe -a \"b c\"", "@echo %errorlevel%", "@call tool x"]);
    let result = interpreter.run_text(&text, "demo.cmd", "");
    assert_eq!(captured.stdout.text(), "launched\r\n3\r\nlaunched\r\n");
    let seen = recorder.seen.lock().unwrap().clone();
    assert_eq!(
        seen,
        vec![
            ("prog.exe".to_owned(), " -a \"b c\"".to_owned(), false),
            ("tool".to_owned(), " x".to_owned(), true),
        ]
    );
    assert_eq!(result.exit_code, 3);
}

#[test]
fn an_exit_from_the_launcher_ends_the_interpreter() {
    let captured = Io::captured("");
    let mut interpreter = Interpreter::new(prompt_environment(), captured.io);
    interpreter.set_launcher(Arc::new(Quitter));
    let result = interpreter.run_text(&script(&["@prog", "@echo no"]), "demo.cmd", "");
    assert_eq!(result.exit_code, 8);
    assert!(result.exited);
    assert_eq!(captured.stdout.text(), "");
}

#[test]
fn trace_writes_each_command_to_standard_error() {
    let mut environment = prompt_environment();
    environment.set("NURT_CMD_TRACE", "1").unwrap();
    let outcome = run_with(
        &["@echo hi", "@call :f", "@goto :eof", ":f", "@echo in"],
        "",
        "",
        environment,
    );
    assert_eq!(outcome.out, "hi\r\nin\r\n");
    assert_eq!(
        outcome.err,
        "+1 echo hi\r\n+1 call :f\r\n+2 echo in\r\n+1 goto :eof\r\n"
    );
}

#[test]
fn a_script_in_a_code_page_is_decoded() {
    let captured = Io::captured("");
    let mut interpreter = Interpreter::new(prompt_environment(), captured.io);
    let result = interpreter.run_bytes(b"@echo \x82\r\n", 852, "demo.cmd", "");
    assert_eq!(captured.stdout.text(), "\u{e9}\r\n");
    assert_eq!(result.exit_code, 0);
}

#[test]
fn calls_nested_too_deeply_end_the_run() {
    let outcome = run(&[
        "@echo off",
        "call :r",
        "echo not reached",
        "goto :eof",
        ":r",
        "call :r",
    ]);
    assert_eq!(outcome.out, "");
    assert_eq!(outcome.err, "Out of memory\r\n");
    assert_eq!(outcome.result.error_level, 1);
}

#[test]
fn output_handles_can_be_captured_apart() {
    let stdout = SharedBuffer::default();
    let stderr = SharedBuffer::default();
    let io = Io::new(
        Box::new(std::io::empty()),
        Box::new(stdout.clone()),
        Box::new(stderr.clone()),
    );
    let mut interpreter = Interpreter::new(prompt_environment(), io);
    interpreter.run_command_line("echo out& nosuch");
    assert_eq!(stdout.text(), "out\r\n");
    assert!(stderr.text().starts_with("'nosuch' is not recognized"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
