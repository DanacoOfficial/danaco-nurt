// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::run::line
// Responsibility:   The line form of `run`: programs, pipes and redirections written as one text and run without a shell.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The line form of `run`: `run line: "git log | grep fix | wc -l"`.
//!
//! The text is read by Nurt, not by a shell, so nothing in it is expanded:
//!
//! * Words are separated by white space. `'…'` keeps every character as it is;
//!   `"…"` keeps every character except `\"` and `\\`, which are `"` and `\`; a
//!   backslash outside quotes makes the next character part of the word.
//! * An unquoted `|` ends a program and the next word starts the next one.
//! * `> F`, `>> F` and `2> F` write the standard output or error of the whole
//!   pipe to a file, `2>&1` joins the error to the output, `< F` is the input
//!   of the first program. `>`, `>>` and `2>` may follow any program; they
//!   describe the pipe, as the parameters `stdout`, `stderr` and `mode` do.
//! * An unquoted `$`, `` ` ``, `;`, `&`, `(`, `)`, `*`, `?`, `[`, `]`, `{`, `}`,
//!   `~` or `#`, and a `$` or `` ` `` inside `"…"`, is an error: a shell would
//!   expand or execute it, and this form does not, so the line would mean
//!   something else than it reads. Quote it with `'…'` to mean the character.
//!
//! [`expand`] turns the line into the parameters the rest of the stage knows:
//! `command` (a list of texts, or a list of such lists for a pipe), `stdout`,
//! `stderr`, `mode`, `merge_stderr` and `stdin_file`.

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::stage::{ArgValue, BoundArgs};
use nurt_contracts::value::Value;

/// Characters that a shell expands or executes and this form does not.
const SHELL_ONLY: [char; 13] = [
    '$', '`', ';', '&', '(', ')', '*', '?', '[', ']', '{', '}', '~',
];

/// What the text says.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Line {
    /// The programs, in order, each as its words.
    pub(super) programs: Vec<Vec<String>>,
    /// `< F`.
    pub(super) stdin: Option<String>,
    /// `> F` and `>> F`: the file and whether it is appended to.
    pub(super) stdout: Option<(String, bool)>,
    /// `2> F` and `2>> F`.
    pub(super) stderr: Option<(String, bool)>,
    /// `2>&1`.
    pub(super) merge: bool,
}

/// A piece of the text.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Word(String),
    Pipe,
    Out { append: bool },
    Err { append: bool },
    Merge,
    In,
}

fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidValue, message)
        .with_problem("line")
        .with_fix("write the command as a list: run [\"program\", \"argument\"]")
}

fn unexpanded(character: char) -> Error {
    invalid(format!(
        "`line` does not expand `{character}`: a shell would, this form runs no shell; quote it with '…' to mean the character"
    ))
}

/// Reads the text.
///
/// # Errors
///
/// Fails with `E_INVALID_VALUE` for an unterminated quote, a character that a
/// shell would expand, an empty program, a redirection without a file and a
/// redirection that the line cannot place.
pub(super) fn parse(text: &str) -> Result<Line> {
    let mut line = Line::default();
    let mut words: Vec<String> = Vec::new();
    let mut iter = tokens(text)?.into_iter();
    while let Some(token) = iter.next() {
        match token {
            Token::Word(word) => words.push(word),
            Token::Pipe => {
                if words.is_empty() {
                    return Err(invalid("`line` has a `|` without a program before it"));
                }
                line.programs.push(std::mem::take(&mut words));
            }
            Token::Merge => line.merge = true,
            Token::Out { append } => {
                let file = file_after(&mut iter)?;
                if line.stdout.replace((file, append)).is_some() {
                    return Err(invalid("`line` redirects the output twice"));
                }
            }
            Token::Err { append } => {
                let file = file_after(&mut iter)?;
                if line.stderr.replace((file, append)).is_some() {
                    return Err(invalid("`line` redirects the errors twice"));
                }
            }
            Token::In => {
                let file = file_after(&mut iter)?;
                if !line.programs.is_empty() {
                    return Err(invalid(
                        "`< F` is the input of the first program; write it before the first `|`",
                    ));
                }
                if line.stdin.replace(file).is_some() {
                    return Err(invalid("`line` has two inputs"));
                }
            }
        }
    }
    if words.is_empty() {
        return Err(invalid(if line.programs.is_empty() {
            "`line` has no program"
        } else {
            "`line` ends with a `|` without a program after it"
        }));
    }
    line.programs.push(words);
    if line.merge && line.stderr.is_some() {
        return Err(invalid("`2>&1` and `2> F` both say where the errors go"));
    }
    Ok(line)
}

/// The file that a redirection names: the word after it.
fn file_after(iter: &mut impl Iterator<Item = Token>) -> Result<String> {
    match iter.next() {
        Some(Token::Word(file)) => Ok(file),
        _ => Err(invalid("`line` has a redirection without a file after it")),
    }
}

