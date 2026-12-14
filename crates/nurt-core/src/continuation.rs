// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::continuation
// Responsibility:   Kept remainders of shortened results and the parts that `next` reads.
// Dependencies:     nurt_contracts, serde
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Kept remainders of shortened results and the parts that `next` reads.
//!
//! A response that leaves lines or records out registers a continuation:
//! the engine keeps the remainder in the state directory, below `results`,
//! outside the log, and names it `c1`, `c2`, … `next` reads the parts
//! and never computes the result again. The remainder is one of three
//! kinds ([`ContinuationSource`]): lines of the spool file of a `run`, the
//! records computed by the program in the order of the response (followed,
//! for `logs`, by the cursor of the query) or the cursor of a query alone.
//!
//! Several processes and sessions share one state directory: a lock file
//! serializes the allocation of identifiers and the change of a result, a
//! continuation belongs to the session that made it, and the end of a session
//! removes only its own results.
//!
//! The limits of the section `[continuation]` bound the age, the number and
//! the space of kept results; the oldest continuation is removed first. A
//! removed continuation leaves a short note with the original call, which
//! `E_CONTINUATION_EXPIRED` offers in `next_steps`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, BufRead, BufReader, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nurt_contracts::config::ContinuationConfig;
use nurt_contracts::continuation::{
    Continuation, ContinuationRequest, ContinuationSource, ContinuationUnit, CutLine,
    ResumeOverride, ResumeRunner, TEXT_PART_FIELD,
};
use nurt_contracts::env::WallTime;
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::record::{Line, LineEnding};
use nurt_contracts::value::{Path, Record, RecordKind, Value};
use serde::{Deserialize, Serialize};

use crate::state::{read_optional, write_atomic};

const CONTINUATION_DIR: &str = "continuations";
const META_EXTENSION: &str = "meta";
const BODY_EXTENSION: &str = "body";
const GONE_EXTENSION: &str = "gone";
const COUNTER_FILE: &str = "counter";
const LOCK_FILE: &str = ".lock";
const ID_PREFIX: &str = "c";
const MAX_NOTES: usize = 500;
const MAX_ALL_RECORDS: usize = 1_000_000;
const FETCH_RETRIES: usize = 8;
const LOCK_WAIT: Duration = Duration::from_secs(10);
const LOCK_RETRY: Duration = Duration::from_millis(5);

/// What a caller gives when it registers a continuation.
#[derive(Debug, Clone, Default)]
pub struct Registration {
    /// Text of the call that produced the response, offered again when the
    /// continuation expires and used to run a query again from its cursor.
    pub program: Option<String>,
    /// Session of the console that made the call.
    pub session: Option<String>,
    /// Size of the first response, the default size of a part.
    pub part: u64,
    /// Options of the first call as JSON; a query that continues after a
    /// cursor runs again under them.
    pub options: Option<serde_json::Value>,
}

/// Key of the owner of the continuations of one execution: the console or
/// the session; given to `next` through the extensions of the execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionKey(pub Option<String>);

/// The `limit` that the call gave, as the size of the part that `next` reads;
/// `None` when the call gave none and the default applies.
#[derive(Debug, Clone, Copy)]
pub struct AskedLimit(pub Option<u32>);

/// What `next` was asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NextQuery {
    /// Identifier `cN`; the latest continuation of the session when `None`.
    pub id: Option<String>,
    /// Units of the part; the size of the first response when `None`.
    pub count: Option<u64>,
    /// The `limit` that the call gave: the units of a part of records or of
    /// lines when `count` is not given. A part of text is counted in
    /// characters, which a `limit` of records does not name.
    pub limit: Option<u64>,
    /// Everything that is left.
    pub all: bool,
    /// The lines of the last shown part that were cut, whole.
    pub full: bool,
    /// The part is the input of further stages, so it must be records: a
    /// kept text is passed over and the continuation that follows it is read.
    pub records: bool,
}

