// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-npm
// Responsibility:   The npm and npx personalities of Nurt: entry point and dispatch of the commands.
// Dependencies:     nurt-interp-host, crate::cli, crate::commands
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The npm and npx of Nurt.
//!
//! The executable started as `npm` or `npx` (or `nurt npm`, `nurt npx`) runs
//! the package manager of Node.js without Node.js installed: the registry
//! client, the resolution of the dependency tree with `package-lock.json`
//! version 3, the installation with integrity checks, the executables of
//! `node_modules/.bin`, the lifecycle scripts and `npx`. The scripts get a
//! `node` on `PATH` that is Nurt itself when no Node.js is installed.
//!
//! | Command | Use |
//! |---|---|
//! | `install`, `i`, `add` | installs the dependencies or adds packages (`-D`, `-O`, `-E`, `-g`, `--no-save`) |
//! | `ci` | installs exactly the lockfile into a clean `node_modules` |
//! | `uninstall`, `rm` | removes packages |
//! | `update` | moves packages to the newest versions their ranges allow |
//! | `run`, `test`, `start`, `stop`, `restart` | runs scripts with `pre` and `post` scripts |
//! | `exec`, `x`, npx | runs an executable of the project or of a fetched package |
//! | `init` | writes `package.json`, or runs `create-<name>` for `init <name>` |
//! | `view`, `info` | shows a package of the registry |
//! | `config` | `get`, `set`, `delete`, `list` of `.npmrc` |
//! | `pack` | writes the package tarball |
//! | `version` | raises the version, with a git commit and tag in a repository |
//! | `ls`, `outdated`, `audit`, `prune` | inspects and tidies the tree |
//! | `root`, `bin`, `prefix` | prints the folders |
//!
//! Not supported: git dependencies, workspaces, `publish`, native addons
//! built with `node-gyp`.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "npm writes its results to the standard output and its messages to the standard error"
)]

pub mod cli;
pub mod commands;
pub mod config;
pub mod install;
pub mod integrity;
pub mod manifest;
pub mod registry;
pub mod scripts;
pub mod semver;
pub mod spec;
pub mod tree;

use nurt_interp_host::{Invocation, Personality};

/// The npm release whose behavior the commands follow, printed by `npm --version`.
pub const NPM_COMPATIBLE_VERSION: &str = "10.9.2";

const USAGE: &str = "npm <command>\n\n\
Usage:\n\n\
npm install          install all the dependencies in your project\n\
npm install <foo>    add the <foo> dependency to your project\n\
npm ci               install exactly the lockfile into a clean node_modules\n\
npm test             run this project's tests\n\
npm run <foo>        run the script named <foo>\n\
npm exec <cmd>       run a command from a local or remote npm package\n\
npm init             create a package.json file\n\
npm view <pkg>       view registry info\n\
npm <command> -h     quick help on <command>\n\n\
All commands:\n\n\
    audit, bin, ci, config, exec, init, install, ls, outdated, pack,\n\
    prefix, prune, restart, root, run-script, start, stop, test,\n\
    uninstall, update, version, view\n\n\
Configuration: .npmrc in the project and in the home folder,\n\
npm_config_<key> variables and --<key>=<value> options.\n\n\
npm of Danaco Nurt: no Node.js required; git dependencies, workspaces,\n\
publish and node-gyp are not supported.\n";

/// The commands that change the files of the project: `node_modules`,
/// `package.json` and `package-lock.json`.
pub const PROJECT_CHANGING_COMMANDS: &[&str] = &["install", "ci", "uninstall", "update", "prune"];

/// The project folder of an npm invocation whose command changes the files of
/// the project, so that the host can record the changes in a journal; `None`
/// for npx, for a command that reads only, for `--global`, `--dry-run`,
/// `--help` and `--version`.
#[must_use]
pub fn journaled_project(invocation: &Invocation) -> Option<std::path::PathBuf> {
    if invocation.personality != Personality::Npm {
        return None;
    }
    let arguments: Vec<String> = invocation
        .args
        .iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let line = cli::parse(&arguments);
    let changes_project = PROJECT_CHANGING_COMMANDS.contains(&line.command.as_str())
        && !["global", "dry-run", "help", "version"]
            .iter()
            .any(|flag| line.flag(flag));
    if !changes_project {
        return None;
    }
    let current = std::env::current_dir().ok()?;
    Some(match line.option("prefix") {
        Some(prefix) => std::path::PathBuf::from(prefix),
        None => manifest::find_project(&current).unwrap_or(current),
    })
}

/// Runs npm or npx for the invocation and returns the exit code.
#[must_use]
pub fn run(invocation: Invocation) -> i32 {
    let arguments: Vec<String> = invocation
        .args
        .iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    if invocation.personality == Personality::Npx {
        let line = cli::parse_npx(&arguments);
        if line.flag("version") && line.args.is_empty() {
            println!("{NPM_COMPATIBLE_VERSION}");
            return 0;
        }
        let run = commands::Run::new(line);
        let program = run.line.args.first().cloned();
        let args = run.line.rest.clone();
        return run.exec(program.as_deref(), &args);
    }
    let line = cli::parse(&arguments);
    if line.command.is_empty() {
        if line.flag("version") {
            println!("{NPM_COMPATIBLE_VERSION}");
            return 0;
        }
        print!("{USAGE}");
        return i32::from(!line.flag("help"));
    }
    if line.flag("help") || line.command == "help" {
        print!("{USAGE}");
        return 0;
    }
    let run = commands::Run::new(line);
    let mut script_args: Vec<String> = run.line.args.clone();
    script_args.extend(run.line.rest.iter().cloned());
    match run.line.command.as_str() {
        "install" => run.install(),
        "ci" => run.ci(),
        "uninstall" => run.uninstall(),
        "update" => run.update(),
        "prune" => run.prune(),
        "run-script" => {
            let name = script_args.first().cloned();
            let rest = if script_args.is_empty() {
                Vec::new()
            } else {
                script_args[1..].to_vec()
            };
            run.run_script(name.as_deref(), &rest)
        }
        "test" | "start" | "stop" | "restart" => {
            let name = run.line.command.clone();
            run.run_script(Some(&name), &script_args)
        }
        "exec" => {
            let program = run.line.args.first().cloned();
            let mut args: Vec<String> = run.line.args.iter().skip(1).cloned().collect();
            args.extend(run.line.rest.iter().cloned());
            run.exec(program.as_deref(), &args)
        }
        "init" => run.init(),
        "view" => run.view(),
        "config" => run.config_command(),
        "get" | "set" => {
            let mut line = run.line.clone();
            line.args.insert(0, line.command.clone());
            line.command = "config".to_owned();
            commands::Run { line, ..run }.config_command()
        }
        "pack" => run.pack(),
        "version" => run.version(),
        "ls" => run.ls(),
        "outdated" => run.outdated(),
        "audit" => run.audit(),
        "root" | "bin" | "prefix" => {
            let which = run.line.command.clone();
            run.locations(&which)
        }
        other => {
            eprintln!(
                "npm error Unknown command: \"{other}\"\n\nTo see a list of supported npm commands, run:\n  npm help"
            );
            1
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
