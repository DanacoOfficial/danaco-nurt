// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-sys/src/services/windows/scm_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (scm_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::cell::RefCell;

use super::*;

#[derive(Default)]
struct MockScm {
    states: RefCell<Vec<u32>>,
    dependents: Vec<String>,
    start_error: Option<u32>,
    stop_error: Option<u32>,
    calls: RefCell<Vec<&'static str>>,
}

impl MockScm {
    fn with_states(states: &[u32]) -> Self {
        Self {
            states: RefCell::new(states.iter().rev().copied().collect()),
            ..Self::default()
        }
    }
}

impl ScmOps for MockScm {
    fn state(&self, _name: &str) -> Result<u32, OsError> {
        let mut states = self.states.borrow_mut();
        Ok(if states.len() > 1 {
            states.pop().unwrap()
        } else {
            *states.last().unwrap()
        })
    }

    fn running_dependents(&self, _name: &str) -> Result<Vec<String>, OsError> {
        self.calls.borrow_mut().push("dependents");
        Ok(self.dependents.clone())
    }

    fn stop(&self, _name: &str) -> Result<(), OsError> {
        self.calls.borrow_mut().push("stop");
        self.stop_error.map_or(Ok(()), |code| {
            Err(OsError {
                code,
                message: String::new(),
            })
        })
    }

    fn start(&self, _name: &str) -> Result<(), OsError> {
        self.calls.borrow_mut().push("start");
        self.start_error.map_or(Ok(()), |code| {
            Err(OsError {
                code,
                message: String::new(),
            })
        })
    }

    fn pause(&self, _interval: Duration) {
        self.calls.borrow_mut().push("pause");
    }
}

#[test]
fn scm_state_and_start_type_mapping_tables() {
    let states = [
        (SERVICE_RUNNING, ServiceState::Running, "running"),
        (SERVICE_STOPPED, ServiceState::Stopped, "stopped"),
        (
            SERVICE_START_PENDING,
            ServiceState::Starting,
            "start_pending",
        ),
        (
            SERVICE_CONTINUE_PENDING,
            ServiceState::Starting,
            "continue_pending",
        ),
        (SERVICE_STOP_PENDING, ServiceState::Stopping, "stop_pending"),
        (SERVICE_PAUSED, ServiceState::Paused, "paused"),
        (SERVICE_PAUSE_PENDING, ServiceState::Paused, "pause_pending"),
        (99, ServiceState::Unknown, "99"),
    ];
    for (raw, state, name) in states {
        assert_eq!(map_state(raw), state);
        assert_eq!(state_name(raw), name);
    }
    let start_types = [
        (SERVICE_AUTO_START, false, StartType::Automatic, None),
        (
            SERVICE_AUTO_START,
            true,
            StartType::Automatic,
            Some("auto_start_delayed"),
        ),
        (
            SERVICE_BOOT_START,
            false,
            StartType::Automatic,
            Some("boot_start"),
        ),
        (
            SERVICE_SYSTEM_START,
            false,
            StartType::Automatic,
            Some("system_start"),
        ),
        (SERVICE_DEMAND_START, false, StartType::Manual, None),
        (SERVICE_DISABLED, false, StartType::Disabled, None),
        (9, false, StartType::Unknown, None),
    ];
    for (raw, delayed, start_type, os_raw) in start_types {
        assert_eq!(map_start_type(raw, delayed), (start_type, os_raw));
    }
    assert_eq!(scope_of(0x10), Some(ServiceScope::System));
    assert_eq!(scope_of(0x50), None);
    assert_eq!(scope_of(0xd0), Some(ServiceScope::User));
    assert_eq!(classify(ERROR_SERVICE_DOES_NOT_EXIST), Failure::NotFound);
    assert_eq!(classify(ERROR_ACCESS_DENIED), Failure::Privilege);
    assert_eq!(classify(ERROR_INVALID_NAME), Failure::NotFound);
    assert_eq!(classify(ERROR_SERVICE_REQUEST_TIMEOUT), Failure::Manager);
}

#[test]
fn scm_restart_waits_for_a_service_that_is_starting_before_it_stops_it() {
    let scm = MockScm::with_states(&[SERVICE_START_PENDING, SERVICE_RUNNING, SERVICE_STOPPED]);
    restart(&scm, "Spooler").unwrap();
    assert_eq!(*scm.calls.borrow(), ["dependents", "stop", "start"]);
    let stuck = MockScm::with_states(&[SERVICE_START_PENDING]);
    assert_eq!(
        restart(&stuck, "Spooler").unwrap_err(),
        RestartError::StartTimeout
    );
    assert!(!stuck.calls.borrow().contains(&"stop"));
}

