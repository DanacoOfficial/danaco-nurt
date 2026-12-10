// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::clock
// Responsibility:   Calendar arithmetic, local time offset and .NET and strftime date formatting.
// Dependencies:     nurt_ps_runtime, jiff
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Calendar arithmetic on the ticks of [`PsDateTime`], the offset of the
//! local time zone, and the formatting of dates with .NET custom and
//! standard format strings and with `-UFormat` specifiers. The culture is
//! the invariant culture.

use nurt_ps_runtime::PsDateTime;
use nurt_ps_runtime::value::{DateTimeKind, TICKS_PER_SECOND};

/// Ticks in one day.
pub(crate) const TICKS_PER_DAY: i64 = 864_000_000_000;

const DAY_NAMES: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// The calendar fields of a date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Civil {
    /// Year, 1 to 9999.
    pub(crate) year: i64,
    /// Month, 1 to 12.
    pub(crate) month: u32,
    /// Day of the month, 1 to 31.
    pub(crate) day: u32,
    /// Hour, 0 to 23.
    pub(crate) hour: u32,
    /// Minute, 0 to 59.
    pub(crate) minute: u32,
    /// Second, 0 to 59.
    pub(crate) second: u32,
    /// Ticks of the fraction of the second, 0 to 9 999 999.
    pub(crate) fraction: i64,
    /// Day of the week, Sunday is 0.
    pub(crate) weekday: u32,
    /// Day of the year, from 1.
    pub(crate) yday: u32,
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
pub(crate) fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let shifted = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * shifted + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date of a count of days since 1970-01-01.
pub(crate) fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = num_traits::AsPrimitive::<u32>::as_(doy - (153 * mp + 2) / 5 + 1);
    let month = num_traits::AsPrimitive::<u32>::as_(if mp < 10 { mp + 3 } else { mp - 9 });
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day)
}

/// Whether `year` is a leap year.
pub(crate) fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Days in a month.
pub(crate) fn days_in_month(year: i64, month: u32) -> u32 {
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

/// The calendar fields of `ticks`.
pub(crate) fn civil_of(ticks: i64) -> Civil {
    let days_since_year_one = ticks.div_euclid(TICKS_PER_DAY);
    let in_day = ticks.rem_euclid(TICKS_PER_DAY);
    let unix_days = days_since_year_one - 719_162;
    let (year, month, day) = civil_from_days(unix_days);
    let seconds_in_day = in_day / TICKS_PER_SECOND;
    let fraction = in_day % TICKS_PER_SECOND;
    let weekday = num_traits::AsPrimitive::<u32>::as_((unix_days + 4).rem_euclid(7));
    let yday = num_traits::AsPrimitive::<u32>::as_(unix_days - days_from_civil(year, 1, 1) + 1);
    Civil {
        year,
        month,
        day,
        hour: num_traits::AsPrimitive::<u32>::as_(seconds_in_day / 3600),
        minute: num_traits::AsPrimitive::<u32>::as_((seconds_in_day % 3600) / 60),
        second: num_traits::AsPrimitive::<u32>::as_(seconds_in_day % 60),
        fraction,
        weekday,
        yday,
    }
}

/// The ticks of calendar fields; `fraction` is in ticks.
pub(crate) fn ticks_of(
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
    fraction: i64,
) -> i64 {
    let days = days_from_civil(year, month, day) + 719_162;
    days * TICKS_PER_DAY + (hour * 3600 + minute * 60 + second) * TICKS_PER_SECOND + fraction
}

/// The current time as a UTC date.
pub(crate) fn now_utc() -> PsDateTime {
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(elapsed) => PsDateTime::from_unix(
            num_traits::AsPrimitive::<i64>::as_(elapsed.as_secs()),
            elapsed.subsec_nanos(),
        ),
        Err(_) => PsDateTime::from_unix(0, 0),
    }
}

