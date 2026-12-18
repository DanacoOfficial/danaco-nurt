// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::read::cache
// Responsibility:   Cache of the text of files read earlier, for `read since:`.
// Dependencies:     nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.13, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Cache of the text of files read earlier, for `read since:`.
//!
//! Every successful text read stores the decoded text of the whole file
//! under its content hash. `since` names an earlier version by its entity
//! tag or by a leading part of its content hash; when that version is still
//! cached, `read` returns the difference against it instead of the whole
//! text.
//!
//! The cache keeps the entries used last within a byte budget and
//! drops entries older than a time to live. Time is the monotonic time of
//! the clock of the execution context, so expiry is deterministic in tests.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use nurt_contracts::fs::{AbsPath, ContentHash};

/// Byte budget of the cache of a stage: 64 MiB.
pub(crate) const DEFAULT_CAPACITY: usize = 64 * 1024 * 1024;

/// Time an entry stays in the cache of a stage: one hour.
pub(crate) const DEFAULT_TTL: Duration = Duration::from_secs(60 * 60);

/// Most files whose last delivered version is remembered, for all sessions.
const MAX_DELIVERED: usize = 4096;

/// Store of texts read earlier, by file and content hash.
///
/// An implementation registered in the extensions of the execution context
/// as `dyn ReadCache` is shared by all `read` stages of the engine; without
/// one, each stage uses its own [`MemoryReadCache`].
pub(crate) trait ReadCache: Send + Sync {
    /// Text of `path` stored under a content hash whose hexadecimal digits
    /// start with `hash_prefix` (lower case, without `sha256:`); the
    /// match stored last wins. `now` is the monotonic time of the clock.
    fn get(&self, path: &AbsPath, hash_prefix: &str, now: Duration) -> Option<Arc<str>>;

    /// Stores the text of `path` with the content hash of the file bytes.
    fn put(&self, path: &AbsPath, hash: &ContentHash, text: &str, now: Duration);

    /// Notes that the version of `path` with the content hash was delivered to
    /// the session; a session that is empty has no versions.
    fn deliver(&self, session: &str, path: &AbsPath, hash: &ContentHash, now: Duration);

    /// Text of the version of `path` that was delivered to the session last,
    /// when it is still stored.
    fn latest(&self, session: &str, path: &AbsPath, now: Duration) -> Option<Arc<str>>;
}

/// Least recently used cache in memory with a byte budget and a time to
/// live.
#[derive(Debug)]
pub(crate) struct MemoryReadCache {
    capacity: usize,
    ttl: Duration,
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    /// Entries, the least recently used first.
    entries: VecDeque<Entry>,
    /// Sum of the costs of the entries.
    bytes: usize,
    /// Last version of a file delivered to each session, the oldest first.
    delivered: VecDeque<Delivery>,
}

/// The version of a file that a session received last.
#[derive(Debug)]
struct Delivery {
    session: String,
    path: AbsPath,
    hash: String,
    at: Duration,
}

#[derive(Debug)]
struct Entry {
    path: AbsPath,
    hash: String,
    text: Arc<str>,
    stored: Duration,
    cost: usize,
}

impl MemoryReadCache {
    /// Cache that holds up to `capacity` bytes of text for `ttl` each.
    pub(crate) fn new(capacity: usize, ttl: Duration) -> Self {
        Self {
            capacity,
            ttl,
            state: Mutex::new(State::default()),
        }
    }

    /// Locks the state of the cache.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Drops the entries and the deliveries older than the time to live.
    fn expire(&self, state: &mut State, now: Duration) {
        let ttl = self.ttl;
        let before = state.entries.len();
        state
            .entries
            .retain(|entry| now.saturating_sub(entry.stored) < ttl);
        if state.entries.len() != before {
            state.bytes = state.entries.iter().map(|entry| entry.cost).sum();
        }
        state
            .delivered
            .retain(|delivery| now.saturating_sub(delivery.at) < ttl);
    }

    /// Text of `path` stored under a hash that starts with `hash_prefix`; the
    /// entry becomes the most recently used.
    fn lookup(state: &mut State, path: &AbsPath, hash_prefix: &str) -> Option<Arc<str>> {
        let position = state
            .entries
            .iter()
            .rposition(|entry| entry.path == *path && entry.hash.starts_with(hash_prefix))?;
        let entry = state.entries.remove(position)?;
        let text = entry.text.clone();
        state.entries.push_back(entry);
        Some(text)
    }
}

