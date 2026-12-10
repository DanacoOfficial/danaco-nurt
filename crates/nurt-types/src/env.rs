// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-types::env
// Responsibility:   Environment of the evaluator: time, randomness, local time rules and named results.
// Dependencies:     jiff, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Environment of the evaluator: time, randomness, local time rules and
//! named results.

use std::fmt;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use jiff::tz::TimeZone;
use nurt_contracts::env::{Clock, WallTime};
use nurt_contracts::value::{Fields, Instant, RecordKind, Value};

/// Facts about the running program that an expression reads with `pid()`,
/// `parent_pid()`, `hostname()`, `elapsed()` and `env(name)`.
///
/// The executor implements it over the host and the clock of the execution;
/// [`FixedFacts`] is the implementation for tests.
pub trait RunFacts: Send + Sync {
    /// Identifier of the process of the engine.
    fn process_id(&self) -> i64;

    /// Identifier of the parent of that process, when the host tells it.
    fn parent_process_id(&self) -> Option<i64>;

    /// Name of the host.
    fn hostname(&self) -> String;

    /// Time since the program started.
    fn elapsed(&self) -> Duration;

    /// Value of an environment variable of the engine process; `None` when
    /// the variable is not set.
    fn variable(&self, name: &str) -> Option<String>;
}

/// Facts with fixed values, for tests and for evaluations that must be
/// reproducible.
///
/// # Examples
///
/// ```rust
/// use std::time::Duration;
/// use nurt_types::{FixedFacts, RunFacts};
///
/// let facts = FixedFacts::new(41, "build-1").with_variable("CI", "1");
/// assert_eq!(facts.process_id(), 41);
/// assert_eq!(facts.variable("CI").as_deref(), Some("1"));
/// assert_eq!(facts.elapsed(), Duration::ZERO);
/// ```
#[derive(Debug, Clone)]
pub struct FixedFacts {
    process_id: i64,
    parent_process_id: Option<i64>,
    hostname: String,
    elapsed: Duration,
    variables: Vec<(String, String)>,
}

impl FixedFacts {
    /// Facts of the process `process_id` on the host `hostname`, with no
    /// parent, no elapsed time and no variables.
    #[must_use]
    pub fn new(process_id: i64, hostname: &str) -> Self {
        Self {
            process_id,
            parent_process_id: None,
            hostname: hostname.to_owned(),
            elapsed: Duration::ZERO,
            variables: Vec::new(),
        }
    }

    /// Sets the parent process.
    #[must_use]
    pub fn with_parent(mut self, parent_process_id: i64) -> Self {
        self.parent_process_id = Some(parent_process_id);
        self
    }

    /// Sets the time since the program started.
    #[must_use]
    pub fn with_elapsed(mut self, elapsed: Duration) -> Self {
        self.elapsed = elapsed;
        self
    }

    /// Sets an environment variable.
    #[must_use]
    pub fn with_variable(mut self, name: &str, value: &str) -> Self {
        self.variables.push((name.to_owned(), value.to_owned()));
        self
    }
}

impl RunFacts for FixedFacts {
    /// Returns the identifier of the process.
    fn process_id(&self) -> i64 {
        self.process_id
    }

    /// Returns the identifier of the parent process, if known.
    fn parent_process_id(&self) -> Option<i64> {
        self.parent_process_id
    }

    /// Returns the name of the host.
    fn hostname(&self) -> String {
        self.hostname.clone()
    }

    /// Returns the time elapsed since the start.
    fn elapsed(&self) -> Duration {
        self.elapsed
    }

    /// Returns the value of the environment variable, if it is set.
    fn variable(&self, name: &str) -> Option<String> {
        self.variables
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value.clone())
    }
}

/// What the evaluator reads from outside the expression.
///
/// The evaluator never reads the system clock or a global random source,
/// so an evaluation is reproducible for a given environment. The executor
/// builds the environment from the clock of the execution context
/// ([`ClockEnv`]); tests use [`FixedEnv`].
pub trait EvalEnv: Send + Sync {
    /// Current time: the value of `now()` and the base of `ago` and
    /// `from_now`.
    fn now(&self) -> Instant;

