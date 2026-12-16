// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::assemble::builder
// Responsibility:   Builder of `nurt-report/1` reports.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Builder of `nurt-report/1` reports.

use nurt_contracts::error::Error;
use nurt_contracts::kinds::EffectKind;
use nurt_contracts::record::Operation;
use nurt_contracts::report::{
    Change, Correction, Hunk, IrreversibleEntry, Notable, NotableEntry, RecordsPage, Report,
    ReportPart, ReportStatus, ReportViolation, Summary, Targets, Timing,
};
use nurt_contracts::value::{Record, RecordKind};

/// The largest number of parts of a control construct a report lists.
const MAX_PARTS: usize = 200;

use super::bulk::summarize_bulk;
use super::context::ReportContext;
use super::input::{ScopeDirectory, TargetChange};
use super::summary::{count_targets, summarize_changes};
use crate::rules::{collect_irreversible, derive_notable, merge_notable};

/// Whether the program changes targets or only reads them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Read,
    Change,
}

/// Builder of the report of one program.
///
/// A builder for a changing program ([`ReportBuilder::changing`]) derives
/// from the changes:
///
/// * `targets`, unless set with [`ReportBuilder::targets`];
/// * `summary`, the totals of every change;
/// * `bulk`, when the number of targets reaches `report.mass_threshold`;
/// * the notable effects computed from changes, merged with the entries
///   emitted by commands, and `nothing_matched` when a program that
///   finished or was previewed had no targets, unless it runs a program
///   ([`ReportBuilder::effect`] with a process effect, or an `exec` or `job`
///   record) or its command has no list of targets
///   ([`ReportBuilder::lists_targets`]);
/// * `irreversible`, from the changes and the entries of commands and the
///   log;
/// * `diff`, from the hunks carried by the listed changes.
///
/// The operation number is kept only for a committed operation with at least
/// one target: it is dropped for previews, reading programs and changing
/// programs without targets. The report carries nothing about undo.
///
/// A builder for a reading program ([`ReportBuilder::reading`]) carries the
/// records, the targets as given and the entries emitted by commands.
#[derive(Debug, Clone)]
pub struct ReportBuilder<'c> {
    ctx: &'c ReportContext,
    mode: Mode,
    report: Report,
    op: Option<u64>,
    targets: Option<Targets>,
    changes: Vec<TargetChange>,
    scope_directories: Vec<ScopeDirectory>,
    notes: Vec<NotableEntry>,
    irreversible: Vec<IrreversibleEntry>,
    list_limit: Option<usize>,
    effect: Option<EffectKind>,
    lists_targets: bool,
    stated_targets: u64,
    lsp_edits: Option<u64>,
    syntax_edits: Option<u64>,
}

impl<'c> ReportBuilder<'c> {
    /// A builder for a program with a changing stage; `kind` is the name of
    /// the changing command, for example `replace` or `remove`.
    #[must_use]
    pub fn changing(ctx: &'c ReportContext, kind: impl Into<String>, status: ReportStatus) -> Self {
        Self::with_mode(ctx, Mode::Change, kind.into(), status)
    }

    /// A builder for a reading program; `kind` is the name of its source
    /// command, for example `find`.
    #[must_use]
    pub fn reading(ctx: &'c ReportContext, kind: impl Into<String>, status: ReportStatus) -> Self {
        Self::with_mode(ctx, Mode::Read, kind.into(), status)
    }

    /// Creates the builder for the mode, kind and status of the report.
    fn with_mode(ctx: &'c ReportContext, mode: Mode, kind: String, status: ReportStatus) -> Self {
        Self {
            ctx,
            mode,
            report: Report::new(status, kind),
            op: None,
            targets: None,
            changes: Vec::new(),
            scope_directories: Vec::new(),
            notes: Vec::new(),
            irreversible: Vec::new(),
            list_limit: None,
            effect: None,
            lists_targets: true,
            stated_targets: 0,
            lsp_edits: None,
            syntax_edits: None,
        }
    }

    /// Sets the kind of effect of the changing command. A command that runs a
    /// program has no targets to match, so the report does not say
    /// `nothing_matched` for it. Commands with an external effect that act on
    /// input records, such as `start`, still report it.
    #[must_use]
    pub fn effect(mut self, effect: EffectKind) -> Self {
        self.effect = Some(effect);
        self
    }