impl Default for MemoryReadCache {
    /// Creates the cache with the default capacity and lifetime.
    fn default() -> Self {
        Self::new(DEFAULT_CAPACITY, DEFAULT_TTL)
    }
}

impl ReadCache for MemoryReadCache {
    /// Text of the version of `path` that a hash prefix names, when stored.
    fn get(&self, path: &AbsPath, hash_prefix: &str, now: Duration) -> Option<Arc<str>> {
        let mut state = self.lock();
        self.expire(&mut state, now);
        Self::lookup(&mut state, path, hash_prefix)
    }

    /// Remembers the version as the last one that the session was given.
    fn deliver(&self, session: &str, path: &AbsPath, hash: &ContentHash, now: Duration) {
        if session.is_empty() {
            return;
        }
        let mut state = self.lock();
        self.expire(&mut state, now);
        state
            .delivered
            .retain(|delivery| delivery.session != session || delivery.path != *path);
        state.delivered.push_back(Delivery {
            session: session.to_owned(),
            path: path.clone(),
            hash: hash_digits(hash),
            at: now,
        });
        while state.delivered.len() > MAX_DELIVERED {
            state.delivered.pop_front();
        }
    }

    /// Text of the version that the session was given last, when stored.
    fn latest(&self, session: &str, path: &AbsPath, now: Duration) -> Option<Arc<str>> {
        if session.is_empty() {
            return None;
        }
        let mut state = self.lock();
        self.expire(&mut state, now);
        let hash = state
            .delivered
            .iter()
            .rfind(|delivery| delivery.session == session && delivery.path == *path)?
            .hash
            .clone();
        Self::lookup(&mut state, path, &hash)
    }

    /// Stores the text of the file in the cache.
    fn put(&self, path: &AbsPath, hash: &ContentHash, text: &str, now: Duration) {
        let hash = hash_digits(hash);
        let cost = text.len() + path.as_path().as_os_str().len() + hash.len();
        let mut state = self.lock();
        self.expire(&mut state, now);
        if let Some(position) = state
            .entries
            .iter()
            .position(|entry| entry.path == *path && entry.hash == hash)
            && let Some(old) = state.entries.remove(position)
        {
            state.bytes -= old.cost;
        }
        if cost > self.capacity {
            return;
        }
        while state.bytes + cost > self.capacity {
            match state.entries.pop_front() {
                Some(evicted) => state.bytes -= evicted.cost,
                None => break,
            }
        }
        state.bytes += cost;
        state.entries.push_back(Entry {
            path: path.clone(),
            hash,
            text: Arc::from(text),
            stored: now,
            cost,
        });
    }
}

/// Hexadecimal digits of a content hash, without `sha256:`.
pub(crate) fn hash_digits(hash: &ContentHash) -> String {
    let text = hash.to_string();
    text.strip_prefix(ContentHash::PREFIX)
        .map_or_else(|| text.clone(), str::to_owned)
}

#[cfg(test)]
mod tests {
    use nurt_testkit::vfs::test_path;

    use super::*;

    /// Parses the absolute path for the tests.
    fn path(text: &str) -> AbsPath {
        test_path(text).unwrap()
    }

    /// Creates the content hash from the byte for the tests.
    fn hash(byte: u8) -> ContentHash {
        ContentHash([byte; 32])
    }

    const MINUTE: Duration = Duration::from_secs(60);

    /// Covers the case: stored text is found by a hash prefix.
    #[test]
    fn stored_text_is_found_by_a_hash_prefix() {
        let cache = MemoryReadCache::default();
        let file = path("/data/a.txt");
        cache.put(&file, &hash(0xab), "first\n", Duration::ZERO);
        assert_eq!(
            cache.get(&file, "abababab", MINUTE).as_deref(),
            Some("first\n")
        );
        assert_eq!(
            cache
                .get(&file, &hash_digits(&hash(0xab)), MINUTE)
                .as_deref(),
            Some("first\n")
        );
        assert!(cache.get(&file, "cdcdcdcd", MINUTE).is_none());
        assert!(cache.get(&path("/data/b.txt"), "abab", MINUTE).is_none());
    }

    /// Covers the case: several versions of a file are kept.
    #[test]
    fn several_versions_of_a_file_are_kept() {
        let cache = MemoryReadCache::default();
        let file = path("/data/a.txt");
        cache.put(&file, &hash(0x11), "one\n", Duration::ZERO);
        cache.put(&file, &hash(0x22), "two\n", Duration::ZERO);
        assert_eq!(
            cache.get(&file, "1111", Duration::ZERO).as_deref(),
            Some("one\n")
        );
        assert_eq!(
            cache.get(&file, "2222", Duration::ZERO).as_deref(),
            Some("two\n")
        );
    }

