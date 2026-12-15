// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::headline
// Responsibility:   Verdict of a result and its first line.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Verdict of a result and its first line.
//!
//! Every text result opens with one line: the verdict (`OK`, `ERROR` or
//! `DECISION`), the command, the effect in short, and, when there is
//! something to do, the next step as a ready program or a call option. The
//! verdict is a function of the report alone, so that the text formats and the
//! field `verdict` of the JSON form agree.

use nurt_contracts::error::Error;
use nurt_contracts::report::{
    Notable, NotableEntry, RecordsPage, Report, ReportStatus, Severity, Summary, Verdict,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use crate::facts::{SEPARATOR, count_parts, field_millis, field_str, field_u64, value_text};
use crate::lines::single_line;
use crate::units::{format_count, format_duration, format_size, plural};
use crate::verdict::{self, Diagnostics};

/// Error codes whose result waits for an approval or a choice.
const DECISION_CODES: [&str; 3] = ["E_CONFIRM", "E_APPROVAL_REQUIRED", "E_AMBIGUOUS"];

/// Code that is a decision only when its problem is `approval_required`.
const LIMIT_CODE: &str = "E_LIMIT";

/// Code of a repository operation that stopped with conflicts to resolve; it
/// is a decision when the operation changed the repository (`effect_applied`),
/// and an error when it refused to start.
const CONFLICT_CODE: &str = "E_GIT_CONFLICT";

/// Code of an effect that a failed verification took back.
const ROLLED_BACK_CODE: &str = "E_ROLLED_BACK";

/// Problem of a limit that waits for an approval.
const APPROVAL_PROBLEM: &str = "approval_required";

/// Conflicting files that the line of a merge names.
const MAX_CONFLICTS: usize = 3;

/// Digits of a commit that the line shows.
const COMMIT_DIGITS: usize = 7;

/// Command whose entry is restored by `redo`.
const UNDO: &str = "undo";

/// What the line says of a program that had no targets.
const NOTHING_MATCHED: &str = "nothing matched";

/// Whether an error is a request for a decision: a confirmation, an approval
/// or a choice among candidates.
fn decision_error(error: &Error) -> bool {
    let code = error.code().to_string();
    DECISION_CODES.contains(&code.as_str())
        || (code == LIMIT_CODE && error.data().problem.as_deref() == Some(APPROVAL_PROBLEM))
        || (code == CONFLICT_CODE && error.data().effect_applied)
}

/// Whether an error is a request for an approval of the call, which the call
/// option `approve: true` gives.
pub(crate) fn approval_error(error: &Error) -> bool {
    let code = error.code().to_string();
    code == "E_APPROVAL_REQUIRED"
        || (code == LIMIT_CODE && error.data().problem.as_deref() == Some(APPROVAL_PROBLEM))
}

/// Whether the first line of a decision says all that the error says: the
/// amount at stake, the reason and the way to give the decision. The error of
/// such a decision adds nothing to the text of the verbosities `quiet` and
/// `normal` but the sample of the files an `erase` removes.
pub(crate) fn decision_is_complete(error: &Error) -> bool {
    approval_error(error) || error.code().to_string() == "E_CONFIRM"
}

/// Whether the first line states the header of a page of records: the
/// counters of a test run, an analysis or a repository operation, which the
/// text of the verbosities `quiet` and `normal` writes once, in the first line.
pub(crate) fn stated_by_first_line(header: &Record) -> bool {
    matches!(
        header.kind,
        RecordKind::TestRun | RecordKind::Analysis | RecordKind::GitEffect
    )
}

/// Whether a run ended with a signal, a limit or an exit code other than 0.
/// A record that states none of them did not fail.
pub(crate) fn exec_failed(exec: &Record) -> bool {
    let flagged = ["timed_out", "stalled"]
        .iter()
        .any(|flag| exec.get(flag).is_some_and(|v| value_text(v) == "true"));
    flagged
        || field_str(exec, "signal").is_some()
        || exec
            .get("exit_code")
            .and_then(Value::as_int)
            .is_some_and(|code| code != 0)
}

/// Whether a run ended with the exit code 0, by no signal and by no limit.
pub(crate) fn succeeded(exec: &Record) -> bool {
    exec.get("exit_code").and_then(Value::as_int) == Some(0) && !exec_failed(exec)
}

/// The record of a run that a report describes: its `exec`, or the only row
/// of a finished job.
pub(crate) fn run_record(report: &Report) -> Option<&Record> {
    if let Some(exec) = &report.exec {
        return Some(exec);
    }
    let page = report.records.as_ref()?;
    let [row] = page.rows.as_slice() else {
        return None;
    };
    let finished = row.get("exit_code").is_some() || row.get("signal").is_some();
    // A job that `stop` ended ended as asked: reading it is no failure,
    // though it ended by a signal.
    let stopped = field_str(row, "state") == Some("stopped");
    (page.record_type == RecordKind::Job && finished && !stopped).then_some(row)
}

/// The record of a kind that the report carries as a field or as the header
/// of its records.
fn record_of(report: &Report, kind: RecordKind) -> Option<&Record> {
    let field = match kind {
        RecordKind::TestRun => &report.test,
        RecordKind::Analysis => &report.analysis,
        _ => &report.git,
    };
    field.as_ref().or_else(|| {
        report
            .records
            .as_ref()?
            .header
            .as_ref()
            .filter(|header| header.kind == kind)
    })
}

/// The record of a test run of a report.
pub(crate) fn test_record(report: &Report) -> Option<&Record> {
    record_of(report, RecordKind::TestRun)
}

/// Whether a record of a test result is a test that did not pass.
pub(crate) fn is_failure(row: &Record) -> bool {
    matches!(field_str(row, "status"), Some("failed" | "error"))
}

/// The tests that did not pass of a page that lists a whole test run: the
/// header `test_run` and every `test_result` of it. The counters of the header
/// state the other tests already. A page that lists only some of the tests
/// (a filter, a selection of fields) gives `None`, because its rows are what
/// the caller asked for.
pub(crate) fn failed_rows(page: &RecordsPage) -> Option<Vec<&Record>> {
    let results = page.record_type == RecordKind::TestResult
        || (!page.rows.is_empty()
            && page
                .rows
                .iter()
                .all(|row| row.kind == RecordKind::TestResult));
    if !results {
        return None;
    }
    let header = page
        .header
        .as_ref()
        .filter(|header| header.kind == RecordKind::TestRun)?;
    let total: u64 = ["passed", "failed", "skipped", "errors", "todo"]
        .iter()
        .filter_map(|name| field_u64(header, name))
        .sum();
    let produced = page.matched.unwrap_or(page.rows.len() as u64);
    (produced == total).then(|| page.rows.iter().filter(|row| is_failure(row)).collect())
}

/// Reports whether the test record failed.
fn test_failed(record: &Record) -> bool {
    matches!(
        field_str(record, "status"),
        Some("failed" | "error" | "timed_out")
    )
}

/// Whether the report only reads a stored test run (`test.show`): the run
/// failed when it ran, and reading its results does not fail.
fn reads_a_stored_run(report: &Report) -> bool {
    report.kind == "test.show"
}

/// Whether the report only reads a job (`jobs`): a job that failed is shown
/// in the content of the result (its state, exit code and output), and
/// reading it does not fail.
fn reads_a_job(report: &Report) -> bool {
    report.kind == "jobs" && report.exec.is_none()
}

/// Reports whether the analysis record did not pass.
fn analysis_failed(record: &Record) -> bool {
    matches!(record.get("passed"), Some(Value::Bool(false)))
}

/// Returns the member of the map or record item by name.
fn member<'a>(item: &'a Value, name: &str) -> Option<&'a Value> {
    match item {
        Value::Map(fields) => fields.get(name),
        Value::Record(record) => record.get(name),
        _ => None,
    }
}