/// Offset of the local time zone from UTC at a UNIX time, in seconds; zero
/// when the zone cannot be determined.
pub(crate) fn local_offset_seconds(unix_seconds: i64) -> i64 {
    match jiff::Timestamp::from_second(unix_seconds) {
        Ok(timestamp) => i64::from(jiff::tz::TimeZone::system().to_offset(timestamp).seconds()),
        Err(_) => 0,
    }
}

/// A UTC date as local time.
pub(crate) fn utc_to_local(date: PsDateTime) -> PsDateTime {
    let (seconds, _) = date.to_unix();
    let offset = local_offset_seconds(seconds);
    PsDateTime::new(date.ticks + offset * TICKS_PER_SECOND, DateTimeKind::Local)
}

/// A local date as UTC.
pub(crate) fn local_to_utc(date: PsDateTime) -> PsDateTime {
    let (seconds, _) = date.to_unix();
    let offset = local_offset_seconds(seconds);
    let utc = date.ticks - offset * TICKS_PER_SECOND;
    let (check, _) = PsDateTime::new(utc, DateTimeKind::Utc).to_unix();
    let corrected = local_offset_seconds(check);
    PsDateTime::new(date.ticks - corrected * TICKS_PER_SECOND, DateTimeKind::Utc)
}

/// The same instant as a UTC date.
pub(crate) fn to_utc(date: PsDateTime) -> PsDateTime {
    match date.kind() {
        DateTimeKind::Utc => date,
        _ => local_to_utc(date),
    }
}

/// The same instant as a local date.
pub(crate) fn to_local(date: PsDateTime) -> PsDateTime {
    match date.kind() {
        DateTimeKind::Local => date,
        DateTimeKind::Utc => utc_to_local(date),
        DateTimeKind::Unspecified => PsDateTime::new(date.ticks, DateTimeKind::Local),
    }
}

/// Seconds since the UNIX epoch of the instant of `date`.
pub(crate) fn unix_seconds(date: PsDateTime) -> i64 {
    to_utc(date).to_unix().0
}

/// Parses `YYYY-MM-DDTHH:MM:SS[.fffffff][Z|±HH:MM]`; a date without a zone
/// is `Unspecified`, `Z` is `Utc`, an offset is converted to local time.
pub(crate) fn parse_iso(text: &str) -> Option<PsDateTime> {
    let bytes = text.as_bytes();
    if bytes.len() < 19 {
        return None;
    }
    let digits = |from: usize, to: usize| -> Option<i64> {
        let slice = text.get(from..to)?;
        if slice.bytes().all(|b| b.is_ascii_digit()) {
            slice.parse::<i64>().ok()
        } else {
            None
        }
    };
    let [
        _,
        _,
        _,
        _,
        b'-',
        _,
        _,
        b'-',
        _,
        _,
        b'T' | b' ',
        _,
        _,
        b':',
        _,
        _,
        b':',
        ..,
    ] = bytes
    else {
        return None;
    };
    let year = digits(0, 4)?;
    let month = digits(5, 7)?;
    let day = digits(8, 10)?;
    let hour = digits(11, 13)?;
    let minute = digits(14, 16)?;
    let second = digits(17, 19)?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    if day
        > i64::from(days_in_month(
            year,
            num_traits::AsPrimitive::<u32>::as_(month),
        ))
    {
        return None;
    }
    let mut position = 19;
    let mut fraction = 0i64;
    if bytes.get(position) == Some(&b'.') {
        let start = position + 1;
        let mut end = start;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        if end == start {
            return None;
        }
        let mut digits_text: String = text[start..end].chars().take(7).collect();
        while digits_text.len() < 7 {
            digits_text.push('0');
        }
        fraction = digits_text.parse::<i64>().ok()?;
        position = end;
    }
    let ticks = ticks_of(year, month, day, hour, minute, second, fraction);
    let rest = &text[position..];
    if rest.is_empty() {
        return Some(PsDateTime::new(ticks, DateTimeKind::Unspecified));
    }
    if rest == "Z" || rest == "z" {
        return Some(PsDateTime::new(ticks, DateTimeKind::Utc));
    }
    let sign = match rest.as_bytes().first() {
        Some(b'+') => 1i64,
        Some(b'-') => -1i64,
        _ => return None,
    };
    let zone = &rest[1..];
    let (hours, minutes) = if zone.len() == 5 && zone.as_bytes().get(2) == Some(&b':') {
        (
            zone[0..2].parse::<i64>().ok()?,
            zone[3..5].parse::<i64>().ok()?,
        )
    } else if zone.len() == 4 {
        (
            zone[0..2].parse::<i64>().ok()?,
            zone[2..4].parse::<i64>().ok()?,
        )
    } else if zone.len() == 2 {
        (zone.parse::<i64>().ok()?, 0)
    } else {
        return None;
    };
    let utc = ticks - sign * (hours * 3600 + minutes * 60) * TICKS_PER_SECOND;
    Some(utc_to_local(PsDateTime::new(utc, DateTimeKind::Utc)))
}

