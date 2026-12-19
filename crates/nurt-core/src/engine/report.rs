// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::engine::report
// Responsibility:   Building of the report and the response of a request from the outcome of its execution
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Configuration that binds the program of a request.
///
/// The call parameter `base` of the request replaces `scope.base` of the
/// configuration, so relative paths of the program resolve against it.
pub(crate) fn request_config(prepared: &Prepared) -> Cow<'_, Config> {
    let config = prepared.config.config();
    match prepared.options.base.as_deref() {
        Some(base) if config.scope.base.as_deref() != Some(base) => {
            let mut copy = config.clone();
            copy.scope.base = Some(base.to_owned());
            Cow::Owned(copy)
        }
        _ => Cow::Borrowed(config),
    }
}

/// Options of a request with every default of the envelope and the
/// configuration applied.
pub(super) fn effective_options(
    options: &RequestOptions,
    config: &Config,
    session: Option<&SessionId>,
) -> RequestOptions {
    RequestOptions {
        preview: Some(options.preview()),
        approve: options.approve,
        base: options.base.clone().or_else(|| config.scope.base.clone()),
        limit: Some(options.limit()),
        fields: options.fields.clone(),
        format: Some(options.format()),
        verbosity: Some(options.verbosity()),
        diff: Some(options.diff()),
        diff_context: Some(options.diff_context()),
        max_chars: Some(options.max_chars()),
        budget_chars: options.budget_chars,
        save_to: options.save_to.clone(),
        timeout: Some(
            options
                .timeout
                .clone()
                .unwrap_or_else(|| DEFAULT_TIMEOUT.to_owned()),
        ),
        session: session.map(|id| id.as_str().to_owned()),
        language: Some(options.language.unwrap_or_else(|| language_of(config))),
        script: Some(options.script()),
        privilege: Some(options.privilege.unwrap_or(config.privilege.default)),
        as_user: options.as_user.clone(),
        trace: Some(options.trace()),
        answer: options.answer(),
    }
}

/// Returns the language of the output.
pub(super) fn language_of(config: &Config) -> Language {
    match config.output.language {
        ConfigLanguage::Pl => Language::Pl,
        _ => Language::En,
    }
}

/// Returns the kind of the input of the request.
pub(crate) fn input_kind(request: &Request) -> &'static str {
    if request.cursor.is_some() && request.program.is_none() && request.ast.is_none() {
        PAGE_KIND
    } else if request.accept.is_some() && request.program.is_none() && request.ast.is_none() {
        ACCEPT_KIND
    } else {
        PROGRAM_KIND
    }
}

/// Report kind of a program and whether it changes targets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ProgramKind {
    pub(super) kind: String,
    pub(super) changing: bool,
}

impl ProgramKind {
    /// Kind of a request whose program is not bound: `program`, `accept` or
    /// `page`.
    pub(super) fn input(request: &Request) -> Self {
        Self {
            kind: input_kind(request).to_owned(),
            changing: false,
        }
    }

    /// Kind of a bound program: its last effect command, or the source
    /// command of its first pipeline.
    pub(super) fn of(bound: &BoundDocument) -> Self {
        let (kind, changing) = kind_of(bound);
        Self { kind, changing }
    }
}

/// Last effect command of a bound program, or the source command of its
/// first pipeline, and whether the program has an effect command.
pub(super) fn kind_of(bound: &BoundDocument) -> (String, bool) {
    let mut pipelines = Vec::new();
    let mut construct = None;
    collect_pipelines(&bound.program.statements, &mut pipelines, &mut construct);
    let mut source = None;
    let mut effect = None;
    let mut calls = false;
    for pipeline in pipelines {
        let head = match &pipeline.head {
            BoundHead::Stage(stage) => Some(stage),
            BoundHead::Call(call) => {
                calls = true;
                source = Some(call.name.clone());
                None
            }
            _ => None,
        };
        // The result of a program that only reads comes from its last
        // pipeline, so that pipeline names the report.
        if let Some(stage) = head {
            source = Some(stage.name.clone());
        }
        if let Some(stage) = head
            .into_iter()
            .chain(&pipeline.stages)
            .rev()
            .find(|stage| stage.phase.is_effect())
        {
            effect = Some(stage.name.clone());
        }
    }
    if let Some((name, changes)) = construct {
        return (name.to_owned(), changes || effect.is_some());
    }
    let changing = effect.is_some() || (calls && statements_change(&bound.program.statements));
    let kind = effect.or(source).unwrap_or_else(|| PROGRAM_KIND.to_owned());
    (kind, changing)
}

/// The pipelines at the top of a program and the first control construct
/// with its name and whether it changes the world.
pub(super) fn collect_pipelines<'b>(
    statements: &'b [BoundStatement],
    pipelines: &mut Vec<&'b BoundPipeline>,
    construct: &mut Option<(&'static str, bool)>,
) {
    for statement in statements {
        let name = match statement {
            BoundStatement::Pipeline(pipeline) => {
                pipelines.push(pipeline);
                continue;
            }
            BoundStatement::Let(binding) => {
                pipelines.push(&binding.value);
                continue;
            }
            BoundStatement::When(_) => "when",
            BoundStatement::Each(_) => "each",
            BoundStatement::Repeat(_) => "repeat",
            BoundStatement::While(_) => "while",
            BoundStatement::Steps(_) => "steps",
            BoundStatement::Chain(_) => "chain",
            BoundStatement::Try(_) => "try",
            BoundStatement::With(_) => "with",
            BoundStatement::OnExit(_) => "on_exit",
            BoundStatement::OnSignal(_) => "on_signal",
            _ => continue,
        };
        if construct.is_none() {
            *construct = Some((name, statements_change(std::slice::from_ref(statement))));
        }
    }
}

