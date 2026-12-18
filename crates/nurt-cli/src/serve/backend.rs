// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::serve::backend
// Responsibility:   Engines behind the server and the delivery of their events.
// Dependencies:     nurt_contracts, nurt_core, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Engines behind the server and the delivery of their events.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;

use nurt_contracts::ast::AstDocument;
use nurt_contracts::envelope::{Request, RequestOptions};
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::fs::AbsPath;
use nurt_contracts::log::HistoryQuery;
use nurt_contracts::report::ReportStatus;
use nurt_contracts::stage::{CancelToken, DeliveredEvent, Event, ExecFinished};
use nurt_contracts::value::Instant;
use nurt_core::{Engine, EventBody, EventListener, Lifecycle};
use serde_json::{Map, Value};

use super::call::{
    self, Call, CatalogSelection, DEFAULT_SUBJECT, PageParams, PrintParams, SpaceParams,
};
use super::protocol::{self, EVENT_METHOD, RpcError};

/// Feature of an engine whose changes are recorded in the log and can be
/// undone.
const LOG_FEATURE: &str = "log";

/// Interval at which a running request checks whether it was cancelled.
const CANCEL_POLL: Duration = Duration::from_millis(10);

/// Time after which a request that has not ended continues in the background
/// and the server answers at once with the status `running` and the call
/// `c1`; the result comes with the next answer of the session. It is longer
/// than the default `wait` of `run` (3 s), so that a plain program becomes a
/// job of its own first. A preview and a cancelled request are waited for.
const BACKGROUND_AFTER: Duration = Duration::from_millis(3_500);

/// What `initialize` reports about an engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Summary {
    pub(crate) version: String,
    /// Version of the C interface built into the server, when it has one.
    pub(crate) abi: Option<u32>,
    pub(crate) features: Vec<String>,
    /// Command groups whose services the engine provides.
    pub(crate) groups: Vec<String>,
}

/// Cancellation, session and event delivery of one request.
pub(crate) struct CallContext<'a> {
    pub(crate) cancel: &'a CancelToken,
    pub(crate) events: &'a Arc<Events>,
    /// Session given in `initialize`, used by requests without their own.
    pub(crate) session: Option<&'a str>,
}

/// Engine answering the methods of the protocol.
pub(crate) trait Backend: Send + Sync {
    /// Version and features reported by `initialize`.
    fn summary(&self) -> Summary;

    /// Runs one call. Language errors are part of the returned result.
    fn call(&self, call: Call, context: &CallContext<'_>) -> Result<Value, RpcError>;
}

/// Sends the events of one request as `nurt/event` notifications, or drops
/// them when the client did not ask for events.
pub(crate) struct Events {
    sender: Option<Sender<Value>>,
    request: Option<String>,
    /// The client cancelled the request; a failed `exec.finished` then
    /// carries `E_CANCELLED`, which the engine event does not state.
    cancelled: AtomicBool,
}

impl Events {
    /// Events of the request `id`; `sender` is `None` when events are off.
    pub(crate) fn new(sender: Option<Sender<Value>>, id: Option<&Value>) -> Self {
        let request = id.and_then(|id| match id {
            Value::String(text) => Some(text.clone()),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        });
        Self {
            sender,
            request,
            cancelled: AtomicBool::new(false),
        }
    }