#[test]
fn scm_restart_waits_for_a_service_that_is_stopping_without_a_second_stop() {
    let scm = MockScm::with_states(&[SERVICE_STOP_PENDING, SERVICE_STOP_PENDING, SERVICE_STOPPED]);
    restart(&scm, "Spooler").unwrap();
    assert_eq!(*scm.calls.borrow(), ["pause", "start"]);
}

#[test]
fn scm_empty_or_invalid_names_are_not_found_and_specific_exit_codes_are_reported() {
    assert_eq!(classify(ERROR_INVALID_NAME), Failure::NotFound);
    assert_eq!(exit_result(0, 5), None);
    assert_eq!(exit_result(1067, 0).as_deref(), Some("1067"));
    assert_eq!(exit_result(1066, 0).as_deref(), Some("1066"));
    assert_eq!(
        exit_result(1066, 42).as_deref(),
        Some("1066 (service exit code 42)")
    );
    let record = ServiceFacts {
        name: "Custom".to_owned(),
        exit_code: ERROR_SERVICE_SPECIFIC_ERROR,
        specific_exit_code: 42,
        ..ServiceFacts::default()
    }
    .to_record();
    assert_eq!(record.os_raw.unwrap()["service_exit_code"], Value::Int(42));
}

#[test]
fn only_the_program_of_a_command_line_gets_slashes() {
    assert_eq!(
        slash_program("\"C:\\Program Files\\App\\svc.exe\" -config C:\\conf\\a.ini"),
        "\"C:/Program Files/App/svc.exe\" -config C:\\conf\\a.ini"
    );
    assert_eq!(
        slash_program("C:\\Windows\\svc.exe /path D:\\x"),
        "C:/Windows/svc.exe /path D:\\x"
    );
    assert_eq!(slash_program("C:\\Windows\\svc.exe"), "C:/Windows/svc.exe");
    assert_eq!(slash_program("\"C:\\unterminated"), "\"C:/unterminated");
}

#[test]
fn scm_restart_with_running_dependents_service_error() {
    let scm = MockScm {
        dependents: vec!["Fax".to_owned(), "PrintWorkflow".to_owned()],
        ..MockScm::with_states(&[SERVICE_RUNNING])
    };
    let error = restart(&scm, "Spooler").unwrap_err();
    assert_eq!(
        error,
        RestartError::Dependents(vec!["Fax".to_owned(), "PrintWorkflow".to_owned()])
    );
    assert_eq!(error.os_code(), "dependent_services_running");
    assert!(error.message().contains("Fax, PrintWorkflow"));
    assert_eq!(*scm.calls.borrow(), ["dependents"]);
}

#[test]
fn restart_stops_waits_and_starts() {
    let scm = MockScm::with_states(&[SERVICE_RUNNING, SERVICE_STOP_PENDING, SERVICE_STOPPED]);
    restart(&scm, "Spooler").unwrap();
    assert_eq!(
        *scm.calls.borrow(),
        ["dependents", "stop", "pause", "start"]
    );
    let stopped = MockScm::with_states(&[SERVICE_STOPPED]);
    restart(&stopped, "Spooler").unwrap();
    assert_eq!(*stopped.calls.borrow(), ["start"]);
    let racing = MockScm {
        start_error: Some(ERROR_SERVICE_ALREADY_RUNNING),
        ..MockScm::with_states(&[SERVICE_STOPPED])
    };
    restart(&racing, "Spooler").unwrap();
}

#[test]
fn restart_reports_timeout_and_start_errors() {
    let stuck = MockScm::with_states(&[SERVICE_STOP_PENDING]);
    let error = restart(&stuck, "Spooler").unwrap_err();
    assert_eq!(error, RestartError::StopTimeout);
    assert_eq!(error.os_code(), "1053");
    assert!(error.message().contains("30 seconds"));
    let disabled = MockScm {
        start_error: Some(1058),
        ..MockScm::with_states(&[SERVICE_STOPPED])
    };
    let error = restart(&disabled, "Spooler").unwrap_err();
    assert_eq!(error.os_code(), "1058");
    assert_eq!(error.message(), "");
}

#[test]
fn restart_stop_of_a_service_that_is_not_active_continues_and_other_errors_end_it() {
    let finished = MockScm {
        stop_error: Some(ERROR_SERVICE_NOT_ACTIVE),
        ..MockScm::with_states(&[SERVICE_RUNNING, SERVICE_STOPPED])
    };
    restart(&finished, "Spooler").unwrap();
    assert_eq!(*finished.calls.borrow(), ["dependents", "stop", "start"]);
    let refused = MockScm {
        stop_error: Some(ERROR_ACCESS_DENIED),
        ..MockScm::with_states(&[SERVICE_RUNNING])
    };
    let error = restart(&refused, "Spooler").unwrap_err();
    assert_eq!(
        error,
        RestartError::Os(OsError {
            code: ERROR_ACCESS_DENIED,
            message: String::new(),
        })
    );
    assert_eq!(error.os_code(), "5");
    assert_eq!(*refused.calls.borrow(), ["dependents", "stop"]);
}