/// A part read by `next`.
#[derive(Debug, Clone, PartialEq)]
pub struct NextPart {
    /// Records of the part.
    pub records: Vec<Record>,
    /// The state after the part; `remaining` 0 and no cut lines mean the part
    /// was the last one.
    pub continuation: Option<ContinuationRequest>,
    /// The part of the text of a response, when the continuation keeps a
    /// text; the response gives it as it is.
    pub text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Meta {
    id: String,
    seq: u64,
    session: Option<String>,
    created: WallTime,
    program: Option<String>,
    size: u64,
    #[serde(default)]
    options: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Body {
    unit: ContinuationUnit,
    shown: u64,
    remaining: i64,
    part: u64,
    source: ContinuationSource,
    offset: Option<u64>,
    #[serde(default)]
    version: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Note {
    program: Option<String>,
    reason: String,
    at: WallTime,
    #[serde(default)]
    session: Option<String>,
}

#[derive(Debug)]
enum Backend {
    Disk(PathBuf),
    Memory(Mutex<BTreeMap<String, Vec<u8>>>),
}

impl Backend {
    /// Writes the entry to the storage.
    fn write(&self, name: &str, bytes: &[u8]) -> bool {
        match self {
            Self::Disk(dir) => write_atomic(&dir.join(name), bytes).is_ok(),
            Self::Memory(files) => {
                lock(files).insert(name.to_owned(), bytes.to_vec());
                true
            }
        }
    }

    /// Reads the entry from the storage.
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        match self {
            Self::Disk(dir) => read_optional(&dir.join(name)).ok().flatten(),
            Self::Memory(files) => lock(files).get(name).cloned(),
        }
    }

    /// Removes the entry from the storage.
    fn remove(&self, name: &str) {
        match self {
            Self::Disk(dir) => {
                fs::remove_file(dir.join(name)).ok();
            }
            Self::Memory(files) => {
                lock(files).remove(name);
            }
        }
    }

    /// Returns the names of the entries of the storage.
    fn names(&self) -> Vec<String> {
        match self {
            Self::Disk(dir) => fs::read_dir(dir)
                .map(|entries| {
                    entries
                        .filter_map(Result::ok)
                        .filter_map(|entry| entry.file_name().into_string().ok())
                        .collect()
                })
                .unwrap_or_default(),
            Self::Memory(files) => lock(files).keys().cloned().collect(),
        }
    }
}

/// Locks the mutex and recovers from poisoning.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why a result is not kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotKept(pub String);

/// Kept remainders of one state directory.
///
/// # Examples
///
/// ```
/// use nurt_contracts::config::ContinuationConfig;
/// use nurt_contracts::continuation::{ContinuationRequest, ContinuationSource, ContinuationUnit};
/// use nurt_contracts::env::WallTime;
/// use nurt_core::continuation::{ContinuationStore, NextQuery, Registration};
///
/// let store = ContinuationStore::new(None);
/// let config = ContinuationConfig::default();
/// let now = WallTime::from_unix_nanos(0);
/// let request = ContinuationRequest {
///     id: None,
///     source: ContinuationSource::Records { rows: Vec::new(), cut: Vec::new(), resume: None },
///     unit: ContinuationUnit::Records,
///     shown: 50,
///     remaining: 0,
///     cut_lines: 0,
/// };
/// let continuation = store
///     .register(request, &Registration::default(), &config, now)
///     .unwrap();
/// assert_eq!(continuation.id, "c1");
/// let part = store
///     .read(&NextQuery::default(), None, None, &config, now)
///     .unwrap();
/// assert!(part.records.is_empty());
/// ```
#[derive(Debug)]
pub struct ContinuationStore {
    backend: Backend,
    counter: AtomicU64,
    gate: Mutex<()>,
}

/// Holder of the lock of the store; the operating system releases the file
/// lock when the file closes.
struct Guard<'a> {
    _gate: MutexGuard<'a, ()>,
    _file: Option<fs::File>,
}

/// Builds the error of a lock that failed.
fn lock_error(what: &str, error: &io::Error) -> Error {
    Error::new(
        ErrorCode::Io,
        format!("the store of continuations cannot be locked: {what}: {error}"),
    )
}

impl ContinuationStore {
    /// Store below `dir` (the `results` area of the state directory), or in
    /// memory when there is no state directory.
    #[must_use]
    pub fn new(dir: Option<PathBuf>) -> Self {
        let backend = match dir {
            Some(dir) => {
                let dir = dir.join(CONTINUATION_DIR);
                fs::create_dir_all(&dir).ok();
                Backend::Disk(dir)
            }
            None => Backend::Memory(Mutex::new(BTreeMap::new())),
        };
        Self {
            backend,
            counter: AtomicU64::new(0),
            gate: Mutex::new(()),
        }
    }

