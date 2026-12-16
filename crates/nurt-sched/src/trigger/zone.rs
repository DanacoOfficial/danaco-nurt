// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sched::trigger::zone
// Responsibility:   Time zones of schedules.
// Dependencies:     jiff, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.12, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Time zones of schedules.

use jiff::tz::{self, TimeZone};
use nurt_contracts::error::{Candidate, Error};

use crate::errors::invalid;

/// Value of `timezone` that stands for the time zone of the device.
pub const LOCAL: &str = "local";

const MAX_CANDIDATES: usize = 3;
const MAX_DISTANCE: usize = 3;

/// Resolves a time zone name; `local` is replaced by `host_zone`.
///
/// The returned name is the IANA name saved in the definition, so that a later
/// change of the zone of the device does not move the runs of a schedule. The
/// zone of a host whose variable `TZ` holds a rule of POSIX is that rule, and
/// the rule is saved as it stands.
pub(crate) fn resolve(name: &str, host_zone: &str) -> Result<(String, TimeZone), Error> {
    let wanted = if name.eq_ignore_ascii_case(LOCAL) {
        host_zone
    } else {
        name
    };
    if wanted.is_empty() {
        return Ok(("UTC".to_owned(), TimeZone::UTC));
    }
    let zone = get(wanted)?;
    Ok((zone.iana_name().unwrap_or(wanted).to_owned(), zone))
}

/// Time zone of a saved name: a name of the time zone database or a rule of
/// POSIX.
pub(crate) fn get(name: &str) -> Result<TimeZone, Error> {
    TimeZone::get(name)
        .or_else(|_| TimeZone::posix(name))
        .map_err(|_| unknown(name))
}

/// Builds the error for an unknown time zone with suggestions.
fn unknown(name: &str) -> Error {
    let mut error = invalid(format!(
        "unknown time zone `{name}`; give an IANA name such as `Europe/Warsaw` or `UTC`"
    ))
    .with_found(name);
    for (rank, candidate) in (1u32..).zip(candidates(name)) {
        error = error.with_candidate(Candidate {
            rank,
            reference: None,
            program: format!("timezone: \"{candidate}\""),
            why: Some("similar time zone name".to_owned()),
        });
    }
    error
}

/// Returns the names of the zones that resemble the name.
fn candidates(name: &str) -> Vec<String> {
    let wanted = name.to_ascii_lowercase();
    let mut scored: Vec<(usize, String)> = tz::db()
        .available()
        .filter_map(|known| {
            let known = known.as_str().to_owned();
            let lower = known.to_ascii_lowercase();
            let city = lower.rsplit('/').next().unwrap_or(&lower).to_owned();
            let distance = edit_distance(&wanted, &lower).min(edit_distance(&wanted, &city));
            (distance <= MAX_DISTANCE || lower.contains(&wanted)).then_some((distance, known))
        })
        .collect();
    scored.sort();
    scored
        .into_iter()
        .take(MAX_CANDIDATES)
        .map(|(_, known)| known)
        .collect()
}

/// Returns the edit distance between the two texts.
fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, left) in a.chars().enumerate() {
        let mut current = vec![i + 1];
        for (j, right) in b.iter().enumerate() {
            let diagonal = previous.get(j).copied().unwrap_or(0);
            let above = previous.get(j + 1).copied().unwrap_or(0);
            let before = current.last().copied().unwrap_or(0);
            let substitution = diagonal + usize::from(left != *right);
            current.push(substitution.min(above + 1).min(before + 1));
        }
        previous = current;
    }
    previous.last().copied().unwrap_or(0)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
