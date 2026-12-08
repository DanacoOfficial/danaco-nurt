// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-proc/src/stage/jobs/control_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (control_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::stage::ArgValue;
use nurt_contracts::value::Value;

use super::*;

fn signal_of(name: Option<&str>) -> Result<StopSignal> {
    let mut args = BoundArgs::new("stop");
    if let Some(name) = name {
        args.insert(
            "signal",
            ArgValue::Value(Value::Enum(name.to_owned())),
            false,
        );
    }
    Control::signal(&args)
}

#[test]
fn the_signal_defaults_to_terminate_and_must_have_a_known_name() {
    let standard = |signal| StopSignal::Standard(signal);
    assert_eq!(signal_of(None).unwrap(), standard(Signal::Terminate));
    assert_eq!(signal_of(Some("kill")).unwrap(), standard(Signal::Kill));
    assert_eq!(
        signal_of(Some("interrupt")).unwrap(),
        standard(Signal::Interrupt)
    );
    assert_eq!(signal_of(Some("hangup")).unwrap(), standard(Signal::Hangup));
    assert_eq!(
        signal_of(Some("term")).unwrap(),
        standard(Signal::Terminate)
    );
    assert_eq!(
        signal_of(Some("SIGINT")).unwrap(),
        standard(Signal::Interrupt)
    );
    let error = signal_of(Some("bogus")).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
}

#[test]
fn any_other_signal_of_the_system_is_accepted_by_name_or_number() {
    let usr1 = SignalSpec::parse("USR1").unwrap();
    assert_eq!(signal_of(Some("usr1")).unwrap(), StopSignal::Other(usr1));
    assert_eq!(signal_of(Some("SIGUSR1")).unwrap(), StopSignal::Other(usr1));
    assert_eq!(
        signal_of(Some("quit")).unwrap(),
        StopSignal::Other(SignalSpec::parse("QUIT").unwrap())
    );
    let mut args = BoundArgs::new("stop");
    args.insert("signal", ArgValue::Value(Value::Int(9)), false);
    assert_eq!(
        Control::signal(&args).unwrap(),
        StopSignal::Standard(Signal::Kill)
    );
}

#[test]
fn every_command_has_its_name_action_and_irreversible_marker() {
    assert_eq!(Kind::Stop.name(), "stop");
    assert_eq!(Kind::Suspend.name(), "suspend");
    assert_eq!(Kind::Resume.name(), "resume");
    assert_eq!(Kind::Stop.action(), Action::Stop);
    assert_eq!(Kind::Suspend.action(), Action::Suspend);
    assert_eq!(Kind::Resume.action(), Action::Resume);
    assert_eq!(Kind::Stop.irreversible(), Irreversible::ProcessStopped);
    assert_eq!(
        Kind::Suspend.irreversible(),
        Irreversible::ProcessStateChanged
    );
    assert_eq!(
        Kind::Resume.irreversible(),
        Irreversible::ProcessStateChanged
    );
}

#[test]
fn the_marker_and_the_effect_name_the_job() {
    let entry = marker(Kind::Stop, "j7");
    assert_eq!(entry.detail.as_deref(), Some("job j7"));
    assert_eq!(entry.reason, Irreversible::ProcessStopped);
    let job = Job {
        id: "j7".to_owned(),
        ..Job::default()
    };
    let record = effect("stop", job, entry);
    assert_eq!(record.target.as_deref(), Some("job:j7"));
    assert_eq!(record.action.as_deref(), Some("stop"));
    assert_eq!(record.kind, "stop");
    assert_eq!(record.targets, Some(1));
    assert_eq!(record.status, EffectStatus::Ok);
    assert_eq!(record.irreversible.map(|entries| entries.len()), Some(1));
    assert_eq!(record.job.map(|job| job.id), Some("j7".to_owned()));
}

#[test]
fn the_descriptors_accept_only_job_records() {
    for kind in [Kind::Stop, Kind::Suspend, Kind::Resume] {
        let descriptor = StageImpl::descriptor(&Control::new(kind, crate::api::components()));
        assert_eq!(descriptor.command, kind.name());
        assert!(!descriptor.source);
        assert_eq!(descriptor.input, InputKinds::Only(vec![RecordKind::Job]));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