    /// Takes the lock of the store: a mutex within the process and, for a
    /// state directory, an exclusive lock of the operating system on the
    /// lock file, waited for up to [`LOCK_WAIT`]. The lock is never taken
    /// over: a holder that does not release it makes the call fail.
    ///
    /// # Errors
    ///
    /// Returns an error when the lock file cannot be opened or the lock is
    /// not obtained in time.
    fn locked(&self) -> Result<Guard<'_>, Error> {
        let gate = lock(&self.gate);
        let Backend::Disk(dir) = &self.backend else {
            return Ok(Guard {
                _gate: gate,
                _file: None,
            });
        };
        let path = dir.join(LOCK_FILE);
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|error| lock_error("open", &error))?;
        let started = Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => {
                    return Ok(Guard {
                        _gate: gate,
                        _file: Some(file),
                    });
                }
                Err(fs::TryLockError::WouldBlock) => {
                    if started.elapsed() > LOCK_WAIT {
                        return Err(lock_error(
                            "wait",
                            &io::Error::new(io::ErrorKind::TimedOut, "held by another process"),
                        ));
                    }
                    std::thread::sleep(LOCK_RETRY);
                }
                Err(fs::TryLockError::Error(error)) => return Err(lock_error("lock", &error)),
            }
        }
    }

    /// Keeps the remainder described by `request` and returns the field
    /// `continuation` of the response.
    ///
    /// A request of an existing continuation (`next`) is not kept again; its
    /// description is returned as it is.
    ///
    /// # Errors
    ///
    /// Returns the reason when the result is not kept: it is larger than
    /// `continuation.max_size` or cannot be written.
    pub fn register(
        &self,
        request: ContinuationRequest,
        registration: &Registration,
        config: &ContinuationConfig,
        now: WallTime,
    ) -> Result<Continuation, NotKept> {
        let _guard = self
            .locked()
            .map_err(|error| NotKept(error.message.clone()))?;
        if let (ContinuationSource::Existing, Some(id)) = (&request.source, &request.id) {
            return Ok(Continuation {
                id: id.clone(),
                unit: request.unit,
                shown: request.shown,
                remaining: request.remaining,
                cut_lines: request.cut_lines,
                older: self.is_older(id, registration.session.as_deref()),
            });
        }
        self.sweep_inner(config, now);
        let body = Body {
            unit: request.unit,
            shown: request.shown,
            remaining: request.remaining,
            part: registration.part.max(1),
            source: request.source,
            offset: None,
            version: 0,
        };
        let bytes = serde_json::to_vec(&body).unwrap_or_default();
        if count_of(bytes.len()) > config.max_size.bytes() {
            return Err(NotKept(
                "the result is larger than continuation.max_size".to_owned(),
            ));
        }
        let seq = self.next_seq();
        let id = format!("{ID_PREFIX}{seq}");
        let meta = Meta {
            id: id.clone(),
            seq,
            session: registration.session.clone(),
            created: now,
            program: registration.program.clone(),
            size: 0,
            options: registration.options.clone(),
        };
        if !self.store(meta, &body) {
            return Err(NotKept(
                "the result cannot be written to the state directory".to_owned(),
            ));
        }
        self.sweep_inner(config, now);
        Ok(Continuation {
            id,
            unit: request.unit,
            shown: request.shown,
            remaining: request.remaining,
            cut_lines: request.cut_lines,
            older: false,
        })
    }

    /// Reads the part that `query` asks for.
    ///
    /// # Errors
    ///
    /// Returns `E_CONTINUATION_EXPIRED` when no continuation is kept, the
    /// named one expired, was removed by the limits or belongs to another
    /// session, `E_INVALID_VALUE` for `full` on a result without cut lines
    /// to give, and the error of the program when a query is run again from
    /// its cursor.
    pub fn read(
        &self,
        query: &NextQuery,
        session: Option<&str>,
        runner: Option<&dyn ResumeRunner>,
        config: &ContinuationConfig,
        now: WallTime,
    ) -> Result<NextPart, Error> {
        for _ in 0..FETCH_RETRIES {
            let guard = self.locked()?;
            self.sweep_inner(config, now);
            let (meta, body) = self.find_for(query, session, now)?;
            let Some((cursor, need)) = plan_fetch(&body, query) else {
                return self.apply(&meta, body, query, None);
            };
            // The query that continues after a cursor can take long: run it
            // without the lock and apply it only to the version it was
            // planned for.
            let version = body.version;
            drop(guard);
            let runner = runner.ok_or_else(|| {
                Error::new(ErrorCode::Internal, "no engine to run the query again")
            })?;
            let fetched = fetch(runner, &meta, cursor, need, body.part.max(1), query.all)?;
            let _guard = self.locked()?;
            self.sweep_inner(config, now);
            let (meta, body) = self.find_for(query, session, now)?;
            if body.version == version {
                return self.apply(&meta, body, query, Some(fetched));
            }
        }
        Err(Error::new(
            ErrorCode::ContinuationExpired,
            "the continuation is read by another call at the same time; call `next` again",
        ))
    }

    #[allow(
        clippy::cognitive_complexity,
        reason = "one match over the three kinds of remainder, each a short loop"
    )]
    /// Applies the continuation to the body.
    fn apply(
        &self,
        meta: &Meta,
        mut body: Body,
        query: &NextQuery,
        mut fetched: Option<Fetched>,
    ) -> Result<NextPart, Error> {
        let part = part_of(&body, query);
        let take = if query.all { u64::MAX } else { part };
        let mut records = Vec::new();
        let mut full = query.full;
        match &mut body.source {
            ContinuationSource::Records { rows, cut, resume } => {
                full = full || (rows.is_empty() && resume.is_none() && !cut.is_empty());
                if full {
                    records = read_cut_lines(cut);
                    cut.clear();
                } else {
                    let now_rows = rows.len().min(usize::try_from(take).unwrap_or(usize::MAX));
                    records = rows.drain(..now_rows).collect();
                    cut.clear();
                    if let Some(fetched) = fetched.take() {
                        records.extend(fetched.records);
                        *resume = fetched.next;
                    }
                    body.shown = body.shown.saturating_add(count_of(records.len()));
                    body.remaining = if resume.is_some() {
                        -1
                    } else {
                        count_signed(rows.len())
                    };
                }
            }
            ContinuationSource::Lines {
                path,
                first_line,
                last_line,
                cut,
                next,
            } => {
                let left = last_line.saturating_add(1).saturating_sub(*first_line);
                full = full || (left == 0 && next.is_empty() && !cut.is_empty());
                if full {
                    let wanted: BTreeSet<u64> = cut.iter().copied().collect();
                    records = read_lines(path, &wanted).map_err(|error| error.with_call(meta))?;
                    cut.clear();
                } else {
                    let mut want = take;
                    while want > 0 {
                        let left = last_line.saturating_add(1).saturating_sub(*first_line);
                        let step = left.min(want);
                        if step > 0 {
                            let (read, offset) = read_range(path, *first_line, step, body.offset)
                                .map_err(|error| io_error(path, &error, meta))?;
                            let given = count_of(read.len());
                            *first_line = first_line.saturating_add(given);
                            if !read.is_empty() {
                                body.offset = Some(offset);
                            }
                            if given < step {
                                *last_line = first_line.saturating_sub(1);
                            }
                            want -= given;
                            records.extend(read);
                        }
                        let left = last_line.saturating_add(1).saturating_sub(*first_line);
                        if left == 0 && !next.is_empty() {
                            let range = next.remove(0);
                            *path = range.path;
                            *first_line = range.first_line;
                            *last_line = range.last_line;
                            *cut = range.cut;
                            body.offset = None;
                        } else if step == 0 || left > 0 {
                            break;
                        }
                    }
                    let given = count_of(records.len());
                    body.shown = body.shown.saturating_add(given);
                    let in_next: u64 = next
                        .iter()
                        .map(|range| {
                            range
                                .last_line
                                .saturating_add(1)
                                .saturating_sub(range.first_line)
                        })
                        .sum();
                    body.remaining = count_signed_u64(
                        last_line
                            .saturating_add(1)
                            .saturating_sub(*first_line)
                            .saturating_add(in_next),
                    );
                    if !records.is_empty() {
                        cut.clear();
                    }
                }
            }
            ContinuationSource::Resume { cursor } => {
                if full {
                    return Err(Error::new(
                        ErrorCode::InvalidValue,
                        "this continuation has no cut lines to read whole",
                    ));
                }
                let Some(fetched) = fetched.take() else {
                    return Err(Error::new(
                        ErrorCode::Internal,
                        "the query of the continuation was not run",
                    ));
                };
                body.shown = body.shown.saturating_add(count_of(fetched.records.len()));
                records = fetched.records;
                match fetched.next {
                    Some(next) => {
                        *cursor = next;
                        body.remaining = -1;
                    }
                    None => body.remaining = 0,
                }
            }
            ContinuationSource::Text { rest, after } => {
                if full {
                    return Err(Error::new(
                        ErrorCode::InvalidValue,
                        "this continuation has no cut lines to read whole",
                    ));
                }
                let (part, consumed) = split_text(rest, take);
                body.shown = body.shown.saturating_add(consumed);
                body.remaining = count_signed(rest.chars().count());
                let record =
                    Record::new(RecordKind::Row).with(TEXT_PART_FIELD, Value::Text(part.clone()));
                if rest.is_empty() {
                    let follow = after.take();
                    return Ok(self.text_end(meta, &body, record, part, follow));
                }
                body.version += 1;
                let continuation = self.after(meta, &body);
                return Ok(NextPart {
                    records: vec![record],
                    continuation,
                    text: Some(part),
                });
            }
            ContinuationSource::Existing => {}
        }
        body.version += 1;
        let continuation = self.after(meta, &body);
        Ok(NextPart {
            records,
            continuation,
            text: None,
        })
    }

    /// The last part of the text of a response: the continuation of the text
    /// is removed, and the part names the continuation that a stage described
    /// for the same response, when one is kept and has more to give.
    fn text_end(
        &self,
        meta: &Meta,
        body: &Body,
        record: Record,
        part: String,
        follow: Option<String>,
    ) -> NextPart {
        self.backend
            .remove(&format!("{}.{BODY_EXTENSION}", meta.id));
        self.backend
            .remove(&format!("{}.{META_EXTENSION}", meta.id));
        let followed = follow.and_then(|id| self.described(&id, meta.session.as_deref()));
        let continuation = followed.or_else(|| {
            Some(ContinuationRequest {
                id: Some(meta.id.clone()),
                source: ContinuationSource::Existing,
                unit: body.unit,
                shown: body.shown,
                remaining: 0,
                cut_lines: 0,
            })
        });
        NextPart {
            records: vec![record],
            continuation,
            text: Some(part),
        }
    }

    /// The state of the kept continuation `id` of `session`, when it has more
    /// to give.
    fn described(&self, id: &str, session: Option<&str>) -> Option<ContinuationRequest> {
        let meta = self
            .backend
            .read(&format!("{id}.{META_EXTENSION}"))
            .and_then(|bytes| serde_json::from_slice::<Meta>(&bytes).ok())
            .filter(|meta| meta.session.as_deref() == session)?;
        let body = self
            .backend
            .read(&format!("{id}.{BODY_EXTENSION}"))
            .and_then(|bytes| serde_json::from_slice::<Body>(&bytes).ok())?;
        let request = Self::state_of(&meta, &body);
        (request.remaining != 0 || request.cut_lines > 0).then_some(request)
    }

    /// Removes the continuations of `session`, as at the end of a session of
    /// the console; the results of other sessions stay.
    pub fn end_session(&self, session: Option<&str>) {
        let Ok(_guard) = self.locked() else {
            return;
        };
        for meta in self.metas() {
            if meta.session.as_deref() == session {
                self.backend
                    .remove(&format!("{}.{BODY_EXTENSION}", meta.id));
                self.backend
                    .remove(&format!("{}.{META_EXTENSION}", meta.id));
                self.backend
                    .remove(&format!("{}.{GONE_EXTENSION}", meta.id));
            }
        }
        for name in self.backend.names() {
            if let Some(stem) = name.strip_suffix(&format!(".{GONE_EXTENSION}"))
                && self
                    .backend
                    .read(&name)
                    .and_then(|bytes| serde_json::from_slice::<Note>(&bytes).ok())
                    .is_some_and(|note| note.session.as_deref() == session)
            {
                let _ = stem;
                self.backend.remove(&name);
            }
        }
    }

    /// Removes the continuations that the limits of `config` do not allow at
    /// `now` and returns their number.
    pub fn sweep(&self, config: &ContinuationConfig, now: WallTime) -> usize {
        let Ok(_guard) = self.locked() else {
            return 0;
        };
        self.sweep_inner(config, now)
    }

    /// Removes the expired entries and returns their number.
    fn sweep_inner(&self, config: &ContinuationConfig, now: WallTime) -> usize {
        let mut metas = self.metas();
        metas.sort_by_key(|meta| meta.seq);
        let max_age = config.max_age.as_std();
        let mut removed = 0;
        let mut kept = Vec::new();
        for meta in metas {
            if now.saturating_since(meta.created) > max_age {
                self.remove(&meta, "it is older than continuation.max_age", now);
                removed += 1;
            } else {
                kept.push(meta);
            }
        }
        let max_count = usize::try_from(config.max_count).unwrap_or(usize::MAX);
        while kept.len() > max_count {
            let meta = kept.remove(0);
            self.remove(&meta, "more than continuation.max_count are kept", now);
            removed += 1;
        }
        let max_size = config.max_size.bytes();
        let mut total: u64 = kept.iter().map(|meta| meta.size).sum();
        while total > max_size && !kept.is_empty() {
            let meta = kept.remove(0);
            total = total.saturating_sub(meta.size);
            self.remove(&meta, "the kept results exceed continuation.max_size", now);
            removed += 1;
        }
        removed
    }

    /// Whether a continuation newer than `id` is kept for `session`.
    fn is_older(&self, id: &str, session: Option<&str>) -> bool {
        let Some(number) = id_number(id) else {
            return false;
        };
        self.metas()
            .iter()
            .any(|meta| meta.session.as_deref() == session && meta.seq > number)
    }

    /// Number of kept continuations.
    #[must_use]
    pub fn len(&self) -> usize {
        self.metas().len()
    }

    /// Whether no continuation is kept.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns the request that follows the part.
    fn after(&self, meta: &Meta, body: &Body) -> Option<ContinuationRequest> {
        self.store(meta.clone(), body);
        Some(Self::state_of(meta, body))
    }

    /// The description of a kept continuation as `next` gives it to the
    /// engine.
    fn state_of(meta: &Meta, body: &Body) -> ContinuationRequest {
        let cut = match &body.source {
            ContinuationSource::Lines { cut, next, .. } => {
                count_of(cut.len() + next.iter().map(|range| range.cut.len()).sum::<usize>())
            }
            ContinuationSource::Records { cut, .. } => count_of(cut.len()),
            _ => 0,
        };
        ContinuationRequest {
            id: Some(meta.id.clone()),
            source: ContinuationSource::Existing,
            unit: body.unit,
            shown: body.shown,
            remaining: body.remaining,
            cut_lines: cut,
        }
    }

    /// The continuation that `query` reads. A query whose part feeds further
    /// stages passes over a kept text to the continuation that follows it.
    fn find_for(
        &self,
        query: &NextQuery,
        session: Option<&str>,
        now: WallTime,
    ) -> Result<(Meta, Body), Error> {
        let (meta, body) = self.find(query.id.as_deref(), session, now)?;
        if !query.records {
            return Ok((meta, body));
        }
        match &body.source {
            ContinuationSource::Text {
                after: Some(id), ..
            } => self.find(Some(id), session, now),
            ContinuationSource::Text { after: None, .. } => Err(Error::new(
                ErrorCode::InvalidValue,
                "the rest of this result is text, not records",
            )
            .with_problem(
                "`next` gives the text when it is the whole program, without further stages",
            )),
            _ => Ok((meta, body)),
        }
    }

    /// Finds the stored continuation.
    fn find(
        &self,
        id: Option<&str>,
        session: Option<&str>,
        now: WallTime,
    ) -> Result<(Meta, Body), Error> {
        let _ = now;
        let id = match id {
            Some(id) => id.to_owned(),
            None => match self
                .metas()
                .into_iter()
                .filter(|meta| meta.session.as_deref() == session)
                .max_by_key(|meta| meta.seq)
            {
                Some(latest) => latest.id,
                None => return Err(self.none_kept(session)),
            },
        };
        let meta = self
            .backend
            .read(&format!("{id}.{META_EXTENSION}"))
            .and_then(|bytes| serde_json::from_slice::<Meta>(&bytes).ok());
        let body = self
            .backend
            .read(&format!("{id}.{BODY_EXTENSION}"))
            .and_then(|bytes| serde_json::from_slice::<Body>(&bytes).ok());
        match (meta, body) {
            (Some(meta), _) if meta.session.as_deref() != session => Err(Error::new(
                ErrorCode::ContinuationExpired,
                format!("continuation `{id}` belongs to another session"),
            )
            .with_problem("`next` reads only the continuations of its own session")),
            (Some(meta), Some(body)) => Ok((meta, body)),
            _ => {
                let note = self
                    .backend
                    .read(&format!("{id}.{GONE_EXTENSION}"))
                    .and_then(|bytes| serde_json::from_slice::<Note>(&bytes).ok());
                Err(match note {
                    Some(note) if note.session.as_deref() == session => {
                        expired(&id, note.program.as_deref(), &note.reason)
                    }
                    _ => Error::new(
                        ErrorCode::ContinuationExpired,
                        format!("continuation `{id}` is unknown"),
                    )
                    .with_problem("no such continuation was kept in this session"),
                })
            }
        }
    }

    /// The error of `next` when no continuation is kept: the newest removed
    /// one of the session, with its original call, or a plain explanation.
    fn none_kept(&self, session: Option<&str>) -> Error {
        let newest = self
            .backend
            .names()
            .into_iter()
            .filter_map(|name| {
                let stem = name.strip_suffix(&format!(".{GONE_EXTENSION}"))?.to_owned();
                Some((id_number(&stem)?, stem))
            })
            .filter(|(_, id)| {
                self.backend
                    .read(&format!("{id}.{GONE_EXTENSION}"))
                    .and_then(|bytes| serde_json::from_slice::<Note>(&bytes).ok())
                    .is_some_and(|note| note.session.as_deref() == session)
            })
            .max();
        if let Some((_, id)) = newest
            && let Some(note) = self
                .backend
                .read(&format!("{id}.{GONE_EXTENSION}"))
                .and_then(|bytes| serde_json::from_slice::<Note>(&bytes).ok())
        {
            return expired(&id, note.program.as_deref(), &note.reason);
        }
        Error::new(
            ErrorCode::ContinuationExpired,
            "no continuation is kept in this session",
        )
        .with_problem(
            "`next` continues a response that ends with `more: next` or with a summary line; run a command first",
        )
    }

    /// Stores the continuation and reports whether it succeeded.
    fn store(&self, mut meta: Meta, body: &Body) -> bool {
        let bytes = serde_json::to_vec(body).unwrap_or_default();
        meta.size = count_of(bytes.len());
        let wrote = self
            .backend
            .write(&format!("{}.{BODY_EXTENSION}", meta.id), &bytes);
        let meta_bytes = serde_json::to_vec(&meta).unwrap_or_default();
        wrote
            && self
                .backend
                .write(&format!("{}.{META_EXTENSION}", meta.id), &meta_bytes)
    }

    /// Removes the continuation and records the reason.
    fn remove(&self, meta: &Meta, reason: &str, now: WallTime) {
        self.backend
            .remove(&format!("{}.{BODY_EXTENSION}", meta.id));
        self.backend
            .remove(&format!("{}.{META_EXTENSION}", meta.id));
        let note = Note {
            program: meta.program.clone(),
            reason: reason.to_owned(),
            at: now,
            session: meta.session.clone(),
        };
        self.backend.write(
            &format!("{}.{GONE_EXTENSION}", meta.id),
            &serde_json::to_vec(&note).unwrap_or_default(),
        );
        self.trim_notes();
    }

    /// Trims the notes to their limit.
    fn trim_notes(&self) {
        let mut notes: Vec<(u64, String)> = self
            .backend
            .names()
            .into_iter()
            .filter_map(|name| {
                let stem = name.strip_suffix(&format!(".{GONE_EXTENSION}"))?;
                Some((id_number(stem)?, name))
            })
            .collect();
        if notes.len() > MAX_NOTES {
            notes.sort();
            for (_, name) in notes.drain(..notes.len() - MAX_NOTES) {
                self.backend.remove(&name);
            }
        }
    }

    /// Returns the metadata of all stored continuations.
    fn metas(&self) -> Vec<Meta> {
        self.backend
            .names()
            .into_iter()
            .filter(|name| name.ends_with(&format!(".{META_EXTENSION}")))
            .filter_map(|name| self.backend.read(&name))
            .filter_map(|bytes| serde_json::from_slice::<Meta>(&bytes).ok())
            .collect()
    }

    /// The next number; the caller holds the lock.
    fn next_seq(&self) -> u64 {
        let stored = self
            .backend
            .read(COUNTER_FILE)
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .and_then(|text| text.trim().parse::<u64>().ok())
            .unwrap_or(0);
        let named = self
            .backend
            .names()
            .iter()
            .filter_map(|name| id_number(name.split('.').next()?))
            .max()
            .unwrap_or(0);
        let seq = stored
            .max(named)
            .max(self.counter.load(Ordering::Relaxed))
            .saturating_add(1);
        self.counter.store(seq, Ordering::Relaxed);
        self.backend.write(COUNTER_FILE, seq.to_string().as_bytes());
        seq
    }
}

