// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::engine::tests
// Responsibility:   Tests of engine.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::sync::atomic::AtomicUsize;

use nurt_contracts::value::Value;
use nurt_testkit::clock::VirtualClock;
use nurt_testkit::host::TestHost;

use super::*;

/// Creates the engine with the state directory for the tests.
fn engine(state: &std::path::Path) -> Engine {
    Engine::open(
        EngineConfig::new(Arc::new(VirtualClock::new()), Arc::new(TestHost::linux()))
            .with_sources(ConfigSources::isolated())
            .with_state_dir(state),
    )
    .unwrap()
}

/// Creates the report of a removal of the number of files for the tests.
fn removal(count: usize) -> Report {
    let changes: Vec<_> = (0..count)
        .map(|index| json!({"path": format!("/srv/build/f{index}.tmp"), "action": "delete"}))
        .collect();
    serde_json::from_value(json!({
        "nurt": "1.0", "status": "ok", "kind": "remove", "op": 3,
        "targets": {"count": count, "listed": count},
        "summary": {"files_deleted": count},
        "changes": changes
    }))
    .unwrap()
}

/// Prepares the request with the options for the tests.
fn prepared(engine: &Engine, options: RequestOptions) -> Prepared {
    engine
        .prepare(&Request::program("remove").with_options(options))
        .unwrap()
}

/// Covers the case: the supervisor of runs has no time limit of a call, so
/// that it does not cancel the runs it serves after the default limit.
#[test]
fn the_supervisor_of_runs_has_no_time_limit_of_a_call() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path());
    let call = engine.context(&Request::program("")).unwrap();
    assert!(call.deadline().is_some());
    let supervisor = engine.supervisor_context().unwrap();
    assert_eq!(supervisor.deadline(), None);
    assert_eq!(supervisor.remaining(), None);
}

/// Covers the case: reading pages never runs the program again.
#[test]
fn reading_pages_never_runs_the_program_again() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(&temp.path().join("state"));
    let runs = AtomicUsize::new(0);
    let run_removal = || {
        runs.fetch_add(1, Ordering::SeqCst);
        removal(120)
    };
    let options = RequestOptions {
        limit: Some(50),
        ..RequestOptions::default()
    };
    let program = ProgramRef::of(&json!(["remove"]), None);
    let first = engine.finish(
        run_removal(),
        &prepared(&engine, options.clone()),
        Some(&program),
        Duration::ZERO,
    );
    assert_eq!(first.report.changes.len(), 50);
    first.validate().unwrap();
    let cursor = first.report.next_cursor.clone().unwrap();
    let second = engine.page(&cursor, &options);
    let again = engine.page(&cursor, &options);
    assert_eq!(second, again);
    assert_eq!(second.report.changes.len(), 50);
    second.validate().unwrap();
    let third = engine.page(second.report.next_cursor.as_deref().unwrap(), &options);
    assert_eq!(third.report.changes.len(), 20);
    assert!(third.report.next_cursor.is_none());
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}

/// Covers the case: saved results name the result file.
#[test]
fn saved_results_name_the_result_file() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(&temp.path().join("state"));
    let file = temp.path().join("result.json");
    let options = RequestOptions {
        save_to: Some(file.to_string_lossy().into_owned()),
        verbosity: Some(Verbosity::Detailed),
        ..RequestOptions::default()
    };
    let response = engine.finish(
        removal(3),
        &prepared(&engine, options),
        Some(&ProgramRef::of(&json!(["remove"]), None)),
        Duration::ZERO,
    );
    let report = &response.report;
    assert_eq!(report.result_file.as_deref(), file.to_str());
    assert!(report.changes.is_empty());
    assert!(report.timing.is_some());
    response.validate().unwrap();
    let saved: Report = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved.changes.len(), 3);
}

/// Covers the case: unwritable result file is reported in the report.
#[test]
fn unwritable_result_file_is_reported_in_the_report() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(&temp.path().join("state"));
    let blocker = temp.path().join("file");
    std::fs::write(&blocker, b"x").unwrap();
    let options = RequestOptions {
        save_to: Some(blocker.join("result.json").to_string_lossy().into_owned()),
        ..RequestOptions::default()
    };
    let response = engine.finish(
        removal(2),
        &prepared(&engine, options),
        None,
        Duration::ZERO,
    );
    assert_eq!(response.report.error.as_ref().unwrap().code, ErrorCode::Io);
    assert_eq!(response.report.changes.len(), 2);
    assert_eq!(response.report.status, ReportStatus::Failed);
    assert!(response.report.error.as_ref().unwrap().effect_applied);
}

