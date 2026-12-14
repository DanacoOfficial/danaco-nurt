// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::common::path
// Responsibility:   Paths of command arguments and input records.
// Dependencies:     nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Paths of command arguments and input records.
//!
//! A path in a program or a record is absolute or relative to the base
//! directory: the `base` option of the request, otherwise the configuration
//! key `scope.base`. The language has no current directory, so a relative
//! path without a base directory fails with `E_PATH_RELATIVE`.

use std::path::{Component, Path, PathBuf};

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, FileKind, Follow, Fs};
use nurt_contracts::stage::{BoundArgs, ExecCtx};
use nurt_contracts::value::{self, Record, Value};

/// Field of input records that holds the path of a file.
pub const PATH_FIELD: &str = "path";

/// Base directory for relative paths: the `base` option of the request,
/// otherwise `scope.base` of the configuration; `None` when neither is set.
///
/// # Errors
///
/// Fails with `E_CONFIG` when the base directory is not an absolute path.
pub fn base_dir(ctx: &ExecCtx) -> Result<Option<AbsPath>> {
    let (base, source) = match (
        ctx.options().base.as_deref(),
        ctx.config().scope.base.as_deref(),
    ) {
        (Some(base), _) => (base, "base"),
        (None, Some(base)) => (base, "scope.base"),
        (None, None) => return Ok(None),
    };
    let written = PathBuf::from(base);
    let absolute = written
        .is_absolute()
        .then(|| AbsPath::new(written).ok())
        .flatten();
    absolute.map(Some).ok_or_else(|| {
        Error::new(
            ErrorCode::Config,
            format!("`{source}` must be an absolute directory, not `{base}`"),
        )
        .with_found(base)
    })
}

/// Resolves a path written in a program or a record.
///
/// An absolute path is normalised; a relative path is joined to
/// [`base_dir`].
///
/// # Errors
///
/// Fails with `E_PATH_RELATIVE` for a relative path without a base
/// directory, with `E_INVALID_VALUE` for an empty path and for a path that
/// leads above the root directory, and as [`base_dir`].
pub fn resolve(ctx: &ExecCtx, text: &str) -> Result<AbsPath> {
    normalise(text, join_text(ctx, text)?)
}

/// Resolves a path that a changing command acts on.
///
/// As [`resolve`], and moreover refuses a path in which `..` follows a
/// symbolic link: the system continues from the target of the link, the
/// normalisation of the language from the directory that holds the link, so
/// the command could remove, replace or write another entry than the one
/// written. The error carries the path without `..` as its fix. Commands that
/// only read keep the lexical meaning of [`resolve`].
///
/// # Errors
///
/// Fails with `E_INVALID_VALUE` for a `..` after a link, and as [`resolve`].
pub fn resolve_for_change(ctx: &ExecCtx, text: &str) -> Result<AbsPath> {
    let joined = join_text(ctx, text)?;
    let lexical = normalise(text, joined.clone())?;
    if let Some(fs) = ctx.fs() {
        ensure_same_entry(fs, text, &joined, &lexical)?;
    }
    Ok(lexical)
}

/// Fails when a `..` of `joined` follows a symbolic link or a junction.
fn ensure_same_entry(fs: &dyn Fs, text: &str, joined: &Path, lexical: &AbsPath) -> Result<()> {
    let mut walked = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::ParentDir => {
                if is_link(fs, &walked) {
                    return Err(Error::new(
                        ErrorCode::InvalidValue,
                        format!(
                            "`..` in `{text}` follows the link `{}`: the system continues from the target of the link, the language from the directory that holds it; write `{lexical}` or the path through the target",
                            walked.display()
                        ),
                    )
                    .with_found(text)
                    .with_fix(format!("\"{}\"", lexical.to_language_string())));
                }
                walked.pop();
            }
            Component::CurDir => {}
            other => walked.push(other.as_os_str()),
        }
    }
    Ok(())
}

/// Reports whether the path is a link.
fn is_link(fs: &dyn Fs, path: &Path) -> bool {
    AbsPath::new(path)
        .ok()
        .and_then(|abs| fs.metadata(&abs, Follow::NoFollow).ok())
        .is_some_and(|meta| matches!(meta.kind, FileKind::Symlink | FileKind::Junction))
}

/// Absolute path written in `text`, relative paths joined to the base
/// directory, before normalisation.
fn join_text(ctx: &ExecCtx, text: &str) -> Result<PathBuf> {
    if text.is_empty() {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            "a path cannot be empty: give a file or directory",
        ));
    }
    if crate::registry::is_registry_path(text) {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            format!(
                "`{text}` is a registry path, which only `list`, `find`, `read`, `info`, `write`, `remove`, `copy` and `move` take: give a file path here"
            ),
        )
        .with_found(text));
    }
    let written = PathBuf::from(text);
    let joined = if written.is_absolute() {
        written
    } else {
        let Some(base) = base_dir(ctx)? else {
            return Err(Error::new(
                ErrorCode::PathRelative,
                format!(
                    "relative path `{text}` needs a base directory: give an absolute path or set the `base` option"
                ),
            )
            .with_found(text));
        };
        base.as_path().join(written)
    };
    Ok(joined)
}

