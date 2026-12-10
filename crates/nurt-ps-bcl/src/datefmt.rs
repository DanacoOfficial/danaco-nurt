// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::datefmt
// Responsibility:   Calendar arithmetic, date and time span formats and parsing.
// Dependencies:     jiff, nurt-ps-runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Calendar arithmetic and the formats of `DateTime`, `DateTimeOffset` and
//! `TimeSpan`.
//!
//! A date is a count of 100-nanosecond ticks since 0001-01-01T00:00:00 in
//! the proleptic Gregorian calendar. The local time zone comes from the
//! operating system (the `TZ` variable on Unix).

use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::value::{
    DateTimeKind, PsDateTime, PsTimeSpan, TICKS_PER_SECOND, UNIX_EPOCH_TICKS,
};

use crate::culture::{Culture, INVARIANT};
use crate::util::{format_error, overflow};

/// Ticks in one day.
pub(crate) const TICKS_PER_DAY: i64 = 864_000_000_000;
/// Ticks in one millisecond.
pub(crate) const TICKS_PER_MS: i64 = 10_000;
/// The largest tick count of a `DateTime`.
pub(crate) const MAX_TICKS: i64 = 3_155_378_975_999_999_999;

static TIME_ZONE: LazyLock<jiff::tz::TimeZone> = LazyLock::new(jiff::tz::TimeZone::system);

/// Days since 1970-01-01 of a civil date.
pub(crate) fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date of a count of days since 1970-01-01.
pub(crate) fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Whether `year` is a leap year.
pub(crate) fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Days in a month.
pub(crate) fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if is_leap(year) {
                29
            } else {
                28
            }
        }
    }
}

/// The fields of a tick count.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Parts {
    pub(crate) year: i64,
    pub(crate) month: i64,
    pub(crate) day: i64,
    pub(crate) hour: i64,
    pub(crate) minute: i64,
    pub(crate) second: i64,
    pub(crate) frac: i64,
    pub(crate) dow: i64,
    pub(crate) doy: i64,
}

/// Splits ticks into calendar fields.
pub(crate) fn parts_of(ticks: i64) -> Parts {
    let days = ticks.div_euclid(TICKS_PER_DAY);
    let rem = ticks.rem_euclid(TICKS_PER_DAY);
    let (year, month, day) = civil_from_days(days - 719_162);
    let seconds = rem / TICKS_PER_SECOND;
    Parts {
        year,
        month,
        day,
        hour: seconds / 3600,
        minute: (seconds / 60) % 60,
        second: seconds % 60,
        frac: rem % TICKS_PER_SECOND,
        dow: (days + 1).rem_euclid(7),
        doy: days - (days_from_civil(year, 1, 1) + 719_162) + 1,
    }
}

/// Ticks of a calendar date and time; `None` when a field is out of range.
pub(crate) fn make_ticks(
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
    frac: i64,
) -> Option<i64> {
    if !(1..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || day < 1
        || day > days_in_month(year, month)
        || !(0..24).contains(&hour)
        || !(0..60).contains(&minute)
        || !(0..60).contains(&second)
        || !(0..TICKS_PER_SECOND).contains(&frac)
    {
        return None;
    }
    let days = days_from_civil(year, month, day) + 719_162;
    let time = (hour * 3600 + minute * 60 + second) * TICKS_PER_SECOND + frac;
    Some(days * TICKS_PER_DAY + time)
}

/// The current time as UTC ticks.
pub(crate) fn now_utc_ticks() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => {
            UNIX_EPOCH_TICKS
                + num_traits::AsPrimitive::<i64>::as_(d.as_secs()) * TICKS_PER_SECOND
                + i64::from(d.subsec_nanos() / 100)
        }
        Err(_) => UNIX_EPOCH_TICKS,
    }
}

/// Offset of the local time zone from UTC, in seconds, at a UTC instant.
pub(crate) fn offset_at_utc(utc_ticks: i64) -> i64 {
    let seconds = (utc_ticks - UNIX_EPOCH_TICKS).div_euclid(TICKS_PER_SECOND);
    match jiff::Timestamp::from_second(seconds) {
        Ok(stamp) => i64::from(TIME_ZONE.to_offset(stamp).seconds()),
        Err(_) => 0,
    }
}

/// Local ticks of a UTC instant.
pub(crate) fn utc_to_local(utc_ticks: i64) -> i64 {
    utc_ticks + offset_at_utc(utc_ticks) * TICKS_PER_SECOND
}

/// UTC ticks of a local time.
pub(crate) fn local_to_utc(local_ticks: i64) -> i64 {
    let first = offset_at_utc(local_ticks);
    let guess = local_ticks - first * TICKS_PER_SECOND;
    let second = offset_at_utc(guess);
    if second == first {
        guess
    } else {
        local_ticks - second * TICKS_PER_SECOND
    }
}

