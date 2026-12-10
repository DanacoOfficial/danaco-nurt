// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cmd/tests/processes.rs
// Responsibility:   Programs, batch files, pipes between processes and start through the public interface.
// Dependencies:     nurt_cmd, tempfile
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Programs, batch files, pipes and `start` through the public interface.
//!
//! The tests of batch files and of pipes between internal commands run on
//! every system. The tests that start programs use programs that the system
//! has: the POSIX tools on Unix systems and the tools of `System32` on Windows.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests report a failure by unwrapping"
)]

use std::path::Path;
use std::sync::Arc;

use nurt_cmd::env::Environment;
use nurt_cmd::interp::{Interpreter, Io, RunResult};
use nurt_cmd::launch::ProcessLauncher;

/// What a run produced.
struct Outcome {
    result: RunResult,
    out: String,
    err: String,
    interpreter: Interpreter,
}

/// The environment of the process with an empty prompt text, so that the
/// display of echo is predictable.
fn process_environment() -> Environment {
    let mut environment = Environment::from_process();
    environment.set("PROMPT", "$G").unwrap();
    environment
}

/// Joins script lines with CRLF.
fn script(lines: &[&str]) -> String {
    let mut text = lines.join("\r\n");
    text.push_str("\r\n");
    text
}

/// Runs the script `lines` with the launcher of programs.
fn run_script_with(lines: &[&str], input: &str, environment: Environment) -> Outcome {
    let captured = Io::captured(input);
    let mut interpreter = Interpreter::new(environment, captured.io);
    interpreter.set_launcher(Arc::new(ProcessLauncher::new()));
    let result = interpreter.run_text(&script(lines), "outer.cmd", "");
    Outcome {
        result,
        out: captured.stdout.text(),
        err: captured.stderr.text(),
        interpreter,
    }
}

fn run_script(lines: &[&str]) -> Outcome {
    run_script_with(lines, "", process_environment())
}

/// Runs one command line as `cmd /c` does.
fn run_line(line: &str) -> Outcome {
    let captured = Io::captured("");
    let mut interpreter = Interpreter::new(process_environment(), captured.io);
    interpreter.set_launcher(Arc::new(ProcessLauncher::new()));
    let result = interpreter.run_command_line(line);
    Outcome {
        result,
        out: captured.stdout.text(),
        err: captured.stderr.text(),
        interpreter,
    }
}

/// Writes a batch file with CRLF line ends and returns its path as text.
fn write_batch(directory: &Path, name: &str, lines: &[&str]) -> String {
    let path = directory.join(name);
    std::fs::write(&path, script(lines)).unwrap();
    path.to_string_lossy().into_owned()
}

// ---- batch files ----

#[test]
fn a_batch_file_called_with_call_shares_the_environment_and_returns() {
    let dir = tempfile::tempdir().unwrap();
    let inner = write_batch(
        dir.path(),
        "inner.cmd",
        &["@echo off", "echo args=%1,%2", "set v=inner", "exit /b 4"],
    );
    let call = format!("call \"{inner}\" one two");
    let outcome = run_script(&["@echo off", &call, "echo level=%errorlevel% v=%v%"]);
    assert_eq!(outcome.out, "args=one,two\r\nlevel=4 v=inner\r\n");
    // `echo` leaves the error level, so the file ends with the code of `call`.
    assert_eq!(outcome.result.exit_code, 4);
}

#[test]
fn a_batch_file_named_without_call_ends_the_calling_file() {
    let dir = tempfile::tempdir().unwrap();
    let inner = write_batch(dir.path(), "inner.cmd", &["@echo off", "echo inner"]);
    let invoke = format!("\"{inner}\"");
    let outcome = run_script(&["@echo off", &invoke, "echo not reached"]);
    assert_eq!(outcome.out, "inner\r\n");
}

#[test]
fn a_batch_file_named_in_a_command_line_lets_the_line_go_on() {
    let dir = tempfile::tempdir().unwrap();
    let inner = write_batch(dir.path(), "inner.cmd", &["@echo off", "echo inner"]);
    let outcome = run_line(&format!("\"{inner}\" & echo after"));
    assert_eq!(outcome.out, "inner\r\nafter\r\n");
}

#[test]
fn exit_without_b_in_a_called_batch_file_ends_the_interpreter() {
    let dir = tempfile::tempdir().unwrap();
    let inner = write_batch(dir.path(), "inner.cmd", &["@echo off", "exit 7"]);
    let call = format!("call \"{inner}\"");
    let outcome = run_script(&["@echo off", &call, "echo not reached"]);
    assert_eq!(outcome.out, "");
    assert_eq!(outcome.result.exit_code, 7);
    assert!(outcome.result.exited);
}

#[test]
fn setlocal_of_a_called_batch_file_ends_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let inner = write_batch(
        dir.path(),
        "inner.cmd",
        &["@echo off", "setlocal", "set w=1"],
    );
    let call = format!("call \"{inner}\"");
    let outcome = run_script(&["@echo off", &call, "echo [%w%]"]);
    assert_eq!(outcome.out, "[]\r\n");
}

