// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::datetime
// Responsibility:   System.DateTime, System.DateTimeOffset and System.TimeSpan.
// Dependencies:     nurt-ps-runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `System.DateTime`, `System.DateTimeOffset` and `System.TimeSpan`.

use std::cmp::Ordering;

use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{
    DateTimeKind, PsDateTime, PsTimeSpan, TICKS_PER_SECOND, UNIX_EPOCH_TICKS, Value, arg,
};

use crate::base::{BclObject, BclType, MemberResult, Module, ValueResult, defs, make, state_of};
use crate::culture::{Culture, by_name, culture_arg, current};
use crate::datefmt::{
    DateParts, MAX_TICKS, TICKS_PER_DAY, TICKS_PER_MS, days_from_civil, days_in_month,
    format_datetime, format_timespan, is_leap, local_offset_minutes, local_to_utc, make_ticks,
    now_utc_ticks, parse_exact_list, parse_flexible, parse_flexible_parts, parse_timespan,
    parts_of, to_local, to_universal, utc_to_local,
};
use crate::enums::DATE_TIME_STYLES;
use crate::util::{
    arg_range, enum_arg, enum_value, format_error, no_overload, plain_i128, set_ref, text_arg,
    to_f64, to_i64, value_list,
};

const FILETIME_EPOCH_TICKS: i64 = 504_911_232_000_000_000;

/// Returns the date and time held by the value when it holds one.
fn dt_of(value: &Value) -> Option<PsDateTime> {
    match value {
        Value::DateTime(dt) => Some(*dt),
        _ => None,
    }
}

/// Returns the time span held by the value when it holds one.
fn ts_of(value: &Value) -> Option<PsTimeSpan> {
    match value {
        Value::TimeSpan(ts) => Some(*ts),
        _ => None,
    }
}

/// Converts the date and time kind into a value.
fn kind_value(kind: DateTimeKind) -> Value {
    let n = match kind {
        DateTimeKind::Unspecified => 0,
        DateTimeKind::Utc => 1,
        DateTimeKind::Local => 2,
    };
    enum_value("System.DateTimeKind", n)
}

/// Returns the date and time kind that the value denotes.
fn kind_from(value: &Value) -> Option<DateTimeKind> {
    match plain_i128(value)? {
        0 => Some(DateTimeKind::Unspecified),
        1 => Some(DateTimeKind::Utc),
        2 => Some(DateTimeKind::Local),
        _ => None,
    }
}

/// Builds the error that reports a date and time that cannot be represented.
fn unrepresentable() -> RuntimeError {
    RuntimeError::new(
        "System.ArgumentOutOfRangeException",
        "The added or subtracted value results in an un-representable DateTime. (Parameter 'value')",
    )
}

/// Adds the number of ticks to the date and time.
fn add_ticks(dt: PsDateTime, delta: i128) -> Result<PsDateTime, RuntimeError> {
    let total = i128::from(dt.ticks) + delta;
    if !(0..=i128::from(MAX_TICKS)).contains(&total) {
        return Err(unrepresentable());
    }
    Ok(PsDateTime::new(
        num_traits::AsPrimitive::<i64>::as_(total),
        dt.kind(),
    ))
}

/// Converts the value in the unit into ticks.
fn units_to_ticks(
    cx: &mut dyn CallContext,
    value: &Value,
    unit: f64,
) -> Result<i128, RuntimeError> {
    let number = to_f64(cx, value)?;
    let ticks = (number * unit).round();
    if !ticks.is_finite() || ticks.abs() > 9.3e18 {
        return Err(unrepresentable());
    }
    Ok(num_traits::AsPrimitive::<i128>::as_(ticks))
}

/// Adds the number of months to the date and time.
fn add_months(dt: PsDateTime, months: i64) -> Result<PsDateTime, RuntimeError> {
    let p = parts_of(dt.ticks);
    let total = p.year * 12 + (p.month - 1) + months;
    let year = total.div_euclid(12);
    let month = total.rem_euclid(12) + 1;
    if !(1..=9999).contains(&year) {
        return Err(unrepresentable());
    }
    let day = p.day.min(days_in_month(year, month));
    let date = make_ticks(year, month, day, 0, 0, 0, 0).ok_or_else(unrepresentable)?;
    Ok(PsDateTime::new(
        date + dt.ticks.rem_euclid(TICKS_PER_DAY),
        dt.kind(),
    ))
}

/// Returns the number of ticks of the base date of OLE automation dates.
fn oa_base() -> i64 {
    (days_from_civil(1899, 12, 30) + 719_162) * TICKS_PER_DAY
}

/// A format and a culture from `ToString` arguments.
pub(crate) fn fmt_and_culture(
    cx: &mut dyn CallContext,
    args: &[Value],
) -> Result<(String, &'static Culture), RuntimeError> {
    let mut fmt = String::new();
    let mut culture = current(cx);
    for (i, arg) in args.iter().enumerate() {
        let is_format = match arg {
            Value::String(s) => args.len() == 2 && i == 0 || by_name(s).is_none(),
            _ => false,
        };
        if is_format {
            fmt = text_arg(cx, arg);
        } else {
            culture = culture_arg(cx, arg)?;
        }
    }
    Ok((fmt, culture))
}

/// A culture and `DateTimeStyles` bits from the optional arguments of a
/// parse method.
fn parse_options(
    cx: &mut dyn CallContext,
    rest: &[Value],
) -> Result<(&'static Culture, i128), RuntimeError> {
    let mut culture = current(cx);
    let mut styles = 0i128;
    for arg in rest {
        match arg {
            Value::Enum(e) => styles = e.value,
            Value::String(text) => {
                if let Some(found) = by_name(text) {
                    culture = found;
                } else if let Some(flags) = enum_arg(arg, DATE_TIME_STYLES) {
                    styles = flags;
                }
            }
            other => {
                if let Some(flags) = plain_i128(other) {
                    styles = flags;
                } else {
                    culture = culture_arg(cx, other)?;
                }
            }
        }
    }
    Ok((culture, styles))
}

/// Builds the error that reports that the string is not a valid date and time.
fn not_valid(text: &str) -> RuntimeError {
    format_error(&format!(
        "The string '{text}' was not recognized as a valid DateTime."
    ))
}

/// Returns the formats given by the value.
fn formats_of(cx: &mut dyn CallContext, value: &Value) -> Vec<String> {
    match value {
        Value::Array(_) => value_list(cx, value)
            .iter()
            .map(|v| text_arg(cx, v))
            .collect(),
        other => vec![text_arg(cx, other)],
    }
}

/// Converts the arguments into integers.
fn int_args(cx: &mut dyn CallContext, args: &[Value]) -> Result<Vec<i64>, RuntimeError> {
    let mut out = Vec::new();
    for arg in args {
        if matches!(arg, Value::Enum(_)) {
            continue;
        }
        out.push(to_i64(cx, arg)?);
    }
    Ok(out)
}

/// `System.DateTime`.
pub(crate) struct DateTimeModule;

