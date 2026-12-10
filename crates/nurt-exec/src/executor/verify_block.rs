// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::executor::verify_block
// Responsibility:   The `verify` that ends a `steps` block or a script: the check of all the steps and the default project check.
// Dependencies:     nurt_contracts, nurt_plan, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `verify` that ends a `steps` block or a script.
//!
//! The block is one log entry. It is committed first, as every
//! construct is, and then the check runs on its effect: the check pipeline
//! of `verify`, or, when `check` is not given, `project.check` for the
//! directory of every project that holds a changed file. A check that fails
//! rolls the whole entry back from the log, the same way a failed
//! `verify` of a single pipeline does, and the error carries the cause of
//! the check and the difference of the changes that were rolled back.
//!
//! A check that did not run (the tool of a step is missing, the project has
//! no test framework) is not a pass: it rolls the entry back and names what
//! is missing, unless `allow_incomplete: true` accepts it.

use std::path::{Path, PathBuf};

use nurt_contracts::bound::{BoundArg, BoundExpr, BoundHead, BoundPipeline, BoundStage, Phase};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, Follow, Fs};
use nurt_contracts::kinds::EffectKind;
use nurt_contracts::record::Change;
use nurt_contracts::stage::{Demand, ExecStep, StageFrame};
use nurt_contracts::value::{Record, RecordKind, Value};
use nurt_plan::{ConstructPlan, ConstructShape};
use serde_json::{Value as Json, json};

use super::Execution;
use crate::flow::at_step;
use crate::outcome::{ChangeFacts, EffectReport, OperationOutcome, ResultData};

/// Files that mark the directory of a project that `project.check`
/// recognises.
const PROJECT_MARKERS: [&str; 6] = [
    "Cargo.toml",
    "go.mod",
    "package.json",
    "tsconfig.json",
    "pyproject.toml",
    "pytest.ini",
];

/// Steps of the default check. `format` is left out: a formatter rewrites
/// the files after the entry of the block was committed, and a later `undo`
/// of the entry would meet files that changed since.
const DEFAULT_STEPS: [&str; 3] = ["build", "lint", "test"];

/// Reasons for which a step is not part of the project: nothing is missing.
const NOT_APPLICABLE: [&str; 2] = ["not_planned", "no_script"];

/// Most characters of the difference that the error holds; the whole
/// difference is in a file.
const DIFF_CHARS: usize = 3000;

/// Name of the parameter that holds the check pipeline.
const CHECK: &str = "check";

/// Name of the parameter that accepts a check that did not run every step.
const ALLOW_INCOMPLETE: &str = "allow_incomplete";

/// The check that follows the steps of a block.
enum Check<'a> {
    /// The pipeline written in `check:`.
    Pipeline(&'a BoundPipeline),
    /// `project.check` of the projects of the changed files.
    Project,
}

/// Returns the check named in the arguments of the verify stage.
fn check_of(verify: &BoundStage) -> Check<'_> {
    for arg in &verify.args {
        if arg.name == CHECK
            && !arg.default
            && let BoundExpr::Sub { p } = &arg.value
        {
            let pipeline: &BoundPipeline = p;
            return Check::Pipeline(pipeline);
        }
    }
    Check::Project
}

/// Reports whether the verify stage allows an incomplete check.
fn allows_incomplete(verify: &BoundStage) -> bool {
    verify
        .args
        .iter()
        .any(|arg| arg.name == ALLOW_INCOMPLETE && matches!(arg.value, BoundExpr::Bool { v: true }))
}

