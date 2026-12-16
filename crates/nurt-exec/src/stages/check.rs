// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::stages::check
// Responsibility:   The stages `assert` and `verify`.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The stages `assert` and `verify`.

use std::collections::BTreeSet;

use nurt_contracts::bound::{BoundExpr, BoundPipeline};
use nurt_contracts::error::{Error, ErrorCode, Result, Stage};
use nurt_contracts::stage::{
    ArgValue, BoundArgs, CheckCtx, ExecCtx, InputKinds, ReadStage, RecordStream, StageData,
    StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Range, Record, RecordKind, Value};
use serde_json::{Value as Json, json};

use super::common::{
    PATH_FIELD, Parts, RAW_PATH_FIELD, SAMPLE_SIZE, descriptor, is_present, known_value,
    missing_param, sample_item, truth, type_error,
};

const ASSERT: &str = "assert";
const CONDITIONS: [&str; 8] = [
    "count",
    "paths",
    "exit_code",
    "all",
    "any",
    "empty",
    "contains",
    "if_match",
];
const EXIT_CODE_FIELD: &str = "exit_code";
const ETAG_FIELD: &str = "etag";
const COMMAND_FIELD: &str = "command";
const DIAGNOSTICS_FIELD: &str = "diagnostics";
const OUTPUT_FILE_FIELD: &str = "output_file";
const AT_LEAST_ONE: &str = "1..";

/// Name of the error detail that carries the evidence of a failed run.
const EXEC_DETAIL: &str = "exec";
/// Most lines of the end of the output that the evidence of a run holds.
const EVIDENCE_TAIL_LINES: usize = 10;
/// Most errors of a known tool that the evidence of a run lists.
const EVIDENCE_ERRORS: usize = 10;
/// Most characters of a line of the end of the output in the evidence.
const EVIDENCE_LINE_CHARS: usize = 200;

/// The single condition of an `assert` stage.
#[derive(Debug, Clone, PartialEq)]
enum Condition<'a> {
    Count(Range),
    Paths(Range),
    ExitCode(Range),
    All,
    Any,
    Empty(bool),
    Contains(&'a str),
    IfMatch(&'a str),
}

/// A condition that does not hold.
struct Failure {
    message: String,
    expected: Json,
    actual: Json,
    sample: Vec<String>,
}

/// Returns the names of the conditions given in the arguments.
fn given(args: &BoundArgs) -> Vec<&'static str> {
    CONDITIONS
        .into_iter()
        .filter(|name| args.is_given(name) && is_present(args, name))
        .collect()
}

/// Returns the single condition given in the arguments.
fn condition(args: &BoundArgs) -> Result<(&'static str, Condition<'_>)> {
    match given(args).as_slice() {
        [] => Err(Error::new(
            ErrorCode::MissingParam,
            "`assert` needs exactly one condition: count, paths, exit_code, all, any, empty, \
             contains or if_match",
        )
        .with_stage(Stage::Bind)
        .with_expected(json!(CONDITIONS))
        .with_help(ASSERT)),
        [name] => Ok((name, parse_condition(args, name)?)),
        several => Err(conflict(args, several)),
    }
}

/// Builds the error that lists the conflicting conditions.
fn conflict(args: &BoundArgs, names: &[&str]) -> Error {
    let quoted: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    let mut error = Error::new(
        ErrorCode::ParamConflict,
        format!(
            "`assert` takes exactly one condition, found {}; keep one of them",
            quoted.join(", ")
        ),
    )
    .with_stage(Stage::Bind)
    .with_expected(json!(CONDITIONS))
    .with_found(names.join(", "))
    .with_help(ASSERT);
    for name in names {
        if let Some(text) = known_value(args, name).and_then(literal) {
            error = error.with_fix(format!("assert {name}: {text}"));
        }
    }
    error
}

/// Program text of a value given to a condition, when it is a literal.
fn literal(value: &Value) -> Option<String> {
    match value {
        Value::Range(range) => Some(range.to_string()),
        Value::Int(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        Value::Text(text) => serde_json::to_string(text).ok(),
        _ => None,
    }
}

/// Parses the condition with the name from the arguments.
fn parse_condition<'a>(args: &'a BoundArgs, name: &str) -> Result<Condition<'a>> {
    match name {
        "count" => range(args, name).map(Condition::Count),
        "paths" => range(args, name).map(Condition::Paths),
        "exit_code" => range(args, name).map(Condition::ExitCode),
        "all" => Ok(Condition::All),
        "any" => Ok(Condition::Any),
        "empty" => match known_value(args, name) {
            Some(Value::Bool(flag)) => Ok(Condition::Empty(*flag)),
            other => Err(type_error(args, name, &["bool"], found_type(other))),
        },
        "contains" => text(args, name).map(Condition::Contains),
        _ => text(args, name).map(Condition::IfMatch),
    }
}

