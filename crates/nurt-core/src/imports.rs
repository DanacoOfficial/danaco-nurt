// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::imports
// Responsibility:   Loading of the functions of script files named by `import` statements, before a program is bound.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Loading of the functions of script files named by `import` statements,
//! before a program is bound.
//!
//! `import "/srv/lib/deploy.nurt"` is replaced by the `define` statements of
//! the file, so the program that is bound, hashed and recorded holds the code
//! it runs. A file may hold only `define` and `import` statements: loading it
//! runs nothing. A relative path is relative to the directory of the
//! importing file, or to the call parameter `base` for the program itself. A
//! file is read through the file system of the engine, as a regular file and
//! not through a link, and is trusted as the anchor of the log is: it
//! belongs to the account that runs the engine or to the administrator, and
//! neither its group nor others can write it. The checks are made on the open
//! file, so a file that is replaced after the check is not read.

use std::io::Read;
use std::path::{Component, Path, PathBuf};

use nurt_contracts::ast::{AstDocument, Import, Statement};
use nurt_contracts::config::Config;
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::fs::{AbsPath, FileKind, FileMeta, Follow, Fs, FsError, FsErrorKind};
use nurt_contracts::kinds::SyntaxVariant;

use crate::frontend::Frontend;

/// Largest size of an imported file in bytes.
const MAX_IMPORT_BYTES: u64 = 1 << 20;

/// Deepest nesting of files that import files.
const MAX_IMPORT_DEPTH: usize = 16;

/// Permission bits of a group and of others that allow writing.
const WRITABLE_BY_OTHERS: u32 = 0o022;

/// Loads the files named by the `import` statements of a program.
pub(crate) struct Importer<'a> {
    /// Front end that parses the imported files.
    pub(crate) frontend: &'a dyn Frontend,
    /// File system the files are read from.
    pub(crate) fs: &'a dyn Fs,
    /// Home directory of the account that runs the engine; its owner is the
    /// account.
    pub(crate) home: &'a Path,
    /// Configuration of the request.
    pub(crate) config: &'a Config,
    /// Notation of the imported files; the configured one when absent.
    pub(crate) variant: Option<SyntaxVariant>,
}

/// State of one expansion: the files being loaded and those already loaded.
#[derive(Default)]
pub(crate) struct Loading {
    stack: Vec<String>,
    done: Vec<String>,
}

impl Importer<'_> {
    /// Replaces every `import` statement at the top of `document` by the
    /// `define` statements of its file. `directory` is the directory that
    /// relative paths are relative to.
    ///
    /// # Errors
    ///
    /// Returns `E_NOT_FOUND` for a file that does not exist, `E_PATH_RELATIVE`
    /// for a relative path without a directory, `E_ARG` for a cycle, a file
    /// that is not trusted, a file that holds another statement and a name that
    /// the file does not define, `E_LIMIT` for a file that is too large or
    /// too deeply nested, and the syntax error of a file that does not parse.
    pub(crate) fn expand(
        &self,
        mut document: AstDocument,
        directory: Option<&str>,
        loading: &mut Loading,
    ) -> Result<AstDocument, Error> {
        let statements = std::mem::take(&mut document.program.statements);
        let mut expanded = Vec::with_capacity(statements.len());
        for statement in statements {
            match statement {
                Statement::Import(import) => {
                    expanded.extend(self.load(&import, directory, loading)?);
                }
                other => expanded.push(other),
            }
        }
        document.program.statements = expanded;
        Ok(document)
    }

    /// Loads the import relative to the directory.
    fn load(
        &self,
        import: &Import,
        directory: Option<&str>,
        loading: &mut Loading,
    ) -> Result<Vec<Statement>, Error> {
        let path = resolve(&import.path, directory)?;
        if loading.stack.contains(&path) {
            let mut chain = loading.stack.clone();
            chain.push(path.clone());
            return Err(Error::new(
                ErrorCode::Arg,
                format!("the imports form a cycle: {}", chain.join(" -> ")),
            ));
        }
        if loading.stack.len() >= MAX_IMPORT_DEPTH {
            return Err(Error::new(
                ErrorCode::Limit,
                format!("imports are nested deeper than {MAX_IMPORT_DEPTH} files"),
            ));
        }
        if loading.done.contains(&path) {
            return Ok(Vec::new());
        }
        let text = self.read(&path)?;
        let parsed = self
            .frontend
            .parse(&text, self.variant, self.config)
            .map_err(|error| error.with_detail("import", serde_json::json!(path)))?;
        loading.stack.push(path.clone());
        let nested = self.expand(parsed, parent(&path), loading);
        loading.stack.pop();
        let document = nested?;
        loading.done.push(path.clone());
        let mut defined = Vec::new();
        let mut functions = Vec::new();
        for statement in document.program.statements {
            match statement {
                Statement::Define(define) => {
                    defined.push(define.name.clone());
                    if import.names.is_empty() || import.names.contains(&define.name) {
                        functions.push(Statement::Define(define));
                    }
                }
                _ => {
                    return Err(Error::new(
                        ErrorCode::Arg,
                        format!(
                            "`{path}` holds a statement other than `define` and `import`; a file that is imported runs nothing"
                        ),
                    ));
                }
            }
        }
        if let Some(missing) = import.names.iter().find(|name| !defined.contains(name)) {
            return Err(Error::new(
                ErrorCode::UnknownName,
                format!("`{path}` defines no function `{missing}`"),
            )
            .with_expected(serde_json::json!(defined)));
        }
        Ok(functions)
    }

    /// Reads the file after the checks of its type and of its owner.
    fn read(&self, path: &str) -> Result<String, Error> {
        let absolute = AbsPath::new(path)
            .map_err(|error| Error::new(ErrorCode::InvalidValue, format!("{path}: {error}")))?;
        let meta = self
            .fs
            .metadata(&absolute, Follow::NoFollow)
            .map_err(|error| fs_error(path, &error))?;
        if meta.kind != FileKind::File {
            return Err(Error::new(
                ErrorCode::Arg,
                format!("`{path}` is not a regular file; an import does not follow a link"),
            ));
        }
        let mut handle = self
            .fs
            .open_read(&absolute)
            .map_err(|error| fs_error(path, &error))?;
        let opened = handle.meta().map_err(|error| fs_error(path, &error))?;
        self.trust(&opened, path)?;
        if opened.size > MAX_IMPORT_BYTES {
            return Err(Error::new(
                ErrorCode::Limit,
                format!("`{path}` is larger than {MAX_IMPORT_BYTES} bytes"),
            ));
        }
        let mut bytes = Vec::new();
        handle
            .read_to_end(&mut bytes)
            .map_err(|error| Error::new(ErrorCode::Io, format!("{path}: {error}")))?;
        String::from_utf8(bytes).map_err(|_| {
            Error::new(
                ErrorCode::InvalidValue,
                format!("`{path}` is not valid UTF-8 text"),
            )
        })
    }

    /// Checks the owner and the permissions of a file on a system that has
    /// them: the file belongs to the account of the engine or to the
    /// administrator, and neither its group nor others can write it.
    fn trust(&self, meta: &FileMeta, path: &str) -> Result<(), Error> {
        let Some(owner) = meta.uid else {
            return Ok(());
        };
        if let Some(account) = self.account()
            && owner != 0
            && owner != account
        {
            return Err(untrusted(path, "belongs to another account"));
        }
        if meta.mode & WRITABLE_BY_OTHERS != 0 {
            return Err(untrusted(path, "can be written by its group or by others"));
        }
        Ok(())
    }

    /// User id of the account that runs the engine: the owner of its home
    /// directory.
    fn account(&self) -> Option<u32> {
        let home = AbsPath::new(self.home.to_str()?).ok()?;
        self.fs.metadata(&home, Follow::Follow).ok()?.uid
    }
}