impl Module for DateTimeModule {
    /// Constructs the date and time from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        let kind = args.iter().rev().find_map(|a| match a {
            Value::Enum(_) => kind_from(a),
            _ => None,
        });
        let kind = kind.unwrap_or(DateTimeKind::Unspecified);
        let ints = int_args(cx, args)?;
        let bad = || {
            RuntimeError::new(
                "System.ArgumentOutOfRangeException",
                "Year, Month, and Day parameters describe an un-representable DateTime.",
            )
        };
        match ints.len() {
            0 => Ok(Value::DateTime(PsDateTime::new(0, kind))),
            1 => {
                let ticks = ints.first().copied().unwrap_or(0);
                if !(0..=MAX_TICKS).contains(&ticks) {
                    return Err(arg_range("ticks"));
                }
                Ok(Value::DateTime(PsDateTime::new(ticks, kind)))
            }
            3 | 6 | 7 => {
                let g = |i: usize| ints.get(i).copied().unwrap_or(0);
                let ticks = make_ticks(g(0), g(1), g(2), g(3), g(4), g(5), g(6) * TICKS_PER_MS)
                    .ok_or_else(bad)?;
                Ok(Value::DateTime(PsDateTime::new(ticks, kind)))
            }
            _ => Err(crate::util::no_ctor("System.DateTime")),
        }
    }

    /// Converts the value to a date and time.
    fn convert_from(&self, _ty: &BclType, value: &Value, cx: &mut dyn CallContext) -> MemberResult {
        match value {
            Value::String(text) => {
                let culture = &crate::culture::INVARIANT;
                match parse_flexible(text, culture, 0) {
                    Some(dt) => Ok(Some(Value::DateTime(dt))),
                    None => {
                        let _ = cx;
                        Err(RuntimeError::invalid_cast(
                            text,
                            "System.String",
                            "System.DateTime",
                        ))
                    }
                }
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let now = now_utc_ticks();
        Ok(Some(Value::DateTime(match name {
            "now" => PsDateTime::new(utc_to_local(now), DateTimeKind::Local),
            "utcnow" => PsDateTime::new(now, DateTimeKind::Utc),
            "today" => {
                let local = utc_to_local(now);
                PsDateTime::new(local - local.rem_euclid(TICKS_PER_DAY), DateTimeKind::Local)
            }
            "minvalue" => PsDateTime::new(0, DateTimeKind::Unspecified),
            "maxvalue" => PsDateTime::new(MAX_TICKS, DateTimeKind::Unspecified),
            "unixepoch" => PsDateTime::new(UNIX_EPOCH_TICKS, DateTimeKind::Utc),
            _ => return Ok(None),
        })))
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("parse", 1..=3) => {
                let text = text_arg(cx, &arg(args, 0));
                let (culture, styles) = parse_options(cx, args.get(1..).unwrap_or_default())?;
                match parse_flexible(&text, culture, styles) {
                    Some(dt) => Ok(Some(Value::DateTime(dt))),
                    None => Err(not_valid(&text)),
                }
            }
            ("parseexact", 3..=4) => {
                let text = text_arg(cx, &arg(args, 0));
                let formats = formats_of(cx, &arg(args, 1));
                let (culture, styles) = parse_options(cx, args.get(2..).unwrap_or_default())?;
                match parse_exact_list(&text, &formats, culture, styles) {
                    Some(dt) => Ok(Some(Value::DateTime(dt))),
                    None => Err(format_error(&format!(
                        "String '{text}' was not recognized as a valid DateTime."
                    ))),
                }
            }
            ("tryparse", 2..=4) => {
                let last = args.len() - 1;
                let text = text_arg(cx, &arg(args, 0));
                let (culture, styles) = parse_options(cx, args.get(1..last).unwrap_or_default())?;
                match parse_flexible(&text, culture, styles) {
                    Some(dt) => {
                        set_ref(&arg(args, last), Value::DateTime(dt));
                        Ok(Some(Value::Bool(true)))
                    }
                    None => {
                        set_ref(
                            &arg(args, last),
                            Value::DateTime(PsDateTime::new(0, DateTimeKind::Unspecified)),
                        );
                        Ok(Some(Value::Bool(false)))
                    }
                }
            }
            ("tryparseexact", 4..=5) => {
                let last = args.len() - 1;
                let text = text_arg(cx, &arg(args, 0));
                let formats = formats_of(cx, &arg(args, 1));
                let (culture, styles) = parse_options(cx, args.get(2..last).unwrap_or_default())?;
                match parse_exact_list(&text, &formats, culture, styles) {
                    Some(dt) => {
                        set_ref(&arg(args, last), Value::DateTime(dt));
                        Ok(Some(Value::Bool(true)))
                    }
                    None => {
                        set_ref(
                            &arg(args, last),
                            Value::DateTime(PsDateTime::new(0, DateTimeKind::Unspecified)),
                        );
                        Ok(Some(Value::Bool(false)))
                    }
                }
            }
            ("daysinmonth", 2) => {
                let (y, m) = (to_i64(cx, &arg(args, 0))?, to_i64(cx, &arg(args, 1))?);
                if !(1..=9999).contains(&y) {
                    return Err(arg_range("year"));
                }
                if !(1..=12).contains(&m) {
                    return Err(arg_range("month"));
                }
                Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    days_in_month(y, m),
                ))))
            }
            ("isleapyear", 1) => {
                let y = to_i64(cx, &arg(args, 0))?;
                if !(1..=9999).contains(&y) {
                    return Err(arg_range("year"));
                }
                Ok(Some(Value::Bool(is_leap(y))))
            }
            ("compare", 2) => match (dt_of(&arg(args, 0)), dt_of(&arg(args, 1))) {
                (Some(a), Some(b)) => Ok(Some(Value::Int32(match a.ticks.cmp(&b.ticks) {
                    Ordering::Less => -1,
                    Ordering::Equal => 0,
                    Ordering::Greater => 1,
                }))),
                _ => Err(no_overload("Compare", 2)),
            },
            ("specifykind", 2) => match (dt_of(&arg(args, 0)), kind_from(&arg(args, 1))) {
                (Some(dt), Some(kind)) => {
                    Ok(Some(Value::DateTime(PsDateTime::new(dt.ticks, kind))))
                }
                _ => Err(no_overload("SpecifyKind", 2)),
            },
            ("fromfiletime" | "fromfiletimeutc", 1) => {
                let ft = to_i64(cx, &arg(args, 0))?;
                let utc = FILETIME_EPOCH_TICKS
                    .checked_add(ft)
                    .filter(|t| (0..=MAX_TICKS).contains(t))
                    .ok_or_else(|| arg_range("fileTime"))?;
                Ok(Some(Value::DateTime(if name == "fromfiletime" {
                    PsDateTime::new(utc_to_local(utc), DateTimeKind::Local)
                } else {
                    PsDateTime::new(utc, DateTimeKind::Utc)
                })))
            }
            ("fromoadate", 1) => {
                let days = to_f64(cx, &arg(args, 0))?;
                let ticks = oa_base()
                    + num_traits::AsPrimitive::<i64>::as_((days * TICKS_PER_DAY as f64).round());
                if !(0..=MAX_TICKS).contains(&ticks) {
                    return Err(arg_range("d"));
                }
                Ok(Some(Value::DateTime(PsDateTime::new(
                    ticks,
                    DateTimeKind::Unspecified,
                ))))
            }
            ("op_subtraction", 2) => match (
                dt_of(&arg(args, 0)),
                dt_of(&arg(args, 1)),
                ts_of(&arg(args, 1)),
            ) {
                (Some(a), Some(b), _) => Ok(Some(Value::TimeSpan(PsTimeSpan::from_ticks(
                    a.ticks - b.ticks,
                )))),
                (Some(a), None, Some(t)) => {
                    Ok(Some(Value::DateTime(add_ticks(a, -i128::from(t.ticks))?)))
                }
                _ => Err(no_overload("op_Subtraction", 2)),
            },
            ("op_addition", 2) => match (dt_of(&arg(args, 0)), ts_of(&arg(args, 1))) {
                (Some(a), Some(t)) => Ok(Some(Value::DateTime(add_ticks(a, i128::from(t.ticks))?))),
                _ => Err(no_overload("op_Addition", 2)),
            },
            _ => Ok(None),
        }
    }

    /// Returns the value of the property of the target.
    fn prop(
        &self,
        _ty: &BclType,
        target: &Value,
        name: &str,
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(dt) = dt_of(target) else {
            return Ok(None);
        };
        let p = parts_of(dt.ticks);
        Ok(Some(match name {
            "year" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(p.year)),
            "month" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(p.month)),
            "day" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(p.day)),
            "hour" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(p.hour)),
            "minute" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(p.minute)),
            "second" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(p.second)),
            "millisecond" => {
                Value::Int32(num_traits::AsPrimitive::<i32>::as_(p.frac / TICKS_PER_MS))
            }
            "microsecond" => Value::Int32(((p.frac / 10) % 1000) as i32),
            "nanosecond" => Value::Int32(num_traits::AsPrimitive::<i32>::as_((p.frac % 10) * 100)),
            "ticks" => Value::Int64(dt.ticks),
            "dayofweek" => enum_value("System.DayOfWeek", i128::from(p.dow)),
            "dayofyear" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(p.doy)),
            "date" => Value::DateTime(PsDateTime::new(
                dt.ticks - dt.ticks.rem_euclid(TICKS_PER_DAY),
                dt.kind(),
            )),
            "timeofday" => {
                Value::TimeSpan(PsTimeSpan::from_ticks(dt.ticks.rem_euclid(TICKS_PER_DAY)))
            }
            "kind" => kind_value(dt.kind()),
            _ => return Ok(None),
        }))
    }

    /// Calls the method with the name on the target.
    fn call(
        &self,
        _ty: &BclType,
        target: &Value,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(dt) = dt_of(target) else {
            return Ok(None);
        };
        let unit = |name: &str| -> Option<f64> {
            match name {
                "adddays" => Some(TICKS_PER_DAY as f64),
                "addhours" => Some(36_000_000_000.0),
                "addminutes" => Some(600_000_000.0),
                "addseconds" => Some(10_000_000.0),
                "addmilliseconds" => Some(10_000.0),
                "addmicroseconds" => Some(10.0),
                _ => None,
            }
        };
        if let Some(factor) = unit(name) {
            if args.len() != 1 {
                return Err(no_overload(name, args.len()));
            }
            let delta = units_to_ticks(cx, &arg(args, 0), factor)?;
            return Ok(Some(Value::DateTime(add_ticks(dt, delta)?)));
        }
        let result = match (name, args.len()) {
            ("addticks", 1) => {
                Value::DateTime(add_ticks(dt, i128::from(to_i64(cx, &arg(args, 0))?))?)
            }
            ("addmonths", 1) => Value::DateTime(add_months(dt, to_i64(cx, &arg(args, 0))?)?),
            ("addyears", 1) => Value::DateTime(add_months(dt, to_i64(cx, &arg(args, 0))? * 12)?),
            ("add", 1) => match ts_of(&arg(args, 0)) {
                Some(t) => Value::DateTime(add_ticks(dt, i128::from(t.ticks))?),
                None => return Err(no_overload("Add", 1)),
            },
            ("subtract", 1) => match (dt_of(&arg(args, 0)), ts_of(&arg(args, 0))) {
                (Some(other), _) => Value::TimeSpan(PsTimeSpan::from_ticks(dt.ticks - other.ticks)),
                (None, Some(t)) => Value::DateTime(add_ticks(dt, -i128::from(t.ticks))?),
                _ => return Err(no_overload("Subtract", 1)),
            },
            ("tostring", 0..=2) => {
                let (fmt, culture) = fmt_and_culture(cx, args)?;
                Value::string(format_datetime(dt, None, &fmt, culture)?)
            }
            ("toshortdatestring", 0) => Value::string(format_datetime(dt, None, "d", current(cx))?),
            ("tolongdatestring", 0) => Value::string(format_datetime(dt, None, "D", current(cx))?),
            ("toshorttimestring", 0) => Value::string(format_datetime(dt, None, "t", current(cx))?),
            ("tolongtimestring", 0) => Value::string(format_datetime(dt, None, "T", current(cx))?),
            ("touniversaltime", 0) => Value::DateTime(to_universal(dt)),
            ("tolocaltime", 0) => Value::DateTime(to_local(dt)),
            ("tofiletime" | "tofiletimeutc", 0) => {
                let utc = match dt.kind() {
                    DateTimeKind::Utc => dt.ticks,
                    _ => local_to_utc(dt.ticks),
                };
                if utc < FILETIME_EPOCH_TICKS {
                    return Err(RuntimeError::argument(
                        "Not a valid Win32 FileTime. (Parameter 'fileTime')",
                    ));
                }
                Value::Int64(utc - FILETIME_EPOCH_TICKS)
            }
            ("tooadate", 0) => Value::Double((dt.ticks - oa_base()) as f64 / TICKS_PER_DAY as f64),
            ("isdaylightsavingtime", 0) => {
                let local = if dt.kind() == DateTimeKind::Utc {
                    utc_to_local(dt.ticks)
                } else {
                    dt.ticks
                };
                let january = make_ticks(parts_of(local).year, 1, 1, 0, 0, 0, 0).unwrap_or(0);
                Value::Bool(local_offset_minutes(local) > local_offset_minutes(january))
            }
            ("compareto", 1) => match dt_of(&arg(args, 0)) {
                Some(other) => Value::Int32(match dt.ticks.cmp(&other.ticks) {
                    Ordering::Less => -1,
                    Ordering::Equal => 0,
                    Ordering::Greater => 1,
                }),
                None => return Ok(None),
            },
            ("equals", 1) => match dt_of(&arg(args, 0)) {
                Some(other) => Value::Bool(dt.ticks == other.ticks),
                None => Value::Bool(false),
            },
            _ => return Ok(None),
        };
        Ok(Some(result))
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Now", "datetime Now {get;}"),
                ("UtcNow", "datetime UtcNow {get;}"),
                ("Today", "datetime Today {get;}"),
                ("MinValue", "datetime MinValue {get;}"),
                ("MaxValue", "datetime MaxValue {get;}"),
                ("UnixEpoch", "datetime UnixEpoch {get;}"),
                (
                    "Parse",
                    "datetime Parse(string s), datetime Parse(string s, System.IFormatProvider provider), datetime Parse(string s, System.IFormatProvider provider, System.Globalization.DateTimeStyles styles)",
                ),
                (
                    "ParseExact",
                    "datetime ParseExact(string s, string format, System.IFormatProvider provider), datetime ParseExact(string s, string format, System.IFormatProvider provider, System.Globalization.DateTimeStyles style), datetime ParseExact(string s, string[] formats, System.IFormatProvider provider, System.Globalization.DateTimeStyles style)",
                ),
                (
                    "TryParse",
                    "bool TryParse(string s, [ref] datetime result), bool TryParse(string s, System.IFormatProvider provider, System.Globalization.DateTimeStyles styles, [ref] datetime result)",
                ),
                (
                    "TryParseExact",
                    "bool TryParseExact(string s, string format, System.IFormatProvider provider, System.Globalization.DateTimeStyles style, [ref] datetime result)",
                ),
                ("DaysInMonth", "int DaysInMonth(int year, int month)"),
                ("IsLeapYear", "bool IsLeapYear(int year)"),
                ("Compare", "int Compare(datetime t1, datetime t2)"),
                (
                    "SpecifyKind",
                    "datetime SpecifyKind(datetime value, System.DateTimeKind kind)",
                ),
                ("FromFileTime", "datetime FromFileTime(long fileTime)"),
                ("FromFileTimeUtc", "datetime FromFileTimeUtc(long fileTime)"),
                ("FromOADate", "datetime FromOADate(double d)"),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Date", "datetime Date {get;}"),
                ("Day", "int Day {get;}"),
                ("DayOfWeek", "System.DayOfWeek DayOfWeek {get;}"),
                ("DayOfYear", "int DayOfYear {get;}"),
                ("Hour", "int Hour {get;}"),
                ("Kind", "System.DateTimeKind Kind {get;}"),
                ("Millisecond", "int Millisecond {get;}"),
                ("Minute", "int Minute {get;}"),
                ("Month", "int Month {get;}"),
                ("Second", "int Second {get;}"),
                ("Ticks", "long Ticks {get;}"),
                ("TimeOfDay", "timespan TimeOfDay {get;}"),
                ("Year", "int Year {get;}"),
                ("Add", "datetime Add(timespan value)"),
                ("AddDays", "datetime AddDays(double value)"),
                ("AddHours", "datetime AddHours(double value)"),
                ("AddMilliseconds", "datetime AddMilliseconds(double value)"),
                ("AddMinutes", "datetime AddMinutes(double value)"),
                ("AddMonths", "datetime AddMonths(int months)"),
                ("AddSeconds", "datetime AddSeconds(double value)"),
                ("AddTicks", "datetime AddTicks(long value)"),
                ("AddYears", "datetime AddYears(int value)"),
                (
                    "CompareTo",
                    "int CompareTo(System.Object value), int CompareTo(datetime value)",
                ),
                (
                    "Equals",
                    "bool Equals(System.Object value), bool Equals(datetime value)",
                ),
                ("GetHashCode", "int GetHashCode()"),
                ("IsDaylightSavingTime", "bool IsDaylightSavingTime()"),
                (
                    "Subtract",
                    "timespan Subtract(datetime value), datetime Subtract(timespan value)",
                ),
                ("ToFileTime", "long ToFileTime()"),
                ("ToFileTimeUtc", "long ToFileTimeUtc()"),
                ("ToLocalTime", "datetime ToLocalTime()"),
                ("ToLongDateString", "string ToLongDateString()"),
                ("ToLongTimeString", "string ToLongTimeString()"),
                ("ToOADate", "double ToOADate()"),
                ("ToShortDateString", "string ToShortDateString()"),
                ("ToShortTimeString", "string ToShortTimeString()"),
                (
                    "ToString",
                    "string ToString(), string ToString(string format), string ToString(System.IFormatProvider provider), string ToString(string format, System.IFormatProvider provider)",
                ),
                ("ToUniversalTime", "datetime ToUniversalTime()"),
            ],
            false,
        )
    }
}