/// Records and the cursor that a query run again from a cursor returned.
struct Fetched {
    records: Vec<Record>,
    next: Option<String>,
}

/// Most records that are given whole where a page has `part` records: the page
/// and half of it. A result that is a little longer than a page costs less
/// whole than cut, because the cut adds one more call. The text of a response
/// has no such margin: it is given in parts of exactly the budget.
pub(crate) fn whole_limit(part: u64) -> u64 {
    part.saturating_add(part / 2)
}

/// Takes the first part of `rest`: at most `take` characters, ending at the
/// end of a line when a line ends in the second half of them. A part that
/// would end earlier is cut between characters instead, so that a short
/// heading before a long line does not make a part with no content. Returns
/// the part without its line ending and the number of characters removed
/// from `rest`, the line ending included.
pub(crate) fn split_text(rest: &mut String, take: u64) -> (String, u64) {
    let limit = usize::try_from(take).unwrap_or(usize::MAX);
    let Some((end, _)) = rest.char_indices().nth(limit) else {
        let part = std::mem::take(rest);
        let consumed = count_of(part.chars().count());
        return (part, consumed);
    };
    let (part_end, next_start) = if rest[end..].starts_with('\n') {
        (end, end + 1)
    } else {
        match rest[..end].rfind('\n') {
            Some(line_end) if rest[..line_end].chars().count().saturating_mul(2) >= limit => {
                (line_end, line_end + 1)
            }
            _ => (end, end),
        }
    };
    let part = rest[..part_end].to_owned();
    let consumed = count_of(rest[..next_start].chars().count());
    rest.drain(..next_start);
    (part, consumed)
}