/// Whether a stage of the statements, nested ones included, changes the world
/// or runs a program.
pub(super) fn statements_change(statements: &[BoundStatement]) -> bool {
    statements.iter().any(|statement| match statement {
        BoundStatement::Pipeline(pipeline) => pipeline_changes(pipeline),
        BoundStatement::Let(binding) => pipeline_changes(&binding.value),
        BoundStatement::When(construct) => {
            construct
                .branches
                .iter()
                .any(|branch| statements_change(&branch.body))
                || construct
                    .otherwise
                    .as_deref()
                    .is_some_and(statements_change)
        }
        BoundStatement::Each(construct) => statements_change(&construct.body),
        BoundStatement::Repeat(construct) => statements_change(&construct.body),
        BoundStatement::While(construct) => statements_change(&construct.body),
        BoundStatement::Steps(construct) => statements_change(&construct.body),
        BoundStatement::Define(construct) => statements_change(&construct.body),
        BoundStatement::Chain(construct) => statements_change(&construct.items),
        BoundStatement::With(construct) => statements_change(&construct.body),
        BoundStatement::OnExit(construct) => statements_change(&construct.body),
        BoundStatement::OnSignal(construct) => statements_change(&construct.body),
        BoundStatement::Try(construct) => {
            statements_change(&construct.body)
                || construct
                    .on_error
                    .as_ref()
                    .is_some_and(|handler| statements_change(&handler.body))
                || construct.finally.as_deref().is_some_and(statements_change)
        }
        _ => false,
    })
}

/// Reports whether the pipeline changes anything.
pub(super) fn pipeline_changes(pipeline: &BoundPipeline) -> bool {
    let head = match &pipeline.head {
        BoundHead::Stage(stage) => Some(stage),
        _ => None,
    };
    head.into_iter()
        .chain(&pipeline.stages)
        .any(|stage| stage.phase.is_effect())
}

/// Number of pipelines of a bound program that have an effect stage.
pub(super) fn effect_pipelines(bound: &BoundDocument) -> usize {
    bound
        .program
        .statements
        .iter()
        .filter_map(|statement| match statement {
            BoundStatement::Pipeline(pipeline) => Some(pipeline),
            _ => None,
        })
        .filter(|pipeline| {
            let head = match &pipeline.head {
                BoundHead::Stage(stage) => Some(stage),
                _ => None,
            };
            head.into_iter()
                .chain(&pipeline.stages)
                .any(|stage| stage.phase.is_effect())
        })
        .count()
}

/// Effect kind of the last effect command of a bound program.
pub(super) fn effect_kind_of(bound: &BoundDocument) -> Option<EffectKind> {
    let mut pipelines = Vec::new();
    nested_pipelines(&bound.program.statements, &mut pipelines);
    pipelines
        .into_iter()
        .filter_map(|pipeline| {
            let head = match &pipeline.head {
                BoundHead::Stage(stage) => Some(stage),
                _ => None,
            };
            head.into_iter()
                .chain(&pipeline.stages)
                .rev()
                .find(|stage| stage.phase.is_effect())
                .map(|stage| stage.effect)
        })
        .next_back()
}

/// Every pipeline of the statements in program order, those inside control
/// constructs and function bodies included.
pub(crate) fn nested_pipelines<'b>(
    statements: &'b [BoundStatement],
    found: &mut Vec<&'b BoundPipeline>,
) {
    for statement in statements {
        match statement {
            BoundStatement::Pipeline(pipeline) => found.push(pipeline),
            BoundStatement::Let(binding) => found.push(&binding.value),
            BoundStatement::When(construct) => {
                for branch in &construct.branches {
                    nested_pipelines(&branch.body, found);
                }
                if let Some(body) = &construct.otherwise {
                    nested_pipelines(body, found);
                }
            }
            BoundStatement::Each(construct) => nested_pipelines(&construct.body, found),
            BoundStatement::Repeat(construct) => nested_pipelines(&construct.body, found),
            BoundStatement::While(construct) => nested_pipelines(&construct.body, found),
            BoundStatement::Steps(construct) => nested_pipelines(&construct.body, found),
            BoundStatement::Define(construct) => nested_pipelines(&construct.body, found),
            BoundStatement::Chain(construct) => nested_pipelines(&construct.items, found),
            BoundStatement::With(construct) => nested_pipelines(&construct.body, found),
            BoundStatement::OnExit(construct) => nested_pipelines(&construct.body, found),
            BoundStatement::OnSignal(construct) => nested_pipelines(&construct.body, found),
            BoundStatement::Try(construct) => {
                nested_pipelines(&construct.body, found);
                if let Some(handler) = &construct.on_error {
                    nested_pipelines(&handler.body, found);
                }
                if let Some(body) = &construct.finally {
                    nested_pipelines(body, found);
                }
            }
            _ => {}
        }
    }
}

/// Inputs of one program execution.
pub(super) struct Run<'a> {
    pub(super) sink: Arc<ContinuationSink>,
    pub(super) resume: Option<ResumeOverride>,
    pub(super) compiled: &'a Compiled,
    pub(super) prepared: &'a Prepared,
    pub(super) kind: &'a ProgramKind,
    pub(super) reports: &'a ReportContext,
    pub(super) cancel: &'a CancelToken,
    pub(super) events: Option<Arc<dyn EventSink>>,
    pub(super) started: Duration,
    /// The text the positions of the program refer to, for the trace.
    pub(super) text: Option<&'a str>,
}

/// Converts the duration to milliseconds.
pub(super) fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// Durations of the execution steps: reading, planning and applying the
/// effect. The steps `check` and `after` count as reading and `verify` as
/// applying.
pub(super) fn timing_of(outcome: &Outcome) -> Timing {
    let mut timing = Timing::default();
    for step in outcome.operations.iter().flat_map(|op| &op.timings) {
        let slot = match step.step {
            ExecStep::Read | ExecStep::Check | ExecStep::After => &mut timing.read_ms,
            ExecStep::Plan => &mut timing.plan_ms,
            ExecStep::Apply | ExecStep::Verify => &mut timing.apply_ms,
            _ => continue,
        };
        *slot = Some(slot.unwrap_or(0) + millis(step.elapsed));
    }
    timing
}

/// Page of records of a result: the records, or a single value as one `row`
/// record with the field `value`.
pub(super) fn records_page(
    result: &ResultData,
    skip: &[RecordKind],
    empty_kind: Option<RecordKind>,
) -> Option<RecordsPage> {
    let rows: Vec<Record> = match &result.value {
        Some(value) => vec![Record::new(RecordKind::Row).with("value", value.clone())],
        None => result
            .records
            .iter()
            .filter(|record| !skip.contains(&record.kind))
            .cloned()
            .collect(),
    };
    if rows.is_empty() && !skip.is_empty() && result.header.is_none() {
        return None;
    }
    let record_type = result
        .header
        .as_ref()
        .or_else(|| rows.first())
        .map(|record| record.kind)
        .or(empty_kind)
        .unwrap_or(RecordKind::Entry);
    Some(RecordsPage {
        record_type,
        matched: Some(rows.len() as u64),
        header: result.header.clone(),
        rows,
    })
}

