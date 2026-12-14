// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/powershell_scheduled_tasks.rs
// Responsibility:   Tests of the translation of scheduled tasks and of `schtasks` to the commands of `schedule`.
// Dependencies:     nurt_contracts, nurt_correct
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Tests of the translation of scheduled tasks and of `schtasks` to the
//! commands of `schedule`.

use nurt_contracts::error::ErrorCode;
use nurt_correct::powershell::{Mode, TranslateContext, translate_with};

/// Script mode without `base`.
fn script() -> TranslateContext<'static> {
    TranslateContext {
        mode: Mode::Script,
        ..TranslateContext::default()
    }
}

/// The text of the translation of one statement, or the code of its error.
fn outcome(input: &str) -> Result<String, ErrorCode> {
    match translate_with(input, &script()) {
        Some(Ok(translation)) => Ok(translation.text()),
        Some(Err(error)) => Err(error.code),
        None => panic!("{input:?} is not a PowerShell habit"),
    }
}

#[test]
fn the_cmdlets_of_a_task_are_the_commands_of_a_schedule() {
    for (input, expected) in [
        (
            "Start-ScheduledTask -TaskName Backup",
            "schedule.run \"Backup\"",
        ),
        (
            "Unregister-ScheduledTask -TaskName Backup -Confirm:$false",
            "schedule.remove \"Backup\"",
        ),
        (
            "Disable-ScheduledTask -TaskPath '\\Nurt\\' -TaskName Backup",
            "schedule.pause \"Backup\"",
        ),
        ("Enable-ScheduledTask Backup", "schedule.resume \"Backup\""),
    ] {
        assert_eq!(outcome(input).as_deref(), Ok(expected), "{input}");
    }
}

#[test]
fn schtasks_options_are_the_commands_of_a_schedule() {
    for (input, expected) in [
        (
            "schtasks /delete /tn Backup /f",
            "schedule.remove \"Backup\"",
        ),
        ("schtasks /run /tn Backup", "schedule.run \"Backup\""),
        (
            "schtasks /change /tn Backup /disable",
            "schedule.pause \"Backup\"",
        ),
        (
            "schtasks /change /tn Backup /enable",
            "schedule.resume \"Backup\"",
        ),
        ("schtasks /query /tn Backup", "schedule.list \"Backup\""),
        ("schtasks /query", "schedule.list"),
    ] {
        assert_eq!(outcome(input).as_deref(), Ok(expected), "{input}");
    }
}

#[test]
fn schtasks_create_gives_a_cron_expression_or_an_interval() {
    assert_eq!(
        outcome("schtasks /create /tn Backup /tr C:\\backup.cmd /sc daily /st 03:00").as_deref(),
        Ok("schedule.create \"Backup\" cron: \"0 3 * * *\" action: (run [\"C:/backup.cmd\"])")
    );
    assert_eq!(
        outcome("schtasks /create /tn Poll /tr \"C:\\bin\\poll.exe --once\" /sc minute /mo 15")
            .as_deref(),
        Ok("schedule.create \"Poll\" every: 15m action: (run [\"C:/bin/poll.exe\", \"--once\"])")
    );
    assert_eq!(
        outcome("schtasks /create /tn Hourly /tr C:\\a.exe /sc hourly /mo 4 /st 00:30").as_deref(),
        Ok("schedule.create \"Hourly\" cron: \"30 */4 * * *\" action: (run [\"C:/a.exe\"])")
    );
}

#[test]
fn forms_without_a_translation_are_uncorrectable() {
    for input in [
        "schtasks /create /tn Backup /tr C:\\backup.cmd /sc weekly",
        "schtasks /create /tn Backup /sc daily",
        "schtasks /create /tn Backup /tr C:\\backup.cmd /sc daily /st 25:00",
        "schtasks /create /tn Backup /tr C:\\backup.cmd /sc minute /mo 0",
        "schtasks /change /tn Backup /tr C:\\other.cmd",
        "schtasks /delete",
        "schtasks",
        "Register-ScheduledTask -TaskName Backup -Action $action -Trigger $trigger",
    ] {
        assert_eq!(outcome(input), Err(ErrorCode::Uncorrectable), "{input}");
    }
}