/// State of a `DateTimeOffset`.
pub(crate) struct Dto {
    local: i64,
    offset: i32,
}

impl Dto {
    /// Returns the universal time of the value in ticks.
    fn utc(&self) -> i64 {
        self.local - i64::from(self.offset) * 60 * TICKS_PER_SECOND
    }
}

/// Builds the date and time offset value from the local ticks and the offset.
fn dto_value(local: i64, offset: i32) -> ValueResult {
    make("System.DateTimeOffset", Dto { local, offset })
}

/// Builds the date and time offset value from the universal ticks and the offset.
fn dto_from_utc(utc: i64, offset: i32) -> ValueResult {
    dto_value(utc + i64::from(offset) * 60 * TICKS_PER_SECOND, offset)
}

/// Returns the date and time offset held by the value.
fn dto_of(value: &Value) -> Option<&Dto> {
    state_of::<Dto>(value)
}

/// Returns the offset in minutes held by the time span value.
fn offset_minutes_of(value: &Value) -> Option<i32> {
    ts_of(value).map(|t| num_traits::AsPrimitive::<i32>::as_(t.ticks / (TICKS_PER_SECOND * 60)))
}

/// Returns the ticks of the date parts.
fn raw_ticks(parts: &DateParts) -> Option<i64> {
    let today = parts_of(utc_to_local(now_utc_ticks()));
    let has_date = parts.year.is_some() || parts.month.is_some() || parts.day.is_some();
    let (y, m, d) = if has_date {
        (
            parts.year.unwrap_or(today.year),
            parts.month.unwrap_or(1),
            parts.day.unwrap_or(1),
        )
    } else {
        (today.year, today.month, today.day)
    };
    let mut hour = parts.hour.unwrap_or(0);
    match parts.pm {
        Some(true) if hour < 12 => hour += 12,
        Some(false) if hour == 12 => hour = 0,
        _ => {}
    }
    make_ticks(
        y,
        m,
        d,
        hour,
        parts.minute.unwrap_or(0),
        parts.second.unwrap_or(0),
        parts.frac,
    )
}

