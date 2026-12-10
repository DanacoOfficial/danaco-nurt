// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::stage
// Responsibility:   Stage implementation interface, record streams and execution context.
// Dependencies:     indexmap, schemars, serde
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Stage implementation interface, record streams and execution context.
//!
//! Every command of the language, built in or supplied by an extension, is
//! implemented through [`StageImpl`]. The executor drives a pipeline in fixed
//! execution steps ([`ExecStep`]); the phase that the binder assigned to a
//! bound stage selects the interface the executor calls:
//!
//! | Bound phase | Step | Interface | World access |
//! |---|---|---|---|
//! | `source`, `transform` | read (2) | [`ReadStage::execute`] | reads only |
//! | `check` | check (3) | [`ReadStage::execute`] | none; failure changes nothing |
//! | `mutate`, `run` | plan (4) | [`EffectStage::plan`] | reads only; `preview` stops here |
//! | `mutate`, `run` | apply (5) | [`EffectStage::apply`] | changes through [`MutationTx`] only |
//! | `after` | after (5a) | [`ReadStage::execute`] | none; reads the records of the effect |
//! | `verify` | verify (6) | executor | rolls the effect back on failure |
//!
//! Static checks ([`StageImpl::check`]) run after binding and before any
//! step, without access to the world.
//!
//! Records flow lazily: a [`RecordStream`] is pulled by the next stage, so a
//! pipeline never holds the whole input in memory unless a stage needs it
//! (for example `sort`), and then only within [`Limits::max_records`].
//! Cancellation ([`CancelToken`]) and the deadline of the program are checked
//! through [`ExecCtx::checkpoint`]. Progress and the output of launched
//! programs are reported as [`Event`]s through an [`EventSink`].
//!
//! The interface is synchronous and object safe: stages are held as
//! `Arc<dyn StageImpl>` and every interface is `Send + Sync`.

use std::any::{Any, TypeId};
use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant as StdInstant};

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::bound::{BoundExpr, BoundPipeline};
use crate::config::Config;
use crate::env::{Clock, Host};
use crate::envelope::RequestOptions;
use crate::error::{Error, ErrorCode, Result};
use crate::fs::Fs;
use crate::log::{LogStore, MutationTx};
use crate::kinds::{EffectKind, Implementation};
use crate::report::{Change, IrreversibleEntry, NotableEntry, ReportStatus};
use crate::services::{CodeService, DocService, FileListService, ProcessHost, Services};
use crate::spec::StageSpec;
use crate::value::{self, Record, RecordKind, Value};

/// Builds the error of a broken contract.
fn contract_error(code: ErrorCode, message: impl Into<String>) -> Error {
    Error::new(code, message)
}

/// Locks the mutex and recovers from poisoning.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Execution step of a program, in execution order.
///
/// The same type as the stage of an error position ([`crate::error::Stage`]):
/// the serialized form is the step number `"0"` to `"7"`, with `"5a"` for the
/// steps after the effect.
///
/// ```
/// use nurt_contracts::stage::ExecStep;
///
/// assert_eq!(ExecStep::After.as_str(), "5a");
/// assert!(ExecStep::Plan < ExecStep::Apply);
/// assert!(ExecStep::Apply.changes_world());
/// ```
pub type ExecStep = crate::error::Stage;

/// Why an execution was cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CancelReason {
    /// The caller cancelled the execution (`E_CANCELLED`).
    Requested,
    /// The time limit of the program elapsed (`E_TIMEOUT`).
    Timeout,
    /// A resource limit of the tool was reached (`E_LIMIT`).
    Limit,
    /// The engine is shutting down (`E_CANCELLED`).
    Shutdown,
    /// The terminal of the console closed or the session ended: `SIGHUP`, or
    /// the closing of the console window on Windows (`E_CANCELLED`).
    Hangup,
}

impl CancelReason {
    /// Error code reported for this reason.
    #[must_use]
    pub fn error_code(self) -> ErrorCode {
        match self {
            Self::Requested | Self::Shutdown | Self::Hangup => ErrorCode::Cancelled,
            Self::Timeout => ErrorCode::Timeout,
            Self::Limit => ErrorCode::Limit,
        }
    }

    /// Error reported to the caller for this reason.
    #[must_use]
    pub fn to_error(self) -> Error {
        let message = match self {
            Self::Requested => "the execution was cancelled",
            Self::Timeout => "the time limit of the program elapsed",
            Self::Limit => "a resource limit was reached",
            Self::Shutdown => "the engine is shutting down",
            Self::Hangup => "the terminal of the console closed",
        };
        contract_error(self.error_code(), message)
    }
}

