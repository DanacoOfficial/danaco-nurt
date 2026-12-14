// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::diff_stat
// Responsibility:   The `change` record of one file for `diff stat: true`.
// Dependencies:     nurt_contracts, nurt_text
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `change` record of one file for `diff stat: true`: the path, the
//! action, the previous path of a rename and the numbers of added and removed
//! lines, as `git.diff stat: true` gives them.

use nurt_contracts::fs::AbsPath;
use nurt_contracts::record::{Change, ChangeAction, HunkStatus};
use nurt_contracts::value::Record;
use nurt_text::diff::{Hunk, LineKind};

use crate::common::path::path_field;

/// Flag of a file that is compared by its hash.
const BINARY_FLAG: &str = "binary";

/// The record of the file: `hunks` are the hunks that are left, `old_path` is
/// the previous path of a file that was renamed and `binary` tells a file that is
/// compared by its hash.
pub(super) fn stat_record(
    path: &AbsPath,
    old_path: Option<&AbsPath>,
    status: HunkStatus,
    hunks: &[Hunk],
    binary: bool,
) -> Record {
    let count = |kind: LineKind| {
        let lines = hunks
            .iter()
            .flat_map(|hunk| &hunk.lines)
            .filter(|line| line.kind == kind)
            .count();
        u64::try_from(lines).unwrap_or(u64::MAX)
    };
    let action = match status {
        HunkStatus::Added => ChangeAction::Create,
        HunkStatus::Deleted => ChangeAction::Delete,
        HunkStatus::Renamed => ChangeAction::Rename,
        _ => ChangeAction::Modify,
    };
    Record::from(Change {
        path: path_field(path),
        action,
        from: old_path
            .filter(|_| action == ChangeAction::Rename)
            .map(path_field),
        added: Some(count(LineKind::Added)),
        removed: Some(count(LineKind::Removed)),
        flags: binary.then(|| vec![BINARY_FLAG.to_owned()]),
        ..Change::default()
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
