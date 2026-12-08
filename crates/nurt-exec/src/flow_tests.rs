// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-exec/src/flow_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (flow_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::stage::{CancelReason, CancelToken};
use nurt_contracts::value::Value;
use nurt_testkit::clock::VirtualClock;
use nurt_testkit::host::TestHost;

use super::*;

fn records(kinds: &[RecordKind]) -> StageInput<'static> {
    StageInput::records(RecordStream::from_records(
        kinds.iter().map(|kind| Record::new(*kind)).collect(),
    ))
}

fn codes(input: StageInput<'_>) -> Vec<std::result::Result<RecordKind, ErrorCode>> {
    match input.data {
        StageData::Records(stream) => stream
            .map(|item| item.map(|record| record.kind).map_err(|error| error.code()))
            .collect(),
        _ => Vec::new(),
    }
}

#[test]
fn errors_keep_an_existing_step() {
    let error = Error::new(ErrorCode::Assert, "no").with_stage(ExecStep::Check);
    assert_eq!(
        at_step(error, ExecStep::After).stage(),
        Some(ExecStep::Check)
    );
    let error = Error::new(ErrorCode::Io, "no");
    assert_eq!(
        at_step(error, ExecStep::Apply).stage(),
        Some(ExecStep::Apply)
    );
}

#[test]
fn phases_map_to_their_first_step() {
    assert_eq!(step_of(Phase::Source), ExecStep::Read);
    assert_eq!(step_of(Phase::Transform), ExecStep::Read);
    assert_eq!(step_of(Phase::Check), ExecStep::Check);
    assert_eq!(step_of(Phase::Run), ExecStep::Plan);
    assert_eq!(step_of(Phase::Mutate), ExecStep::Plan);
    assert_eq!(step_of(Phase::After), ExecStep::After);
    assert_eq!(step_of(Phase::Verify), ExecStep::Verify);
}

#[test]
fn kind_guard_stops_at_a_foreign_record() {
    let guarded = guard_kinds(
        records(&[RecordKind::Entry, RecordKind::Exec, RecordKind::Entry]),
        "remove",
        &InputKinds::Only(vec![RecordKind::Entry]),
    );
    assert_eq!(
        codes(guarded),
        [
            Ok(RecordKind::Entry),
            Err(ErrorCode::Type),
            Ok(RecordKind::Entry)
        ]
    );
    let open = guard_kinds(records(&[RecordKind::Exec]), "count", &InputKinds::Any);
    assert_eq!(codes(open), [Ok(RecordKind::Exec)]);
    let value = guard_kinds(
        StageInput::value(Value::Int(1)),
        "count",
        &InputKinds::Only(vec![RecordKind::Entry]),
    );
    assert!(matches!(value.data, StageData::Value(_)));
}

#[test]
fn tagged_output_checks_cancellation_and_sets_the_step() {
    let cancel = CancelToken::new();
    let ctx = ExecCtx::builder(Arc::new(VirtualClock::new()), Arc::new(TestHost::linux()))
        .cancel(cancel.clone())
        .build();
    let output = StageOutput::records(RecordStream::from_records(vec![
        Record::new(RecordKind::Entry),
        Record::new(RecordKind::Entry),
    ]));
    let StageData::Records(mut stream) = tag_output(output, ExecStep::Read, &ctx).data else {
        panic!("records expected");
    };
    assert!(matches!(stream.next(), Some(Ok(_))));
    cancel.cancel(CancelReason::Requested);
    let error = stream.next().and_then(Result::err).unwrap();
    assert_eq!(error.code(), ErrorCode::Cancelled);
    assert_eq!(error.stage(), Some(ExecStep::Read));
    assert!(stream.next().is_none());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