    /// Next 64 random bits: the source of `random()` and `uuid()`.
    fn random_u64(&self) -> u64;

    /// Local time rules for instants written without an offset; UTC when
    /// not overridden.
    fn tz(&self) -> TimeZone {
        TimeZone::UTC
    }

    /// Value of the named result `@name`: a list of records, or the value
    /// of a `let` that produced a single value.
    fn named(&self, _name: &str) -> Option<&Value> {
        None
    }

    /// Whether `name` is a field of records of `kind` that may be absent
    /// from a record, such as a lazy field; reading it gives `null` instead
    /// of `E_UNKNOWN_FIELD`.
    fn is_known_field(&self, _kind: RecordKind, _name: &str) -> bool {
        false
    }

    /// Facts about the running program; `None` in an environment that has
    /// none, where `pid()` and the like end with `E_UNSUPPORTED`.
    fn facts(&self) -> Option<&dyn RunFacts> {
        None
    }
}

/// Seeded source of random numbers, safe to share between threads.
///
/// # Examples
///
/// ```rust
/// use nurt_types::RandomSource;
///
/// let first = RandomSource::with_seed(7);
/// let second = RandomSource::with_seed(7);
/// assert_eq!(first.next_u64(), second.next_u64());
/// ```
#[derive(Debug)]
pub struct RandomSource(Mutex<fastrand::Rng>);

impl RandomSource {
    /// Source seeded from the entropy of the process.
    #[must_use]
    pub fn new() -> Self {
        Self(Mutex::new(fastrand::Rng::new()))
    }

    /// Source with a fixed seed: the same seed gives the same sequence.
    #[must_use]
    pub fn with_seed(seed: u64) -> Self {
        Self(Mutex::new(fastrand::Rng::with_seed(seed)))
    }

    /// Next 64 random bits.
    #[must_use]
    pub fn next_u64(&self) -> u64 {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .u64(..)
    }
}

impl Default for RandomSource {
    /// Creates the default environment.
    fn default() -> Self {
        Self::new()
    }
}

/// Instant of a wall-clock reading, limited to the range of [`Instant`].
#[must_use]
pub fn instant_from_wall(time: WallTime) -> Instant {
    let nanos = time
        .unix_nanos()
        .clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    Instant::from_unix_nanos(i64::try_from(nanos).unwrap_or_default())
}

/// Environment over a [`Clock`] and a shared [`RandomSource`], as built by
/// the executor for each evaluation.
pub struct ClockEnv<'a> {
    clock: &'a dyn Clock,
    random: &'a RandomSource,
    tz: TimeZone,
    names: Option<&'a Fields>,
    facts: Option<&'a dyn RunFacts>,
}

impl<'a> ClockEnv<'a> {
    /// Environment reading time from `clock` and random numbers from
    /// `random`, with UTC and no named results.
    #[must_use]
    pub fn new(clock: &'a dyn Clock, random: &'a RandomSource) -> Self {
        Self {
            clock,
            random,
            tz: TimeZone::UTC,
            names: None,
            facts: None,
        }
    }

    /// Sets the local time rules.
    #[must_use]
    pub fn with_tz(mut self, tz: TimeZone) -> Self {
        self.tz = tz;
        self
    }

    /// Sets the named results, by name without `@`.
    #[must_use]
    pub fn with_names(mut self, names: &'a Fields) -> Self {
        self.names = Some(names);
        self
    }

    /// Sets the facts about the running program.
    #[must_use]
    pub fn with_facts(mut self, facts: Option<&'a dyn RunFacts>) -> Self {
        self.facts = facts;
        self
    }
}

impl fmt::Debug for ClockEnv<'_> {
    /// Writes the debug form of the environment.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClockEnv")
            .field("tz", &self.tz)
            .field("names", &self.names)
            .finish_non_exhaustive()
    }
}

