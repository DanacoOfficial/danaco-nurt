// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::diff::rename
// Responsibility:   Rename and copy detection.
// Dependencies:     bstr, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Rename and copy detection.
//!
//! Deleted files are paired with added files. Identical content pairs first,
//! preferring the same file name. The remaining pairs are scored by the
//! share of content they have in common: content is cut into chunks that end
//! at a line feed or after [`CHUNK_MAX`] bytes (a carriage return before a
//! line feed is not counted in text), and the score is the number of bytes
//! of common chunks divided by the size of the larger file. Pairs at or
//! above the threshold are taken from the highest score down, each file at
//! most once. Empty files are never paired. With copy detection, modified
//! files are also sources and may be copied more than once.

use std::borrow::Cow;
use std::collections::HashMap;

use bstr::{BStr, BString, ByteSlice};
use nurt_contracts::error::Error;

use super::canonical::FilePair;
use super::source::{Entry, MODE_GITLINK, looks_binary};

/// Longest chunk compared by the similarity score, in bytes.
pub const CHUNK_MAX: usize = 64;

/// Similarity required by default, in percent.
pub const DEFAULT_THRESHOLD: u32 = 50;

/// Largest number of sources and destinations compared by content; above
/// it only identical content pairs.
pub const DEFAULT_LIMIT: usize = 1000;

/// Full score.
const FULL: u64 = 100;

/// Settings of the detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenameOptions {
    /// Detect copies as well as renames.
    pub copies: bool,
    /// Similarity required, in percent.
    pub threshold: u32,
    /// Largest number of sources and of destinations scored by content.
    pub limit: usize,
}

impl Default for RenameOptions {
    /// Returns the default rename options.
    fn default() -> Self {
        Self {
            copies: false,
            threshold: DEFAULT_THRESHOLD,
            limit: DEFAULT_LIMIT,
        }
    }
}

impl RenameOptions {
    /// Detection settings from a `diff.renames` or `status.renames` value;
    /// `None` when detection is off.
    #[must_use]
    pub fn from_config(value: Option<&str>) -> Option<Self> {
        let value = value.map(str::to_ascii_lowercase);
        match value.as_deref() {
            None | Some("true" | "yes" | "on" | "1" | "") => Some(Self::default()),
            Some("copy" | "copies") => Some(Self {
                copies: true,
                ..Self::default()
            }),
            _ => None,
        }
    }
}

/// Content loader of one side of a pair.
pub type Loader<'a> = dyn FnMut(&BStr, &Entry) -> Result<Vec<u8>, Error> + 'a;

struct Candidate {
    pair: usize,
    path: BString,
    entry: Entry,
    content: Vec<u8>,
}

/// Replaces deletion and addition pairs by renames and copies; the result
/// is sorted by path.
///
/// # Errors
///
/// Fails when the content of a candidate cannot be loaded.
pub fn detect_renames(
    pairs: Vec<FilePair>,
    options: &RenameOptions,
    load: &mut Loader<'_>,
) -> Result<Vec<FilePair>, Error> {
    let mut sources = Vec::new();
    let mut destinations = Vec::new();
    for (index, pair) in pairs.iter().enumerate() {
        match (&pair.old, &pair.new) {
            (Some(old), None) if eligible(old) => sources.push((index, true, *old)),
            (Some(old), Some(_)) if options.copies && eligible(old) => {
                sources.push((index, false, *old))
            }
            (None, Some(new)) if eligible(new) => destinations.push((index, *new)),
            _ => {}
        }
    }
    if sources.is_empty() || destinations.is_empty() {
        return Ok(pairs);
    }
    let sources = load_all(&pairs, &sources, true, load)?;
    let destinations = load_all(
        &pairs,
        &destinations
            .iter()
            .map(|(index, entry)| (*index, true, *entry))
            .collect::<Vec<_>>(),
        false,
        load,
    )?;
    let matches = pair_up(&sources, &destinations, options);
    Ok(apply_matches(pairs, &sources, &destinations, &matches))
}