    /// Records that the client cancelled the request.
    pub(crate) fn mark_cancelled(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    /// Identifier of the request carried by its events: the `id` of the
    /// request as text.
    pub(crate) fn request(&self) -> Option<String> {
        self.request.clone()
    }

    /// Sends one delivered event.
    pub(crate) fn send(&self, event: &DeliveredEvent) {
        if let Ok(params) = serde_json::to_value(event) {
            self.send_json(params);
        }
    }

    /// Sends the notification to the client.
    fn send_json(&self, params: Value) {
        if let Some(sender) = &self.sender {
            // The receiver is gone only when the output of the server failed.
            sender
                .send(protocol::notification(EVENT_METHOD, params))
                .ok();
        }
    }
}

impl EventListener for Events {
    /// Delivers the event of the engine to the client.
    fn deliver(&self, delivered: nurt_core::DeliveredEvent) {
        if self.sender.is_none() {
            return;
        }
        let nanos = i64::try_from(delivered.time.unix_nanos()).unwrap_or(i64::MAX);
        let time = Instant::from_unix_nanos(nanos);
        let event = match delivered.body {
            EventBody::Stage(event) => event,
            EventBody::Lifecycle(Lifecycle::Finished { status, error }) => {
                let cancelled = self.cancelled.load(Ordering::Acquire)
                    && matches!(status, ReportStatus::Failed | ReportStatus::RolledBack);
                Event::ExecFinished(ExecFinished {
                    status,
                    error: error.or(cancelled.then_some(ErrorCode::Cancelled)),
                })
            }
            body => {
                // The engine reports the start without the effect class of
                // the program, so the start carries the members it has.
                let Ok(Value::Object(body)) = serde_json::to_value(&body) else {
                    return;
                };
                let mut params = Map::new();
                params.insert("seq".to_owned(), Value::from(delivered.seq));
                params.insert("time".to_owned(), Value::from(time.to_string()));
                params.insert("request".to_owned(), self.request.clone().into());
                params.extend(body);
                self.send_json(Value::Object(params));
                return;
            }
        };
        self.send(&DeliveredEvent {
            seq: delivered.seq,
            time,
            request: self.request(),
            event,
        });
    }
}

/// The engine API.
pub(crate) struct EngineBackend {
    engine: Engine,
}

impl EngineBackend {
    /// Creates the backend over the engine.
    pub(crate) fn new(engine: Engine) -> Self {
        Self { engine }
    }

    /// Runs the request.
    fn run(&self, request: &Request, context: &CallContext<'_>) -> Result<Value, RpcError> {
        let listener: Arc<dyn EventListener> = Arc::clone(context.events) as Arc<dyn EventListener>;
        let handle = self.engine.start(request, listener);
        let started = std::time::Instant::now();
        let may_continue = !request.options.preview();
        let mut cancelled = false;
        loop {
            if !cancelled && context.cancel.is_cancelled() {
                context.events.mark_cancelled();
                handle.cancel();
                cancelled = true;
            }
            if let Some(response) = handle.wait(Some(CANCEL_POLL)) {
                let response = self.engine.finish_call(request, response);
                return call::run_result(call::to_json(&response)?);
            }
            let waited = started.elapsed();
            if may_continue && !cancelled && waited >= BACKGROUND_AFTER {
                let response = self.engine.continue_in_background(request, &handle, waited);
                return call::run_result(call::to_json(&response)?);
            }
        }
    }

    /// Checks the program of the request.
    fn check(&self, request: &Request) -> Result<Value, RpcError> {
        match self.engine.check(request) {
            Ok(report) => Ok(call::merge(call::to_json(&report)?, no_diagnostics())),
            Err(error) => call::failure("check", error),
        }
    }

    /// Prints the syntax tree as text.
    fn print(&self, params: PrintParams) -> Result<Value, RpcError> {
        let ast: AstDocument = serde_json::from_value(params.ast).map_err(|error| {
            RpcError::invalid_params(format!("`ast` is not a syntax tree nurt-ast/1: {error}"))
        })?;
        let printed = self.engine.print(&ast, params.variant);
        call::answer(
            "print",
            printed.map(|text| call::member("text", text.into())),
        )
    }

    /// Returns the page of the output.
    fn page(&self, params: &PageParams, session: Option<&str>) -> Result<Value, RpcError> {
        let options = RequestOptions {
            limit: params.limit.filter(|limit| *limit > 0),
            session: session.map(str::to_owned),
            ..RequestOptions::default()
        };
        call::to_json(&self.engine.page(&params.cursor, &options))
    }

    /// Returns the catalog of the selection.
    fn catalog(&self, what: &Value) -> Result<Value, RpcError> {
        let selection = CatalogSelection::from_value(what)?;
        call::answer("catalog", self.engine.catalog_query(&selection.query()))
    }

    /// Returns the history for the query.
    fn history(&self, query: Value) -> Result<Value, RpcError> {
        let query: HistoryQuery = if query.is_null() {
            HistoryQuery::default()
        } else {
            serde_json::from_value(query).map_err(|error| {
                RpcError::invalid_params(format!("invalid parameters of `history`: {error}"))
            })?
        };
        let operations = self
            .engine
            .history(&query)
            .and_then(|operations| json_value(&operations));
        call::answer(
            "history",
            operations.map(|operations| call::member("operations", operations)),
        )
    }