/// Paths that the changes touched: the target of every change, and the
/// source and the destination of a move or a rename.
fn paths_of<'a>(changes: impl IntoIterator<Item = &'a Change>) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();
    for change in changes {
        let named = [Some(&change.path), change.to.as_ref(), change.from.as_ref()];
        for path in named.into_iter().flatten() {
            let path = PathBuf::from(path.as_str());
            if path.is_absolute() && !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    paths
}

/// Returns the paths changed by the changes.
fn changed_paths(changes: &[ChangeFacts]) -> Vec<PathBuf> {
    paths_of(changes.iter().map(|facts| &facts.change))
}

/// Whether the `verify` stage has a check pipeline of its own; without one
/// the executor runs the project check.
pub(super) fn has_check(verify: &BoundStage) -> bool {
    matches!(check_of(verify), Check::Pipeline(_))
}

/// Directory of the project that holds `path`: the nearest directory above
/// it that has a project file.
fn project_of(fs: &dyn Fs, path: &Path) -> Option<PathBuf> {
    let mut current = path.parent();
    while let Some(dir) = current {
        let marked = PROJECT_MARKERS.iter().any(|marker| {
            AbsPath::new(dir.join(marker))
                .is_ok_and(|file| fs.metadata(&file, Follow::Follow).is_ok())
        });
        if marked {
            return Some(dir.to_path_buf());
        }
        current = dir.parent();
    }
    None
}

/// Directories of the projects that hold the paths, in the order of the
/// paths, each once.
fn project_dirs(fs: &dyn Fs, paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for path in paths {
        if let Some(dir) = project_of(fs, path)
            && !dirs.contains(&dir)
        {
            dirs.push(dir);
        }
    }
    dirs
}

/// Returns the text of the field of the record.
fn text_of(record: &Record, field: &str) -> Option<String> {
    record.get(field).and_then(Value::as_str).map(str::to_owned)
}

/// Returns the texts of the list field of the record.
fn texts_of(record: &Record, field: &str) -> Vec<String> {
    record
        .get(field)
        .and_then(Value::as_list)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// The program `project.check` for the default check of a directory.
fn project_check(dir: &Path) -> BoundPipeline {
    let steps = DEFAULT_STEPS
        .iter()
        .map(|step| BoundExpr::Enum {
            v: (*step).to_owned(),
        })
        .collect();
    let stage = BoundStage {
        name: "project.check".to_owned(),
        effect: EffectKind::Process,
        phase: Phase::Run,
        waits: true,
        args: vec![
            BoundArg::given(
                "path",
                BoundExpr::Path {
                    v: dir.to_string_lossy().into_owned(),
                },
            ),
            BoundArg::given("steps", BoundExpr::List { items: steps }),
            BoundArg::given(
                "wait",
                BoundExpr::Enum {
                    v: "forever".to_owned(),
                },
            ),
        ],
        span: None,
    };
    BoundPipeline {
        head: BoundHead::Stage(stage),
        stages: Vec::new(),
        span: None,
    }
}

/// What the default check found in one directory.
struct Verdict {
    /// Kind of project, for example `cargo`.
    project: String,
    /// Steps in words: `build ok`, `test ok 118 passed`.
    digest: String,
    /// The error of a step that failed.
    failure: Option<Error>,
    /// Steps that did not run, each as `step: reason`.
    missing: Vec<String>,
    /// What to do so that they run.
    hint: Option<String>,
}

/// Judges the records of the check run in the directory.
fn judge(dir: &Path, records: &[Record]) -> Verdict {
    let run = records
        .iter()
        .find(|record| record.kind == RecordKind::CheckRun);
    let steps: Vec<&Record> = records
        .iter()
        .filter(|record| record.kind == RecordKind::CheckStep)
        .collect();
    let project = run
        .and_then(|record| text_of(record, "project"))
        .unwrap_or_else(|| "project".to_owned());
    let mut words = Vec::new();
    let mut missing = Vec::new();
    let mut passed = 0usize;
    for step in &steps {
        let name = text_of(step, "name").unwrap_or_default();
        let status = text_of(step, "status").unwrap_or_default();
        let detail = text_of(step, "detail");
        let reason = text_of(step, "reason");
        match status.as_str() {
            "passed" => {
                passed += 1;
                words.push(match detail {
                    Some(detail) => format!("{name} ok {detail}"),
                    None => format!("{name} ok"),
                });
            }
            "skipped" => {
                let why = reason.unwrap_or_else(|| "skipped".to_owned());
                words.push(format!("{name} skipped ({why})"));
                if !NOT_APPLICABLE.contains(&why.as_str()) {
                    missing.push(format!("{name}: {why}"));
                }
            }
            other => words.push(format!("{name} {other}")),
        }
    }
    if steps.is_empty() || (passed == 0 && missing.is_empty() && !has_failure(&steps)) {
        missing.push("no step ran".to_owned());
    }
    let hint = run.and_then(|record| text_of(record, "hint"));
    Verdict {
        project,
        digest: words.join(" · "),
        failure: failure_of(dir, run, &steps),
        missing,
        hint,
    }
}

/// Reports whether any step failed.
fn has_failure(steps: &[&Record]) -> bool {
    steps
        .iter()
        .any(|step| matches!(text_of(step, "status").as_deref(), Some("failed" | "error")))
}

/// The error of the first step that failed or ended in an error.
fn failure_of(dir: &Path, run: Option<&Record>, steps: &[&Record]) -> Option<Error> {
    let step = steps
        .iter()
        .find(|step| matches!(text_of(step, "status").as_deref(), Some("failed" | "error")))?;
    let name = text_of(step, "name").unwrap_or_default();
    let detail = text_of(step, "detail");
    let reason = text_of(step, "reason");
    let first = texts_of(step, "first");
    let more = run
        .and_then(|record| record.get("more"))
        .and_then(Value::as_int)
        .unwrap_or(0);
    let rerun = run.and_then(|record| text_of(record, "rerun"));
    let output = text_of(step, "output_file");
    let summary = detail
        .clone()
        .or(reason.clone())
        .or_else(|| first.first().cloned())
        .unwrap_or_else(|| "failed".to_owned());
    let mut error = Error::new(
        ErrorCode::Assert,
        format!("`project.check` failed at {name}: {summary}"),
    )
    .with_stage(ExecStep::After)
    .with_detail(
        "check",
        json!({
            "status": "failed",
            "cwd": dir.to_string_lossy(),
            "failed_step": name,
            "detail": detail,
            "diagnostics": first,
            "more": more,
            "output_file": output,
        }),
    );
    if let Some(rerun) = rerun {
        error = error.with_fix(rerun);
    }
    Some(error)
}

/// Returns the error for the verdicts that are incomplete, if there are any.
fn incomplete_error(verdicts: &[(PathBuf, Verdict)]) -> Option<Error> {
    let lines: Vec<String> = verdicts
        .iter()
        .flat_map(|(dir, verdict)| {
            verdict
                .missing
                .iter()
                .map(move |missing| format!("{}: {missing}", dir.display()))
        })
        .collect();
    if lines.is_empty() {
        return None;
    }
    let hint = verdicts
        .iter()
        .find_map(|(_, verdict)| verdict.hint.clone());
    let mut message = format!(
        "the project check did not run completely: {}",
        lines.join("; ")
    );
    if let Some(hint) = &hint {
        message.push_str("; ");
        message.push_str(hint);
    }
    Some(
        Error::new(ErrorCode::Assert, message)
            .with_stage(ExecStep::After)
            .with_detail(
                "check",
                json!({"status": "incomplete", "not_run": lines, "hint": hint}),
            )
            .with_help("verify"),
    )
}

/// The difference of the changes of an effect as unified text, and the file
/// that holds all of it when the text had to be cut.
pub(super) struct Difference {
    /// The text, at most [`DIFF_CHARS`] characters long.
    pub(super) text: String,
    /// File with the whole difference, when it was cut.
    pub(super) file: Option<PathBuf>,
    /// Number of files that the changes concern.
    pub(super) files: usize,
}

/// Returns the unified difference of the changes.
fn unified(changes: &[ChangeFacts]) -> String {
    let mut text = String::new();
    for facts in changes {
        let change = &facts.change;
        let path = change.path.as_str();
        let action = change.action.as_str();
        match change.diff.as_deref() {
            Some(hunks) if !hunks.is_empty() => {
                text.push_str(&format!("--- {path}\n+++ {path}\n"));
                for hunk in hunks {
                    text.push_str(&format!(
                        "@@ -{},{} +{},{} @@\n",
                        hunk.old_start, hunk.old_len, hunk.new_start, hunk.new_len
                    ));
                    for line in &hunk.lines {
                        text.push_str(line);
                        text.push('\n');
                    }
                }
            }
            _ => {
                let added = change.added.unwrap_or(0);
                let removed = change.removed.unwrap_or(0);
                text.push_str(&format!("# {action} {path} (+{added} -{removed})\n"));
            }
        }
    }
    text
}

/// Cuts `text` at the end of a line within `limit` characters.
fn shorten(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let cut: String = text.chars().take(limit).collect();
    match cut.rfind('\n') {
        Some(end) => cut[..=end].to_owned(),
        None => cut,
    }
}

impl<'e> Execution<'e> {
    /// Number of characters of the difference that an error may hold.
    fn diff_budget(&self) -> usize {
        let budget = self.ctx.options().budget_chars();
        let budget = usize::try_from(budget).unwrap_or(usize::MAX);
        if budget == 0 {
            DIFF_CHARS
        } else {
            budget.min(DIFF_CHARS)
        }
    }

    /// The difference of the changes of an effect for the error of a
    /// rollback, with the file that holds the whole of it.
    pub(super) fn rolled_back_difference(&self, report: &EffectReport) -> Option<Difference> {
        if report.changes.is_empty() {
            return None;
        }
        let whole = unified(&report.changes);
        let files = changed_paths(&report.changes).len();
        let text = shorten(&whole, self.diff_budget());
        let file = if text.len() < whole.len() {
            self.write_difference(report, &whole)
        } else {
            None
        };
        Some(Difference { text, file, files })
    }

    /// Writes the difference of the effect and returns the path of the file.
    fn write_difference(&self, report: &EffectReport, whole: &str) -> Option<PathBuf> {
        let state = self.ctx.state_dir()?;
        let op = report
            .handle
            .as_ref()
            .and_then(|handle| handle.op)
            .map_or_else(|| "entry".to_owned(), |op| op.0.to_string());
        let dir = state.join("verify").join("diffs");
        std::fs::create_dir_all(&dir).ok()?;
        let file = dir.join(format!("op-{op}-rolled-back.diff"));
        std::fs::write(&file, whole).ok()?;
        Some(file)
    }

    /// Names the step that failed in the error of a block: its number among
    /// the steps and its command.
    pub(super) fn with_failed_step(&self, error: Error) -> Error {
        let failed = self.with_state(|state| {
            state
                .parts
                .iter()
                .rev()
                .find(|part| part.kind == "step" && !part.ok)
                .cloned()
        });
        let Some(part) = failed else {
            return error;
        };
        let number = part
            .at
            .rsplit_once('[')
            .and_then(|(_, rest)| rest.strip_suffix(']'))
            .and_then(|digits| digits.parse::<u64>().ok());
        let mut error = error;
        if let Some(number) = number {
            error = error.with_detail("step", json!(number));
        }
        if let Some(command) = part.command {
            error = error.with_detail("command", json!(command));
        }
        error
    }

    /// Resolves the directories of the default check from the paths of the
    /// changes; an error when no project holds any of them.
    fn default_check_dirs(&self, paths: &[PathBuf]) -> Result<Vec<PathBuf>> {
        let dirs = project_dirs(self.env.fs.as_ref(), paths);
        if dirs.is_empty() {
            return Err(no_check(paths));
        }
        Ok(dirs)
    }

    /// Before a pipeline applies its effect: finds out whether a `verify`
    /// without `check` can choose a check from the planned changes.
    pub(super) fn verify_gate_of(&self, verify: &BoundStage, planned: &[Change]) -> Result<()> {
        if has_check(verify) {
            return Ok(());
        }
        self.default_check_dirs(&paths_of(planned)).map(drop)
    }

    /// The default check of a single pipeline, run after its effect was
    /// committed; returns the digest of the check.
    pub(super) fn verify_with_project_check(
        &self,
        verify: &BoundStage,
        report: &EffectReport,
    ) -> Result<String> {
        self.run_check(verify, report, &changed_paths(&report.changes))
    }

    /// Before the steps run: finds out whether a check can be chosen, so
    /// that a block without a check fails before it changes anything. The
    /// steps are planned, not applied, to learn their targets; when planning
    /// fails because a step needs the effect of an earlier one, the choice
    /// is left to the end of the run.
    pub(super) fn verify_gate(&self, plan: &'e ConstructPlan, verify: &BoundStage) -> Result<()> {
        if !matches!(check_of(verify), Check::Project) || self.preview {
            return Ok(());
        }
        let ConstructShape::Steps { body, .. } = &plan.shape else {
            return Ok(());
        };
        let probe = self.fork(true)?;
        if probe.run_block(body).is_err() {
            return Ok(());
        }
        let planned = probe.take_state().changes;
        self.default_check_dirs(&changed_paths(&planned)).map(drop)
    }

    /// The summary record of a block with a `verify`.
    fn block_summary(
        &self,
        steps: usize,
        files: usize,
        changes: usize,
        check: String,
        op: Option<i64>,
    ) -> Record {
        let mut record = Record::new(RecordKind::Map)
            .with(
                "steps",
                Value::Int(i64::try_from(steps).unwrap_or(i64::MAX)),
            )
            .with(
                "files",
                Value::Int(i64::try_from(files).unwrap_or(i64::MAX)),
            )
            .with(
                "changes",
                Value::Int(i64::try_from(changes).unwrap_or(i64::MAX)),
            )
            .with("check", Value::Text(check));
        if let Some(op) = op {
            record = record.with("op", Value::Int(op));
        }
        record
    }

    /// In a preview: the plan of the check, which does not run.
    pub(super) fn verify_planned(
        &self,
        plan: &'e ConstructPlan,
        verify: &BoundStage,
        operation: &mut OperationOutcome,
    ) -> Result<()> {
        let ConstructShape::Steps { body, .. } = &plan.shape else {
            return Ok(());
        };
        let changes = operation
            .effect
            .as_ref()
            .map(|report| report.changes.clone())
            .unwrap_or_default();
        let planned = match check_of(verify) {
            Check::Pipeline(_) => "the check pipeline of `verify`".to_owned(),
            Check::Project => {
                let dirs = self.default_check_dirs(&changed_paths(&changes))?;
                let list: Vec<String> = dirs.iter().map(|dir| dir.display().to_string()).collect();
                format!("project.check in {}", list.join(", "))
            }
        };
        let files = changed_paths(&changes).len();
        operation.result = ResultData::from_records(vec![self.block_summary(
            body.len(),
            files,
            changes.len(),
            format!("planned, not run: {planned}"),
            None,
        )]);
        Ok(())
    }

    /// Runs the check after the entry of the block was committed. A check
    /// that fails rolls the entry back and ends the operation with
    /// `E_ROLLED_BACK`; one that passes leaves one summary record as the
    /// result.
    pub(super) fn verify_committed(
        &self,
        plan: &'e ConstructPlan,
        verify: &BoundStage,
        operation: &mut OperationOutcome,
    ) {
        let ConstructShape::Steps { body, .. } = &plan.shape else {
            return;
        };
        let Some(mut report) = operation.effect.take() else {
            return;
        };
        let paths = changed_paths(&report.changes);
        let checked = self.run_check(verify, &report, &paths);
        match checked {
            Ok(digest) => {
                let op = report
                    .handle
                    .as_ref()
                    .and_then(|handle| handle.op)
                    .and_then(|op| i64::try_from(op.0).ok());
                operation.result = ResultData::from_records(vec![self.block_summary(
                    body.len(),
                    paths.len(),
                    report.changes.len(),
                    digest,
                    op,
                )]);
            }
            Err(check) => {
                self.roll_back(&mut report, operation, at_step(check, ExecStep::Verify));
                if let Some(construct) = operation.construct.as_mut() {
                    for part in &mut construct.parts {
                        if part.kind == "step" {
                            part.rolled_back = !part.irreversible;
                        }
                    }
                }
            }
        }
        operation.effect = Some(report);
    }

    /// Runs the check and returns its digest, or the error that fails it.
    fn run_check(
        &self,
        verify: &BoundStage,
        report: &EffectReport,
        paths: &[PathBuf],
    ) -> Result<String> {
        let frame = StageFrame {
            index: 0,
            command: "verify".to_owned(),
            step: ExecStep::Verify,
            demand: Demand::default(),
        };
        // The verdict decides whether the change stands, so the check is
        // always waited for.
        let ctx = self.ctx.for_stage(frame).with_foreground(true);
        let runner = ctx.pipelines()?;
        let max = ctx.limits().max_records;
        match check_of(verify) {
            Check::Pipeline(pipeline) => {
                let input = super::verify_input(&ResultData::default(), report);
                let output = runner.run(pipeline, input.into_input(), &ctx)?;
                let data = ResultData::collect(output.into(), max)?;
                if !crate::stages::check::judges_itself(pipeline)
                    && let Some(error) = crate::stages::check::failed_run(&data.records)
                {
                    return Err(error);
                }
                Ok("check pipeline passed".to_owned())
            }
            Check::Project => {
                let dirs = self.default_check_dirs(paths)?;
                let mut verdicts: Vec<(PathBuf, Verdict)> = Vec::new();
                for dir in dirs {
                    let pipeline = project_check(&dir);
                    let output =
                        runner.run(&pipeline, nurt_contracts::stage::StageInput::none(), &ctx)?;
                    let data = ResultData::collect(output.into(), max)?;
                    let mut verdict = judge(&dir, &data.records);
                    if let Some(error) = verdict.failure.take() {
                        return Err(error);
                    }
                    verdicts.push((dir, verdict));
                }
                if !allows_incomplete(verify)
                    && let Some(error) = incomplete_error(&verdicts)
                {
                    return Err(error);
                }
                let digest: Vec<String> = verdicts
                    .iter()
                    .map(|(_, verdict)| format!("{}: {}", verdict.project, verdict.digest))
                    .collect();
                Ok(format!("project.check passed ({})", digest.join("; ")))
            }
        }
    }
}

/// The error of a block whose check cannot be chosen: no project holds the
/// changed files.
fn no_check(paths: &[PathBuf]) -> Error {
    let shown: Vec<String> = paths
        .iter()
        .take(3)
        .map(|path| path.display().to_string())
        .collect();
    let seen = if shown.is_empty() {
        "the steps change no file".to_owned()
    } else {
        format!("no project file above {}", shown.join(", "))
    };
    Error::new(
        ErrorCode::MissingParam,
        format!("`verify` has no `check` and no check can be chosen: {seen}"),
    )
    .with_stage(ExecStep::Bind)
    .with_fix("verify (project.check \"<project directory>\" commands: {test: [\"<program>\", \"<argument>\"]} wait: forever |> assert all: passed)")
    .with_help("verify")
}

/// Adds the difference of the rolled back changes to the error of a
/// rollback.
pub(super) fn with_difference(error: Error, difference: Option<Difference>) -> Error {
    let Some(difference) = difference else {
        return error;
    };
    let mut detail: serde_json::Map<String, Json> = serde_json::Map::new();
    detail.insert("text".to_owned(), json!(difference.text));
    detail.insert("files".to_owned(), json!(difference.files));
    if let Some(file) = &difference.file {
        detail.insert("file".to_owned(), json!(file.to_string_lossy()));
    }
    error.with_detail("diff", Json::Object(detail))
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests fail by panicking"
)]
mod tests {
    use std::sync::Arc;

    use nurt_testkit::clock::VirtualClock;
    use nurt_testkit::paths::abs_path;
    use nurt_testkit::vfs::{VirtualFs, test_path};

    use super::*;

    /// Creates the virtual file system with the files for the tests.
    fn vfs_with(files: &[&str]) -> VirtualFs {
        let vfs = VirtualFs::new(Arc::new(VirtualClock::new()));
        for file in files {
            let path = test_path(file).unwrap();
            if let Some(parent) = path.parent() {
                vfs.create_dir_all(&parent).unwrap();
            }
            vfs.write_file(&path, b"x").unwrap();
        }
        vfs
    }

    /// Creates the record of a check step with the status for the tests.
    fn step(name: &str, status: &str) -> Record {
        Record::new(RecordKind::CheckStep)
            .with("name", Value::Text(name.to_owned()))
            .with("status", Value::Enum(status.to_owned()))
    }

    /// Creates the record of a skipped step with the reason for the tests.
    fn skipped(name: &str, reason: &str) -> Record {
        step(name, "skipped").with("reason", Value::Text(reason.to_owned()))
    }

    /// Creates the record of a check run for the project for the tests.
    fn run(project: &str) -> Record {
        Record::new(RecordKind::CheckRun).with("project", Value::Text(project.to_owned()))
    }

    /// Covers the case: the project is the nearest directory with a project file.
    #[test]
    fn the_project_is_the_nearest_directory_with_a_project_file() {
        let vfs = vfs_with(&[
            "/work/Cargo.toml",
            "/work/inner/go.mod",
            "/work/inner/src/a.go",
        ]);
        let outer = project_of(&vfs, &abs_path("/work/src/lib.rs"));
        assert_eq!(outer, Some(abs_path("/work")));
        let inner = project_of(&vfs, &abs_path("/work/inner/src/a.go"));
        assert_eq!(inner, Some(abs_path("/work/inner")));
        assert_eq!(project_of(&vfs, &abs_path("/elsewhere/a.txt")), None);
    }

    /// Covers the case: every project is listed once in the order of the paths.
    #[test]
    fn every_project_is_listed_once_in_the_order_of_the_paths() {
        let vfs = vfs_with(&["/a/Cargo.toml", "/b/go.mod"]);
        let paths = ["/b/x.go", "/a/src/y.rs", "/b/z.go", "/c/none.txt"].map(abs_path);
        assert_eq!(project_dirs(&vfs, &paths), [abs_path("/b"), abs_path("/a")]);
    }

    /// Covers the case: a check that cannot be chosen names the fix before any change.
    #[test]
    fn a_check_that_cannot_be_chosen_names_the_fix_before_any_change() {
        let error = no_check(&[PathBuf::from("/loose/a.txt")]);
        assert_eq!(error.code(), ErrorCode::MissingParam);
        assert!(error.message.contains("/loose/a.txt"), "{}", error.message);
        assert!(error.fix.iter().any(|fix| fix.contains("project.check")));
        assert_eq!(no_check(&[]).code(), ErrorCode::MissingParam);
    }

    /// Covers the case: a check with every step passed is a pass.
    #[test]
    fn a_check_with_every_step_passed_is_a_pass() {
        let records = vec![
            run("cargo"),
            step("build", "passed"),
            step("lint", "passed"),
            step("test", "passed").with("detail", Value::Text("118 passed".to_owned())),
        ];
        let verdict = judge(Path::new("/p"), &records);
        assert!(verdict.failure.is_none());
        assert!(verdict.missing.is_empty(), "{:?}", verdict.missing);
        assert_eq!(verdict.project, "cargo");
        assert_eq!(verdict.digest, "build ok · lint ok · test ok 118 passed");
    }

    /// Covers the case: a failed step gives the diagnostics and the rerun program.
    #[test]
    fn a_failed_step_gives_the_diagnostics_and_the_rerun_program() {
        let failed = step("build", "failed")
            .with("detail", Value::Text("3 errors".to_owned()))
            .with(
                "first",
                Value::List(vec![Value::Text(
                    "src/a.rs:12:5  E0308  mismatched types".to_owned(),
                )]),
            );
        let records = vec![
            run("cargo").with(
                "rerun",
                Value::Text("project.check steps: [build]".to_owned()),
            ),
            failed,
            skipped("lint", "after_failure"),
        ];
        let verdict = judge(Path::new("/p"), &records);
        let error = verdict.failure.expect("the build failed");
        assert_eq!(error.code(), ErrorCode::Assert);
        assert!(
            error.message.contains("failed at build: 3 errors"),
            "{}",
            error.message
        );
        assert_eq!(error.fix, ["project.check steps: [build]"]);
        let check = &error.details["check"];
        assert_eq!(check["status"], "failed");
        assert_eq!(check["failed_step"], "build");
        assert_eq!(
            check["diagnostics"][0],
            "src/a.rs:12:5  E0308  mismatched types"
        );
    }

    /// Covers the case: a step that did not run is not a pass.
    #[test]
    fn a_step_that_did_not_run_is_not_a_pass() {
        let records = vec![
            run("cargo").with("hint", Value::Text("install clippy".to_owned())),
            step("build", "passed"),
            skipped("lint", "tool_missing"),
            skipped("test", "no_tests"),
        ];
        let verdict = judge(Path::new("/p"), &records);
        assert!(verdict.failure.is_none());
        assert_eq!(verdict.missing, ["lint: tool_missing", "test: no_tests"]);
        let error = incomplete_error(&[(PathBuf::from("/p"), verdict)]).expect("incomplete");
        assert_eq!(error.code(), ErrorCode::Assert);
        assert!(
            error.message.contains("lint: tool_missing"),
            "{}",
            error.message
        );
        assert!(
            error.message.contains("install clippy"),
            "{}",
            error.message
        );
        assert_eq!(error.details["check"]["status"], "incomplete");
    }

    /// Covers the case: a step that the project does not have is not missing.
    #[test]
    fn a_step_that_the_project_does_not_have_is_not_missing() {
        let records = vec![
            run("node"),
            skipped("build", "no_script"),
            step("lint", "passed"),
            step("test", "passed"),
        ];
        let verdict = judge(Path::new("/p"), &records);
        assert!(verdict.missing.is_empty(), "{:?}", verdict.missing);
        assert!(incomplete_error(&[(PathBuf::from("/p"), verdict)]).is_none());
    }

    /// Covers the case: a check in which nothing ran is incomplete.
    #[test]
    fn a_check_in_which_nothing_ran_is_incomplete() {
        let records = vec![run("python"), skipped("build", "not_planned")];
        let verdict = judge(Path::new("/p"), &records);
        assert_eq!(verdict.missing, ["no step ran"]);
        assert!(
            judge(Path::new("/p"), &[])
                .missing
                .contains(&"no step ran".to_owned())
        );
    }

    /// Covers the case: the default check runs project check without the formatter.
    #[test]
    fn the_default_check_runs_project_check_without_the_formatter() {
        let pipeline = project_check(Path::new("/work"));
        let BoundHead::Stage(stage) = &pipeline.head else {
            panic!("the check starts with a stage");
        };
        assert_eq!(stage.name, "project.check");
        assert_eq!(stage.phase, Phase::Run);
        let steps = stage
            .args
            .iter()
            .find(|arg| arg.name == "steps")
            .expect("steps are given");
        let BoundExpr::List { items } = &steps.value else {
            panic!("steps is a list");
        };
        assert_eq!(items.len(), 3);
        assert!(!items.contains(&BoundExpr::Enum {
            v: "format".to_owned()
        }));
        assert!(stage.args.iter().any(|arg| {
            arg.name == "wait"
                && arg.value
                    == BoundExpr::Enum {
                        v: "forever".to_owned(),
                    }
        }));
    }

    /// Covers the case: a long difference is cut at the end of a line.
    #[test]
    fn a_long_difference_is_cut_at_the_end_of_a_line() {
        let text = "aaaa\nbbbb\ncccc\n";
        assert_eq!(shorten(text, 100), text);
        assert_eq!(shorten(text, 7), "aaaa\n");
        assert_eq!(shorten("abcdefgh", 3), "abc");
    }

    /// Covers the case: the difference is added to the error as a detail.
    #[test]
    fn the_difference_is_added_to_the_error_as_a_detail() {
        let difference = Difference {
            text: "--- /a\n".to_owned(),
            file: Some(PathBuf::from("/state/verify/diffs/op-1-rolled-back.diff")),
            files: 2,
        };
        let error = with_difference(
            Error::new(ErrorCode::RolledBack, "rolled back"),
            Some(difference),
        );
        let diff = &error.details["diff"];
        assert_eq!(diff["text"], "--- /a\n");
        assert_eq!(diff["files"], 2);
        assert_eq!(diff["file"], "/state/verify/diffs/op-1-rolled-back.diff");
        let untouched = with_difference(Error::new(ErrorCode::RolledBack, "rolled back"), None);
        assert!(untouched.details.is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