/// Paths of the conflicts that a repository record leaves.
fn conflict_paths(record: &Record) -> Vec<String> {
    match record.get("conflicts") {
        Some(Value::List(items)) => items
            .iter()
            .filter_map(|item| member(item, "path").map(value_text))
            .collect(),
        _ => Vec::new(),
    }
}

/// Number of conflicts that a repository record leaves.
fn conflict_count(record: &Record) -> usize {
    match record.get("conflicts") {
        Some(Value::List(items)) => items.len(),
        _ => 0,
    }
}

/// Computes the verdict of a report: `ERROR` when the answer carries an error
/// or a run, a test run, an analysis or a check did not succeed (reading a job
/// or a stored test run is not such a run), `DECISION`
/// when the result is a plan, a refusal that waits for an approval or a
/// choice, or a repository that holds conflicts to resolve, and `OK`
/// otherwise.
pub(crate) fn verdict_of(report: &Report) -> Verdict {
    if let Some(error) = &report.error {
        return if decision_error(error) {
            Verdict::Decision
        } else {
            Verdict::Error
        };
    }
    match report.status {
        ReportStatus::Failed | ReportStatus::RolledBack | ReportStatus::Partial => {
            return Verdict::Error;
        }
        ReportStatus::Planned => return Verdict::Decision,
        _ => {}
    }
    let failed = (run_record(report).is_some_and(exec_failed) && !reads_a_job(report))
        || finding_counts(report).is_some_and(|counts| counts[0] > 0)
        || (test_record(report).is_some_and(test_failed) && !reads_a_stored_run(report))
        || record_of(report, RecordKind::Analysis).is_some_and(analysis_failed)
        || crate::check::run_of(report)
            .is_some_and(|run| matches!(run.get("passed"), Some(Value::Bool(false))));
    if failed {
        return Verdict::Error;
    }
    if record_of(report, RecordKind::GitEffect).is_some_and(|git| conflict_count(git) > 0) {
        return Verdict::Decision;
    }
    Verdict::Ok
}

