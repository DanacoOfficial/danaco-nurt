// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::shell::prompt
// Responsibility:   The format of the prompt of the interactive shell and its rendering.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The format of the prompt of the interactive shell and its rendering.
//!
//! A format is text with placeholders in braces:
//!
//! | Placeholder | Value |
//! |---|---|
//! | `{dir}` | the base directory, the home directory written `~` |
//! | `{dirname}` | the last segment of the base directory |
//! | `{git}` | the branch of the repository that holds the base directory; `{git: (\|)}` writes the text around the branch, and nothing outside a repository |
//! | `{code}` | the exit code of the last program; `{code:[\|]}` writes it only when it is not 0 |
//! | `{time}` | the time of day as `HH:MM:SS` in UTC; `{time:+02:00}` applies a fixed offset |
//! | `{user}`, `{host}` | the account and the host |
//! | `{jobs}` | the number of background jobs; `{jobs: [\|]}` writes it only when it is not 0 |
//! | `{sigil}` | `$`, and `#` for an administrator |
//! | `{shell}` | `nurt` |
//! | `{nl}` | a line break |
//! | `{black}`, `{red}`, `{green}`, `{yellow}`, `{blue}`, `{magenta}`, `{cyan}`, `{white}`, `{gray}`, `{gold}`, `{silver}`, `{bold}`, `{dim}`, `{reset}` | colours and weight; empty when the output has no colours |
//!
//! `{{` and `}}` write the braces themselves.

use std::path::{Path, PathBuf};

/// Names of the placeholders, with whether they take an argument.
const PLACEHOLDERS: &[(&str, bool)] = &[
    ("dir", false),
    ("dirname", false),
    ("git", true),
    ("code", true),
    ("time", true),
    ("user", false),
    ("host", false),
    ("jobs", true),
    ("sigil", false),
    ("shell", false),
    ("nl", false),
    ("black", false),
    ("red", false),
    ("green", false),
    ("yellow", false),
    ("blue", false),
    ("magenta", false),
    ("cyan", false),
    ("white", false),
    ("gray", false),
    ("gold", false),
    ("silver", false),
    ("bold", false),
    ("dim", false),
    ("reset", false),
];

/// What the prompt shows, collected before each prompt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PromptFacts {
    /// Base directory of the session.
    pub dir: String,
    /// Home directory of the account.
    pub home: Option<String>,
    /// Branch of the repository that holds the base directory.
    pub branch: Option<String>,
    /// Exit code of the last program.
    pub code: u8,
    /// Seconds since the start of 1970 in UTC.
    pub unix_seconds: i64,
    /// Name of the account.
    pub user: String,
    /// Name of the host.
    pub host: String,
    /// Number of background jobs.
    pub jobs: usize,
    /// Whether the account is an administrator.
    pub administrator: bool,
}

/// A part of a parsed format.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Text(String),
    Field { name: String, arg: Option<String> },
}

fn parse(format: &str) -> Result<Vec<Piece>, String> {
    let mut pieces = Vec::new();
    let mut text = String::new();
    let mut chars = format.chars().peekable();
    while let Some(ch) = chars.next() {
        match (ch, chars.peek()) {
            ('{', Some('{')) | ('}', Some('}')) => {
                text.push(ch);
                chars.next();
            }
            ('{', _) => {
                let mut body = String::new();
                let mut closed = false;
                for next in chars.by_ref() {
                    if next == '}' {
                        closed = true;
                        break;
                    }
                    body.push(next);
                }
                if !closed {
                    return Err("a `{` without `}`; write `{{` for the brace itself".to_owned());
                }
                if !text.is_empty() {
                    pieces.push(Piece::Text(std::mem::take(&mut text)));
                }
                pieces.push(field(&body)?);
            }
            ('}', _) => return Err("a `}` without `{`; write `}}` for the brace itself".to_owned()),
            _ => text.push(ch),
        }
    }
    if !text.is_empty() {
        pieces.push(Piece::Text(text));
    }
    Ok(pieces)
}

