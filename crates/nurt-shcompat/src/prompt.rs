// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::prompt
// Responsibility:   Expansion of the backslash escapes of prompt strings.
// Dependencies:     state
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Expansion of the backslash escapes of prompt strings.
//!
//! The interpreter has no time zone database: times are in UTC.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::state::{State, effective_uid};

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const SECONDS_PER_DAY: i64 = 86_400;

/// A date and time broken into fields.
struct Moment {
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    weekday: usize,
    day_of_year: u32,
    epoch: i64,
}

const WEEKDAY_NAMES: [&str; 7] = [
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

fn moment(seconds: i64) -> Moment {
    let days = seconds.div_euclid(SECONDS_PER_DAY);
    let rest = seconds.rem_euclid(SECONDS_PER_DAY);
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_march_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_march_year + 2) / 153;
    let day = u32::try_from(day_of_march_year - (153 * month_index + 2) / 5 + 1).unwrap_or(1);
    let month = u32::try_from(if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    })
    .unwrap_or(1);
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let weekday = usize::try_from((days + 4).rem_euclid(7)).unwrap_or(0);
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let cumulative = [0_u32, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let month_start = cumulative
        .get(usize::try_from(month - 1).unwrap_or(0))
        .copied()
        .unwrap_or(0);
    let leap_day = u32::from(leap && month > 2);
    Moment {
        year,
        month,
        day,
        hour: u32::try_from(rest / 3600).unwrap_or(0),
        minute: u32::try_from(rest % 3600 / 60).unwrap_or(0),
        second: u32::try_from(rest % 60).unwrap_or(0),
        weekday,
        day_of_year: month_start + leap_day + day,
        epoch: seconds,
    }
}

fn twelve_hour(hour: u32) -> u32 {
    match hour % 12 {
        0 => 12,
        other => other,
    }
}

fn strftime(format: &str, at: &Moment) -> String {
    let mut out = String::new();
    let mut chars = format.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let Some(spec) = chars.next() else {
            out.push('%');
            break;
        };
        let weekday = WEEKDAYS.get(at.weekday).copied().unwrap_or("???");
        let month = MONTHS
            .get(usize::try_from(at.month - 1).unwrap_or(0))
            .copied()
            .unwrap_or("???");
        match spec {
            'Y' => out.push_str(&at.year.to_string()),
            'y' => out.push_str(&format!("{:02}", at.year.rem_euclid(100))),
            'm' => out.push_str(&format!("{:02}", at.month)),
            'd' => out.push_str(&format!("{:02}", at.day)),
            'e' => out.push_str(&format!("{:2}", at.day)),
            'H' => out.push_str(&format!("{:02}", at.hour)),
            'I' => out.push_str(&format!("{:02}", twelve_hour(at.hour))),
            'M' => out.push_str(&format!("{:02}", at.minute)),
            'S' => out.push_str(&format!("{:02}", at.second)),
            'p' => out.push_str(if at.hour < 12 { "AM" } else { "PM" }),
            'a' => out.push_str(weekday),
            'b' | 'h' => out.push_str(month),
            'j' => out.push_str(&format!("{:03}", at.day_of_year)),
            'F' => out.push_str(&format!("{}-{:02}-{:02}", at.year, at.month, at.day)),
            'T' => out.push_str(&format!("{:02}:{:02}:{:02}", at.hour, at.minute, at.second)),
            'R' => out.push_str(&format!("{:02}:{:02}", at.hour, at.minute)),
            'A' => out.push_str(WEEKDAY_NAMES.get(at.weekday).copied().unwrap_or("???")),
            'B' => out.push_str(
                MONTH_NAMES
                    .get(usize::try_from(at.month - 1).unwrap_or(0))
                    .copied()
                    .unwrap_or("???"),
            ),
            'c' => out.push_str(&strftime("%a %b %e %H:%M:%S %Y", at)),
            'D' | 'x' => out.push_str(&strftime("%m/%d/%y", at)),
            'X' => out.push_str(&strftime("%H:%M:%S", at)),
            'r' => out.push_str(&strftime("%I:%M:%S %p", at)),
            'P' => out.push_str(if at.hour < 12 { "am" } else { "pm" }),
            'k' => out.push_str(&format!("{:2}", at.hour)),
            'l' => out.push_str(&format!("{:2}", twelve_hour(at.hour))),
            'C' => out.push_str(&format!("{:02}", at.year.div_euclid(100))),
            'u' => out.push_str(&(if at.weekday == 0 { 7 } else { at.weekday }).to_string()),
            'w' => out.push_str(&at.weekday.to_string()),
            's' => out.push_str(&at.epoch.to_string()),
            'U' => out.push_str(&format!(
                "{:02}",
                (at.day_of_year as usize + 6 - at.weekday) / 7
            )),
            'W' => out.push_str(&format!(
                "{:02}",
                (at.day_of_year as usize + 6 - (at.weekday + 6) % 7) / 7
            )),
            'Z' => out.push_str("UTC"),
            'z' => out.push_str("+0000"),
            'n' => out.push('\n'),
            't' => out.push('\t'),
            '%' => out.push('%'),
            other => {
                out.push('%');
                out.push(other);
            }
        }
    }
    out
}