/// Returns whether the entry can take part in rename detection.
fn eligible(entry: &Entry) -> bool {
    entry.mode != MODE_GITLINK
}

/// Loads the contents of the listed entries of one side.
fn load_all(
    pairs: &[FilePair],
    list: &[(usize, bool, Entry)],
    old_side: bool,
    load: &mut Loader<'_>,
) -> Result<Vec<(Candidate, bool)>, Error> {
    let mut out = Vec::with_capacity(list.len());
    for (index, deleted, entry) in list {
        let Some(pair) = pairs.get(*index) else {
            continue;
        };
        let path = if old_side {
            pair.old_path.clone().unwrap_or_else(|| pair.path.clone())
        } else {
            pair.path.clone()
        };
        let content = load(path.as_bstr(), entry)?;
        if content.is_empty() {
            continue;
        }
        out.push((
            Candidate {
                pair: *index,
                path,
                entry: *entry,
                content,
            },
            *deleted,
        ));
    }
    Ok(out)
}

/// A match: source index, destination index, score.
type Match = (usize, usize, u32);

/// Whether the candidate at `index` is taken; a candidate that does not exist
/// counts as taken.
fn is_taken(taken: &[bool], index: usize) -> bool {
    taken.get(index).copied().unwrap_or(true)
}

/// Sets the mark of the candidate at `index`.
fn mark_taken(taken: &mut [bool], index: usize, value: bool) {
    if let Some(slot) = taken.get_mut(index) {
        *slot = value;
    }
}

/// Pairs the sources with the destinations according to their similarity.
fn pair_up(
    sources: &[(Candidate, bool)],
    destinations: &[(Candidate, bool)],
    options: &RenameOptions,
) -> Vec<Match> {
    let mut matches = Vec::new();
    let mut source_taken = vec![false; sources.len()];
    let mut destination_taken = vec![false; destinations.len()];
    for (destination_index, (destination, _)) in destinations.iter().enumerate() {
        let identical: Vec<usize> = sources
            .iter()
            .enumerate()
            .filter(|(index, (source, deleted))| {
                (!*deleted || !is_taken(&source_taken, *index))
                    && source.content == destination.content
            })
            .map(|(index, _)| index)
            .collect();
        let preferred = identical
            .iter()
            .copied()
            .find(|&index| {
                sources
                    .get(index)
                    .is_some_and(|source| base_name(&source.0.path) == base_name(&destination.path))
            })
            .or_else(|| identical.first().copied());
        if let Some(source_index) = preferred {
            let deleted = sources.get(source_index).is_some_and(|source| source.1);
            mark_taken(&mut source_taken, source_index, deleted);
            mark_taken(&mut destination_taken, destination_index, true);
            matches.push((source_index, destination_index, 100));
        }
    }
    let open_sources = source_taken.iter().filter(|taken| !**taken).count();
    let open_destinations = destination_taken.iter().filter(|taken| !**taken).count();
    if open_sources > options.limit || open_destinations > options.limit {
        return matches;
    }
    let source_chunks: Vec<Chunks<'_>> = sources
        .iter()
        .map(|(source, _)| chunk_keys(&source.content))
        .collect();
    let mut scored = Vec::new();
    for (destination_index, (destination, _)) in destinations.iter().enumerate() {
        if is_taken(&destination_taken, destination_index) {
            continue;
        }
        let destination_chunks = chunk_keys(&destination.content);
        for (source_index, (source, _)) in sources.iter().enumerate() {
            let Some(source_chunk) = source_chunks.get(source_index) else {
                continue;
            };
            if is_taken(&source_taken, source_index)
                || !compatible(&source.entry, &destination.entry)
            {
                continue;
            }
            let score = similarity(
                &source.content,
                &destination.content,
                source_chunk,
                &destination_chunks,
            );
            if score >= options.threshold {
                scored.push((source_index, destination_index, score));
            }
        }
    }
    scored.sort_by(|a, b| b.2.cmp(&a.2).then(a.1.cmp(&b.1)).then(a.0.cmp(&b.0)));
    for (source_index, destination_index, score) in scored {
        if is_taken(&destination_taken, destination_index) || is_taken(&source_taken, source_index)
        {
            continue;
        }
        mark_taken(&mut destination_taken, destination_index, true);
        let deleted = sources.get(source_index).is_some_and(|source| source.1);
        mark_taken(&mut source_taken, source_index, deleted);
        matches.push((source_index, destination_index, score));
    }
    matches
}