/// Units of the part that `next` gives: the count of the call, else its
/// `limit` for records and lines, else the size of the first response.
fn part_of(body: &Body, query: &NextQuery) -> u64 {
    let limit = matches!(
        body.source,
        ContinuationSource::Records { .. } | ContinuationSource::Lines { .. }
    )
    .then_some(query.limit)
    .flatten();
    query.count.or(limit).unwrap_or(body.part).max(1)
}

/// The cursor to run the query again from and the units still needed, when
/// reading this part needs the query.
fn plan_fetch(body: &Body, query: &NextQuery) -> Option<(String, u64)> {
    if query.full {
        return None;
    }
    let part = part_of(body, query);
    let take = if query.all { u64::MAX } else { part };
    match &body.source {
        ContinuationSource::Records {
            rows,
            resume: Some(cursor),
            ..
        } if count_of(rows.len()) < take => {
            Some((cursor.clone(), take.saturating_sub(count_of(rows.len()))))
        }
        ContinuationSource::Resume { cursor } => Some((cursor.clone(), take)),
        _ => None,
    }
}

/// Runs the query again from `cursor`, in steps of `part`, until `need`
/// units are read or the query has no more.
fn fetch(
    runner: &dyn ResumeRunner,
    meta: &Meta,
    mut cursor: String,
    need: u64,
    part: u64,
    all: bool,
) -> Result<Fetched, Error> {
    let program = meta
        .program
        .clone()
        .ok_or_else(|| expired(&meta.id, None, "the call that produced it is not kept"))?;
    let mut records: Vec<Record> = Vec::new();
    loop {
        let want = need.saturating_sub(count_of(records.len())).min(part);
        let step = runner.resume(
            &program,
            ResumeOverride {
                cursor: cursor.clone(),
                count: Some(want),
                options: meta.options.clone(),
            },
        )?;
        records.extend(step.records);
        let next = match step.next {
            Some(ContinuationRequest {
                source: ContinuationSource::Resume { cursor },
                ..
            }) => Some(cursor),
            _ => None,
        };
        let done = next.is_none()
            || !all
            || records.len() >= MAX_ALL_RECORDS
            || count_of(records.len()) >= need;
        match next {
            Some(next) if !done => cursor = next,
            other => {
                return Ok(Fetched {
                    records,
                    next: other,
                });
            }
        }
    }
}