impl EvalEnv for ClockEnv<'_> {
    /// Returns the current instant of the clock.
    fn now(&self) -> Instant {
        instant_from_wall(self.clock.now())
    }

    /// Returns the next random number.
    fn random_u64(&self) -> u64 {
        self.random.next_u64()
    }

    /// Returns the time zone.
    fn tz(&self) -> TimeZone {
        self.tz.clone()
    }

    /// Returns the value of the named reference, if it exists.
    fn named(&self, name: &str) -> Option<&Value> {
        self.names.and_then(|names| names.get(name))
    }

    /// Returns the facts of the process, if available.
    fn facts(&self) -> Option<&dyn RunFacts> {
        self.facts
    }

    /// Reports whether the field is declared for the kind of record.
    fn is_known_field(&self, kind: RecordKind, name: &str) -> bool {
        nurt_contracts::record::TypedRecord::is_declared_field(kind, name)
    }
}

/// Environment with a fixed time, a seeded random source and explicit named
/// results, for tests and for evaluations that must be reproducible.
///
/// # Examples
///
/// ```rust
/// use nurt_contracts::value::{Instant, Value};
/// use nurt_types::{EvalEnv, FixedEnv};
///
/// let env = FixedEnv::new(Instant::UNIX_EPOCH, 42).with_name("limit", Value::Int(10));
/// assert_eq!(env.now(), Instant::UNIX_EPOCH);
/// assert_eq!(env.named("limit"), Some(&Value::Int(10)));
/// ```
#[derive(Debug)]
pub struct FixedEnv {
    now: Instant,
    random: RandomSource,
    tz: TimeZone,
    names: Fields,
    known_fields: Vec<(RecordKind, String)>,
    facts: Option<FixedFacts>,
}

impl FixedEnv {
    /// Environment at the instant `now` with random numbers from `seed`,
    /// in UTC.
    #[must_use]
    pub fn new(now: Instant, seed: u64) -> Self {
        Self {
            now,
            random: RandomSource::with_seed(seed),
            tz: TimeZone::UTC,
            names: Fields::new(),
            known_fields: Vec::new(),
            facts: None,
        }
    }

    /// Sets the local time rules.
    #[must_use]
    pub fn with_tz(mut self, tz: TimeZone) -> Self {
        self.tz = tz;
        self
    }

    /// Adds the named result `@name`.
    #[must_use]
    pub fn with_name(mut self, name: &str, value: Value) -> Self {
        self.names.insert(name.to_owned(), value);
        self
    }

    /// Declares `name` a field of `kind` that may be absent.
    #[must_use]
    pub fn with_known_field(mut self, kind: RecordKind, name: &str) -> Self {
        self.known_fields.push((kind, name.to_owned()));
        self
    }

    /// Sets the facts about the running program.
    #[must_use]
    pub fn with_facts(mut self, facts: FixedFacts) -> Self {
        self.facts = Some(facts);
        self
    }
}

impl EvalEnv for FixedEnv {
    /// Returns the fixed current instant.
    fn now(&self) -> Instant {
        self.now
    }

    /// Returns the next random number.
    fn random_u64(&self) -> u64 {
        self.random.next_u64()
    }

    /// Returns the time zone.
    fn tz(&self) -> TimeZone {
        self.tz.clone()
    }

    /// Returns the value of the named reference, if it exists.
    fn named(&self, name: &str) -> Option<&Value> {
        self.names.get(name)
    }

    /// Reports whether the field is among the known fields of the kind of record.
    fn is_known_field(&self, kind: RecordKind, name: &str) -> bool {
        self.known_fields
            .iter()
            .any(|(known_kind, known_name)| *known_kind == kind && known_name == name)
    }

    /// Returns the facts of the process, if available.
    fn facts(&self) -> Option<&dyn RunFacts> {
        self.facts.as_ref().map(|facts| facts as &dyn RunFacts)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
