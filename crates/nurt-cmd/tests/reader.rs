// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cmd/tests/reader.rs
// Responsibility:   Phase 0 of cmd.exe: logical lines, continuation, blocks and labels, through the public interface.
// Dependencies:     nurt_cmd
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Phase 0 of `cmd.exe`: logical lines, continuation, blocks and labels,
//! through the public interface.

use nurt_cmd::reader::{Script, read_bytes, read_text};

fn texts(script: &Script) -> Vec<&str> {
    script
        .lines()
        .iter()
        .map(|line| line.text.as_str())
        .collect()
}

#[test]
fn lines_end_at_lf_and_a_cr_before_it_is_removed() {
    let script = read_text("echo a\r\necho b\necho c\r\n");
    assert_eq!(texts(&script), ["echo a", "echo b", "echo c"]);
    assert_eq!(script.lines()[2].first_line, 3);
}

#[test]
fn a_final_line_without_terminator_is_kept_and_a_final_terminator_adds_no_line() {
    assert_eq!(texts(&read_text("echo a")), ["echo a"]);
    assert_eq!(texts(&read_text("echo a\n")), ["echo a"]);
    assert!(read_text("").is_empty());
}

#[test]
fn empty_lines_are_logical_lines() {
    let script = read_text("a\n\nb\n");
    assert_eq!(texts(&script), ["a", "", "b"]);
    assert_eq!(script.len(), 3);
}

#[test]
fn text_after_ctrl_z_is_ignored() {
    let script = read_text("echo a\n\u{1a}echo b\n");
    assert_eq!(texts(&script), ["echo a"]);
}

#[test]
fn a_caret_at_the_end_joins_the_next_line_and_escapes_its_first_character() {
    let script = read_text("echo a^\nb\necho c");
    assert_eq!(texts(&script), ["echo a^b", "echo c"]);
    assert_eq!(script.lines()[0].first_line, 1);
    assert_eq!(script.lines()[0].last_line, 2);
    let script = read_text("echo a^\n&echo b");
    assert_eq!(texts(&script), ["echo a^&echo b"]);
}

#[test]
fn a_caret_can_join_more_than_two_lines() {
    let script = read_text("echo a^\nb^\nc\nnext");
    assert_eq!(texts(&script), ["echo a^b^c", "next"]);
    assert_eq!(script.lines()[0].last_line, 3);
}

#[test]
fn a_blank_line_after_a_continuation_caret_ends_the_line() {
    let script = read_text("echo a^\n\necho b");
    assert_eq!(texts(&script), ["echo a", "echo b"]);
    assert_eq!(script.lines()[0].last_line, 2);
}

#[test]
fn an_escaped_caret_or_a_caret_in_quotes_does_not_continue_the_line() {
    assert_eq!(texts(&read_text("echo a^^\nb")), ["echo a^^", "b"]);
    assert_eq!(texts(&read_text("echo \"a^\nb")), ["echo \"a^", "b"]);
}

#[test]
fn a_caret_at_the_end_of_the_file_is_dropped() {
    assert_eq!(texts(&read_text("echo a^")), ["echo a"]);
}

#[test]
fn a_block_is_one_logical_line_with_its_lines_separated_by_lf() {
    let script = read_text("if 1==1 (\n  echo a\n)\necho b\n");
    assert_eq!(texts(&script), ["if 1==1 (\n  echo a\n)", "echo b"]);
    assert_eq!(script.lines()[0].first_line, 1);
    assert_eq!(script.lines()[0].last_line, 3);
    assert_eq!(script.lines()[1].first_line, 4);
}

#[test]
fn else_after_a_closing_parenthesis_stays_in_the_block() {
    let script = read_text("if 1==1 (\necho a\n) else (\necho b\n)\necho c");
    assert_eq!(
        texts(&script),
        ["if 1==1 (\necho a\n) else (\necho b\n)", "echo c"]
    );
}

#[test]
fn a_block_on_one_line_does_not_continue() {
    let script = read_text("if 1==1 (echo a) else (echo b)\necho c");
    assert_eq!(texts(&script), ["if 1==1 (echo a) else (echo b)", "echo c"]);
    let script = read_text("( echo a )\necho c");
    assert_eq!(texts(&script), ["( echo a )", "echo c"]);
}

#[test]
fn else_on_the_next_line_is_a_separate_logical_line() {
    let script = read_text("if 1==1 (echo a)\nelse (echo b)");
    assert_eq!(texts(&script), ["if 1==1 (echo a)", "else (echo b)"]);
}

#[test]
fn nested_blocks_close_in_order() {
    let source = "if 1==1 (\nif 2==2 (\necho a\n)\necho b\n)\necho c";
    let script = read_text(source);
    assert_eq!(
        texts(&script),
        ["if 1==1 (\nif 2==2 (\necho a\n)\necho b\n)", "echo c"]
    );
}

#[test]
fn a_parenthesis_in_the_arguments_of_a_command_does_not_open_a_block() {
    let script = read_text("echo (a\necho b");
    assert_eq!(texts(&script), ["echo (a", "echo b"]);
    let script = read_text("echo (a)\necho b");
    assert_eq!(texts(&script), ["echo (a)", "echo b"]);
}