/// Covers the case: unwritable result file fails a preview that changed nothing.
#[test]
fn unwritable_result_file_fails_a_preview_that_changed_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(&temp.path().join("state"));
    let blocker = temp.path().join("file");
    std::fs::write(&blocker, b"x").unwrap();
    let options = RequestOptions {
        save_to: Some(blocker.join("result.json").to_string_lossy().into_owned()),
        ..RequestOptions::default()
    };
    let mut preview = removal(2);
    preview.status = ReportStatus::Planned;
    preview.op = None;
    let response = engine.finish(preview, &prepared(&engine, options), None, Duration::ZERO);
    assert_eq!(response.report.status, ReportStatus::Failed);
    let error = response.report.error.as_ref().unwrap();
    assert_eq!(error.code, ErrorCode::Io);
    assert!(!error.effect_applied);
}

/// Creates the record of a rename effect for the tests.
fn rename_effect(counter: &str, edits: u64) -> Record {
    let counters = [("replacements", edits), (counter, edits)]
        .into_iter()
        .map(|(name, count)| (name.to_owned(), Value::Int(i64::try_from(count).unwrap())))
        .collect();
    Record::new(RecordKind::Effect).with("summary", Value::Map(counters))
}

/// Covers the case: engine counters are read from the summary of the effect record.
#[test]
fn engine_counters_are_read_from_the_summary_of_the_effect_record() {
    let records = [rename_effect("lsp_edits", 7)];
    assert_eq!(engine_counter(&records, "lsp_edits"), Some(7));
    assert_eq!(engine_counter(&records, "syntax_edits"), None);
    let records = [rename_effect("syntax_edits", 3)];
    assert_eq!(engine_counter(&records, "syntax_edits"), Some(3));
    assert_eq!(engine_counter(&[], "lsp_edits"), None);
}

/// Covers the case: engine edits reach the summary of the report.
#[test]
fn engine_edits_reach_the_summary_of_the_report() {
    let ctx = ReportContext::default();
    let records = [rename_effect("syntax_edits", 3)];
    let builder = ReportBuilder::changing(&ctx, "code.rename", ReportStatus::Ok);
    let report = with_engine_edits(builder, &records).build().unwrap();
    let summary = report.summary.unwrap();
    assert_eq!(summary.syntax_edits, Some(3));
    assert_eq!(summary.lsp_edits, None);
}

/// Covers the case: single value is listed as one row.
#[test]
fn single_value_is_listed_as_one_row() {
    let page = records_page(&ResultData::from_value(Value::Int(3)), &[], None).unwrap();
    assert_eq!(page.record_type, RecordKind::Row);
    assert_eq!(page.matched, Some(1));
    assert_eq!(page.rows.len(), 1);
    assert_eq!(page.rows[0].get("value"), Some(&Value::Int(3)));
}

/// Covers the case: records of the effect are left out of the rows.
#[test]
fn records_of_the_effect_are_left_out_of_the_rows() {
    let mut result = ResultData::from_records(vec![Record::new(RecordKind::Effect)]);
    assert!(records_page(&result, &[RecordKind::Effect], None).is_none());
    result.header = Some(Record::new(RecordKind::TestRun));
    let page = records_page(&result, &[RecordKind::Effect], None).unwrap();
    assert_eq!(page.record_type, RecordKind::TestRun);
    assert!(page.rows.is_empty());
}

/// Covers the case: report kind of a request without a program follows its input.
#[test]
fn report_kind_of_a_request_without_a_program_follows_its_input() {
    assert_eq!(input_kind(&Request::cursor("c_1")), PAGE_KIND);
    assert_eq!(input_kind(&Request::accept("c1")), ACCEPT_KIND);
    assert_eq!(input_kind(&Request::program("find")), PROGRAM_KIND);
}

/// Creates the engine with the overrides for the tests.
fn engine_with(overrides: &str, state: &std::path::Path) -> Engine {
    Engine::open(
        EngineConfig::new(Arc::new(VirtualClock::new()), Arc::new(TestHost::linux()))
            .with_sources(
                ConfigSources::isolated()
                    .with_overrides(crate::config::toml_table(overrides, "test").unwrap()),
            )
            .with_state_dir(state),
    )
    .unwrap()
}

