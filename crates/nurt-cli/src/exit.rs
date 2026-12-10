// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::exit
// Responsibility:   Exit codes of the `nurt` executable.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Exit codes of the `nurt` executable.
//!
//! The codes of a program follow the status of its report and the interface
//! status of its error ([`ErrorCode::abi`]), so that the command line and the
//! C interface describe the same outcomes.

use nurt_contracts::error::{AbiStatus, ErrorCode};
use nurt_contracts::report::{Report, ReportStatus};
use nurt_contracts::value::Value;

/// The program finished (`ok`, `planned` or `running`).
pub const SUCCESS: u8 = 0;
/// The program failed with a language or execution error.
pub const FAILURE: u8 = 1;
/// The command line is invalid.
pub const USAGE: u8 = 2;
/// The subcommand is not available in this build.
pub const UNAVAILABLE: u8 = 3;
/// The program exceeded its time limit.
pub const TIMEOUT: u8 = 4;
/// Internal error.
pub const INTERNAL: u8 = 70;
/// The program was cancelled (interrupted).
pub const CANCELLED: u8 = 130;

/// Exit code of an error code.
#[must_use]
pub fn for_error_code(code: ErrorCode) -> u8 {
    match code.abi() {
        AbiStatus::Timeout => TIMEOUT,
        AbiStatus::Cancelled => CANCELLED,
        AbiStatus::Internal => INTERNAL,
        _ => FAILURE,
    }
}

/// Exit code of a report: success for `ok`, `planned` and `running` without an
/// error, the code of the error otherwise. A report with status `ok` that
/// carries an error (a check that failed after the effect was applied) exits
/// with the code of the error, so that a script does not go on after it.
#[must_use]
pub fn for_report(report: &Report) -> u8 {
    let error = |report: &Report| {
        report
            .error
            .as_ref()
            .map_or(FAILURE, |error| for_error_code(error.code))
    };
    match report.status {
        ReportStatus::Ok | ReportStatus::Planned | ReportStatus::Running => {
            if report.error.is_some() {
                error(report)
            } else if let Some(code) = report.exit {
                code
            } else {
                program_code(report).unwrap_or(SUCCESS)
            }
        }
        _ => error(report),
    }
}

/// Exit code of the program that a report describes, when it ran one and it
/// ended with a code other than 0: the code of the program, or 1 when the code
/// does not fit the range of an exit code.
fn program_code(report: &Report) -> Option<u8> {
    let Some(Value::Int(code)) = report.exec.as_ref().and_then(|exec| exec.get("exit_code")) else {
        return None;
    };
    if *code == 0 {
        return None;
    }
    Some(
        u8::try_from(*code)
            .ok()
            .filter(|code| *code != 0)
            .unwrap_or(FAILURE),
    )
}

#[cfg(test)]
mod tests {
    use nurt_contracts::error::Error;
    use nurt_contracts::value::{Record, RecordKind};

    use super::*;

    /// Builds the report of a run with the exit code.
    fn ran(code: i64) -> Report {
        let mut report = Report::new(ReportStatus::Ok, "run");
        report.exec = Some(Record::new(RecordKind::Exec).with("exit_code", Value::Int(code)));
        report
    }

    /// Covers the case: a program that ended with a code gives that code.
    #[test]
    fn a_program_that_ended_with_a_code_gives_that_code() {
        assert_eq!(for_report(&ran(0)), SUCCESS);
        assert_eq!(for_report(&ran(7)), 7);
        assert_eq!(for_report(&ran(256)), FAILURE);
        assert_eq!(for_report(&ran(-1)), FAILURE);
    }

    /// Covers the case: the code of an exit statement is the code of the process.
    #[test]
    fn the_code_of_an_exit_statement_is_the_code_of_the_process() {
        let mut report = Report::new(ReportStatus::Ok, "remove");
        report.exit = Some(3);
        assert_eq!(for_report(&report), 3);
        report.exit = Some(0);
        assert_eq!(for_report(&report), SUCCESS);
    }

    /// Builds the report of a failed removal with the error code.
    fn failed(code: ErrorCode) -> Report {
        let mut report = Report::new(ReportStatus::Failed, "remove");
        report.error = Some(Error::new(code, "failed"));
        report
    }

    /// Covers the case: successful statuses exit with zero.
    #[test]
    fn successful_statuses_exit_with_zero() {
        for status in [
            ReportStatus::Ok,
            ReportStatus::Planned,
            ReportStatus::Running,
        ] {
            assert_eq!(for_report(&Report::new(status, "find")), SUCCESS);
        }
    }

    /// Covers the case: a check that failed after the effect exits with its error code.
    #[test]
    fn a_check_that_failed_after_the_effect_exits_with_its_error_code() {
        let mut report = Report::new(ReportStatus::Ok, "remove");
        report.error = Some(Error::new(ErrorCode::Assert, "check failed"));
        assert_eq!(for_report(&report), FAILURE);
        report.error = Some(Error::new(ErrorCode::Timeout, "too slow"));
        assert_eq!(for_report(&report), TIMEOUT);
    }

    /// Covers the case: failures follow the interface status of the error.
    #[test]
    fn failures_follow_the_interface_status_of_the_error() {
        assert_eq!(for_report(&failed(ErrorCode::Timeout)), TIMEOUT);
        assert_eq!(for_report(&failed(ErrorCode::Cancelled)), CANCELLED);
        assert_eq!(for_report(&failed(ErrorCode::Internal)), INTERNAL);
        assert_eq!(for_report(&failed(ErrorCode::UnknownCommand)), FAILURE);
    }

    /// Covers the case: the codes are those of the reference.
    #[test]
    fn the_codes_are_those_of_the_reference() {
        assert_eq!(
            [
                SUCCESS,
                FAILURE,
                USAGE,
                UNAVAILABLE,
                TIMEOUT,
                INTERNAL,
                CANCELLED
            ],
            [0, 1, 2, 3, 4, 70, 130]
        );
    }

    /// Covers the case: errors of the text and of the storage exit with one.
    #[test]
    fn errors_of_the_text_and_of_the_storage_exit_with_one() {
        for code in [
            ErrorCode::Syntax,
            ErrorCode::NotFound,
            ErrorCode::Unsupported,
            ErrorCode::UnknownCommand,
        ] {
            assert_eq!(for_error_code(code), FAILURE, "{code:?}");
        }
    }

    /// Covers the case: a failed status with each special error takes its code.
    #[test]
    fn a_failed_status_with_each_special_error_takes_its_code() {
        for (code, expected) in [
            (ErrorCode::Timeout, TIMEOUT),
            (ErrorCode::Cancelled, CANCELLED),
            (ErrorCode::Internal, INTERNAL),
            (ErrorCode::Syntax, FAILURE),
        ] {
            assert_eq!(for_report(&failed(code)), expected, "{code:?}");
            let mut rolled_back = Report::new(ReportStatus::RolledBack, "remove");
            rolled_back.error = Some(Error::new(code, "failed"));
            assert_eq!(for_report(&rolled_back), expected, "{code:?}");
        }
    }

    /// Covers the case: failure without an error exits with one.
    #[test]
    fn failure_without_an_error_exits_with_one() {
        let report = Report::new(ReportStatus::RolledBack, "remove");
        assert_eq!(for_report(&report), FAILURE);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
