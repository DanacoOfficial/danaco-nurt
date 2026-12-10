// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::shell::startup
// Responsibility:   Startup files of the interactive shell: places and division into statements.
// Dependencies:     scan
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Startup files of the interactive shell.
//!
//! An interactive session reads two files before the first prompt: the system
//! file and the file of the account, in this order. A login shell reads the
//! profile files first. On Linux and macOS the files are
//! `/etc/nurt/init.nurt`, `$XDG_CONFIG_HOME/nurt/init.nurt` (by default
//! `~/.config/nurt/init.nurt`) and the same directories with `profile.nurt`;
//! on Windows `%PROGRAMDATA%\nurt` and `%APPDATA%\nurt`. A file holds
//! statements of the language and the words of the shell; a statement may span
//! several lines.

use std::path::PathBuf;

use super::scan::balance;

/// Name of the startup file of a session.
pub const INIT_FILE: &str = "init.nurt";

/// Name of the startup file of a login shell.
pub const PROFILE_FILE: &str = "profile.nurt";

/// Environment variable that names the startup file instead of the files of
/// the system and of the account.
pub const INIT_VARIABLE: &str = "NURT_INIT_FILE";

/// One statement of a startup file with the number of its first line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    /// Line of the file on which the statement starts, counted from 1.
    pub line: usize,
    /// The text of the statement.
    pub text: String,
}

/// The directory of the account's files: `$XDG_CONFIG_HOME/nurt`,
/// `~/.config/nurt`, or `%APPDATA%\nurt` on Windows.
#[must_use]
pub fn user_dir(env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if cfg!(windows) {
        return env("APPDATA")
            .filter(|dir| !dir.is_empty())
            .map(|dir| PathBuf::from(dir).join("nurt"));
    }
    if let Some(dir) = env("XDG_CONFIG_HOME").filter(|dir| !dir.is_empty()) {
        return Some(PathBuf::from(dir).join("nurt"));
    }
    env("HOME")
        .filter(|home| !home.is_empty())
        .map(|home| PathBuf::from(home).join(".config").join("nurt"))
}

/// The directory of the files of the system: `/etc/nurt`, or
/// `%PROGRAMDATA%\nurt` on Windows.
#[must_use]
pub fn system_dir(env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if cfg!(windows) {
        return env("PROGRAMDATA")
            .filter(|dir| !dir.is_empty())
            .map(|dir| PathBuf::from(dir).join("nurt"));
    }
    Some(PathBuf::from("/etc/nurt"))
}

/// Returns the existing startup files.
fn existing(name: &str, env: &dyn Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    [system_dir(env), user_dir(env)]
        .into_iter()
        .flatten()
        .map(|dir| dir.join(name))
        .filter(|path| path.is_file())
        .collect()
}

/// The startup files of an interactive session that exist, the system file
/// first. The variable [`INIT_VARIABLE`] replaces both.
#[must_use]
pub fn init_files(env: &dyn Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    match env(INIT_VARIABLE).filter(|path| !path.is_empty()) {
        Some(path) => vec![PathBuf::from(path)],
        None => existing(INIT_FILE, env),
    }
}

/// The profile files of a login shell that exist, the system file first.
#[must_use]
pub fn profile_files(env: &dyn Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    existing(PROFILE_FILE, env)
}

/// Appends `text` as statements to the startup file of the account and
/// returns the path of the file. The directory and the file are created when
/// they do not exist, readable by the account only on Linux and macOS.
///
/// # Errors
///
/// Returns the reason when the directory of the account is not known or the
/// file cannot be written.
pub fn append_user_init(
    env: &dyn Fn(&str) -> Option<String>,
    text: &str,
) -> Result<PathBuf, String> {
    use std::io::Write;

    let directory = user_dir(env)
        .ok_or_else(|| "the configuration directory of the account is not known".to_owned())?;
    create_private_directory(&directory)?;
    let path = directory.join(INIT_FILE);
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let mut file = open_private_append(&path)?;
    let separator = if existing.is_empty() || existing.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    file.write_all(format!("{separator}{text}\n").as_bytes())
        .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    Ok(path)
}

/// Creates the directory readable only by the owner.
#[cfg(unix)]
fn create_private_directory(directory: &std::path::Path) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;

    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)
        .map_err(|error| format!("cannot create {}: {error}", directory.display()))
}

/// Creates the directory.
#[cfg(not(unix))]
fn create_private_directory(directory: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(directory)
        .map_err(|error| format!("cannot create {}: {error}", directory.display()))
}

/// Opens the file for appending, readable only by the owner.
#[cfg(unix)]
fn open_private_append(path: &std::path::Path) -> Result<std::fs::File, String> {
    use std::os::unix::fs::OpenOptionsExt;

    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)
        .map_err(|error| format!("cannot open {}: {error}", path.display()))
}