    /// States whether the effect of the command has a list of targets. The
    /// report says `nothing_matched` only for a command that selects targets
    /// (paths or records) and selected none; with `false`, the effect of the
    /// command is not a selection, as that of `suspend` or `trash.purge`
    /// is not, and the report does not say it. A builder lists targets until
    /// told otherwise.
    #[must_use]
    pub fn lists_targets(mut self, lists: bool) -> Self {
        self.lists_targets = lists;
        self
    }

    /// Adds the number of targets that the `effect` record of a command
    /// states when the command lists no changes, as `trash.pin` does for the
    /// entries it pinned. The report counts them as targets, so that the first
    /// line does not say `nothing matched` about a call that did something;
    /// the counts of several operations add up. Changes that are listed count
    /// by themselves, and the number is not used then.
    #[must_use]
    pub fn stated_targets(mut self, count: u64) -> Self {
        self.stated_targets = self.stated_targets.saturating_add(count);
        self
    }

    /// Adds the edits that an engine made, so that the first line of the
    /// result names the engine: `lsp` for the edits of a language server and
    /// `syntax` for the edits of syntax analysis. A count of zero is kept out
    /// of the summary; counts of several operations add up.
    #[must_use]
    pub fn engine_edits(mut self, lsp: Option<u64>, syntax: Option<u64>) -> Self {
        self.lsp_edits = add_edits(self.lsp_edits, lsp);
        self.syntax_edits = add_edits(self.syntax_edits, syntax);
        self
    }

    /// Sets the number of the log entry of the operation.
    #[must_use]
    pub fn op(mut self, op: u64) -> Self {
        self.op = Some(op);
        self
    }

    /// Takes the operation number and the irreversible effects recorded by
    /// the log for the operation.
    #[must_use]
    pub fn operation(mut self, operation: &Operation) -> Self {
        self.op = Some(operation.id);
        self.irreversible
            .extend(operation.irreversible.iter().cloned());
        self
    }

    /// Adds one change, in enumeration order.
    #[must_use]
    pub fn change(mut self, change: impl Into<TargetChange>) -> Self {
        self.changes.push(change.into());
        self
    }

    /// Adds changes, in enumeration order.
    #[must_use]
    pub fn changes<I>(mut self, changes: I) -> Self
    where
        I: IntoIterator,
        I::Item: Into<TargetChange>,
    {
        self.changes.extend(changes.into_iter().map(Into::into));
        self
    }

    /// Sets the targets enumerated by the program, when they differ from the
    /// targets counted from the changes. The `listed` field is always
    /// derived from the listed changes.
    #[must_use]
    pub fn targets(mut self, targets: Targets) -> Self {
        self.targets = Some(targets);
        self
    }

    /// Adds a directory whose deleted share is measured for `mass_delete`.
    #[must_use]
    pub fn scope_directory(mut self, directory: ScopeDirectory) -> Self {
        self.scope_directories.push(directory);
        self
    }

    /// Adds a notable effect emitted by a command.
    #[must_use]
    pub fn note(mut self, entry: NotableEntry) -> Self {
        self.notes.push(entry);
        self
    }

    /// Adds notable effects emitted by commands.
    #[must_use]
    pub fn notes(mut self, entries: impl IntoIterator<Item = NotableEntry>) -> Self {
        self.notes.extend(entries);
        self
    }

    /// Adds an irreversible effect reported by a command or the log.
    #[must_use]
    pub fn irreversible(mut self, entry: IrreversibleEntry) -> Self {
        self.irreversible.push(entry);
        self
    }

    /// Adds irreversible effects reported by commands or the log.
    #[must_use]
    pub fn irreversible_entries(
        mut self,
        entries: impl IntoIterator<Item = IrreversibleEntry>,
    ) -> Self {
        self.irreversible.extend(entries);
        self
    }

    /// Lists no more than `limit` changes, in enumeration order, together with
    /// their hunks. Totals, bulk summary and notable effects still cover
    /// every change.
    #[must_use]
    pub fn list_limit(mut self, limit: usize) -> Self {
        self.list_limit = Some(limit);
        self
    }

