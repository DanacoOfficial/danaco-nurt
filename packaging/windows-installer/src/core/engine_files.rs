// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/engine_files.rs
// Responsibility:   Stages verify, extract and copy of an installation: the payload is checked, extracted and placed, and replaced files keep a backup.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! File stages of an installation.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::Install;
use super::engine_previous_installation::{is_setup_file, written_paths};
use super::engine_undo_entry::backup_of;
use crate::error::{SetupError, SetupResult};
use crate::model::{INTERPRETER_NAMES, LogLine, Tone};
use crate::payload;
use crate::setup_log::{self, Entry, FileRecord};

/// Records of the placed files: the record of `nurt.exe` and the records of the other files by folder.
type Placed = (Option<FileRecord>, Vec<(PathBuf, Vec<FileRecord>)>);

impl Install<'_> {
    /// Stage `verify`: checks the digest of the payload against `checksums.txt`.
    pub(super) fn verify(&mut self) -> SetupResult<()> {
        self.log.push(LogLine::command("verify", "sha256"));
        let mut last = 0.0f32;
        let mut ticks = Vec::new();
        payload::verify(&mut |done, total| {
            let fraction = done as f32 / total.max(1) as f32;
            if fraction - last >= 0.05 || done == total {
                last = fraction;
                ticks.push(fraction);
            }
        })?;
        for fraction in ticks {
            self.tick(fraction);
        }
        self.log.push(LogLine::answer(
            "ok  the digest matches checksums.txt",
            Tone::Ok,
        ));
        Ok(())
    }

    // -------------------------------------------------------------------------- extract

    /// Directories that have to exist for the files, with the missing ones first.
    fn missing_dirs(&self, wanted: &HashSet<PathBuf>) -> Vec<PathBuf> {
        let mut missing: Vec<PathBuf> = Vec::new();
        for directory in wanted {
            for ancestor in directory.ancestors() {
                if ancestor.as_os_str().is_empty()
                    || ancestor.exists()
                    || missing.iter().any(|known| known == ancestor)
                {
                    continue;
                }
                missing.push(ancestor.to_path_buf());
            }
        }
        missing.sort_by_key(|path| path.components().count());
        missing
    }

    /// Stage `extract`: keeps the earlier installation of another version as the previous version,
    /// creates the missing folders, opens the setup log being written and extracts the payload to
    /// the staging folder.
    pub(super) fn extract(&mut self) -> SetupResult<()> {
        self.log.push(LogLine::command("extract", ""));
        let items = payload::list()?;
        let mut wanted: HashSet<PathBuf> = HashSet::new();
        wanted.insert(self.layout.bin.clone());
        for item in &items {
            if let Some(destination) =
                payload::destination(&item.name, &self.layout, self.env.options.completions)
                && let Some(parent) = destination.parent()
            {
                wanted.insert(parent.to_path_buf());
            }
        }
        wanted.insert(self.layout.root.clone());
        if self.keeps_previous() {
            self.keep_previous()?;
        }
        self.create_folders(&wanted)?;
        fs::create_dir_all(&self.staging).map_err(|error| SetupError::io(&self.staging, &error))?;
        let staging = self.staging.clone();
        let cancel = self.env.cancel;
        let mut ticks: Vec<f32> = Vec::new();
        let mut last = 0.0f32;
        let layout = &self.layout;
        let completions = self.env.options.completions;
        let is_installed = |name: &str| payload::destination(name, layout, completions).is_some();
        let extracted =
            payload::extract(&staging, &is_installed, cancel, &mut |done, total, _| {
                let fraction = done as f32 / total.max(1) as f32;
                if fraction - last >= 0.04 || done == total {
                    last = fraction;
                    ticks.push(fraction);
                }
            })?;
        for fraction in ticks {
            self.tick(fraction);
        }
        self.extracted = extracted;
        let what = if self.layout.docs {
            "nurt.exe and the documentation"
        } else {
            "nurt.exe"
        };
        self.log.push(LogLine::answer(what, Tone::Plain));
        Ok(())
    }

    /// Creates the missing folders and opens the setup log being written; a failure removes the
    /// folders created so far.
    fn create_folders(&mut self, wanted: &HashSet<PathBuf>) -> SetupResult<()> {
        let missing = self.missing_dirs(wanted);
        let mut created: Vec<String> = Vec::new();
        for directory in &missing {
            if let Err(error) = fs::create_dir(directory) {
                for path in created.iter().rev() {
                    let _ = fs::remove_dir(path);
                }
                return Err(SetupError::io(directory, &error));
            }
            created.push(directory.display().to_string());
        }
        let writing = setup_log::writing_path(&self.layout.root);
        if !self.setup_log.is_attached()
            && let Err(error) = self.setup_log.attach(&writing)
        {
            for path in created.iter().rev() {
                let _ = fs::remove_dir(path);
            }
            return Err(SetupError::io(&writing, &error));
        }
        if !created.is_empty() {
            self.setup_log.push(Entry::CreateDirs { paths: created });
        }
        Ok(())
    }

    // ---------------------------------------------------------------------------- copy

    /// Moves a file that is in the way to a backup name; the rollback moves it back.
    fn keep_backup(&mut self, path: &Path) -> SetupResult<bool> {
        if !path.exists() {
            return Ok(false);
        }
        let backup = backup_of(path);
        let _ = fs::remove_file(&backup);
        fs::rename(path, &backup).map_err(|error| SetupError::io(path, &error))?;
        self.backups.push(backup);
        Ok(true)
    }

    /// Moves an extracted file to its destination, or copies it across volumes; a file in the way
    /// keeps a backup.
    fn place(&mut self, staged: &Path, destination: &Path) -> SetupResult<bool> {
        let replaced = self.keep_backup(destination)?;
        self.placed.push((destination.to_path_buf(), replaced));
        if fs::rename(staged, destination).is_err() {
            fs::copy(staged, destination).map_err(|error| SetupError::io(destination, &error))?;
            let _ = fs::remove_file(staged);
        }
        Ok(replaced)
    }

    /// Writes bytes to a destination; a file in the way keeps a backup.
    fn write_bytes(&mut self, destination: &Path, bytes: &[u8]) -> SetupResult<bool> {
        let replaced = self.keep_backup(destination)?;
        self.placed.push((destination.to_path_buf(), replaced));
        fs::write(destination, bytes).map_err(|error| SetupError::io(destination, &error))?;
        Ok(replaced)
    }

    /// Stage `copy`: places the extracted files, the interpreter names, the uninstaller and the
    /// icon, and sets aside the files of an earlier installation that the archive no longer has.
    pub(super) fn copy(&mut self) -> SetupResult<()> {
        let old = setup_log::read(&self.layout.setup_log())
            .ok()
            .map(|records| written_paths(&records))
            .unwrap_or_default();
        let extracted = std::mem::take(&mut self.extracted);
        let total = extracted.len().max(1) as f32 + 3.0;
        let mut placed: HashSet<String> = HashSet::new();
        let (exe_record, groups) = self.place_extracted(&extracted, &mut placed, total)?;
        let Some(exe) = exe_record else {
            return Err(SetupError::new(
                "payload-corrupt",
                "the archive has no nurt.exe",
            ));
        };
        self.log.push(LogLine::command(
            "copy",
            &self.layout.exe().display().to_string(),
        ));
        self.setup_log.push(Entry::WriteFiles {
            dir: self.layout.bin.display().to_string(),
            files: vec![exe],
        });
        self.log.push(LogLine::answer(
            format!("setup log entry {}", self.number() - 1),
            Tone::Plain,
        ));
        for (dir, files) in groups {
            self.setup_log.push(Entry::WriteFiles {
                dir: dir.display().to_string(),
                files,
            });
        }
        self.make_interpreter_names(&mut placed)?;
        self.set_aside_obsolete(old, &placed)?;
        self.tick((total - 2.0) / total);
        self.copy_uninstaller()?;
        self.tick(1.0);
        Ok(())
    }

    /// Places the extracted files at their destinations and returns their records: the record of
    /// `nurt.exe` and the records of the other files by folder.
    fn place_extracted(
        &mut self,
        extracted: &[payload::Extracted],
        placed: &mut HashSet<String>,
        total: f32,
    ) -> SetupResult<Placed> {
        let completions = self.env.options.completions;
        let mut groups: Vec<(PathBuf, Vec<FileRecord>)> = Vec::new();
        let mut exe_record: Option<FileRecord> = None;
        for (index, file) in extracted.iter().enumerate() {
            if (self.env.cancel)() {
                return Err(SetupError::new("cancelled", ""));
            }
            let Some(destination) = payload::destination(&file.name, &self.layout, completions)
            else {
                continue;
            };
            let replaced = self.place(&file.path, &destination)?;
            self.size += file.size;
            placed.insert(destination.display().to_string().to_ascii_lowercase());
            let folder = if file.name.eq_ignore_ascii_case("nurt.exe") {
                self.layout.bin.clone()
            } else if self.layout.docs && destination.starts_with(self.layout.doc()) {
                self.layout.doc()
            } else {
                self.layout.root.clone()
            };
            let relative = destination.strip_prefix(&folder).map_or_else(
                |_| destination.display().to_string(),
                |rest| rest.display().to_string(),
            );
            let record = FileRecord {
                path: relative,
                sha256: file.sha256.clone(),
                size: file.size,
                replaced,
            };
            if file.name.eq_ignore_ascii_case("nurt.exe") {
                exe_record = Some(record);
            } else if let Some(group) = groups.iter_mut().find(|(dir, _)| *dir == folder) {
                group.1.push(record);
            } else {
                groups.push((folder, vec![record]));
            }
            self.tick((index as f32 + 1.0) / total);
        }
        Ok((exe_record, groups))
    }

    /// Sets aside the files of an earlier installation that the new archive no longer has; the
    /// commit removes them and the rollback puts them back.
    fn set_aside_obsolete(
        &mut self,
        old: Vec<PathBuf>,
        placed: &HashSet<String>,
    ) -> SetupResult<()> {
        for path in old {
            if !placed.contains(&path.display().to_string().to_ascii_lowercase())
                && path.is_file()
                && !is_setup_file(&path, &self.layout)
            {
                self.keep_backup(&path)?;
                self.obsolete.push(path);
            }
        }
        Ok(())
    }

    /// Writes the icon and the uninstaller (the wizard without the program archive), with their
    /// entry.
    fn copy_uninstaller(&mut self) -> SetupResult<()> {
        let icon = self.layout.icon();
        let icon_replaced = self.write_bytes(&icon, payload::ICON)?;
        let uninstaller = self.layout.uninstaller();
        let uninstaller_replaced = self.keep_backup(&uninstaller)?;
        self.placed
            .push((uninstaller.clone(), uninstaller_replaced));
        let copied = payload::write_uninstaller(&uninstaller)
            .map_err(|error| SetupError::io(&uninstaller, &error))?;
        self.size += copied + payload::ICON.len() as u64;
        let uninstaller_sum = payload::sha256_of_file(&uninstaller)
            .map_err(|error| SetupError::io(&uninstaller, &error))?;
        self.setup_log.push(Entry::WriteFiles {
            dir: self.layout.root.display().to_string(),
            files: vec![
                FileRecord {
                    path: "uninstall.exe".into(),
                    sha256: uninstaller_sum,
                    size: copied,
                    replaced: uninstaller_replaced,
                },
                FileRecord {
                    path: "nurt.ico".into(),
                    sha256: payload::sha256_of(payload::ICON),
                    size: payload::ICON.len() as u64,
                    replaced: icon_replaced,
                },
            ],
        });
        Ok(())
    }

    /// Makes the names of the compatibility interpreters next to `nurt.exe`: a hard link of each
    /// name to `nurt.exe`, or a copy where the volume cannot link.
    fn make_interpreter_names(&mut self, placed: &mut HashSet<String>) -> SetupResult<()> {
        if !self.env.options.interpreters {
            return Ok(());
        }
        let exe = self.layout.exe();
        self.log.push(LogLine::command(
            "names",
            &self.layout.bin.display().to_string(),
        ));
        let size = fs::metadata(&exe)
            .map_err(|error| SetupError::io(&exe, &error))?
            .len();
        let sum = payload::sha256_of_file(&exe).map_err(|error| SetupError::io(&exe, &error))?;
        let mut files = Vec::new();
        let mut copies = 0u32;
        for name in INTERPRETER_NAMES {
            if (self.env.cancel)() {
                return Err(SetupError::new("cancelled", ""));
            }
            let destination = self.layout.bin.join(name);
            let replaced = self.keep_backup(&destination)?;
            self.placed.push((destination.clone(), replaced));
            if fs::hard_link(&exe, &destination).is_err() {
                fs::copy(&exe, &destination)
                    .map_err(|error| SetupError::io(&destination, &error))?;
                copies += 1;
                self.size += size;
            }
            placed.insert(destination.display().to_string().to_ascii_lowercase());
            files.push(FileRecord {
                path: name.to_string(),
                sha256: sum.clone(),
                size,
                replaced,
            });
        }
        self.setup_log.push(Entry::InterpreterNames {
            dir: self.layout.bin.display().to_string(),
            files,
        });
        let linked = INTERPRETER_NAMES.len() as u32 - copies;
        self.log.push(LogLine::answer(
            format!("{linked} hard links, {copies} copies"),
            Tone::Plain,
        ));
        Ok(())
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
