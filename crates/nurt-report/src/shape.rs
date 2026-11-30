// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::shape
// Responsibility:   Reduction of a report to the level of detail that a call asked for.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.5, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reduction of a report to the level of detail that a call asked for.

use nurt_contracts::envelope::{DiffMode, OutputFormat, Verbosity};
use nurt_contracts::report::{Notable, NotableEntry, RecordsPage, Report, Severity};
use nurt_contracts::value::{Fields, Record, RecordKind, Value};

use crate::fold::{FoldedDirectory, fold_changes};
use crate::options::RenderOptions;

/// Name of the record field that marks a record with shortened text fields.
const TRUNCATED_FIELD: &str = "truncated";

/// Amounts that [`shape`] left out of a report.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Omitted {
    /// Changes left out of [`Report::changes`].
    pub changes: usize,
    /// Hunks left out of [`Report::diff`].
    pub hunks: usize,
    /// Records left out of the rows of [`Report::records`].
    pub rows: usize,
}

/// A report reduced by [`shape`] with the amounts that were left out.
#[derive(Debug, Clone, PartialEq)]
pub struct Shaped {
    /// The reduced report; it satisfies [`Report::validate`] whenever the
    /// original does.
    pub report: Report,
    /// Amounts left out of the report.
    pub omitted: Omitted,
    /// Directories whose changes the text of a run reports in one line each;
    /// their changes are not in [`Report::changes`] of the reduced report.
    pub folded: Vec<FoldedDirectory>,
}

/// Reduces a report to the level of detail that the options ask for.
///
/// The verbosity, the limits and the field selection come from the options.
///
/// Verbosity `quiet` removes the changes, the differences, the bulk summary
/// and the timing, the notes of the severity `info` and, for a run, the note
/// `exit_nonzero`, which the one line of the run states already. It writes an
/// identical note once and keeps at most [`QUIET_NOTABLE_ROWS`] notes of one
/// code and severity; the others become one note `+N`. Verbosity `normal` keeps the changes up to `limit`, the
/// differences up to `diff_max_hunks` hunks and `diff_max_lines` lines, and
/// removes the timing. Verbosity `detailed` keeps the changes up to `limit`,
/// all differences and the timing.
///
/// The diff modes `none` and `stat` remove the differences. The numbers of
/// added and removed lines stay in the changes. Text fields of the rows of a
/// reading program longer than `max_chars` are shortened and the record gets
/// `truncated: true`; the effect report, the `exec`, `job`, `test`, `analysis`
/// and `git` records and the error are never shortened. The option `fields`
/// keeps only the named fields of the rows of a reading program.
///
/// # Examples
///
/// ```
/// use nurt_contracts::envelope::Verbosity;
/// use nurt_contracts::record::{Change, ChangeAction};
/// use nurt_contracts::report::{Report, ReportStatus};
/// use nurt_report::{RenderOptions, shape};
///
/// let mut report = Report::new(ReportStatus::Ok, "remove");
/// report.changes.push(Change::new("/srv/app/a.tmp", ChangeAction::Delete));
///
/// let mut options = RenderOptions::default();
/// options.verbosity = Verbosity::Quiet;
/// let shaped = shape(&report, &options);
/// assert!(shaped.report.changes.is_empty());
/// assert_eq!(shaped.omitted.changes, 1);
/// ```
#[must_use]
pub fn shape(report: &Report, options: &RenderOptions) -> Shaped {
    let mut report = report.clone();
    let mut omitted = Omitted::default();
    let mut folded = Vec::new();
    report.verdict = Some(crate::headline::verdict_of(&report));
    shorten_texts(&mut report, options.max_chars);
    select_fields(&mut report, options.fields.as_deref());
    limit_rows(&mut report, options.limit, &mut omitted);
    match options.verbosity {
        Verbosity::Quiet => {
            omitted.changes = report.changes.len();
            omitted.hunks = report.diff.len();
            report.changes.clear();
            report.diff.clear();
            report.bulk = None;
            report.timing = None;
            let has_exec = report.exec.is_some();
            report.notable.retain(|entry| {
                entry.severity != Severity::Info
                    && !(has_exec && entry.code == Notable::ExitNonzero)
            });
            collapse_notable(&mut report.notable);
        }
        Verbosity::Detailed => limit_changes(&mut report, options.limit, &mut omitted),
        _ => {
            if options.format == OutputFormat::Text && report.exec.is_some() {
                let base = report.exec.as_ref().and_then(|exec| exec.get("cwd"));
                let base = base.and_then(Value::as_str);
                let (kept, groups) = fold_changes(&report.changes, base);
                report.changes = kept;
                folded = groups;
            }
            limit_changes(&mut report, options.limit, &mut omitted);
            limit_diff(&mut report, options, &mut omitted);
            report.timing = None;
        }
    }
    if options.diff != DiffMode::Unified {
        omitted.hunks += report.diff.len();
        report.diff.clear();
    }
    if report
        .targets
        .is_some_and(|targets| targets.listed.is_some())
    {
        let listed = u64::try_from(report.changes.len()).unwrap_or(u64::MAX);
        if let Some(targets) = report.targets.as_mut() {
            targets.listed = Some(listed);
        }
    }
    Shaped {
        report,
        omitted,
        folded,
    }
}