#[test]
fn a_batch_file_is_found_through_path_and_pathext() {
    let dir = tempfile::tempdir().unwrap();
    write_batch(
        dir.path(),
        "found_by_path.cmd",
        &["@echo off", "echo found %1"],
    );
    let mut environment = process_environment();
    environment
        .set("PATH", &dir.path().to_string_lossy())
        .unwrap();
    environment.set("PATHEXT", ".EXE;.CMD").unwrap();
    let outcome = run_script_with(&["@echo off", "found_by_path x"], "", environment);
    assert_eq!(outcome.out, "found x\r\n");
}

#[test]
fn a_command_that_is_not_found_sets_errorlevel_9009() {
    let outcome = run_script(&[
        "@echo off",
        "no_such_program_for_nurt_tests",
        "echo %errorlevel%",
    ]);
    assert!(outcome.err.contains("is not recognized"));
    assert_eq!(outcome.out, "9009\r\n");
}

#[test]
fn calls_nested_without_end_stop_with_out_of_memory() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("loop.cmd");
    let text = path.to_string_lossy().into_owned();
    std::fs::write(&path, script(&["@echo off", &format!("call \"{text}\"")])).unwrap();
    let outcome = run_script(&["@echo off", &format!("call \"{text}\""), "echo not reached"]);
    assert!(outcome.err.contains("Out of memory"));
    assert!(!outcome.out.contains("not reached"));
}

// ---- pipes between internal commands ----

#[test]
fn a_pipe_between_internal_commands_runs_both_sides() {
    let outcome = run_script(&["@echo off", "echo data| set /p v=got:"]);
    assert_eq!(outcome.out, "got:");
}

#[test]
fn a_block_can_feed_a_pipe() {
    let outcome = run_script(&["@echo off", "(echo one& echo two)| set /p a="]);
    assert_eq!(outcome.out, "");
    assert_eq!(outcome.result.exit_code, 0);
}

#[test]
fn the_environment_of_a_pipe_is_discarded() {
    let outcome = run_script(&["@echo off", "set a=1| set b=2", "echo [%a%][%b%]"]);
    assert_eq!(outcome.out, "[][]\r\n");
    assert!(outcome.interpreter.environment().get("a").is_none());
}

// ---- programs on Unix systems ----

#[cfg(unix)]
mod unix {
    use super::*;

    #[test]
    fn the_output_of_a_program_reaches_the_handle_of_the_command() {
        let outcome = run_line("printf hello");
        assert_eq!(outcome.out, "hello");
        assert_eq!(outcome.result.exit_code, 0);
    }

    #[test]
    fn the_exit_code_of_a_program_is_the_errorlevel() {
        let outcome = run_script(&["@echo off", "sh -c \"exit 3\"", "echo %errorlevel%"]);
        assert_eq!(outcome.out, "3\r\n");
    }

    #[test]
    fn a_quoted_argument_reaches_the_program_as_one_argument() {
        let outcome = run_line("sh -c \"echo a b\"");
        assert_eq!(outcome.out, "a b\n");
    }

    #[test]
    fn the_environment_of_the_interpreter_is_the_environment_of_the_program() {
        let outcome = run_script(&[
            "@echo off",
            "set NURT_PROCESS_TEST=from-interpreter",
            "sh -c \"printf $NURT_PROCESS_TEST\"",
        ]);
        assert_eq!(outcome.out, "from-interpreter");
    }

    #[test]
    fn an_internal_command_can_feed_a_program_through_a_pipe() {
        let outcome = run_script(&["@echo off", "echo hi| cat"]);
        assert_eq!(outcome.out, "hi\r\n");
    }

    #[test]
    fn a_program_can_feed_a_program_through_a_pipe() {
        let outcome = run_script(&[
            "@echo off",
            "sh -c \"printf 'b\\na\\n'\" | sh -c sort",
            "echo done",
        ]);
        assert_eq!(outcome.out, "a\nb\ndone\r\n");
    }

    #[test]
    fn the_status_of_a_pipe_is_the_status_of_the_last_command() {
        let outcome = run_script(&[
            "@echo off",
            "sh -c \"exit 5\" | sh -c \"exit 2\"",
            "echo %errorlevel%",
        ]);
        assert_eq!(outcome.out, "2\r\n");
    }

    #[test]
    fn a_pipe_ends_when_the_right_side_stops_reading() {
        let outcome = run_script(&["@echo off", "yes | head -n 1"]);
        assert_eq!(outcome.out, "y\n");
    }