/// Writes the first line of a result: the verdict, the command, the effect in
/// short and the next step. The file with the full output of a run is named
/// when `quiet` is set, because the text then has no block of the output that
/// names it.
pub(crate) fn line(report: &Report, quiet: bool) -> String {
    let verdict = verdict_of(report);
    let mut parts = vec![format!("{verdict} {}", report.kind)];
    match &report.error {
        Some(error) if verdict == Verdict::Decision => parts.extend(decision_parts(error)),
        Some(error) => parts.extend(error_parts(error)),
        None => parts.extend(result_parts(report, quiet)),
    }
    parts.extend(tail_parts(report, verdict));
    if report.status == ReportStatus::Planned {
        let approval = report.error.as_ref().is_some_and(approval_error);
        // The preview of a change that needs an approval says that the call
        // that applies it needs the approval too.
        let critical = report.error.is_none()
            && report
                .notable
                .iter()
                .any(|entry| entry.code == Notable::ApprovalNeeded);
        // The preview of an undo that the log refuses would fail as it is:
        // the next step is the choice of `on_conflict`, which the note
        // `conflicts` explains.
        let refused = matches!(report.kind.as_str(), "undo" | "redo")
            && report
                .notable
                .iter()
                .any(|entry| entry.code == Notable::Conflicts);
        parts.push(
            if approval {
                "next: approve: true"
            } else if refused {
                "next: choose on_conflict (see conflicts)"
            } else if critical {
                "next: preview: false approve: true"
            } else {
                "next: preview: false"
            }
            .to_owned(),
        );
    }
    if report.error.is_none() {
        parts.extend(next_part(report));
    }
    single_line(&parts.join(SEPARATOR))
}

/// What the line says about a result that is not an error.
fn result_parts(report: &Report, quiet: bool) -> Vec<String> {
    let mut parts = Vec::new();
    if report.elevated {
        let mut elevated = String::from("elevated");
        if let Some(backend) = &report.backend {
            elevated.push(' ');
            elevated.push_str(backend);
        }
        if let Some(user) = &report.as_user {
            elevated.push_str(" as ");
            elevated.push_str(user);
        }
        parts.push(elevated);
    }
    if let Some(job) = report
        .job
        .as_ref()
        .filter(|_| report.status == ReportStatus::Running)
    {
        parts.extend(job_parts(job));
        return parts;
    }
    if let Some(told) = crate::session::told_parts(report) {
        parts.extend(told);
    } else if let Some(run) = run_record(report) {
        if report.exec.is_none() {
            parts.extend(field_str(run, "id").map(|id| format!("job {id}")));
            parts.extend(
                field_str(run, "state")
                    .filter(|state| *state != "exited")
                    .map(str::to_owned),
            );
        }
        parts.extend(exec_parts(run, quiet));
        parts.extend(effect_parts(report));
    } else if let Some(test) = test_record(report) {
        parts.extend(test_parts(test));
    } else if let Some(analysis) = record_of(report, RecordKind::Analysis) {
        parts.extend(analysis_parts(analysis));
    } else if let Some(commit) = single_commit(report) {
        // A commit is named by its identifier and subject; the record `git`
        // that the engine lifts for it adds nothing to that.
        parts.extend(commit_parts(commit));
    } else if let Some(git) = record_of(report, RecordKind::GitEffect) {
        parts.extend(git_parts(git, &report.kind));
        // The head that moved says what happened; a repository operation
        // that writes no file is not one that matched nothing.
        parts.extend(
            effect_parts(report)
                .into_iter()
                .filter(|part| part != NOTHING_MATCHED),
        );
    } else if let Some(counts) = finding_counts(report) {
        parts.extend(finding_parts(report, counts));
    } else if let Some(page) = &report.records {
        let summary = summary_rows(page);
        if let Some(matched) = page.matched {
            parts.push(format!(
                "matched {}",
                format_count(matched.saturating_sub(summary))
            ));
        }
        parts.push(format!(
            "shown {}",
            format_count(shown_entries(page).saturating_sub(summary))
        ));
        parts.extend(crate::conclusion::of(page));
    } else {
        parts.extend(effect_parts(report));
    }
    parts
}