struct CancelState {
    cancelled: AtomicBool,
    reason: Mutex<Option<CancelReason>>,
    wake: Condvar,
    children: Mutex<Vec<Weak<CancelState>>>,
}

impl CancelState {
    /// Creates the token that is not cancelled.
    fn new() -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            reason: Mutex::new(None),
            wake: Condvar::new(),
            children: Mutex::new(Vec::new()),
        }
    }

    /// Cancels the token with the reason.
    fn cancel(&self, reason: CancelReason) {
        {
            let mut current = lock(&self.reason);
            if current.is_some() {
                return;
            }
            *current = Some(reason);
            self.cancelled.store(true, Ordering::Release);
            self.wake.notify_all();
        }
        let children: Vec<Arc<CancelState>> = lock(&self.children)
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for child in children {
            child.cancel(reason);
        }
    }
}

/// Cooperative cancellation shared by all stages of one execution.
///
/// Cloning a token shares it. [`child`](CancelToken::child) creates a token
/// that is cancelled together with its parent but can also be cancelled on
/// its own, for example for one background job. The first reason wins.
///
/// ```
/// use nurt_contracts::stage::{CancelReason, CancelToken};
///
/// let root = CancelToken::new();
/// let job = root.child();
/// job.cancel(CancelReason::Limit);
/// assert!(job.is_cancelled());
/// assert!(!root.is_cancelled());
///
/// let other = root.child();
/// root.cancel(CancelReason::Requested);
/// assert_eq!(other.reason(), Some(CancelReason::Requested));
/// assert_eq!(job.reason(), Some(CancelReason::Limit));
/// ```
#[derive(Clone)]
pub struct CancelToken {
    state: Arc<CancelState>,
}

impl CancelToken {
    /// Creates a token that is not cancelled.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: Arc::new(CancelState::new()),
        }
    }

    /// Creates a token cancelled together with this one.
    #[must_use]
    pub fn child(&self) -> Self {
        let child = Self::new();
        {
            let mut children = lock(&self.state.children);
            children.retain(|weak| weak.strong_count() > 0);
            children.push(Arc::downgrade(&child.state));
        }
        if let Some(reason) = self.reason() {
            child.cancel(reason);
        }
        child
    }

    /// Cancels the token and all its children. Has no effect when the token
    /// is already cancelled.
    pub fn cancel(&self, reason: CancelReason) {
        self.state.cancel(reason);
    }

    /// Returns `true` once the token is cancelled.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.state.cancelled.load(Ordering::Acquire)
    }

    /// Reason of the cancellation, once cancelled.
    #[must_use]
    pub fn reason(&self) -> Option<CancelReason> {
        *lock(&self.state.reason)
    }

    /// Checks whether the token is cancelled.
    ///
    /// # Errors
    ///
    /// Fails with the error of the cancellation reason
    /// ([`CancelReason::to_error`]) once the token is cancelled.
    pub fn check(&self) -> Result<()> {
        match self.reason() {
            Some(reason) => Err(reason.to_error()),
            None => Ok(()),
        }
    }

    /// Blocks the calling thread for no longer than `timeout` of real time.
    ///
    /// The thread wakes up as soon as the token is cancelled. Returns the
    /// reason when the token is cancelled, `None` when the time elapsed.
    /// Production clocks implement [`Clock::sleep`] with this method; virtual
    /// clocks do not block.
    #[must_use]
    pub fn wait_timeout(&self, timeout: Duration) -> Option<CancelReason> {
        let deadline = StdInstant::now().checked_add(timeout);
        let mut reason = lock(&self.state.reason);
        loop {
            if let Some(reason) = *reason {
                return Some(reason);
            }
            let remaining = match deadline {
                Some(deadline) => deadline.saturating_duration_since(StdInstant::now()),
                None => Duration::MAX,
            };
            if remaining.is_zero() {
                return None;
            }
            let (guard, _) = self
                .state
                .wake
                .wait_timeout(reason, remaining)
                .unwrap_or_else(PoisonError::into_inner);
            reason = guard;
        }
    }
}

impl Default for CancelToken {
    /// Creates the default value.
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for CancelToken {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CancelToken")
            .field("reason", &self.reason())
            .finish()
    }
}