/// Largest number of notes of one code and severity that verbosity `quiet`
/// keeps; the others are counted in one note.
pub(crate) const QUIET_NOTABLE_ROWS: usize = 3;

/// Writes an identical note once and folds the notes of one code and severity
/// beyond [`QUIET_NOTABLE_ROWS`] into one note whose detail is `+N`, placed
/// after the last note kept.
fn collapse_notable(notable: &mut Vec<NotableEntry>) {
    let mut distinct: Vec<NotableEntry> = Vec::with_capacity(notable.len());
    for entry in notable.drain(..) {
        if !distinct.contains(&entry) {
            distinct.push(entry);
        }
    }
    let mut kept: Vec<(Notable, Severity, usize, usize)> = Vec::new();
    let mut folded: Vec<NotableEntry> = Vec::with_capacity(distinct.len());
    for entry in distinct {
        let slot = kept
            .iter()
            .position(|(code, severity, ..)| *code == entry.code && *severity == entry.severity);
        let Some(slot) = slot else {
            kept.push((entry.code, entry.severity, 1, 0));
            folded.push(entry);
            continue;
        };
        if kept[slot].2 < QUIET_NOTABLE_ROWS {
            kept[slot].2 += 1;
            folded.push(entry);
        } else {
            kept[slot].3 += 1;
        }
    }
    for (code, severity, rows, extra) in kept {
        if extra == 0 {
            continue;
        }
        let mut more = NotableEntry::new(code);
        more.severity = severity;
        more.detail = Some(format!("+{extra}"));
        let last = folded
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.code == code && entry.severity == severity)
            .map(|(index, _)| index)
            .nth(rows - 1)
            .unwrap_or(folded.len() - 1);
        folded.insert(last + 1, more);
    }
    *notable = folded;
}

fn limit_changes(report: &mut Report, limit: usize, omitted: &mut Omitted) {
    if report.changes.len() > limit {
        omitted.changes = report.changes.len() - limit;
        report.changes.truncate(limit);
    }
}

fn limit_diff(report: &mut Report, options: &RenderOptions, omitted: &mut Omitted) {
    let mut kept = 0;
    let mut lines = 0;
    for hunk in &report.diff {
        if kept >= options.diff_max_hunks || lines + hunk.lines.len() > options.diff_max_lines {
            break;
        }
        kept += 1;
        lines += hunk.lines.len();
    }
    omitted.hunks = report.diff.len() - kept;
    report.diff.truncate(kept);
}

fn limit_rows(report: &mut Report, limit: usize, omitted: &mut Omitted) {
    if let Some(page) = report.records.as_mut()
        && page.rows.len() > limit
    {
        omitted.rows = page.rows.len() - limit;
        if page
            .header
            .as_ref()
            .is_some_and(|header| header.kind == RecordKind::TestRun)
        {
            keep_failures_first(&mut page.rows, limit);
        } else {
            page.rows.truncate(limit);
        }
    }
}