/// 1 when the last row of the page is a `map` that sums up rows of another
/// kind (the plan of `code.rename` after its edits), which the text shows as
/// a summary and not as a row; 0 otherwise.
fn summary_rows(page: &RecordsPage) -> u64 {
    match page.rows.split_last() {
        Some((last, rest))
            if last.kind == RecordKind::Map
                && !rest.is_empty()
                && rest.iter().all(|row| row.kind != RecordKind::Map) =>
        {
            1
        }
        _ => 0,
    }
}

/// The numbers of findings of the severities `error`, `warning` and the other
/// ones, when the report lists findings (`git.review`).
fn finding_counts(report: &Report) -> Option<[u64; 3]> {
    let page = report.records.as_ref()?;
    if page.record_type != RecordKind::Finding {
        return None;
    }
    let mut counts = [0u64; 3];
    for row in &page.rows {
        match field_str(row, "severity") {
            Some("error") => counts[0] += 1,
            Some("warning") => counts[1] += 1,
            _ => counts[2] += 1,
        }
    }
    Some(counts)
}

/// What the first line says about a list of findings: how many there are of
/// each severity, and how many are shown when the page is cut.
fn finding_parts(report: &Report, counts: [u64; 3]) -> Vec<String> {
    let [errors, warnings, others] = counts;
    let mut parts = Vec::new();
    if errors + warnings + others == 0 {
        return vec!["no findings".to_owned()];
    }
    parts.push(plural(errors, "error", "errors"));
    parts.push(plural(warnings, "warning", "warnings"));
    if others > 0 {
        parts.push(format!("{} info", format_count(others)));
    }
    if let Some(page) = &report.records
        && let Some(matched) = page
            .matched
            .filter(|matched| *matched > page.rows.len() as u64)
    {
        parts.push(format!(
            "shown {} of {}",
            format_count(page.rows.len() as u64),
            format_count(matched)
        ));
    }
    parts
}

/// The commit that a report records: the only row of a page of commits.
pub(crate) fn single_commit(report: &Report) -> Option<&Record> {
    let page = report.records.as_ref()?;
    let [row] = page.rows.as_slice() else {
        return None;
    };
    (report.kind == "git.commit"
        && page.record_type == RecordKind::Commit
        && row.get("short_id").is_some())
    .then_some(row)
}

/// What the first line says about a commit: its short identifier, its subject,
/// its branch and how many files and lines it changed. The commit of a preview
/// has no identifier yet and is named by its subject alone; the files it counts
/// are the files that the commit records, never the files inside `.git` that
/// the log keeps to undo it.
fn commit_parts(commit: &Record) -> Vec<String> {
    let mut parts = Vec::new();
    let id = field_str(commit, "short_id").unwrap_or_default();
    let named = field_str(commit, "subject").map(|subject| format!("\"{subject}\""));
    match (id.is_empty(), named) {
        (true, Some(named)) => parts.push(named),
        (false, Some(named)) => parts.push(format!("{id} {named}")),
        (false, None) => parts.push(id.to_owned()),
        (true, None) => {}
    }
    parts.extend(field_str(commit, "branch").map(str::to_owned));
    if let Some(stats) = commit.get("stats") {
        let count = |name: &str| member(stats, name).and_then(Value::as_int);
        if let Some(files) = count("files") {
            parts.push(plural(u64::try_from(files).unwrap_or(0), "file", "files"));
        }
        if let (Some(added), Some(removed)) = (count("added"), count("removed")) {
            parts.push(format!(
                "lines +{} \u{2212}{}",
                format_count(u64::try_from(added).unwrap_or(0)),
                format_count(u64::try_from(removed).unwrap_or(0))
            ));
        }
    }
    parts
}

/// Records on a page. A tree also draws the directories that its rows pass
/// through; they are not records of the result, so `shown` does not count
/// them and `shown` never exceeds `matched` when the whole result is shown.
fn shown_entries(page: &RecordsPage) -> u64 {
    page.rows.len() as u64
}

/// The state of a program that continues in the background.
fn job_parts(job: &Record) -> Vec<String> {
    let mut parts = vec!["running".to_owned()];
    let id = field_str(job, "id");
    parts.extend(id.map(|id| format!("job {id}")));
    parts.extend(
        field_millis(job, "elapsed")
            .map(|elapsed| format!("wait {} elapsed", format_duration(elapsed))),
    );
    // A host that follows the job gives its result with the next answer of
    // the session; otherwise the job is read with `jobs`.
    if field_str(job, "delivery") == Some("next_answer") {
        parts.push("result with the next answer".to_owned());
    } else {
        parts.extend(id.map(|id| format!("next: jobs \"{id}\"")));
    }
    parts
}

