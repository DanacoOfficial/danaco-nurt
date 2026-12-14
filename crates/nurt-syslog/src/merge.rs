// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-syslog::merge
// Responsibility:   Merging of ordered event streams.
// Dependencies:     nurt_contracts, proptest
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Merging of ordered event streams.
//!
//! [`Merge`] combines several streams, each ordered newest first, into one
//! stream ordered newest first. A heap holds the head item of every open
//! stream. Sources with a known upper time bound are opened only when the
//! newest open head is not newer than that bound, so a query that stops
//! early never opens old files. At most `max_open` sources are open at the
//! same time; once that many are open, further sources wait until an open
//! one is exhausted, which can only reorder items whose sources overlap in
//! time.
//!
//! The order of [`MergeItem::newer`] need not be transitive (journal entries
//! are compared by sequence number, monotonic time or wall-clock time,
//! depending on what two entries share). The heap only ever compares the
//! heads of streams, so the result is deterministic, although not always
//! perfectly sorted when clocks jump.

use std::cmp::Ordering;
use std::fmt;

use nurt_contracts::error::Error;
use nurt_contracts::value::Instant;

use crate::cursor::Cursor;
use crate::event::LogEvent;

/// Item of a stream that [`Merge`] can order.
pub trait MergeItem {
    /// Key that identifies copies of the same item.
    type Key: PartialEq;

    /// `Greater` when `self` is newer than `other` and comes first.
    fn newer(&self, other: &Self) -> Ordering;

    /// Time of the item, compared with the upper bounds of unopened sources.
    fn time(&self) -> Instant;

    /// Key of the item; adjacent items with equal keys are returned once.
    fn key(&self) -> Option<Self::Key>;
}

impl MergeItem for LogEvent {
    type Key = Cursor;

    /// Compares the time of the heads.
    fn newer(&self, other: &Self) -> Ordering {
        self.time
            .cmp(&other.time)
            .then_with(|| self.cursor.cmp(&other.cursor))
    }

    /// Returns the time of the item.
    fn time(&self) -> Instant {
        self.time
    }

    /// Returns the cursor of the item.
    fn key(&self) -> Option<Cursor> {
        Some(self.cursor.clone())
    }
}

type ItemIter<'a, T> = Box<dyn Iterator<Item = Result<T, Error>> + Send + 'a>;
type Opener<'a, T> = Box<dyn FnOnce() -> ItemIter<'a, T> + Send + 'a>;

/// Stream that [`Merge`] opens when it is needed.
pub struct Source<'a, T> {
    bound: Option<Instant>,
    open: Opener<'a, T>,
}

impl<'a, T> Source<'a, T> {
    /// Source opened before the first item is returned.
    pub fn eager<I>(items: I) -> Self
    where
        I: Iterator<Item = Result<T, Error>> + Send + 'a,
    {
        Self {
            bound: None,
            open: Box::new(move || Box::new(items)),
        }
    }

    /// Source whose items are not newer than `bound`; `open` runs when the
    /// merged stream reaches that time.
    pub fn lazy<F, I>(bound: Instant, open: F) -> Self
    where
        F: FnOnce() -> I + Send + 'a,
        I: Iterator<Item = Result<T, Error>> + Send + 'a,
    {
        Self {
            bound: Some(bound),
            open: Box::new(move || Box::new(open())),
        }
    }
}

impl<T> fmt::Debug for Source<'_, T> {
    /// Writes the debug form of the source.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Source")
            .field("bound", &self.bound)
            .finish_non_exhaustive()
    }
}

struct Head<'a, T> {
    item: T,
    order: usize,
    rest: ItemIter<'a, T>,
}

/// Stream of the items of several sources, newest first.
///
/// ```
/// use nurt_contracts::value::Instant;
/// use nurt_syslog::cursor::Cursor;
/// use nurt_syslog::event::{LogEvent, StoreKind};
/// use nurt_syslog::merge::{Merge, Source};
///
/// let event = |channel: &str, nanos: i64| {
///     let cursor = Cursor::EventLog { channel: channel.to_owned(), record_id: 0 };
///     Ok(LogEvent::new(Instant::from_unix_nanos(nanos), "app", 6, "m", StoreKind::EventLog, cursor))
/// };
/// let system = vec![event("System", 30), event("System", 10)];
/// let application = vec![event("Application", 20)];
/// let merged = Merge::new(vec![Source::eager(system.into_iter()), Source::eager(application.into_iter())], 8);
/// let times: Vec<_> = merged.map(|event| event.unwrap().time.as_unix_nanos()).collect();
/// assert_eq!(times, [30, 20, 10]);
/// ```
pub struct Merge<'a, T: MergeItem> {
    pending: Vec<(usize, Source<'a, T>)>,
    heads: Vec<Head<'a, T>>,
    max_open: usize,
    last_key: Option<T::Key>,
    deferred: Option<Error>,
}