/// Returns the name of the type of the value, or the word for a missing one.
fn found_type(value: Option<&Value>) -> &'static str {
    value.map_or("expression", Value::type_name)
}

/// Parses the range given under the name.
fn range(args: &BoundArgs, name: &str) -> Result<Range> {
    match known_value(args, name) {
        Some(Value::Range(range)) => Ok(*range),
        Some(Value::Int(number)) => Ok(Range::single(*number)),
        other => Err(type_error(args, name, &["range"], found_type(other))),
    }
}

/// Returns the text given under the name.
fn text<'a>(args: &'a BoundArgs, name: &str) -> Result<&'a str> {
    match known_value(args, name) {
        Some(Value::Text(text)) => Ok(text),
        other => Err(type_error(args, name, &["text"], found_type(other))),
    }
}

/// Converts the range into JSON.
fn range_json(range: Range) -> Json {
    match (range.start(), range.end()) {
        (Some(start), Some(end)) if start == end => json!(start),
        _ => json!(range.to_string()),
    }
}

/// Converts the length into a signed number, saturating at the maximum.
fn len_i64(len: usize) -> i64 {
    i64::try_from(len).unwrap_or(i64::MAX)
}

/// Returns a sample of the records as texts.
fn sample<'a>(records: impl IntoIterator<Item = &'a Record>) -> Vec<String> {
    records
        .into_iter()
        .take(SAMPLE_SIZE)
        .map(sample_item)
        .collect()
}

/// Fields of an effect record that hold the run of a program, whose count is
/// the count of the records.
const RUN_FIELDS: [&str; 3] = ["exec", "job", "test"];

/// The records as the effects of changes: `Some` when every record is the
/// effect of a change that counts its targets and none holds the run of a
/// program.
///
/// After a change the stage gets one effect record however many targets it
/// had, so `count` and `paths` count its targets and the paths of its changes.
fn change_effects(records: &[Record]) -> Option<&[Record]> {
    let changes = !records.is_empty()
        && records.iter().all(|record| {
            record.kind == RecordKind::Effect
                && record.get("targets").and_then(Value::as_int).is_some()
                && RUN_FIELDS.iter().all(|field| record.get(field).is_none())
        });
    changes.then_some(records)
}

/// Number of targets of the effects of changes.
fn effect_targets(effects: &[Record]) -> i64 {
    effects
        .iter()
        .filter_map(|record| record.get("targets").and_then(Value::as_int))
        .sum()
}

/// The paths of the changes of the effects, and the path of an effect that
/// names one.
fn effect_paths(effects: &[Record]) -> BTreeSet<&str> {
    let mut paths = BTreeSet::new();
    for record in effects {
        if let Some(Value::List(changes)) = record.get("changes") {
            for change in changes {
                let path = match change {
                    Value::Record(change) => change.get(PATH_FIELD).and_then(Value::as_str),
                    Value::Map(fields) => fields.get(PATH_FIELD).and_then(Value::as_str),
                    _ => None,
                };
                paths.extend(path);
            }
        }
        paths.extend(record.get(PATH_FIELD).and_then(Value::as_str));
    }
    paths
}

/// Checks that the number of records lies in the range; after a change, the
/// number of its targets.
fn check_count(range: Range, records: &[Record]) -> Option<Failure> {
    if let Some(effects) = change_effects(records) {
        let found = effect_targets(effects);
        return (!range.contains(found)).then(|| Failure {
            message: format!("expected {range} targets of the change, found {found}"),
            expected: range_json(range),
            actual: json!(found),
            sample: effect_paths(effects)
                .into_iter()
                .take(SAMPLE_SIZE)
                .map(str::to_owned)
                .collect(),
        });
    }
    let found = len_i64(records.len());
    (!range.contains(found)).then(|| Failure {
        message: format!("expected {range} records, found {found}"),
        expected: range_json(range),
        actual: json!(found),
        sample: sample(records),
    })
}

