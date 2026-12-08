// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-proc/src/stage/run/line_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (line_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn programs(text: &str) -> Vec<Vec<String>> {
    parse(text).unwrap().programs
}

fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

#[test]
fn words_and_pipes_split_programs() {
    assert_eq!(
        programs("git log --oneline | grep fix | wc -l"),
        vec![
            strings(&["git", "log", "--oneline"]),
            strings(&["grep", "fix"]),
            strings(&["wc", "-l"]),
        ]
    );
    assert_eq!(
        programs("go test ./..."),
        vec![strings(&["go", "test", "./..."])]
    );
}

#[test]
fn a_pipe_without_spaces_still_separates() {
    assert_eq!(programs("a|b"), vec![strings(&["a"]), strings(&["b"])]);
}

#[test]
fn quotes_keep_spaces_and_pipes() {
    assert_eq!(
        programs("grep 'a | b' \"c d\" e\\ f"),
        vec![strings(&["grep", "a | b", "c d", "e f"])]
    );
    assert_eq!(
        programs(r#"echo "say \"hi\" \\ done""#),
        vec![strings(&["echo", "say \"hi\" \\ done"])]
    );
    assert_eq!(programs("echo ''"), vec![strings(&["echo", ""])]);
}

#[test]
fn redirections_describe_the_pipe() {
    let line = parse("sort < in.txt | uniq > out.txt 2>> err.txt").unwrap();
    assert_eq!(line.stdin.as_deref(), Some("in.txt"));
    assert_eq!(line.stdout, Some(("out.txt".to_owned(), false)));
    assert_eq!(line.stderr, Some(("err.txt".to_owned(), true)));
    let merged = parse("make 2>&1 | tee-less").unwrap();
    assert!(merged.merge);
    assert_eq!(merged.programs.len(), 2);
}

#[test]
fn what_a_shell_expands_is_refused() {
    for text in [
        "echo $HOME",
        "echo `date`",
        "ls *.rs",
        "a && b",
        "a; b",
        "a || b",
        "echo ~",
        "echo \"$x\"",
        "echo {a,b}",
        "echo (x)",
        "a & b",
        "#comment",
    ] {
        let error = parse(text).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue, "{text}");
    }
}

#[test]
fn single_quotes_mean_the_character() {
    assert_eq!(
        programs("echo '$HOME' '*.rs' 'a;b'"),
        vec![strings(&["echo", "$HOME", "*.rs", "a;b"])]
    );
}

#[test]
fn broken_lines_are_refused() {
    for text in [
        "",
        "   ",
        "| a",
        "a |",
        "a | | b",
        "echo 'x",
        "echo \"x",
        "a >",
        "a > b > c",
        "a | b < in",
        "a 2>&1 2> f",
        "a\\",
    ] {
        assert!(parse(text).is_err(), "{text}");
    }
}

#[test]
fn a_call_with_a_line_gets_command_and_redirections() {
    let args = BoundArgs::new("run").with(
        "line",
        ArgValue::Value(Value::Text("a x | b > out.txt 2>&1".to_owned())),
        false,
    );
    let expanded = expand(&args).unwrap().unwrap();
    assert_eq!(
        expanded.value("command"),
        Some(&Value::List(vec![
            words(&strings(&["a", "x"])),
            words(&strings(&["b"])),
        ]))
    );
    assert_eq!(
        expanded.value("stdout"),
        Some(&Value::Text("out.txt".to_owned()))
    );
    assert_eq!(expanded.value("merge_stderr"), Some(&Value::Bool(true)));
    assert!(expanded.value("mode").is_none());
}

#[test]
fn one_program_is_a_flat_command() {
    let args = BoundArgs::new("run").with(
        "line",
        ArgValue::Value(Value::Text("go test ./...".to_owned())),
        false,
    );
    let expanded = expand(&args).unwrap().unwrap();
    assert_eq!(
        expanded.value("command"),
        Some(&words(&strings(&["go", "test", "./..."])))
    );
}

#[test]
fn a_call_without_a_line_is_left_alone() {
    assert!(expand(&BoundArgs::new("run")).unwrap().is_none());
}

#[test]
fn line_and_command_together_are_refused() {
    let args = BoundArgs::new("run")
        .with("line", ArgValue::Value(Value::Text("a".to_owned())), false)
        .with("command", ArgValue::Value(words(&strings(&["b"]))), false);
    assert_eq!(expand(&args).unwrap_err().code(), ErrorCode::Arg);
}

#[test]
fn a_redirection_that_the_call_also_gives_is_refused() {
    let args = BoundArgs::new("run")
        .with(
            "line",
            ArgValue::Value(Value::Text("a > f".to_owned())),
            false,
        )
        .with(
            "stdout",
            ArgValue::Value(Value::Text("g".to_owned())),
            false,
        );
    assert_eq!(expand(&args).unwrap_err().code(), ErrorCode::InvalidValue);
}

#[test]
fn appending_to_one_file_and_overwriting_the_other_is_refused() {
    let args = BoundArgs::new("run").with(
        "line",
        ArgValue::Value(Value::Text("a >> f 2> g".to_owned())),
        false,
    );
    assert_eq!(expand(&args).unwrap_err().code(), ErrorCode::InvalidValue);
    let both = BoundArgs::new("run").with(
        "line",
        ArgValue::Value(Value::Text("a >> f 2>> g".to_owned())),
        false,
    );
    let expanded = expand(&both).unwrap().unwrap();
    assert_eq!(
        expanded.value("mode"),
        Some(&Value::Enum("append".to_owned()))
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