/// Lazy stream of records passed between stages.
///
/// A stream yields `Ok(record)` items until it ends. An `Err` item ends the
/// program; streams yield nothing after their first error. Items skipped
/// without an error (for example unreadable entries during a listing) are
/// reported with [`ExecCtx::note`].
///
/// ```
/// use nurt_contracts::stage::RecordStream;
///
/// let stream = RecordStream::empty();
/// assert_eq!(stream.count(), 0);
/// ```
pub struct RecordStream<'a> {
    inner: Box<dyn Iterator<Item = Result<Record>> + Send + 'a>,
}

impl<'a> RecordStream<'a> {
    /// Wraps an iterator of records.
    pub fn new<I>(iter: I) -> Self
    where
        I: Iterator<Item = Result<Record>> + Send + 'a,
    {
        Self {
            inner: Box::new(iter),
        }
    }

    /// A stream without records.
    #[must_use]
    pub fn empty() -> Self {
        Self::new(std::iter::empty())
    }

    /// A stream of one record.
    #[must_use]
    pub fn once(record: Record) -> Self {
        Self::new(std::iter::once(Ok(record)))
    }

    /// A stream over records held in memory.
    #[must_use]
    pub fn from_records(records: Vec<Record>) -> Self {
        Self::new(records.into_iter().map(Ok))
    }

    /// A stream that fails with `error` when pulled.
    #[must_use]
    pub fn failed(error: Error) -> Self {
        Self::new(std::iter::once(Err(error)))
    }

    /// Wraps the stream so that every pull first calls
    /// [`ExecCtx::checkpoint`]; after the first error the stream ends.
    #[must_use]
    pub fn checked(self, ctx: &'a ExecCtx) -> Self {
        Self::new(Checked {
            inner: self,
            ctx,
            done: false,
        })
    }

    /// Collects the whole stream into memory.
    ///
    /// Stages that must see all records before producing output (`sort`,
    /// `last`, `group`) use this with [`Limits::max_records`].
    ///
    /// # Errors
    ///
    /// Fails with `E_LIMIT` when the stream holds more than `max` records,
    /// and with the first error item of the stream.
    pub fn collect_bounded(self, max: u64) -> Result<Vec<Record>> {
        let mut records = Vec::new();
        for item in self {
            let record = item?;
            if u64::try_from(records.len()).unwrap_or(u64::MAX) >= max {
                return Err(contract_error(
                    ErrorCode::Limit,
                    format!("the stream holds more than {max} records"),
                ));
            }
            records.push(record);
        }
        Ok(records)
    }
}

impl Iterator for RecordStream<'_> {
    type Item = Result<Record>;

    /// Returns the next item.
    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next()
    }

    /// Returns the bounds of the number of remaining items.
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl fmt::Debug for RecordStream<'_> {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RecordStream")
            .field("size_hint", &self.inner.size_hint())
            .finish_non_exhaustive()
    }
}

struct Checked<'a> {
    inner: RecordStream<'a>,
    ctx: &'a ExecCtx,
    done: bool,
}

impl Iterator for Checked<'_> {
    type Item = Result<Record>;

    /// Returns the next record of the stream.
    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        if let Err(error) = self.ctx.checkpoint() {
            self.done = true;
            return Some(Err(error));
        }
        let item = self.inner.next();
        if !matches!(item, Some(Ok(_))) {
            self.done = true;
        }
        item
    }
}

/// Order of a stream known to its producer.
///
/// A stage that produces records in a known order declares it so that a
/// following `sort` by the same keys does not collect the stream.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct StreamOrder {
    /// Sort keys, the primary key first.
    pub keys: Vec<OrderKey>,
}

/// One key of a [`StreamOrder`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OrderKey {
    /// Field name.
    pub field: String,
    /// Descending order.
    pub descending: bool,
}

/// Presentation hint for the text renderer. The JSON form of the result is
/// not affected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum RenderHint {
    /// Records are entries in depth-first order with a `depth` field; the
    /// renderer draws a tree.
    Tree,
    /// As [`RenderHint::Tree`], with directory size totals.
    Sizes,
}

/// Data passed between stages.
#[derive(Debug)]
#[non_exhaustive]
pub enum StageData<'a> {
    /// No data: the stage starts the pipeline.
    None,
    /// A stream of records.
    Records(RecordStream<'a>),
    /// A single value, for example the result of `count`.
    Value(Value),
}