/// Covers the case: results dir receives the full result.
#[test]
fn results_dir_receives_the_full_result() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("results");
    let overrides = format!(
        "[output]\nresults_dir = {:?}\n",
        dir.to_string_lossy().replace('\\', "/")
    );
    let engine = engine_with(&overrides, &temp.path().join("state"));
    let first = engine.finish(
        removal(3),
        &prepared(&engine, RequestOptions::default()),
        None,
        Duration::ZERO,
    );
    let second = engine.finish(
        removal(2),
        &prepared(&engine, RequestOptions::default()),
        None,
        Duration::ZERO,
    );
    let named = |response: &Response| response.report.result_file.clone().unwrap();
    assert_ne!(named(&first), named(&second));
    assert!(first.report.changes.is_empty());
    first.validate().unwrap();
    let saved: Report = serde_json::from_slice(&std::fs::read(named(&first)).unwrap()).unwrap();
    assert_eq!(saved.changes.len(), 3);
    assert!(std::path::Path::new(&named(&second)).starts_with(&dir));
}

/// Covers the case: save to takes precedence over results dir.
#[test]
fn save_to_takes_precedence_over_results_dir() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("results");
    let overrides = format!(
        "[output]\nresults_dir = {:?}\n",
        dir.to_string_lossy().replace('\\', "/")
    );
    let engine = engine_with(&overrides, &temp.path().join("state"));
    let file = temp.path().join("chosen.json");
    let options = RequestOptions {
        save_to: Some(file.to_string_lossy().into_owned()),
        ..RequestOptions::default()
    };
    let response = engine.finish(
        removal(2),
        &prepared(&engine, options),
        None,
        Duration::ZERO,
    );
    assert_eq!(response.report.result_file.as_deref(), file.to_str());
    assert!(!dir.exists());
}

/// Covers the case: results without items are not saved to results dir.
#[test]
fn results_without_items_are_not_saved_to_results_dir() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("results");
    let overrides = format!(
        "[output]\nresults_dir = {:?}\n",
        dir.to_string_lossy().replace('\\', "/")
    );
    let engine = engine_with(&overrides, &temp.path().join("state"));
    let response = engine.finish(
        removal(0),
        &prepared(&engine, RequestOptions::default()),
        None,
        Duration::ZERO,
    );
    assert!(response.report.result_file.is_none());
    assert!(!dir.exists());
}

/// Covers the case: changed project file reloads the cached configuration.
#[test]
fn changed_project_file_reloads_the_cached_configuration() {
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let file = project.join(nurt_contracts::config::PROJECT_FILE_NAME);
    std::fs::write(&file, "[report]\nmass_threshold = 11\n").unwrap();
    let engine = Engine::open(
        EngineConfig::new(Arc::new(VirtualClock::new()), Arc::new(TestHost::linux()))
            .with_sources(ConfigSources::isolated().with_project_dir(&project))
            .without_state_dir(),
    )
    .unwrap();
    let threshold = |engine: &Engine| {
        engine
            .config_for(None)
            .unwrap()
            .config()
            .report
            .mass_threshold
    };
    assert_eq!(threshold(&engine), 11);
    std::fs::write(&file, "[report]\nmass_threshold = 222\n").unwrap();
    assert_eq!(threshold(&engine), 222);
    std::fs::remove_file(&file).unwrap();
    assert_ne!(threshold(&engine), 222);
}

/// Covers the case: failures before execution follow the report rules.
#[test]
fn failures_before_execution_follow_the_report_rules() {
    let ctx = ReportContext::default();
    let compiled = Compiled {
        bound: nurt_testkit::fixtures::empty_program(),
        corrections: vec![
            serde_json::from_value(json!({
                "id": "k1", "rule": "L01", "class": "F", "from": "fnd", "to": "find"
            }))
            .unwrap(),
        ],
        ran: Some("find \"/srv\"".to_owned()),
        ast_hash: None,
    };
    let changing = ProgramKind {
        kind: "remove".to_owned(),
        changing: true,
    };
    let error = Error::new(ErrorCode::OneEffect, "two effect stages");
    let report = failure(&ctx, &changing, Some(&compiled), error.clone());
    assert_eq!(report.status, ReportStatus::Failed);
    assert_eq!(report.kind, "remove");
    assert_eq!(report.error.as_ref(), Some(&error));
    assert_eq!(report.ran.as_deref(), Some("find \"/srv\""));
    assert_eq!(report.corrections.len(), 1);
    assert!(report.notable.is_empty());
    let reading = failure(&ctx, &ProgramKind::of(&compiled.bound), None, error);
    assert_eq!(reading.kind, PROGRAM_KIND);
    assert!(reading.corrections.is_empty());
}