/// Kind of the records of an empty result of a program with one pipeline:
/// the first record kind that the catalog gives as the output of the last
/// stage, which is its main output (`search` lists `match` before `entry`).
/// A stage that passes on the records of its input (`filter`, `sort`) takes
/// the kind of the stage before it. A program with several statements, or a
/// stage whose first output is neither a record kind nor its input, gives
/// `None`.
pub(super) fn empty_record_kind(registry: &Registry, bound: &BoundDocument) -> Option<RecordKind> {
    use nurt_contracts::spec::IoSpec;
    let [BoundStatement::Pipeline(pipeline)] = bound.program.statements.as_slice() else {
        return None;
    };
    let head = match &pipeline.head {
        BoundHead::Stage(stage) => Some(stage),
        _ => None,
    };
    for stage in head.into_iter().chain(&pipeline.stages).rev() {
        match registry.command(&stage.name)?.output.first()? {
            IoSpec::Record(name) => {
                return serde_json::from_value(serde_json::Value::String(name.clone())).ok();
            }
            IoSpec::Same => {}
            _ => return None,
        }
    }
    None
}

/// Kind and effect of every pipeline of a bound program, in program order.
pub(super) fn pipeline_kinds(bound: &BoundDocument) -> Vec<ProgramKind> {
    bound
        .program
        .statements
        .iter()
        .filter_map(|statement| match statement {
            BoundStatement::Pipeline(pipeline) => {
                let head = match &pipeline.head {
                    BoundHead::Stage(stage) => Some(stage),
                    _ => None,
                };
                let effect = head
                    .into_iter()
                    .chain(&pipeline.stages)
                    .rev()
                    .find(|stage| stage.phase.is_effect())
                    .map(|stage| stage.name.clone());
                let changing = effect.is_some();
                let kind = effect
                    .or_else(|| head.map(|stage| stage.name.clone()))
                    .unwrap_or_else(|| PROGRAM_KIND.to_owned());
                Some(ProgramKind { kind, changing })
            }
            _ => None,
        })
        .collect()
}

/// Attaches the reports of the pipelines of a script to the response and
/// replaces the text of the program by the text of its pipelines, one result
/// each in the order of the source, followed by the lines that concern the
/// program as a whole (see [`program_lines`]).
pub(super) fn attach_pipelines(
    response: &mut Response,
    pipelines: &[Report],
    options: &RequestOptions,
) {
    let mut blocks: Vec<String> = Vec::new();
    for report in pipelines {
        let part = respond_with(report, options);
        if let Some(extra) = part.rendered {
            blocks.push(extra.text);
        }
        response.reports.push(part.report);
    }
    if let Some(rendered) = response.rendered.as_mut()
        && !blocks.is_empty()
    {
        let program = program_lines(&rendered.text);
        if !program.is_empty() {
            blocks.push(program);
        }
        rendered.text = blocks.join("\n");
    }
}

/// Lines of the text of a script that belong to the program and to none of
/// its pipelines: the corrections, the program that ran, the defaulted
/// parameters and the timing. The verdict line, the notable and the
/// irreversible effects of the operations are written with their own
/// pipelines, so the program does not give a result of its own.
pub(super) fn program_lines(text: &str) -> String {
    const OWN: [&str; 4] = ["corrected:", "ran:", "defaulted ", "timing "];
    let mut kept: Vec<&str> = Vec::new();
    let mut listing = false;
    for line in text.lines() {
        let heads = OWN.iter().any(|head| line.starts_with(head));
        let continued = listing && line.starts_with(' ');
        listing = line.starts_with("corrected:") || continued;
        if heads || continued {
            kept.push(line);
        }
    }
    kept.join("\n")
}

/// Report of one pipeline of a script, with its own kind, status, error and
/// records.
pub(super) fn pipeline_report(
    ctx: &ReportContext,
    program: &ProgramKind,
    operation: OperationOutcome,
) -> Result<Report, Error> {
    let status = operation.status;
    let error = operation.error.clone();
    let index = operation.index;
    let mut builder = if program.changing {
        ReportBuilder::changing(ctx, program.kind.clone(), status)
    } else {
        ReportBuilder::reading(ctx, program.kind.clone(), status)
    };
    builder = add_operation(builder, operation, Some(index), status, None);
    if let Some(error) = error {
        builder = builder.error(error);
    }
    builder.build().map_err(|violation| {
        Error::new(
            ErrorCode::Internal,
            format!("the report of a pipeline breaks a rule of the format: {violation}"),
        )
    })
}

/// Reports of the pipelines of a script with several operations, in the order
/// of the source; empty for a program with a single operation.
fn pipeline_reports(
    ctx: &ReportContext,
    program: &ProgramKind,
    compiled: &Compiled,
    operations: &[OperationOutcome],
) -> Result<Vec<Report>, Error> {
    if operations.len() < 2 {
        return Ok(Vec::new());
    }
    let kinds = pipeline_kinds(&compiled.bound);
    operations
        .iter()
        .map(|operation| {
            let own = kinds.get(operation.index as usize).unwrap_or(program);
            pipeline_report(ctx, own, operation.clone())
        })
        .collect()
}

/// Adds to the report what the compiled program states: its effect, the
/// corrections with the program that ran, and the hash of its tree.
fn with_compiled<'c>(mut builder: ReportBuilder<'c>, compiled: &Compiled) -> ReportBuilder<'c> {
    if let Some(effect) = effect_kind_of(&compiled.bound) {
        builder = builder.effect(effect);
    }
    if !compiled.corrections.is_empty() {
        builder = builder.corrections(compiled.corrections.clone());
    }
    if let Some(ran) = &compiled.ran {
        builder = builder.ran(ran.clone());
    }
    if let Some(hash) = &compiled.ast_hash {
        builder = builder.ast_hash(hash.clone());
    }
    builder
}