impl<'a, T: MergeItem> Merge<'a, T> {
    /// Merges `sources`, keeping at most `max_open` of them open at a time.
    ///
    /// Eager sources open first; lazy sources open in the order of their
    /// bounds, newest first.
    #[must_use]
    pub fn new(sources: Vec<Source<'a, T>>, max_open: usize) -> Self {
        let mut pending: Vec<(usize, Source<'a, T>)> = sources.into_iter().enumerate().collect();
        pending.sort_by(|(left_index, left), (right_index, right)| {
            let left_bound = left.bound.map_or(i64::MAX, Instant::as_unix_nanos);
            let right_bound = right.bound.map_or(i64::MAX, Instant::as_unix_nanos);
            left_bound
                .cmp(&right_bound)
                .then_with(|| right_index.cmp(left_index))
        });
        Self {
            pending,
            heads: Vec::new(),
            max_open: max_open.max(1),
            last_key: None,
            deferred: None,
        }
    }

    /// Number of sources not opened yet.
    #[must_use]
    pub fn unopened(&self) -> usize {
        self.pending.len()
    }

    /// Opens the sources that are due.
    fn open_due(&mut self) -> Result<(), Error> {
        while let Some((_, source)) = self.pending.last() {
            let due = match (self.heads.first(), source.bound) {
                (None, _) | (_, None) => true,
                (Some(head), Some(bound)) => {
                    bound >= head.item.time() && self.heads.len() < self.max_open
                }
            };
            if !due {
                break;
            }
            let Some((order, source)) = self.pending.pop() else {
                break;
            };
            let mut items = (source.open)();
            match items.next() {
                Some(Ok(item)) => self.push(Head {
                    item,
                    order,
                    rest: items,
                }),
                Some(Err(error)) => return Err(error),
                None => {}
            }
        }
        Ok(())
    }

    /// Reports whether the left head comes before the right one.
    fn first_before(&self, left: usize, right: usize) -> bool {
        match (self.heads.get(left), self.heads.get(right)) {
            (Some(left), Some(right)) => match left.item.newer(&right.item) {
                Ordering::Greater => true,
                Ordering::Less => false,
                Ordering::Equal => left.order < right.order,
            },
            _ => false,
        }
    }

    /// Adds the head to the heap.
    fn push(&mut self, head: Head<'a, T>) {
        self.heads.push(head);
        let mut index = self.heads.len() - 1;
        while index > 0 {
            let parent = (index - 1) / 2;
            if !self.first_before(index, parent) {
                break;
            }
            self.heads.swap(index, parent);
            index = parent;
        }
    }

    /// Removes and returns the first head.
    fn pop(&mut self) -> Option<Head<'a, T>> {
        if self.heads.is_empty() {
            return None;
        }
        let head = self.heads.swap_remove(0);
        let mut index = 0;
        loop {
            let left = 2 * index + 1;
            let right = left + 1;
            let mut first = index;
            if self.first_before(left, first) {
                first = left;
            }
            if self.first_before(right, first) {
                first = right;
            }
            if first == index {
                break;
            }
            self.heads.swap(index, first);
            index = first;
        }
        Some(head)
    }

    /// Returns the next item or a deferred error.
    fn next_item(&mut self) -> Option<Result<T, Error>> {
        if let Some(error) = self.deferred.take() {
            return Some(Err(error));
        }
        if let Err(error) = self.open_due() {
            return Some(Err(error));
        }
        let Head {
            item,
            order,
            mut rest,
        } = self.pop()?;
        match rest.next() {
            Some(Ok(next)) => self.push(Head {
                item: next,
                order,
                rest,
            }),
            Some(Err(error)) => self.deferred = Some(error),
            None => {}
        }
        Some(Ok(item))
    }
}

impl<T: MergeItem> Iterator for Merge<'_, T> {
    type Item = Result<T, Error>;

    /// Returns the next merged item.
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let item = match self.next_item()? {
                Ok(item) => item,
                Err(error) => return Some(Err(error)),
            };
            let key = item.key();
            if key.is_some() && key == self.last_key {
                continue;
            }
            self.last_key = key;
            return Some(Ok(item));
        }
    }
}

impl<T: MergeItem> fmt::Debug for Merge<'_, T> {
    /// Writes the debug form of the merge.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Merge")
            .field("open", &self.heads.len())
            .field("unopened", &self.pending.len())
            .field("max_open", &self.max_open)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
#[path = "tests/merge.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
