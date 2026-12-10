// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::utility::date
// Responsibility:   Get-Date, Set-Date, New-TimeSpan and Start-Sleep.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `Get-Date`, `Set-Date`, `New-TimeSpan` and `Start-Sleep`.

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::value::{DateTimeKind, TICKS_PER_SECOND};
use nurt_ps_runtime::{
    CmdletContext, CommandRegistry, ErrorCategory, Platform, PsDateTime, PsTimeSpan, RuntimeError,
    Value,
};

use crate::clock::{
    TICKS_PER_DAY, civil_of, days_in_month, format_net, format_ufmt, now_utc, ticks_of, to_local,
    to_utc,
};
use crate::program::Prog;
use crate::support::{Args, Flow, Run, Spec, nothing, p, run_change, sw};

const MODULE: &str = "Microsoft.PowerShell.Utility";

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    register_get_date(registry, platform);
    register_new_timespan(registry, platform);
}

/// Performs the step of `register` that covers `Get-Date`.
fn register_get_date(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new("Get-Date", MODULE, "Gets the current date and time.")
        .params(vec![
            p("Date", "datetime")
                .position(0)
                .from_pipeline()
                .from_property()
                .aliases(&["LastWriteTime"]),
            p("Year", "int"),
            p("Month", "int"),
            p("Day", "int"),
            p("Hour", "int"),
            p("Minute", "int"),
            p("Second", "int"),
            p("Millisecond", "int"),
            p("DisplayHint", "string").one_of(&["Date", "Time", "DateTime"]),
            p("Format", "string").position(1),
            p("UFormat", "string"),
            sw("AsUTC"),
        ])
        .output(&["System.DateTime", "System.String"])
        .add(registry, platform, || {
            Flow::boxed((), get_date_step, nothing)
        });

    Spec::new("Set-Date", MODULE, "Sets the system date and time.")
        .should_process(ConfirmImpact::Medium)
        .params(vec![
            p("Date", "datetime").position(0).mandatory(),
            p("Adjust", "timespan").position(0),
            p("DisplayHint", "string"),
        ])
        .output(&["System.DateTime"])
        .add(registry, platform, || {
            Flow::boxed((), set_date_step, nothing)
        });
}

/// Performs the step of `register` that covers `New-TimeSpan`.
fn register_new_timespan(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new("New-TimeSpan", MODULE, "Creates a TimeSpan object.")
        .params(vec![
            p("Start", "datetime")
                .position(0)
                .aliases(&["LastWriteTime"]),
            p("End", "datetime").position(1),
            p("Days", "int"),
            p("Hours", "int"),
            p("Minutes", "int"),
            p("Seconds", "int"),
        ])
        .output(&["System.TimeSpan"])
        .add(registry, platform, || {
            Flow::boxed((), new_timespan_step, nothing)
        });

    Spec::new(
        "Start-Sleep",
        MODULE,
        "Suspends the activity in a script or session for the specified period of time.",
    )
    .aliases(&["sleep"])
    .params(vec![
        p("Seconds", "double").position(0),
        p("Milliseconds", "int"),
        p("Duration", "timespan"),
    ])
    .add(registry, platform, || Flow::boxed((), sleep_step, nothing));
}

/// Builds the error for the value out of range.
fn out_of_range(message: &str) -> RuntimeError {
    RuntimeError::new("System.ArgumentOutOfRangeException", message)
        .with_id("ArgumentOutOfRangeException")
        .with_category(ErrorCategory::InvalidArgument)
}

/// Returns the date of the value.
fn date_value(value: Option<Value>) -> Option<PsDateTime> {
    match value {
        Some(Value::DateTime(date)) => Some(date),
        _ => None,
    }
}

