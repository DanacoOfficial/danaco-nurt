// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::engine::background
// Responsibility:   Calls that continue in the background after the wait of the host, and the delivery of their results with the next answer of the session.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Calls that continue in the background.
//!
//! A host that serves agents (`nurt mcp`, `nurt serve`) does not hold a call
//! longer than its wait: a call that has not ended after the wait answers at
//! once with the status `running` and the identifier of the call (`c1`), and
//! goes on in the background. A program of `run` that continued as a job
//! (`j3`) is followed in the background as well. When the call or the job
//! ends, its result is kept for its session, and the next answer of the
//! session carries it in `background`, once. The text form writes it before
//! the result of that answer.
//!
//! The host decides the wait and whether a call may continue in the
//! background; the command line, whose process ends with its call, does not
//! let it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use nurt_contracts::envelope::{OutputFormat, Request, RequestOptions, Response};
use nurt_contracts::report::{BackgroundResult, Report, ReportStatus};
use nurt_contracts::stage::CancelToken;
use nurt_contracts::value::{Record, RecordKind, Value};

use super::{Engine, ExecHandle, respond_with};

/// Name of the threads of the calls and jobs followed in the background.
const BACKGROUND_THREAD_NAME: &str = "nurt-background";

/// Longest time a job of `run` is followed before its result is given as it
/// stands.
const FOLLOW_WAIT: &str = "24h";

/// Time limit of the call that follows a job: longer than [`FOLLOW_WAIT`].
const FOLLOW_TIMEOUT: &str = "25h";

/// Field of the record `job` of an answer with the status `running` that says
/// how its result comes: `next_answer`, with the next answer of the session.
const DELIVERY_FIELD: &str = "delivery";

/// Value of [`DELIVERY_FIELD`]: the result comes with the next answer.
const NEXT_ANSWER: &str = "next_answer";

/// Results kept for the sessions until their next answer.
#[derive(Debug, Default)]
pub(crate) struct Background {
    calls: AtomicU64,
    finished: Mutex<HashMap<Option<String>, Vec<BackgroundResult>>>,
}

impl Background {
    /// Identifier of the next call that continues in the background.
    fn next_id(&self) -> String {
        format!("c{}", self.calls.fetch_add(1, Ordering::Relaxed) + 1)
    }

    /// Keeps the result for the session.
    fn keep(&self, session: Option<String>, result: BackgroundResult) {
        self.finished
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(session)
            .or_default()
            .push(result);
    }

    /// Takes the results kept for the session, in the order they ended.
    fn take(&self, session: Option<&str>) -> Vec<BackgroundResult> {
        self.finished
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&session.map(str::to_owned))
            .unwrap_or_default()
    }

    /// Whether no result waits for any session.
    fn is_empty(&self) -> bool {
        self.finished
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    }
}

impl Engine {
    /// Lets the request of `handle`, started with [`Engine::start`] and
    /// waited for `waited` without an end, continue in the background as a
    /// call `c1`, and returns the answer with the status `running` that names
    /// it. When the request ends, its result, and later the result of a job it
    /// left running, comes with the next answer of the session.
    #[must_use]
    pub fn continue_in_background(
        &self,
        request: &Request,
        handle: &ExecHandle,
        waited: Duration,
    ) -> Response {
        let id = self.inner.background.next_id();
        let started = Instant::now()
            .checked_sub(waited)
            .unwrap_or_else(Instant::now);
        let engine = self.clone();
        let owned = request.clone();
        let call = id.clone();
        let waiting = handle.clone();
        let spawned = std::thread::Builder::new()
            .name(BACKGROUND_THREAD_NAME.to_owned())
            .spawn(move || {
                if let Some(response) = waiting.wait(None) {
                    let response = engine.follow_running_job(&owned, response);
                    engine.keep_result(&owned, call, started, &response);
                }
            });
        if spawned.is_err() {
            // Without a thread the call is waited for here, as before.
            if let Some(response) = handle.wait(None) {
                return self.finish_call(request, response);
            }
        }
        self.with_background_results(request, running_answer(request, &id, waited))
    }

    /// The answer that a host gives to the client for `response`, the result
    /// of `request` that ended while the host waited: a job that it left
    /// running is followed in the background, and the results of the session
    /// that ended in the background since its last answer come with it.
    #[must_use]
    pub fn finish_call(&self, request: &Request, response: Response) -> Response {
        let response = self.follow_running_job(request, response);
        self.with_background_results(request, response)
    }