    /// Sets the canonical text of the program that ran after corrections.
    #[must_use]
    pub fn ran(mut self, text: impl Into<String>) -> Self {
        self.report.ran = Some(text.into());
        self
    }

    /// Sets the hash of the syntax tree, `sha256:` and 64 hexadecimal digits.
    #[must_use]
    pub fn ast_hash(mut self, hash: impl Into<String>) -> Self {
        self.report.ast_hash = Some(hash.into());
        self
    }

    /// Sets the path of the file that holds the full result.
    #[must_use]
    pub fn result_file(mut self, path: impl Into<String>) -> Self {
        self.report.result_file = Some(path.into());
        self
    }

    /// Sets the corrections applied to the program text.
    #[must_use]
    pub fn corrections(mut self, corrections: Vec<Correction>) -> Self {
        self.report.corrections = corrections;
        self
    }

    /// Sets the record of kind `exec` of a program that ran.
    #[must_use]
    pub fn exec(mut self, record: Record) -> Self {
        self.report.exec = Some(record);
        self
    }

    /// Sets the record of kind `job` of a program that continues in the
    /// background.
    #[must_use]
    pub fn job(mut self, record: Record) -> Self {
        self.report.job = Some(record);
        self
    }

    /// Sets the record of kind `test_run` of a test run.
    #[must_use]
    pub fn test(mut self, record: Record) -> Self {
        self.report.test = Some(record);
        self
    }

    /// Sets the record of kind `analysis` of an analysis verdict.
    #[must_use]
    pub fn analysis(mut self, record: Record) -> Self {
        self.report.analysis = Some(record);
        self
    }

    /// Sets the record of the effect on a repository.
    #[must_use]
    pub fn git(mut self, record: Record) -> Self {
        self.report.git = Some(record);
        self
    }

    /// Sets the records returned by a reading program.
    #[must_use]
    pub fn records(mut self, page: RecordsPage) -> Self {
        self.report.records = Some(page);
        self
    }

    /// Sets the error that stopped the program, or the check that failed
    /// after the effect.
    #[must_use]
    pub fn error(mut self, error: Error) -> Self {
        self.report.error = Some(error);
        self
    }

    /// Sets the cursor of the next page.
    #[must_use]
    pub fn next_cursor(mut self, cursor: impl Into<String>) -> Self {
        self.report.next_cursor = Some(cursor.into());
        self
    }

    /// Sets the parts of a control construct. The report keeps the first
    /// `MAX_PARTS` parts and states the total when there are more.
    #[must_use]
    pub fn parts(mut self, mut parts: Vec<ReportPart>) -> Self {
        let total = u64::try_from(parts.len()).unwrap_or(u64::MAX);
        if parts.len() > MAX_PARTS {
            parts.truncate(MAX_PARTS);
            self.report.parts_total = Some(total);
        }
        self.report.parts = parts;
        self
    }

    /// Sets the exit code of the process that an `exit` statement asked for.
    #[must_use]
    pub fn exit(mut self, code: u8) -> Self {
        self.report.exit = Some(code);
        self
    }

    /// Sets the lines of the trace of the execution.
    #[must_use]
    pub fn trace(mut self, lines: Vec<String>) -> Self {
        self.report.trace = lines;
        self
    }

    /// Sets the durations of the processing steps.
    #[must_use]
    pub fn timing(mut self, timing: Timing) -> Self {
        self.report.timing = Some(timing);
        self
    }

    /// Assembles the report.
    ///
    /// # Errors
    ///
    /// Returns the first rule of the report format that the assembled report
    /// breaks, for example a status `failed` without an error, a status
    /// `running` without a job record or a rename without its previous path.
    pub fn build(self) -> Result<Report, ReportViolation> {
        let report = match self.mode {
            Mode::Change => self.assemble_change(),
            Mode::Read => self.assemble_read(),
        };
        report.validate().map(|()| report)
    }