#[test]
fn an_unquoted_closing_parenthesis_in_an_argument_closes_the_open_block() {
    let script = read_text("(\necho (a)\necho b\n)");
    assert_eq!(texts(&script), ["(\necho (a)", "echo b", ")"]);
}

#[test]
fn an_escaped_or_quoted_closing_parenthesis_does_not_close_the_block() {
    let script = read_text("(\necho a^)\n)\nnext");
    assert_eq!(texts(&script), ["(\necho a^)\n)", "next"]);
    let script = read_text("(\necho \")\"\n)\nnext");
    assert_eq!(texts(&script), ["(\necho \")\"\n)", "next"]);
}

#[test]
fn the_set_of_a_for_command_does_not_count_as_a_block() {
    let script = read_text("for %%i in (a b c) do echo %%i\necho x");
    assert_eq!(texts(&script), ["for %%i in (a b c) do echo %%i", "echo x"]);
    let script = read_text("for %%i in (a b c) do (\necho %%i\n)\necho x");
    assert_eq!(
        texts(&script),
        ["for %%i in (a b c) do (\necho %%i\n)", "echo x"]
    );
    let script = read_text("for /f \"tokens=1,2 delims=(\" %%a in (file.txt) do (\necho %%a\n)");
    assert_eq!(script.len(), 1);
}

#[test]
fn rem_and_comment_lines_hide_their_parentheses() {
    assert_eq!(
        texts(&read_text("(\nrem )\n)\nnext")),
        ["(\nrem )\n)", "next"]
    );
    assert_eq!(
        texts(&read_text("(\n:: )\n)\nnext")),
        ["(\n:: )\n)", "next"]
    );
}

#[test]
fn every_form_of_the_if_condition_can_open_a_block() {
    let conditions = [
        "if not exist \"a b\" (",
        "if /i \"%a%\"==\"B\" (",
        "if errorlevel 1 (",
        "if not errorlevel 1 (",
        "if defined x (",
        "if a equ b (",
        "if /I not \"x\" == \"y\" (",
        "if cmdextversion 2 (",
        "@if exist file.txt (",
    ];
    for condition in conditions {
        let source = format!("{condition}\necho a\n)\nnext");
        let script = read_text(&source);
        assert_eq!(script.len(), 2, "{condition}");
        assert_eq!(script.lines()[1].text, "next", "{condition}");
    }
}

#[test]
fn a_block_after_an_operator_or_an_at_sign_continues_to_its_end() {
    assert_eq!(read_text("echo a & (\necho b\n)\nnext").len(), 2);
    assert_eq!(read_text("echo a && (\necho b\n)\nnext").len(), 2);
    assert_eq!(read_text("@(\necho b\n)\nnext").len(), 2);
    assert_eq!(read_text("echo a 1>&2 & (\necho b\n)\nnext").len(), 2);
}

#[test]
fn an_unterminated_block_runs_to_the_end_of_the_file() {
    let script = read_text("if 1==1 (\necho a");
    assert_eq!(texts(&script), ["if 1==1 (\necho a"]);
    assert_eq!(script.lines()[0].last_line, 2);
}

#[test]
fn labels_are_indexed_without_regard_to_case_and_the_first_one_wins() {
    let script = read_text(":start\necho a\n:End\n::comment\n:start\n  :indented rest\n");
    assert_eq!(script.labels().len(), 3);
    assert_eq!(script.labels().find("START"), Some(0));
    assert_eq!(script.labels().find("end"), Some(2));
    assert_eq!(script.labels().find("indented"), Some(5));
    assert_eq!(script.labels().find("comment"), None);
    assert_eq!(script.labels().find(":comment"), None);
    let names: Vec<&str> = script
        .labels()
        .iter()
        .map(|label| label.name.as_str())
        .collect();
    assert_eq!(names, ["start", "End", "indented"]);
}

#[test]
fn a_label_name_ends_at_a_blank_or_a_separator() {
    let script = read_text(":a,b\n:c;d\n:e=f\n:g\th\n:\n: x\n");
    assert_eq!(script.labels().find("a"), Some(0));
    assert_eq!(script.labels().find("c"), Some(1));
    assert_eq!(script.labels().find("e"), Some(2));
    assert_eq!(script.labels().find("g"), Some(3));
    assert_eq!(script.labels().len(), 4);
}

#[test]
fn a_label_inside_a_block_is_not_indexed() {
    let script = read_text("(\n:inner\necho a\n)\n:outer\n");
    assert_eq!(script.labels().find("inner"), None);
    assert_eq!(script.labels().find("outer"), Some(1));
}

#[test]
fn bytes_are_decoded_in_the_code_page_of_the_console() {
    let script = read_bytes(b"echo \xA5\r\n:l\xA5\r\n", 852);
    assert_eq!(texts(&script), ["echo \u{105}", ":l\u{105}"]);
    assert_eq!(script.labels().find("l\u{105}"), Some(1));
    let script = read_bytes(&[0xEF, 0xBB, 0xBF, b'e', b'c', b'h', b'o'], 65001);
    assert_eq!(texts(&script), ["echo"]);
}

#[test]
fn line_access_by_index() {
    let script = read_text("a\nb\n");
    assert_eq!(script.line(1).map(|line| line.text.as_str()), Some("b"));
    assert!(script.line(2).is_none());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