/// Adds the operations of the program to the report: what belongs to the
/// program as a whole, and the job of an operation that continued in the
/// background, for a script with several pipelines; the records of the
/// operation otherwise. The parts of the constructs follow the operations.
fn with_operations<'c>(
    mut builder: ReportBuilder<'c>,
    operations: Vec<OperationOutcome>,
    several: bool,
    status: ReportStatus,
    empty_kind: Option<RecordKind>,
) -> ReportBuilder<'c> {
    let last = operations
        .last()
        .map(|operation| operation.index)
        .filter(|_| !several);
    let parts: Vec<ReportPart> = operations
        .iter()
        .filter_map(|operation| operation.construct.as_ref())
        .flat_map(|construct| construct.parts.clone())
        .collect();
    for operation in operations {
        builder = if several {
            let job = background_job(&operation, status);
            let shared = add_shared_operation(builder, operation);
            match job {
                Some(job) => shared.job(job),
                None => shared,
            }
        } else {
            add_operation(builder, operation, last, status, empty_kind)
        };
    }
    if parts.is_empty() {
        builder
    } else {
        builder.parts(parts)
    }
}

/// Report of an executed program: the changes, notable and irreversible
/// effects of every operation, the error that ended the execution and, for
/// a program with a single operation, its records. A script with several
/// operations yields the report of the program without records and one
/// report per pipeline, in order, each with the records of its own pipeline.
pub(super) fn report_of(
    ctx: &ReportContext,
    program: &ProgramKind,
    compiled: &Compiled,
    outcome: Outcome,
    timing: Option<Timing>,
    text: Option<&str>,
    empty_kind: Option<RecordKind>,
) -> Result<(Report, Vec<Report>), Error> {
    let Outcome {
        status,
        error,
        operations,
        exit,
        trace,
        ..
    } = outcome;
    let pipelines = pipeline_reports(ctx, program, compiled, &operations)?;
    let several = !pipelines.is_empty();
    let builder = if program.changing {
        ReportBuilder::changing(ctx, program.kind.clone(), status)
    } else {
        ReportBuilder::reading(ctx, program.kind.clone(), status)
    };
    let mut builder = with_operations(
        with_compiled(builder, compiled),
        operations,
        several,
        status,
        empty_kind,
    );
    if let Some(error) = error {
        builder = builder.error(error);
    }
    if let Some(code) = exit {
        builder = builder.exit(code);
    }
    if !trace.is_empty() {
        builder = builder.trace(trace_lines(&trace, text));
    }
    if let Some(timing) = timing {
        builder = builder.timing(timing);
    }
    let mut report = builder.build().map_err(|violation| {
        Error::new(
            ErrorCode::Internal,
            format!("the report of the program breaks a rule of the format: {violation}"),
        )
    })?;
    report.projected = !several && ends_in_select(&compiled.bound);
    Ok((report, pipelines))
}

/// The lines of the trace of an execution: `+` once more for every enclosing
/// block, the line of the statement and, for the start of a statement, its
/// first line as written, for a decision the note of the executor.
pub(super) fn trace_lines(entries: &[TraceEntry], text: Option<&str>) -> Vec<String> {
    let source: Vec<&str> = text.map(|text| text.lines().collect()).unwrap_or_default();
    entries
        .iter()
        .map(|entry| {
            let marks = "+".repeat(entry.depth as usize + 1);
            let shown = match &entry.note {
                Some(note) => note.clone(),
                None => source
                    .get((entry.line as usize).saturating_sub(1))
                    .map_or_else(String::new, |line| line.trim().to_owned()),
            };
            format!("{marks} L{}  {shown}", entry.line)
                .trim_end()
                .to_owned()
        })
        .collect()
}

/// Whether the last pipeline of a bound program has a `select` stage, so its
/// records hold exactly the fields the program named.
pub(super) fn ends_in_select(bound: &BoundDocument) -> bool {
    bound
        .program
        .statements
        .iter()
        .rev()
        .find_map(|statement| match statement {
            BoundStatement::Pipeline(pipeline) => Some(pipeline),
            _ => None,
        })
        .is_some_and(|pipeline| pipeline.stages.iter().any(|stage| stage.name == "select"))
}

/// The record of the job of an operation that continued in the background,
/// when the report of the program has the status `running`: a script that ends
/// in a program that moved to the background names its job in the report of the
/// program, as the report of a single pipeline does.
pub(super) fn background_job(operation: &OperationOutcome, status: ReportStatus) -> Option<Record> {
    if status != ReportStatus::Running || operation.status != ReportStatus::Running {
        return None;
    }
    operation
        .result
        .records
        .iter()
        .find(|record| record.kind == RecordKind::Job)
        .cloned()
}

/// Adds to the report of a script with several pipelines what belongs to the
/// program as a whole: the notable and irreversible effects of the
/// operations and the number of their targets. The changes, the operation
/// number and the records belong to the report of their own pipeline and are
/// not repeated here; the number of targets is, so that the report of the
/// program says `nothing_matched` only when no operation selected a target.
pub(super) fn add_shared_operation<'c>(
    builder: ReportBuilder<'c>,
    operation: OperationOutcome,
) -> ReportBuilder<'c> {
    let builder = if lists_targets(&operation) {
        let paths: BTreeSet<String> = operation
            .effect
            .iter()
            .flat_map(|effect| &effect.changes)
            .map(|facts| facts.change.path.to_string())
            .collect();
        builder.stated_targets(paths.len() as u64)
    } else {
        builder
            .lists_targets(false)
            .stated_targets(stated_targets(&operation))
    };
    let OperationOutcome {
        effect, notable, ..
    } = operation;
    let builder = builder.notes(notable);
    match effect {
        Some(effect) => builder
            .notes(effect.notable)
            .irreversible_entries(effect.irreversible),
        None => builder,
    }
}