/// The round-trip text of a date (`o`): `2026-12-03T10:15:30.1234567Z`.
pub(crate) fn iso_text(date: PsDateTime) -> String {
    format_net(date, "o")
}

/// `+hh:mm` of an offset in seconds.
fn offset_text(seconds: i64, colon: bool) -> String {
    let sign = if seconds < 0 { '-' } else { '+' };
    let absolute = seconds.abs();
    let hours = absolute / 3600;
    let minutes = (absolute % 3600) / 60;
    if colon {
        format!("{sign}{hours:02}:{minutes:02}")
    } else {
        format!("{sign}{hours:02}{minutes:02}")
    }
}

/// Offset of the zone of a date in seconds: zero for UTC, the local offset
/// for local and unspecified dates.
pub(crate) fn zone_offset(date: PsDateTime) -> i64 {
    match date.kind() {
        DateTimeKind::Utc => 0,
        _ => {
            let (seconds, _) = date.to_unix();
            local_offset_seconds(seconds)
        }
    }
}

/// The full name of the day of the week at `index`, counted from Sunday.
fn day_name(index: usize) -> &'static str {
    DAY_NAMES.get(index).copied().unwrap_or_default()
}

/// The full name of the month at `index`, counted from January.
fn month_name(index: usize) -> &'static str {
    MONTH_NAMES.get(index).copied().unwrap_or_default()
}

/// The first three characters of a name of a day or a month.
fn abbreviated(name: &str) -> &str {
    name.get(..3).unwrap_or(name)
}

/// Returns the length of the run of the same character.
fn run_length(chars: &[char], index: usize) -> usize {
    let mut count = 1;
    let first = chars.get(index);
    while first.is_some() && chars.get(index + count) == first {
        count += 1;
    }
    count
}

/// Returns the pattern of the standard format character.
fn standard_pattern(format: char) -> Option<&'static str> {
    Some(match format {
        'd' => "MM/dd/yyyy",
        'D' => "dddd, dd MMMM yyyy",
        'f' => "dddd, dd MMMM yyyy HH:mm",
        'F' => "dddd, dd MMMM yyyy HH:mm:ss",
        'g' => "MM/dd/yyyy HH:mm",
        'G' => "MM/dd/yyyy HH:mm:ss",
        'm' | 'M' => "MMMM dd",
        'o' | 'O' => "yyyy-MM-dd'T'HH:mm:ss.fffffffK",
        'r' | 'R' => "ddd, dd MMM yyyy HH:mm:ss 'GMT'",
        's' => "yyyy-MM-dd'T'HH:mm:ss",
        't' => "HH:mm",
        'T' => "HH:mm:ss",
        'u' => "yyyy-MM-dd HH:mm:ss'Z'",
        'U' => "dddd, dd MMMM yyyy HH:mm:ss",
        'y' | 'Y' => "yyyy MMMM",
        _ => return None,
    })
}