/// Input of a stage: the output of the previous stage.
#[derive(Debug)]
pub struct StageInput<'a> {
    /// Data.
    pub data: StageData<'a>,
    /// Header record that describes the whole stream, for example the
    /// `test_run` record in front of `test_result` records.
    pub header: Option<Record>,
    /// Order of the stream known to its producer.
    pub order: Option<StreamOrder>,
    /// Presentation hint of the producer.
    pub render: Option<RenderHint>,
}

impl<'a> StageInput<'a> {
    /// Input of a source stage.
    #[must_use]
    pub fn none() -> Self {
        Self {
            data: StageData::None,
            header: None,
            order: None,
            render: None,
        }
    }

    /// Input from a stream of records.
    #[must_use]
    pub fn records(stream: RecordStream<'a>) -> Self {
        Self {
            data: StageData::Records(stream),
            ..Self::none()
        }
    }

    /// Input from a single value.
    #[must_use]
    pub fn value(value: Value) -> Self {
        Self {
            data: StageData::Value(value),
            ..Self::none()
        }
    }

    /// Returns `true` when there is no input.
    #[must_use]
    pub fn is_none(&self) -> bool {
        matches!(self.data, StageData::None)
    }

    /// The input records.
    ///
    /// # Errors
    ///
    /// Fails with `E_TYPE` when the input is not a record stream.
    pub fn into_records(self) -> Result<RecordStream<'a>> {
        match self.data {
            StageData::Records(stream) => Ok(stream),
            StageData::None => Err(contract_error(
                ErrorCode::Type,
                "the stage needs input records",
            )),
            StageData::Value(_) => Err(contract_error(
                ErrorCode::Type,
                "the stage needs input records, not a single value",
            )),
        }
    }

    /// Transforms the input records and keeps the header, order and
    /// presentation hint.
    ///
    /// # Errors
    ///
    /// Fails with `E_TYPE` when the input is not a record stream.
    pub fn map_records<F>(self, transform: F) -> Result<StageOutput<'a>>
    where
        F: FnOnce(RecordStream<'a>) -> RecordStream<'a>,
    {
        let header = self.header;
        let order = self.order;
        let render = self.render;
        let stream = Self {
            data: self.data,
            header: None,
            order: None,
            render: None,
        }
        .into_records()?;
        Ok(StageOutput {
            data: StageData::Records(transform(stream)),
            header,
            order,
            render,
        })
    }
}

impl<'a> From<StageOutput<'a>> for StageInput<'a> {
    /// Converts the output of a stage into the result.
    fn from(output: StageOutput<'a>) -> Self {
        Self {
            data: output.data,
            header: output.header,
            order: output.order,
            render: output.render,
        }
    }
}

/// Output of a stage.
#[derive(Debug)]
pub struct StageOutput<'a> {
    /// Data.
    pub data: StageData<'a>,
    /// Header record that describes the whole stream.
    pub header: Option<Record>,
    /// Order of the stream, when known.
    pub order: Option<StreamOrder>,
    /// Presentation hint.
    pub render: Option<RenderHint>,
}

impl<'a> StageOutput<'a> {
    /// Output without data.
    #[must_use]
    pub fn none() -> Self {
        Self {
            data: StageData::None,
            header: None,
            order: None,
            render: None,
        }
    }

    /// Output of a stream of records.
    #[must_use]
    pub fn records(stream: RecordStream<'a>) -> Self {
        Self {
            data: StageData::Records(stream),
            ..Self::none()
        }
    }

    /// Output of a single value.
    #[must_use]
    pub fn value(value: Value) -> Self {
        Self {
            data: StageData::Value(value),
            ..Self::none()
        }
    }

    /// Sets the header record.
    #[must_use]
    pub fn with_header(mut self, header: Record) -> Self {
        self.header = Some(header);
        self
    }

    /// Declares the order of the stream.
    #[must_use]
    pub fn with_order(mut self, order: StreamOrder) -> Self {
        self.order = Some(order);
        self
    }

    /// Sets the presentation hint.
    #[must_use]
    pub fn with_render(mut self, render: RenderHint) -> Self {
        self.render = Some(render);
        self
    }
}