/// Checks that the number of distinct paths lies in the range; after a
/// change, the paths of its changes.
fn check_paths(range: Range, records: &[Record]) -> Option<Failure> {
    if let Some(effects) = change_effects(records) {
        let paths = effect_paths(effects);
        let found = len_i64(paths.len());
        return (!range.contains(found)).then(|| Failure {
            message: format!("expected {range} distinct paths of the change, found {found}"),
            expected: range_json(range),
            actual: json!(found),
            sample: paths
                .into_iter()
                .take(SAMPLE_SIZE)
                .map(str::to_owned)
                .collect(),
        });
    }
    // Two paths that are not valid Unicode can show the same display text; the
    // native bytes tell them apart.
    let paths: BTreeSet<(&str, Option<&[u8]>)> = records
        .iter()
        .filter_map(|record| {
            let path = record.get(PATH_FIELD).and_then(Value::as_str)?;
            let raw = match record.get(RAW_PATH_FIELD) {
                Some(Value::Bytes(bytes)) => Some(bytes.as_slice()),
                _ => None,
            };
            Some((path, raw))
        })
        .collect();
    let found = len_i64(paths.len());
    (!range.contains(found)).then(|| Failure {
        message: format!("expected {range} distinct paths, found {found}"),
        expected: range_json(range),
        actual: json!(found),
        sample: paths
            .into_iter()
            .take(SAMPLE_SIZE)
            .map(|(path, _)| path.to_owned())
            .collect(),
    })
}

/// Returns the exit code of the record, if it has one.
fn exit_code_of(record: &Record) -> Option<i64> {
    record.get(EXIT_CODE_FIELD).and_then(Value::as_int)
}

/// Returns the text of the command of the record.
fn command_text(record: &Record) -> String {
    match record.get(COMMAND_FIELD) {
        Some(Value::List(words)) => words
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" "),
        _ => sample_item(record),
    }
}

/// Checks that the exit codes of the records lie in the range.
fn check_exit_code(range: Range, records: &[Record]) -> Option<Failure> {
    if records.is_empty() {
        return Some(Failure {
            message: format!("expected exit code {range}, but no program ran"),
            expected: range_json(range),
            actual: Json::Null,
            sample: Vec::new(),
        });
    }
    let failing: Vec<&Record> = records
        .iter()
        .filter(|record| !exit_code_of(record).is_some_and(|code| range.contains(code)))
        .collect();
    if failing.is_empty() {
        return None;
    }
    let codes: Vec<Json> = failing
        .iter()
        .map(|record| exit_code_of(record).map_or(Json::Null, |code| json!(code)))
        .collect();
    let shown: Vec<String> = codes.iter().map(Json::to_string).collect();
    let actual = match codes.as_slice() {
        [single] => single.clone(),
        _ => Json::Array(codes),
    };
    Some(Failure {
        message: format!("expected exit code {range}, found {}", shown.join(", ")),
        expected: range_json(range),
        actual,
        sample: failing
            .into_iter()
            .take(SAMPLE_SIZE)
            .map(command_text)
            .collect(),
    })
}

/// The lines of the text of a stream, each cut to [`EVIDENCE_LINE_CHARS`].
fn evidence_lines(record: &Record, stream: &str) -> Vec<String> {
    let Some(Value::Text(text)) = record.get(stream) else {
        return Vec::new();
    };
    text.lines()
        .map(|line| match line.char_indices().nth(EVIDENCE_LINE_CHARS) {
            Some((end, _)) => format!("{}\u{2026}", &line[..end]),
            None => line.to_owned(),
        })
        .collect()
}

/// The evidence of the first run whose exit code is not in the range: its
/// command, its exit code, the errors that a known tool wrote (`tool`,
/// `errors`, `warnings` and the first at most ten), the last at most ten
/// lines of its output and the file with the whole output. A record that is
/// not the result of a run gives none.
fn exec_evidence(range: Range, records: &[Record]) -> Option<Json> {
    let record = records.iter().find(|record| {
        record.kind == RecordKind::Exec
            && !exit_code_of(record).is_some_and(|code| range.contains(code))
    })?;
    let mut evidence = serde_json::Map::new();
    evidence.insert(
        COMMAND_FIELD.to_owned(),
        match record.get(COMMAND_FIELD) {
            Some(words) => words.to_plain_json(),
            None => Json::Array(Vec::new()),
        },
    );
    evidence.insert(
        EXIT_CODE_FIELD.to_owned(),
        exit_code_of(record).map_or(Json::Null, |code| json!(code)),
    );
    if let Some(diagnostics) = record.get(DIAGNOSTICS_FIELD) {
        let mut diagnostics = diagnostics.to_plain_json();
        if let Some(first) = diagnostics.get_mut("first").and_then(Json::as_array_mut) {
            first.truncate(EVIDENCE_ERRORS);
        }
        evidence.insert(DIAGNOSTICS_FIELD.to_owned(), diagnostics);
    }
    let mut tail = evidence_lines(record, "stdout");
    tail.extend(evidence_lines(record, "stderr"));
    let from = tail.len().saturating_sub(EVIDENCE_TAIL_LINES);
    evidence.insert("tail".to_owned(), json!(tail.split_off(from)));
    if let Some(file) = record.get(OUTPUT_FILE_FIELD).and_then(Value::as_str) {
        evidence.insert(OUTPUT_FILE_FIELD.to_owned(), json!(file));
    }
    Some(Json::Object(evidence))
}