/// `System.DateTimeOffset`.
pub(crate) struct DateTimeOffsetModule;

impl Module for DateTimeOffsetModule {
    /// Constructs the date and time offset from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        let offset = args.iter().rev().find_map(offset_minutes_of);
        match args {
            [Value::DateTime(dt)] => {
                let off = match dt.kind() {
                    DateTimeKind::Utc => 0,
                    _ => local_offset_minutes(dt.ticks),
                };
                dto_value(dt.ticks, off)
            }
            [Value::DateTime(dt), _] => dto_value(dt.ticks, offset.unwrap_or(0)),
            _ => {
                let used = args.len() - usize::from(offset.is_some());
                let ints = int_args(cx, args.get(..used).unwrap_or_default())?;
                let off = offset.unwrap_or(0);
                match ints.len() {
                    1 => dto_value(ints.first().copied().unwrap_or(0), off),
                    6 | 7 => {
                        let g = |i: usize| ints.get(i).copied().unwrap_or(0);
                        let ticks =
                            make_ticks(g(0), g(1), g(2), g(3), g(4), g(5), g(6) * TICKS_PER_MS)
                                .ok_or_else(|| arg_range("year"))?;
                        dto_value(ticks, off)
                    }
                    _ => Err(crate::util::no_ctor("System.DateTimeOffset")),
                }
            }
        }
    }

    /// Converts the value to a date and time offset.
    fn convert_from(&self, _ty: &BclType, value: &Value, cx: &mut dyn CallContext) -> MemberResult {
        match value {
            Value::String(text) => match parse_flexible_parts(text, &crate::culture::INVARIANT) {
                Some(parts) => {
                    let raw = raw_ticks(&parts).ok_or_else(|| not_valid(text))?;
                    let off = parts
                        .offset_minutes
                        .unwrap_or_else(|| local_offset_minutes(raw));
                    let _ = cx;
                    Ok(Some(dto_value(raw, off)?))
                }
                None => Err(RuntimeError::invalid_cast(
                    text,
                    "System.String",
                    "System.DateTimeOffset",
                )),
            },
            Value::DateTime(dt) => {
                let off = match dt.kind() {
                    DateTimeKind::Utc => 0,
                    _ => local_offset_minutes(dt.ticks),
                };
                Ok(Some(dto_value(dt.ticks, off)?))
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let now = now_utc_ticks();
        let value = match name {
            "now" => {
                let local = utc_to_local(now);
                dto_value(local, local_offset_minutes(local))?
            }
            "utcnow" => dto_value(now, 0)?,
            "unixepoch" => dto_value(UNIX_EPOCH_TICKS, 0)?,
            "minvalue" => dto_value(0, 0)?,
            "maxvalue" => dto_value(MAX_TICKS, 0)?,
            _ => return Ok(None),
        };
        Ok(Some(value))
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("fromunixtimeseconds", 1) => {
                let s = to_i64(cx, &arg(args, 0))?;
                let ticks = s
                    .checked_mul(TICKS_PER_SECOND)
                    .and_then(|t| t.checked_add(UNIX_EPOCH_TICKS))
                    .filter(|t| (0..=MAX_TICKS).contains(t))
                    .ok_or_else(|| arg_range("seconds"))?;
                Ok(Some(dto_value(ticks, 0)?))
            }
            ("fromunixtimemilliseconds", 1) => {
                let ms = to_i64(cx, &arg(args, 0))?;
                let ticks = ms
                    .checked_mul(TICKS_PER_MS)
                    .and_then(|t| t.checked_add(UNIX_EPOCH_TICKS))
                    .filter(|t| (0..=MAX_TICKS).contains(t))
                    .ok_or_else(|| arg_range("milliseconds"))?;
                Ok(Some(dto_value(ticks, 0)?))
            }
            ("parse", 1..=3) => {
                let text = text_arg(cx, &arg(args, 0));
                let (culture, _styles) = parse_options(cx, args.get(1..).unwrap_or_default())?;
                let parts = parse_flexible_parts(&text, culture).ok_or_else(|| not_valid(&text))?;
                let raw = raw_ticks(&parts).ok_or_else(|| not_valid(&text))?;
                let off = parts
                    .offset_minutes
                    .unwrap_or_else(|| local_offset_minutes(raw));
                Ok(Some(dto_value(raw, off)?))
            }
            ("tryparse", 2..=4) => {
                let last = args.len() - 1;
                let text = text_arg(cx, &arg(args, 0));
                let (culture, _styles) = parse_options(cx, args.get(1..last).unwrap_or_default())?;
                match parse_flexible_parts(&text, culture)
                    .and_then(|p| raw_ticks(&p).map(|r| (p, r)))
                {
                    Some((parts, raw)) => {
                        let off = parts
                            .offset_minutes
                            .unwrap_or_else(|| local_offset_minutes(raw));
                        set_ref(&arg(args, last), dto_value(raw, off)?);
                        Ok(Some(Value::Bool(true)))
                    }
                    None => Ok(Some(Value::Bool(false))),
                }
            }
            ("compare", 2) => match (dto_of(&arg(args, 0)), dto_of(&arg(args, 1))) {
                (Some(a), Some(b)) => Ok(Some(Value::Int32(match a.utc().cmp(&b.utc()) {
                    Ordering::Less => -1,
                    Ordering::Equal => 0,
                    Ordering::Greater => 1,
                }))),
                _ => Err(no_overload("Compare", 2)),
            },
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(d) = obj.data::<Dto>() else {
            return Ok(None);
        };
        let p = parts_of(d.local);
        Ok(Some(match name {
            "year" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(p.year)),
            "month" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(p.month)),
            "day" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(p.day)),
            "hour" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(p.hour)),
            "minute" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(p.minute)),
            "second" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(p.second)),
            "millisecond" => {
                Value::Int32(num_traits::AsPrimitive::<i32>::as_(p.frac / TICKS_PER_MS))
            }
            "ticks" => Value::Int64(d.local),
            "utcticks" => Value::Int64(d.utc()),
            "dayofweek" => enum_value("System.DayOfWeek", i128::from(p.dow)),
            "dayofyear" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(p.doy)),
            "datetime" => Value::DateTime(PsDateTime::new(d.local, DateTimeKind::Unspecified)),
            "utcdatetime" => Value::DateTime(PsDateTime::new(d.utc(), DateTimeKind::Utc)),
            "localdatetime" => {
                Value::DateTime(PsDateTime::new(utc_to_local(d.utc()), DateTimeKind::Local))
            }
            "date" => Value::DateTime(PsDateTime::new(
                d.local - d.local.rem_euclid(TICKS_PER_DAY),
                DateTimeKind::Unspecified,
            )),
            "timeofday" => {
                Value::TimeSpan(PsTimeSpan::from_ticks(d.local.rem_euclid(TICKS_PER_DAY)))
            }
            "offset" => Value::TimeSpan(PsTimeSpan::from_ticks(
                i64::from(d.offset) * 60 * TICKS_PER_SECOND,
            )),
            _ => return Ok(None),
        }))
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(d) = obj.data::<Dto>() else {
            return Ok(None);
        };
        let factor = match name {
            "adddays" => Some(TICKS_PER_DAY as f64),
            "addhours" => Some(36_000_000_000.0),
            "addminutes" => Some(600_000_000.0),
            "addseconds" => Some(10_000_000.0),
            "addmilliseconds" => Some(10_000.0),
            _ => None,
        };
        if let Some(f) = factor {
            if args.len() != 1 {
                return Err(no_overload(name, args.len()));
            }
            let delta = units_to_ticks(cx, &arg(args, 0), f)?;
            let moved = add_ticks(PsDateTime::new(d.local, DateTimeKind::Unspecified), delta)?;
            return Ok(Some(dto_value(moved.ticks, d.offset)?));
        }
        let result = match (name, args.len()) {
            ("addmonths", 1) => {
                let moved = add_months(
                    PsDateTime::new(d.local, DateTimeKind::Unspecified),
                    to_i64(cx, &arg(args, 0))?,
                )?;
                dto_value(moved.ticks, d.offset)?
            }
            ("addyears", 1) => {
                let moved = add_months(
                    PsDateTime::new(d.local, DateTimeKind::Unspecified),
                    to_i64(cx, &arg(args, 0))? * 12,
                )?;
                dto_value(moved.ticks, d.offset)?
            }
            ("add", 1) => match ts_of(&arg(args, 0)) {
                Some(t) => {
                    let moved = add_ticks(
                        PsDateTime::new(d.local, DateTimeKind::Unspecified),
                        i128::from(t.ticks),
                    )?;
                    dto_value(moved.ticks, d.offset)?
                }
                None => return Err(no_overload("Add", 1)),
            },
            ("subtract", 1) => match (dto_of(&arg(args, 0)), ts_of(&arg(args, 0))) {
                (Some(other), _) => Value::TimeSpan(PsTimeSpan::from_ticks(d.utc() - other.utc())),
                (None, Some(t)) => {
                    let moved = add_ticks(
                        PsDateTime::new(d.local, DateTimeKind::Unspecified),
                        -i128::from(t.ticks),
                    )?;
                    dto_value(moved.ticks, d.offset)?
                }
                _ => return Err(no_overload("Subtract", 1)),
            },
            ("tounixtimeseconds", 0) => {
                Value::Int64((d.utc() - UNIX_EPOCH_TICKS).div_euclid(TICKS_PER_SECOND))
            }
            ("tounixtimemilliseconds", 0) => {
                Value::Int64((d.utc() - UNIX_EPOCH_TICKS).div_euclid(TICKS_PER_MS))
            }
            ("touniversaltime", 0) => dto_from_utc(d.utc(), 0)?,
            ("tolocaltime", 0) => {
                let local = utc_to_local(d.utc());
                dto_value(local, local_offset_minutes(local))?
            }
            ("tooffset", 1) => {
                let off =
                    offset_minutes_of(&arg(args, 0)).ok_or_else(|| no_overload("ToOffset", 1))?;
                dto_from_utc(d.utc(), off)?
            }
            ("tostring", 0..=2) => {
                let (fmt, culture) = fmt_and_culture(cx, args)?;
                let local = PsDateTime::new(d.local, DateTimeKind::Unspecified);
                let text = if fmt.is_empty() {
                    let pattern = format!("{} {} zzz", culture.short_date, culture.long_time);
                    format_datetime(local, Some(d.offset), &pattern, culture)?
                } else {
                    format_datetime(local, Some(d.offset), &fmt, culture)?
                };
                Value::string(text)
            }
            ("compareto", 1) => match dto_of(&arg(args, 0)) {
                Some(other) => Value::Int32(match d.utc().cmp(&other.utc()) {
                    Ordering::Less => -1,
                    Ordering::Equal => 0,
                    Ordering::Greater => 1,
                }),
                None => return Ok(None),
            },
            ("equalsexact", 1) => match dto_of(&arg(args, 0)) {
                Some(other) => Value::Bool(d.local == other.local && d.offset == other.offset),
                None => Value::Bool(false),
            },
            _ => return Ok(None),
        };
        Ok(Some(result))
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, cx: &mut dyn CallContext) -> String {
        match obj.data::<Dto>() {
            Some(d) => {
                let culture = current(cx);
                let pattern = format!("{} {} zzz", culture.short_date, culture.long_time);
                format_datetime(
                    PsDateTime::new(d.local, DateTimeKind::Unspecified),
                    Some(d.offset),
                    &pattern,
                    culture,
                )
                .unwrap_or_default()
            }
            None => String::new(),
        }
    }

    /// Returns whether the object equals the other value.
    fn obj_equals(&self, obj: &BclObject, other: &Value, _cx: &mut dyn CallContext) -> bool {
        match (obj.data::<Dto>(), dto_of(other)) {
            (Some(a), Some(b)) => a.utc() == b.utc(),
            _ => false,
        }
    }

    /// Compares the object with the other value.
    fn obj_compare(
        &self,
        obj: &BclObject,
        other: &Value,
        _cx: &mut dyn CallContext,
    ) -> Option<Ordering> {
        match (obj.data::<Dto>(), dto_of(other)) {
            (Some(a), Some(b)) => Some(a.utc().cmp(&b.utc())),
            _ => None,
        }
    }

    /// Returns the key under which the object is hashed.
    fn obj_hash_key(&self, obj: &BclObject) -> Option<String> {
        obj.data::<Dto>().map(|d| format!("dto:{}", d.utc()))
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Now", "datetimeoffset Now {get;}"),
                ("UtcNow", "datetimeoffset UtcNow {get;}"),
                ("UnixEpoch", "datetimeoffset UnixEpoch {get;}"),
                ("MinValue", "datetimeoffset MinValue {get;}"),
                ("MaxValue", "datetimeoffset MaxValue {get;}"),
                (
                    "FromUnixTimeSeconds",
                    "datetimeoffset FromUnixTimeSeconds(long seconds)",
                ),
                (
                    "FromUnixTimeMilliseconds",
                    "datetimeoffset FromUnixTimeMilliseconds(long milliseconds)",
                ),
                ("Parse", "datetimeoffset Parse(string input)"),
                (
                    "TryParse",
                    "bool TryParse(string input, [ref] datetimeoffset result)",
                ),
                (
                    "Compare",
                    "int Compare(datetimeoffset first, datetimeoffset second)",
                ),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Date", "datetime Date {get;}"),
                ("DateTime", "datetime DateTime {get;}"),
                ("Day", "int Day {get;}"),
                ("DayOfWeek", "System.DayOfWeek DayOfWeek {get;}"),
                ("DayOfYear", "int DayOfYear {get;}"),
                ("Hour", "int Hour {get;}"),
                ("LocalDateTime", "datetime LocalDateTime {get;}"),
                ("Millisecond", "int Millisecond {get;}"),
                ("Minute", "int Minute {get;}"),
                ("Month", "int Month {get;}"),
                ("Offset", "timespan Offset {get;}"),
                ("Second", "int Second {get;}"),
                ("Ticks", "long Ticks {get;}"),
                ("TimeOfDay", "timespan TimeOfDay {get;}"),
                ("UtcDateTime", "datetime UtcDateTime {get;}"),
                ("UtcTicks", "long UtcTicks {get;}"),
                ("Year", "int Year {get;}"),
                ("Add", "datetimeoffset Add(timespan timeSpan)"),
                ("AddDays", "datetimeoffset AddDays(double days)"),
                ("AddHours", "datetimeoffset AddHours(double hours)"),
                (
                    "AddMilliseconds",
                    "datetimeoffset AddMilliseconds(double milliseconds)",
                ),
                ("AddMinutes", "datetimeoffset AddMinutes(double minutes)"),
                ("AddMonths", "datetimeoffset AddMonths(int months)"),
                ("AddSeconds", "datetimeoffset AddSeconds(double seconds)"),
                ("AddYears", "datetimeoffset AddYears(int years)"),
                ("CompareTo", "int CompareTo(datetimeoffset other)"),
                ("Equals", "bool Equals(datetimeoffset other)"),
                ("EqualsExact", "bool EqualsExact(datetimeoffset other)"),
                (
                    "Subtract",
                    "timespan Subtract(datetimeoffset value), datetimeoffset Subtract(timespan value)",
                ),
                ("ToLocalTime", "datetimeoffset ToLocalTime()"),
                ("ToOffset", "datetimeoffset ToOffset(timespan offset)"),
                (
                    "ToString",
                    "string ToString(), string ToString(string format), string ToString(string format, System.IFormatProvider formatProvider)",
                ),
                ("ToUniversalTime", "datetimeoffset ToUniversalTime()"),
                ("ToUnixTimeMilliseconds", "long ToUnixTimeMilliseconds()"),
                ("ToUnixTimeSeconds", "long ToUnixTimeSeconds()"),
            ],
            false,
        )
    }
}