/// Returns the number of the identifier.
fn id_number(id: &str) -> Option<u64> {
    id.strip_prefix(ID_PREFIX)?.parse().ok()
}

/// Converts the length to an unsigned number, saturating at the maximum.
fn count_of(length: usize) -> u64 {
    u64::try_from(length).unwrap_or(u64::MAX)
}

/// Converts the length to a signed number, saturating at the maximum.
fn count_signed(length: usize) -> i64 {
    i64::try_from(length).unwrap_or(i64::MAX)
}

/// Converts the unsigned length to a signed number, saturating at the maximum.
fn count_signed_u64(length: u64) -> i64 {
    i64::try_from(length).unwrap_or(i64::MAX)
}

/// Builds the error of an expired continuation.
fn expired(id: &str, program: Option<&str>, reason: &str) -> Error {
    let error = Error::new(
        ErrorCode::ContinuationExpired,
        format!("continuation `{id}` has expired or was removed"),
    )
    .with_problem(format!("it was removed because {reason}"));
    match program {
        Some(program) => error.with_next_step(program),
        None => error,
    }
}

/// An unreadable output file, with the original call as the next step.
fn io_error(path: &str, error: &io::Error, meta: &Meta) -> Error {
    let error = Error::new(
        ErrorCode::ContinuationExpired,
        format!("the file `{path}` cannot be read: {error}"),
    )
    .with_problem("the file was removed after output.spool_ttl; run the call again");
    match &meta.program {
        Some(program) => error.with_next_step(program),
        None => error,
    }
}