/// Covers the case: polish responses carry polish messages and unchanged codes.
#[test]
fn polish_responses_carry_polish_messages_and_unchanged_codes() {
    let report = failed_report(
        "find",
        Error::new(ErrorCode::OneEffect, "two effect stages").with_found("remove"),
    );
    let polish = RequestOptions {
        language: Some(Language::Pl),
        ..RequestOptions::default()
    };
    let error = respond_with(&report, &polish).report.error.unwrap();
    assert_eq!(error.code(), ErrorCode::OneEffect);
    assert!(error.message.contains("etap"), "{}", error.message);
    assert_eq!(error.details["message_en"], json!("two effect stages"));
    let english = respond_with(&report, &RequestOptions::default());
    assert_eq!(english.report.error.unwrap().message, "two effect stages");
}

/// Covers the case: a call error is given with the signature of its command.
#[test]
fn a_call_error_is_given_with_the_signature_of_its_command() {
    let unknown = Error::new(ErrorCode::UnknownParam, "`first` has no parameter `n`")
        .with_found("n")
        .with_help("first");
    let usage = usage_of(&unknown).unwrap();
    assert_eq!(usage, "first COUNT*");
    assert!(!usage.contains('\n'), "{usage}");

    let report = failed_report("find", unknown.clone());
    for options in [
        RequestOptions::default(),
        RequestOptions {
            language: Some(Language::Pl),
            ..RequestOptions::default()
        },
    ] {
        let response = respond_with(&report, &options);
        let error = response.report.error.unwrap();
        assert_eq!(error.details[USAGE_DETAIL], json!(usage));
        let text = response.rendered.unwrap().text;
        assert!(
            text.lines().any(|line| line == format!("  usage {usage}")),
            "{text}"
        );
    }
    assert_eq!(
        localized(unknown.clone(), Language::En).details[USAGE_DETAIL],
        json!(usage)
    );
    assert_eq!(usage_of(&localized(unknown, Language::En)), None);
}

/// Covers the case: an error that is not about the call of a command has no signature.
#[test]
fn an_error_that_is_not_about_the_call_of_a_command_has_no_signature() {
    let other_code = Error::new(ErrorCode::NotFound, "no such file").with_help("read");
    assert_eq!(usage_of(&other_code), None);
    let without_topic = Error::new(ErrorCode::MissingParam, "`put` needs `dir`");
    assert_eq!(usage_of(&without_topic), None);
    let function = Error::new(ErrorCode::MissingParam, "`put` needs `dir`").with_help("put");
    assert_eq!(usage_of(&function), None);
    let report = failed_report("find", function);
    let response = respond_with(&report, &RequestOptions::default());
    assert!(response.report.error.unwrap().details.is_empty());
}

/// Covers the case: report kind is the effect command.
#[test]
fn report_kind_is_the_effect_command() {
    let bound: BoundDocument = serde_json::from_value(json!({
        "nurt": "1.0", "bound": "1.0", "catalog_rev": "cat-1", "corr_rev": "corr-1",
        "program": {"statements": [{
            "t": "pipeline",
            "head": {"t": "stage", "name": "find", "effect": "read", "phase": "source", "args": []},
            "stages": [{"t": "stage", "name": "remove", "effect": "local", "phase": "mutate", "args": []}]
        }]}
    }))
    .unwrap();
    assert_eq!(kind_of(&bound), ("remove".to_owned(), true));
    assert_eq!(
        kind_of(&nurt_testkit::fixtures::empty_program()),
        (PROGRAM_KIND.to_owned(), false)
    );
}