/// The outcome of a run: the exit, the time, the counters of a known tool and
/// the file with the full output.
fn exec_parts(exec: &Record, quiet: bool) -> Vec<String> {
    let mut parts = Vec::new();
    match (field_str(exec, "signal"), exec.get("exit_code")) {
        (Some(signal), _) => parts.push(format!("signal {signal}")),
        (None, Some(code)) => parts.push(format!("exit_code {}", value_text(code))),
        (None, None) => {}
    }
    for flag in ["timed_out", "stalled"] {
        if exec.get(flag).is_some_and(|v| value_text(v) == "true") {
            parts.push(flag.to_owned());
        }
    }
    parts.extend(field_millis(exec, "elapsed").map(format_duration));
    match Diagnostics::of(exec) {
        Some(found) => parts.push(found.counters()),
        None => parts.extend(
            verdict::digest_of(exec)
                .and_then(verdict::digest_counters)
                .map(str::to_owned),
        ),
    }
    let full = ["output_file", "stdout_file", "stderr_file"]
        .iter()
        .find_map(|name| field_str(exec, name));
    parts.extend(full.filter(|_| quiet).map(|file| format!("full: {file}")));
    parts
}

/// Returns the length of the list field of the record.
fn list_len(record: &Record, name: &str) -> u64 {
    match record.get(name) {
        Some(Value::List(items)) => items.len() as u64,
        _ => 0,
    }
}

/// The counters of a test run, the time, the identifier of the run and the
/// file with the full output.
fn test_parts(test: &Record) -> Vec<String> {
    let mut parts = Vec::new();
    let status = field_str(test, "status");
    if let Some(status) = status.filter(|status| !matches!(*status, "passed" | "failed")) {
        parts.push(status.to_owned());
    }
    for name in ["failed", "errors", "passed", "skipped"] {
        let count = field_u64(test, name);
        if name == "passed" || count.is_some_and(|count| count > 0) {
            parts.push(format!("{} {name}", format_count(count.unwrap_or(0))));
        }
    }
    parts.extend(field_millis(test, "duration").map(format_duration));
    let regressions = list_len(test, "regressions");
    if regressions > 0 {
        parts.push(format!("{} regressions", format_count(regressions)));
    }
    parts.extend(field_str(test, "id").map(str::to_owned));
    parts.extend(field_str(test, "output_file").map(|file| format!("full: {file}")));
    parts
}

/// The counters of an analysis and its time.
fn analysis_parts(analysis: &Record) -> Vec<String> {
    let count = |name: &str| field_u64(analysis, name).unwrap_or(0);
    let mut parts = vec![
        plural(count("errors"), "error", "errors"),
        plural(count("warnings"), "warning", "warnings"),
    ];
    if count("infos") > 0 {
        parts.push(format!("{} info", format_count(count("infos"))));
    }
    if analysis_failed(analysis) && count("errors") == 0 {
        let unfinished = unfinished_checks(analysis);
        if unfinished.is_empty() {
            parts.extend(field_str(analysis, "status").map(str::to_owned));
        }
        parts.extend(unfinished);
    }
    parts.extend(field_millis(analysis, "duration").map(format_duration));
    parts.extend(field_str(analysis, "id").map(str::to_owned));
    parts
}

/// The checks of an analysis that did not end with the status `ok`, each as
/// its name and its status. They say why an analysis that found no error did
/// not pass.
fn unfinished_checks(analysis: &Record) -> Vec<String> {
    let Some(Value::List(items)) = analysis.get("checks") else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let status = member(item, "status").map(value_text)?;
            let check = member(item, "check").map(value_text)?;
            (status != "ok").then(|| format!("{check} {status}"))
        })
        .collect()
}

/// Returns the abbreviated identifier of the commit.
fn short_commit(commit: &str) -> &str {
    commit.get(..COMMIT_DIGITS).unwrap_or(commit)
}

/// What a repository operation that moved the head to a new commit did, by
/// the command of the report.
fn made_commit(kind: &str) -> Option<&'static str> {
    match kind {
        "git.merge" => Some("merged"),
        "git.rebase" => Some("rebased"),
        "git.commit" => Some("committed"),
        _ => None,
    }
}