/// Reports whether the record meets the condition.
fn meets(args: &BoundArgs, name: &str, record: &Record, ctx: &ExecCtx) -> Result<bool> {
    let value = args.eval(name, Some(record), ctx)?.unwrap_or_default();
    truth(args, name, &value)
}

/// Checks that every record meets the condition.
fn check_all(args: &BoundArgs, records: &[Record], ctx: &ExecCtx) -> Result<Option<Failure>> {
    let mut failing = Vec::new();
    for record in records {
        if !meets(args, "all", record, ctx)? {
            failing.push(record);
        }
    }
    if failing.is_empty() {
        return Ok(None);
    }
    let total = records.len();
    Ok(Some(Failure {
        message: format!(
            "{} of {total} records do not meet the condition",
            failing.len()
        ),
        expected: json!(total),
        actual: json!(total - failing.len()),
        sample: sample(failing),
    }))
}

/// Checks that at least one record meets the condition.
fn check_any(args: &BoundArgs, records: &[Record], ctx: &ExecCtx) -> Result<Option<Failure>> {
    for record in records {
        if meets(args, "any", record, ctx)? {
            return Ok(None);
        }
    }
    Ok(Some(Failure {
        message: format!("none of the {} records meets the condition", records.len()),
        expected: json!(AT_LEAST_ONE),
        actual: json!(0),
        sample: sample(records),
    }))
}

/// Checks that the records are empty, or not empty, as expected.
fn check_empty(expected: bool, records: &[Record]) -> Option<Failure> {
    let found = records.len();
    match (expected, found) {
        (true, 0) | (false, 1..) => None,
        (true, _) => Some(Failure {
            message: format!("expected no records, found {found}"),
            expected: json!(0),
            actual: json!(found),
            sample: sample(records),
        }),
        (false, _) => Some(Failure {
            message: "expected at least one record, found none".to_owned(),
            expected: json!(AT_LEAST_ONE),
            actual: json!(0),
            sample: Vec::new(),
        }),
    }
}

/// Reports whether the value contains the text.
fn value_contains(value: &Value, text: &str) -> bool {
    match value {
        Value::List(items) => items.iter().any(|item| value_contains(item, text)),
        other => other.as_str().is_some_and(|own| own.contains(text)),
    }
}

/// Checks that the records contain the text.
fn check_contains(text: &str, records: &[Record]) -> Option<Failure> {
    let found = records.iter().any(|record| {
        record
            .fields
            .values()
            .any(|value| value_contains(value, text))
    });
    (!found).then(|| Failure {
        message: format!("none of the {} records contains `{text}`", records.len()),
        expected: json!(text),
        actual: json!(0),
        sample: sample(records),
    })
}

/// Returns the entity tag of the record, if it has one.
fn etag_of(record: &Record) -> Option<&str> {
    record.get(ETAG_FIELD).and_then(Value::as_str)
}

/// Checks that the entity tags of the records match.
fn check_if_match(etag: &str, records: &[Record]) -> Option<Failure> {
    if records.is_empty() {
        return Some(Failure {
            message: format!("expected etag `{etag}`, but there is no input file"),
            expected: json!(etag),
            actual: Json::Null,
            sample: Vec::new(),
        });
    }
    let differing: Vec<&Record> = records
        .iter()
        .filter(|record| etag_of(record) != Some(etag))
        .collect();
    let first = differing.first()?;
    let found = etag_of(first);
    Some(Failure {
        message: format!(
            "expected etag `{etag}`, found `{}`; read the file again",
            found.unwrap_or("none")
        ),
        expected: json!(etag),
        actual: found.map_or(Json::Null, |found| json!(found)),
        sample: sample(differing),
    })
}