fn field(body: &str) -> Result<Piece, String> {
    let (name, arg) = match body.split_once(':') {
        Some((name, arg)) => (name, Some(arg.to_owned())),
        None => (body, None),
    };
    match PLACEHOLDERS.iter().find(|(known, _)| *known == name) {
        None => Err(format!(
            "unknown placeholder `{{{name}}}`; the known ones are {}",
            PLACEHOLDERS
                .iter()
                .map(|(known, _)| format!("`{{{known}}}`"))
                .collect::<Vec<_>>()
                .join(", ")
        )),
        Some((_, false)) if arg.is_some() => {
            Err(format!("the placeholder `{{{name}}}` takes no argument"))
        }
        Some(_) => Ok(Piece::Field {
            name: name.to_owned(),
            arg,
        }),
    }
}

/// Checks a format.
///
/// # Errors
///
/// Returns the reason when the format has an unknown placeholder, an argument
/// where none is allowed or an unpaired brace.
pub fn validate(format: &str) -> Result<(), String> {
    parse(format).map(|_| ())
}

/// Renders `format` with `facts`; the colour placeholders write escape
/// sequences only when `colour` is set. A format that does not pass
/// [`validate`] is returned as it is.
#[must_use]
pub fn render(format: &str, facts: &PromptFacts, colour: bool) -> String {
    let Ok(pieces) = parse(format) else {
        return format.to_owned();
    };
    let mut text = String::new();
    for piece in &pieces {
        match piece {
            Piece::Text(literal) => text.push_str(literal),
            Piece::Field { name, arg } => {
                text.push_str(&value(name, arg.as_deref(), facts, colour))
            }
        }
    }
    text
}

fn value(name: &str, arg: Option<&str>, facts: &PromptFacts, colour: bool) -> String {
    match name {
        "dir" => display_dir(&facts.dir, facts.home.as_deref()),
        "dirname" => dir_name(&facts.dir),
        "git" => facts
            .branch
            .as_deref()
            .map_or_else(String::new, |branch| wrap(arg, branch)),
        "code" => match arg {
            Some(_) if facts.code == 0 => String::new(),
            _ => wrap(arg, &facts.code.to_string()),
        },
        "time" => clock(facts.unix_seconds, arg),
        "user" => facts.user.clone(),
        "host" => facts.host.clone(),
        "jobs" => match arg {
            Some(_) if facts.jobs == 0 => String::new(),
            _ => wrap(arg, &facts.jobs.to_string()),
        },
        "sigil" => if facts.administrator { "#" } else { "$" }.to_owned(),
        "shell" => "nurt".to_owned(),
        "nl" => "\n".to_owned(),
        style => {
            if colour {
                escape(style).to_owned()
            } else {
                String::new()
            }
        }
    }
}

/// Writes `value` between the two halves of `arg`, which are separated by `|`;
/// without an argument the value itself.
fn wrap(arg: Option<&str>, value: &str) -> String {
    match arg {
        None => value.to_owned(),
        Some(arg) => match arg.split_once('|') {
            Some((before, after)) => format!("{before}{value}{after}"),
            None => format!("{arg}{value}"),
        },
    }
}

fn escape(style: &str) -> &'static str {
    match style {
        "black" => "\x1b[30m",
        "red" => "\x1b[31m",
        "green" => "\x1b[32m",
        "yellow" => "\x1b[33m",
        "blue" => "\x1b[34m",
        "magenta" => "\x1b[35m",
        "cyan" => "\x1b[36m",
        "white" => "\x1b[37m",
        "gray" => "\x1b[90m",
        "gold" => "\x1b[38;5;178m",
        "silver" => "\x1b[38;5;250m",
        "bold" => "\x1b[1m",
        "dim" => "\x1b[2m",
        _ => "\x1b[0m",
    }
}

fn display_dir(dir: &str, home: Option<&str>) -> String {
    let Some(home) = home.filter(|home| !home.is_empty()) else {
        return dir.to_owned();
    };
    match dir.strip_prefix(home) {
        Some("") => "~".to_owned(),
        Some(rest) if rest.starts_with(['/', '\\']) => format!("~{rest}"),
        _ => dir.to_owned(),
    }
}

