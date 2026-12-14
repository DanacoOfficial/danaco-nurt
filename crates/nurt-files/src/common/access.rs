// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::common::access
// Responsibility:   Check in the plan step that the directories of the changed entries can be written.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Check in the plan step that the directories of the changed entries can be
//! written, so that a preview does not promise a change the apply step
//! refuses.

use std::collections::BTreeMap;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, Fs};
use serde_json::Value as Json;

/// Checks that the directory of every path in `paths` can be written.
///
/// A path whose directory cannot be inspected, for example because it does
/// not exist yet and the plan creates it, is not reported.
///
/// # Errors
///
/// Fails with `E_PERMISSION` and the problem `parent_not_writable`, listing
/// every directory that cannot be written; a directory on a read-only volume
/// says so.
pub fn ensure_parents_writable<'a>(
    fs: &dyn Fs,
    paths: impl IntoIterator<Item = &'a AbsPath>,
) -> Result<()> {
    let mut known: BTreeMap<AbsPath, bool> = BTreeMap::new();
    let mut blocked: Vec<String> = Vec::new();
    for path in paths {
        let Some(dir) = path.parent() else {
            continue;
        };
        let writable = *known
            .entry(dir.clone())
            .or_insert_with(|| fs.can_write_dir(&dir).unwrap_or(true));
        if !writable {
            blocked.push(if fs.volume(&dir).is_ok_and(|volume| volume.read_only) {
                format!(
                    "the directory `{dir}` of `{path}` is on a read-only volume, so nothing can be changed there"
                )
            } else {
                format!("the directory `{dir}` of `{path}` is not writable")
            });
        }
    }
    match blocked.as_slice() {
        [] => Ok(()),
        [only] => Err(Error::new(ErrorCode::Permission, only.clone())
            .with_problem("parent_not_writable")
            .with_detail("problems", Json::from(blocked.clone()))),
        many => Err(Error::new(
            ErrorCode::Permission,
            format!(
                "{} problems found before the change and nothing was changed: {}",
                many.len(),
                many.join("; ")
            ),
        )
        .with_problem("parent_not_writable")
        .with_detail("problems", Json::from(blocked.clone()))),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
