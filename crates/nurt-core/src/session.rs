// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::session
// Responsibility:   Sessions of callers.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Sessions of callers.
//!
//! A session groups the calls of one caller: an interactive shell, a
//! protocol connection, a tool-calling integration or a scheduled task
//! (`schedule:nightly`). The identifier is recorded in the log, scopes
//! the correction candidates of the caller and carries settings made for the
//! session, which expire after `session.ttl` without calls.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use nurt_contracts::env::WallTime;
use nurt_contracts::error::{Error, ErrorCode};
use serde_json::{Map, Value as Json};

/// Largest number of characters of a session identifier.
pub const MAX_SESSION_ID_LEN: usize = 128;

/// Session of the jobs detached with `disown`; no call can have it.
const DISOWNED_SESSION: &str = "*";

/// Identifier of a session: 1 to [`MAX_SESSION_ID_LEN`] characters without
/// control characters; `*` is reserved for the jobs detached with `disown`.
///
/// # Examples
///
/// ```
/// use nurt_core::session::SessionId;
///
/// assert_eq!(SessionId::new("schedule:nightly").unwrap().as_str(), "schedule:nightly");
/// assert!(SessionId::new("").is_err());
/// assert!(SessionId::new("a\nb").is_err());
/// assert!(SessionId::new("*").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SessionId(String);

impl SessionId {
    /// Checks and wraps an identifier.
    ///
    /// # Errors
    ///
    /// Returns `E_ARG` when the identifier is empty, too long, contains a
    /// control character or is `*`.
    pub fn new(id: impl Into<String>) -> Result<Self, Error> {
        let id = id.into();
        let length = id.chars().count();
        if length == 0
            || length > MAX_SESSION_ID_LEN
            || id == DISOWNED_SESSION
            || id.chars().any(char::is_control)
        {
            return Err(Error::new(
                ErrorCode::Arg,
                format!(
                    "session identifier must have 1 to {MAX_SESSION_ID_LEN} characters without control characters; given `{}`",
                    id.escape_default()
                ),
            ));
        }
        Ok(Self(id))
    }

    /// The identifier.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SessionId {
    /// Writes the identifier of the session.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// State of one session.
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    id: SessionId,
    started: WallTime,
    last_used: WallTime,
    settings: Map<String, Json>,
}

impl Session {
    /// Identifier of the session.
    #[must_use]
    pub fn id(&self) -> &SessionId {
        &self.id
    }

    /// When the session started or last restarted after expiring.
    #[must_use]
    pub fn started(&self) -> WallTime {
        self.started
    }

    /// Time of the latest call of the session.
    #[must_use]
    pub fn last_used(&self) -> WallTime {
        self.last_used
    }

    /// Settings made for the session, as configuration tables.
    #[must_use]
    pub fn settings(&self) -> &Map<String, Json> {
        &self.settings
    }
}

/// Sessions of one engine.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
/// use nurt_contracts::env::WallTime;
/// use nurt_core::session::{SessionId, Sessions};
///
/// let sessions = Sessions::new(Duration::from_secs(60));
/// let id = SessionId::new("s-1").unwrap();
/// let start = WallTime::from_unix_nanos(0);
/// sessions.touch(&id, start);
/// assert!(sessions.get(&id, start.saturating_add(Duration::from_secs(30))).is_some());
/// assert!(sessions.get(&id, start.saturating_add(Duration::from_secs(61))).is_none());
/// ```
#[derive(Debug)]
pub struct Sessions {
    ttl: Duration,
    entries: Mutex<HashMap<SessionId, Session>>,
}

impl Sessions {
    /// Sessions that expire after `ttl` without calls.
    #[must_use]
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            entries: Mutex::new(HashMap::new()),
        }
    }

    /// Time without calls after which a session expires.
    #[must_use]
    pub fn ttl(&self) -> Duration {
        self.ttl
    }

    /// Records a call of the session at `now`; an absent or expired session
    /// starts again without settings.
    pub fn touch(&self, id: &SessionId, now: WallTime) -> Session {
        let mut entries = self.lock();
        if !entries.contains_key(id) {
            entries.retain(|_, session| !expired(session, now, self.ttl));
        }
        let session = entries
            .entry(id.clone())
            .and_modify(|session| {
                if expired(session, now, self.ttl) {
                    *session = fresh(id, now);
                }
            })
            .or_insert_with(|| fresh(id, now));
        session.last_used = now;
        session.clone()
    }

    /// The session, when it exists and has not expired at `now`.
    #[must_use]
    pub fn get(&self, id: &SessionId, now: WallTime) -> Option<Session> {
        self.lock()
            .get(id)
            .filter(|session| !expired(session, now, self.ttl))
            .cloned()
    }

    /// Replaces the settings of the session and records a call at `now`.
    pub fn set_settings(
        &self,
        id: &SessionId,
        settings: Map<String, Json>,
        now: WallTime,
    ) -> Session {
        self.touch(id, now);
        let mut entries = self.lock();
        let session = entries.entry(id.clone()).or_insert_with(|| fresh(id, now));
        session.settings = settings;
        session.clone()
    }

    /// Removes sessions expired at `now` and returns their number.
    pub fn sweep(&self, now: WallTime) -> usize {
        let mut entries = self.lock();
        let before = entries.len();
        entries.retain(|_, session| !expired(session, now, self.ttl));
        before - entries.len()
    }

    /// Number of sessions that have not expired at `now`.
    #[must_use]
    pub fn active(&self, now: WallTime) -> usize {
        self.lock()
            .values()
            .filter(|session| !expired(session, now, self.ttl))
            .count()
    }

    /// Locks the table of sessions.
    fn lock(&self) -> MutexGuard<'_, HashMap<SessionId, Session>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Creates a new session.