/// Covers the case: effect pipelines counts the pipelines with an effect stage.
#[test]
fn effect_pipelines_counts_the_pipelines_with_an_effect_stage() {
    let stage = |name: &str, effect: &str, phase: &str| json!({"t": "stage", "name": name, "effect": effect, "phase": phase, "args": []});
    let pipeline = |head: serde_json::Value, stages: Vec<serde_json::Value>| json!({"t": "pipeline", "head": head, "stages": stages});
    let bound = |statements: Vec<serde_json::Value>| -> BoundDocument {
        serde_json::from_value(json!({
            "nurt": "1.0", "bound": "1.0", "catalog_rev": "cat-1", "corr_rev": "corr-1",
            "program": {"statements": statements}
        }))
        .unwrap()
    };
    let read = || pipeline(stage("find", "read", "source"), Vec::new());
    let change = || {
        pipeline(
            stage("find", "read", "source"),
            vec![stage("remove", "local", "mutate")],
        )
    };
    assert_eq!(effect_pipelines(&bound(vec![read(), read()])), 0);
    assert_eq!(effect_pipelines(&bound(vec![read(), change()])), 1);
    assert_eq!(effect_pipelines(&bound(vec![change(), change()])), 2);
}

/// Checks that only an effect that selects targets can match nothing.
#[test]
fn only_an_effect_that_selects_targets_can_match_nothing() {
    let effect = |targets: Option<i64>| {
        let record = Record::new(RecordKind::Effect)
            .with("status", Value::Enum("ok".to_owned()))
            .with("kind", Value::Text("stop".to_owned()));
        match targets {
            Some(count) => record.with("targets", Value::Int(count)),
            None => record,
        }
    };
    // A command with changes lists them.
    assert!(targets_listed(true, [effect(None)].iter()));
    // `suspend`, `stop`, `trash.purge`: targets stated, no changes.
    assert!(!targets_listed(false, [effect(Some(1))].iter()));
    assert!(!targets_listed(
        false,
        [effect(Some(3)), effect(Some(0))].iter()
    ));
    // `git.fetch`: an effect that states no number of targets.
    assert!(!targets_listed(false, [effect(None)].iter()));
    // A selection that selected nothing, and an effect without records.
    assert!(targets_listed(false, [effect(Some(0))].iter()));
    assert!(targets_listed(false, std::iter::empty()));
    let other = Record::new(RecordKind::Job);
    assert!(targets_listed(false, [other].iter()));
    // A report of the log state selects no targets.
    let state = Record::new(RecordKind::LogState);
    assert!(!targets_listed(false, [state].iter()));
}

/// Covers the case: the entry of an undo or a redo is named by its effect record.
#[test]
fn the_entry_of_an_undo_or_a_redo_is_named_by_its_effect_record() {
    let effect = |kind: &str, op: i64| {
        Record::new(RecordKind::Effect)
            .with("kind", Value::Text(kind.to_owned()))
            .with("op", Value::Int(op))
    };
    assert_eq!(recorded_op(&[effect("undo", 7)]), Some(7));
    assert_eq!(recorded_op(&[effect("redo", 9)]), Some(9));
    assert_eq!(recorded_op(&[effect("stop", 5)]), None);
    let row = Record::new(RecordKind::Row).with("op", Value::Int(3));
    assert_eq!(recorded_op(&[row]), None);
    assert_eq!(recorded_op(&[]), None);
}

/// Covers the case: the entry of a run is named by its exec record.
#[test]
fn the_entry_of_a_run_is_named_by_its_exec_record() {
    let exec = |op: Option<i64>| {
        let record = Record::new(RecordKind::Exec);
        match op {
            Some(op) => record.with("op", Value::Int(op)),
            None => record,
        }
    };
    assert_eq!(run_op(&[exec(Some(12))]), Some(12));
    assert_eq!(run_op(&[exec(None)]), None);
    let row = Record::new(RecordKind::Row).with("op", Value::Int(3));
    assert_eq!(run_op(&[row]), None);
    assert_eq!(run_op(&[]), None);
}

/// Covers the case: the effect kind is the one of the effect command.
#[test]
fn the_effect_kind_is_the_one_of_the_effect_command() {
    let bound: BoundDocument = serde_json::from_value(json!({
        "nurt": "1.0", "bound": "1.0", "catalog_rev": "cat-1", "corr_rev": "corr-1",
        "program": {"statements": [{
            "t": "pipeline",
            "head": {"t": "stage", "name": "find", "effect": "read", "phase": "source", "args": []},
            "stages": [{"t": "stage", "name": "run", "effect": "process", "phase": "run", "args": []}]
        }]}
    }))
    .unwrap();
    assert_eq!(effect_kind_of(&bound), Some(EffectKind::Process));
    assert_eq!(
        effect_kind_of(&nurt_testkit::fixtures::empty_program()),
        None
    );
}

/// Covers the case: only a length that the call gave leaves the text whole.
#[test]
fn only_a_length_that_the_call_gave_leaves_the_text_whole() {
    assert!(gives_whole_text(true));
    assert!(!gives_whole_text(false));
}

