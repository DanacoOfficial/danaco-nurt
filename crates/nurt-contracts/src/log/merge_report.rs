// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::log::merge_report
// Responsibility:   Report of the three-way merge of an undo: the files merged and the hunks undone and kept.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Side of a hunk of a merged file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HunkSide {
    /// A change of the operation, undone by the merge.
    Operation,
    /// A change made after the operation, kept by the merge.
    Later,
}

/// One changed range of a merged file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HunkInfo {
    /// Lines of the content after the operation (the base of the merge),
    /// first and last, counted from 1; an insertion has a last line one less
    /// than its first.
    pub base_lines: (u32, u32),
    /// Lines of the merged content, first and last, counted from 1; a removal
    /// has a last line one less than its first.
    pub result_lines: (u32, u32),
    /// Lines the hunk puts into the merged content.
    pub added: u32,
    /// Lines of the base the hunk replaces.
    pub removed: u32,
    /// Whether the hunk undoes the operation or keeps a later change.
    pub side: HunkSide,
}

/// A file whose changes of one operation an undo merged into its current
/// content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MergedItem {
    /// Operation whose changes were undone.
    pub op: OpId,
    /// File.
    pub path: TargetPath,
    /// Encoding of the text, such as `utf-8`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    /// Line endings of the current content: `lf`, `crlf` or `mixed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_ending: Option<String>,
    /// Hunks of the operation that were undone.
    pub undone: Vec<HunkInfo>,
    /// Later hunks that were kept.
    pub kept: Vec<HunkInfo>,
    /// Hunks of the operation that were left as they are now because a later
    /// change overlaps them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<HunkInfo>,
    /// Whether the lists were cut to their first entries.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
    /// Hash of the content found before the merge.
    pub hash_before: Option<ContentHash>,
    /// Hash of the merged content.
    pub hash_after: Option<ContentHash>,
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