/// The outcome of a repository operation: the state, the move of the head,
/// the branch and the conflicts to resolve. A completed merge, rebase or
/// commit names the commit that it made (`merged 1a2b3c4`).
fn git_parts(git: &Record, kind: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let state = field_str(git, "state");
    parts.extend(
        state
            .filter(|state| *state != "completed")
            .map(str::to_owned),
    );
    let before = field_str(git, "head_before");
    let after = field_str(git, "head_after");
    let done = made_commit(kind).filter(|_| state.is_none_or(|state| state == "completed"));
    match (before, after, done) {
        (Some(before), Some(after), None) if before != after => parts.push(format!(
            "{} \u{2192} {}",
            short_commit(before),
            short_commit(after)
        )),
        (before, Some(after), Some(done)) if before != Some(after) => {
            parts.push(format!("{done} {}", short_commit(after)));
            return parts;
        }
        (None, Some(after), _) => parts.push(short_commit(after).to_owned()),
        _ => {}
    }
    parts.extend(field_str(git, "branch").map(str::to_owned));
    let conflicts = conflict_count(git);
    if conflicts > 0 {
        parts.push(plural(conflicts as u64, "conflict", "conflicts"));
        let paths = conflict_paths(git);
        let shown: Vec<&str> = paths
            .iter()
            .take(MAX_CONFLICTS)
            .map(String::as_str)
            .collect();
        let more = if paths.len() > shown.len() {
            ", \u{2026}"
        } else {
            ""
        };
        parts.push(format!("resolve: {}{more}", shown.join(", ")));
    }
    parts
}

/// The counts of an effect: replacements, targets, lines, sizes. A program
/// that had no targets says so.
pub(crate) fn effect_parts(report: &Report) -> Vec<String> {
    let nothing = report
        .notable
        .iter()
        .any(|entry| entry.code == Notable::NothingMatched);
    let empty = report
        .targets
        .as_ref()
        .is_some_and(|targets| targets.count == 0 && report.exec.is_none() && report.job.is_none());
    let frees = report
        .summary
        .as_ref()
        .and_then(|summary| summary.bytes_freed)
        .is_some_and(|freed| freed > 0);
    if (nothing || empty) && !(frees && report.status == ReportStatus::Planned) {
        return vec!["nothing matched".to_owned()];
    }
    let mut parts = Vec::new();
    let summary = report.summary.as_ref();
    parts.extend(
        summary
            .and_then(|summary| summary.replacements)
            .map(|replacements| format!("{} repl", format_count(replacements))),
    );
    if let Some(targets) = report.targets.as_ref().filter(|targets| targets.count > 0) {
        match (targets.files, targets.directories) {
            (None, None) => parts.push(plural(targets.count, "target", "targets")),
            (files, directories) => {
                parts.extend(files.map(|files| plural(files, "file", "files")));
                parts.extend(directories.map(|dirs| plural(dirs, "dir", "dirs")));
            }
        }
    }
    parts.extend(summary.map(size_parts).unwrap_or_default());
    parts.extend(summary.and_then(engine_part));
    parts
}

/// Names the engine that made the edits of a command that has two, such as
/// `code.rename`: `engine lsp` or `engine syntax`, and both with their counts
/// (`engine lsp 4 + syntax 3`) when both made edits.
fn engine_part(summary: &Summary) -> Option<String> {
    match (summary.lsp_edits, summary.syntax_edits) {
        (Some(lsp), Some(syntax)) => Some(format!(
            "engine lsp {} + syntax {}",
            format_count(lsp),
            format_count(syntax)
        )),
        (Some(_), None) => Some("engine lsp".to_owned()),
        (None, Some(_)) => Some("engine syntax".to_owned()),
        (None, None) => None,
    }
}

/// The lines and the bytes of a summary; the counts of files by kind of
/// change when the summary has no other quantity.
fn size_parts(summary: &Summary) -> Vec<String> {
    let mut parts = Vec::new();
    if summary.lines_added.is_some() || summary.lines_removed.is_some() {
        parts.push(format!(
            "lines +{} \u{2212}{}",
            format_count(summary.lines_added.unwrap_or(0)),
            format_count(summary.lines_removed.unwrap_or(0))
        ));
    }
    if let (Some(before), Some(after)) = (summary.bytes_before, summary.bytes_after)
        && before != after
    {
        parts.push(format!(
            "{} \u{2192} {}",
            format_size(before),
            format_size(after)
        ));
    }
    parts.extend(
        summary
            .bytes_freed
            .map(|freed| format!("{} freed", format_size(freed))),
    );
    if parts.is_empty() && summary.replacements.is_none() {
        parts.extend(count_parts(summary));
    }
    parts
}

/// What the line says about an error: the code, the place in the program, the
/// message and the way out.
fn error_parts(error: &Error) -> Vec<String> {
    error_summary(error).0
}