    #[test]
    fn the_output_of_a_program_can_be_redirected_to_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("out.txt");
        let line = format!("sh -c \"echo data\" > \"{}\"", target.display());
        let outcome = run_line(&line);
        assert_eq!(outcome.out, "");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "data\n");
    }

    #[test]
    fn the_input_of_a_program_can_be_redirected_from_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("in.txt");
        std::fs::write(&source, "from file\n").unwrap();
        let outcome = run_line(&format!("cat < \"{}\"", source.display()));
        assert_eq!(outcome.out, "from file\n");
    }

    #[test]
    fn standard_error_can_be_merged_into_standard_output_in_order() {
        let outcome = run_line("sh -c \"echo out; echo err 1>&2\" 2>&1");
        assert_eq!(outcome.out, "out\nerr\n");
        assert_eq!(outcome.err, "");
    }

    #[test]
    fn standard_error_reaches_its_own_handle() {
        let outcome = run_line("sh -c \"echo err 1>&2\"");
        assert_eq!(outcome.out, "");
        assert_eq!(outcome.err, "err\n");
    }

    #[test]
    fn a_program_that_is_not_found_by_the_system_is_not_recognized() {
        let outcome = run_line("no_such_program_for_nurt_tests");
        assert_eq!(outcome.result.exit_code, 9009);
        assert!(outcome.err.contains("is not recognized"));
    }

    #[test]
    fn a_file_that_cannot_be_executed_reports_the_failure() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("plain.exe");
        std::fs::write(&file, "not a program").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        let outcome = run_line(&format!("\"{}\"", file.display()));
        assert_eq!(outcome.result.exit_code, 1);
        assert!(outcome.err.contains("Access is denied"));
    }

    #[test]
    fn start_with_wait_returns_the_exit_code_of_the_program() {
        let outcome = run_script(&[
            "@echo off",
            "start /wait sh -c \"exit 6\"",
            "echo %errorlevel%",
        ]);
        assert_eq!(outcome.out, "6\r\n");
    }

    #[test]
    fn start_with_b_and_wait_shows_the_output_and_returns_the_code() {
        let outcome = run_script(&[
            "@echo off",
            "start \"title\" /b /wait sh -c \"echo shown; exit 9\"",
            "echo %errorlevel%",
        ]);
        assert_eq!(outcome.out, "shown\n9\r\n");
    }

    #[test]
    fn start_without_wait_returns_at_once_with_errorlevel_zero() {
        let outcome = run_script(&["@echo off", "start sh -c \"exit 0\"", "echo %errorlevel%"]);
        assert_eq!(outcome.out, "0\r\n");
    }

    #[test]
    fn start_with_a_missing_directory_fails() {
        let outcome = run_script(&[
            "@echo off",
            "start /d \"/no/such/directory/nurt\" sh -c \"exit 0\"",
            "echo %errorlevel%",
        ]);
        assert_eq!(outcome.out, "1\r\n");
        assert!(outcome.err.contains("cannot find the path"));
    }

    #[test]
    fn start_with_an_unknown_switch_is_a_syntax_error() {
        let outcome = run_script(&["@echo off", "start /bogus prog", "echo %errorlevel%"]);
        assert_eq!(outcome.out, "1\r\n");
        assert!(outcome.err.contains("syntax of the command is incorrect"));
    }

    #[test]
    fn start_with_d_runs_the_program_in_that_directory() {
        let dir = tempfile::tempdir().unwrap();
        let line = format!(
            "start /b /wait /d \"{}\" sh -c \"test -f marker && exit 0 || exit 12\"",
            dir.path().display()
        );
        std::fs::write(dir.path().join("marker"), "x").unwrap();
        let outcome = run_script(&["@echo off", &line, "echo %errorlevel%"]);
        assert_eq!(outcome.out, "0\r\n");
    }
}

// ---- programs on Windows ----

#[cfg(windows)]
mod windows {
    use super::*;

    #[test]
    fn a_program_runs_and_its_output_is_captured() {
        let outcome = run_line("hostname");
        assert_eq!(outcome.result.exit_code, 0);
        assert!(!outcome.out.trim().is_empty());
    }

    #[test]
    fn the_exit_code_of_a_program_is_the_errorlevel() {
        // `where.exe` ends with 1 when it finds nothing. The earlier
        // `findstr /c:zzz nul` ended with 2 on the runners of the CI.
        let outcome = run_script(&[
            "@echo off",
            "where /q nurt-test-no-such-program",
            "echo %errorlevel%",
        ]);
        assert_eq!(outcome.out, "1\r\n", "{}", outcome.err);
    }

    #[test]
    fn an_internal_command_can_feed_a_program_through_a_pipe() {
        let outcome = run_script(&["@echo off", "echo hello| findstr hello"]);
        assert!(outcome.out.contains("hello"));
    }

    #[test]
    fn start_with_b_and_wait_returns_the_exit_code_of_the_program() {
        let outcome = run_script(&[
            "@echo off",
            "start /b /wait findstr /c:zzz nul",
            "echo %errorlevel%",
        ]);
        assert!(outcome.out.ends_with("1\r\n"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