    /// `response` with the results kept for the session of `request` in
    /// `background`, rendered again; the results are given once. Only the
    /// answer that the host gives to the client takes them, so the result of a
    /// call that itself goes on in the background never carries another one.
    fn with_background_results(&self, request: &Request, response: Response) -> Response {
        if self.inner.background.is_empty() {
            return response;
        }
        let Ok(prepared) = self.prepare(request) else {
            return response;
        };
        let session = prepared.session.as_ref().map(|session| session.as_str());
        let results = self.inner.background.take(session);
        if results.is_empty() {
            return response;
        }
        let mut report = response.report;
        report.background.extend(results);
        // The options of the session (its base and its defaults) shape the
        // answer as they shaped it before.
        respond_with(&report, &prepared.options)
    }

    /// Follows the job of an answer with the status `running` (a program of
    /// `run` that continued as a job) in the background, so that its result
    /// comes with the next answer of the session, and says so in the record
    /// `job` of the answer. Another answer is returned as it is.
    fn follow_running_job(&self, request: &Request, mut response: Response) -> Response {
        let Some(id) = running_job(&response.report) else {
            return response;
        };
        // The result is shaped as the call asked: its diff, its lengths of
        // text, its fields and its limit apply to the result of the job too.
        let options = RequestOptions {
            session: request.options.session.clone(),
            language: request.options.language,
            verbosity: request.options.verbosity,
            base: request.options.base.clone(),
            limit: request.options.limit,
            fields: request.options.fields.clone(),
            diff: request.options.diff,
            diff_context: request.options.diff_context,
            max_chars: request.options.max_chars,
            budget_chars: request.options.budget_chars,
            timeout: Some(FOLLOW_TIMEOUT.to_owned()),
            ..RequestOptions::default()
        };
        let follow = Request::program(format!("jobs \"{id}\" wait: {FOLLOW_WAIT} view: result"))
            .with_options(options);
        let engine = self.clone();
        let origin = request.clone();
        let started = Instant::now();
        let job = id.clone();
        let spawned = std::thread::Builder::new()
            .name(BACKGROUND_THREAD_NAME.to_owned())
            .spawn(move || {
                let ended = engine.execute(&follow, &CancelToken::new(), None);
                engine.keep_result(&origin, job, started, &ended);
            });
        if spawned.is_ok()
            && let Some(record) = response.report.job.as_mut()
        {
            record.set(DELIVERY_FIELD, Value::Text(NEXT_ANSWER.to_owned()));
            let options = self
                .prepare(request)
                .map_or_else(|_| request.options.clone(), |prepared| prepared.options);
            response = respond_with(&response.report, &options);
        }
        response
    }

    /// Keeps the result of a call or job that ended in the background for the
    /// session of `request`.
    fn keep_result(&self, request: &Request, id: String, started: Instant, response: &Response) {
        let prepared = self.prepare(request).ok();
        let session = prepared
            .as_ref()
            .and_then(|prepared| prepared.session.as_ref())
            .map(|session| session.as_str().to_owned());
        // The text keeps the base and the defaults of the session, in the
        // text form whatever form the session asks for.
        let text_options = RequestOptions {
            format: Some(OutputFormat::Text),
            ..prepared.map_or_else(|| request.options.clone(), |prepared| prepared.options)
        };
        let text = respond_with(&response.report, &text_options)
            .rendered
            .map(|rendered| rendered.text)
            .unwrap_or_default();
        let result = BackgroundResult {
            id,
            program: request.program.clone().unwrap_or_default(),
            kind: response.report.kind.clone(),
            status: response.report.status,
            elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            op: response.report.op,
            text,
        };
        self.inner.background.keep(session, result);
    }
}

/// Identifier of the job of an answer with the status `running`.
fn running_job(report: &Report) -> Option<String> {
    if report.status != ReportStatus::Running {
        return None;
    }
    match report.job.as_ref()?.get("id")? {
        Value::Text(id) | Value::Enum(id) if !id.is_empty() => Some(id.clone()),
        _ => None,
    }
}

/// The answer of a call that continues in the background as `id`.
fn running_answer(request: &Request, id: &str, waited: Duration) -> Response {
    let mut report = Report::new(ReportStatus::Running, "program");
    let mut job = Record::new(RecordKind::Job)
        .with("id", Value::Text(id.to_owned()))
        .with("state", Value::Enum("running".to_owned()))
        .with(
            "elapsed",
            Value::Duration(nurt_contracts::value::Duration::from_millis(
                i64::try_from(waited.as_millis()).unwrap_or(i64::MAX),
            )),
        )
        .with(DELIVERY_FIELD, Value::Text(NEXT_ANSWER.to_owned()));
    if let Some(program) = &request.program {
        job.set("label", Value::Text(program.clone()));
    }
    report.job = Some(job);
    respond_with(&report, &request.options)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
