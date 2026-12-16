// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-exec/src/tests/outcome.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (outcome).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::value::RecordKind;

use super::*;

/// The entry of the applied effect replaces the entry of the plan for the same
/// reason and path; an entry of another path or reason is added.
#[test]
fn the_applied_entry_replaces_the_planned_one_of_the_same_target() {
    use nurt_contracts::report::{Irreversible, IrreversibleEntry};
    let entry = |path: &str, detail: &str| {
        let mut entry = IrreversibleEntry::new(Irreversible::TooLargeForTrash);
        entry.path = Some(path.to_owned());
        entry.detail = Some(detail.to_owned());
        entry
    };
    let mut report = EffectReport::planned("remove", &EffectPlan::new());
    report.add_irreversible(&[entry("/a", "would not be kept")]);
    report.add_irreversible(&[entry("/a", "was not kept"), entry("/b", "was not kept")]);
    assert_eq!(report.irreversible.len(), 2);
    assert_eq!(
        report.irreversible[0].detail.as_deref(),
        Some("was not kept")
    );
    assert_eq!(report.irreversible[1].path.as_deref(), Some("/b"));
}

#[test]
fn named_list_of_records_becomes_a_stream() {
    let record = Record::new(RecordKind::Entry).with("size", Value::Int(1));
    let data = ResultData::from_value(Value::List(vec![Value::Record(record.clone())]));
    assert_eq!(data.records, vec![record]);
    assert!(data.value.is_none());
    assert_eq!(data.to_value().as_list().map(<[Value]>::len), Some(1));
}

#[test]
fn other_values_stay_single_values() {
    let data = ResultData::from_value(Value::List(vec![Value::Int(3)]));
    assert!(data.records.is_empty());
    assert_eq!(data.to_value(), Value::List(vec![Value::Int(3)]));
    let input = data.into_input();
    assert!(matches!(input.data, StageData::Value(_)));
}

#[test]
fn collect_stops_at_the_record_limit() {
    let records = vec![Record::new(RecordKind::Entry); 3];
    let input = StageInput::records(RecordStream::from_records(records));
    let error = ResultData::collect(input, 2)
        .err()
        .map(|error| error.code());
    assert_eq!(error, Some(nurt_contracts::error::ErrorCode::Limit));
}

#[test]
fn empty_named_list_stays_an_empty_record_stream() {
    let data = ResultData::from_value(Value::List(Vec::new()));
    assert!(data.records.is_empty());
    assert!(data.value.is_none());
    assert_eq!(data.to_value(), Value::List(Vec::new()));
}

#[test]
fn failure_of_another_code_than_a_stage_carries_no_partial_read() {
    let items = std::iter::once(Ok(Record::new(RecordKind::Entry)))
        .chain(std::iter::once(Err(Error::new(ErrorCode::Io, "broken"))));
    let input = StageInput::records(RecordStream::new(items));
    let error = ResultData::collect(input, 10).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Io);
    assert!(!error.details.contains_key(PARTIAL_READ));
}

#[test]
fn failed_stage_carries_the_count_and_a_sample_of_the_records_read() {
    let items = (0..12)
        .map(|_| Ok(Record::new(RecordKind::Entry)))
        .chain(std::iter::once(Err(Error::new(
            ErrorCode::StageFailed,
            "broken",
        ))));
    let input = StageInput::records(RecordStream::new(items));
    let error = ResultData::collect(input, 100).unwrap_err();
    let partial = &error.details[PARTIAL_READ];
    assert_eq!(partial["count"], 12);
    assert_eq!(
        partial["records"].as_array().map(Vec::len),
        Some(PARTIAL_READ_SAMPLE)
    );
}

#[test]
fn script_outcome_takes_status_of_last_operation() {
    let mut outcome = Outcome::new(Instant::UNIX_EPOCH);
    let mut operation = OperationOutcome::new(0);
    operation.status = ReportStatus::Planned;
    outcome.push(operation);
    assert_eq!(outcome.status, ReportStatus::Planned);
    assert!(outcome.is_ok());
    assert_eq!(outcome.last().map(|last| last.index), Some(0));
}

/// A report of an effect that was not applied keeps the notes about the
/// context of the plan and loses the notes that state a finished effect.
#[test]
fn a_report_that_was_not_applied_keeps_no_note_of_a_finished_effect() {
    let mut plan = EffectPlan::new();
    plan.notable = vec![
        NotableEntry::new(Notable::OverwroteExisting),
        NotableEntry::new(Notable::FileEmptied),
        NotableEntry::new(Notable::SizeShrunk),
        NotableEntry::new(Notable::OutsideProject),
    ];
    let mut outcome = OperationOutcome::new(0);
    outcome.effect = Some(EffectReport::planned("write", &plan));
    outcome.fail(Error::new(ErrorCode::RolledBack, "rolled back"));
    let codes = |outcome: &OperationOutcome| -> Vec<Notable> {
        let effect = outcome.effect.as_ref();
        effect.map_or_else(Vec::new, |e| e.notable.iter().map(|n| n.code).collect())
    };
    assert_eq!(codes(&outcome), vec![Notable::OutsideProject]);
    let mut applied = OperationOutcome::new(0);
    let mut report = EffectReport::planned("write", &plan);
    report.applied = true;
    applied.effect = Some(report);
    applied.fail(Error::new(ErrorCode::StageFailed, "stopped"));
    assert_eq!(codes(&applied).len(), 4);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