fn fresh(id: &SessionId, now: WallTime) -> Session {
    Session {
        id: id.clone(),
        started: now,
        last_used: now,
        settings: Map::new(),
    }
}

/// Reports whether the session expired.
fn expired(session: &Session, now: WallTime, ttl: Duration) -> bool {
    now.saturating_since(session.last_used) >= ttl
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const TTL: Duration = Duration::from_secs(24 * 3600);

    /// Returns the time of the seconds for the tests.
    fn at(secs: u64) -> WallTime {
        WallTime::from_unix_nanos(0).saturating_add(Duration::from_secs(secs))
    }

    /// Covers the case: identifier length is limited.
    #[test]
    fn identifier_length_is_limited() {
        assert!(SessionId::new("x".repeat(MAX_SESSION_ID_LEN)).is_ok());
        let error = SessionId::new("x".repeat(MAX_SESSION_ID_LEN + 1)).unwrap_err();
        assert_eq!(error.code, ErrorCode::Arg);
        assert_eq!(SessionId::new("s").unwrap().to_string(), "s");
    }

    /// Covers the case: calls keep a session alive.
    #[test]
    fn calls_keep_a_session_alive() {
        let sessions = Sessions::new(TTL);
        let id = SessionId::new("s-1").unwrap();
        let first = sessions.touch(&id, at(0));
        sessions.touch(&id, at(20 * 3600));
        let later = sessions.touch(&id, at(40 * 3600));
        assert_eq!(later.started(), first.started());
        assert_eq!(later.last_used(), at(40 * 3600));
        assert_eq!(later.id(), &id);
        assert_eq!(sessions.ttl(), TTL);
    }

    /// Checks that expired session restarts without settings.
    #[test]
    fn expired_session_restarts_without_settings() {
        let sessions = Sessions::new(TTL);
        let id = SessionId::new("s-1").unwrap();
        let mut settings = Map::new();
        settings.insert("nurt-log".to_owned(), json!({"max_ops": 50}));
        sessions.set_settings(&id, settings, at(0));
        assert_eq!(sessions.get(&id, at(3600)).unwrap().settings().len(), 1);
        let restarted = sessions.touch(&id, at(25 * 3600));
        assert!(restarted.settings().is_empty());
        assert_eq!(restarted.started(), at(25 * 3600));
    }

    /// Covers the case: identifier length counts characters and control characters are rejected.
    #[test]
    fn identifier_length_counts_characters_and_control_characters_are_rejected() {
        assert!(SessionId::new("ż".repeat(MAX_SESSION_ID_LEN)).is_ok());
        assert!(SessionId::new("ż".repeat(MAX_SESSION_ID_LEN + 1)).is_err());
        assert_eq!(SessionId::new("a\tb").unwrap_err().code, ErrorCode::Arg);
    }

    /// Covers the case: a new session drops the expired ones.
    #[test]
    fn a_new_session_drops_the_expired_ones() {
        let sessions = Sessions::new(TTL);
        sessions.touch(&SessionId::new("old").unwrap(), at(0));
        sessions.touch(&SessionId::new("new").unwrap(), at(25 * 3600));
        assert_eq!(sessions.sweep(at(25 * 3600)), 0);
        assert_eq!(sessions.active(at(25 * 3600)), 1);
    }

    /// Covers the case: unknown session is absent and new settings replace the old ones.
    #[test]
    fn unknown_session_is_absent_and_new_settings_replace_the_old_ones() {
        let sessions = Sessions::new(TTL);
        let id = SessionId::new("s-1").unwrap();
        assert!(sessions.get(&id, at(0)).is_none());
        let mut first = Map::new();
        first.insert("a".to_owned(), json!(1));
        sessions.set_settings(&id, first, at(0));
        let mut second = Map::new();
        second.insert("b".to_owned(), json!(2));
        let session = sessions.set_settings(&id, second, at(10));
        assert!(session.settings().get("a").is_none());
        assert_eq!(session.settings()["b"], json!(2));
        assert_eq!(session.last_used(), at(10));
    }

    /// Covers the case: sweep removes expired sessions.
    #[test]
    fn sweep_removes_expired_sessions() {
        let sessions = Sessions::new(TTL);
        sessions.touch(&SessionId::new("old").unwrap(), at(0));
        sessions.touch(&SessionId::new("new").unwrap(), at(23 * 3600));
        assert_eq!(sessions.active(at(24 * 3600)), 1);
        assert_eq!(sessions.sweep(at(24 * 3600)), 1);
        assert_eq!(sessions.active(at(24 * 3600)), 1);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