/// The local offset in minutes that applies to a date.
pub(crate) fn local_offset_minutes(local_ticks: i64) -> i32 {
    let utc = local_to_utc(local_ticks);
    num_traits::AsPrimitive::<i32>::as_((local_ticks - utc) / (TICKS_PER_SECOND * 60))
}

/// Converts a date to UTC.
pub(crate) fn to_universal(dt: PsDateTime) -> PsDateTime {
    match dt.kind() {
        DateTimeKind::Utc => dt,
        _ => PsDateTime::new(
            local_to_utc(dt.ticks).clamp(0, MAX_TICKS),
            DateTimeKind::Utc,
        ),
    }
}

/// Converts a date to local time.
pub(crate) fn to_local(dt: PsDateTime) -> PsDateTime {
    match dt.kind() {
        DateTimeKind::Local => dt,
        DateTimeKind::Utc => PsDateTime::new(
            utc_to_local(dt.ticks).clamp(0, MAX_TICKS),
            DateTimeKind::Local,
        ),
        DateTimeKind::Unspecified => PsDateTime::new(
            utc_to_local(dt.ticks).clamp(0, MAX_TICKS),
            DateTimeKind::Local,
        ),
    }
}

/// Returns the month and day pattern of the culture.
fn month_day_pattern(c: &Culture) -> &'static str {
    match c.name {
        "en-US" => "MMMM d",
        "pl-PL" | "fr-FR" | "en-GB" => "d MMMM",
        "de-DE" => "d. MMMM",
        _ => "MMMM dd",
    }
}

/// Returns the year and month pattern of the culture.
fn year_month_pattern(c: &Culture) -> &'static str {
    if c.name.is_empty() {
        "yyyy MMMM"
    } else {
        "MMMM yyyy"
    }
}

/// Formats the offset in minutes as text with the given number of digits.
fn offset_text(minutes: i32, digits: usize) -> String {
    let sign = if minutes < 0 { '-' } else { '+' };
    let abs = minutes.abs();
    let (h, m) = (abs / 60, abs % 60);
    match digits {
        1 => format!("{sign}{h}"),
        2 => format!("{sign}{h:02}"),
        _ => format!("{sign}{h:02}:{m:02}"),
    }
}

/// Formats a date. `offset_minutes` is the offset of a `DateTimeOffset`.
///
/// # Errors
///
/// `System.FormatException` for an unknown standard format.
pub(crate) fn format_datetime(
    dt: PsDateTime,
    offset_minutes: Option<i32>,
    spec: &str,
    c: &Culture,
) -> Result<String, RuntimeError> {
    let spec = if spec.is_empty() { "G" } else { spec };
    let mut single = spec.chars();
    let (first, rest) = (single.next(), single.next());
    if let (Some(ch), None) = (first, rest) {
        let (pattern, culture): (String, &Culture) = match ch {
            'd' => (c.short_date.to_owned(), c),
            'D' => (c.long_date.to_owned(), c),
            'f' => (format!("{} {}", c.long_date, c.short_time), c),
            'F' => (format!("{} {}", c.long_date, c.long_time), c),
            'g' => (format!("{} {}", c.short_date, c.short_time), c),
            'G' => (format!("{} {}", c.short_date, c.long_time), c),
            'm' | 'M' => (month_day_pattern(c).to_owned(), c),
            'y' | 'Y' => (year_month_pattern(c).to_owned(), c),
            't' => (c.short_time.to_owned(), c),
            'T' => (c.long_time.to_owned(), c),
            's' => ("yyyy'-'MM'-'dd'T'HH':'mm':'ss".to_owned(), &INVARIANT),
            'o' | 'O' => (
                "yyyy'-'MM'-'dd'T'HH':'mm':'ss'.'fffffffK".to_owned(),
                &INVARIANT,
            ),
            'r' | 'R' => ("ddd, dd MMM yyyy HH':'mm':'ss 'GMT'".to_owned(), &INVARIANT),
            'u' => ("yyyy'-'MM'-'dd HH':'mm':'ss'Z'".to_owned(), &INVARIANT),
            'U' => {
                let universal = to_universal(dt);
                return Ok(format_pattern(
                    universal,
                    None,
                    &format!("{} {}", c.long_date, c.long_time),
                    c,
                ));
            }
            _ => return Err(format_error("Format specifier was invalid.")),
        };
        return Ok(format_pattern(dt, offset_minutes, &pattern, culture));
    }
    Ok(format_pattern(dt, offset_minutes, spec, c))
}

