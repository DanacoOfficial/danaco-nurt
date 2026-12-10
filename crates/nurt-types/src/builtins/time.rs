// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-types::builtins::time
// Responsibility:   Functions of time: the text of an instant in a layout and its parts in a time zone.
// Dependencies:     jiff, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Functions of time: `format_time` writes an instant in a layout,
//! `time_parts` gives its year, month, day and the rest in a time zone, and
//! `tz` names the zone of the evaluation.
//!
//! The zone is the optional last argument, an IANA name such as
//! `"Europe/Warsaw"`; without it the zone of the evaluation applies, UTC
//! unless the environment says otherwise. A text for the instant is read as
//! an instant is read in a program, in that zone. A `null` argument gives
//! `null`.

use std::fmt::Write;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use nurt_contracts::error::Result;
use nurt_contracts::value::{Fields, Instant, Value};

use super::{Args, CallCtx, context, text_of};
use crate::errors::{invalid_argument, invalid_value, type_error};
use crate::units::parse_instant;

/// Calls the time function `name`; `None` when `name` is not one of them.
pub(super) fn call(name: &str, args: &Args, ctx: &CallCtx<'_>) -> Option<Result<Value>> {
    let result = match name {
        "format_time" => format_time(args, ctx),
        "time_parts" => time_parts(args, ctx),
        "tz" => tz(args, ctx),
        _ => return None,
    };
    Some(result)
}

/// The zone named by the argument `index`, or the zone of the evaluation.
fn zone(function: &str, args: &Args, index: usize, ctx: &CallCtx<'_>) -> Result<TimeZone> {
    match args.values.get(index) {
        None | Some(Value::Null) => Ok(ctx.env.tz()),
        Some(other) => {
            let name = text_of(function, other)?;
            TimeZone::get(name).map_err(|_| {
                invalid_argument(
                    function,
                    &format!("`{name}` is not the name of a time zone"),
                )
            })
        }
    }
}

/// `tz()`: the IANA name of the zone of the evaluation (`"UTC"` unless the
/// environment says otherwise); a zone without an IANA name is written as
/// its offset from UTC, such as `"+02:00"`.
fn tz(args: &Args, ctx: &CallCtx<'_>) -> Result<Value> {
    args.exactly("tz", 0)?;
    let zone = ctx.env.tz();
    let name = match zone.iana_name() {
        Some(name) => name.to_owned(),
        None => zone.to_offset(Timestamp::now()).to_string(),
    };
    Ok(Value::Text(name))
}

/// The instant of the first argument; `None` for `null`.
fn instant(function: &str, args: &Args, tz: &TimeZone) -> Result<Option<Instant>> {
    match args.get(0) {
        Value::Null => Ok(None),
        Value::Instant(instant) => Ok(Some(*instant)),
        Value::Text(text) => parse_instant(text, tz)
            .map(Some)
            .map_err(|error| invalid_value(&error)),
        other => Err(type_error(&context(function), &["instant"], other)),
    }
}

/// Converts the instant into a timestamp or reports an invalid argument.
fn timestamp(function: &str, instant: Instant) -> Result<Timestamp> {
    Timestamp::from_nanosecond(i128::from(instant.as_unix_nanos()))
        .map_err(|_| invalid_argument(function, "the instant is outside the supported range"))
}

/// `format_time(instant, layout)` and `format_time(instant, layout, zone)`:
/// the instant written by a layout of `strftime` such as `%Y-%m-%d %H:%M`.
fn format_time(args: &Args, ctx: &CallCtx<'_>) -> Result<Value> {
    args.between("format_time", 2, 3)?;
    let layout = match args.get(1) {
        Value::Null => return Ok(Value::Null),
        other => text_of("format_time", other)?,
    };
    let tz = zone("format_time", args, 2, ctx)?;
    let Some(instant) = instant("format_time", args, &tz)? else {
        return Ok(Value::Null);
    };
    let zoned = timestamp("format_time", instant)?.to_zoned_datetime(tz);
    let mut written = String::new();
    write!(written, "{}", zoned.strftime(layout))
        .map_err(|_| invalid_argument("format_time", "the layout is not a layout of time"))?;
    Ok(Value::Text(written))
}

/// `time_parts(instant)` and `time_parts(instant, zone)`: a map with `year`,
/// `month`, `day`, `hour`, `minute`, `second`, `weekday` (1 is Monday, 7 is
/// Sunday), `day_of_year` and `unix` (seconds since 1970-01-01T00:00:00Z).
fn time_parts(args: &Args, ctx: &CallCtx<'_>) -> Result<Value> {
    args.between("time_parts", 1, 2)?;
    let tz = zone("time_parts", args, 1, ctx)?;
    let Some(instant) = instant("time_parts", args, &tz)? else {
        return Ok(Value::Null);
    };
    let stamp = timestamp("time_parts", instant)?;
    let zoned = stamp.to_zoned_datetime(tz);
    let mut parts = Fields::new();
    parts.insert("year".to_owned(), Value::Int(i64::from(zoned.year())));
    parts.insert("month".to_owned(), Value::Int(i64::from(zoned.month())));
    parts.insert("day".to_owned(), Value::Int(i64::from(zoned.day())));
    parts.insert("hour".to_owned(), Value::Int(i64::from(zoned.hour())));
    parts.insert("minute".to_owned(), Value::Int(i64::from(zoned.minute())));
    parts.insert("second".to_owned(), Value::Int(i64::from(zoned.second())));
    parts.insert(
        "weekday".to_owned(),
        Value::Int(i64::from(zoned.weekday().to_monday_one_offset())),
    );
    parts.insert(
        "day_of_year".to_owned(),
        Value::Int(i64::from(zoned.day_of_year())),
    );
    parts.insert("unix".to_owned(), Value::Int(stamp.as_second()));
    Ok(Value::Map(parts))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