/// Value of one bound argument as seen by a stage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
#[non_exhaustive]
pub enum ArgValue {
    /// The parameter has no value and no default.
    Absent,
    /// A value known before the stage runs: a literal, a default, or a
    /// reference to a named result already computed.
    Value(Value),
    /// An expression evaluated per input record (`ƒ` parameters), through
    /// [`ExecCtx::evaluator`].
    Expr(BoundExpr),
    /// A pipeline argument (for example `verify` or `write from:`), run
    /// through [`ExecCtx::pipelines`].
    Pipeline(BoundPipeline),
}

/// Bound arguments of one stage, in signature order.
///
/// The executor builds them from the bound stage: every parameter of the
/// signature is present, defaults are explicit, constant expressions and
/// references to named results are already evaluated.
///
/// ```
/// use nurt_contracts::stage::{ArgValue, BoundArgs};
///
/// let args = BoundArgs::new("list").with("path", ArgValue::Absent, false);
/// assert_eq!(args.command(), "list");
/// assert!(!args.is_given("path"));
/// ```
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
pub struct BoundArgs {
    command: String,
    values: IndexMap<String, ArgValue>,
    defaulted: BTreeSet<String>,
}

impl BoundArgs {
    /// Creates empty arguments of `command`.
    #[must_use]
    pub fn new(command: impl Into<String>) -> Self {
        Self {
            command: command.into(),
            values: IndexMap::new(),
            defaulted: BTreeSet::new(),
        }
    }

    /// Adds an argument; `defaulted` marks a value inserted by the binder.
    #[must_use]
    pub fn with(mut self, name: impl Into<String>, value: ArgValue, defaulted: bool) -> Self {
        self.insert(name, value, defaulted);
        self
    }

    /// Adds or replaces an argument.
    pub fn insert(&mut self, name: impl Into<String>, value: ArgValue, defaulted: bool) {
        let name = name.into();
        if defaulted {
            self.defaulted.insert(name.clone());
        } else {
            self.defaulted.remove(&name);
        }
        self.values.insert(name, value);
    }

    /// Full name of the command.
    #[must_use]
    pub fn command(&self) -> &str {
        &self.command
    }

    /// Parameter names in signature order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.values.keys().map(String::as_str)
    }

    /// Argument of a parameter.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&ArgValue> {
        self.values.get(name)
    }

    /// Returns `true` when the program gave the parameter a value.
    #[must_use]
    pub fn is_given(&self, name: &str) -> bool {
        !self.defaulted.contains(name)
            && self
                .values
                .get(name)
                .is_some_and(|value| !matches!(value, ArgValue::Absent))
    }

    /// Returns `true` when the binder inserted the default value.
    #[must_use]
    pub fn is_defaulted(&self, name: &str) -> bool {
        self.defaulted.contains(name)
    }

    /// Value known before the stage runs.
    #[must_use]
    pub fn value(&self, name: &str) -> Option<&Value> {
        match self.values.get(name) {
            Some(ArgValue::Value(value)) => Some(value),
            _ => None,
        }
    }

    /// Per-record expression.
    #[must_use]
    pub fn expr(&self, name: &str) -> Option<&BoundExpr> {
        match self.values.get(name) {
            Some(ArgValue::Expr(expr)) => Some(expr),
            _ => None,
        }
    }

    /// Pipeline argument.
    #[must_use]
    pub fn pipeline(&self, name: &str) -> Option<&BoundPipeline> {
        match self.values.get(name) {
            Some(ArgValue::Pipeline(pipeline)) => Some(pipeline),
            _ => None,
        }
    }

    /// Value that must be present.
    ///
    /// # Errors
    ///
    /// Fails with `E_MISSING_PARAM` when the parameter has no value known
    /// before the stage runs.
    pub fn require(&self, name: &str) -> Result<&Value> {
        self.value(name).ok_or_else(|| {
            contract_error(
                ErrorCode::MissingParam,
                format!("`{}` needs a value for `{name}`", self.command),
            )
        })
    }

    /// Integer value.
    ///
    /// # Errors
    ///
    /// Fails with `E_TYPE` when the value has another type.
    pub fn int(&self, name: &str) -> Result<Option<i64>> {
        match self.value(name) {
            None => Ok(None),
            Some(Value::Int(number)) => Ok(Some(*number)),
            Some(_) => Err(self.type_error(name, "int")),
        }
    }

    /// Boolean value.
    ///
    /// # Errors
    ///
    /// Fails with `E_TYPE` when the value has another type.
    pub fn bool(&self, name: &str) -> Result<Option<bool>> {
        match self.value(name) {
            None => Ok(None),
            Some(Value::Bool(flag)) => Ok(Some(*flag)),
            Some(_) => Err(self.type_error(name, "bool")),
        }
    }

    /// Text value. A word of an enumeration (`kind: programs`, or the default
    /// that the catalog gives) is text as well: a parameter that lists its
    /// values reads the same whether the call writes the word bare or quoted.
    ///
    /// # Errors
    ///
    /// Fails with `E_TYPE` when the value has another type.
    pub fn text(&self, name: &str) -> Result<Option<&str>> {
        match self.value(name) {
            None => Ok(None),
            Some(Value::Text(text) | Value::Enum(text)) => Ok(Some(text.as_str())),
            Some(_) => Err(self.type_error(name, "text")),
        }
    }

    /// Value for one input record.
    ///
    /// Constant values are returned as they are; per-record expressions are
    /// evaluated on `record`.
    ///
    /// # Errors
    ///
    /// Fails with `E_TYPE` for a pipeline argument, with `E_STAGE_FAILED`
    /// when the context has no evaluator, and with the error of the
    /// evaluation.
    pub fn eval(
        &self,
        name: &str,
        record: Option<&Record>,
        ctx: &ExecCtx,
    ) -> Result<Option<Value>> {
        match self.values.get(name) {
            None | Some(ArgValue::Absent) => Ok(None),
            Some(ArgValue::Value(value)) => Ok(Some(value.clone())),
            Some(ArgValue::Expr(expr)) => ctx.evaluator()?.eval(expr, record, ctx).map(Some),
            Some(ArgValue::Pipeline(_)) => Err(self.type_error(name, "value")),
        }
    }

    /// Builds the error of an argument of a wrong type.
    fn type_error(&self, name: &str, expected: &str) -> Error {
        contract_error(
            ErrorCode::Type,
            format!("`{}` expects {expected} for `{name}`", self.command),
        )
    }
}