/// Builds the time span from the value in the unit.
fn span_from(
    cx: &mut dyn CallContext,
    value: &Value,
    unit: f64,
) -> Result<PsTimeSpan, RuntimeError> {
    let number = to_f64(cx, value)?;
    let ticks = (number * unit).round();
    if !ticks.is_finite() || ticks.abs() >= 9.223_372_036_854_775e18 {
        return Err(RuntimeError::new(
            "System.OverflowException",
            "TimeSpan overflowed because the duration is too long.",
        ));
    }
    Ok(PsTimeSpan::from_ticks(num_traits::AsPrimitive::<i64>::as_(
        ticks,
    )))
}

/// Returns the total of the time span in the unit.
fn span_total(
    cx: &mut dyn CallContext,
    args: &[Value],
    unit: i64,
) -> Result<PsTimeSpan, RuntimeError> {
    let mut total: i128 = 0;
    for (i, arg) in args.iter().enumerate() {
        let n = i128::from(to_i64(cx, arg)?);
        let weight: i128 = match (args.len(), i) {
            (3, 0) | (4 | 5, 1) => 36_000_000_000,
            (3, 1) | (4 | 5, 2) => 600_000_000,
            (3, 2) | (4 | 5, 3) => 10_000_000,
            (4 | 5, 0) => i128::from(TICKS_PER_DAY),
            (5, 4) => 10_000,
            _ => i128::from(unit),
        };
        total += n * weight;
    }
    i64::try_from(total)
        .map(PsTimeSpan::from_ticks)
        .map_err(|_| {
            RuntimeError::new(
                "System.ArgumentOutOfRangeException",
                "TimeSpan overflowed because the duration is too long.",
            )
        })
}