/// Whether the effect of an operation has a list of targets, so that an
/// empty list is worth a `nothing_matched`.
///
/// A command that selects targets lists them as changes, or states their
/// number in its `effect` record. A command whose `effect` record states no
/// number (`git.fetch`), or states a number above zero without changes
/// (`suspend`, `stop`, `trash.purge`), acts on something that is not a list
/// of paths or records it could have missed, and the report does not say that
/// nothing matched. An operation without an `effect` record keeps the rule of
/// the report: no changes, no targets. An operation whose result opens with an
/// `analysis` header (`analyze.check`) only reads the project: it changes
/// nothing, so it has no targets to miss.
pub(super) fn lists_targets(operation: &OperationOutcome) -> bool {
    if operation
        .result
        .header
        .as_ref()
        .is_some_and(|header| header.kind == RecordKind::Analysis)
    {
        return false;
    }
    let Some(effect) = &operation.effect else {
        return true;
    };
    // An exchange with the network (`ws.connect`, `net.tcp`, `net.udp`,
    // `http.serve`) returns what it received as records of its own kind and
    // changes no listed target: its records are its outcome, not a selection
    // that came out empty.
    let exchanged = effect.changes.is_empty()
        && !operation.result.records.is_empty()
        && operation
            .result
            .records
            .iter()
            .all(|record| record.kind == RecordKind::Map);
    if exchanged {
        return false;
    }
    targets_listed(
        !effect.changes.is_empty(),
        effect.preview.iter().chain(&operation.result.records),
    )
}

/// The number of targets that the `effect` records of an operation state
/// when the operation lists no changes: the entries that `trash.pin` pinned,
/// the processes that `suspend` stopped. The report counts them as targets.
///
/// The planned records of the preview and the records of the result describe
/// the same targets, so they are not added up: the result counts when it has
/// `effect` records with the field `targets`, the preview otherwise.
pub(super) fn stated_targets(operation: &OperationOutcome) -> u64 {
    let stated = |records: &mut dyn Iterator<Item = &Record>| -> Option<u64> {
        let mut total: Option<u64> = None;
        for record in records.filter(|record| record.kind == RecordKind::Effect) {
            if let Some(Value::Int(number)) = record.get("targets") {
                let number = u64::try_from(*number).unwrap_or(0);
                total = Some(total.unwrap_or(0).saturating_add(number));
            }
        }
        total
    };
    stated(&mut operation.result.records.iter())
        .or_else(|| {
            stated(
                &mut operation
                    .effect
                    .iter()
                    .flat_map(|effect| effect.preview.iter()),
            )
        })
        .unwrap_or(0)
}

/// [`lists_targets`] for an effect with or without changes and the records
/// that describe it.
pub(super) fn targets_listed<'r>(
    has_changes: bool,
    records: impl Iterator<Item = &'r Record>,
) -> bool {
    if has_changes {
        return true;
    }
    let mut stated = false;
    let mut count: Option<u64> = None;
    for record in records {
        // `trash.limits` without limits reports the state of the log: it
        // selects nothing, so an empty selection is not its outcome.
        if record.kind == RecordKind::LogState {
            return false;
        }
        if record.kind != RecordKind::Effect {
            continue;
        }
        stated = true;
        if let Some(Value::Int(number)) = record.get("targets") {
            let number = u64::try_from(*number).unwrap_or(0);
            count = Some(count.unwrap_or(0).saturating_add(number));
        }
    }
    !stated || count == Some(0)
}

/// Number of the entry that `undo` or `redo` recorded inside the log
/// store, which is the field `op` of their `effect` record. The other commands
/// record their entry through the transaction of the executor and have a
/// handle with the number.
pub(super) fn recorded_op(records: &[Record]) -> Option<u64> {
    records
        .iter()
        .filter(|record| record.kind == RecordKind::Effect)
        .find_map(|record| {
            let named = matches!(
                record.get("kind"),
                Some(Value::Text(kind)) if kind == "undo" || kind == "redo"
            );
            match record.get("op") {
                Some(Value::Int(op)) if named => u64::try_from(*op).ok(),
                _ => None,
            }
        })
}

/// Number of the entry that a run recorded on its own, which is the field
/// `op` of its `exec` record. A run that is not joined to the transaction of
/// the executor keeps its changes in an entry of its own, and the handle of
/// the executor then names no entry.
pub(super) fn run_op(records: &[Record]) -> Option<u64> {
    records
        .iter()
        .filter(|record| record.kind == RecordKind::Exec)
        .find_map(|record| match record.get("op") {
            Some(Value::Int(op)) => u64::try_from(*op).ok(),
            _ => None,
        })
}

/// Counter of an `effect` record that states how many edits an engine made.
pub(super) fn engine_counter(records: &[Record], name: &str) -> Option<u64> {
    records
        .iter()
        .filter(|record| record.kind == RecordKind::Effect)
        .find_map(|record| match record.get("summary") {
            Some(Value::Map(counters)) => match counters.get(name) {
                Some(Value::Int(count)) => u64::try_from(*count).ok(),
                _ => None,
            },
            _ => None,
        })
}

/// Hands the counters `lsp_edits` and `syntax_edits` of the `effect` record
/// of an operation to the report, which names the engine in its first line.
pub(super) fn with_engine_edits<'c>(
    builder: ReportBuilder<'c>,
    records: &[Record],
) -> ReportBuilder<'c> {
    let lsp = engine_counter(records, "lsp_edits");
    let syntax = engine_counter(records, "syntax_edits");
    if lsp.is_none() && syntax.is_none() {
        return builder;
    }
    builder.engine_edits(lsp, syntax)
}

/// Adds the effect of an operation to the report: its notes, the irreversible entries, the changes (unless the effect was not applied and the program failed), the number of the log operation and, for the last operation, the records of the effect. With `rows` the programs that ran are rows of the records and none of them is the `exec` of the report.
fn add_effect<'c>(
    mut builder: ReportBuilder<'c>,
    effect: nurt_exec::EffectReport,
    result: &ResultData,
    status: ReportStatus,
    is_last: bool,
    rows: bool,
) -> ReportBuilder<'c> {
    let undone =
        matches!(status, ReportStatus::Failed | ReportStatus::RolledBack) && !effect.applied;
    // The operation of an effect that a failed verification rolled back is
    // closed: it has no number to undo.
    let rolled_back = status == ReportStatus::RolledBack && !effect.applied;
    builder = builder
        .notes(effect.notable)
        .irreversible_entries(effect.irreversible);
    if !undone {
        builder = add_changes(builder, effect.changes);
    }
    if rolled_back {
        // No operation number.
    } else if let Some(op) = effect.handle.as_ref().and_then(|handle| handle.op) {
        builder = builder.op(op.0);
    } else if let Some(op) = recorded_op(&result.records) {
        builder = builder.op(op);
    } else if let Some(op) = run_op(&result.records) {
        builder = builder.op(op);
    }
    if is_last {
        builder = add_effect_records(builder, &result.records, rows);
    }
    builder
}

