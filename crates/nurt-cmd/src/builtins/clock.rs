// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::builtins::clock
// Responsibility:   The commands date and time.
// Dependencies:     interp, jiff
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The commands `date` and `time`.
//!
//! | Form | Effect |
//! |---|---|
//! | `date /t` | writes the date as `Thu 12/03/2026` |
//! | `time /t` | writes the time as `07:20 PM` |
//! | `date`, `time` | writes the current value and asks for a new one; an empty answer keeps the clock |
//!
//! The interpreter does not set the clock of the system: a new value is
//! answered with `A required privilege is not held by the client.` and
//! ERRORLEVEL 1, the answer of a process without the privilege.

use jiff::ZonedDateTime;

use crate::builtins::Invocation;
use crate::builtins::core::trim_blanks;
use crate::interp::{Flow, Interpreter, LEVEL_FAILURE};

/// The message of an attempt to set the clock.
const PRIVILEGE_NOT_HELD: &str = "A required privilege is not held by the client.";

/// The date as `date /t` writes it.
fn short_date(now: &ZonedDateTime) -> String {
    now.strftime("%a %m/%d/%Y").to_string()
}

/// The time as `time /t` writes it.
fn short_time(now: &ZonedDateTime) -> String {
    now.strftime("%I:%M %p").to_string()
}

/// The time as the prompt of `time` shows it: hours in 24-hour form without
/// a leading zero, minutes, seconds and hundredths.
fn long_time(now: &ZonedDateTime) -> String {
    format!(
        "{}:{:02}:{:02}.{:02}",
        now.hour(),
        now.minute(),
        now.second(),
        now.subsec_nanosecond() / 10_000_000
    )
}

/// Whether `operand` is the switch `/t`.
fn is_show_only(operand: &str) -> bool {
    operand.eq_ignore_ascii_case("/t")
}

/// Shows `current`, asks `question` and reads the answer.
fn ask(
    interpreter: &mut Interpreter,
    invocation: &Invocation<'_>,
    current: &str,
    question: &str,
) -> Flow {
    invocation.io.write_line(1, current).ok();
    invocation.io.write_text(1, question).ok();
    let answer = invocation
        .io
        .read_line(0)
        .ok()
        .flatten()
        .unwrap_or_default();
    invocation.io.write_text(1, "\r\n").ok();
    if trim_blanks(&answer).is_empty() {
        return interpreter.finish(0);
    }
    interpreter.write_error(PRIVILEGE_NOT_HELD);
    interpreter.finish(LEVEL_FAILURE)
}

/// The `date` command.
pub(crate) fn date(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let operand = trim_blanks(invocation.arguments);
    let now = ZonedDateTime::now();
    if is_show_only(operand) {
        invocation.io.write_line(1, &short_date(&now)).ok();
        return interpreter.finish(0);
    }
    if !operand.is_empty() {
        interpreter.write_error(PRIVILEGE_NOT_HELD);
        return interpreter.finish(LEVEL_FAILURE);
    }
    ask(
        interpreter,
        invocation,
        &format!("The current date is: {}", short_date(&now)),
        "Enter the new date: (mm-dd-yy) ",
    )
}

/// The `time` command.
pub(crate) fn time(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let operand = trim_blanks(invocation.arguments);
    let now = ZonedDateTime::now();
    if is_show_only(operand) {
        invocation.io.write_line(1, &short_time(&now)).ok();
        return interpreter.finish(0);
    }
    if !operand.is_empty() {
        interpreter.write_error(PRIVILEGE_NOT_HELD);
        return interpreter.finish(LEVEL_FAILURE);
    }
    ask(
        interpreter,
        invocation,
        &format!("The current time is: {}", long_time(&now)),
        "Enter the new time: ",
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert on known inputs")]
mod tests {
    use super::*;
    use jiff::civil::date;
    use jiff::tz::TimeZone;

    /// Returns the evening date and time used by the tests.
    fn evening() -> ZonedDateTime {
        date(2026, 12, 3)
            .at(19, 5, 7, 250_000_000)
            .to_zoned_datetime(TimeZone::UTC)
            .unwrap()
    }

    /// Covers the case: short date has weekday and us order.
    #[test]
    fn short_date_has_weekday_and_us_order() {
        assert_eq!(short_date(&evening()), "Thu 12/03/2026");
    }

    /// Covers the case: short time is twelve hour with meridiem.
    #[test]
    fn short_time_is_twelve_hour_with_meridiem() {
        assert_eq!(short_time(&evening()), "07:05 PM");
    }

    /// Covers the case: long time has hundredths.
    #[test]
    fn long_time_has_hundredths() {
        assert_eq!(long_time(&evening()), "19:05:07.25");
    }

    /// Covers the case: switch is recognised in either case.
    #[test]
    fn switch_is_recognised_in_either_case() {
        assert!(is_show_only("/t"));
        assert!(is_show_only("/T"));
        assert!(!is_show_only("/x"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