/// Formats a date with a .NET standard or custom format string.
pub(crate) fn format_net(date: PsDateTime, format: &str) -> String {
    let chars: Vec<char> = format.chars().collect();
    let mut value = date;
    let pattern: String = match chars.as_slice() {
        [single] => match standard_pattern(*single) {
            Some(pattern) => {
                if *single == 'U' {
                    value = to_utc(date);
                }
                pattern.to_owned()
            }
            None => format!("%{single}"),
        },
        [] => "MM/dd/yyyy HH:mm:ss".to_owned(),
        _ => format.to_owned(),
    };
    custom_format(value, &pattern)
}

/// Formats the date with the custom pattern.
fn custom_format(date: PsDateTime, pattern: &str) -> String {
    let civil = civil_of(date.ticks);
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::new();
    let mut index = 0;
    while let Some(&character) = chars.get(index) {
        let count = run_length(&chars, index);
        match character {
            'y' => {
                let year = civil.year;
                match count {
                    1 => out.push_str(&format!("{}", year % 100)),
                    2 => out.push_str(&format!("{:02}", year % 100)),
                    other => out.push_str(&format!("{:0width$}", year, width = other.max(3))),
                }
                index += count;
            }
            'M' => {
                match count {
                    1 => out.push_str(&civil.month.to_string()),
                    2 => out.push_str(&format!("{:02}", civil.month)),
                    3 => out.push_str(abbreviated(month_name((civil.month - 1) as usize))),
                    _ => out.push_str(month_name((civil.month - 1) as usize)),
                }
                index += count;
            }
            'd' => {
                match count {
                    1 => out.push_str(&civil.day.to_string()),
                    2 => out.push_str(&format!("{:02}", civil.day)),
                    3 => out.push_str(abbreviated(day_name(civil.weekday as usize))),
                    _ => out.push_str(day_name(civil.weekday as usize)),
                }
                index += count;
            }
            'H' => {
                if count == 1 {
                    out.push_str(&civil.hour.to_string());
                } else {
                    out.push_str(&format!("{:02}", civil.hour));
                }
                index += count;
            }
            'h' => {
                let hour = if civil.hour.is_multiple_of(12) {
                    12
                } else {
                    civil.hour % 12
                };
                if count == 1 {
                    out.push_str(&hour.to_string());
                } else {
                    out.push_str(&format!("{hour:02}"));
                }
                index += count;
            }
            'm' => {
                if count == 1 {
                    out.push_str(&civil.minute.to_string());
                } else {
                    out.push_str(&format!("{:02}", civil.minute));
                }
                index += count;
            }
            's' => {
                if count == 1 {
                    out.push_str(&civil.second.to_string());
                } else {
                    out.push_str(&format!("{:02}", civil.second));
                }
                index += count;
            }
            'f' | 'F' => {
                let width = count.min(7);
                let digits = format!("{:07}", civil.fraction);
                let mut text = digits[..width].to_owned();
                if character == 'F' {
                    while text.ends_with('0') {
                        text.pop();
                    }
                }
                out.push_str(&text);
                index += count;
            }
            't' => {
                let text = if civil.hour < 12 { "AM" } else { "PM" };
                if count == 1 {
                    out.push_str(&text[..1]);
                } else {
                    out.push_str(text);
                }
                index += count;
            }
            'K' => {
                match date.kind() {
                    DateTimeKind::Utc => out.push('Z'),
                    DateTimeKind::Local => out.push_str(&offset_text(zone_offset(date), true)),
                    DateTimeKind::Unspecified => {}
                }
                index += count;
            }
            'z' => {
                let offset = zone_offset(date);
                let sign = if offset < 0 { '-' } else { '+' };
                let absolute = offset.abs();
                match count {
                    1 => out.push_str(&format!("{sign}{}", absolute / 3600)),
                    2 => out.push_str(&format!("{sign}{:02}", absolute / 3600)),
                    _ => out.push_str(&offset_text(offset, true)),
                }
                index += count;
            }
            'g' => {
                out.push_str("A.D.");
                index += count;
            }
            ':' => {
                out.push(':');
                index += 1;
            }
            '/' => {
                out.push('/');
                index += 1;
            }
            '\\' => {
                if let Some(next) = chars.get(index + 1) {
                    out.push(*next);
                }
                index += 2;
            }
            '\'' | '"' => {
                let quote = character;
                index += 1;
                while let Some(&quoted) = chars.get(index).filter(|c| **c != quote) {
                    out.push(quoted);
                    index += 1;
                }
                index += 1;
            }
            '%' => {
                if let Some(next) = chars.get(index + 1) {
                    out.push_str(&custom_format(date, &next.to_string()));
                }
                index += 2;
            }
            other => {
                out.push(other);
                index += 1;
            }
        }
    }
    out
}