/// Evaluates the condition over the records.
fn evaluate(
    condition: &Condition<'_>,
    args: &BoundArgs,
    records: &[Record],
    ctx: &ExecCtx,
) -> Result<Option<Failure>> {
    Ok(match condition {
        Condition::Count(range) => check_count(*range, records),
        Condition::Paths(range) => check_paths(*range, records),
        Condition::ExitCode(range) => check_exit_code(*range, records),
        Condition::All => check_all(args, records, ctx)?,
        Condition::Any => check_any(args, records, ctx)?,
        Condition::Empty(expected) => check_empty(*expected, records),
        Condition::Contains(text) => check_contains(text, records),
        Condition::IfMatch(etag) => check_if_match(etag, records),
    })
}

/// Builds the error of a failed assertion.
fn assert_error(failure: Failure, name: &str, ctx: &ExecCtx) -> Error {
    let stage = if ctx.step() == Stage::After {
        Stage::After
    } else {
        Stage::Check
    };
    let mut error = Error::new(ErrorCode::Assert, failure.message)
        .with_stage(stage)
        .with_expected(failure.expected)
        .with_actual(failure.actual)
        .with_detail("condition", json!(name))
        .with_help(ASSERT);
    error.sample = failure.sample;
    error
}

/// `assert`: stops the program with `E_ASSERT` unless the records meet
/// exactly one condition.
///
/// The conditions are `count: range` (number of records), `paths: range`
/// (number of distinct `path` values), `exit_code: range` (every record of a
/// program run has an exit code in the range), `all: expression`,
/// `any: expression`, `empty: bool`, `contains: text` (a text field of a
/// record contains the text) and `if_match: text` (every input record has
/// this `etag`). No condition fails with `E_MISSING_PARAM`, several with
/// `E_PARAM_CONFLICT`. A failed condition is `E_ASSERT` with `expected`,
/// `actual` and a sample of up to five records, in the stage `3` before an
/// effect and `5a` after it. A failed `exit_code` on the result of a run also
/// carries the detail `exec` (command, exit code, the errors of a known tool,
/// the last ten lines of the output and the file with the whole output), so
/// that the cause is in the error. The stage reads the whole input and passes it
/// on unchanged.
#[derive(Debug, Clone, Copy, Default)]
pub struct Assert;

impl StageImpl for Assert {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        descriptor(ASSERT, InputKinds::Any)
    }

    /// Checks the arguments of the stage and returns its static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        condition(args)?;
        Ok(StaticInfo::default())
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Assert {
    /// Runs the stage over the input records.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let (name, condition) = condition(args)?;
        let (records, description) = Parts::of(input, ctx)?.collect(ctx)?;
        if let Some(failure) = evaluate(&condition, args, &records, ctx)? {
            let mut error = assert_error(failure, name, ctx);
            if let Condition::ExitCode(range) = &condition
                && let Some(evidence) = exec_evidence(*range, &records)
            {
                error = error.with_detail(EXEC_DETAIL, evidence);
            }
            return Err(error);
        }
        Ok(description.output(records))
    }
}

const VERIFY: &str = "verify";
const CHECK: &str = "check";

/// Returns the pipeline given to the verify stage.
fn check_pipeline(args: &BoundArgs) -> Result<&BoundPipeline> {
    match args.get(CHECK) {
        Some(ArgValue::Pipeline(pipeline)) => Ok(pipeline),
        Some(ArgValue::Expr(BoundExpr::Sub { p })) => Ok(p),
        Some(ArgValue::Value(Value::Null) | ArgValue::Absent) | None => {
            Err(missing_param(args, CHECK))
        }
        Some(ArgValue::Value(value)) => {
            Err(type_error(args, CHECK, &["pipeline"], value.type_name()))
        }
        Some(_) => Err(type_error(args, CHECK, &["pipeline"], "expression")),
    }
}

/// Reads the whole output of a check so that every error surfaces, and returns
/// the records of the programs that ran in it: the result of a run (`exec`) or
/// a job.
fn drain(output: StageOutput<'_>) -> Result<Vec<Record>> {
    let mut ran = Vec::new();
    if let StageData::Records(records) = output.data {
        for item in records {
            let record = item?;
            if matches!(record.kind, RecordKind::Exec | RecordKind::Job) {
                ran.push(record);
            }
        }
    }
    Ok(ran)
}

