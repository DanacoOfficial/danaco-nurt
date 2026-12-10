// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::reftable::reflog
// Responsibility:   Reflog files of the files storage as log records of a reftable and back.
// Dependencies:     hex, crate::reftable::model
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reflog files and log records.
//!
//! A line of a reflog file of the files storage is
//! `<old> <new> <name> <<email>> <seconds> <zone><TAB><message>`; the
//! reftable keeps the same fields in a log record. The conversion lets the
//! repository library, which writes reflog files, serve a repository whose
//! logs are in tables.

use super::model::{LogEntry, ObjectId};

/// The object name of 40 hexadecimal digits in `text`.
pub(crate) fn parse_id(text: &str) -> Option<ObjectId> {
    hex::decode(text.trim()).ok()?.try_into().ok()
}

/// The time zone of a reflog line (`+0200`) as minutes east of UTC.
fn zone_minutes(zone: &str) -> Option<i16> {
    let (sign, digits) = match zone.split_at_checked(1)? {
        ("-", digits) => (-1_i16, digits),
        ("+", digits) => (1_i16, digits),
        _ => return None,
    };
    let hours: i16 = digits.get(..2)?.parse().ok()?;
    let minutes: i16 = digits.get(2..4)?.parse().ok()?;
    Some(sign * (hours * 60 + minutes))
}

/// The entry of one line of a reflog file; `None` for a line that does not
/// have the form.
pub(crate) fn parse_line(line: &str) -> Option<LogEntry> {
    let (head, message) = line.split_once('\t').unwrap_or((line, ""));
    let old = parse_id(head.get(..40)?)?;
    let new = parse_id(head.get(41..81)?)?;
    let who = head.get(82..)?;
    let open = who.find('<')?;
    let close = who.find('>')?;
    let mut tail = who.get(close + 1..)?.split_whitespace();
    let time: u64 = tail.next()?.parse().ok()?;
    let tz_offset = zone_minutes(tail.next()?)?;
    Some(LogEntry {
        old,
        new,
        name: who.get(..open)?.trim_end().to_owned(),
        email: who.get(open + 1..close)?.to_owned(),
        time,
        tz_offset,
        message: message.trim_end_matches('\n').to_owned(),
    })
}

/// The line of a reflog file of an entry, with its line end; the tests check
/// with it that a parsed line is written back unchanged.
#[cfg(test)]
pub(crate) fn format_line(entry: &LogEntry) -> String {
    let sign = if entry.tz_offset < 0 { '-' } else { '+' };
    let zone = entry.tz_offset.unsigned_abs();
    format!(
        "{} {} {} <{}> {} {sign}{:02}{:02}\t{}\n",
        hex::encode(entry.old),
        hex::encode(entry.new),
        entry.name,
        entry.email,
        entry.time,
        zone / 60,
        zone % 60,
        entry.message
    )
}

#[cfg(test)]
#[allow(clippy::expect_used, reason = "a failed step must fail the test")]
mod tests {
    use super::{format_line, parse_line};

    /// A line of a reflog file is read and written back unchanged, with a
    /// message, with a time zone west of UTC and without a message.
    #[test]
    fn a_reflog_line_round_trips() {
        let id = "0123456789abcdef0123456789abcdef01234567";
        for line in [
            format!("{id} {id} Danaco <support@danaco-group.pl> 1765000000 +0200\tcommit: one\n"),
            format!("{id} {id} A B <a@b.c> 1765000000 -0530\tmerge x: y\n"),
            format!("{id} {id} A <a@b.c> 1 +0000\t\n"),
        ] {
            let entry = parse_line(line.trim_end_matches('\n')).expect("a line");
            assert_eq!(format_line(&entry), line);
        }
        assert!(parse_line("not a reflog line").is_none());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