/// Record kinds a stage implementation accepts as input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", content = "records", rename_all = "snake_case")]
#[non_exhaustive]
pub enum InputKinds {
    /// The implementation is a source only.
    None,
    /// Any record kind.
    Any,
    /// The listed record kinds.
    Only(Vec<RecordKind>),
}

impl InputKinds {
    /// Returns `true` when records of `kind` are accepted.
    #[must_use]
    pub fn accepts(&self, kind: RecordKind) -> bool {
        match self {
            Self::None => false,
            Self::Any => true,
            Self::Only(kinds) => kinds.contains(&kind),
        }
    }
}

/// Identity of a stage implementation, used by the registry.
///
/// One command may have several implementations, each for other input record
/// kinds and possibly from other crates; the registry selects the
/// implementation by command and input record kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StageDescriptor {
    /// Full command name, as in the catalog.
    pub command: String,
    /// The implementation can start a pipeline (source form).
    pub source: bool,
    /// Record kinds accepted in the stage form.
    pub input: InputKinds,
}

/// Network endpoint a stage will contact, reported by the static check so
/// that an embedding application can apply its own rules before execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NetworkTarget {
    /// Scheme, for example `"https"` or `"ssh"`.
    pub scheme: String,
    /// Host name or address as written.
    pub host: String,
    /// Port, when known.
    pub port: Option<u16>,
    /// Full address, when the stage has one.
    pub url: Option<String>,
}

/// External program a stage will start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExternalProgram {
    /// Program as written or as resolved.
    pub program: String,
    /// Why the stage uses an external program.
    pub implementation: Implementation,
}

/// Facts found by the static check of a stage, before any step runs.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
pub struct StaticInfo {
    /// The stage blocks the call by waiting.
    pub waits: bool,
    /// Network endpoints the stage will contact.
    pub network: Vec<NetworkTarget>,
    /// External programs the stage will start.
    pub programs: Vec<ExternalProgram>,
    /// Paths the stage names in its arguments.
    pub paths: Vec<String>,
    /// Further facts specific to the command, by name.
    pub details: IndexMap<String, Value>,
}

/// Context of the static check: no access to the world.
#[derive(Clone, Copy)]
pub struct CheckCtx<'a> {
    spec: &'a StageSpec,
    host: &'a dyn Host,
    config: &'a Config,
}

impl<'a> CheckCtx<'a> {
    /// Creates a check context.
    #[must_use]
    pub fn new(spec: &'a StageSpec, host: &'a dyn Host, config: &'a Config) -> Self {
        Self { spec, host, config }
    }