    /// Covers the case: entries expire after the time to live.
    #[test]
    fn entries_expire_after_the_time_to_live() {
        let cache = MemoryReadCache::new(DEFAULT_CAPACITY, MINUTE);
        let file = path("/data/a.txt");
        cache.put(&file, &hash(1), "text", Duration::ZERO);
        assert!(cache.get(&file, "0101", MINUTE / 2).is_some());
        assert!(cache.get(&file, "0101", MINUTE).is_none());
    }

    /// Covers the case: least recently used entries are evicted first.
    #[test]
    fn least_recently_used_entries_are_evicted_first() {
        let file = path("/a");
        let cost = 4 + file.as_path().as_os_str().len() + hash_digits(&hash(1)).len();
        let cache = MemoryReadCache::new(2 * cost, DEFAULT_TTL);
        cache.put(&file, &hash(1), "aaaa", Duration::ZERO);
        cache.put(&file, &hash(2), "bbbb", Duration::ZERO);
        assert!(cache.get(&file, "0101", Duration::ZERO).is_some());
        cache.put(&file, &hash(3), "cccc", Duration::ZERO);
        assert!(cache.get(&file, "0101", Duration::ZERO).is_some());
        assert!(cache.get(&file, "0202", Duration::ZERO).is_none());
        assert!(cache.get(&file, "0303", Duration::ZERO).is_some());
    }

    /// Covers the case: texts above the budget are not stored.
    #[test]
    fn texts_above_the_budget_are_not_stored() {
        let cache = MemoryReadCache::new(8, DEFAULT_TTL);
        let file = path("/data/a.txt");
        cache.put(
            &file,
            &hash(1),
            "far too long for the budget",
            Duration::ZERO,
        );
        assert!(cache.get(&file, "01", Duration::ZERO).is_none());
    }

    /// Covers the case: storing the same version again replaces it.
    #[test]
    fn storing_the_same_version_again_replaces_it() {
        let cache = MemoryReadCache::default();
        let file = path("/data/a.txt");
        cache.put(&file, &hash(1), "old", Duration::ZERO);
        cache.put(&file, &hash(1), "new", MINUTE);
        assert_eq!(cache.get(&file, "01", MINUTE).as_deref(), Some("new"));
        assert_eq!(cache.lock().entries.len(), 1);
    }

    /// Covers the case: hash digits drop the prefix.
    #[test]
    fn hash_digits_drop_the_prefix() {
        assert_eq!(hash_digits(&hash(0xff)), "ff".repeat(32));
    }

    /// The last version delivered to a session is found for that session only.
    #[test]
    fn the_last_delivered_version_belongs_to_one_session() {
        let cache = MemoryReadCache::default();
        let file = path("/data/a.txt");
        cache.put(&file, &hash(1), "one", Duration::ZERO);
        cache.deliver("a", &file, &hash(1), Duration::ZERO);
        cache.put(&file, &hash(2), "two", Duration::ZERO);
        cache.deliver("b", &file, &hash(2), Duration::ZERO);
        assert_eq!(cache.latest("a", &file, MINUTE / 2).as_deref(), Some("one"));
        assert_eq!(cache.latest("b", &file, MINUTE / 2).as_deref(), Some("two"));
        assert!(cache.latest("c", &file, MINUTE / 2).is_none());
        cache.deliver("a", &file, &hash(2), MINUTE / 2);
        assert_eq!(cache.latest("a", &file, MINUTE / 2).as_deref(), Some("two"));
    }

    /// A session without a name has no versions, and a version that left the
    /// cache or expired is not found.
    #[test]
    fn the_last_delivered_version_needs_a_session_and_a_stored_text() {
        let cache = MemoryReadCache::new(DEFAULT_CAPACITY, MINUTE);
        let file = path("/data/a.txt");
        cache.put(&file, &hash(1), "one", Duration::ZERO);
        cache.deliver("", &file, &hash(1), Duration::ZERO);
        assert!(cache.latest("", &file, Duration::ZERO).is_none());
        cache.deliver("a", &file, &hash(1), Duration::ZERO);
        assert!(cache.latest("a", &file, MINUTE).is_none());
        let small = MemoryReadCache::new(8, DEFAULT_TTL);
        small.put(
            &file,
            &hash(1),
            "far too long for the budget",
            Duration::ZERO,
        );
        small.deliver("a", &file, &hash(1), Duration::ZERO);
        assert!(small.latest("a", &file, Duration::ZERO).is_none());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
