// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::run::pipe::record
// Responsibility:   The `exec` record of a byte pipe.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `exec` record of a byte pipe.
//!
//! The record describes the program whose end is the end of the pipe: its
//! command, process, exit code and signal. The times, the limits that were
//! reached and the use of resources are those of the whole pipe, and `stages`
//! lists every program.

use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::record::{Exec, KilledBy, PipeStage};
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::value::Size;

use super::PipePlan;
use super::engine::{Finished, status};
use super::route::ErrorTarget;
use crate::iface::RunResult;
use crate::jobs::exec_record;
use crate::spawn::record_path;
use crate::stage::run::record::{duration, exit_code, instant, notes, termination_error};

/// The record of a finished pipe with its notes and the error of a program
/// that a limit or the cancellation ended.
pub(super) struct Built {
    /// The record.
    pub(super) exec: Exec,
    /// Notes of the run.
    pub(super) notes: Vec<NotableEntry>,
    /// Error of a program that the console ended.
    pub(super) error: Option<Error>,
}

/// Builds the record of a pipe that ended.
pub(super) fn build(plan: &PipePlan, finished: &Finished) -> Result<Built, Error> {
    let (Some(deciding), Some(run)) = (
        plan.programs.get(finished.deciding),
        finished.stages.get(finished.deciding),
    ) else {
        return Err(Error::new(
            ErrorCode::Internal,
            "the deciding program of a pipe has no record",
        ));
    };
    let result = RunResult {
        pid: run.pid,
        started: run.started,
        end: run.end.clone(),
        output: finished.output.clone(),
        track: finished.track.clone(),
        op: None,
        job: None,
    };
    let mut exec = exec_record(&deciding.request, &result, deciding.info.platform);
    let started = finished
        .stages
        .iter()
        .map(|stage| stage.started)
        .min()
        .unwrap_or(run.started);
    let ended = finished
        .stages
        .iter()
        .map(|stage| stage.end.finished)
        .max()
        .unwrap_or(run.end.finished);
    exec.started = instant(started);
    exec.finished = Some(instant(ended));
    exec.elapsed = duration(ended.saturating_since(started));
    exec.timed_out = finished
        .stages
        .iter()
        .any(|stage| stage.end.killed_by == Some(KilledBy::Timeout));
    exec.stalled = finished
        .stages
        .iter()
        .any(|stage| stage.end.killed_by == Some(KilledBy::Idle));
    exec.cpu_time = Some(duration(
        finished
            .stages
            .iter()
            .map(|stage| stage.end.usage.cpu_time)
            .sum(),
    ));
    // 0 is a size that was not measured; the field is then absent.
    exec.max_rss = finished
        .stages
        .iter()
        .map(|stage| stage.end.usage.max_rss)
        .max()
        .filter(|&bytes| bytes > 0)
        .map(Size::from_bytes);
    exec.env_keys = union(plan.programs.iter().map(|launch| &launch.info.env_keys));
    exec.external_effect = union(
        plan.programs
            .iter()
            .map(|launch| &launch.request.external_effect),
    );
    let platform = deciding.info.platform;
    let last = plan.programs.len() - 1;
    let redirected = |index: usize| -> Option<Vec<nurt_contracts::value::Path>> {
        let mut paths: Vec<_> = Vec::new();
        if index == last {
            paths.extend(plan.redirect.stdout.iter().chain(&plan.redirect.tee));
        }
        if let ErrorTarget::File(path) = &plan.redirect.stderr {
            paths.push(path);
        }
        let paths: Vec<_> = paths
            .into_iter()
            .map(|path| record_path(path, platform))
            .collect();
        (!paths.is_empty()).then_some(paths)
    };
    if let Some(path) = &plan.redirect.stdout {
        if let Some(last_stage) = finished.stages.get(last) {
            exec.stdout_bytes = last_stage.stdout_bytes;
        }
        exec.stdout_file = Some(record_path(path, platform));
        exec.output_file = None;
    }
    if plan.redirect.stderr != ErrorTarget::Capture {
        exec.stderr_bytes = finished.stages.iter().map(|stage| stage.stderr_bytes).sum();
    }
    if let ErrorTarget::File(path) = &plan.redirect.stderr {
        exec.stderr_file = Some(record_path(path, platform));
    }
    exec.stages = Some(
        plan.programs
            .iter()
            .zip(&finished.stages)
            .enumerate()
            .map(|(index, (launch, stage))| PipeStage {
                no: launch.no,
                command: launch.info.command.clone(),
                program: record_path(&launch.info.program, launch.info.platform),
                pid: u64::from(stage.pid),
                exit_code: exit_code(&stage.end),
                status: status(&stage.end),
                elapsed: duration(stage.end.finished.saturating_since(stage.started)),
                signal: stage.end.signal,
                killed_by: stage.end.killed_by,
                stdout_bytes: stage.stdout_bytes,
                stderr_bytes: stage.stderr_bytes,
                input_closed_early: stage.end.stdin_closed_early.then_some(true),
                redirected: redirected(index),
            })
            .collect(),
    );
    exec.pipe_status = Some(
        finished
            .stages
            .iter()
            .map(|stage| status(&stage.end))
            .collect(),
    );
    let error = plan
        .programs
        .iter()
        .zip(&finished.stages)
        .find_map(|(launch, stage)| termination_error(&launch.info, &stage.end, &exec));
    let mut run_notes = notes(&result, &deciding.request.view);
    run_notes.extend(
        plan.programs
            .iter()
            .zip(&finished.stages)
            .enumerate()
            .filter_map(|(index, (launch, stage))| {
                let code = status(&stage.end);
                (index != finished.deciding && code != 0).then(|| {
                    let mut note = NotableEntry::new(Notable::ExitNonzero);
                    note.count = u64::try_from(code).ok();
                    note.detail = Some(format!(
                        "program {} of the pipe (`{}`) ended with status {code}",
                        launch.no,
                        launch.info.command.first().map_or("", String::as_str)
                    ));
                    note
                })
            }),
    );
    Ok(Built {
        notes: run_notes,
        exec,
        error,
    })
}

/// Distinct texts of several lists, in order of first appearance; `None`
/// when there are none.
fn union<'a>(lists: impl Iterator<Item = &'a Vec<String>>) -> Option<Vec<String>> {
    let mut all: Vec<String> = Vec::new();
    for item in lists.flatten() {
        if !all.contains(item) {
            all.push(item.clone());
        }
    }
    (!all.is_empty()).then_some(all)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