/// Implements the Get-Date cmdlet.
fn get_date_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let mut base = match date_value(args.value("Date")) {
        Some(date) => date,
        None => to_local(now_utc()),
    };
    let civil = civil_of(base.ticks);
    let has_part = [
        "Year",
        "Month",
        "Day",
        "Hour",
        "Minute",
        "Second",
        "Millisecond",
    ]
    .iter()
    .any(|name| args.has(name));
    if has_part {
        let year = args.int("Year").unwrap_or(civil.year);
        let month = args.int("Month").unwrap_or(i64::from(civil.month));
        if !(1..=12).contains(&month) || !(1..=9999).contains(&year) {
            return Err(out_of_range(
                "Year, Month, and Day parameters describe an un-representable DateTime.",
            ));
        }
        let day = args.int("Day").unwrap_or(i64::from(civil.day));
        if day < 1
            || day
                > i64::from(days_in_month(
                    year,
                    num_traits::AsPrimitive::<u32>::as_(month),
                ))
        {
            return Err(out_of_range(
                "Year, Month, and Day parameters describe an un-representable DateTime.",
            ));
        }
        let hour = args.int("Hour").unwrap_or(i64::from(civil.hour));
        let minute = args.int("Minute").unwrap_or(i64::from(civil.minute));
        let second = args.int("Second").unwrap_or(i64::from(civil.second));
        if !(0..24).contains(&hour) || !(0..60).contains(&minute) || !(0..60).contains(&second) {
            return Err(out_of_range(
                "Hour, Minute, and Second parameters describe an un-representable DateTime.",
            ));
        }
        let fraction = match args.int("Millisecond") {
            Some(milliseconds) => milliseconds * 10_000,
            None => civil.fraction,
        };
        base = PsDateTime::new(
            ticks_of(year, month, day, hour, minute, second, fraction),
            base.kind(),
        );
    }
    if args.flag("AsUTC") {
        base = to_utc(base);
    }
    if let Some(format) = args.text(cx, "Format") {
        return cx.write_object(Value::from(format_net(base, &format)));
    }
    if let Some(format) = args.text(cx, "UFormat") {
        return cx.write_object(Value::from(format_ufmt(base, &format)));
    }
    cx.write_object(Value::DateTime(base))
}

/// Implements the Set-Date cmdlet.
fn set_date_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let target = if let Some(Value::TimeSpan(span)) = args.value("Adjust") {
        PsDateTime::new(now_utc().ticks + span.ticks, DateTimeKind::Utc)
    } else {
        match date_value(args.value("Date")) {
            Some(date) => to_utc(date),
            None => {
                return Err(RuntimeError::argument(
                    "Cannot process the command because the Date parameter is missing.",
                )
                .with_id("ParameterBindingException"));
            }
        }
    };
    let text = format_net(target, "yyyy-MM-dd'T'HH:mm:ss'Z'");
    let program = Prog::new("clock.set").arg(&text);
    let shown = format_net(to_local(target), "G");
    let result = run_change(cx, &shown, "Set Date", &program.text())?;
    if result.is_some() && !cx.what_if() {
        cx.write_object(Value::DateTime(to_local(target)))?;
    }
    Ok(())
}

/// Implements the New-TimeSpan cmdlet.
fn new_timespan_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    if args.has("Start") || args.has("End") {
        let start = date_value(args.value("Start")).unwrap_or_else(|| to_local(now_utc()));
        let end = date_value(args.value("End")).unwrap_or_else(|| to_local(now_utc()));
        let delta = to_utc(end).ticks - to_utc(start).ticks;
        return cx.write_object(Value::TimeSpan(PsTimeSpan::from_ticks(delta)));
    }
    let days = args.int("Days").unwrap_or(0);
    let hours = args.int("Hours").unwrap_or(0);
    let minutes = args.int("Minutes").unwrap_or(0);
    let seconds = args.int("Seconds").unwrap_or(0);
    let ticks = days * TICKS_PER_DAY + (hours * 3600 + minutes * 60 + seconds) * TICKS_PER_SECOND;
    cx.write_object(Value::TimeSpan(PsTimeSpan::from_ticks(ticks)))
}

/// Implements the Start-Sleep cmdlet.
fn sleep_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let mut milliseconds: f64 = 0.0;
    if let Some(seconds) = args.float("Seconds") {
        milliseconds += seconds * 1000.0;
    }
    if let Some(ms) = args.int("Milliseconds") {
        milliseconds += ms as f64;
    }
    if let Some(Value::TimeSpan(span)) = args.value("Duration") {
        milliseconds += span.ticks as f64 / 10_000.0;
    }
    if milliseconds < 0.0 {
        return Err(out_of_range("The sleep duration must not be negative."));
    }
    let mut remaining = num_traits::AsPrimitive::<u64>::as_(milliseconds.round());
    while remaining > 0 && !cx.stopping() {
        let slice = remaining.min(50);
        std::thread::sleep(std::time::Duration::from_millis(slice));
        remaining -= slice;
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
