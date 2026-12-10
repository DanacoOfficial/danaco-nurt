// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::shell::posix
// Responsibility:   Recognition of the command lines that other programs send to a shell: a simple command and the commands of protocols.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Recognition of the command lines that other programs send to a shell.
//!
//! `sshd`, `scp`, `rsync` and `git` start the shell of the account with
//! `-c "<line>"`. The line is written for a POSIX shell. This module reads the
//! two kinds of lines that need no interpreter:
//!
//! - a *simple command*: words separated by white space, with `'…'`, `"…"`
//!   and backslash quoting, without any other feature of the shell. It starts
//!   the program of its first word with the other words as arguments, without
//!   a shell: `git-upload-pack '/srv/repo.git'`;
//! - a *protocol command*: a simple command whose program speaks a protocol
//!   on its standard streams (`git-upload-pack`, `scp -t`, `rsync --server`,
//!   `sftp-server`). Such a program receives the standard streams of the shell
//!   itself, byte for byte, and its output is not a report.
//!
//! A line with a feature of the shell (a pipe, a redirection, a variable, a
//! substitution, a pattern, a list of commands, a comment, a line break) is
//! not a simple command. [`looks_like_shell_text`] tells such a line from a
//! program of the language.

/// Programs that speak a protocol on their standard streams when called with
/// any arguments.
const PROTOCOL_PROGRAMS: &[&str] = &[
    "git-upload-pack",
    "git-receive-pack",
    "git-upload-archive",
    "git-lfs-authenticate",
    "git-lfs-transfer",
    "sftp-server",
    "internal-sftp",
];

/// Characters that start a feature of the shell when they stand outside
/// quotes.
const SHELL_CHARACTERS: &[char] = &[
    '|', '&', ';', '<', '>', '(', ')', '$', '`', '*', '?', '[', ']', '{', '}', '~', '#', '!', '\n',
    '\r',
];

/// Reads a single-quoted text after its opening quote into `current`.
fn read_single_quoted(chars: &mut std::str::Chars<'_>, current: &mut String) -> Option<()> {
    loop {
        match chars.next()? {
            '\'' => return Some(()),
            other => current.push(other),
        }
    }
}

/// Reads a double-quoted text after its opening quote into `current`. A
/// variable or a substitution inside the text makes the command not simple.
fn read_double_quoted(chars: &mut std::str::Chars<'_>, current: &mut String) -> Option<()> {
    loop {
        match chars.next()? {
            '"' => return Some(()),
            '\\' => match chars.next()? {
                escaped @ ('"' | '\\') => current.push(escaped),
                other => {
                    current.push('\\');
                    current.push(other);
                }
            },
            '$' | '`' => return None,
            other => current.push(other),
        }
    }
}

/// Reads `text` as a simple command and returns its words, or `None` when the
/// text is not a simple command.
#[must_use]
pub fn simple_command(text: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        match ch {
            ' ' | '\t' => {
                if started {
                    words.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            special if SHELL_CHARACTERS.contains(&special) => return None,
            '\'' => {
                started = true;
                read_single_quoted(&mut chars, &mut current)?;
            }
            '"' => {
                started = true;
                read_double_quoted(&mut chars, &mut current)?;
            }
            '\\' => {
                started = true;
                current.push(chars.next()?);
            }
            other => {
                started = true;
                current.push(other);
            }
        }
    }
    if started {
        words.push(current);
    }
    let first = words.first()?;
    if is_assignment(first) {
        return None;
    }
    Some(words)
}

/// Whether `word` is an assignment `NAME=value`, which a shell takes as a
/// variable and not as a program.
fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && !name.starts_with(|ch: char| ch.is_ascii_digit())
            && name
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    })
}

/// The name of a program without its directory and, on Windows, without its
/// extension `.exe`.
fn program_name(program: &str) -> &str {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    name.strip_suffix(".exe").unwrap_or(name)
}

/// Whether the simple command `words` is a protocol command that must run
/// with the standard streams of the shell.
#[must_use]
pub fn is_protocol_command(words: &[String]) -> bool {
    let Some((program, arguments)) = words.split_first() else {
        return false;
    };
    let name = program_name(program);
    if PROTOCOL_PROGRAMS.contains(&name) {
        return true;
    }
    let has = |option: &str| arguments.iter().any(|argument| argument == option);
    match name {
        "scp" => has("-t") || has("-f"),
        "rsync" => has("--server"),
        "git" => arguments.first().is_some_and(|word| {
            matches!(
                word.as_str(),
                "upload-pack" | "receive-pack" | "upload-archive"
            )
        }),
        _ => false,
    }
}