/// Adds the changes of an effect to the report, with the directory that a deletion of files names as its scope.
fn add_changes<'c>(
    mut builder: ReportBuilder<'c>,
    changes: Vec<nurt_exec::ChangeFacts>,
) -> ReportBuilder<'c> {
    if let Some(scope) = deletion_scope(
        changes
            .iter()
            .filter(|facts| {
                facts.change.action == ChangeAction::Delete
                    && facts.entry == Some(nurt_contracts::fs::FileKind::File)
            })
            .map(|facts| facts.change.path.as_str()),
    ) {
        builder = builder.scope_directory(scope);
    }
    builder.changes(changes.into_iter().map(|facts| {
        let target = TargetChange::observed(facts.change, facts.entry, facts.replaced_existing);
        match facts.inside {
            Some((files, directories)) => target.with_content(files, directories),
            None => target,
        }
    }))
}

/// Adds the records of the last operation that the first line of the report states: the program that ran (unless the programs are `rows` of the records), the job, and the effect of a repository operation (the move of the head, the conflicts left).
fn add_effect_records<'c>(
    mut builder: ReportBuilder<'c>,
    records: &[Record],
    rows: bool,
) -> ReportBuilder<'c> {
    let one_program = !rows;
    for record in records {
        builder = match record.kind {
            RecordKind::Exec if one_program => builder.exec(record.clone()),
            RecordKind::Job => builder.job(record.clone()),
            RecordKind::Effect => match record.get("git") {
                Some(Value::Record(git)) => builder.git(git.clone()),
                _ => match preview_conflicts(record) {
                    Some(entry) => builder.notes(vec![entry]),
                    None => builder,
                },
            },
            _ => builder,
        };
    }
    builder
}

/// Adds an operation to the report. The changes of an effect that was not
/// applied are a plan: a preview lists them, and a failed program does not,
/// because the rollback left none of them behind.
pub(super) fn add_operation<'c>(
    mut builder: ReportBuilder<'c>,
    operation: OperationOutcome,
    last: Option<u32>,
    status: ReportStatus,
    empty_kind: Option<RecordKind>,
) -> ReportBuilder<'c> {
    if !lists_targets(&operation) {
        builder = builder
            .lists_targets(false)
            .stated_targets(stated_targets(&operation));
    }
    let OperationOutcome {
        index,
        result,
        effect,
        notable,
        construct,
        ..
    } = operation;
    builder = builder.notes(notable);
    if status != ReportStatus::Failed {
        builder = with_engine_edits(builder, &result.records);
    }
    let is_last = last == Some(index);
    // The programs of the iterations of a loop are listed as rows; one
    // program is the `exec` of the report, and its exit code the outcome of
    // the program. A program whose exit code the condition of a loop waited
    // for (`repeat until: exit_code == 1`) is a row as well: the loop ended
    // as the program asked, so that exit code is not a failure.
    let accepted = construct.is_some_and(|construct| construct.exit_accepted);
    let rows = accepted || several_programs(&result.records);
    let skip: &[RecordKind] = match (effect.is_some(), rows) {
        (true, false) => &[RecordKind::Effect, RecordKind::Exec, RecordKind::Job],
        (true, true) => &[RecordKind::Effect, RecordKind::Job],
        (false, _) => &[],
    };
    if let Some(effect) = effect {
        builder = add_effect(builder, effect, &result, status, is_last, rows);
    }
    if is_last && let Some(page) = records_page(&result, skip, empty_kind) {
        builder = builder.records(page);
    }
    builder
}

/// Whether the records hold more than one program that ran, as the records
/// of the iterations of an `each` whose body runs a program.
fn several_programs(records: &[Record]) -> bool {
    records
        .iter()
        .filter(|record| record.kind == RecordKind::Exec)
        .nth(1)
        .is_some()
}

/// Largest number of entries counted below the directory of a deletion for
/// the deleted share of `mass_delete`; a larger tree is not measured.
pub(super) const SCOPE_COUNT_LIMIT: u64 = 100_000;

/// The directory that holds every deleted path, with the number of files it
/// held before the operation (the files left in it and the deleted ones), so
/// that `mass_delete` measures the deleted share of that directory
/// (`report.notable.mass_ratio`). `None` without deletions, for a tree larger
/// than [`SCOPE_COUNT_LIMIT`] or when the directory cannot be read.
pub(super) fn deletion_scope<'a>(deleted: impl Iterator<Item = &'a str>) -> Option<ScopeDirectory> {
    let mut count = 0_u64;
    let mut common: Option<PathBuf> = None;
    for path in deleted {
        count += 1;
        let parent = Path::new(path).parent()?.to_path_buf();
        common = Some(match common {
            None => parent,
            Some(known) => known
                .ancestors()
                .find(|ancestor| parent.starts_with(ancestor))?
                .to_path_buf(),
        });
    }
    let directory = common?;
    let left = count_files(&directory, SCOPE_COUNT_LIMIT)?;
    let text = directory.to_str()?.to_owned();
    Some(ScopeDirectory::new(text, left.saturating_add(count)))
}

/// Number of files below `directory`, without following links; `None` past
/// `limit` entries or when a directory cannot be read.
pub(super) fn count_files(directory: &Path, limit: u64) -> Option<u64> {
    let mut files = 0_u64;
    let mut seen = 0_u64;
    let mut pending = vec![directory.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in std::fs::read_dir(&next).ok()? {
            let entry = entry.ok()?;
            seen += 1;
            if seen > limit {
                return None;
            }
            let kind = entry.file_type().ok()?;
            if kind.is_dir() {
                pending.push(entry.path());
            } else if kind.is_file() {
                files += 1;
            }
        }
    }
    Some(files)
}