/// Whether a check pipeline judges its own result: it has an `assert` stage,
/// as in `run [...] |> assert exit_code: 1`. A check without one passes only
/// when every program that it ran succeeded.
pub(crate) fn judges_itself(pipeline: &BoundPipeline) -> bool {
    pipeline.stages.iter().any(|stage| stage.name == ASSERT)
}

/// Whether the record of a run says that the program did not succeed: an exit
/// code other than 0, an end by a signal, a time limit, a stall, or a job that
/// failed, was stopped, lost its output or still runs.
fn run_failed(record: &Record) -> bool {
    let flag = |name: &str| record.get(name).and_then(Value::as_bool) == Some(true);
    match record.kind {
        RecordKind::Exec => {
            exit_code_of(record) != Some(0)
                || flag("timed_out")
                || flag("stalled")
                || record
                    .get("signal")
                    .is_some_and(|signal| !matches!(signal, Value::Null))
        }
        RecordKind::Job => {
            !matches!(
                record.get("state").and_then(Value::as_str),
                Some("finished" | "exited")
            ) || exit_code_of(record).is_some_and(|code| code != 0)
        }
        _ => false,
    }
}

/// The error of the first program of a check that did not succeed, with the
/// command, the exit code and the end of the output; `None` when every program
/// that ran succeeded. The error is `E_ASSERT`: the check failed, and the
/// executor rolls the effect back.
pub(crate) fn failed_run(ran: &[Record]) -> Option<Error> {
    let record = ran.iter().find(|record| run_failed(record))?;
    let command = command_text(record);
    let flag = |name: &str| record.get(name).and_then(Value::as_bool) == Some(true);
    let how = if flag("timed_out") {
        "timed out".to_owned()
    } else if flag("stalled") {
        "stalled".to_owned()
    } else if let Some(code) = exit_code_of(record) {
        format!("ended with exit code {code}")
    } else if record.kind == RecordKind::Job {
        "did not finish".to_owned()
    } else {
        "was ended by a signal".to_owned()
    };
    let mut error = Error::new(
        ErrorCode::Assert,
        format!("verify check: `{command}` {how}; the effect is rolled back"),
    )
    .with_help(VERIFY);
    if let Ok(zero) = Range::new(Some(0), Some(0))
        && let Some(evidence) = exec_evidence(zero, std::slice::from_ref(record))
    {
        error = error.with_detail(EXEC_DETAIL, evidence);
    }
    Some(error)
}

/// `verify check`: checks the result of an effect with a pipeline.
///
/// The stage runs the check pipeline through the pipeline runner of the
/// context, with the `effect` records as its input, and reads the whole
/// output of the check so that every error surfaces. On success the
/// `effect` records pass on unchanged; on failure the error of the check is
/// returned, and the executor rolls the effect back and reports
/// `E_ROLLED_BACK` or `E_ROLLBACK_FAILED`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Verify;

impl StageImpl for Verify {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        descriptor(VERIFY, InputKinds::Only(vec![RecordKind::Effect]))
    }

    /// Checks the arguments of the stage and returns its static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        // Without `check` the executor runs the project check of the
        // changed files; a value that is not a pipeline is still an error.
        if !matches!(
            args.get(CHECK),
            Some(ArgValue::Value(Value::Null) | ArgValue::Absent) | None
        ) {
            check_pipeline(args)?;
        }
        Ok(StaticInfo::default())
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Verify {
    /// Runs the stage over the input records.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        if matches!(
            args.get(CHECK),
            Some(ArgValue::Value(Value::Null) | ArgValue::Absent) | None
        ) {
            // Without `check` the executor runs the project check of the
            // changed files; the stage passes the effect on.
            let (records, description) = Parts::of(input, ctx)?.collect(ctx)?;
            return Ok(description.output(records));
        }
        let pipeline = check_pipeline(args)?;
        let runner = ctx.pipelines()?;
        let (records, description) = Parts::of(input, ctx)?.collect(ctx)?;
        let check_input = StageInput {
            data: StageData::Records(RecordStream::from_records(records.clone())),
            header: description.header.clone(),
            order: description.order.clone(),
            render: None,
        };
        let ran = drain(runner.run(pipeline, check_input, ctx)?)?;
        if !judges_itself(pipeline)
            && let Some(error) = failed_run(&ran)
        {
            return Err(error);
        }
        Ok(description.output(records))
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