/// Returns whether the source and the destination are of the same kind.
fn compatible(source: &Entry, destination: &Entry) -> bool {
    source.is_link() == destination.is_link()
}

/// Returns the last component of the path.
fn base_name(path: &BString) -> &[u8] {
    path.rsplit_str("/").next().unwrap_or(path.as_slice())
}

/// Chunks of a content with the number of bytes each chunk accounts for.
type Chunks<'a> = HashMap<Cow<'a, [u8]>, u64>;

/// The chunks of a text keep the line feed and drop the carriage return that
/// precedes it, so that a file has the same chunks with either line ending.
fn chunk_keys(data: &[u8]) -> Chunks<'_> {
    let text = !looks_binary(data);
    let mut counts: Chunks<'_> = HashMap::new();
    let mut start = 0;
    while let Some(rest) = data.get(start..).filter(|rest| !rest.is_empty()) {
        let end = rest
            .iter()
            .take(CHUNK_MAX)
            .position(|&byte| byte == b'\n')
            .map_or(rest.len().min(CHUNK_MAX), |index| index + 1);
        let chunk = rest.get(..end).unwrap_or_default();
        let mut weight = chunk.len() as u64;
        let key = if text && chunk.ends_with(b"\r\n") {
            weight -= 1;
            let mut joined = chunk.get(..chunk.len() - 2).unwrap_or_default().to_vec();
            joined.push(b'\n');
            Cow::Owned(joined)
        } else {
            Cow::Borrowed(chunk)
        };
        *counts.entry(key).or_default() += weight;
        start += end;
    }
    counts
}

/// Similarity of two contents in percent.
fn similarity(
    source: &[u8],
    destination: &[u8],
    source_chunks: &Chunks<'_>,
    destination_chunks: &Chunks<'_>,
) -> u32 {
    let largest = source.len().max(destination.len()) as u64;
    if largest == 0 {
        return 0;
    }
    let common: u64 = source_chunks
        .iter()
        .map(|(chunk, weight)| {
            destination_chunks
                .get(chunk)
                .map_or(0, |other| (*weight).min(*other))
        })
        .sum();
    u32::try_from(common * FULL / largest).unwrap_or(0)
}

/// Applies the matched pairs to the file pairs.
fn apply_matches(
    pairs: Vec<FilePair>,
    sources: &[(Candidate, bool)],
    destinations: &[(Candidate, bool)],
    matches: &[Match],
) -> Vec<FilePair> {
    let mut remove = vec![false; pairs.len()];
    let mut joined = Vec::new();
    for &(source_index, destination_index, score) in matches {
        let (Some((source, deleted)), Some((destination, _))) = (
            sources.get(source_index),
            destinations.get(destination_index),
        ) else {
            continue;
        };
        let renamed = *deleted
            && !joined
                .iter()
                .any(|(pair, _): &(usize, FilePair)| *pair == source.pair);
        if renamed {
            mark_taken(&mut remove, source.pair, true);
        }
        mark_taken(&mut remove, destination.pair, true);
        joined.push((
            source.pair,
            FilePair {
                path: destination.path.clone(),
                old_path: Some(source.path.clone()),
                old: Some(source.entry),
                new: Some(destination.entry),
                similarity: Some(score),
                copied: !renamed,
            },
        ));
    }
    let mut out: Vec<FilePair> = pairs
        .into_iter()
        .enumerate()
        .filter(|(index, _)| !remove.get(*index).copied().unwrap_or(false))
        .map(|(_, pair)| pair)
        .chain(joined.into_iter().map(|(_, pair)| pair))
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

#[cfg(test)]
#[path = "tests/rename.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
