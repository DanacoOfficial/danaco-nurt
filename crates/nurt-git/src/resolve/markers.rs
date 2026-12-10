// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::resolve::markers
// Responsibility:   Reading and replacing the conflict hunks of a file with conflict markers.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reading and replacing the conflict hunks of a file with conflict markers.
//!
//! A hunk starts with a line of at least seven `<` characters, holds the
//! lines of the current side, optionally a `|` line and the lines of the
//! common ancestor (the `diff3` style), a line of `=` characters with the
//! lines of the other side, and ends with a line of `>` characters. All marker
//! lines of one hunk have the length of its opening marker; a marker line of
//! another length is content.

use std::collections::BTreeMap;
use std::ops::Range;

/// Shortest length of a conflict marker.
const MIN_MARKER: usize = 7;

/// Side of a conflict hunk to keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The current side.
    Ours,
    /// The other side.
    Theirs,
    /// The current side followed by the other side.
    Both,
    /// The common ancestor.
    Base,
}

impl Side {
    /// The side named `name`: `ours`, `theirs`, `both` or `base`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "ours" => Some(Self::Ours),
            "theirs" => Some(Self::Theirs),
            "both" => Some(Self::Both),
            "base" => Some(Self::Base),
            _ => None,
        }
    }
}

/// Replacement of one conflict hunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// Keep a side.
    Side(Side),
    /// Replace the hunk by the given content.
    Content(Vec<u8>),
}

/// One conflict hunk of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Conflict {
    /// Number among the conflicts of the file, from 1.
    pub(super) number: u64,
    /// Line of the opening marker, from 1.
    pub(super) start: u64,
    /// Line of the closing marker, from 1.
    pub(super) end: u64,
    /// Lines of the current side.
    pub(super) ours: Vec<u8>,
    /// Lines of the other side.
    pub(super) theirs: Vec<u8>,
    /// Lines of the common ancestor, when the markers carry them.
    pub(super) base: Option<Vec<u8>>,
    raw: Range<usize>,
    eol: &'static [u8],
}

/// Failure to read or to replace the hunks of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MarkerError {
    /// An opening marker inside a hunk, at the line.
    Nested(u64),
    /// A hunk opened at the line is never closed.
    Unterminated(u64),
    /// A choice names a hunk the file does not have.
    UnknownHunk(u64),
    /// The base of the hunk was chosen but the markers carry no base.
    NoBase(u64),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Marker {
    Open,
    Base,
    Separator,
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Ours,
    Base,
    Theirs,
}

struct Open {
    start: u64,
    offset: usize,
    length: usize,
    phase: Phase,
    ours: Vec<u8>,
    base: Option<Vec<u8>>,
    theirs: Vec<u8>,
    eol: &'static [u8],
}

/// Returns the line without its line ending.
fn trim_eol(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    line.strip_suffix(b"\r").unwrap_or(line)
}

/// Returns the line ending of the line.
fn eol_of(line: &[u8]) -> &'static [u8] {
    if line.ends_with(b"\r\n") {
        b"\r\n"
    } else {
        b"\n"
    }
}

/// The marker a line is and the length of its run of marker characters.
fn marker(line: &[u8]) -> Option<(Marker, usize)> {
    let body = trim_eol(line);
    let first = *body.first()?;
    let kind = match first {
        b'<' => Marker::Open,
        b'|' => Marker::Base,
        b'=' => Marker::Separator,
        b'>' => Marker::Close,
        _ => return None,
    };
    let length = body.iter().take_while(|byte| **byte == first).count();
    if length < MIN_MARKER {
        return None;
    }
    let rest = body.get(length..).unwrap_or_default();
    let valid = if kind == Marker::Separator {
        rest.is_empty()
    } else {
        rest.is_empty() || rest.starts_with(b" ")
    };
    valid.then_some((kind, length))
}