/// Returns the number of seconds since the epoch.
pub(crate) fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(0))
}

/// Formats a time given in seconds since the epoch with `strftime`-style
/// conversions, in UTC.
pub(crate) fn format_seconds(format: &str, seconds: i64) -> String {
    strftime(format, &moment(seconds))
}

fn user_name(state: &State) -> String {
    state
        .vars
        .get_scalar("USER")
        .or_else(|| state.vars.get_scalar("LOGNAME"))
        .or_else(|| {
            let passwd = std::fs::read_to_string("/etc/passwd").ok()?;
            let uid = effective_uid().to_string();
            passwd.lines().find_map(|line| {
                let fields: Vec<&str> = line.split(':').collect();
                let (Some(&login), Some(&id)) = (fields.first(), fields.get(2)) else {
                    return None;
                };
                (id == uid).then(|| login.to_owned())
            })
        })
        .unwrap_or_else(|| "user".to_owned())
}

fn working_directory(state: &State, base_only: bool) -> String {
    let pwd = state.vars.get_scalar("PWD").unwrap_or_default();
    if base_only {
        return match pwd.rsplit('/').next() {
            Some("") | None => "/".to_owned(),
            Some(name) => name.to_owned(),
        };
    }
    let shown = match state.vars.get_scalar("HOME") {
        Some(home) if !home.is_empty() && pwd == home => "~".to_owned(),
        Some(home) if !home.is_empty() && pwd.starts_with(&format!("{home}/")) => {
            format!("~{}", &pwd[home.len()..])
        }
        _ => pwd,
    };
    let keep = state
        .vars
        .get_scalar("PROMPT_DIRTRIM")
        .and_then(|text| text.trim().parse::<usize>().ok())
        .unwrap_or(0);
    trim_directories(&shown, keep)
}

/// Keeps the last `keep` directories of a path and puts `...` in place of the
/// others, as `PROMPT_DIRTRIM` asks; a leading `~` stays.
fn trim_directories(path: &str, keep: usize) -> String {
    if keep == 0 {
        return path.to_owned();
    }
    let (prefix, rest) = match path.strip_prefix("~/") {
        Some(rest) => ("~/", rest),
        None => ("", path.trim_start_matches('/')),
    };
    let parts: Vec<&str> = rest.split('/').collect();
    if parts.len() <= keep {
        return path.to_owned();
    }
    let trimmed = format!(
        "{prefix}.../{}",
        parts
            .get(parts.len() - keep..)
            .unwrap_or_default()
            .join("/")
    );
    // Bash keeps the whole path when the trimmed one is not shorter.
    if trimmed.len() < path.len() {
        trimmed
    } else {
        path.to_owned()
    }
}

fn terminal_name() -> String {
    if !crate::runtime::sys::isatty(0) {
        return "tty".to_owned();
    }
    std::fs::read_link("/proc/self/fd/0")
        .ok()
        .and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "tty".to_owned())
}