/// The parts of the first line that state an error and the names of the facts
/// of the error that the parts already say, so that the lines below the first
/// do not repeat them: the code, the place in the program, the message, the
/// first fix (else the first next step, else the problem), the counters of a
/// known tool in the evidence of a run and the note that the effect was
/// applied. The first fact of each of the names is the one that the line
/// carries.
pub(crate) fn error_summary(error: &Error) -> (Vec<String>, Vec<&'static str>) {
    let data = error.data();
    let mut used = Vec::new();
    let mut parts = vec![error.code().to_string()];
    if let Some(at) = data.at {
        // The step of the execution (`at.stage`) is a fact of the JSON report;
        // its number does not point at a place of the program of the caller,
        // so the line gives the position of the program only.
        if let (Some(line), Some(column)) = (at.line, at.column) {
            parts.push(format!("at {line}:{column}"));
        }
    }
    parts.push(data.message.clone());
    if error.code().to_string() == ROLLED_BACK_CODE {
        let restored = data
            .details
            .get("restored")
            .and_then(serde_json::Value::as_array)
            .map_or(0, Vec::len);
        if restored > 0 {
            parts.push(format!(
                "restored {}",
                // The list names files and directories alike, so the count
                // is of entries.
                plural(restored as u64, "entry", "entries")
            ));
        }
    }
    if let Some(fix) = data.fix.first() {
        parts.push(format!("fix: {fix}"));
        used.push("fix");
    } else if let Some(step) = data.next_steps.first() {
        parts.push(format!("next: {step}"));
        used.push("next");
    } else if let Some(problem) = &data.problem {
        parts.push(problem.clone());
        used.push("problem");
    }
    let counters = data
        .details
        .get(verdict::EXEC_DETAIL)
        .and_then(|exec| exec.get("diagnostics"))
        .and_then(Diagnostics::of_json);
    if let Some(found) = counters {
        parts.push(found.counters());
        used.push("exec");
    }
    if data.effect_applied {
        // An error of a run carries the facts of the run; for it the flag
        // says only that the program was started, and the changes it made,
        // if any, are listed by the report.
        let ran = data.details.contains_key("command") && data.details.contains_key("elapsed");
        parts.push(
            if ran {
                "the program ran"
            } else {
                "effect applied"
            }
            .to_owned(),
        );
        used.push("effect");
    }
    (parts, used)
}

/// Returns the count stored under the name in the details of the error.
fn detail_count(error: &Error, name: &str) -> Option<u64> {
    error
        .data()
        .details
        .get(name)
        .and_then(serde_json::Value::as_u64)
}

/// What the line says about an ambiguous request: the number of the candidates and the reference that accepts the first one that has it.
fn ambiguous_parts(error: &Error) -> Vec<String> {
    let data = error.data();
    let mut parts = vec![plural(
        data.candidates.len() as u64,
        "candidate",
        "candidates",
    )];
    let reference = data
        .candidates
        .iter()
        .find_map(|candidate| candidate.reference.as_deref());
    parts.extend(reference.map(|reference| format!("accept: {reference}")));
    parts
}

/// What the line says about a conflict after its code: the number of the conflicts of the sample and the next step.
fn conflict_parts(error: &Error) -> Vec<String> {
    let data = error.data();
    let mut parts = Vec::new();
    let conflicts = data.sample.len() as u64;
    parts.extend((conflicts > 0).then(|| plural(conflicts, "conflict", "conflicts")));
    let step = data.fix.first().or_else(|| data.next_steps.first());
    parts.extend(step.map(|step| format!("next: {step}")));
    parts
}

/// What the line says about a request for a decision: the amount at stake
/// and the call option or the program that gives the decision.
fn decision_parts(error: &Error) -> Vec<String> {
    let data = error.data();
    let code = error.code().to_string();
    let mut parts = Vec::new();
    if code == "E_AMBIGUOUS" {
        return ambiguous_parts(error);
    }
    parts.push(code.clone());
    if code == CONFLICT_CODE {
        parts.extend(conflict_parts(error));
        return parts;
    }
    if code == "E_CONFIRM" {
        let counted = [("files", "file", "files"), ("directories", "dir", "dirs")];
        for (name, one, many) in counted {
            let count = detail_count(error, name);
            parts.extend(
                count
                    .filter(|count| *count > 0)
                    .map(|count| plural(count, one, many)),
            );
        }
    } else {
        let targets = detail_count(error, "targets").filter(|count| *count > 0);
        parts.extend(targets.map(|count| plural(count, "target", "targets")));
    }
    if approval_error(error)
        && let Some(reason) = data
            .details
            .get("reason")
            .and_then(serde_json::Value::as_str)
    {
        parts.push(reason.to_owned());
    }
    parts.extend(
        detail_count(error, "bytes")
            .filter(|bytes| *bytes > 0)
            .map(format_size),
    );
    if let Some(token) = data
        .details
        .get("token")
        .and_then(serde_json::Value::as_str)
    {
        parts.push(format!("confirm: \"{token}\""));
    }
    if parts.len() == 1 {
        parts.push(data.problem.clone().unwrap_or_else(|| data.message.clone()));
    }
    parts
}