/// Formats a date with `-UFormat` (strftime-like) specifiers.
pub(crate) fn format_ufmt(date: PsDateTime, format: &str) -> String {
    let civil = civil_of(date.ticks);
    let chars: Vec<char> = format.chars().collect();
    let mut out = String::new();
    let mut index = 0;
    while let Some(&character) = chars.get(index) {
        let Some(&specifier) = chars.get(index + 1).filter(|_| character == '%') else {
            out.push(character);
            index += 1;
            continue;
        };
        index += 2;
        let hour12 = if civil.hour.is_multiple_of(12) {
            12
        } else {
            civil.hour % 12
        };
        let text = match specifier {
            'A' => day_name(civil.weekday as usize).to_owned(),
            'a' => abbreviated(day_name(civil.weekday as usize)).to_owned(),
            'B' => month_name((civil.month - 1) as usize).to_owned(),
            'b' | 'h' => abbreviated(month_name((civil.month - 1) as usize)).to_owned(),
            'C' => format!("{:02}", civil.year / 100),
            'c' => format!(
                "{} {} {:>2} {:02}:{:02}:{:02} {}",
                abbreviated(day_name(civil.weekday as usize)),
                abbreviated(month_name((civil.month - 1) as usize)),
                civil.day,
                civil.hour,
                civil.minute,
                civil.second,
                civil.year
            ),
            'D' | 'x' => format!(
                "{:02}/{:02}/{:02}",
                civil.month,
                civil.day,
                civil.year % 100
            ),
            'd' => format!("{:02}", civil.day),
            'e' => format!("{:>2}", civil.day),
            'F' => format!("{:04}-{:02}-{:02}", civil.year, civil.month, civil.day),
            'H' => format!("{:02}", civil.hour),
            'I' => format!("{hour12:02}"),
            'j' => format!("{:03}", civil.yday),
            'k' => format!("{:>2}", civil.hour),
            'l' => format!("{hour12:>2}"),
            'M' => format!("{:02}", civil.minute),
            'm' => format!("{:02}", civil.month),
            'n' => "\n".to_owned(),
            'p' => (if civil.hour < 12 { "AM" } else { "PM" }).to_owned(),
            'R' => format!("{:02}:{:02}", civil.hour, civil.minute),
            'r' => format!(
                "{hour12:02}:{:02}:{:02} {}",
                civil.minute,
                civil.second,
                if civil.hour < 12 { "AM" } else { "PM" }
            ),
            'S' => format!("{:02}", civil.second),
            's' => unix_seconds(date).to_string(),
            'T' | 'X' => format!("{:02}:{:02}:{:02}", civil.hour, civil.minute, civil.second),
            't' => "\t".to_owned(),
            'u' => {
                if civil.weekday == 0 {
                    "7".to_owned()
                } else {
                    civil.weekday.to_string()
                }
            }
            'w' => civil.weekday.to_string(),
            'Y' => format!("{:04}", civil.year),
            'y' => format!("{:02}", civil.year % 100),
            'Z' => {
                let offset = zone_offset(date);
                let sign = if offset < 0 { '-' } else { '+' };
                format!("{sign}{:02}", offset.abs() / 3600)
            }
            'z' => offset_text(zone_offset(date), false),
            '%' => "%".to_owned(),
            other => format!("%{other}"),
        };
        out.push_str(&text);
    }
    out
}