trait WithCall {
    fn with_call(self, meta: &Meta) -> Error;
}

impl WithCall for Error {
    /// Adds the call of the continuation to the error.
    fn with_call(self, meta: &Meta) -> Error {
        match &meta.program {
            Some(program) if self.next_steps.is_empty() => self.with_next_step(program),
            _ => self,
        }
    }
}

/// Builds the record of a line.
fn line_record(path: &str, no: u64, raw: &[u8], start: u64) -> Record {
    let (text, ending) = match raw.strip_suffix(b"\n") {
        Some(rest) => match rest.strip_suffix(b"\r") {
            Some(rest) => (rest, LineEnding::Crlf),
            None => (rest, LineEnding::Lf),
        },
        None => (raw, LineEnding::None),
    };
    Record::from(Line {
        path: Path::new(path),
        raw_path: None,
        no,
        text: String::from_utf8_lossy(text).into_owned(),
        line_ending: ending,
        etag: String::new(),
        start: Some(start),
        end: Some(start + count_of(text.len())),
        range_index: None,
        encoding: Some("utf-8".to_owned()),
    })
}

/// `count` lines of the file from line `first` (from 1); `offset` is the
/// byte offset of that line when a previous read left it. Returns the lines
/// and the byte offset after the last line read.
fn read_range(
    path: &str,
    first: u64,
    count: u64,
    offset: Option<u64>,
) -> io::Result<(Vec<Record>, u64)> {
    let mut reader = BufReader::new(fs::File::open(path)?);
    let (mut number, mut position) = match offset {
        Some(offset) => {
            reader.seek(SeekFrom::Start(offset))?;
            (first, offset)
        }
        None => (1, 0),
    };
    let mut records = Vec::new();
    let mut buffer = Vec::new();
    while count_of(records.len()) < count {
        buffer.clear();
        let read = reader.read_until(b'\n', &mut buffer)?;
        if read == 0 {
            break;
        }
        if number >= first {
            records.push(line_record(path, number, &buffer, position));
        }
        position += count_of(read);
        number += 1;
    }
    Ok((records, position))
}