/// Whether the first line `line` of a result says an entry of `notable`
/// completely, so that the block `notable` need not repeat it: the entry has
/// no path, count or detail of its own, and the line names its code after
/// `warn:` or, for `nothing_matched`, says `nothing matched`.
pub(crate) fn says_entry(line: &str, entry: &NotableEntry) -> bool {
    if entry.code == Notable::NothingMatched && line.contains("next: approve: true") {
        return true;
    }
    if entry.path.is_some() || entry.count.is_some() || entry.detail.is_some() {
        return false;
    }
    let code = entry.code.to_string();
    line.split(SEPARATOR).any(|part| {
        if entry.code == Notable::NothingMatched {
            return part == "nothing matched";
        }
        part.strip_prefix("warn: ")
            .is_some_and(|codes| codes.split(", ").any(|named| named == code))
    })
}

/// Whether `undo` can take back something of the operation of a report: not
/// when an irreversible effect has no path (it concerns the operation as a
/// whole, as the removal of a job or a push does) or when the irreversible
/// effects name every target of the operation.
fn undoable(report: &Report) -> bool {
    if report.irreversible.is_empty() {
        return true;
    }
    let mut paths: Vec<&str> = Vec::new();
    for entry in &report.irreversible {
        match entry.path.as_deref() {
            Some(path) => {
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
            None => return false,
        }
    }
    let targets = report.targets.as_ref().map_or(0, |targets| targets.count);
    (paths.len() as u64) < targets
}

/// Marker of the detail of an `archive_path_escape` entry for a member that
/// was extracted although it left the target directory.
const EXTRACTED_OUTSIDE: &str = "extracted with";

/// The number of members that an extraction skipped because their path leaves
/// the target directory: the entries `archive_path_escape` whose member was
/// not extracted.
fn skipped_unsafe_entries(report: &Report) -> u64 {
    report
        .notable
        .iter()
        .filter(|entry| entry.code == Notable::ArchivePathEscape)
        .filter(|entry| {
            !entry
                .detail
                .as_deref()
                .is_some_and(|detail| detail.contains(EXTRACTED_OUTSIDE))
        })
        .count() as u64
}

/// The warnings, the irreversible effects and the operation to undo.
fn tail_parts(report: &Report, verdict: Verdict) -> Vec<String> {
    let mut parts = Vec::new();
    let ran = run_record(report).is_some();
    let mut warnings: Vec<String> = Vec::new();
    let skipped = skipped_unsafe_entries(report);
    if skipped > 0 {
        parts.push(format!(
            "skipped {}",
            plural(skipped, "unsafe entry", "unsafe entries")
        ));
    }
    for entry in &report.notable {
        let exit = entry.code == Notable::ExitNonzero && ran;
        let code = entry.code.to_string();
        if entry.severity >= Severity::Warning && !exit && !warnings.contains(&code) {
            warnings.push(code);
        }
    }
    if !warnings.is_empty() {
        parts.push(format!("warn: {}", warnings.join(", ")));
    }
    let mut reasons: Vec<String> = Vec::new();
    for entry in &report.irreversible {
        let reason = entry.reason.to_string();
        if !reasons.contains(&reason) {
            reasons.push(reason);
        }
    }
    if !reasons.is_empty() {
        parts.push(format!("irreversible: {}", reasons.join(", ")));
    }
    let effect = report
        .targets
        .as_ref()
        .is_some_and(|targets| targets.count > 0);
    if let Some(op) = report.op
        && verdict != Verdict::Decision
        && (!ran || effect)
        && undoable(report)
    {
        // The entry of an `undo` is restored by `redo`, which brings back what
        // the undo took away; when the undo left items that it could not
        // restore, `redo` would not return them and no hint is given. The
        // entry of any other command is undone by `undo`.
        if report.kind != UNDO {
            parts.push(format!("undo {op}"));
        } else if report.irreversible.is_empty() {
            parts.push(format!("redo {op}"));
        }
    }
    parts
}

/// The call that reads the rest of a shortened result (`more: next`). The
/// line names only the continuation that `next` takes (`c3`); the cursor of a
/// page (`c_…`) is a field of the JSON report, and a result without a
/// continuation has no hint, because `next` does not take a cursor.
fn next_part(report: &Report) -> Option<String> {
    let continuation = report.continuation.as_ref()?;
    continuation.has_more().then(|| continuation.more_text())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
