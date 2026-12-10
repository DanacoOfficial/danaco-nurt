// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/engine_integration.rs
// Responsibility:   Stage shortcuts of an installation: shortcuts, the Windows Terminal profile, the tab completion and the first configuration.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Optional parts of an installation; their problems become warnings.

use std::fs;
use std::path::{Path, PathBuf};

use super::Install;
use crate::error::SetupResult;
use crate::model::{LogLine, Scope, Tone, UserPaths};
use crate::setup_log::Entry;
use crate::{paths, shortcuts, terminal, textedit};

impl Install<'_> {
    /// The shortcuts of a kind (`start`, `desktop` or `quick`) with their paths.
    fn links(&self, paths_and_links: &mut Vec<(PathBuf, shortcuts::Link)>, kind: &str) {
        let options = self.env.options;
        let user = self.env.user;
        let terminal_exe = paths::terminal_executable(user);
        // The shortcut of the profile starts the launcher, so it is made only when the
        // launcher exists; a Windows Terminal without `wt.exe` gets the profile
        // in its settings but no shortcut with a missing target. The launcher is
        // the alias of the account that runs the setup, so an installation for all
        // users does not point the shortcuts of the other accounts at it.
        let terminal = (options.terminal_profile
            && self.scope == Scope::User
            && paths::terminal_launcher_present(user))
        .then_some(terminal_exe.as_path());
        let file = |folder: PathBuf, name: &str| folder.join(format!("{name}.lnk"));
        match kind {
            "start" => {
                let folder = paths::start_menu(self.scope, user).join(shortcuts::PROGRAM_NAME);
                let program = file(folder.clone(), shortcuts::PROGRAM_NAME);
                let undo = file(folder, shortcuts::UNDO_NAME);
                paths_and_links.push((
                    program.clone(),
                    shortcuts::program_link(program, &self.layout, &user.profile, terminal),
                ));
                paths_and_links.push((undo.clone(), shortcuts::undo_link(undo, &self.layout)));
            }
            "desktop" => {
                let path = file(paths::desktop(self.scope, user), shortcuts::PROGRAM_NAME);
                paths_and_links.push((
                    path.clone(),
                    shortcuts::program_link(path, &self.layout, &user.profile, terminal),
                ));
            }
            _ => {
                let path = file(paths::quick_launch(user), shortcuts::PROGRAM_NAME);
                paths_and_links.push((
                    path.clone(),
                    shortcuts::program_link(path, &self.layout, &user.profile, terminal),
                ));
            }
        }
    }

    /// Creates the shortcuts of a kind and writes their entry; a failure removes the shortcuts
    /// written before it and becomes a warning.
    fn make_shortcuts(&mut self, kind: &str) {
        let mut pairs = Vec::new();
        self.links(&mut pairs, kind);
        let folder = pairs
            .first()
            .and_then(|(path, _)| path.parent().map(Path::to_path_buf));
        let folder_created = (kind == "start")
            .then(|| folder.clone())
            .flatten()
            .filter(|dir| !dir.exists() || self.earlier_folders.contains(dir));
        self.log.push(LogLine::command(
            "shortcut",
            &pairs[0].0.display().to_string(),
        ));
        let links: Vec<shortcuts::Link> = pairs.iter().map(|(_, link)| link.clone()).collect();
        let existing: Vec<bool> = pairs.iter().map(|(path, _)| path.exists()).collect();
        // A failed creation removes the shortcuts that were written before the failure.
        let written: Vec<String> = pairs
            .iter()
            .zip(&existing)
            .filter(|(_, existed)| !**existed)
            .map(|((path, _), _)| path.display().to_string())
            .collect();
        let entry_paths: Vec<String> = pairs
            .iter()
            .map(|(path, _)| path.display().to_string())
            .collect();
        match shortcuts::create(&links) {
            Ok(()) => {
                self.setup_log.push(Entry::Shortcuts {
                    paths: entry_paths,
                    dir_created: folder_created.map(|dir| dir.display().to_string()),
                });
                self.log.push(LogLine::answer("created", Tone::Plain));
            }
            Err(error) => {
                for path in &written {
                    let _ = fs::remove_file(path);
                }
                self.warn(format!("the shortcut was not created: {error}"));
            }
        }
    }

    /// Stage `shortcuts`: the optional parts that the options choose; their problems become warnings.
    pub(super) fn integrate(&mut self) -> SetupResult<()> {
        let options = self.env.options.clone();
        let user = self.env.user.clone();
        let total = [
            options.start_menu,
            options.desktop,
            options.quick_launch,
            options.terminal_profile,
            options.completions,
            options.write_config,
        ]
        .iter()
        .filter(|on| **on)
        .count();
        if total == 0 {
            self.skipped = true;
            return Ok(());
        }
        let mut done = 0f32;
        let step = |done: &mut f32, run: &mut Self| {
            *done += 1.0;
            run.tick(*done / total as f32);
        };
        if options.start_menu {
            self.make_shortcuts("start");
            step(&mut done, self);
        }
        if options.desktop {
            self.make_shortcuts("desktop");
            step(&mut done, self);
        }
        if options.quick_launch {
            self.make_shortcuts("quick");
            step(&mut done, self);
        }
        if options.terminal_profile {
            self.terminal(&user);
            step(&mut done, self);
        }
        if options.completions {
            self.completion(&user);
            step(&mut done, self);
        }
        if options.write_config {
            self.config(&user);
            step(&mut done, self);
        }
        Ok(())
    }

    /// Writes the Windows Terminal profile and, when chosen, makes it the default profile.
    fn terminal(&mut self, user: &UserPaths) {
        let directory = paths::terminal_fragments(self.scope, user);
        let dir_created = !directory.exists() || self.earlier_folders.contains(&directory);
        self.log.push(LogLine::command("terminal", "Danaco Nurt"));
        match terminal::write_fragment(&directory, &self.layout.exe(), &self.layout.icon()) {
            Ok(()) => {
                self.setup_log.push(Entry::TerminalFragment {
                    path: directory
                        .join(terminal::FRAGMENT_FILE)
                        .display()
                        .to_string(),
                    dir_created,
                });
                self.log.push(LogLine::answer(
                    "profile added to Windows Terminal",
                    Tone::Plain,
                ));
            }
            Err(error) => {
                let _ = fs::remove_file(directory.join(terminal::FRAGMENT_FILE));
                if dir_created {
                    let _ = fs::remove_dir(&directory);
                }
                self.warn(format!(
                    "the Windows Terminal profile was not written: {error}"
                ));
                return;
            }
        }
        if self.env.options.terminal_default {
            match terminal::set_default(user) {
                Ok(files) if files.is_empty() && paths::terminal_settings(user).is_empty() => {
                    self.warn(
                        "Windows Terminal has no settings file: the profile is not the default",
                    );
                }
                Ok(files) if files.is_empty() => self.log.push(LogLine::answer(
                    "already the default profile of Windows Terminal",
                    Tone::Plain,
                )),
                Ok(files) => {
                    self.setup_log.push(Entry::TerminalDefault { files });
                    self.log.push(LogLine::answer(
                        "the default profile of Windows Terminal",
                        Tone::Plain,
                    ));
                }
                Err(error) => self.warn(format!("the default profile was not changed: {error}")),
            }
        }
    }

    /// Adds the tab completion to the PowerShell profiles that PowerShell runs under its execution
    /// policy.
    fn completion(&mut self, user: &UserPaths) {
        let script = self.layout.completion();
        self.log.push(LogLine::command("completion", "powershell"));
        if !script.is_file() {
            self.warn(format!(
                "the completion script is missing: {}",
                script.display()
            ));
            return;
        }
        let (runs, blocked): (Vec<PathBuf>, Vec<PathBuf>) = paths::powershell_profiles(user)
            .into_iter()
            .partition(|profile| (self.env.profile_runs)(profile));
        for profile in &blocked {
            self.warn(format!(
                "PowerShell does not run {} under its execution policy, so the tab completion was \
                 not added there; allow it with Set-ExecutionPolicy -Scope CurrentUser RemoteSigned \
                 and run the setup again",
                profile.display()
            ));
        }
        if runs.is_empty() {
            return;
        }
        match terminal::add_completion_to(&runs, &script) {
            Ok(files) => {
                if !files.is_empty() {
                    self.setup_log.push(Entry::PowershellProfile { files });
                }
                self.log.push(LogLine::answer(
                    "tab completion in the PowerShell profiles",
                    Tone::Plain,
                ));
            }
            Err(error) => self.warn(format!("the completion was not added: {error}")),
        }
    }

    /// Writes the first configuration of the user when there is none.
    fn config(&mut self, user: &UserPaths) {
        let path = paths::user_config(user);
        self.log
            .push(LogLine::command("config", &path.display().to_string()));
        if path.exists() {
            self.log
                .push(LogLine::answer("exists, left unchanged", Tone::Plain));
            return;
        }
        let Some(parent) = path.parent().map(Path::to_path_buf) else {
            return;
        };
        let dir_created = !parent.exists();
        let written = fs::create_dir_all(&parent).and_then(|()| {
            fs::write(
                &path,
                textedit::config_toml(&self.env.options.config, self.env.version),
            )
        });
        match written {
            Ok(()) => {
                self.setup_log.push(Entry::ConfigFile {
                    path: path.display().to_string(),
                    dir_created: dir_created.then(|| parent.display().to_string()),
                });
                self.log.push(LogLine::answer("written", Tone::Plain));
            }
            Err(error) => {
                let _ = fs::remove_file(&path);
                self.warn(format!("the configuration was not written: {error}"));
            }
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