    /// Returns the space information of the volume.
    fn space(&self, params: SpaceParams) -> Result<Value, RpcError> {
        let volume = match params.volume {
            None => None,
            Some(volume) => match AbsPath::new(volume.as_str()) {
                Ok(path) => Some(path),
                Err(_) => {
                    let error = Error::new(
                        ErrorCode::PathRelative,
                        format!("`volume` must be an absolute path; given `{volume}`"),
                    )
                    .with_found(volume);
                    return call::failure("space", error);
                }
            },
        };
        let volumes = self
            .engine
            .space(volume.as_ref())
            .and_then(|volumes| json_value(&volumes));
        call::answer(
            "space",
            volumes.map(|volumes| call::member("volumes", volumes)),
        )
    }
}

impl Backend for EngineBackend {
    /// Summary of the engine: version, features (with the log feature
    /// when `nurt-trash.enabled` is set) and service groups.
    fn summary(&self) -> Summary {
        let info = self.engine.info();
        let mut features = info.features;
        if self.engine.config().nurt_trash.enabled {
            features.push(LOG_FEATURE.to_owned());
        }
        Summary {
            version: info.version,
            abi: None,
            features,
            groups: info.services,
        }
    }

    /// Handles the call of the client.
    fn call(&self, call: Call, context: &CallContext<'_>) -> Result<Value, RpcError> {
        let kind = call.method();
        match call {
            Call::Run(request) => self.run(&with_session(*request, context.session), context),
            Call::Check(request) => self.check(&with_session(*request, context.session)),
            Call::Parse(params) => {
                let parsed = self.engine.parse(&params.program, params.variant);
                let parsed = parsed.and_then(|ast| json_value(&ast));
                call::answer(
                    kind,
                    parsed.map(|ast| call::merge(call::member("ast", ast), no_diagnostics())),
                )
            }
            Call::Print(params) => self.print(params),
            Call::Correct(params) => {
                let corrected = self.engine.correct(&params.program, params.variant);
                call::answer(kind, corrected.and_then(|corrected| json_value(&corrected)))
            }
            Call::Page(params) => self.page(&params, context.session),
            Call::Describe(params) => {
                let subject = params.subject.as_deref().unwrap_or(DEFAULT_SUBJECT);
                let described = self.engine.describe(subject, params.language);
                call::answer(
                    kind,
                    described.map(|description| call::member("description", description)),
                )
            }
            Call::Help(params) => {
                let topic = params.topic.as_deref().unwrap_or(DEFAULT_SUBJECT);
                let help = self.engine.help(topic, params.language);
                call::answer(kind, help.map(|text| call::member("text", text.into())))
            }
            Call::Schema(params) => call::schema(&params.name),
            Call::Catalog(what) => self.catalog(&what),
            Call::History(query) => self.history(query),
            Call::Space(params) => self.space(params),
            Call::Info => call::to_json(&self.engine.info()),
            Call::Rejected { method, error } => call::failure(method, *error),
        }
    }
}

/// Backend of a server whose engine could not open because the configuration
/// is not valid.
///
/// The connection stays open, so that a client receives the language error
/// `E_CONFIG` with the key and the file of the invalid value in the result of
/// every call, instead of a closed stream. `schema` is answered, since it
/// does not depend on the configuration.
pub(crate) struct InvalidConfigBackend {
    error: Error,
}

impl InvalidConfigBackend {
    /// Backend that answers every call with `error`.
    pub(crate) fn new(error: Error) -> Self {
        Self { error }
    }
}

impl Backend for InvalidConfigBackend {
    /// Returns the summary of the server.
    fn summary(&self) -> Summary {
        Summary {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            abi: None,
            features: Vec::new(),
            groups: Vec::new(),
        }
    }

    /// Handles the call with the limited backend.
    fn call(&self, call: Call, _context: &CallContext<'_>) -> Result<Value, RpcError> {
        match call {
            Call::Schema(params) => call::schema(&params.name),
            Call::Rejected { method, error } => call::failure(method, *error),
            other => call::failure(other.method(), self.error.clone()),
        }
    }
}

/// `request` with the session of the connection when it names none.
fn with_session(mut request: Request, session: Option<&str>) -> Request {
    if request.options.session.is_none() {
        request.options.session = session.map(str::to_owned);
    }
    request
}

/// Diagnostics member of `parse` and `check`: the engine reports problems
/// as errors, so the list is empty.
fn no_diagnostics() -> Value {
    call::member("diagnostics", Value::Array(Vec::new()))
}

/// JSON form of an engine result, as a language error when it fails.
fn json_value<T: serde::Serialize>(value: &T) -> Result<Value, Error> {
    serde_json::to_value(value).map_err(|error| Error::new(ErrorCode::Internal, error.to_string()))
}

#[cfg(test)]
#[path = "tests/backend.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