/// Returns the number of consecutive equal characters at the position.
fn run_length(chars: &[char], at: usize) -> usize {
    let Some(&ch) = chars.get(at) else {
        return 0;
    };
    chars.iter().skip(at).take_while(|c| **c == ch).count()
}

/// Formats the date and time with the pattern.
fn format_pattern(
    dt: PsDateTime,
    offset_minutes: Option<i32>,
    pattern: &str,
    c: &Culture,
) -> String {
    let p = parts_of(dt.ticks);
    let chars: Vec<char> = pattern.chars().collect();
    let has_day = chars.contains(&'d');
    let mut out = String::new();
    let mut i = 0usize;
    let zone_minutes = |dt: PsDateTime| -> i32 {
        match offset_minutes {
            Some(m) => m,
            None => match dt.kind() {
                DateTimeKind::Utc => 0,
                _ => local_offset_minutes(dt.ticks),
            },
        }
    };
    while let Some(&ch) = chars.get(i) {
        let n = run_length(&chars, i);
        match ch {
            'd' => {
                match n {
                    1 => out.push_str(&p.day.to_string()),
                    2 => out.push_str(&format!("{:02}", p.day)),
                    3 => out.push_str(
                        c.days_abbr
                            .get(num_traits::AsPrimitive::<usize>::as_(p.dow))
                            .copied()
                            .unwrap_or_default(),
                    ),
                    _ => out.push_str(
                        c.days
                            .get(num_traits::AsPrimitive::<usize>::as_(p.dow))
                            .copied()
                            .unwrap_or_default(),
                    ),
                }
                i += n;
            }
            'f' | 'F' => {
                let width = n.min(7);
                let digits = format!("{:07}", p.frac);
                let mut text = digits[..width].to_owned();
                if ch == 'F' {
                    while text.ends_with('0') {
                        text.pop();
                    }
                    if text.is_empty() && out.ends_with('.') {
                        out.pop();
                    }
                }
                out.push_str(&text);
                i += n;
            }
            'g' => {
                out.push_str("A.D.");
                i += n;
            }
            'h' => {
                let hour = if p.hour % 12 == 0 { 12 } else { p.hour % 12 };
                if n == 1 {
                    out.push_str(&hour.to_string());
                } else {
                    out.push_str(&format!("{hour:02}"));
                }
                i += n;
            }
            'H' => {
                if n == 1 {
                    out.push_str(&p.hour.to_string());
                } else {
                    out.push_str(&format!("{:02}", p.hour));
                }
                i += n;
            }
            'm' => {
                if n == 1 {
                    out.push_str(&p.minute.to_string());
                } else {
                    out.push_str(&format!("{:02}", p.minute));
                }
                i += n;
            }
            's' => {
                if n == 1 {
                    out.push_str(&p.second.to_string());
                } else {
                    out.push_str(&format!("{:02}", p.second));
                }
                i += n;
            }
            'M' => {
                let index = num_traits::AsPrimitive::<usize>::as_(p.month - 1);
                match n {
                    1 => out.push_str(&p.month.to_string()),
                    2 => out.push_str(&format!("{:02}", p.month)),
                    3 => out.push_str(c.months_abbr.get(index).copied().unwrap_or_default()),
                    _ => {
                        if has_day {
                            out.push_str(c.months_gen.get(index).copied().unwrap_or_default());
                        } else {
                            out.push_str(c.months.get(index).copied().unwrap_or_default());
                        }
                    }
                }
                i += n;
            }
            't' => {
                let designator = if p.hour < 12 { c.am } else { c.pm };
                if n == 1 {
                    out.extend(designator.chars().take(1));
                } else {
                    out.push_str(designator);
                }
                i += n;
            }
            'y' => {
                match n {
                    1 => out.push_str(&(p.year % 100).to_string()),
                    2 => out.push_str(&format!("{:02}", p.year % 100)),
                    _ => out.push_str(&format!("{:0width$}", p.year, width = n)),
                }
                i += n;
            }
            'z' => {
                out.push_str(&offset_text(zone_minutes(dt), n));
                i += n;
            }
            'K' => {
                match (offset_minutes, dt.kind()) {
                    (Some(m), _) => out.push_str(&offset_text(m, 3)),
                    (None, DateTimeKind::Utc) => out.push('Z'),
                    (None, DateTimeKind::Local) => {
                        out.push_str(&offset_text(local_offset_minutes(dt.ticks), 3));
                    }
                    (None, DateTimeKind::Unspecified) => {}
                }
                i += 1;
            }
            ':' => {
                out.push_str(c.time_sep);
                i += 1;
            }
            '/' => {
                out.push_str(c.date_sep);
                i += 1;
            }
            '\'' | '"' => {
                let mut j = i + 1;
                while let Some(&quoted) = chars.get(j)
                    && quoted != ch
                {
                    out.push(quoted);
                    j += 1;
                }
                i = j + 1;
            }
            '\\' => {
                if let Some(&escaped) = chars.get(i + 1) {
                    out.push(escaped);
                }
                i += 2;
            }
            '%' => {
                if let Some(next) = chars.get(i + 1) {
                    let single: String = next.to_string();
                    out.push_str(&format_pattern(dt, offset_minutes, &single, c));
                }
                i += 2;
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    out
}

/// Formats a time span with a standard (`c`, `g`, `G`) or custom format.
///
/// # Errors
///
/// `System.FormatException` for an invalid format.
pub(crate) fn format_timespan(
    ts: PsTimeSpan,
    spec: &str,
    c: &Culture,
) -> Result<String, RuntimeError> {
    let negative = ts.ticks < 0;
    let abs = ts.ticks.unsigned_abs();
    let ticks_per_second = TICKS_PER_SECOND as u64;
    let days = abs / (TICKS_PER_DAY as u64);
    let rem = abs % (TICKS_PER_DAY as u64);
    let hours = rem / (3600 * ticks_per_second);
    let minutes = (rem / (60 * ticks_per_second)) % 60;
    let seconds = (rem / ticks_per_second) % 60;
    let frac = rem % ticks_per_second;
    let sign = if negative { "-" } else { "" };
    let spec = if spec.is_empty() { "c" } else { spec };
    if spec.chars().count() == 1 {
        let ch = spec.chars().next().unwrap_or('c');
        let text = match ch {
            'c' | 't' | 'T' => {
                let mut out = String::from(sign);
                if days > 0 {
                    out.push_str(&format!("{days}."));
                }
                out.push_str(&format!("{hours:02}:{minutes:02}:{seconds:02}"));
                if frac > 0 {
                    out.push_str(&format!(".{frac:07}"));
                }
                out
            }
            'g' => {
                let mut out = String::from(sign);
                if days > 0 {
                    out.push_str(&format!("{days}{}", c.time_sep));
                }
                out.push_str(&format!(
                    "{hours}{}{minutes:02}{}{seconds:02}",
                    c.time_sep, c.time_sep
                ));
                if frac > 0 {
                    let digits = format!("{frac:07}");
                    out.push_str(c.decimal);
                    out.push_str(digits.trim_end_matches('0'));
                }
                out
            }
            'G' => {
                let mut out = String::from(sign);
                out.push_str(&format!(
                    "{days}{}{hours:02}{}{minutes:02}{}{seconds:02}{}{frac:07}",
                    c.time_sep, c.time_sep, c.time_sep, c.decimal
                ));
                out
            }
            _ => return Err(format_error("Input string was not in a correct format.")),
        };
        return Ok(text);
    }
    let chars: Vec<char> = spec.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while let Some(&ch) = chars.get(i) {
        let n = run_length(&chars, i);
        match ch {
            'd' => {
                out.push_str(&format!("{days:0width$}", width = n.min(8)));
                i += n;
            }
            'h' => {
                out.push_str(&format!("{hours:0width$}", width = n.min(2)));
                i += n;
            }
            'm' => {
                out.push_str(&format!("{minutes:0width$}", width = n.min(2)));
                i += n;
            }
            's' => {
                out.push_str(&format!("{seconds:0width$}", width = n.min(2)));
                i += n;
            }
            'f' | 'F' => {
                let digits = format!("{frac:07}");
                let mut text = digits[..n.min(7)].to_owned();
                if ch == 'F' {
                    while text.ends_with('0') {
                        text.pop();
                    }
                    if text.is_empty() && out.ends_with('.') {
                        out.pop();
                    }
                }
                out.push_str(&text);
                i += n;
            }
            '\'' | '"' => {
                let mut j = i + 1;
                while let Some(&quoted) = chars.get(j)
                    && quoted != ch
                {
                    out.push(quoted);
                    j += 1;
                }
                i = j + 1;
            }
            '\\' => {
                if let Some(&escaped) = chars.get(i + 1) {
                    out.push(escaped);
                }
                i += 2;
            }
            '%' => i += 1,
            _ => return Err(format_error("Input string was not in a correct format.")),
        }
    }
    Ok(out)
}

/// Fields read from text by [`parse_pattern`].
#[derive(Clone, Debug, Default)]
pub(crate) struct DateParts {
    pub(crate) year: Option<i64>,
    pub(crate) month: Option<i64>,
    pub(crate) day: Option<i64>,
    pub(crate) hour: Option<i64>,
    pub(crate) minute: Option<i64>,
    pub(crate) second: Option<i64>,
    pub(crate) frac: i64,
    pub(crate) offset_minutes: Option<i32>,
    pub(crate) utc: bool,
    pub(crate) pm: Option<bool>,
}

/// Reads the digits at the position within the minimum and the maximum count.
fn read_digits(t: &[char], pos: &mut usize, min: usize, max: usize) -> Option<i64> {
    let start = *pos;
    let mut value: i64 = 0;
    let mut count = 0usize;
    while count < max
        && let Some(&unit) = t.get(*pos)
    {
        match unit.to_digit(10) {
            Some(d) => {
                value = value * 10 + i64::from(d);
                *pos += 1;
                count += 1;
            }
            None => break,
        }
    }
    if count < min {
        *pos = start;
        return None;
    }
    Some(value)
}

/// Matches one of the names at the position and returns its index.
fn match_name(t: &[char], pos: &mut usize, names: &[&str]) -> Option<usize> {
    let rest: String = t.iter().skip(*pos).collect::<String>().to_lowercase();
    let mut best: Option<(usize, usize)> = None;
    for (i, name) in names.iter().enumerate() {
        let lower = name.to_lowercase();
        if !lower.is_empty() && rest.starts_with(&lower) {
            let len = lower.chars().count();
            if best.is_none_or(|(_, l)| len > l) {
                best = Some((i, len));
            }
        }
    }
    let (index, len) = best?;
    *pos += len;
    Some(index)
}

/// Expands the standard format specifier into its pattern for the culture.
fn expand_standard(spec: &str, c: &Culture) -> String {
    let mut chars = spec.chars();
    if let (Some(ch), None) = (chars.next(), chars.next()) {
        return match ch {
            'd' => c.short_date.to_owned(),
            'D' => c.long_date.to_owned(),
            'f' => format!("{} {}", c.long_date, c.short_time),
            'F' => format!("{} {}", c.long_date, c.long_time),
            'g' => format!("{} {}", c.short_date, c.short_time),
            'G' => format!("{} {}", c.short_date, c.long_time),
            'm' | 'M' => month_day_pattern(c).to_owned(),
            'y' | 'Y' => year_month_pattern(c).to_owned(),
            't' => c.short_time.to_owned(),
            'T' => c.long_time.to_owned(),
            's' => "yyyy'-'MM'-'dd'T'HH':'mm':'ss".to_owned(),
            'o' | 'O' => "yyyy'-'MM'-'dd'T'HH':'mm':'ss.FFFFFFFK".to_owned(),
            'r' | 'R' => "ddd, dd MMM yyyy HH':'mm':'ss 'GMT'".to_owned(),
            'u' => "yyyy'-'MM'-'dd HH':'mm':'ss'Z'".to_owned(),
            _ => spec.to_owned(),
        };
    }
    spec.to_owned()
}

/// Reads `text` with the format `pattern`; `None` when it does not match.
pub(crate) fn parse_pattern(text: &str, pattern: &str, c: &Culture) -> Option<DateParts> {
    let pattern = expand_standard(pattern, c);
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let mut parts = DateParts::default();
    let mut pos = 0usize;
    let mut i = 0usize;
    while let Some(&ch) = p.get(i) {
        let n = run_length(&p, i);
        match ch {
            'd' => {
                if n <= 2 {
                    parts.day = Some(read_digits(&t, &mut pos, n, 2)?);
                } else {
                    let names: &[&str] = if n == 3 { &c.days_abbr } else { &c.days };
                    match_name(&t, &mut pos, names)?;
                }
                i += n;
            }
            'M' => {
                if n <= 2 {
                    parts.month = Some(read_digits(&t, &mut pos, n, 2)?);
                } else if n == 3 {
                    let index = match_name(&t, &mut pos, &c.months_abbr)?;
                    parts.month = Some(num_traits::AsPrimitive::<i64>::as_(index) + 1);
                } else {
                    let index = match match_name(&t, &mut pos, &c.months_gen) {
                        Some(index) => index,
                        None => match_name(&t, &mut pos, &c.months)?,
                    };
                    parts.month = Some(num_traits::AsPrimitive::<i64>::as_(index) + 1);
                }
                i += n;
            }
            'y' => {
                if n <= 2 {
                    let v = read_digits(&t, &mut pos, n, 2)?;
                    parts.year = Some(if n == 2 {
                        if v <= 29 { 2000 + v } else { 1900 + v }
                    } else {
                        v
                    });
                } else {
                    parts.year = Some(read_digits(&t, &mut pos, 4, 4)?);
                }
                i += n;
            }
            'H' | 'h' => {
                parts.hour = Some(read_digits(&t, &mut pos, n.min(2), 2)?);
                i += n;
            }
            'm' => {
                parts.minute = Some(read_digits(&t, &mut pos, n.min(2), 2)?);
                i += n;
            }
            's' => {
                parts.second = Some(read_digits(&t, &mut pos, n.min(2), 2)?);
                i += n;
            }
            'f' => {
                let start = pos;
                let v = read_digits(&t, &mut pos, n, n)?;
                let used = num_traits::AsPrimitive::<u32>::as_(pos - start);
                parts.frac = v * 10i64.pow(7u32.saturating_sub(used));
                i += n;
            }
            'F' => {
                let start = pos;
                if let Some(v) = read_digits(&t, &mut pos, 0, n) {
                    let used = num_traits::AsPrimitive::<u32>::as_(pos - start);
                    if used > 0 {
                        parts.frac = v * 10i64.pow(7u32.saturating_sub(used));
                    }
                }
                i += n;
            }
            't' => {
                let (am, pm) = (c.am.to_lowercase(), c.pm.to_lowercase());
                let rest: String = t.iter().skip(pos).collect::<String>().to_lowercase();
                if n == 1 {
                    let first = rest.chars().next()?;
                    if am.starts_with(first) || first == 'a' {
                        parts.pm = Some(false);
                    } else if pm.starts_with(first) || first == 'p' {
                        parts.pm = Some(true);
                    } else {
                        return None;
                    }
                    pos += 1;
                } else if !am.is_empty() && rest.starts_with(&am) {
                    parts.pm = Some(false);
                    pos += am.chars().count();
                } else if !pm.is_empty() && rest.starts_with(&pm) {
                    parts.pm = Some(true);
                    pos += pm.chars().count();
                } else if rest.starts_with("am") {
                    parts.pm = Some(false);
                    pos += 2;
                } else if rest.starts_with("pm") {
                    parts.pm = Some(true);
                    pos += 2;
                } else {
                    return None;
                }
                i += n;
            }
            'z' | 'K' => {
                if ch == 'K' && pos >= t.len() {
                    i += 1;
                    continue;
                }
                if ch == 'K' && t.get(pos) == Some(&'Z') {
                    parts.utc = true;
                    parts.offset_minutes = Some(0);
                    pos += 1;
                    i += 1;
                    continue;
                }
                let sign = match t.get(pos) {
                    Some('+') => 1,
                    Some('-') => -1,
                    _ => {
                        if ch == 'K' {
                            i += 1;
                            continue;
                        }
                        return None;
                    }
                };
                pos += 1;
                let hours = read_digits(&t, &mut pos, 1, 2)?;
                let mut minutes = 0;
                if t.get(pos) == Some(&':') {
                    pos += 1;
                    minutes = read_digits(&t, &mut pos, 2, 2)?;
                } else if let Some(m) = read_digits(&t, &mut pos, 2, 2) {
                    minutes = m;
                }
                parts.offset_minutes =
                    Some(sign * num_traits::AsPrimitive::<i32>::as_(hours * 60 + minutes));
                i += if ch == 'K' { 1 } else { n };
            }
            ':' => {
                if t.get(pos).copied() == Some(':') {
                    pos += 1;
                } else if t
                    .iter()
                    .skip(pos)
                    .collect::<String>()
                    .starts_with(c.time_sep)
                    && !c.time_sep.is_empty()
                {
                    pos += c.time_sep.chars().count();
                } else {
                    return None;
                }
                i += 1;
            }
            '/' => {
                if t.get(pos).copied() == Some('/') {
                    pos += 1;
                } else if !c.date_sep.is_empty()
                    && t.iter()
                        .skip(pos)
                        .collect::<String>()
                        .starts_with(c.date_sep)
                {
                    pos += c.date_sep.chars().count();
                } else {
                    return None;
                }
                i += 1;
            }
            '\'' | '"' => {
                let mut j = i + 1;
                let mut literal = String::new();
                while let Some(&lit) = p.get(j)
                    && lit != ch
                {
                    literal.push(lit);
                    j += 1;
                }
                for expected in literal.chars() {
                    if t.get(pos).copied() == Some(expected) {
                        pos += 1;
                    } else {
                        return None;
                    }
                }
                if literal == "GMT" || literal == "UTC" {
                    parts.utc = true;
                    parts.offset_minutes = Some(0);
                }
                i = j + 1;
            }
            '\\' => {
                if let Some(&escaped) = p.get(i + 1) {
                    if t.get(pos).copied() == Some(escaped) {
                        pos += 1;
                    } else {
                        return None;
                    }
                }
                i += 2;
            }
            ' ' => {
                let start = pos;
                while t.get(pos).is_some_and(|unit| unit.is_whitespace()) {
                    pos += 1;
                }
                if pos == start {
                    return None;
                }
                i += 1;
            }
            other => {
                if t.get(pos).copied() == Some(other) {
                    pos += 1;
                } else {
                    return None;
                }
                i += 1;
            }
        }
    }
    if pos != t.len() {
        return None;
    }
    Some(parts)
}

/// Completes fields read by [`parse_pattern`] into a date. `styles` are the
/// bits of `DateTimeStyles`.
pub(crate) fn finish_parts(parts: &DateParts, styles: i128) -> Option<PsDateTime> {
    let now_local = utc_to_local(now_utc_ticks());
    let today = parts_of(now_local);
    let has_date = parts.year.is_some() || parts.month.is_some() || parts.day.is_some();
    let (year, month, day) = if has_date {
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
    let ticks = make_ticks(
        year,
        month,
        day,
        hour,
        parts.minute.unwrap_or(0),
        parts.second.unwrap_or(0),
        parts.frac,
    )?;
    let adjust_universal = styles & 16 != 0;
    let roundtrip = styles & 128 != 0;
    let assume_universal = styles & 64 != 0;
    let assume_local = styles & 32 != 0;
    if let Some(minutes) = parts.offset_minutes {
        let utc = ticks - i64::from(minutes) * 60 * TICKS_PER_SECOND;
        let utc = utc.clamp(0, MAX_TICKS);
        if adjust_universal || (roundtrip && parts.utc) {
            return Some(PsDateTime::new(utc, DateTimeKind::Utc));
        }
        return Some(PsDateTime::new(
            utc_to_local(utc).clamp(0, MAX_TICKS),
            DateTimeKind::Local,
        ));
    }
    if assume_universal {
        if adjust_universal {
            return Some(PsDateTime::new(ticks, DateTimeKind::Utc));
        }
        return Some(PsDateTime::new(
            utc_to_local(ticks).clamp(0, MAX_TICKS),
            DateTimeKind::Local,
        ));
    }
    if assume_local {
        if adjust_universal {
            return Some(PsDateTime::new(
                local_to_utc(ticks).clamp(0, MAX_TICKS),
                DateTimeKind::Utc,
            ));
        }
        return Some(PsDateTime::new(ticks, DateTimeKind::Local));
    }
    Some(PsDateTime::new(ticks, DateTimeKind::Unspecified))
}

/// `DateTime.ParseExact`: the first of `formats` that matches.
pub(crate) fn parse_exact_list(
    text: &str,
    formats: &[String],
    c: &Culture,
    styles: i128,
) -> Option<PsDateTime> {
    let candidate = if styles & 3 != 0 || styles & 4 != 0 {
        text.trim()
    } else {
        text
    };
    for format in formats {
        if let Some(parts) = parse_pattern(candidate, format, c)
            && let Some(found) = finish_parts(&parts, styles)
        {
            return Some(found);
        }
    }
    None
}

/// `DateTime.Parse`: tries the standard patterns of the culture, the
/// invariant culture and the common ISO and RFC forms.
pub(crate) fn parse_flexible(text: &str, c: &Culture, styles: i128) -> Option<PsDateTime> {
    parse_flexible_parts(text, c).and_then(|parts| finish_parts(&parts, styles))
}

/// The fields of the first pattern of [`parse_flexible`] that reads `text`.
pub(crate) fn parse_flexible_parts(text: &str, c: &Culture) -> Option<DateParts> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let dates = [
        c.short_date,
        c.long_date,
        "yyyy-MM-dd",
        "yyyy-M-d",
        "yyyy/MM/dd",
        "yyyy/M/d",
        "yyyy.MM.dd",
        "yyyyMMdd",
        "M/d/yyyy",
        "MM/dd/yyyy",
        "d.M.yyyy",
        "dd.MM.yyyy",
        "d/M/yyyy",
        "dd/MM/yyyy",
        "MMMM d, yyyy",
        "MMM d, yyyy",
        "MMMM d yyyy",
        "MMM d yyyy",
        "d MMMM yyyy",
        "d MMM yyyy",
        "dd MMM yyyy",
        "ddd, dd MMM yyyy",
        "ddd, d MMM yyyy",
        "dddd, MMMM d, yyyy",
        "dddd, d MMMM yyyy",
        "MMMM yyyy",
        "MMMM d",
        "d MMMM",
    ];
    let times = [
        "",
        " H:mm",
        " H:mm:ss",
        " H:mm:ss.FFFFFFF",
        " h:mm tt",
        " h:mm:ss tt",
        " H:mm:ss K",
        " H:mm:ss.FFFFFFF K",
        " H:mm:ss 'GMT'",
        " H:mm:ss zzz",
        "'T'H:mm",
        "'T'H:mm:ss",
        "'T'H:mm:ss.FFFFFFF",
        "'T'H:mm:ssK",
        "'T'H:mm:ss.FFFFFFFK",
        "'T'H:mmK",
        "H:mm",
        "H:mm:ss",
        " HH:mm:ss'Z'",
    ];
    let mut formats: Vec<String> = Vec::new();
    for date in dates.iter() {
        for time in times.iter() {
            if time.starts_with('H') || time.starts_with("HH") {
                continue;
            }
            formats.push(format!("{date}{time}"));
        }
    }
    for time in [
        "H:mm",
        "H:mm:ss",
        "H:mm:ss.FFFFFFF",
        "h:mm tt",
        "h:mm:ss tt",
        "h:mm:ss.FFFFFFF tt",
    ] {
        formats.push(time.to_owned());
    }
    let attempt = |culture: &Culture| -> Option<DateParts> {
        for format in &formats {
            if let Some(parts) = parse_pattern(text, format, culture)
                && finish_parts(&parts, 0).is_some()
            {
                return Some(parts);
            }
        }
        None
    };
    if let Some(found) = attempt(c) {
        return Some(found);
    }
    if c.name != INVARIANT.name {
        return attempt(&INVARIANT);
    }
    None
}

/// Parses `[-][d.]hh:mm[:ss[.fffffff]]` or a plain number of days.
///
/// # Errors
///
/// `FormatException` for a malformed text, `OverflowException` for a field
/// out of range.
pub(crate) fn parse_timespan(text: &str, c: &Culture) -> Result<PsTimeSpan, RuntimeError> {
    let bad = || {
        format_error(&format!(
            "String '{text}' was not recognized as a valid TimeSpan."
        ))
    };
    let trimmed = text.trim();
    let (negative, body) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed),
    };
    if body.is_empty() {
        return Err(bad());
    }
    let sep = if c.time_sep.is_empty() {
        ":"
    } else {
        c.time_sep
    };
    let fields: Vec<&str> = body.split(sep).collect();
    let digits = |s: &str| -> Result<i64, RuntimeError> {
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad());
        }
        s.parse::<i64>().map_err(|_| overflow("TimeSpan"))
    };
    let days: i64;
    let hours: i64;
    let minutes: i64;
    let seconds: i64;
    let frac: i64;
    let parse_seconds = |s: &str| -> Result<(i64, i64), RuntimeError> {
        match s.split_once('.') {
            Some((whole, fraction)) => {
                if fraction.is_empty()
                    || fraction.len() > 7
                    || !fraction.bytes().all(|b| b.is_ascii_digit())
                {
                    return Err(bad());
                }
                let value = fraction.parse::<i64>().map_err(|_| bad())?;
                Ok((
                    digits(whole)?,
                    value * 10i64.pow(7 - num_traits::AsPrimitive::<u32>::as_(fraction.len())),
                ))
            }
            None => Ok((digits(s)?, 0)),
        }
    };
    match fields.as_slice() {
        [first] => {
            if first.contains('.') {
                return Err(bad());
            }
            days = digits(first)?;
            hours = 0;
            minutes = 0;
            seconds = 0;
            frac = 0;
        }
        [first, second] => {
            let (d, h) = match first.split_once('.') {
                Some((d, h)) => (digits(d)?, digits(h)?),
                None => (0, digits(first)?),
            };
            days = d;
            hours = h;
            minutes = digits(second)?;
            seconds = 0;
            frac = 0;
        }
        [first, second, third] => {
            let (d, h) = match first.split_once('.') {
                Some((d, h)) => (digits(d)?, digits(h)?),
                None => (0, digits(first)?),
            };
            days = d;
            hours = h;
            minutes = digits(second)?;
            let (s, f) = parse_seconds(third)?;
            seconds = s;
            frac = f;
        }
        [first, second, third, fourth] => {
            days = digits(first)?;
            hours = digits(second)?;
            minutes = digits(third)?;
            let (s, f) = parse_seconds(fourth)?;
            seconds = s;
            frac = f;
        }
        _ => return Err(bad()),
    }
    if hours > 23 || minutes > 59 || seconds > 59 {
        return Err(overflow("TimeSpan"));
    }
    let total = ((days * 86_400 + hours * 3600 + minutes * 60 + seconds) as i128)
        * i128::from(TICKS_PER_SECOND)
        + i128::from(frac);
    let signed = if negative { -total } else { total };
    i64::try_from(signed)
        .map(PsTimeSpan::from_ticks)
        .map_err(|_| overflow("TimeSpan"))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