/// Response of a `read` of a whole file whose text has a header line and
/// `lines` lines of `width` characters each.
fn read_response(options: &RequestOptions, lines: usize, width: usize) -> Response {
    let mut response = respond_with(&Report::new(ReportStatus::Ok, "read"), options);
    let mut text = String::from("read  matched 1 · shown 1");
    for number in 0..lines {
        text.push('\n');
        text.push_str(&format!("{number:0width$}"));
    }
    response.rendered.as_mut().expect("a text").text = text;
    response
}

/// Fits the response to the request for the tests.
fn fitted(engine: &Engine, response: Response, request: &Request) -> Response {
    let prepared = engine.prepare(request).unwrap();
    let program = ProgramRef::of(&json!(["read"]), Some("read \"/a/f\"".to_owned()));
    engine.fit_text(response, None, &prepared, Some(&program))
}

/// Returns the rendered text of the response for the tests.
fn text_of(response: &Response) -> &str {
    &response.rendered.as_ref().unwrap().text
}

/// Covers the case: a text up to the budget is given whole and a longer one in parts.
#[test]
fn a_text_up_to_the_budget_is_given_whole_and_a_longer_one_in_parts() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(&temp.path().join("state"));
    assert_eq!(
        nurt_contracts::config::OutputConfig::default().budget(),
        4000
    );
    let request = Request::program("read \"/a/f\"");
    // 52 lines of 60 characters: 3.1 kB, within the budget of 4000.
    let response = read_response(&request.options, 52, 60);
    let whole = text_of(&response).to_owned();
    let given = fitted(&engine, response, &request);
    assert_eq!(text_of(&given), whole);
    assert!(given.report.continuation.is_none());
    // 1500 lines of 100 characters: 150 kB, a file that is given in parts.
    let response = read_response(&request.options, 1500, 100);
    let given = fitted(&engine, response, &request);
    let continuation = given.report.continuation.as_ref().expect("a continuation");
    assert!(continuation.shown <= 4000, "{}", continuation.shown);
    assert!(text_of(&given).contains("; more: next, the rest: next all]"));
}

/// Covers the case: the conflicts of an undo preview become a notice and none leaves it out.
#[test]
fn the_conflicts_of_an_undo_preview_become_a_notice_and_none_leaves_it_out() {
    let conflict = |path: &str| {
        let mut fields = nurt_contracts::value::Fields::new();
        fields.insert("path".to_owned(), Value::Path(path.to_owned()));
        Value::Map(fields)
    };
    let record = |conflicts: Vec<Value>| {
        let mut after = nurt_contracts::value::Fields::new();
        after.insert("conflicts".to_owned(), Value::List(conflicts));
        Record::new(RecordKind::Effect).with("after", Value::Map(after))
    };
    let entry = preview_conflicts(&record(vec![conflict("/a/x.py"), conflict("/a/y.py")]))
        .expect("a notice");
    assert_eq!(entry.code, Notable::Conflicts);
    assert_eq!(entry.count, Some(2));
    let detail = entry.detail.unwrap();
    assert!(detail.contains("/a/x.py, /a/y.py"), "{detail}");
    assert!(detail.contains("E_LOG_CONFLICT"), "{detail}");
    assert!(preview_conflicts(&record(Vec::new())).is_none());
    assert!(preview_conflicts(&Record::new(RecordKind::Effect)).is_none());
}

/// Covers the case: a call overrides the budget of the configuration.
#[test]
fn a_call_overrides_the_budget_of_the_configuration() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(&temp.path().join("state"));
    let mut request = Request::program("read \"/a/f\"");
    request.options.budget_chars = Some(10_000);
    let response = read_response(&request.options, 100, 60);
    let whole = text_of(&response).to_owned();
    let given = fitted(&engine, response, &request);
    assert_eq!(text_of(&given), whole);
    request.options.budget_chars = Some(1000);
    let response = read_response(&request.options, 100, 60);
    let given = fitted(&engine, response, &request);
    let continuation = given.report.continuation.as_ref().expect("a continuation");
    assert!(continuation.shown <= 1000, "{}", continuation.shown);
}