/// Keeps `limit` rows of a test run, the tests that failed before the others,
/// in their order.
fn keep_failures_first(rows: &mut Vec<Record>, limit: usize) {
    use crate::headline::is_failure;
    let failures = rows.iter().filter(|row| is_failure(row)).count();
    let mut spare = limit.saturating_sub(failures);
    let mut kept = 0;
    let mut room = limit;
    rows.retain(|row| {
        let keep = if is_failure(row) {
            room > 0
        } else if spare > 0 {
            spare -= 1;
            true
        } else {
            false
        };
        if keep {
            kept += 1;
            room = limit.saturating_sub(kept);
        }
        keep
    });
}

fn select_fields(report: &mut Report, names: Option<&[String]>) {
    let (Some(names), Some(page)) = (names, report.records.as_mut()) else {
        return;
    };
    for row in &mut page.rows {
        let mut kept = Fields::new();
        for name in names {
            if let Some(value) = row.fields.swap_remove(name) {
                kept.insert(name.clone(), value);
            }
        }
        row.fields = kept;
    }
}

fn shorten_texts(report: &mut Report, max_chars: usize) {
    if max_chars == 0 {
        return;
    }
    // The effect report, the diagnostic records (exec, job, test, analysis, git)
    // and the error are never shortened: a model needs them whole. Only the rows
    // of a reading program are bulk data and may be shortened, with the truncated
    // marker and the page continuation.
    if let Some(RecordsPage { header, rows, .. }) = report.records.as_mut() {
        for record in header.iter_mut().chain(rows.iter_mut()) {
            shorten_record(record, max_chars);
        }
    }
}

/// Shortens the texts of a record; returns whether any text was shortened.
fn shorten_record(record: &mut Record, max_chars: usize) -> bool {
    let mut shortened = false;
    for value in record.fields.values_mut() {
        shortened |= shorten_value(value, max_chars);
    }
    if shortened {
        record.set(TRUNCATED_FIELD, Value::Bool(true));
    }
    shortened
}

