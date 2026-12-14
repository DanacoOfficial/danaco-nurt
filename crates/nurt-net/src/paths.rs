// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-net::paths
// Responsibility:   Paths of the arguments of the network commands.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-06
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Paths of the arguments of the network commands.
//!
//! A path is resolved as the file commands resolve it: an absolute path as it
//! is written, any other path below the base directory, which is the `base`
//! option of the request, otherwise the configuration key `scope.base`. On
//! Windows a path that starts at the root without a drive, such as
//! `/home/user/a.txt`, is not absolute either and takes the drive of the base
//! directory. The static check does not resolve a path, because the base
//! directory of the request is known only when the program runs.

use std::path::{Path, PathBuf};

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::AbsPath;
use nurt_contracts::stage::ExecCtx;

/// Resolves the path written in an argument.
///
/// # Errors
///
/// Fails with `E_PATH_RELATIVE` for a path that is not absolute when no base
/// directory is set, with `E_CONFIG` when the base directory is not absolute,
/// and with `E_IO` when the path leads above the root.
pub(crate) fn resolve(text: &str, ctx: &ExecCtx) -> Result<AbsPath> {
    let written = Path::new(text);
    if written.is_absolute() {
        return Ok(AbsPath::new(written)?);
    }
    let Some(base) = base_dir(ctx)? else {
        return Err(Error::new(
            ErrorCode::PathRelative,
            format!(
                "relative path `{text}` needs a base directory: give an absolute path or set the `base` option"
            ),
        )
        .with_found(text));
    };
    Ok(AbsPath::new(base.as_path().join(written))?)
}

/// Base directory for relative paths: the `base` option of the request,
/// otherwise `scope.base` of the configuration; `None` when neither is set.
fn base_dir(ctx: &ExecCtx) -> Result<Option<AbsPath>> {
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

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