fn tokens(text: &str) -> Result<Vec<Token>> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;
    while let Some(&c) = chars.get(index) {
        if c.is_whitespace() {
            index += 1;
            continue;
        }
        match c {
            '|' => {
                if chars.get(index + 1) == Some(&'|') {
                    return Err(unexpanded('|'));
                }
                tokens.push(Token::Pipe);
                index += 1;
            }
            '>' => {
                let append = chars.get(index + 1) == Some(&'>');
                tokens.push(Token::Out { append });
                index += if append { 2 } else { 1 };
            }
            '<' => {
                tokens.push(Token::In);
                index += 1;
            }
            '2' if chars.get(index + 1) == Some(&'>') => {
                if chars.get(index + 2) == Some(&'&') && chars.get(index + 3) == Some(&'1') {
                    tokens.push(Token::Merge);
                    index += 4;
                } else {
                    let append = chars.get(index + 2) == Some(&'>');
                    tokens.push(Token::Err { append });
                    index += if append { 3 } else { 2 };
                }
            }
            _ => {
                let (word, next) = word(&chars, index)?;
                tokens.push(Token::Word(word));
                index = next;
            }
        }
    }
    Ok(tokens)
}

/// The word that starts at `start` and the position after it.
fn word(chars: &[char], start: usize) -> Result<(String, usize)> {
    let mut text = String::new();
    let mut index = start;
    while let Some(&c) = chars.get(index) {
        match c {
            c if c.is_whitespace() => break,
            '|' | '>' | '<' => break,
            '\'' => {
                index += 1;
                loop {
                    match chars.get(index) {
                        None => return Err(invalid("`line` has a `'` that is not closed")),
                        Some('\'') => {
                            index += 1;
                            break;
                        }
                        Some(&inner) => {
                            text.push(inner);
                            index += 1;
                        }
                    }
                }
            }
            '"' => {
                index += 1;
                loop {
                    match chars.get(index) {
                        None => return Err(invalid("`line` has a `\"` that is not closed")),
                        Some('"') => {
                            index += 1;
                            break;
                        }
                        Some('\\') => match chars.get(index + 1) {
                            Some(&escaped) if escaped == '"' || escaped == '\\' => {
                                text.push(escaped);
                                index += 2;
                            }
                            _ => {
                                text.push('\\');
                                index += 1;
                            }
                        },
                        Some(&inner) if inner == '$' || inner == '`' => {
                            return Err(unexpanded(inner));
                        }
                        Some(&inner) => {
                            text.push(inner);
                            index += 1;
                        }
                    }
                }
            }
            '\\' => match chars.get(index + 1) {
                Some(&next) => {
                    text.push(next);
                    index += 2;
                }
                None => return Err(invalid("`line` ends with a `\\`")),
            },
            c if SHELL_ONLY.contains(&c) => return Err(unexpanded(c)),
            '#' if index == start => return Err(unexpanded('#')),
            c => {
                text.push(c);
                index += 1;
            }
        }
    }
    Ok((text, index))
}

/// The arguments of a call that gives `line`, with `command` and the
/// redirections that the line states; `None` for a call without `line`.
///
/// # Errors
///
/// Fails with `E_ARG` when `command` is given as well, with `E_TYPE` for a
/// `line` that is not a text, with `E_INVALID_VALUE` for a redirection that
/// the call also gives as a parameter and for the errors of [`parse`].
pub(super) fn expand(args: &BoundArgs) -> Result<Option<BoundArgs>> {
    let text = match args.value("line") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Text(text)) => text.clone(),
        Some(other) => {
            return Err(Error::new(
                ErrorCode::Type,
                format!("`line` is a text, not {}", other.type_name()),
            ));
        }
    };
    if args.is_given("command") {
        return Err(Error::new(
            ErrorCode::Arg,
            "`command` and `line` both give the programs",
        )
        .with_fix("remove `command`, or remove `line`"));
    }
    let line = parse(&text)?;
    let mut expanded = args.clone();
    expanded.insert("line", ArgValue::Absent, true);
    let command = match line.programs.as_slice() {
        [program] => words(program),
        programs => Value::List(programs.iter().map(|program| words(program)).collect()),
    };
    expanded.insert("command", ArgValue::Value(command), false);
    let given = |name: &str| args.is_given(name);
    let mut set = |name: &str, value: Value| -> Result<()> {
        if given(name) {
            return Err(invalid(format!(
                "`line` redirects with a `{}` and the call gives `{name}` as well",
                match name {
                    "stdout" => ">",
                    "stderr" => "2>",
                    "stdin_file" => "<",
                    "merge_stderr" => "2>&1",
                    _ => "a redirection",
                }
            )));
        }
        expanded.insert(name, ArgValue::Value(value), false);
        Ok(())
    };
    if let Some((file, _)) = &line.stdout {
        set("stdout", Value::Text(file.clone()))?;
    }
    if let Some((file, _)) = &line.stderr {
        set("stderr", Value::Text(file.clone()))?;
    }
    if let Some(file) = &line.stdin {
        set("stdin_file", Value::Text(file.clone()))?;
    }
    if line.merge {
        set("merge_stderr", Value::Bool(true))?;
    }
    let appends = [line.stdout.as_ref(), line.stderr.as_ref()]
        .into_iter()
        .flatten()
        .map(|(_, append)| *append)
        .collect::<Vec<_>>();
    if appends.iter().any(|append| *append) {
        if appends.iter().any(|append| !*append) {
            return Err(invalid(
                "`line` appends to one file and overwrites the other; `mode` is one for both",
            ));
        }
        set("mode", Value::Enum("append".to_owned()))?;
    }
    Ok(Some(expanded))
}

fn words(program: &[String]) -> Value {
    Value::List(program.iter().cloned().map(Value::Text).collect())
}

#[cfg(test)]
mod tests {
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
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