#[cfg(test)]
mod tests {
    use nurt_ps_runtime::PsDateTime;
    use nurt_ps_runtime::value::{DateTimeKind, UNIX_EPOCH_TICKS};

    use super::{
        civil_from_days, civil_of, days_from_civil, format_net, format_ufmt, parse_iso, ticks_of,
    };

    /// Returns a sample date for the tests.
    fn sample() -> PsDateTime {
        PsDateTime::new(
            ticks_of(2026, 12, 3, 10, 15, 30, 0),
            DateTimeKind::Unspecified,
        )
    }

    /// Covers the case: epoch is day zero.
    #[test]
    fn epoch_is_day_zero() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(ticks_of(1970, 1, 1, 0, 0, 0, 0), UNIX_EPOCH_TICKS);
    }

    /// Covers the case: calendar fields of a date.
    #[test]
    fn calendar_fields_of_a_date() {
        let civil = civil_of(sample().ticks);
        assert_eq!((civil.year, civil.month, civil.day), (2026, 12, 3));
        assert_eq!((civil.hour, civil.minute, civil.second), (10, 15, 30));
        assert_eq!(civil.weekday, 4);
        assert_eq!(civil.yday, 337);
    }

    /// Covers the case: net custom formats.
    #[test]
    fn net_custom_formats() {
        assert_eq!(
            format_net(sample(), "yyyy-MM-dd HH:mm:ss"),
            "2026-12-03 10:15:30"
        );
        assert_eq!(
            format_net(sample(), "dddd, dd MMMM yyyy"),
            "Thursday, 03 December 2026"
        );
        assert_eq!(format_net(sample(), "h:mm tt"), "10:15 AM");
        assert_eq!(format_net(sample(), "yy/M/d"), "26/12/3");
        assert_eq!(format_net(sample(), "MMM ddd"), "Dec Thu");
        assert_eq!(format_net(sample(), "'at' HH"), "at 10");
    }

    /// Covers the case: net standard formats.
    #[test]
    fn net_standard_formats() {
        assert_eq!(format_net(sample(), "d"), "12/03/2026");
        assert_eq!(format_net(sample(), "s"), "2026-12-03T10:15:30");
        assert_eq!(format_net(sample(), "T"), "10:15:30");
        assert_eq!(format_net(sample(), "o"), "2026-12-03T10:15:30.0000000");
        let utc = PsDateTime::new(sample().ticks, DateTimeKind::Utc);
        assert_eq!(format_net(utc, "o"), "2026-12-03T10:15:30.0000000Z");
        assert_eq!(format_net(utc, "u"), "2026-12-03 10:15:30Z");
    }

    /// Covers the case: strftime formats.
    #[test]
    fn strftime_formats() {
        assert_eq!(
            format_ufmt(sample(), "%Y-%m-%d %H:%M:%S"),
            "2026-12-03 10:15:30"
        );
        assert_eq!(format_ufmt(sample(), "%A %B"), "Thursday December");
        assert_eq!(format_ufmt(sample(), "%a %b %e"), "Thu Dec  3");
        assert_eq!(format_ufmt(sample(), "%j"), "337");
        assert_eq!(format_ufmt(sample(), "%I:%M %p"), "10:15 AM");
        assert_eq!(format_ufmt(sample(), "100%%"), "100%");
    }

    /// Covers the case: iso dates.
    #[test]
    fn iso_dates() {
        let parsed = parse_iso("2026-12-03T10:15:30.5Z");
        assert_eq!(
            parsed,
            Some(PsDateTime::new(
                ticks_of(2026, 12, 3, 10, 15, 30, 5_000_000),
                DateTimeKind::Utc
            ))
        );
        assert_eq!(parse_iso("2026-13-03T00:00:00"), None);
        assert_eq!(parse_iso("2026-02-30T00:00:00"), None);
        assert_eq!(parse_iso("not a date"), None);
        assert_eq!(
            parse_iso("2026-12-03T10:15:30").map(|d| d.kind()),
            Some(DateTimeKind::Unspecified)
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