fn dir_name(dir: &str) -> String {
    let trimmed = dir.trim_end_matches(['/', '\\']);
    trimmed
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or("/")
        .to_owned()
}

/// `HH:MM:SS` of `seconds` after the start of 1970, moved by the offset
/// `±HH:MM` of `arg`; an offset that is not valid is not applied.
fn clock(seconds: i64, arg: Option<&str>) -> String {
    let shift = arg.and_then(parse_offset).unwrap_or(0);
    let day = (seconds + shift).rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", day / 3600, day % 3600 / 60, day % 60)
}

fn parse_offset(text: &str) -> Option<i64> {
    let (sign, rest) = match text.as_bytes().first()? {
        b'+' => (1, &text[1..]),
        b'-' => (-1, &text[1..]),
        _ => return None,
    };
    let (hours, minutes) = rest.split_once(':').unwrap_or((rest, "0"));
    let hours: i64 = hours.parse().ok()?;
    let minutes: i64 = minutes.parse().ok()?;
    (hours <= 14 && minutes < 60).then_some(sign * (hours * 3600 + minutes * 60))
}

/// The git directory of the repository that holds `dir`: the directory
/// `.git` of `dir` or of its nearest parent, or the directory that a file
/// `.git` of a linked worktree names. `None` outside a repository.
#[must_use]
pub fn git_dir(dir: &Path) -> Option<PathBuf> {
    let git = dir
        .ancestors()
        .map(|parent| parent.join(".git"))
        .find(|candidate| candidate.exists())?;
    if git.is_file() {
        let pointer = std::fs::read_to_string(&git).ok()?;
        let target = PathBuf::from(pointer.trim().strip_prefix("gitdir:")?.trim());
        Some(if target.is_absolute() {
            target
        } else {
            git.parent()?.join(target)
        })
    } else {
        Some(git)
    }
}

/// The branch of the repository that holds `dir`: the name after
/// `refs/heads/` in the file `HEAD`, or the first seven characters of the
/// commit of a detached head. `None` outside a repository.
#[must_use]
pub fn git_branch(dir: &Path) -> Option<String> {
    let git_dir = git_dir(dir)?;
    let head = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = head.trim();
    match head.strip_prefix("ref: ") {
        Some(reference) => Some(
            reference
                .strip_prefix("refs/heads/")
                .unwrap_or(reference)
                .to_owned(),
        ),
        None => Some(head.chars().take(7).collect()),
    }
}