/// Opens the file for appending.
#[cfg(not(unix))]
fn open_private_append(path: &std::path::Path) -> Result<std::fs::File, String> {
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|error| format!("cannot open {}: {error}", path.display()))
}

/// Divides the text of a startup file into statements.
///
/// A statement ends at the first line break where the brackets and the texts
/// are closed, the line does not end with `|>` or a backslash and the next
/// line does not start with `|>`. Empty lines and lines that hold only a
/// comment between statements are left out.
#[must_use]
pub fn chunks(text: &str) -> Vec<Chunk> {
    let lines: Vec<&str> = text.lines().collect();
    let mut result = Vec::new();
    let mut current = String::new();
    let mut first = 0;
    for (index, line) in lines.iter().enumerate() {
        if current.is_empty() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            first = index + 1;
        } else {
            current.push('\n');
        }
        current.push_str(line);
        let continued = lines
            .get(index + 1)
            .is_some_and(|next| next.trim_start().starts_with("|>"));
        if !balance(&current).is_incomplete() && !continued {
            result.push(Chunk {
                line: first,
                text: std::mem::take(&mut current),
            });
        }
    }
    if !current.is_empty() {
        result.push(Chunk {
            line: first,
            text: current,
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: statements are divided at complete lines.
    #[test]
    fn statements_are_divided_at_complete_lines() {
        let text =
            "# settings\nalias ll = \"list -l\"\n\nprompt \"{dir} \"\nlist \"/a\"\n  |> count\n";
        let found = chunks(text);
        assert_eq!(found.len(), 3);
        assert_eq!(
            found[0],
            Chunk {
                line: 2,
                text: "alias ll = \"list -l\"".to_owned()
            }
        );
        assert_eq!(
            found[2],
            Chunk {
                line: 5,
                text: "list \"/a\"\n  |> count".to_owned()
            }
        );
    }

    /// Covers the case: a function is one statement.
    #[test]
    fn a_function_is_one_statement() {
        let text = "define prompt() {\n    list \"/a\"\n}\nalias x = \"y\"\n";
        let found = chunks(text);
        assert_eq!(found.len(), 2);
        assert!(found[0].text.ends_with('}'));
        assert_eq!(found[1].line, 4);
    }

    /// Covers the case: an unfinished statement is kept.
    #[test]
    fn an_unfinished_statement_is_kept() {
        let found = chunks("write \"/a\" text: \"open\nline");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].line, 1);
    }

    /// Covers the case: places follow the environment.
    #[test]
    fn places_follow_the_environment() {
        let env = |name: &str| match name {
            "HOME" => Some("/home/user".to_owned()),
            _ => None,
        };
        if !cfg!(windows) {
            assert_eq!(
                user_dir(&env),
                Some(PathBuf::from("/home/user/.config/nurt"))
            );
            assert_eq!(system_dir(&env), Some(PathBuf::from("/etc/nurt")));
            let xdg = |name: &str| (name == "XDG_CONFIG_HOME").then(|| "/x".to_owned());
            assert_eq!(user_dir(&xdg), Some(PathBuf::from("/x/nurt")));
        }
    }

    /// Covers the case: statements are appended to the file of the account.
    #[test]
    fn statements_are_appended_to_the_file_of_the_account() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().display().to_string();
        let env = move |name: &str| match name {
            "HOME" | "APPDATA" => Some(home.clone()),
            _ => None,
        };
        let path = append_user_init(&env, "alias a = \"b\"").unwrap();
        assert!(path.ends_with("nurt/init.nurt") || path.ends_with("nurt\\init.nurt"));
        std::fs::write(&path, "x").unwrap();
        append_user_init(&env, "alias c = \"d\"").unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "x\nalias c = \"d\"\n"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(path.parent().unwrap())
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o077, 0);
        }
    }

    /// Covers the case: the variable replaces the files.
    #[test]
    fn the_variable_replaces_the_files() {
        let env = |name: &str| (name == INIT_VARIABLE).then(|| "/tmp/one.nurt".to_owned());
        assert_eq!(init_files(&env), vec![PathBuf::from("/tmp/one.nurt")]);
    }

    /// Covers the case: missing files are not listed.
    #[test]
    fn missing_files_are_not_listed() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().display().to_string();
        let env = move |name: &str| match name {
            "HOME" | "APPDATA" => Some(home.clone()),
            _ => None,
        };
        let dir = user_dir(&env).unwrap();
        assert!(init_files(&env).iter().all(|path| path.starts_with("/etc")));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(INIT_FILE), "alias a = \"b\"\n").unwrap();
        assert!(init_files(&env).contains(&dir.join(INIT_FILE)));
        assert!(!profile_files(&env).contains(&dir.join(PROFILE_FILE)));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