/// The lines of the file whose numbers are in `wanted`, whole.
fn read_lines(path: &str, wanted: &BTreeSet<u64>) -> Result<Vec<Record>, Error> {
    let Some(&last) = wanted.last() else {
        return Ok(Vec::new());
    };
    let file = fs::File::open(path).map_err(|error| {
        Error::new(
            ErrorCode::ContinuationExpired,
            format!("the file `{path}` cannot be read: {error}"),
        )
        .with_problem("the file was removed after output.spool_ttl; run the call again")
    })?;
    let mut reader = BufReader::new(file);
    let mut records = Vec::new();
    let mut buffer = Vec::new();
    let mut position = 0;
    let mut number = 1;
    while number <= last {
        buffer.clear();
        let read = reader
            .read_until(b'\n', &mut buffer)
            .map_err(|error| Error::new(ErrorCode::Io, format!("{path}: {error}")))?;
        if read == 0 {
            break;
        }
        if wanted.contains(&number) {
            records.push(line_record(path, number, &buffer, position));
        }
        position += count_of(read);
        number += 1;
    }
    Ok(records)
}

/// The cut lines of results of reading commands, whole, as they were when
/// the response was made.
fn read_cut_lines(cut: &[CutLine]) -> Vec<Record> {
    cut.iter()
        .map(|line| {
            let mut raw = line.text.clone().into_bytes();
            raw.push(b'\n');
            line_record(&line.path, line.no, &raw, 0)
        })
        .collect()
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod session_tests;

#[cfg(test)]
mod lock_tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