/// Builds the error of an untrusted import.
fn untrusted(path: &str, reason: &str) -> Error {
    Error::new(
        ErrorCode::Arg,
        format!(
            "`{path}` is not trusted: it {reason}; give it to the account that runs the program and remove the write permission of the group and of others"
        ),
    )
}

/// Converts the file system error into an error.
fn fs_error(path: &str, error: &FsError) -> Error {
    let code = if error.kind == FsErrorKind::NotFound {
        ErrorCode::NotFound
    } else {
        ErrorCode::Io
    };
    Error::new(code, format!("import `{path}`: {error}"))
}

/// The absolute path a written path names: a relative one is relative to
/// `directory`; `.` and `..` components are resolved without reading the
/// file system.
fn resolve(written: &str, directory: Option<&str>) -> Result<String, Error> {
    let candidate = if Path::new(written).is_absolute() {
        PathBuf::from(written)
    } else {
        match directory {
            Some(directory) => Path::new(directory).join(written),
            None => {
                return Err(Error::new(
                    ErrorCode::PathRelative,
                    format!(
                        "the relative import `{written}` needs the call parameter base; write an absolute path or give base"
                    ),
                ));
            }
        }
    };
    let mut normal = PathBuf::new();
    for component in candidate.components() {
        match component {
            Component::ParentDir => {
                normal.pop();
            }
            Component::CurDir => {}
            other => normal.push(other.as_os_str()),
        }
    }
    normal.to_str().map(str::to_owned).ok_or_else(|| {
        Error::new(
            ErrorCode::InvalidValue,
            format!("the path `{written}` is not valid Unicode"),
        )
    })
}

/// Directory of a file path.
fn parent(path: &str) -> Option<&str> {
    Path::new(path).parent().and_then(Path::to_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The path is compared by its components: on Windows it is joined with
    /// `\`.
    fn resolved(written: &str, directory: &str) -> PathBuf {
        PathBuf::from(resolve(written, Some(directory)).unwrap())
    }

    /// Covers the case: a relative path is relative to the directory of the importing file.
    #[test]
    fn a_relative_path_is_relative_to_the_directory_of_the_importing_file() {
        assert_eq!(
            resolved("lib/deploy.nurt", "/srv/app"),
            Path::new("/srv/app/lib/deploy.nurt")
        );
        assert_eq!(
            resolved("../shared/a.nurt", "/srv/app/tasks"),
            Path::new("/srv/app/shared/a.nurt")
        );
    }

    /// Covers the case: an absolute path ignores the directory.
    #[test]
    fn an_absolute_path_ignores_the_directory() {
        assert_eq!(
            resolved("/opt/lib.nurt", "/srv/app"),
            Path::new("/opt/lib.nurt")
        );
    }

    /// Covers the case: a relative path without a directory is refused.
    #[test]
    fn a_relative_path_without_a_directory_is_refused() {
        let error = resolve("lib.nurt", None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::PathRelative);
    }

    /// Covers the case: the directory of a file is its parent.
    #[test]
    fn the_directory_of_a_file_is_its_parent() {
        assert_eq!(parent("/srv/app/lib.nurt"), Some("/srv/app"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