fn shorten_value(value: &mut Value, max_chars: usize) -> bool {
    match value {
        Value::Text(text) => match text.char_indices().nth(max_chars) {
            Some((end, _)) => {
                text.truncate(end);
                true
            }
            None => false,
        },
        Value::List(items) => items
            .iter_mut()
            .fold(false, |acc, item| shorten_value(item, max_chars) | acc),
        Value::Map(fields) => fields
            .values_mut()
            .fold(false, |acc, item| shorten_value(item, max_chars) | acc),
        Value::Record(record) => shorten_record(record, max_chars),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use nurt_contracts::record::{Change, ChangeAction, Hunk};
    use nurt_contracts::report::{ReportStatus, Targets, Timing};
    use nurt_contracts::value::RecordKind;

    use super::*;

    fn report_with_changes(count: usize) -> Report {
        let mut report = Report::new(ReportStatus::Ok, "replace");
        report.targets = Some(Targets {
            count: count as u64,
            listed: Some(count as u64),
            ..Targets::default()
        });
        for index in 0..count {
            report.changes.push(Change::new(
                format!("/srv/app/f{index}.txt").as_str(),
                ChangeAction::Modify,
            ));
        }
        report.timing = Some(Timing {
            parse_ms: Some(1),
            ..Timing::default()
        });
        report
    }

    fn hunk(lines: usize) -> Hunk {
        Hunk {
            path: "/srv/app/a.go".into(),
            lines: vec!["+x".to_owned(); lines],
            ..Hunk::default()
        }
    }

    fn options(verbosity: Verbosity) -> RenderOptions {
        RenderOptions {
            verbosity,
            ..RenderOptions::default()
        }
    }

    #[test]
    fn quiet_removes_changes_diff_bulk_and_timing() {
        let mut report = report_with_changes(3);
        report.diff.push(hunk(2));
        let shaped = shape(&report, &options(Verbosity::Quiet));
        assert!(shaped.report.changes.is_empty());
        assert!(shaped.report.diff.is_empty());
        assert!(shaped.report.timing.is_none());
        assert_eq!(shaped.omitted.changes, 3);
        assert_eq!(shaped.omitted.hunks, 1);
        assert_eq!(shaped.report.targets.and_then(|t| t.listed), Some(0));
        assert!(shaped.report.validate().is_ok());
    }

    #[test]
    fn normal_limits_changes_and_drops_timing() {
        let report = report_with_changes(5);
        let mut options = options(Verbosity::Normal);
        options.limit = 2;
        let shaped = shape(&report, &options);
        assert_eq!(shaped.report.changes.len(), 2);
        assert_eq!(shaped.omitted.changes, 3);
        assert!(shaped.report.timing.is_none());
        assert_eq!(shaped.report.targets.and_then(|t| t.listed), Some(2));
        assert!(shaped.report.validate().is_ok());
    }

    #[test]
    fn detailed_keeps_timing_and_all_hunks() {
        let mut report = report_with_changes(1);
        report.diff = vec![hunk(1); 30];
        let shaped = shape(&report, &options(Verbosity::Detailed));
        assert!(shaped.report.timing.is_some());
        assert_eq!(shaped.report.diff.len(), 30);
        assert_eq!(shaped.omitted.hunks, 0);
    }

    #[test]
    fn normal_limits_hunks_by_count() {
        let mut report = report_with_changes(1);
        report.diff = vec![hunk(1); 30];
        let shaped = shape(&report, &options(Verbosity::Normal));
        assert_eq!(shaped.report.diff.len(), 20);
        assert_eq!(shaped.omitted.hunks, 10);
    }

    #[test]
    fn normal_limits_hunks_by_lines() {
        let mut report = report_with_changes(1);
        report.diff = vec![hunk(60), hunk(60), hunk(60), hunk(60)];
        let shaped = shape(&report, &options(Verbosity::Normal));
        assert_eq!(shaped.report.diff.len(), 3);
        assert_eq!(shaped.omitted.hunks, 1);
    }

    #[test]
    fn diff_modes_other_than_unified_remove_differences() {
        let mut report = report_with_changes(1);
        report.diff = vec![hunk(1)];
        for mode in [DiffMode::None, DiffMode::Stat] {
            let options = RenderOptions {
                diff: mode,
                ..RenderOptions::default()
            };
            assert!(shape(&report, &options).report.diff.is_empty());
        }
    }

    fn entry(path: &str, name: &str, note: &str) -> Record {
        Record::new(RecordKind::Entry)
            .with("path", Value::Path(path.to_owned()))
            .with("name", Value::Text(name.to_owned()))
            .with("note", Value::Text(note.to_owned()))
    }

    fn read_report(rows: Vec<Record>) -> Report {
        let mut report = Report::new(ReportStatus::Ok, "find");
        report.records = Some(RecordsPage {
            record_type: RecordKind::Entry,
            matched: Some(rows.len() as u64),
            header: None,
            rows,
        });
        report
    }

    #[test]
    fn limits_rows_of_a_read() {
        let report = read_report(vec![
            entry("/a", "a", ""),
            entry("/b", "b", ""),
            entry("/c", "c", ""),
        ]);
        let options = RenderOptions {
            limit: 2,
            ..RenderOptions::default()
        };
        let shaped = shape(&report, &options);
        assert_eq!(shaped.report.records.map(|page| page.rows.len()), Some(2));
        assert_eq!(shaped.omitted.rows, 1);
    }

    #[test]
    fn keeps_only_selected_fields_in_the_given_order() {
        let report = read_report(vec![entry("/a", "a", "x")]);
        let options = RenderOptions {
            fields: Some(vec![
                "name".to_owned(),
                "path".to_owned(),
                "missing".to_owned(),
            ]),
            ..RenderOptions::default()
        };
        let shaped = shape(&report, &options);
        let row = &shaped.report.records.unwrap().rows[0];
        assert_eq!(row.field_names().collect::<Vec<_>>(), ["name", "path"]);
    }

    #[test]
    fn shortens_long_texts_and_marks_the_record() {
        let report = read_report(vec![entry("/a", "a", "0123456789"), entry("/b", "b", "01")]);
        let options = RenderOptions {
            max_chars: 4,
            ..RenderOptions::default()
        };
        let rows = shape(&report, &options).report.records.unwrap().rows;
        assert_eq!(rows[0].get("note"), Some(&Value::Text("0123".to_owned())));
        assert_eq!(rows[0].get("truncated"), Some(&Value::Bool(true)));
        assert_eq!(rows[1].get("note"), Some(&Value::Text("01".to_owned())));
        assert_eq!(rows[1].get("truncated"), None);
    }

    #[test]
    fn shortens_by_characters_not_bytes() {
        let report = read_report(vec![entry("/a", "a\u{e9}b\u{e9}", "")]);
        let options = RenderOptions {
            max_chars: 3,
            ..RenderOptions::default()
        };
        let rows = shape(&report, &options).report.records.unwrap().rows;
        assert_eq!(
            rows[0].get("name"),
            Some(&Value::Text("a\u{e9}b".to_owned()))
        );
    }

    #[test]
    fn shortens_texts_nested_in_lists_maps_and_records_of_a_read() {
        let mut inner = Record::new(RecordKind::Entry);
        inner.set("note", Value::Text("abcdef".to_owned()));
        let mut map = Fields::new();
        map.insert("k".to_owned(), Value::Text("abcdef".to_owned()));
        let mut row = Record::new(RecordKind::Entry);
        row.set("list", Value::List(vec![Value::Text("abcdef".to_owned())]));
        row.set("map", Value::Map(map));
        row.set("inner", Value::Record(inner));
        let report = read_report(vec![row]);
        let options = RenderOptions {
            max_chars: 2,
            ..RenderOptions::default()
        };
        let page = shape(&report, &options).report.records.unwrap();
        let row = &page.rows[0];
        assert_eq!(
            row.get("list"),
            Some(&Value::List(vec![Value::Text("ab".to_owned())]))
        );
        assert_eq!(row.get("truncated"), Some(&Value::Bool(true)));
        let Some(Value::Record(inner)) = row.get("inner") else {
            panic!("inner record missing");
        };
        assert_eq!(inner.get("truncated"), Some(&Value::Bool(true)));
    }

    #[test]
    fn marks_the_holder_of_a_nested_record_that_was_already_marked() {
        let mut inner = Record::new(RecordKind::Entry);
        inner.set("note", Value::Text("abcdef".to_owned()));
        inner.set("truncated", Value::Bool(true));
        let mut row = Record::new(RecordKind::Entry);
        row.set("inner", Value::Record(inner));
        let report = read_report(vec![row]);
        let options = RenderOptions {
            max_chars: 2,
            ..RenderOptions::default()
        };
        let page = shape(&report, &options).report.records.unwrap();
        assert_eq!(page.rows[0].get("truncated"), Some(&Value::Bool(true)));
    }

    #[test]
    fn keeps_the_diagnostic_records_unshortened() {
        let long = "0123456789abcdef".to_owned();
        let mut report = Report::new(ReportStatus::Ok, "run");
        report.exec = Some(Record::new(RecordKind::Exec).with("stdout", Value::Text(long.clone())));
        let options = RenderOptions {
            max_chars: 4,
            ..RenderOptions::default()
        };
        let exec = shape(&report, &options).report.exec.unwrap();
        assert_eq!(exec.get("stdout"), Some(&Value::Text(long)));
        assert_eq!(exec.get("truncated"), None);
    }

    #[test]
    fn keeps_texts_that_fit_and_unlimited_texts_unchanged() {
        let report = read_report(vec![entry("/a", "abcd", "xy")]);
        for max_chars in [0, 4] {
            let options = RenderOptions {
                max_chars,
                ..RenderOptions::default()
            };
            let rows = shape(&report, &options).report.records.unwrap().rows;
            assert_eq!(rows[0].get("name"), Some(&Value::Text("abcd".to_owned())));
            assert_eq!(rows[0].get("truncated"), None);
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