    /// Catalog specification of the command.
    #[must_use]
    pub fn spec(&self) -> &'a StageSpec {
        self.spec
    }

    /// Host facts.
    #[must_use]
    pub fn host(&self) -> &'a dyn Host {
        self.host
    }

    /// Effective configuration.
    #[must_use]
    pub fn config(&self) -> &'a Config {
        self.config
    }
}

impl fmt::Debug for CheckCtx<'_> {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CheckCtx").finish_non_exhaustive()
    }
}

/// A command implementation.
///
/// An implementation provides [`ReadStage`], [`EffectStage`] or both; the
/// executor selects the interface by the phase of the bound stage. A command
/// whose effect depends on its arguments (an action that only reads, another
/// that changes) provides both.
pub trait StageImpl: Send + Sync {
    /// Identity used by the registry.
    fn descriptor(&self) -> StageDescriptor;

    /// Checks the bound arguments beyond the catalog types and reports
    /// static facts.
    ///
    /// Runs after binding, before any step, without access to the world. The
    /// default accepts the arguments and reports nothing.
    ///
    /// # Errors
    ///
    /// Fails with the error that rejects the program, usually `E_TYPE` or
    /// `E_MISSING_PARAM` with the parameter concerned.
    fn check(&self, _args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        Ok(StaticInfo::default())
    }

    /// The read interface, for the phases `source`, `transform`, `check` and
    /// `after`.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        None
    }

    /// The effect interface, for the phases `mutate` and `run`.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        None
    }
}

/// Destination of the stage implementations supplied by a command crate.
///
/// Every command crate exposes one function of the form
/// `pub fn register(registrar: &mut dyn StageRegistrar) -> Result<()>` that
/// adds all its implementations. Registration does not depend on the order
/// in which command crates and extensions are registered: the registry of
/// the engine accepts an implementation of a command that is not in the
/// catalog yet and checks every implementation against the catalog in a
/// separate validation step after all registrations. A vector collects
/// implementations without checks.
///
/// ```
/// use std::sync::Arc;
/// use nurt_contracts::error::Result;
/// use nurt_contracts::stage::{InputKinds, StageDescriptor, StageImpl, StageRegistrar};
///
/// struct Hello;
///
/// impl StageImpl for Hello {
///     fn descriptor(&self) -> StageDescriptor {
///         StageDescriptor {
///             command: "hello".to_owned(),
///             source: true,
///             input: InputKinds::None,
///         }
///     }
/// }
///
/// fn register(registrar: &mut dyn StageRegistrar) -> Result<()> {
///     registrar.register(Arc::new(Hello))
/// }
///
/// let mut stages: Vec<Arc<dyn StageImpl>> = Vec::new();
/// assert!(register(&mut stages).is_ok());
/// assert_eq!(stages[0].descriptor().command, "hello");
/// ```
pub trait StageRegistrar {
    /// Adds an implementation described by its
    /// [`descriptor`](StageImpl::descriptor).
    ///
    /// An implementation of a command that is missing from the catalog, or
    /// that accepts record kinds the catalog does not declare for the
    /// command, is reported by the validation step of the registry, not by
    /// this method.
    ///
    /// # Errors
    ///
    /// Fails when the implementation cannot be added; the registry of the
    /// engine fails with `E_CATALOG` when another implementation of the same
    /// command already accepts one of the input kinds or already is a
    /// source. A registrar that checks implementations as they arrive may
    /// fail with `E_UNKNOWN_COMMAND` or `E_TYPE`.
    fn register(&mut self, stage: Arc<dyn StageImpl>) -> Result<()>;
}

impl StageRegistrar for Vec<Arc<dyn StageImpl>> {
    /// Registers the stage.
    fn register(&mut self, stage: Arc<dyn StageImpl>) -> Result<()> {
        self.push(stage);
        Ok(())
    }
}

/// A stage that reads the world or transforms records and never changes the
/// world.
pub trait ReadStage: Send + Sync {
    /// Produces the output of the stage.
    ///
    /// The output stream may be lazy and borrow the arguments, the input and
    /// the context. Long loops call [`ExecCtx::checkpoint`] or wrap their
    /// stream with [`RecordStream::checked`].
    ///
    /// # Errors
    ///
    /// Fails with the error that ends the program before the first record;
    /// later errors are items of the output stream.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>>;
}