/// Whether `word` names a program that can start: a path to a file, or the
/// name of a file in a directory of `PATH`.
#[must_use]
pub fn is_program(word: &str) -> bool {
    if word.contains(['/', '\\']) {
        return std::path::Path::new(word).is_file();
    }
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|directory| {
        directory.join(word).is_file() || directory.join(format!("{word}.exe")).is_file()
    })
}

/// Whether `text` is written for a POSIX shell and not for the language: it
/// has a single-quoted text, a variable, a substitution, a list of commands
/// (`;`, `&&`, `||`), a redirection or a pipe `|` that is not the stage
/// separator `|>`.
#[must_use]
pub fn looks_like_shell_text(text: &str) -> bool {
    if text.contains(['\'', '$', '`', ';', '<']) || text.contains("&&") || text.contains("||") {
        return true;
    }
    let without_stage_separators = text.replace("|>", "");
    without_stage_separators.contains(['|', '>', '&'])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the words of the simple command for the tests.
    fn words(text: &str) -> Vec<String> {
        simple_command(text).expect("a simple command")
    }

    /// Covers the case: quotes and escapes are removed.
    #[test]
    fn quotes_and_escapes_are_removed() {
        assert_eq!(
            words("git-upload-pack '/srv/my repo.git'"),
            ["git-upload-pack", "/srv/my repo.git"]
        );
        assert_eq!(words("a \"b c\" d\\ e ''"), ["a", "b c", "d e", ""]);
        assert_eq!(
            words("scp -t -- \"/tmp/a\\\"b\""),
            ["scp", "-t", "--", "/tmp/a\"b"]
        );
        assert_eq!(words("  ls   -l  "), ["ls", "-l"]);
    }

    /// Covers the case: features of the shell make it not simple.
    #[test]
    fn features_of_the_shell_make_it_not_simple() {
        for text in [
            "ls | wc",
            "a && b",
            "a; b",
            "echo $HOME",
            "echo `x`",
            "echo \"$HOME\"",
            "cat < f",
            "ls *.c",
            "a # c",
            "a\nb",
            "FOO=1 run",
            "echo 'open",
            "",
        ] {
            assert_eq!(simple_command(text), None, "{text}");
        }
    }

    /// Covers the case: protocol commands are recognised.
    #[test]
    fn protocol_commands_are_recognised() {
        let protocol = |text: &str| is_protocol_command(&words(text));
        assert!(protocol("git-upload-pack '/srv/a.git'"));
        assert!(protocol("/usr/bin/git-receive-pack '/srv/a.git'"));
        assert!(protocol("git upload-pack '/srv/a.git'"));
        assert!(protocol("scp -t /tmp"));
        assert!(protocol("scp -f /tmp/a"));
        assert!(protocol("rsync --server -vlogDtpre.iLsfxCIvu . /tmp"));
        assert!(protocol("/usr/lib/openssh/sftp-server"));
        assert!(!protocol("scp a b:c"));
        assert!(!protocol("rsync -av a b"));
        assert!(!protocol("git status"));
        assert!(!protocol("ls -l"));
    }

    /// Covers the case: a program is a file of a directory of the path.
    #[cfg(unix)]
    #[test]
    fn a_program_is_a_file_of_a_directory_of_the_path() {
        assert!(is_program("/bin/sh") || is_program("/usr/bin/env"));
        assert!(!is_program("/nonexistent/nurt-program"));
        assert!(!is_program("nurt-no-such-program-xyz"));
    }

    /// Covers the case: shell text is told from a program.
    #[test]
    fn shell_text_is_told_from_a_program() {
        assert!(looks_like_shell_text("cd /srv && make"));
        assert!(looks_like_shell_text("git-upload-pack '/srv/a.git'"));
        assert!(looks_like_shell_text("ls | wc -l"));
        assert!(looks_like_shell_text("echo hi > f"));
        assert!(!looks_like_shell_text("find \"/srv\" |> count"));
        assert!(!looks_like_shell_text("list \"/srv\""));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
