// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::report::tree_flags
// Responsibility:   Notes of a change whose target is a directory: the kind of the target and the counts below it.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl


/// Note of a change whose target is a directory. The report reads it for the
/// kind of an entry that the log did not describe, as in a preview or in
/// the restoring of an undo.
pub const FLAG_DIRECTORY: &str = "directory";
/// Prefix of the note with the number of files held by a directory.
pub(super) const FILES_INSIDE_PREFIX: &str = "files_inside=";
/// Prefix of the note with the number of directories held by a directory.
pub(super) const DIRECTORIES_INSIDE_PREFIX: &str = "directories_inside=";

/// Notes of a change of a directory with its content: the kind of the
/// target and the number of files (links included) and of directories
/// below it.
#[must_use]
pub fn tree_flags(files: u64, directories: u64) -> Vec<String> {
    vec![
        FLAG_DIRECTORY.to_owned(),
        format!("{FILES_INSIDE_PREFIX}{files}"),
        format!("{DIRECTORIES_INSIDE_PREFIX}{directories}"),
    ]
}

/// Number of files and of directories below a directory, from the notes
/// written by [`tree_flags`]; `None` when the notes carry no counts.
#[must_use]
pub fn tree_counts(flags: &[String]) -> Option<(u64, u64)> {
    let number = |prefix: &str| {
        flags
            .iter()
            .find_map(|flag| flag.strip_prefix(prefix))
            .and_then(|text| text.parse::<u64>().ok())
    };
    Some((
        number(FILES_INSIDE_PREFIX)?,
        number(DIRECTORIES_INSIDE_PREFIX)?,
    ))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