    /// Assembles the report of a change operation.
    fn assemble_change(self) -> Report {
        let Self {
            ctx,
            mut report,
            op,
            targets,
            changes,
            scope_directories,
            notes,
            irreversible,
            list_limit,
            effect,
            lists_targets,
            stated_targets,
            lsp_edits,
            syntax_edits,
            ..
        } = self;
        let targets = targets.unwrap_or_else(|| {
            let mut counted = count_targets(&changes);
            if changes.is_empty() {
                counted.count = stated_targets;
            }
            counted
        });
        let config = ctx.config();
        report.summary = summarize_changes(&changes);
        if lsp_edits.is_some() || syntax_edits.is_some() {
            let summary = report.summary.get_or_insert_with(Summary::default);
            summary.lsp_edits = lsp_edits;
            summary.syntax_edits = syntax_edits;
        }
        if !changes.is_empty() && targets.count >= u64::from(config.mass_threshold) {
            report.bulk = Some(summarize_bulk(&changes));
        }
        let mut derived = derive_notable(ctx, &changes, targets.count, &scope_directories);
        // A command that says the world already was as asked (`unchanged`)
        // did not miss its targets: `git.fetch` of an up to date repository.
        let said_unchanged = notes.iter().any(|note| note.code == Notable::Unchanged);
        // A program that returned records of a read, such as the branch of a
        // `when` that only reads while the branch that changes did not run,
        // did select what it read: it did not miss its targets.
        let returned_data = report
            .records
            .as_ref()
            .is_some_and(|page| page.record_type != RecordKind::Effect && !page.rows.is_empty());
        let matches_targets = lists_targets
            && effect != Some(EffectKind::Process)
            && report.exec.is_none()
            && report.job.is_none()
            && !said_unchanged
            && !returned_data;
        // A command that already stated `nothing_matched` with its path keeps
        // its own entry, so the report does not repeat the code.
        let said_nothing = notes
            .iter()
            .any(|note| note.code == Notable::NothingMatched);
        if matches_targets
            && !said_nothing
            && targets.count == 0
            && matches!(report.status, ReportStatus::Ok | ReportStatus::Planned)
        {
            derived.push(NotableEntry::new(Notable::NothingMatched));
        }
        report.notable = merge_notable(derived, notes);
        report.irreversible = collect_irreversible(&changes, irreversible);
        // The number of an entry is given for an operation that the log
        // recorded, also when it lists no target: a change of references or of
        // the index of a repository is recorded without a changed file, and
        // `undo` needs its number. A program that matched nothing has none.
        let nothing_matched = targets.count == 0
            && report
                .notable
                .iter()
                .any(|entry| entry.code == Notable::NothingMatched);
        report.op = op.filter(|_| report.status != ReportStatus::Planned && !nothing_matched);
        list(report, Some(targets), changes, list_limit)
    }

    /// Assembles the report of a read operation.
    fn assemble_read(self) -> Report {
        let Self {
            mut report,
            targets,
            changes,
            notes,
            irreversible,
            list_limit,
            ..
        } = self;
        report.notable = merge_notable(Vec::new(), notes);
        report.irreversible = collect_irreversible(&changes, irreversible);
        list(report, targets, changes, list_limit)
    }
}

/// Adds a count of edits to the total of an engine; zero adds nothing.
fn add_edits(total: Option<u64>, edits: Option<u64>) -> Option<u64> {
    match edits.filter(|count| *count > 0) {
        Some(count) => Some(total.unwrap_or(0).saturating_add(count)),
        None => total,
    }
}

/// Places the listed changes and their hunks in the report and sets
/// `targets.listed` to the number of listed changes.
fn list(
    mut report: Report,
    targets: Option<Targets>,
    changes: Vec<TargetChange>,
    limit: Option<usize>,
) -> Report {
    let limit = limit.unwrap_or(usize::MAX);
    let mut listed: Vec<Change> = Vec::with_capacity(changes.len().min(limit));
    let mut diff: Vec<Hunk> = Vec::new();
    for target in changes.into_iter().take(limit) {
        let mut change = target.change;
        if let Some(hunks) = change.diff.take() {
            diff.extend(hunks);
        }
        listed.push(change);
    }
    report.targets = targets.map(|targets| Targets {
        listed: (!listed.is_empty()).then_some(listed.len() as u64),
        ..targets
    });
    report.changes = listed;
    report.diff = diff;
    report
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