/// The effect stage of a pipeline: a change, an external action or a
/// launched program.
///
/// The same [`EffectPlan`] serves the preview and the execution, so the
/// targets shown by a preview are the targets changed by the execution.
pub trait EffectStage: Send + Sync {
    /// Computes the targets and the planned effect without changing the
    /// world.
    ///
    /// The stage consumes its input here and records the entity tag of every
    /// target as read. Read-only access, including read-only network
    /// requests needed to compute the plan, is allowed; nothing may be
    /// created, changed, sent or started. With `preview` the execution ends
    /// after this step.
    ///
    /// # Errors
    ///
    /// Fails with the error that ends the program; the world is unchanged.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan>;

    /// Performs the planned effect through the transaction.
    ///
    /// Every change of user data goes through `tx`: the stage declares and
    /// preserves all targets before the first change, then applies the
    /// changes; the log checks entity tags. The executor admits the
    /// operation, opens the transaction before this call and commits or rolls
    /// it back after it; the stage never commits. Effects outside the file
    /// system are marked irreversible on `tx`. The output holds the records
    /// of the effect (`effect`, `exec`, `job`, …) read by the stages after
    /// the effect; it cannot borrow the transaction.
    ///
    /// # Errors
    ///
    /// Fails with the error of the transaction (for example `E_STALE`) or of
    /// the effect; the executor then rolls the transaction back.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>>;
}

/// Planned effect of an effect stage, produced without changing the world.
pub struct EffectPlan {
    /// Planned changes, one per target, with differences, in target order.
    pub changes: Vec<Change>,
    /// Unusual effects known before execution.
    pub notable: Vec<NotableEntry>,
    /// Effects known to be irreversible before execution.
    pub irreversible: Vec<IrreversibleEntry>,
    /// Records shown by a preview when the effect has no file targets, for
    /// example the command line and directory of a program to run.
    pub preview: Vec<Record>,
    /// The operation has more than one target and is undone as a whole.
    pub bulk: bool,
    /// Paths that the effect can write besides its `changes`, when the stage
    /// states that nothing else is at stake: the rule of the zones of risk
    /// then judges the effect by these paths and by `changes` only, and not
    /// by the effect and the reversibility that the catalog gives the command
    /// (a fetch writes in one repository and changes nothing remote; a stop of
    /// a job of the own session reaches no file). `None` leaves the judgement
    /// to the catalog.
    pub reach: Option<Vec<String>>,
    state: Option<Box<dyn Any + Send>>,
}

impl EffectPlan {
    /// A plan without changes.
    #[must_use]
    pub fn new() -> Self {
        Self {
            changes: Vec::new(),
            notable: Vec::new(),
            irreversible: Vec::new(),
            preview: Vec::new(),
            bulk: false,
            reach: None,
            state: None,
        }
    }

    /// States that the effect reaches only `paths` (and its `changes`), so
    /// that the zones of risk judge it by them; see [`EffectPlan::reach`].
    #[must_use]
    pub fn confined_to<I, S>(mut self, paths: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.reach = Some(paths.into_iter().map(Into::into).collect());
        self
    }

    /// Attaches private state of the implementation, read back in
    /// [`EffectStage::apply`]. The state should hold what is needed to
    /// produce new content, not the content itself, so that large changes do
    /// not stay in memory between the steps.
    #[must_use]
    pub fn with_state<T: Any + Send>(mut self, state: T) -> Self {
        self.state = Some(Box::new(state));
        self
    }

    /// Private state, when it has type `T`.
    #[must_use]
    pub fn state<T: Any>(&self) -> Option<&T> {
        self.state.as_ref()?.downcast_ref::<T>()
    }

    /// Takes the private state out of the plan, when it has type `T`.
    pub fn take_state<T: Any>(&mut self) -> Option<T> {
        let state = self.state.take()?;
        match state.downcast::<T>() {
            Ok(state) => Some(*state),
            Err(state) => {
                self.state = Some(state);
                None
            }
        }
    }
}

impl Default for EffectPlan {
    /// Creates the default value.
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for EffectPlan {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EffectPlan")
            .field("changes", &self.changes)
            .field("notable", &self.notable)
            .field("irreversible", &self.irreversible)
            .field("preview", &self.preview)
            .field("bulk", &self.bulk)
            .field("reach", &self.reach)
            .field("state", &self.state.is_some())
            .finish()
    }
}

mod context;
pub use self::context::*;
#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
