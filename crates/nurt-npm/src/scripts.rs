// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-npm::scripts
// Responsibility:   Running the scripts of package.json in the environment npm gives them.
// Dependencies:     crate::config, crate::manifest
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Scripts of `package.json`.
//!
//! A script runs in the folder of its package through the shell: the setting
//! `script-shell`, else `/bin/sh` on Unix and `%ComSpec% /d /s /c` on
//! Windows; when that shell is missing, the shell of Nurt itself. Extra
//! arguments are quoted for the shell and appended. `PATH` starts with the
//! `node_modules/.bin` folders of the package and of every folder above it
//! and ends with a folder of links named `node`, `npm`, `npx` and `sh` to the
//! running executable, so `node` works in a script on a computer without
//! Node.js while an installed Node.js still wins. The variables
//! `npm_lifecycle_event`, `npm_lifecycle_script`, `npm_package_name`,
//! `npm_package_version`, `npm_package_json`, `npm_command`,
//! `npm_config_user_agent`, `npm_execpath`, `npm_node_execpath`, `NODE` and
//! `INIT_CWD` are set as npm sets them.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::config::Config;
use crate::manifest::Manifest;

/// What every script of a run shares.
#[derive(Debug, Clone)]
pub struct ScriptContext {
    /// The running executable.
    pub executable: PathBuf,
    /// The folder of the links `node`, `npm`, `npx`, `sh`.
    pub shim_dir: Option<PathBuf>,
    /// The npm command (`install`, `run-script`).
    pub command: String,
    /// The folder npm was started in.
    pub init_cwd: PathBuf,
    /// The setting `script-shell`.
    pub script_shell: Option<String>,
    /// Whether the scripts print nothing about themselves.
    pub silent: bool,
    /// Folders put first on `PATH` (the executables fetched by npx).
    pub extra_path: Vec<PathBuf>,
}

impl ScriptContext {
    /// The context for the npm command `command`.
    #[must_use]
    pub fn new(config: &Config, command: &str) -> ScriptContext {
        let executable = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("nurt"));
        let shim_dir = make_shims(&config.cache_dir(), &executable);
        ScriptContext {
            executable,
            shim_dir,
            command: command.to_owned(),
            init_cwd: std::env::current_dir().unwrap_or_default(),
            script_shell: config.get("script-shell").map(str::to_owned),
            silent: config.get("loglevel") == Some("silent") || config.flag("silent"),
            extra_path: Vec::new(),
        }
    }
}

/// Creates the folder of links to the running executable; `None` when the
/// links cannot be made.
fn make_shims(cache: &Path, executable: &Path) -> Option<PathBuf> {
    let folder = cache.join("shims").join(env!("CARGO_PKG_VERSION"));
    std::fs::create_dir_all(&folder).ok()?;
    for name in ["node", "npm", "npx", "sh"] {
        #[cfg(unix)]
        {
            let link = folder.join(name);
            let current = std::fs::read_link(&link).ok();
            if current.as_deref() != Some(executable) {
                std::fs::remove_file(&link).ok();
                std::os::unix::fs::symlink(executable, &link).ok()?;
            }
        }
        #[cfg(windows)]
        {
            let link = folder.join(format!("{name}.exe"));
            let same = std::fs::metadata(&link)
                .ok()
                .zip(std::fs::metadata(executable).ok())
                .is_some_and(|(a, b)| a.len() == b.len());
            if !same {
                let _ = std::fs::remove_file(&link);
                if std::fs::hard_link(executable, &link).is_err() {
                    std::fs::copy(executable, &link).ok()?;
                }
            }
        }
    }
    Some(folder)
}

/// The value of `PATH` for a script of the package in `directory`.
#[must_use]
pub fn script_path(context: &ScriptContext, directory: &Path) -> OsString {
    let mut parts: Vec<PathBuf> = context.extra_path.clone();
    parts.extend(
        directory
            .ancestors()
            .map(|folder| folder.join("node_modules").join(".bin"))
            .filter(|folder| folder.is_dir()),
    );
    if let Some(current) = std::env::var_os("PATH") {
        parts.extend(std::env::split_paths(&current));
    }
    if let Some(shims) = &context.shim_dir {
        parts.push(shims.clone());
    }
    std::env::join_paths(parts).unwrap_or_default()
}

/// Quotes `argument` for the shell of the scripts.
#[must_use]
pub fn quote(argument: &str) -> String {
    if cfg!(windows) {
        if argument.is_empty() || argument.contains([' ', '\t', '"', '&', '|', '<', '>', '^']) {
            format!("\"{}\"", argument.replace('"', "\"\""))
        } else {
            argument.to_owned()
        }
    } else if !argument.is_empty()
        && argument
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:,@%+".contains(c))
    {
        argument.to_owned()
    } else {
        format!("'{}'", argument.replace('\'', "'\\''"))
    }
}

