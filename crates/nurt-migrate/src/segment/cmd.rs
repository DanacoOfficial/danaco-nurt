// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-migrate::segment::cmd
// Responsibility:   Statements of a batch file read with the batch-file parser of nurt-cmd.
// Dependencies:     nurt_cmd
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Statements of a batch file read with the batch-file parser of `nurt-cmd`.
//!
//! The reader of `nurt-cmd` joins the physical lines of a batch file into
//! logical lines (continuation with `^`, blocks in parentheses) and its parser
//! reads one logical line into a tree. This module takes the same two steps and
//! keeps the byte range of every logical line, so that the statement text that
//! the translator receives is the text of the file. No second parser of batch
//! files exists. Comments (`rem`, `::`) become program comments; labels, `goto`,
//! `exit`, `if`, `for` and blocks are recognized by structure and never
//! translated; every other line is one statement.

use std::ops::Range;

use nurt_cmd::parse::ast::{Command, CommandKind, Line};
use nurt_cmd::parse::{ParseOptions, parse_line};
use nurt_cmd::reader::{LogicalLine, read_text};

use super::{Part, Position, Segment, SegmentKind, Statement};
use crate::cmd::directory_target;
use crate::report::Reason;

/// Names of the commands that jump inside the script or end it, in lower case.
const CONTROL_COMMANDS: &[&str] = &["goto", "exit"];

/// Divides the text of a batch file into segments, one per logical line that
/// is not blank, in source order.
pub(super) fn segment(source: &str) -> Vec<Segment> {
    let starts = line_starts(source);
    read_text(source)
        .lines()
        .iter()
        .filter_map(|line| logical_line(source, &starts, line))
        .collect()
}

/// Byte offsets of the starts of the physical lines of the text.
fn line_starts(source: &str) -> Vec<usize> {
    let mut starts = vec![0];
    starts.extend(
        source
            .match_indices('\n')
            .map(|(offset, _)| offset.saturating_add(1)),
    );
    starts
}

/// Builds the segment of one logical line, or `None` for a blank line.
fn logical_line(source: &str, starts: &[usize], line: &LogicalLine) -> Option<Segment> {
    let range = text_range(source, starts, line)?;
    let start = Position {
        line: to_u32(line.first_line),
        column: column_of(source, starts, line, range.start),
    };
    let part = Part {
        start,
        range: range.clone(),
        variable: None,
        directory: None,
        here_document: false,
    };
    Some(Segment {
        start,
        end_line: to_u32(line.last_line),
        range,
        kind: kind_of(line.text.trim_start(), start, part)?,
    })
}

/// Byte range of the text of a logical line in the source, from its first
/// character that is not a blank to the end of its last physical line.
fn text_range(source: &str, starts: &[usize], line: &LogicalLine) -> Option<Range<usize>> {
    let first = starts.get(line.first_line.checked_sub(1)?).copied()?;
    let end = match starts.get(line.last_line) {
        Some(next) => next.saturating_sub(1),
        None => source.len(),
    };
    let text = source.get(first..end)?;
    let skipped = text.len().saturating_sub(text.trim_start().len());
    Some(first.saturating_add(skipped)..end)
}

/// Column of a byte offset in its physical line; the column counts Unicode
/// scalar values and starts at 1.
fn column_of(source: &str, starts: &[usize], line: &LogicalLine, offset: usize) -> u32 {
    let first = line
        .first_line
        .checked_sub(1)
        .and_then(|index| starts.get(index))
        .copied()
        .unwrap_or(0);
    let prefix = source.get(first..offset).unwrap_or_default();
    to_u32(prefix.chars().count().saturating_add(1))
}

/// Classifies the text of a logical line; `None` for a blank line.
fn kind_of(text: &str, start: Position, part: Part) -> Option<SegmentKind> {
    match parse_line(text, &ParseOptions::default()) {
        Ok(Line::Blank) => None,
        Ok(Line::Label(_)) => Some(SegmentKind::Construct(Reason::Control)),
        Ok(Line::Comment(body)) => Some(SegmentKind::Comment(vec![comment_line(&body)])),
        Ok(Line::Command(command)) => Some(command_kind(&command, part)),
        Err(_) => Some(SegmentKind::Invalid(start)),
    }
}

/// Classifies a command: a comment, a construct without an equivalent, or a
/// statement of one part.
fn command_kind(command: &Command, part: Part) -> SegmentKind {
    match &command.kind {
        CommandKind::Rem(body) => SegmentKind::Comment(vec![comment_line(body)]),
        CommandKind::If(_) => SegmentKind::Construct(Reason::Condition),
        CommandKind::For(_) => SegmentKind::Construct(Reason::Loop),
        CommandKind::Block(_) => SegmentKind::Construct(Reason::Block),
        CommandKind::Simple(simple)
            if CONTROL_COMMANDS.contains(&simple.name.to_ascii_lowercase().as_str()) =>
        {
            SegmentKind::Construct(Reason::Control)
        }
        CommandKind::Simple(simple) => SegmentKind::Statement(Statement {
            parts: vec![Part {
                directory: directory_target(simple),
                ..part
            }],
            joins: Vec::new(),
        }),
        _ => SegmentKind::Statement(Statement {
            parts: vec![part],
            joins: Vec::new(),
        }),
    }
}

/// Comment line of a program for the text of a batch comment.
fn comment_line(body: &str) -> String {
    let text = body.trim();
    if text.is_empty() {
        "#".to_owned()
    } else {
        format!("# {text}")
    }
}

/// Converts a count of lines or characters to the `u32` of a position.
fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[cfg(test)]
#[path = "../tests/segment_cmd.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