/// Expands the backslash escapes of a prompt string such as `PS1`.
pub(crate) fn expand(state: &State, text: &str) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(0));
    let at = moment(now);
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        i += 1;
        if c != '\\' {
            out.push(c);
            continue;
        }
        let Some(&escape) = chars.get(i) else {
            out.push('\\');
            break;
        };
        i += 1;
        match escape {
            'a' => out.push('\u{7}'),
            'e' => out.push('\u{1b}'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            '\\' => out.push('\\'),
            '[' | ']' => {}
            'u' => out.push_str(&user_name(state)),
            'h' => out.push_str(
                state
                    .vars
                    .get_scalar("HOSTNAME")
                    .unwrap_or_default()
                    .split('.')
                    .next()
                    .unwrap_or_default(),
            ),
            'H' => out.push_str(&state.vars.get_scalar("HOSTNAME").unwrap_or_default()),
            'w' => out.push_str(&working_directory(state, false)),
            'W' => out.push_str(&working_directory(state, true)),
            '$' => out.push(if effective_uid() == 0 { '#' } else { '$' }),
            's' => out.push_str(state.arg0.rsplit('/').next().unwrap_or("sh")),
            'v' => out.push_str("5.3"),
            'V' => out.push_str("5.3.9"),
            'j' => out.push_str(&state.job_count.to_string()),
            'l' => out.push_str(&terminal_name()),
            '!' => out.push_str(&state.history_number.to_string()),
            '#' => out.push_str(&state.command_number.to_string()),
            't' => out.push_str(&strftime("%T", &at)),
            'T' => out.push_str(&format!(
                "{:02}:{:02}:{:02}",
                twelve_hour(at.hour),
                at.minute,
                at.second
            )),
            '@' => out.push_str(&strftime("%I:%M %p", &at)),
            'A' => out.push_str(&strftime("%R", &at)),
            'd' => out.push_str(&strftime("%a %b %d", &at)),
            'D' => {
                if chars.get(i) == Some(&'{')
                    && let Some(close) = chars
                        .get(i..)
                        .unwrap_or_default()
                        .iter()
                        .position(|&ch| ch == '}')
                {
                    let format: String = chars
                        .get(i + 1..i + close)
                        .unwrap_or_default()
                        .iter()
                        .collect();
                    out.push_str(&strftime(&format, &at));
                    i += close + 1;
                }
            }
            '0'..='7' => {
                let mut value = escape.to_digit(8).unwrap_or(0);
                let mut used = 0;
                while used < 2 {
                    match chars.get(i).and_then(|d| d.to_digit(8)) {
                        Some(digit) => {
                            value = value * 8 + digit;
                            i += 1;
                            used += 1;
                        }
                        None => break,
                    }
                }
                out.push(char::from_u32(value & 0xff).unwrap_or('\0'));
            }
            other => {
                out.push('\\');
                out.push(other);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{expand, moment, strftime};
    use crate::dialect::Dialect;
    use crate::state::State;

    #[test]
    fn converts_epoch_seconds_to_a_date() {
        let at = moment(0);
        assert_eq!((at.year, at.month, at.day, at.weekday), (1970, 1, 1, 4));
        let at = moment(1_000_000_000);
        assert_eq!(
            (at.year, at.month, at.day, at.hour, at.minute),
            (2001, 9, 9, 1, 46)
        );
        let at = moment(951_782_400);
        assert_eq!(
            (at.year, at.month, at.day, at.day_of_year),
            (2000, 2, 29, 60)
        );
    }

    #[test]
    fn formats_time_specifications() {
        let at = moment(1_000_000_000);
        assert_eq!(strftime("%Y-%m-%d %H:%M:%S", &at), "2001-09-09 01:46:40");
        assert_eq!(strftime("%a %b %e %p %j %%", &at), "Sun Sep  9 AM 252 %");
        assert_eq!(strftime("%F %T %Z", &at), "2001-09-09 01:46:40 UTC");
    }

    #[test]
    fn expands_prompt_escapes() {
        let mut state = State::new(Dialect::Bash, "bash");
        state
            .vars
            .set_scalar("PWD", "/home/user/work".to_owned())
            .unwrap();
        state
            .vars
            .set_scalar("HOME", "/home/user".to_owned())
            .unwrap();
        state
            .vars
            .set_scalar("HOSTNAME", "box.example.com".to_owned())
            .unwrap();
        state.job_count = 2;
        assert_eq!(
            expand(&state, "\\w \\W \\h \\H \\j \\\\ \\101 \\[x\\]"),
            "~/work work box box.example.com 2 \\ A x"
        );
        assert_eq!(expand(&state, "\\s \\v \\q"), "bash 5.3 \\q");
        assert_eq!(expand(&state, "\\D{%Y}").len(), 4);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
