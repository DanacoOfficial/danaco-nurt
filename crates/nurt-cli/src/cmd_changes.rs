// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::cmd_changes
// Responsibility:   The recorded file changes of the cmd interpreter, made by programs of the Nurt engine.
// Dependencies:     nurt-cmd, nurt-core, nurt-contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The file changes of the `cmd` interpreter through the engine of Nurt.
//!
//! Each change of `del`, `copy`, `move`, `ren`, `md`, `rd` and `mklink` runs
//! one program of the Nurt command language (`remove`, `copy`, `move`,
//! `create`, `write`) on the system engine, so the file layer records it in
//! the trash and `nurt undo` reverses it. The variable `NURT_CMD_TRASH`
//! with the value `off` keeps the interpreter on the direct changes.
//!
//! An error of a program becomes an [`io::Error`] whose kind follows the
//! code: `E_NOT_FOUND` is `NotFound`, `E_EXISTS` is `AlreadyExists`,
//! `E_PERMISSION` and `E_PRIVILEGE` are `PermissionDenied`, `E_NOT_EMPTY` is
//! `DirectoryNotEmpty`; any other code is `Other` with the message of Nurt.

use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use nurt_cmd::changes::{FileChanges, LinkKind};
use nurt_contracts::envelope::Request;
use nurt_core::{Engine, EngineConfig, Frontend, LanguageFrontend, UnavailableFrontend};

/// The variable that turns the trash of the interpreter off.
pub const LOG_VARIABLE: &str = "NURT_CMD_TRASH";

/// File changes made by programs of an engine of Nurt.
pub struct EngineChanges {
    engine: Mutex<Engine>,
}

impl EngineChanges {
    /// Returns the locked engine.
    fn engine(&self) -> MutexGuard<'_, Engine> {
        match self.engine.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// Runs one program and maps its error.
    fn run(&self, program: &str) -> io::Result<()> {
        let request = Request::program(program);
        let response = self.engine().run(&request);
        match &response.report.error {
            None => Ok(()),
            Some(error) => {
                let kind = match error.code().as_str() {
                    "E_NOT_FOUND" => io::ErrorKind::NotFound,
                    "E_EXISTS" => io::ErrorKind::AlreadyExists,
                    "E_PERMISSION" | "E_PRIVILEGE" => io::ErrorKind::PermissionDenied,
                    "E_NOT_EMPTY" => io::ErrorKind::DirectoryNotEmpty,
                    _ => io::ErrorKind::Other,
                };
                Err(io::Error::new(kind, error.data().message.clone()))
            }
        }
    }
}

/// A path as a text literal of the Nurt language: in double quotes, with `\`
/// and `"` escaped and `/` as the separator.
fn literal(path: &Path) -> String {
    text_literal(&path.to_string_lossy().replace('\\', "/"))
}

/// A text literal of the Nurt language.
fn text_literal(text: &str) -> String {
    let mut literal = String::with_capacity(text.len() + 2);
    literal.push('"');
    for c in text.chars() {
        match c {
            '\\' => literal.push_str("\\\\"),
            '"' => literal.push_str("\\\""),
            '\n' => literal.push_str("\\n"),
            '\r' => literal.push_str("\\r"),
            '\t' => literal.push_str("\\t"),
            other => literal.push(other),
        }
    }
    literal.push('"');
    literal
}

impl FileChanges for EngineChanges {
    /// Creates the directory at the path.
    fn create_directory(&self, path: &Path) -> io::Result<()> {
        self.run(&format!("create {} type: directory", literal(path)))
    }

    /// Removes the directory at the path.
    fn remove_directory(&self, path: &Path, recursive: bool) -> io::Result<()> {
        if !recursive {
            let empty = std::fs::read_dir(path)?.next().is_none();
            if !empty {
                return Err(io::Error::from(io::ErrorKind::DirectoryNotEmpty));
            }
        }
        self.run(&format!("remove {} on_missing: error", literal(path)))
    }

    /// Removes the file at the path.
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.run(&format!("remove {} on_missing: error", literal(path)))
    }

    /// Writes the content to the file.
    fn write_file(&self, target: &Path, content: &[u8]) -> io::Result<()> {
        match std::str::from_utf8(content) {
            Ok(text) => self.run(&format!(
                "write {} {} mode: overwrite line_ending: keep",
                literal(target),
                text_literal(text)
            )),
            Err(_) => std::fs::write(target, content),
        }
    }

    /// Copies the source file to the target.
    fn copy_file(&self, source: &Path, target: &Path) -> io::Result<()> {
        self.run(&format!(
            "copy {} to: {} on_conflict: overwrite",
            literal(source),
            literal(target)
        ))
    }

    /// Moves the source to the target.
    fn rename(&self, source: &Path, target: &Path) -> io::Result<()> {
        self.run(&format!(
            "move {} to: {} on_conflict: error",
            literal(source),
            literal(target)
        ))
    }

    /// Creates the link to the target.
    fn create_link(&self, link: &Path, target: &Path, kind: LinkKind) -> io::Result<()> {
        let options = match kind {
            LinkKind::Hard => "type: link hard: true",
            LinkKind::Junction => "type: junction",
            LinkKind::FileSymbolic | LinkKind::DirectorySymbolic => "type: link",
        };
        self.run(&format!(
            "create {} {options} target: {}",
            literal(link),
            text_literal(&target.to_string_lossy())
        ))
    }
}

/// The recorded changes for the interpreter, unless `NURT_CMD_TRASH` is
/// `off` or the engine cannot be opened; `None` keeps the direct changes.
#[must_use]
pub fn logged_changes() -> Option<Arc<dyn FileChanges>> {
    let switched_off =
        std::env::var(LOG_VARIABLE).is_ok_and(|value| value.eq_ignore_ascii_case("off"));
    if switched_off {
        return None;
    }
    let frontend: Arc<dyn Frontend> = match LanguageFrontend::new() {
        Ok(frontend) => Arc::new(frontend),
        Err(_) => Arc::new(UnavailableFrontend),
    };
    let engine = Engine::open(EngineConfig::system().with_frontend(frontend)).ok()?;
    Some(Arc::new(EngineChanges {
        engine: Mutex::new(engine),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: paths become text literals with forward slashes.
    #[test]
    fn paths_become_text_literals_with_forward_slashes() {
        assert_eq!(literal(Path::new("C:\\a b\\c\"d")), "\"C:/a b/c\\\"d\"");
        assert_eq!(text_literal("x\ny"), "\"x\\ny\"");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
