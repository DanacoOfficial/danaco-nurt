// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::stage::test::reuse
// Responsibility:   Reuse of a stored run that passed for the same code and the same command (`test.run cache: true`).
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reuse of a stored run that passed for the same code and the same command
//! (`test.run cache: true`).
//!
//! The history of the runs already holds, for every run, the fingerprint of
//! the code before the run and the command. A run that passed is reused when
//! the fingerprint, the directory, the command, the targets and the filter of
//! the new call equal its own, so the tests are not started again. A run with
//! coverage, a run of failed tests only, a run repeated more than once and a
//! run whose fingerprint covers only part of the files is never reused, and
//! neither is a run that did not pass. The call decides to trust the tests as
//! deterministic with respect to the tracked files; the environment and the
//! versions of the tools are not part of the key.

use nurt_contracts::error::Result;
use nurt_contracts::record::TestResult;
use nurt_contracts::stage::{EffectOutcome, ExecCtx, RecordStream, StageOutput};
use nurt_contracts::value::{Record, Value};

use super::launch::{Prepared, Shape, command_for};
use crate::fingerprint;
use crate::iface::{EntryKind, StoredEntry, verify_store};

/// Most stored runs looked at, newest first.
const SEARCH_DEPTH: u32 = 50;

/// Field of the header that names the run that was reused.
const REUSED_FROM: &str = "reused_from";

/// Status of a run that is reused.
const PASSED: &str = "passed";

/// A stored run that answers a call without starting the tests.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Reuse {
    /// Identifier of the stored run.
    pub(super) id: String,
    /// Header of the stored run with the field `reused_from`.
    pub(super) header: Record,
    /// Results of the stored run, shaped for the call.
    pub(super) items: Vec<Record>,
}

impl Reuse {
    /// The stored run as the outcome of a call: the header and the results,
    /// without a process, a new run in the history or a change of the times.
    pub(super) fn into_outcome<'a>(self) -> EffectOutcome<'a> {
        let output = StageOutput::records(RecordStream::from_records(self.items))
            .with_header(self.header);
        EffectOutcome::new(output)
    }
}

/// Finds the stored run that the prepared call can reuse; `None` when the
/// call did not ask for it or no run fits.
///
/// # Errors
///
/// Fails with the error of the history store.
pub(super) fn find(ctx: &ExecCtx, prepared: &Prepared) -> Result<Option<Reuse>> {
    let request = &prepared.request;
    if !request.modes.cache
        || request.coverage
        || !request.only.is_empty()
        || request.modes.repetitions > 1
    {
        return Ok(None);
    }
    let covered = fingerprint::compute(ctx, &request.dir, &ctx.config().run.preimage_exclude).ok();
    let Some(current) = covered.filter(|found| !found.truncated) else {
        return Ok(None);
    };
    let store = verify_store();
    let dir = request.dir.to_string_lossy().into_owned();
    for header in store.list(ctx, EntryKind::TestRun, SEARCH_DEPTH)? {
        let Some(id) = header.get("id").and_then(Value::as_str) else {
            continue;
        };
        let command = command_for(ctx, prepared, id).argv;
        let key = Key {
            dir: &dir,
            command: &command,
            targets: &request.targets,
            filter: request.filter.as_deref(),
            fingerprint: &current.id,
        };
        if !key.fits(&header) {
            continue;
        }
        if let Some(entry) = store.load(ctx, EntryKind::TestRun, id)? {
            return Ok(shaped(entry, request.shape));
        }
    }
    Ok(None)
}

/// What a stored run must have in common with the call.
struct Key<'a> {
    dir: &'a str,
    command: &'a [String],
    targets: &'a [String],
    filter: Option<&'a str>,
    fingerprint: &'a str,
}

impl Key<'_> {
    /// Whether the run of the header passed for the same code and command.
    fn fits(&self, header: &Record) -> bool {
        let texts = |name: &str| -> Vec<String> {
            header
                .get(name)
                .and_then(Value::as_list)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default()
        };
        let passed = header.get("status").and_then(Value::as_str) == Some(PASSED);
        let repeated = header
            .get("repetitions")
            .and_then(Value::as_int)
            .is_some_and(|count| count > 1);
        passed
            && !repeated
            && header.get("coverage").is_none()
            && header.get("retry_of").is_none()
            && header.get("cwd").and_then(Value::as_str) == Some(self.dir)
            && header.get("fingerprint").and_then(Value::as_str) == Some(self.fingerprint)
            && header.get("filter").and_then(Value::as_str) == self.filter
            && texts("targets") == self.targets
            && texts("command") == self.command
    }
}

/// The stored run as the answer of a call: its header with the field
/// `reused_from` and its results shaped by the limits of the call; `None`
/// when a stored result cannot be read.
fn shaped(entry: StoredEntry, shape: Shape) -> Option<Reuse> {
    let results: Vec<TestResult> = entry
        .items
        .iter()
        .map(|record| TestResult::try_from(record.clone()).ok())
        .collect::<Option<_>>()?;
    let items = super::output::shape(&results, shape)
        .into_iter()
        .map(Record::from)
        .collect();
    let mut header = entry.header;
    header.set(REUSED_FROM, Value::Text(entry.id.clone()));
    Some(Reuse {
        id: entry.id,
        header,
        items,
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