/// The notice of the conflicts that the preview of an `undo` or `redo` found:
/// entries that a later operation or an edit outside Nurt changed since, which
/// the undo itself refuses with `E_LOG_CONFLICT`. The preview shows them
/// as the undo would, with their paths, so that it does not promise a success
/// that the call cannot keep.
pub(super) fn preview_conflicts(record: &Record) -> Option<NotableEntry> {
    let Some(Value::Map(after)) = record.get("after") else {
        return None;
    };
    let Some(Value::List(conflicts)) = after.get("conflicts") else {
        return None;
    };
    if conflicts.is_empty() {
        return None;
    }
    let paths: Vec<String> = conflicts
        .iter()
        .filter_map(|conflict| match conflict {
            Value::Map(fields) => match fields.get("path") {
                Some(Value::Path(path) | Value::Text(path)) => Some(path.clone()),
                _ => None,
            },
            _ => None,
        })
        .take(5)
        .collect();
    // `include_later` undoes later entries of the log; for a change made
    // outside the log it fails with the same conflict, so it is offered only
    // when a later entry changed an item.
    let later = conflicts.iter().any(|conflict| match conflict {
        Value::Map(fields) => match fields.get("kind") {
            Some(Value::Map(kind)) => {
                matches!(kind.get("kind"), Some(Value::Text(name)) if name == "later_entry")
            }
            Some(Value::Text(name)) => name == "later_entry",
            _ => false,
        },
        _ => false,
    });
    let choices = if later {
        "`on_conflict: include_later`, `merge`, `force` or `restore` decide what to do"
    } else {
        "`on_conflict: merge`, `force` or `restore` decide what to do"
    };
    let mut entry = NotableEntry::new(Notable::Conflicts);
    entry.count = u64::try_from(conflicts.len()).ok();
    entry.detail = Some(format!(
        "the undo would be refused with E_LOG_CONFLICT: {} item(s) differ from the log{}{}; {choices}",
        conflicts.len(),
        if paths.is_empty() { "" } else { ": " },
        paths.join(", ")
    ));
    Some(entry)
}

/// Report of a program that failed before execution, assembled by the report
/// rules for a reading or a changing program, with the corrections applied
/// to its text.
pub(super) fn failure(
    ctx: &ReportContext,
    program: &ProgramKind,
    compiled: Option<&Compiled>,
    error: Error,
) -> Report {
    let builder = if program.changing {
        ReportBuilder::changing(ctx, program.kind.clone(), ReportStatus::Failed)
    } else {
        ReportBuilder::reading(ctx, program.kind.clone(), ReportStatus::Failed)
    };
    let mut builder = builder.error(error.clone());
    if let Some(compiled) = compiled {
        if !compiled.corrections.is_empty() {
            builder = builder.corrections(compiled.corrections.clone());
        }
        if let Some(ran) = &compiled.ran {
            builder = builder.ran(ran.clone());
        }
    }
    builder
        .build()
        .unwrap_or_else(|_| failed_report(&program.kind, error))
}

/// Characters of the text of a response: the `budget_chars` that the call
/// gave, else `output.budget_chars` of the configuration; `0` is no limit.
pub(super) fn text_budget(prepared: &Prepared) -> u64 {
    prepared
        .options
        .budget_chars
        .unwrap_or_else(|| u64::from(prepared.config.config().output.budget()))
}

/// Whether the text of a response is given whole, whatever the budget says.
/// The budget cuts the text of every response, a `run`, a change and an error
/// included; only a length that the call gave with `max_chars` is the call's
/// own decision and leaves the text whole.
pub(super) fn gives_whole_text(asked_max_chars: bool) -> bool {
    asked_max_chars
}

/// Page size of the first response. A call that gave `limit` gets exactly
/// that many records or changes. A call that gave none gets the default page,
/// and a result of up to a page and half of it is given whole: a result a
/// little longer than a page then costs one call instead of a page and a call
/// of `next` for the few that are left.
pub(super) fn first_page_limit(report: &Report, prepared: &Prepared) -> u32 {
    let limit = prepared.options.limit();
    if prepared.asked_limit {
        return limit;
    }
    let items = report
        .records
        .as_ref()
        .map_or(0, |records| records.rows.len())
        .max(report.changes.len());
    let items = u64::try_from(items).unwrap_or(u64::MAX);
    if items > u64::from(limit) && items <= whole_limit(u64::from(limit)) {
        u32::try_from(items).unwrap_or(limit)
    } else {
        limit
    }
}

/// Size of a part that `next` gives when the call gives no count, in the unit
/// of the continuation. A part of records or of text is the size of the first
/// response. A part of lines is the `limit` that the call gave, or else as
/// many lines as `output.first_chars` holds at [`LINE_CHARS`] characters a line
/// (1000 with the default; the default of the key when the key is `0`), and
/// never fewer than the first response showed, so that the output of a long
/// `run` is not read a few lines at a time.
pub(super) fn default_part(request: &ContinuationRequest, prepared: &Prepared) -> u64 {
    if request.unit != ContinuationUnit::Lines {
        return request.shown;
    }
    let lines = if prepared.asked_limit {
        u64::from(prepared.options.limit())
    } else {
        let configured = text_budget(prepared);
        let chars = if configured == 0 {
            u64::from(nurt_contracts::config::OutputConfig::default().budget_chars)
        } else {
            configured
        };
        (chars / LINE_CHARS).max(1)
    };
    lines.max(request.shown)
}

/// The line that ends a part of the text of a response: the characters given
/// so far out of all, the lines of the first part when `lines` gives them, and
/// the calls that read the next part and the whole rest. A part that ends the
/// text while a continuation of another unit is left names only that call.
/// The words are Polish for a response in Polish; the calls (`more: next`)
/// stay as they are, since they are programs.
pub(super) fn part_summary(
    continuation: &Continuation,
    lines: Option<(usize, usize)>,
    polish: bool,
) -> String {
    let more = continuation.more_text();
    let call = more.strip_prefix("more: ").unwrap_or(&more);
    if continuation.unit != ContinuationUnit::Chars {
        return if polish {
            format!("[koniec tego tekstu; {more}]")
        } else {
            format!("[end of this text; {more}]")
        };
    }
    let total = continuation
        .shown
        .saturating_add(u64::try_from(continuation.remaining).unwrap_or(0));
    let shown = continuation.shown;
    let counted = match (lines, polish) {
        (Some((lines_shown, all)), false) => {
            format!("{shown} of {total} chars, {lines_shown} of {all} lines")
        }
        (Some((lines_shown, all)), true) => {
            format!("{shown} z {total} znaków, {lines_shown} z {all} wierszy")
        }
        (None, false) => format!("{shown} of {total} chars"),
        (None, true) => format!("{shown} z {total} znaków"),
    };
    if polish {
        format!("[{counted}; {more}, reszta: {call} all]")
    } else {
        format!("[{counted}; {more}, the rest: {call} all]")
    }
}