/// Covers the case: an explicit max chars of zero gives the whole text of a huge file.
#[test]
fn an_explicit_max_chars_of_zero_gives_the_whole_text_of_a_huge_file() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(&temp.path().join("state"));
    let mut request = Request::program("read \"/a/f\"");
    request.options.max_chars = Some(0);
    let response = read_response(&request.options, 5000, 100);
    let whole = text_of(&response).to_owned();
    let given = fitted(&engine, response, &request);
    assert_eq!(text_of(&given), whole);
    assert!(given.report.continuation.is_none());
}

/// Covers the case: the limit of a read is the most lines of its text.
#[test]
fn the_limit_of_a_read_is_the_most_lines_of_its_text() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(&temp.path().join("state"));
    let mut request = Request::program("read \"/a/f\"");
    request.options.limit = Some(10);
    let response = read_response(&request.options, 30, 20);
    let whole = text_of(&response).to_owned();
    let given = fitted(&engine, response, &request);
    let (head, summary) = text_of(&given).rsplit_once('\n').unwrap();
    // The header line, ten lines and the summary line.
    assert_eq!(head.lines().count(), 11);
    assert_eq!(head, whole.lines().take(11).collect::<Vec<_>>().join("\n"));
    // The header line is not a line of the file.
    assert!(summary.contains("10 of 30 lines"), "{summary}");
    let continuation = given.report.continuation.as_ref().expect("a continuation");
    assert_eq!(continuation.unit, ContinuationUnit::Chars);
    let total = u64::try_from(whole.chars().count()).unwrap();
    assert_eq!(
        continuation.shown + u64::try_from(continuation.remaining).unwrap(),
        total
    );
    // A limit that the call did not give does not cut the lines.
    let plain = Request::program("read \"/a/f\"");
    let response = read_response(&plain.options, 80, 20);
    let given = fitted(&engine, response, &plain);
    assert_eq!(text_of(&given).lines().count(), 81);
    // Nor does a text that has no more lines than the limit.
    let response = read_response(&request.options, 10, 20);
    let given = fitted(&engine, response, &request);
    assert!(given.report.continuation.is_none());
    assert_eq!(text_of(&given).lines().count(), 11);
}

/// Covers the case: the summary counts the lines of the file and not the header.
#[test]
fn the_summary_counts_the_lines_of_the_file_and_not_the_header() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(&temp.path().join("state"));
    let mut request = Request::program("read \"/a/f\"");
    request.options.limit = Some(10);
    let response = read_response(&request.options, 100, 20);
    let given = fitted(&engine, response, &request);
    let (_, summary) = text_of(&given).rsplit_once('\n').unwrap();
    assert!(summary.contains("10 of 100 lines"), "{summary}");
}

/// Covers the case: a text is not cut when the call names a file for the result.
#[test]
fn a_text_is_not_cut_when_the_call_names_a_file_for_the_result() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(&temp.path().join("state"));
    let mut request = Request::program("read \"/a/f\"");
    request.options.save_to = Some(temp.path().join("r.json").to_string_lossy().into_owned());
    let response = read_response(&request.options, 5000, 100);
    let whole = text_of(&response).to_owned();
    let given = fitted(&engine, response, &request);
    assert_eq!(text_of(&given), whole);
    assert!(given.report.continuation.is_none());
}

/// Covers the case: a save to of the call is written even without items.
#[test]
fn a_save_to_of_the_call_is_written_even_without_items() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(&temp.path().join("state"));
    let file = temp.path().join("facts.json");
    let mut request = Request::program("remove");
    request.options.save_to = Some(file.to_string_lossy().into_owned());
    let prepared = engine.prepare(&request).unwrap();
    let response = engine.finish(removal(0), &prepared, None, Duration::ZERO);
    assert_eq!(response.report.result_file.as_deref(), file.to_str());
    let saved: Report = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved.kind, "remove");
}

/// Covers the case: the saved result is whole when the page and the text are cut.
#[test]
fn the_saved_result_is_whole_when_the_page_and_the_text_are_cut() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine_with("[output]\nfirst_chars = 30\n", &temp.path().join("state"));
    let file = temp.path().join("all.json");
    let mut request = Request::program("remove");
    request.options.limit = Some(5);
    request.options.save_to = Some(file.to_string_lossy().into_owned());
    let prepared = engine.prepare(&request).unwrap();
    let response = engine.finish(removal(40), &prepared, None, Duration::ZERO);
    assert_eq!(response.report.result_file.as_deref(), file.to_str());
    let saved: Report = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved.changes.len(), 40);
    assert_eq!(saved.next_cursor, None);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