/// Collects the facts of the prompt. `env` reads an environment variable.
#[must_use]
pub fn collect(
    dir: Option<&Path>,
    code: u8,
    jobs: usize,
    unix_seconds: i64,
    env: &dyn Fn(&str) -> Option<String>,
) -> PromptFacts {
    let user = env("USER")
        .or_else(|| env("USERNAME"))
        .or_else(|| env("LOGNAME"))
        .unwrap_or_default();
    let host = env("HOSTNAME")
        .or_else(|| env("COMPUTERNAME"))
        .or_else(|| {
            std::fs::read_to_string("/etc/hostname")
                .ok()
                .map(|text| text.trim().to_owned())
        })
        .unwrap_or_default();
    PromptFacts {
        dir: dir.map(|dir| dir.display().to_string()).unwrap_or_default(),
        home: env("HOME").or_else(|| env("USERPROFILE")),
        branch: dir.and_then(git_branch),
        code,
        unix_seconds,
        administrator: user == "root" || user.eq_ignore_ascii_case("administrator"),
        user,
        host,
        jobs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> PromptFacts {
        PromptFacts {
            dir: "/home/user/src/nurt".to_owned(),
            home: Some("/home/user".to_owned()),
            branch: Some("main".to_owned()),
            code: 2,
            unix_seconds: 3 * 3600 + 4 * 60 + 5,
            user: "user".to_owned(),
            host: "box".to_owned(),
            jobs: 0,
            administrator: false,
        }
    }

    #[test]
    fn placeholders_are_replaced() {
        let text = render(
            "{user}@{host}:{dir} {dirname}{git: (|)}{code: [|]} {time} {sigil} {shell}",
            &facts(),
            false,
        );
        assert_eq!(text, "user@box:~/src/nurt nurt (main) [2] 03:04:05 $ nurt");
    }

    #[test]
    fn conditional_fields_are_empty_without_a_value() {
        let mut quiet = facts();
        quiet.branch = None;
        quiet.code = 0;
        assert_eq!(
            render("a{git: (|)}{code:[|]}{jobs:+|}b", &quiet, false),
            "ab"
        );
        quiet.jobs = 3;
        assert_eq!(render("{jobs}{jobs:+|}", &quiet, false), "3+3");
    }

    #[test]
    fn colours_need_a_colour_output() {
        assert_eq!(render("{red}x{reset}", &facts(), true), "\x1b[31mx\x1b[0m");
        assert_eq!(render("{red}x{reset}", &facts(), false), "x");
    }

    #[test]
    fn time_takes_a_fixed_offset() {
        assert_eq!(render("{time:+02:30}", &facts(), false), "05:34:05");
        assert_eq!(render("{time:-04:00}", &facts(), false), "23:04:05");
        assert_eq!(render("{time:zz}", &facts(), false), "03:04:05");
    }

    #[test]
    fn braces_are_written_doubled() {
        assert_eq!(render("{{{shell}}}", &facts(), false), "{nurt}");
    }

    #[test]
    fn invalid_formats_are_reported() {
        assert!(
            validate("{nope}")
                .unwrap_err()
                .contains("unknown placeholder")
        );
        assert!(
            validate("{user:x}")
                .unwrap_err()
                .contains("takes no argument")
        );
        assert!(validate("a } b").is_err());
        assert!(validate("{dir} > ").is_ok());
        assert_eq!(render("{nope}", &facts(), false), "{nope}");
    }

    #[test]
    fn home_and_root_are_shown_short() {
        assert_eq!(display_dir("/home/user", Some("/home/user")), "~");
        let sibling = format!("/home/{}", "users");
        assert_eq!(display_dir(&sibling, Some("/home/user")), sibling);
        assert_eq!(dir_name("/"), "/");
        assert_eq!(dir_name("C:\\work\\x\\"), "x");
    }

    #[test]
    fn branch_is_read_from_head() {
        let root = tempfile::tempdir().unwrap();
        let git = root.path().join(".git");
        std::fs::create_dir_all(&git).unwrap();
        std::fs::write(git.join("HEAD"), "ref: refs/heads/feat/x\n").unwrap();
        let inside = root.path().join("a/b");
        std::fs::create_dir_all(&inside).unwrap();
        assert_eq!(git_branch(&inside).as_deref(), Some("feat/x"));
        std::fs::write(git.join("HEAD"), "0123456789abcdef\n").unwrap();
        assert_eq!(git_branch(&inside).as_deref(), Some("0123456"));
    }

    #[test]
    fn linked_worktree_points_to_its_git_directory() {
        let root = tempfile::tempdir().unwrap();
        let real = root.path().join("real");
        std::fs::create_dir_all(&real).unwrap();
        std::fs::write(real.join("HEAD"), "ref: refs/heads/side\n").unwrap();
        let tree = root.path().join("tree");
        std::fs::create_dir_all(&tree).unwrap();
        std::fs::write(tree.join(".git"), format!("gitdir: {}\n", real.display())).unwrap();
        assert_eq!(git_branch(&tree).as_deref(), Some("side"));
    }

    #[test]
    fn facts_come_from_the_environment() {
        let env = |name: &str| match name {
            "USER" => Some("root".to_owned()),
            "HOSTNAME" => Some("h".to_owned()),
            "HOME" => Some("/root".to_owned()),
            _ => None,
        };
        let facts = collect(None, 1, 2, 0, &env);
        assert!(facts.administrator);
        assert_eq!((facts.host.as_str(), facts.jobs, facts.code), ("h", 2, 1));
        assert_eq!(facts.branch, None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