/// Normalizes the path into an absolute path.
fn normalise(text: &str, joined: PathBuf) -> Result<AbsPath> {
    AbsPath::new(joined).map_err(|_| {
        Error::new(
            ErrorCode::InvalidValue,
            format!("path `{text}` leads above the root directory"),
        )
        .with_found(text)
    })
}

/// Path given for the parameter `name`; `None` when the parameter has no
/// value.
///
/// # Errors
///
/// Fails with `E_TYPE` when the value is neither a path nor a text, and as
/// [`resolve`].
pub fn path_arg(args: &BoundArgs, name: &str, ctx: &ExecCtx) -> Result<Option<AbsPath>> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => path_value(args.command(), name, value, ctx, resolve).map(Some),
    }
}

/// As [`path_arg`], for a path a changing command acts on; see
/// [`resolve_for_change`].
///
/// # Errors
///
/// As [`path_arg`] and [`resolve_for_change`].
pub fn path_arg_for_change(args: &BoundArgs, name: &str, ctx: &ExecCtx) -> Result<Option<AbsPath>> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => path_value(args.command(), name, value, ctx, resolve_for_change).map(Some),
    }
}

/// Paths given for a `list<path>` parameter, in order; a single path is a
/// list of one.
///
/// # Errors
///
/// Fails with `E_TYPE` when an item is neither a path nor a text, and as
/// [`resolve`].
pub fn path_list_arg(args: &BoundArgs, name: &str, ctx: &ExecCtx) -> Result<Vec<AbsPath>> {
    path_list(args, name, ctx, resolve)
}

/// As [`path_list_arg`], for paths a changing command acts on; see
/// [`resolve_for_change`].
///
/// # Errors
///
/// As [`path_list_arg`] and [`resolve_for_change`].
pub fn path_list_arg_for_change(
    args: &BoundArgs,
    name: &str,
    ctx: &ExecCtx,
) -> Result<Vec<AbsPath>> {
    path_list(args, name, ctx, resolve_for_change)
}

/// Returns the list of paths given in the argument.
fn path_list(
    args: &BoundArgs,
    name: &str,
    ctx: &ExecCtx,
    resolver: fn(&ExecCtx, &str) -> Result<AbsPath>,
) -> Result<Vec<AbsPath>> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::List(items)) => items
            .iter()
            .map(|item| path_value(args.command(), name, item, ctx, resolver))
            .collect(),
        Some(value) => {
            path_value(args.command(), name, value, ctx, resolver).map(|path| vec![path])
        }
    }
}

/// Converts the value of the argument into a path.
fn path_value(
    command: &str,
    name: &str,
    value: &Value,
    ctx: &ExecCtx,
    resolver: fn(&ExecCtx, &str) -> Result<AbsPath>,
) -> Result<AbsPath> {
    match value {
        Value::Path(text) | Value::Text(text) => resolver(ctx, text),
        _ => Err(Error::new(
            ErrorCode::Type,
            format!("`{command}` expects a path for `{name}`"),
        )),
    }
}

/// Field of input records that holds the native bytes of a path that is not
/// valid Unicode; see [`PATH_FIELD`].
pub const RAW_PATH_FIELD: &str = "raw_path";

/// Path of the [`RAW_PATH_FIELD`] field of a record, when it is an absolute
/// path and the [`PATH_FIELD`] field, if the record has one, is still its
/// display form: a stage that wrote another `path` named another file.
fn raw_record_path(record: &Record) -> Option<AbsPath> {
    let Some(Value::Bytes(raw)) = record.get(RAW_PATH_FIELD) else {
        return None;
    };
    let path = AbsPath::from_raw_bytes(raw.as_slice()).ok()?;
    match record.get(PATH_FIELD) {
        Some(Value::Path(text) | Value::Text(text)) if *text != path.to_language_string() => None,
        _ => Some(path),
    }
}

/// Path of an input record, from its [`PATH_FIELD`] field, or from its
/// [`RAW_PATH_FIELD`] field when the record has one: the text of a path that is
/// not valid Unicode shows the invalid bytes as U+FFFD and does not lead back
/// to the entry.
///
/// # Errors
///
/// Fails with `E_TYPE` when the record has no such field or the field is
/// not a path, and as [`resolve`].
pub fn record_path(record: &Record, ctx: &ExecCtx) -> Result<AbsPath> {
    let kind = record.kind.as_str();
    if let Some(path) = raw_record_path(record) {
        return Ok(path);
    }
    match record.get(PATH_FIELD) {
        Some(Value::Path(text) | Value::Text(text)) => resolve(ctx, text),
        Some(_) => Err(Error::new(
            ErrorCode::Type,
            format!("the `{PATH_FIELD}` field of a `{kind}` record is not a path"),
        )),
        None => Err(Error::new(
            ErrorCode::Type,
            format!("a `{kind}` record has no `{PATH_FIELD}` field: pass records of files"),
        )),
    }
}

/// Path as the value of a record field, in language form.
#[must_use]
pub fn path_field(path: &AbsPath) -> value::Path {
    value::Path::new(path.to_language_string())
}

#[cfg(test)]
#[path = "tests/path.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