/// Builds the command that runs the script in the shell.
fn shell_command(context: &ScriptContext, script: &str) -> Command {
    if let Some(shell) = &context.script_shell {
        let mut command = Command::new(shell);
        if cfg!(windows) && shell.to_ascii_lowercase().ends_with("cmd.exe") {
            command.args(["/d", "/s", "/c", script]);
        } else {
            command.args(["-c", script]);
        }
        return command;
    }
    if cfg!(windows) {
        let comspec = std::env::var_os("ComSpec").map(PathBuf::from);
        match comspec.filter(|path| path.is_file()) {
            Some(shell) => {
                let mut command = Command::new(shell);
                command.args(["/d", "/s", "/c", script]);
                command
            }
            None => {
                let mut command = Command::new(&context.executable);
                command.args(["cmd", "/d", "/s", "/c", script]);
                command
            }
        }
    } else if Path::new("/bin/sh").is_file() {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    } else {
        let mut command = Command::new(&context.executable);
        command.args(["sh", "-c", script]);
        command
    }
}

/// Runs the text `script` as the event `event` of `package`; returns the exit code.
///
/// # Errors
///
/// The message when the shell cannot be started.
pub fn run_text(
    context: &ScriptContext,
    package: &Manifest,
    event: &str,
    script: &str,
    args: &[String],
) -> Result<i32, String> {
    let directory = package
        .path
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let mut full = script.to_owned();
    for argument in args {
        full.push(' ');
        full.push_str(&quote(argument));
    }
    if !context.silent {
        eprintln!(
            "\n> {}@{} {event}\n> {full}\n",
            package.name(),
            package.version()
        );
    }
    let node = context
        .shim_dir
        .as_ref()
        .map(|folder| folder.join(if cfg!(windows) { "node.exe" } else { "node" }));
    let mut command = shell_command(context, &full);
    command
        .current_dir(&directory)
        .env("PATH", script_path(context, &directory))
        .env("npm_lifecycle_event", event)
        .env("npm_lifecycle_script", script)
        .env("npm_package_name", package.name())
        .env("npm_package_version", package.version())
        .env("npm_package_json", &package.path)
        .env("npm_command", &context.command)
        .env("npm_execpath", &context.executable)
        .env("INIT_CWD", &context.init_cwd)
        .env(
            "npm_config_user_agent",
            format!(
                "npm/10.9.2 node/v22.12.0 {} {} nurt/{}",
                std::env::consts::OS,
                std::env::consts::ARCH,
                env!("CARGO_PKG_VERSION")
            ),
        );
    if let Some(node) = &node {
        command.env("npm_node_execpath", node).env("NODE", node);
    }
    let status = command
        .status()
        .map_err(|error| format!("cannot start the shell of the scripts: {error}"))?;
    Ok(status.code().unwrap_or(1))
}

/// Runs the script `event` of `package` when it exists; 0 when it does not.
///
/// # Errors
///
/// The message when the shell cannot be started.
pub fn run_event(
    context: &ScriptContext,
    package: &Manifest,
    event: &str,
    args: &[String],
) -> Result<i32, String> {
    match package.script(event) {
        Some(script) => run_text(context, package, event, script, args),
        None => Ok(0),
    }
}

/// Runs `pre<name>`, `<name>` with `args` and `post<name>`, stopping at the
/// first failure, as `npm run <name>` does.
///
/// # Errors
///
/// The message when the shell cannot be started.
pub fn run_with_hooks(
    context: &ScriptContext,
    package: &Manifest,
    name: &str,
    args: &[String],
    ignore_scripts: bool,
) -> Result<i32, String> {
    if !ignore_scripts {
        let code = run_event(context, package, &format!("pre{name}"), &[])?;
        if code != 0 {
            return Ok(code);
        }
    }
    let code = run_event(context, package, name, args)?;
    if code != 0 || ignore_scripts {
        return Ok(code);
    }
    run_event(context, package, &format!("post{name}"), &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: arguments are quoted for the shell.
    #[test]
    fn arguments_are_quoted_for_the_shell() {
        if cfg!(windows) {
            assert_eq!(quote("a b"), "\"a b\"");
            assert_eq!(quote("plain"), "plain");
        } else {
            assert_eq!(quote("plain-1.0"), "plain-1.0");
            assert_eq!(quote("a b"), "'a b'");
            assert_eq!(quote("it's"), "'it'\\''s'");
            assert_eq!(quote(""), "''");
        }
    }

    /// Covers the case: a script sees the environment of npm.
    #[cfg(unix)]
    #[test]
    fn a_script_sees_the_environment_of_npm() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(
            directory.path().join("package.json"),
            r#"{"name":"app","version":"2.0.0","scripts":{"show":"echo \"$npm_lifecycle_event $npm_package_version\" > out.txt"}}"#,
        )
        .unwrap();
        let package = Manifest::read(directory.path()).unwrap();
        let context = ScriptContext {
            executable: PathBuf::from("/bin/true"),
            shim_dir: None,
            command: "run-script".into(),
            init_cwd: directory.path().to_path_buf(),
            script_shell: None,
            silent: true,
            extra_path: Vec::new(),
        };
        assert_eq!(
            run_with_hooks(&context, &package, "show", &[], false).unwrap(),
            0
        );
        let out = std::fs::read_to_string(directory.path().join("out.txt")).unwrap();
        assert_eq!(out.trim(), "show 2.0.0");
        assert_eq!(run_event(&context, &package, "missing", &[]).unwrap(), 0);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