/// The conflict hunks of `data`, in file order.
///
/// # Errors
///
/// [`MarkerError::Nested`] for an opening marker inside a hunk and
/// [`MarkerError::Unterminated`] for a hunk that is never closed.
pub(super) fn parse(data: &[u8]) -> Result<Vec<Conflict>, MarkerError> {
    let mut conflicts: Vec<Conflict> = Vec::new();
    let mut open: Option<Open> = None;
    let mut offset = 0usize;
    for (index, line) in data.split_inclusive(|byte| *byte == b'\n').enumerate() {
        let number = index as u64 + 1;
        let end = offset + line.len();
        let found = marker(line);
        match open.as_mut() {
            None => {
                if let Some((Marker::Open, length)) = found {
                    open = Some(Open {
                        start: number,
                        offset,
                        length,
                        phase: Phase::Ours,
                        ours: Vec::new(),
                        base: None,
                        theirs: Vec::new(),
                        eol: eol_of(line),
                    });
                }
            }
            Some(current) => match found {
                Some((Marker::Open, length)) if length == current.length => {
                    return Err(MarkerError::Nested(number));
                }
                Some((Marker::Base, length))
                    if length == current.length && current.phase == Phase::Ours =>
                {
                    current.phase = Phase::Base;
                    current.base = Some(Vec::new());
                }
                Some((Marker::Separator, length))
                    if length == current.length && current.phase != Phase::Theirs =>
                {
                    current.phase = Phase::Theirs;
                }
                Some((Marker::Close, length))
                    if length == current.length && current.phase == Phase::Theirs =>
                {
                    conflicts.push(Conflict {
                        number: conflicts.len() as u64 + 1,
                        start: current.start,
                        end: number,
                        ours: std::mem::take(&mut current.ours),
                        theirs: std::mem::take(&mut current.theirs),
                        base: current.base.take(),
                        raw: current.offset..end,
                        eol: current.eol,
                    });
                    open = None;
                }
                _ => match current.phase {
                    Phase::Ours => current.ours.extend_from_slice(line),
                    Phase::Base => {
                        if let Some(base) = current.base.as_mut() {
                            base.extend_from_slice(line);
                        }
                    }
                    Phase::Theirs => current.theirs.extend_from_slice(line),
                },
            },
        }
        offset = end;
    }
    match open {
        Some(current) => Err(MarkerError::Unterminated(current.start)),
        None => Ok(conflicts),
    }
}

/// Returns the bytes that replace the conflict for the choice.
fn replacement(conflict: &Conflict, choice: &Choice) -> Result<Vec<u8>, MarkerError> {
    Ok(match choice {
        Choice::Side(Side::Ours) => conflict.ours.clone(),
        Choice::Side(Side::Theirs) => conflict.theirs.clone(),
        Choice::Side(Side::Both) => {
            let mut both = conflict.ours.clone();
            both.extend_from_slice(&conflict.theirs);
            both
        }
        Choice::Side(Side::Base) => conflict
            .base
            .clone()
            .ok_or(MarkerError::NoBase(conflict.number))?,
        Choice::Content(content) => {
            let mut text = content.clone();
            if !text.is_empty() && !text.ends_with(b"\n") {
                text.extend_from_slice(conflict.eol);
            }
            text
        }
    })
}

/// `data` with the hunks named by `choices` replaced; the other hunks keep
/// their markers. `conflicts` are the hunks of `data`.
///
/// # Errors
///
/// [`MarkerError::UnknownHunk`] for a choice without a hunk and
/// [`MarkerError::NoBase`] for the base of a hunk that has none.
pub(super) fn apply(
    data: &[u8],
    conflicts: &[Conflict],
    choices: &BTreeMap<u64, Choice>,
) -> Result<Vec<u8>, MarkerError> {
    if let Some(unknown) = choices
        .keys()
        .find(|number| **number == 0 || **number > conflicts.len() as u64)
    {
        return Err(MarkerError::UnknownHunk(*unknown));
    }
    let mut out = Vec::with_capacity(data.len());
    let mut cursor = 0usize;
    for conflict in conflicts {
        out.extend_from_slice(data.get(cursor..conflict.raw.start).unwrap_or_default());
        match choices.get(&conflict.number) {
            Some(choice) => out.extend_from_slice(&replacement(conflict, choice)?),
            None => out.extend_from_slice(data.get(conflict.raw.clone()).unwrap_or_default()),
        }
        cursor = conflict.raw.end;
    }
    out.extend_from_slice(data.get(cursor..).unwrap_or_default());
    Ok(out)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
