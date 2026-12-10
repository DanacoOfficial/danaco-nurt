// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::stage::analyze_check
// Responsibility:   The `analyze.check` command.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `analyze.check` command.

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::record::{FindingKind, FindingSeverity};
use nurt_contracts::stage::{
    BoundArgs, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageDescriptor, StageImpl, StageInput, StageOutput,
};
use nurt_contracts::value::Record;

use crate::analyze::check::{CheckRequest, perform};
use crate::analyze::scope::{ensure_inside, resolve};
use crate::analyze::tools::no_tool_error;
use crate::analyze::verdict::{FailOn, Filter, select};
use crate::complexity::COMPLEXITY_MAX_DEFAULT;
use crate::iface::{EntryKind, StoredEntry, verify_store};
use crate::progress::Tracker;
use crate::stage::analyze::{bool_arg, count_arg, list_arg, project_dir, severity_arg, text_arg};

/// Default number of findings returned.
const MAX_FINDINGS_DEFAULT: usize = 100;

/// Stage of `analyze.check`.
pub(crate) struct Check;

impl StageImpl for Check {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: "analyze.check".to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

/// Builds the request of the check from the arguments.
fn request(
    args: &BoundArgs,
    dir: std::path::PathBuf,
    paths: Vec<String>,
    begun: std::time::Duration,
) -> Result<CheckRequest> {
    let checks = list_arg(args, "checks");
    let checks = if checks.is_empty() {
        None
    } else {
        let parsed: std::result::Result<Vec<FindingKind>, _> =
            checks.iter().map(|name| name.parse()).collect();
        Some(parsed.map_err(|_| {
            Error::new(ErrorCode::Arg, "unknown check")
                .with_fix("use types, lint, format, complexity or duplication")
        })?)
    };
    let fail_on =
        text_arg(args, "fail_on").map_or(Some(FailOn::Error), |text| FailOn::parse(&text));
    Ok(CheckRequest {
        dir,
        paths,
        changed_only: bool_arg(args, "changed_only", false),
        checks,
        include_tests: bool_arg(args, "include_tests", true),
        complexity_max: u32::try_from(count_arg(
            args,
            "complexity_max",
            COMPLEXITY_MAX_DEFAULT as usize,
        ))
        .unwrap_or(COMPLEXITY_MAX_DEFAULT),
        fail_on: fail_on.ok_or_else(|| {
            Error::new(ErrorCode::Arg, "unknown fail_on value").with_fix("use error or warning")
        })?,
        begun,
    })
}

/// Name of what a run checks, for the key of its history: the checks asked
/// for in the order of the request, or `all`.
fn tool_name(request: &CheckRequest) -> String {
    request.checks.as_ref().map_or_else(
        || "all".to_owned(),
        |kinds| {
            let names: Vec<&str> = kinds.iter().map(|kind| kind.as_str()).collect();
            names.join("+")
        },
    )
}

impl EffectStage for Check {
    /// Plans the effect of the stage.
    fn plan<'a>(
        &'a self,
        _args: &'a BoundArgs,
        _input: StageInput<'a>,
        _ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        Ok(EffectPlan::new())
    }

    /// Applies the planned effect of the stage.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        _plan: EffectPlan,
        _tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let begun = ctx.clock().monotonic();
        let paths = list_arg(args, "path");
        let dir = project_dir(ctx, &paths)?;
        ensure_inside(&dir, &paths)?;
        let request = request(args, dir, paths, begun)?;
        let scope = resolve(ctx, &request.dir, &request.paths, request.changed_only)?;
        let store = verify_store();
        let id = store.next_id(ctx, EntryKind::Analysis)?;
        let tracker = Tracker::start(
            ctx,
            "analyze.check",
            "checks",
            &tool_name(&request),
            &request.dir.to_string_lossy(),
        );
        let outcome = perform(ctx, &request, &scope, &id, Some(&tracker))?;
        if !outcome.no_tool.is_empty() {
            tracker.finish(ctx, false);
            return Err(no_tool_error(&outcome.no_tool));
        }
        tracker.finish(ctx, outcome.analysis.passed);
        let header = Record::from(outcome.analysis.clone());
        store.save(
            ctx,
            EntryKind::Analysis,
            &StoredEntry {
                id,
                header: header.clone(),
                items: outcome.findings.iter().cloned().map(Record::from).collect(),
            },
        )?;
        let filter = Filter {
            min_severity: severity_arg(args, "min_severity", FindingSeverity::Info),
            check: None,
            file: None,
            offset: 0,
            limit: count_arg(args, "max_findings", MAX_FINDINGS_DEFAULT),
        };
        let (page, _) = select(&outcome.findings, &filter);
        let records: Vec<Record> = page.into_iter().cloned().map(Record::from).collect();
        let mut output = StageOutput::records(RecordStream::new(records.into_iter().map(Ok)));
        output.header = Some(header);
        let mut result = EffectOutcome::new(output);
        result.notable = outcome.notes;
        Ok(result)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