/// Response with the result rendered for the options of the request; the
/// messages and notes of the report are put into the requested language
/// first.
pub(crate) fn respond_with(report: &Report, options: &RequestOptions) -> Response {
    let call_error = report.error.as_ref().and_then(usage_of).is_some();
    let polish = options.language == Some(Language::Pl);
    if !call_error && !polish {
        return respond(report, &RenderOptions::from_request(options));
    }
    let mut shaped = report.clone();
    shaped.error = shaped.error.take().map(with_usage);
    if polish {
        nurt_help::translate::localize(&mut shaped, Language::Pl);
    }
    respond(&shaped, &RenderOptions::from_request(options))
}

/// The error as a caller gets it: a call error with the signature of its
/// command, and the message in `language`.
pub(super) fn localized(error: Error, language: Language) -> Error {
    let mut error = with_usage(error);
    nurt_help::translate::localize_error(&mut error, language);
    error
}

/// The error with the signature of its command in `details`, when it is a
/// call error of a command of the catalog.
pub(super) fn with_usage(mut error: Error) -> Error {
    if let Some(usage) = usage_of(&error) {
        error
            .details
            .insert(USAGE_DETAIL.to_owned(), Json::from(usage));
    }
    error
}

/// The signature of the command that a call error names as its help topic:
/// the command name, the positional parameters and every named parameter,
/// with the defaults and values while the line stays short. `None` for an
/// error of another code, for a topic that is not a command of
/// the catalog (a function of the program, a script parameter) and for an
/// error that already carries a signature.
pub(super) fn usage_of(error: &Error) -> Option<String> {
    if !CALL_FORM_CODES.contains(&error.code()) || error.details.contains_key(USAGE_DETAIL) {
        return None;
    }
    let catalog = nurt_help::catalog::Catalog::embedded().ok()?;
    let command = catalog.command(error.help.as_deref()?)?;
    Some(nurt_help::signature::usage(command))
}

/// Builds the report of a failed request.
pub(crate) fn failed_report(kind: &str, error: Error) -> Report {
    let mut report = Report::new(ReportStatus::Failed, kind);
    report.error = Some(error);
    report
}

/// The remainder of a reading result: the records that the first page
/// leaves out, the lines of the first page that stages cut (`cuts`, as far as
/// the page shows them) and the cursor of a query that continues after the
/// records; `None` when nothing is left and nothing was cut.
pub(super) fn records_request(
    report: &Report,
    limit: u32,
    resume: Option<String>,
    cuts: &[CutLine],
) -> Option<ContinuationRequest> {
    let rows = &report.records.as_ref()?.rows;
    if !report.changes.is_empty() {
        return None;
    }
    let size = usize::try_from(limit).unwrap_or(usize::MAX).max(1);
    let shown = rows.len().min(size);
    let (shown_rows, rest_rows) = rows.split_at(shown);
    let rest = rest_rows.to_vec();
    let cut: Vec<CutLine> = cuts
        .iter()
        .filter(|line| {
            shown_rows.iter().any(|row| {
                row.get("path").and_then(Value::as_str) == Some(line.path.as_str())
                    && match row.get("no") {
                        Some(Value::Int(no)) => u64::try_from(*no).ok() == Some(line.no),
                        _ => true,
                    }
            })
        })
        .cloned()
        .collect();
    if rest.is_empty() && cut.is_empty() && resume.is_none() {
        return None;
    }
    Some(ContinuationRequest {
        id: None,
        unit: ContinuationUnit::Records,
        shown: u64::try_from(shown).unwrap_or(u64::MAX),
        remaining: if resume.is_some() {
            -1
        } else {
            i64::try_from(rest.len()).unwrap_or(i64::MAX)
        },
        cut_lines: u64::try_from(cut.len()).unwrap_or(u64::MAX),
        source: ContinuationSource::Records {
            rows: rest,
            cut,
            resume,
        },
    })
}

/// Runs the program of a continuation again from its cursor, for `next`.
pub(super) struct EngineRunner(pub(super) Engine);

impl ResumeRunner for EngineRunner {
    /// Resumes the program and returns the next part for the tests.
    fn resume(&self, program: &str, resume: ResumeOverride) -> Result<ResumedPart, Error> {
        self.0.resume_part(program, resume)
    }
}

impl EvalRunner for EngineRunner {
    /// Evaluates the program and returns its records for the tests.
    fn eval(&self, program: &str, base: Option<&str>) -> Result<Vec<Record>, Error> {
        self.0.eval_program(program, base)
    }
}

thread_local! {
    /// Number of `eval` calls that run on this thread, one inside the other.
    pub(super) static EVAL_DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// Reports whether the report holds any items.
pub(super) fn has_items(report: &Report) -> bool {
    !report.changes.is_empty()
        || report
            .records
            .as_ref()
            .is_some_and(|records| !records.rows.is_empty())
}

/// Removes the items from the report.
pub(super) fn strip_items(report: &mut Report) {
    if let Some(records) = report.records.as_mut() {
        records.rows.clear();
    }
    report.changes.clear();
    report.diff.clear();
    if let Some(targets) = report.targets.as_mut()
        && targets.listed.is_some()
    {
        targets.listed = Some(0);
    }
}

/// Saves the report to the file.
pub(super) fn save_result(path: &str, report: &Report) -> Result<(), Error> {
    let mut bytes = serde_json::to_vec_pretty(report)
        .map_err(|error| Error::new(ErrorCode::Internal, error.to_string()))?;
    bytes.push(b'\n');
    write_atomic(std::path::Path::new(path), &bytes).map_err(|error| {
        Error::new(
            ErrorCode::Io,
            format!("cannot write the result to `{path}`: {error}"),
        )
        .with_found(path)
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
