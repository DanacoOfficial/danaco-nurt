// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::commands::merge_records
// Responsibility:   Records of the files that an undo merged into their current content.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Records of the files that an undo merged into their current content.

use nurt_contracts::log::{HunkInfo, HunkSide, MergedItem};
use nurt_contracts::value::{Fields, Value};

use super::records::{count, number, target_text};

/// The merged files as a list value of the `after` record.
pub(super) fn merged_list(items: &[MergedItem]) -> Value {
    Value::List(items.iter().map(merged).collect())
}

/// Counts of the merge for the summary of the `effect` record.
pub(super) fn merge_counts(items: &[MergedItem]) -> [(&'static str, u64); 4] {
    let hunks = |side: fn(&MergedItem) -> usize| count(items.iter().map(side).sum());
    [
        ("merged_files", count(items.len())),
        ("undone_hunks", hunks(|item| item.undone.len())),
        ("kept_hunks", hunks(|item| item.kept.len())),
        ("skipped_hunks", hunks(|item| item.skipped.len())),
    ]
}

/// One merged file as a value.
fn merged(item: &MergedItem) -> Value {
    let mut fields = Fields::new();
    fields.insert("op".to_owned(), number(item.op.0));
    fields.insert("path".to_owned(), Value::Path(target_text(&item.path)));
    if let Some(encoding) = &item.encoding {
        fields.insert("encoding".to_owned(), Value::Text(encoding.clone()));
    }
    if let Some(line_ending) = &item.line_ending {
        fields.insert("line_ending".to_owned(), Value::Enum(line_ending.clone()));
    }
    fields.insert("undone".to_owned(), hunk_list(&item.undone));
    fields.insert("kept".to_owned(), hunk_list(&item.kept));
    if !item.skipped.is_empty() {
        fields.insert("skipped".to_owned(), hunk_list(&item.skipped));
    }
    if item.truncated {
        fields.insert("truncated".to_owned(), Value::Bool(true));
    }
    Value::Map(fields)
}

/// Hunks as a list value.
fn hunk_list(hunks: &[HunkInfo]) -> Value {
    Value::List(hunks.iter().map(hunk).collect())
}

/// One hunk as a value: the lines of the base and of the result, shown as
/// `4` or `4-6` and empty for an insertion or a removal.
fn hunk(info: &HunkInfo) -> Value {
    let mut fields = Fields::new();
    fields.insert("base_lines".to_owned(), Value::Text(lines(info.base_lines)));
    fields.insert(
        "result_lines".to_owned(),
        Value::Text(lines(info.result_lines)),
    );
    fields.insert("added".to_owned(), number(u64::from(info.added)));
    fields.insert("removed".to_owned(), number(u64::from(info.removed)));
    let side = match info.side {
        HunkSide::Operation => "operation",
        HunkSide::Later => "later",
    };
    fields.insert("side".to_owned(), Value::Enum(side.to_owned()));
    Value::Map(fields)
}

/// A range of lines counted from 1 as text; empty when it holds no line.
fn lines((first, last): (u32, u32)) -> String {
    match first.cmp(&last) {
        std::cmp::Ordering::Greater => String::new(),
        std::cmp::Ordering::Equal => first.to_string(),
        std::cmp::Ordering::Less => format!("{first}-{last}"),
    }
}

#[cfg(test)]
mod tests {
    use nurt_contracts::fs::AbsPath;
    use nurt_contracts::log::{OpId, TargetPath};

    use super::*;

    /// Builds a merged file with one undone and one kept hunk.
    fn item() -> MergedItem {
        MergedItem {
            op: OpId(7),
            path: TargetPath::Fs(AbsPath::for_test("/w/a.txt")),
            encoding: Some("utf-8".to_owned()),
            line_ending: Some("lf".to_owned()),
            undone: vec![HunkInfo {
                base_lines: (2, 2),
                result_lines: (2, 3),
                added: 2,
                removed: 1,
                side: HunkSide::Operation,
            }],
            kept: vec![HunkInfo {
                base_lines: (6, 5),
                result_lines: (7, 7),
                added: 1,
                removed: 0,
                side: HunkSide::Later,
            }],
            skipped: Vec::new(),
            truncated: false,
            hash_before: None,
            hash_after: None,
        }
    }

    /// Checks that a merged file lists its hunks with the lines as text.
    #[test]
    fn merged_file_lists_its_hunks() {
        let Value::List(list) = merged_list(&[item()]) else {
            panic!("not a list");
        };
        let Some(Value::Map(fields)) = list.first() else {
            panic!("not a map");
        };
        assert_eq!(fields.get("op"), Some(&Value::Int(7)));
        let Some(Value::List(undone)) = fields.get("undone") else {
            panic!("no undone hunks");
        };
        let Some(Value::Map(first)) = undone.first() else {
            panic!("no hunk");
        };
        assert_eq!(first.get("base_lines"), Some(&Value::Text("2".to_owned())));
        assert_eq!(
            first.get("result_lines"),
            Some(&Value::Text("2-3".to_owned()))
        );
        let Some(Value::List(kept)) = fields.get("kept") else {
            panic!("no kept hunks");
        };
        let Some(Value::Map(later)) = kept.first() else {
            panic!("no hunk");
        };
        assert_eq!(later.get("base_lines"), Some(&Value::Text(String::new())));
        assert_eq!(later.get("side"), Some(&Value::Enum("later".to_owned())));
        assert!(!fields.contains_key("skipped"));
    }

    /// Checks that the summary counts the merged files and their hunks.
    #[test]
    fn counts_sum_the_hunks_of_every_file() {
        let counts = merge_counts(&[item(), item()]);
        assert_eq!(
            counts,
            [
                ("merged_files", 2),
                ("undone_hunks", 2),
                ("kept_hunks", 2),
                ("skipped_hunks", 0)
            ]
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