#[test]
fn restart_gives_up_when_the_service_does_not_stop_within_the_timeout() {
    let stuck = MockScm::with_states(&[SERVICE_RUNNING, SERVICE_STOP_PENDING]);
    assert_eq!(
        restart(&stuck, "Spooler").unwrap_err(),
        RestartError::StopTimeout
    );
    let calls = stuck.calls.borrow();
    let pauses = calls.iter().filter(|call| **call == "pause").count();
    assert_eq!(
        u128::try_from(pauses).unwrap(),
        STOP_TIMEOUT.as_millis() / POLL_INTERVAL.as_millis()
    );
    assert!(!calls.contains(&"start"));
}

#[test]
fn tolerate_accepts_only_the_given_code() {
    let error = |code| OsError {
        code,
        message: "text".to_owned(),
    };
    assert_eq!(tolerate(Ok(()), ERROR_SERVICE_NOT_ACTIVE), Ok(()));
    assert_eq!(
        tolerate(
            Err(error(ERROR_SERVICE_NOT_ACTIVE)),
            ERROR_SERVICE_NOT_ACTIVE
        ),
        Ok(())
    );
    assert_eq!(
        tolerate(
            Err(error(ERROR_SERVICE_ALREADY_RUNNING)),
            ERROR_SERVICE_NOT_ACTIVE
        ),
        Err(error(ERROR_SERVICE_ALREADY_RUNNING))
    );
}

#[test]
fn restart_error_messages_name_the_cause() {
    let os = RestartError::Os(OsError {
        code: 1058,
        message: "disabled".to_owned(),
    });
    assert_eq!(os.os_code(), "1058");
    assert_eq!(os.message(), "disabled");
    let dependents = RestartError::Dependents(vec!["Fax".to_owned()]);
    assert_eq!(
        dependents.message(),
        "running services depend on it: Fax; stop them first"
    );
}

#[test]
fn per_user_service_templates_have_no_scope_and_instances_have_the_user_scope() {
    let facts = |service_type| ServiceFacts {
        name: "CDPUserSvc".to_owned(),
        service_type,
        ..ServiceFacts::default()
    };
    assert_eq!(facts(0x60).to_record().scope, None);
    assert_eq!(facts(0xe0).to_record().scope, Some(ServiceScope::User));
    let record = ServiceFacts {
        path: Some("\"C:\\Program Files\\App\\svc.exe\" -k group".to_owned()),
        ..facts(0x10)
    }
    .to_record();
    assert_eq!(
        record.path.unwrap().as_str(),
        "\"C:/Program Files/App/svc.exe\" -k group"
    );
    assert_eq!(record.os_raw.unwrap()["service_type"], Value::Int(0x10));
}

#[test]
fn facts_map_to_service_record() {
    let facts = ServiceFacts {
        name: "Spooler".to_owned(),
        display_name: Some("Print Spooler".to_owned()),
        state: SERVICE_RUNNING,
        pid: 1200,
        service_type: 0x110,
        start_type: Some(SERVICE_AUTO_START),
        delayed: true,
        path: Some("C:\\Windows\\System32\\spoolsv.exe".to_owned()),
        account: Some("LocalSystem".to_owned()),
        description: Some(String::new()),
        exit_code: 1067,
        specific_exit_code: 0,
    };
    let record = facts.to_record();
    assert_eq!(record.state, ServiceState::Running);
    assert_eq!(record.start_type, StartType::Automatic);
    assert_eq!(record.pid, Some(1200));
    assert_eq!(record.scope, Some(ServiceScope::System));
    assert_eq!(record.description, None);
    assert_eq!(
        record.path.unwrap().as_str(),
        "C:/Windows/System32/spoolsv.exe"
    );
    let os_raw = record.os_raw.unwrap();
    assert_eq!(
        os_raw["start_type"],
        Value::Text("auto_start_delayed".into())
    );
    assert_eq!(os_raw["exit_code"], Value::Int(1067));
    let unread = ServiceFacts {
        name: "Locked".to_owned(),
        ..ServiceFacts::default()
    }
    .to_record();
    assert_eq!(unread.start_type, StartType::Unknown);
    assert_eq!(unread.pid, None);
    assert_eq!(unread.state, ServiceState::Unknown);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