/// `System.TimeSpan`.
pub(crate) struct TimeSpanModule;

impl Module for TimeSpanModule {
    /// Constructs the time span from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args.len() {
            0 => Ok(Value::TimeSpan(PsTimeSpan::from_ticks(0))),
            1 => Ok(Value::TimeSpan(PsTimeSpan::from_ticks(to_i64(
                cx,
                &arg(args, 0),
            )?))),
            3..=5 => Ok(Value::TimeSpan(span_total(cx, args, 1)?)),
            _ => Err(crate::util::no_ctor("System.TimeSpan")),
        }
    }

    /// Converts the value to a time span.
    fn convert_from(&self, _ty: &BclType, value: &Value, cx: &mut dyn CallContext) -> MemberResult {
        match value {
            Value::String(text) => {
                let culture = &crate::culture::INVARIANT;
                let _ = cx;
                match parse_timespan(text, culture) {
                    Ok(ts) => Ok(Some(Value::TimeSpan(ts))),
                    Err(_) => Err(RuntimeError::invalid_cast(
                        text,
                        "System.String",
                        "System.TimeSpan",
                    )),
                }
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        Ok(Some(match name {
            "zero" => Value::TimeSpan(PsTimeSpan::from_ticks(0)),
            "maxvalue" => Value::TimeSpan(PsTimeSpan::from_ticks(i64::MAX)),
            "minvalue" => Value::TimeSpan(PsTimeSpan::from_ticks(i64::MIN)),
            "tickspersecond" => Value::Int64(TICKS_PER_SECOND),
            "tickspermillisecond" => Value::Int64(TICKS_PER_MS),
            "ticksperminute" => Value::Int64(600_000_000),
            "ticksperhour" => Value::Int64(36_000_000_000),
            "ticksperday" => Value::Int64(TICKS_PER_DAY),
            _ => return Ok(None),
        }))
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let unit = match name {
            "fromdays" => Some(TICKS_PER_DAY as f64),
            "fromhours" => Some(36_000_000_000.0),
            "fromminutes" => Some(600_000_000.0),
            "fromseconds" => Some(10_000_000.0),
            "frommilliseconds" => Some(10_000.0),
            "frommicroseconds" => Some(10.0),
            "fromticks" => Some(1.0),
            _ => None,
        };
        if let Some(factor) = unit {
            if args.is_empty() {
                return Err(no_overload(name, 0));
            }
            return Ok(Some(Value::TimeSpan(span_from(cx, &arg(args, 0), factor)?)));
        }
        match (name, args.len()) {
            ("parse", 1..=2) => {
                let text = text_arg(cx, &arg(args, 0));
                let culture = match args.get(1) {
                    Some(v) => culture_arg(cx, v)?,
                    None => current(cx),
                };
                Ok(Some(Value::TimeSpan(parse_timespan(&text, culture)?)))
            }
            ("parseexact", 3..=4) => {
                let text = text_arg(cx, &arg(args, 0));
                let culture = culture_arg(cx, &arg(args, 2))?;
                Ok(Some(Value::TimeSpan(parse_timespan(&text, culture)?)))
            }
            ("tryparse", 2..=3) => {
                let last = args.len() - 1;
                let text = text_arg(cx, &arg(args, 0));
                let culture = if last == 2 {
                    culture_arg(cx, &arg(args, 1))?
                } else {
                    current(cx)
                };
                match parse_timespan(&text, culture) {
                    Ok(ts) => {
                        set_ref(&arg(args, last), Value::TimeSpan(ts));
                        Ok(Some(Value::Bool(true)))
                    }
                    Err(_) => {
                        set_ref(&arg(args, last), Value::TimeSpan(PsTimeSpan::from_ticks(0)));
                        Ok(Some(Value::Bool(false)))
                    }
                }
            }
            ("compare", 2) => match (ts_of(&arg(args, 0)), ts_of(&arg(args, 1))) {
                (Some(a), Some(b)) => Ok(Some(Value::Int32(match a.ticks.cmp(&b.ticks) {
                    Ordering::Less => -1,
                    Ordering::Equal => 0,
                    Ordering::Greater => 1,
                }))),
                _ => Err(no_overload("Compare", 2)),
            },
            _ => Ok(None),
        }
    }

    /// Returns the value of the property of the target.
    fn prop(
        &self,
        _ty: &BclType,
        target: &Value,
        name: &str,
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(ts) = ts_of(target) else {
            return Ok(None);
        };
        let t = ts.ticks;
        Ok(Some(match name {
            "days" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(t / TICKS_PER_DAY)),
            "hours" => Value::Int32(((t / 36_000_000_000) % 24) as i32),
            "minutes" => Value::Int32(((t / 600_000_000) % 60) as i32),
            "seconds" => Value::Int32(((t / TICKS_PER_SECOND) % 60) as i32),
            "milliseconds" => Value::Int32(((t / TICKS_PER_MS) % 1000) as i32),
            "microseconds" => Value::Int32(((t / 10) % 1000) as i32),
            "nanoseconds" => Value::Int32(num_traits::AsPrimitive::<i32>::as_((t % 10) * 100)),
            "ticks" => Value::Int64(t),
            "totaldays" => Value::Double(t as f64 / TICKS_PER_DAY as f64),
            "totalhours" => Value::Double(t as f64 / 36_000_000_000.0),
            "totalminutes" => Value::Double(t as f64 / 600_000_000.0),
            "totalseconds" => Value::Double(t as f64 / 10_000_000.0),
            "totalmilliseconds" => Value::Double(t as f64 / 10_000.0),
            "totalmicroseconds" => Value::Double(t as f64 / 10.0),
            "totalnanoseconds" => Value::Double(t as f64 * 100.0),
            _ => return Ok(None),
        }))
    }

    /// Calls the method with the name on the target.
    fn call(
        &self,
        _ty: &BclType,
        target: &Value,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(ts) = ts_of(target) else {
            return Ok(None);
        };
        let overflow_error = || {
            RuntimeError::new(
                "System.OverflowException",
                "TimeSpan overflowed because the duration is too long.",
            )
        };
        let result = match (name, args.len()) {
            ("add", 1) => match ts_of(&arg(args, 0)) {
                Some(o) => Value::TimeSpan(PsTimeSpan::from_ticks(
                    ts.ticks.checked_add(o.ticks).ok_or_else(overflow_error)?,
                )),
                None => return Err(no_overload("Add", 1)),
            },
            ("subtract", 1) => match ts_of(&arg(args, 0)) {
                Some(o) => Value::TimeSpan(PsTimeSpan::from_ticks(
                    ts.ticks.checked_sub(o.ticks).ok_or_else(overflow_error)?,
                )),
                None => return Err(no_overload("Subtract", 1)),
            },
            ("multiply", 1) => {
                let f = to_f64(cx, &arg(args, 0))?;
                Value::TimeSpan(span_from(cx, &Value::Double(ts.ticks as f64 * f), 1.0)?)
            }
            ("divide", 1) => match ts_of(&arg(args, 0)) {
                Some(o) => {
                    if o.ticks == 0 {
                        Value::Double(f64::INFINITY)
                    } else {
                        Value::Double(ts.ticks as f64 / o.ticks as f64)
                    }
                }
                None => {
                    let f = to_f64(cx, &arg(args, 0))?;
                    Value::TimeSpan(span_from(cx, &Value::Double(ts.ticks as f64 / f), 1.0)?)
                }
            },
            ("negate", 0) => Value::TimeSpan(PsTimeSpan::from_ticks(
                ts.ticks.checked_neg().ok_or_else(overflow_error)?,
            )),
            ("duration", 0) => Value::TimeSpan(PsTimeSpan::from_ticks(
                ts.ticks.checked_abs().ok_or_else(overflow_error)?,
            )),
            ("tostring", 0..=2) => {
                let (fmt, culture) = fmt_and_culture(cx, args)?;
                Value::string(format_timespan(ts, &fmt, culture)?)
            }
            ("compareto", 1) => match ts_of(&arg(args, 0)) {
                Some(o) => Value::Int32(match ts.ticks.cmp(&o.ticks) {
                    Ordering::Less => -1,
                    Ordering::Equal => 0,
                    Ordering::Greater => 1,
                }),
                None => return Ok(None),
            },
            ("equals", 1) => Value::Bool(ts_of(&arg(args, 0)).is_some_and(|o| o.ticks == ts.ticks)),
            _ => return Ok(None),
        };
        Ok(Some(result))
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Zero", "timespan Zero {get;}"),
                ("MaxValue", "timespan MaxValue {get;}"),
                ("MinValue", "timespan MinValue {get;}"),
                ("TicksPerSecond", "long TicksPerSecond {get;}"),
                ("FromDays", "timespan FromDays(double value)"),
                ("FromHours", "timespan FromHours(double value)"),
                ("FromMinutes", "timespan FromMinutes(double value)"),
                ("FromSeconds", "timespan FromSeconds(double value)"),
                (
                    "FromMilliseconds",
                    "timespan FromMilliseconds(double value)",
                ),
                ("FromTicks", "timespan FromTicks(long value)"),
                (
                    "Parse",
                    "timespan Parse(string s), timespan Parse(string input, System.IFormatProvider formatProvider)",
                ),
                ("TryParse", "bool TryParse(string s, [ref] timespan result)"),
                (
                    "ParseExact",
                    "timespan ParseExact(string input, string format, System.IFormatProvider formatProvider)",
                ),
                ("Compare", "int Compare(timespan t1, timespan t2)"),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Days", "int Days {get;}"),
                ("Hours", "int Hours {get;}"),
                ("Milliseconds", "int Milliseconds {get;}"),
                ("Minutes", "int Minutes {get;}"),
                ("Seconds", "int Seconds {get;}"),
                ("Ticks", "long Ticks {get;}"),
                ("TotalDays", "double TotalDays {get;}"),
                ("TotalHours", "double TotalHours {get;}"),
                ("TotalMilliseconds", "double TotalMilliseconds {get;}"),
                ("TotalMinutes", "double TotalMinutes {get;}"),
                ("TotalSeconds", "double TotalSeconds {get;}"),
                ("Add", "timespan Add(timespan ts)"),
                (
                    "CompareTo",
                    "int CompareTo(System.Object value), int CompareTo(timespan value)",
                ),
                (
                    "Divide",
                    "timespan Divide(double divisor), double Divide(timespan ts)",
                ),
                ("Duration", "timespan Duration()"),
                (
                    "Equals",
                    "bool Equals(System.Object value), bool Equals(timespan obj)",
                ),
                ("GetHashCode", "int GetHashCode()"),
                ("Multiply", "timespan Multiply(double factor)"),
                ("Negate", "timespan Negate()"),
                ("Subtract", "timespan Subtract(timespan ts)"),
                (
                    "ToString",
                    "string ToString(), string ToString(string format), string ToString(string format, System.IFormatProvider formatProvider)",
                ),
            ],
            false,
        )
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
