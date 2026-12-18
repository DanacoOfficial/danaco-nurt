// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-net::serve
// Responsibility:   The command `http.serve`: an HTTP/1.1 and WebSocket server whose requests are answered by pipelines of the call.
// Dependencies:     nurt_contracts, rustls
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The command `http.serve`: an HTTP/1.1 and WebSocket server whose requests
//! are answered by pipelines of the call.
//!
//! The command binds `host` and `port`, serves static files below `root`,
//! hands every other request to the pipeline `handler` as a record and turns
//! the records that the pipeline returns into the response. The pipeline
//! `websocket` answers the events of the WebSocket endpoint `ws_path`: an
//! `open` event, one event per message and a `close` event. `cert` and `key`
//! switch the server to TLS. Limits bound the size of requests, bodies and
//! messages, the number of connections, the requests per address and the
//! time a request and a handler may take.
//!
//! The command runs until the call is cancelled, `duration` has passed or
//! `max_requests` responses have been written. It then finishes the
//! requests in progress, closes the rest and returns one record that counts
//! what it did. The loop that takes the work of the connections runs on the
//! thread of the stage, so the pipelines of the call run one at a time and
//! see the context of the execution; the connections themselves, the static
//! files and the WebSocket frames are served in parallel.

mod files;
pub(crate) mod http_wire;
mod mapping;
mod runtime;
mod spec;
pub(crate) mod tls;
pub(crate) mod websocket;

use std::net::{SocketAddr, TcpListener, ToSocketAddrs};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use nurt_contracts::bound::BoundPipeline;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::stage::{
    BoundArgs, CancelReason, CancelToken, CheckCtx, EffectOutcome, EffectPlan, EffectStage, Event,
    ExecCtx, InputKinds, LogEvent, LogLevel, RecordStream, StageData, StageDescriptor, StageImpl,
    StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use self::http_wire::Response;
use self::mapping::{WsOut, response_from_records, ws_outputs};
use self::runtime::{Counters, Job, Reply, Shared, Work, accept_loop, locked, watchdog};
use self::spec::{COMMAND, PARAM_HANDLER, PARAM_ON_LISTEN, PARAM_WEBSOCKET, Spec};

/// Time between two looks of the event loop at the stop conditions.
const POLL: Duration = Duration::from_millis(20);
/// Time the server gives the requests in progress after it was told to stop.
const DRAIN: Duration = Duration::from_secs(5);
/// Source named in the log events of the command.
const LOG_SOURCE: &str = "http.serve";

/// Builds the network error for the failed action.
fn network_error(action: &str, error: &std::io::Error) -> Error {
    let code = match error.kind() {
        std::io::ErrorKind::AddrInUse => ErrorCode::InUse,
        std::io::ErrorKind::PermissionDenied => ErrorCode::Permission,
        _ => ErrorCode::Network,
    };
    Error::new(code, format!("cannot {action}: {error}"))
}

/// Binds the address of the call.
fn bind(spec: &Spec) -> Result<TcpListener> {
    let address = (spec.host.as_str(), spec.port)
        .to_socket_addrs()
        .map_err(|error| {
            Error::new(
                ErrorCode::Network,
                format!("cannot resolve {}: {error}", spec.host),
            )
            .with_found(spec.host.clone())
        })?
        .next()
        .ok_or_else(|| {
            Error::new(ErrorCode::Network, format!("{} has no address", spec.host))
                .with_found(spec.host.clone())
        })?;
    let listener = TcpListener::bind(address)
        .map_err(|error| network_error(&format!("listen on {address}"), &error))?;
    listener
        .set_nonblocking(true)
        .map_err(|error| network_error("make the listening socket non-blocking", &error))?;
    Ok(listener)
}

/// Runs the pipelines of the call for the work of the connections.
struct Engine<'a> {
    ctx: &'a ExecCtx,
    args: &'a BoundArgs,
    shared: &'a Shared,
}

/// Runs the pipeline for the record and collects the output records.
fn collect(pipeline: &BoundPipeline, record: Record, ctx: &ExecCtx) -> Result<Vec<Record>> {
    let runner = ctx.pipelines()?;
    let output = runner.run(
        pipeline,
        StageInput::records(RecordStream::once(record)),
        ctx,
    )?;
    match output.data {
        StageData::Records(stream) => stream.collect_bounded(ctx.limits().max_records),
        StageData::Value(value) => Ok(vec![Record::new(RecordKind::Map).with("value", value)]),
        _ => Ok(Vec::new()),
    }
}

/// Describes the record as text for the log.
fn describe(record: &Record) -> String {
    let field = |name: &str| record.get(name).and_then(Value::as_str).unwrap_or("-");
    format!("{} {}", field("method"), field("path"))
}

impl Engine<'_> {
    /// Emits the log event of the level with the message.
    fn log(&self, level: LogLevel, message: String) {
        self.ctx.emit(Event::Log(LogEvent {
            level,
            message,
            source: Some(LOG_SOURCE.to_owned()),
        }));
    }

    /// Keeps the error of a failed pipeline for the report of the command.
    fn remember(&self, error: &str) {
        *locked(&self.shared.last_error) = Some(error.to_owned());
    }

    /// Runs a pipeline of the call on `record` within the time limit of the
    /// handlers and returns the records it produced.
    fn run_pipeline(&self, name: &str, record: Record) -> Result<Vec<Record>> {
        let pipeline = self.args.pipeline(name).ok_or_else(|| {
            Error::new(
                ErrorCode::StageFailed,
                format!("`{COMMAND}` has no `{name}` pipeline"),
            )
        })?;
        let token = self.ctx.cancel().child();
        *locked(&self.shared.watch) = Some((
            Instant::now() + self.shared.spec.handler_timeout,
            token.clone(),
        ));
        let run_ctx = self.ctx.with_cancel(token);
        let result = collect(pipeline, record, &run_ctx);
        *locked(&self.shared.watch) = None;
        result
    }

    /// Handles the request record and returns the response.
    fn http(&self, record: Record) -> Response {
        let target = describe(&record);
        match self.run_pipeline(PARAM_HANDLER, record) {
            Ok(records) => {
                match response_from_records(&records, self.shared.spec.max_response) {
                    Ok(response) => {
                        Counters::bump(&self.shared.counters.handled);
                        self.log(
                            LogLevel::Debug,
                            format!("{target} answered {}", response.status),
                        );
                        response
                    }
                    Err(reason) => {
                        // The reason may name a local path: it goes to the log
                        // and the report, the client gets the plain text only.
                        Counters::bump(&self.shared.counters.failures);
                        self.remember(&format!("{target}: {} {reason}", ErrorCode::InvalidValue));
                        self.log(
                        LogLevel::Warn,
                        format!("the response of the handler for {target} cannot be formed: {reason}"),
                    );
                        Response::text(500, "internal server error")
                    }
                }
            }
            Err(error) => {
                Counters::bump(&self.shared.counters.failures);
                self.remember(&format!("{target}: {} {}", error.code(), error.message));
                self.log(
                    LogLevel::Warn,
                    format!("the handler failed for {target}: {}", error.message),
                );
                if error.code() == ErrorCode::Timeout {
                    Response::text(504, "the handler took too long")
                } else {
                    Response::text(500, "internal server error")
                }
            }
        }
    }

    /// Handles the message record and returns the outputs of the connection.
    fn ws(&self, record: Record) -> Vec<WsOut> {
        match self.run_pipeline(PARAM_WEBSOCKET, record) {
            Ok(records) => ws_outputs(&records, self.shared.spec.max_message),
            Err(error) => {
                Counters::bump(&self.shared.counters.failures);
                self.remember(&format!("websocket: {} {}", error.code(), error.message));
                self.log(
                    LogLevel::Warn,
                    format!("the WebSocket handler failed: {}", error.message),
                );
                vec![WsOut::Close(1011, "the handler failed".to_owned())]
            }
        }
    }

    /// Handles the job and sends the reply to the waiting connection.
    fn handle(&self, job: Job) {
        let reply = match job.work {
            Work::Http(record) => Reply::Http(self.http(record)),
            Work::Ws(record) => Reply::Ws(self.ws(record)),
        };
        job.reply.send(reply).ok();
    }

    /// Announces the address the server listens on.
    fn listening(&self, local: SocketAddr) {
        let scheme = if self.shared.spec.secure() {
            "https"
        } else {
            "http"
        };
        self.log(LogLevel::Info, format!("listening on {scheme}://{local}"));
    }

    /// Runs the `on_listen` pipeline with the record of the address and
    /// returns its records. It runs next to the event loop, so that it can
    /// send requests to the server itself; `token` ends it when the server
    /// stops. The time limit of the handlers does not apply to it.
    fn on_listen(&self, local: SocketAddr, token: CancelToken) -> Result<Vec<Record>> {
        let spec = &self.shared.spec;
        let scheme = if spec.secure() { "https" } else { "http" };
        let record = Record::new(RecordKind::ServeListen)
            .with("address", Value::Text(local.to_string()))
            .with("host", Value::Text(local.ip().to_string()))
            .with("port", Value::Int(i64::from(local.port())))
            .with("secure", Value::Bool(spec.secure()))
            .with("url", Value::Text(format!("{scheme}://{local}")));
        let pipeline = self.args.pipeline(PARAM_ON_LISTEN).ok_or_else(|| {
            Error::new(
                ErrorCode::StageFailed,
                format!("`{COMMAND}` has no `{PARAM_ON_LISTEN}` pipeline"),
            )
        })?;
        collect(pipeline, record, &self.ctx.with_cancel(token))
    }

    /// Takes the work of the connections until a stop condition holds and
    /// returns its name.
    ///
    /// # Errors
    ///
    /// Fails with `E_CANCELLED` or `E_TIMEOUT` when the execution is
    /// cancelled or its deadline passes.
    fn event_loop(
        &self,
        queue: &Receiver<Job>,
        started: Instant,
        listen_failed: &AtomicBool,
    ) -> Result<&'static str> {
        let spec = &self.shared.spec;
        loop {
            self.ctx.checkpoint()?;
            if listen_failed.load(Ordering::Acquire) {
                return Ok(PARAM_ON_LISTEN);
            }
            if spec.max_requests > 0
                && self.shared.served.load(Ordering::Acquire) >= spec.max_requests
            {
                return Ok("max_requests");
            }
            if spec.lifetime.is_some_and(|life| started.elapsed() >= life) {
                return Ok("duration");
            }
            match queue.recv_timeout(POLL) {
                Ok(job) => self.handle(job),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok("closed"),
            }
        }
    }

    /// Finishes the work that is queued while the connections end, for at
    /// most [`DRAIN`].
    fn drain(&self, queue: &Receiver<Job>) {
        let started = Instant::now();
        while started.elapsed() < DRAIN {
            match queue.recv_timeout(POLL) {
                Ok(job) => self.handle(job),
                Err(_) => {
                    if self.shared.active.load(Ordering::Acquire) == 0 {
                        break;
                    }
                }
            }
        }
    }
}

/// Converts the counter to an integer value.
fn counter(value: &std::sync::atomic::AtomicU64) -> Value {
    Value::Int(i64::try_from(Counters::get(value)).unwrap_or(i64::MAX))
}

/// The record that reports what the server did, with the records of the
/// `on_listen` pipeline when it ran.
fn result_record(
    shared: &Shared,
    local: SocketAddr,
    elapsed: Duration,
    stopped: &str,
    listened: Option<Vec<Record>>,
) -> Record {
    let counters = &shared.counters;
    let record = Record::new(RecordKind::Map)
        .with(
            "url",
            Value::Text(format!(
                "{}://{local}",
                if shared.spec.secure() {
                    "https"
                } else {
                    "http"
                }
            )),
        )
        .with("address", Value::Text(local.to_string()))
        .with("port", Value::Int(i64::from(local.port())))
        .with("secure", Value::Bool(shared.spec.secure()))
        .with("stopped", Value::Text(stopped.to_owned()))
        .with(
            "elapsed_ms",
            Value::Int(i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)),
        )
        .with("requests", counter(&counters.requests))
        .with("static_files", counter(&counters.static_files))
        .with("handled", counter(&counters.handled))
        .with("failures", counter(&counters.failures))
        .with("rejected", counter(&counters.rejected))
        .with(
            "websocket_connections",
            counter(&counters.websocket_connections),
        )
        .with("websocket_messages", counter(&counters.websocket_messages))
        .with(
            "last_error",
            locked(&shared.last_error)
                .clone()
                .map_or(Value::Null, Value::Text),
        );
    match listened {
        Some(records) => record.with(
            PARAM_ON_LISTEN,
            Value::List(records.into_iter().map(Value::Record).collect()),
        ),
        None => record,
    }
}

/// Serves until a stop condition holds and returns the report.
///
/// # Errors
///
/// Fails when the certificate or the key cannot be used, `root` is not a
/// directory, the address cannot be bound, the `on_listen` pipeline fails
/// and when the execution is cancelled.
fn serve(spec: Spec, args: &BoundArgs, ctx: &ExecCtx) -> Result<Record> {
    let tls = match (&spec.cert, &spec.key) {
        (Some(cert), Some(key)) => Some(tls::server_config(cert, key)?),
        _ => None,
    };
    if let Some(root) = &spec.root
        && !root.is_dir()
    {
        return Err(Error::new(
            ErrorCode::NotFound,
            format!("`root` is not a directory: {}", root.display()),
        )
        .with_found(root.to_string_lossy().into_owned()));
    }
    let listener = bind(&spec)?;
    let local = listener
        .local_addr()
        .map_err(|error| network_error("read the address of the listening socket", &error))?;
    let shared = Shared::new(spec, tls);
    let engine = Engine {
        ctx,
        args,
        shared: &shared,
    };
    let started = Instant::now();
    let (jobs, queue) = mpsc::channel::<Job>();
    let listened: Mutex<Option<Result<Vec<Record>>>> = Mutex::new(None);
    let listen_failed = AtomicBool::new(false);
    let stopping = AtomicBool::new(false);
    let listen_token = ctx.cancel().child();
    let outcome = thread::scope(|scope| {
        scope.spawn(|| accept_loop(scope, &shared, &listener, &jobs));
        scope.spawn(|| watchdog(&shared));
        engine.listening(local);
        if shared.spec.has_on_listen {
            let token = listen_token.clone();
            let (engine, listened) = (&engine, &listened);
            let (listen_failed, stopping) = (&listen_failed, &stopping);
            scope.spawn(move || match engine.on_listen(local, token) {
                // The stop of the server ended the pipeline; it did not fail.
                Err(_) if stopping.load(Ordering::Acquire) => {}
                Err(error) => {
                    *locked(listened) = Some(Err(error));
                    listen_failed.store(true, Ordering::Release);
                }
                Ok(records) => *locked(listened) = Some(Ok(records)),
            });
        }
        let outcome = engine.event_loop(&queue, started, &listen_failed);
        stopping.store(true, Ordering::Release);
        listen_token.cancel(CancelReason::Shutdown);
        shared.stop.store(true, Ordering::Release);
        engine.drain(&queue);
        drop(queue);
        shared.shutdown_streams();
        shared.finished.store(true, Ordering::Release);
        outcome
    });
    let listened = locked(&listened).take().transpose()?;
    let stopped = outcome?;
    engine.log(LogLevel::Info, format!("stopped on {local}: {stopped}"));
    Ok(result_record(
        &shared,
        local,
        started.elapsed(),
        stopped,
        listened,
    ))
}

/// Implementation of the `http.serve` command.
///
/// ```
/// use nurt_contracts::stage::StageImpl;
/// use nurt_net::serve::HttpServe;
///
/// assert_eq!(HttpServe.descriptor().command, "http.serve");
/// ```
#[derive(Debug, Default, Clone, Copy)]
pub struct HttpServe;

impl StageImpl for HttpServe {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the stage statically.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        let spec = Spec::from_args(args)?;
        let mut info = StaticInfo {
            waits: true,
            paths: spec.paths(),
            ..StaticInfo::default()
        };
        info.network.push(spec.target());
        Ok(info)
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for HttpServe {
    /// Plans the effect of the stage.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        _ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let spec = Spec::from_args(args)?;
        let mut plan = EffectPlan::new();
        plan.irreversible.push(spec.irreversible());
        Ok(plan)
    }

    /// Applies the effect of the stage and runs the server.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        _plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let spec = Spec::from_args(args)?;
        let entry = spec.irreversible();
        tx.mark_irreversible(entry.clone());
        let record = serve(spec, args, ctx)?;
        let mut outcome = EffectOutcome::new(StageOutput::records(RecordStream::once(record)));
        outcome.irreversible = vec![entry];
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::path::Path;
    use std::sync::atomic::AtomicU64;
    use std::sync::{Arc, Condvar, Mutex};

    use nurt_contracts::bound::{BoundArg, BoundExpr, BoundHead, BoundStage, Phase};
    use nurt_contracts::kinds::EffectKind;
    use nurt_contracts::log::LogStore;
    use nurt_contracts::stage::{ArgValue, PipelineRunner};
    use nurt_testkit::ctx::TestContext;

    use super::websocket::{Incoming, WsConnection, new_client_key};
    use super::*;

    /// Builds the pipeline for the tests.
    fn pipeline() -> BoundPipeline {
        BoundPipeline {
            head: BoundHead::Stage(BoundStage {
                name: "run".to_owned(),
                effect: EffectKind::Process,
                phase: Phase::Run,
                waits: false,
                args: vec![BoundArg::given(
                    "command",
                    BoundExpr::List {
                        items: vec![BoundExpr::Text {
                            v: "true".to_owned(),
                        }],
                    },
                )],
                span: None,
            }),
            stages: Vec::new(),
            span: None,
        }
    }

    /// Runner that answers by the fields of the record it receives.
    #[derive(Default)]
    struct Router {
        address: Mutex<Option<SocketAddr>>,
        ready: Condvar,
        seen: Mutex<Vec<String>>,
    }

    impl Router {
        /// Waits for the address of the listening socket.
        fn wait_address(&self) -> SocketAddr {
            let mut address = self.address.lock().unwrap();
            while address.is_none() {
                address = self.ready.wait(address).unwrap();
            }
            address.unwrap()
        }

        /// Answers the record with the output records for the tests.
        fn answer(&self, record: &Record) -> Result<Vec<Record>> {
            let text = |name: &str| {
                record
                    .get(name)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            };
            if record.get("url").is_some() && record.get("address").is_some() {
                *self.address.lock().unwrap() = Some(text("address").parse().unwrap());
                self.ready.notify_all();
                return Ok(Vec::new());
            }
            self.seen.lock().unwrap().push(text("path"));
            if let Some(kind) = record.get("type").and_then(Value::as_str) {
                return Ok(match kind {
                    "open" => vec![
                        Record::new(RecordKind::Map).with("text", Value::Text("hi".to_owned())),
                    ],
                    "text" => vec![
                        Record::new(RecordKind::Map)
                            .with("text", Value::Text(format!("echo {}", text("data")))),
                    ],
                    _ => Vec::new(),
                });
            }
            match text("path").as_str() {
                "/hello" => Ok(vec![
                    Record::new(RecordKind::Map)
                        .with("status", Value::Int(201))
                        .with(
                            "json",
                            Value::Map(
                                [("method".to_owned(), Value::Text(text("method")))]
                                    .into_iter()
                                    .collect(),
                            ),
                        ),
                ]),
                "/echo" => Ok(vec![
                    Record::new(RecordKind::Map)
                        .with("body", Value::Text(format!("got {}", text("body"))))
                        .with("content_type", Value::Text("text/plain".to_owned())),
                ]),
                "/list" => Ok(vec![
                    Record::new(RecordKind::Map).with("n", Value::Int(1)),
                    Record::new(RecordKind::Map).with("n", Value::Int(2)),
                ]),
                "/missing" => Ok(vec![Record::new(RecordKind::Map).with(
                    "file",
                    Value::Text(nurt_testkit::paths::abs(
                        "/secret-dir-of-the-test/missing.txt",
                    )),
                )]),
                _ => Err(Error::new(ErrorCode::StageFailed, "secret failure detail")),
            }
        }
    }

    impl PipelineRunner for Router {
        /// Runs the pipeline for the tests.
        fn run<'a>(
            &'a self,
            _pipeline: &'a BoundPipeline,
            input: StageInput<'a>,
            _ctx: &'a ExecCtx,
        ) -> Result<StageOutput<'a>> {
            let record = input.into_records()?.next().transpose()?.unwrap();
            Ok(StageOutput::records(RecordStream::from_records(
                self.answer(&record)?,
            )))
        }
    }

    /// Sends the request to the address and returns the response text.
    fn fetch(address: SocketAddr, request: &str) -> String {
        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).ok();
        text
    }

    /// Builds the arguments of the call for the tests.
    fn call(root: &Path, extra: &[(&str, Value)]) -> BoundArgs {
        let mut args = BoundArgs::new(COMMAND)
            .with("port", ArgValue::Value(Value::Int(0)), false)
            .with(
                "root",
                ArgValue::Value(Value::Path(root.to_string_lossy().replace('\\', "/"))),
                false,
            )
            .with("handler", ArgValue::Pipeline(pipeline()), false)
            .with("websocket", ArgValue::Pipeline(pipeline()), false)
            .with("on_listen", ArgValue::Pipeline(pipeline()), false);
        for (name, value) in extra {
            args.insert(*name, ArgValue::Value(value.clone()), false);
        }
        args
    }

    #[test]
    #[allow(
        clippy::cognitive_complexity,
        reason = "the function handles the cases of the syntax or of the command one after another"
    )]
    /// Covers the case: the pipelines answer requests, files and websocket messages.
    fn the_pipelines_answer_requests_files_and_websocket_messages() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("page.txt"), "static").unwrap();
        let router = Arc::new(Router::default());
        let context = TestContext::new();
        let ctx = context.builder().pipelines(router.clone()).build();
        let args = call(dir.path(), &[("max_requests", Value::Int(6))]);
        let spec = Spec::from_args(&args).unwrap();
        let client = {
            let router = Arc::clone(&router);
            thread::spawn(move || {
                let address = router.wait_address();
                let mut answers = Vec::new();
                let key = new_client_key().unwrap();
                let mut stream = TcpStream::connect(address).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                write!(
                    stream,
                    "GET /ws HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n\r\n"
                )
                .unwrap();
                let mut head = Vec::new();
                let mut byte = [0_u8; 1];
                while !head.ends_with(b"\r\n\r\n") {
                    assert_eq!(stream.read(&mut byte).unwrap(), 1);
                    head.push(byte[0]);
                }
                assert!(String::from_utf8(head).unwrap().starts_with("HTTP/1.1 101"));
                let mut socket = WsConnection::new(stream, true, 1024);
                assert_eq!(socket.receive().unwrap(), Incoming::Text("hi".to_owned()));
                socket.send_text("ping").unwrap();
                assert_eq!(
                    socket.receive().unwrap(),
                    Incoming::Text("echo ping".to_owned())
                );
                socket.send_close(1000, "").unwrap();
                socket.receive().ok();
                drop(socket);
                for request in [
                    "GET /hello HTTP/1.1\r\nHost: x\r\n\r\n",
                    "GET /page.txt HTTP/1.1\r\nHost: x\r\n\r\n",
                    "POST /echo HTTP/1.1\r\nContent-Length: 3\r\n\r\nabc",
                    "GET /list HTTP/1.1\r\nHost: x\r\n\r\n",
                    "GET /fail HTTP/1.1\r\nHost: x\r\n\r\n",
                    "GET /missing HTTP/1.1\r\nHost: x\r\n\r\n",
                ] {
                    answers.push(fetch(address, request));
                }
                answers
            })
        };
        let report = serve(spec, &args, &ctx).unwrap();
        let answers = client.join().unwrap();
        assert!(answers[0].starts_with("HTTP/1.1 201 Created"));
        assert!(answers[0].contains("Content-Type: application/json"));
        assert!(answers[0].ends_with("{\"method\":\"GET\"}"));
        assert!(answers[1].ends_with("static"));
        assert!(answers[2].ends_with("got abc"));
        assert!(answers[2].contains("Content-Type: text/plain"));
        assert!(answers[3].ends_with("[{\"n\":1},{\"n\":2}]"));
        assert!(answers[4].starts_with("HTTP/1.1 500 Internal Server Error"));
        assert!(!answers[4].contains("secret failure detail"));
        // A response that cannot be formed names no local path to the client;
        // the reason goes to the report and the log.
        assert!(answers[5].starts_with("HTTP/1.1 500 Internal Server Error"));
        assert!(answers[5].ends_with("internal server error"));
        assert!(!answers[5].contains("secret-dir-of-the-test"));
        let last_error = report.get("last_error").and_then(Value::as_str).unwrap();
        assert!(
            last_error.starts_with("GET /missing: E_INVALID_VALUE cannot open `")
                && last_error.contains("secret-dir-of-the-test"),
            "{last_error}"
        );
        assert!(context.events().events().iter().any(|event| matches!(
            event,
            Event::Log(log) if log.level == LogLevel::Warn && log.message.contains("secret-dir-of-the-test")
        )));
        let int = |name: &str| report.get(name).and_then(Value::as_int).unwrap();
        assert_eq!(
            report.get("stopped"),
            Some(&Value::Text("max_requests".to_owned()))
        );
        assert_eq!(int("requests"), 7);
        assert_eq!(int("static_files"), 1);
        assert_eq!(int("handled"), 3);
        assert_eq!(int("failures"), 2);
        assert_eq!(int("websocket_connections"), 1);
        assert_eq!(int("websocket_messages"), 1);
        assert!(context
            .events()
            .events()
            .iter()
            .any(|event| matches!(event, Event::Log(log) if log.message.starts_with("listening on http://127.0.0.1:"))));
    }

    /// Covers the case: the server stops after its duration and reports it.
    #[test]
    fn the_server_stops_after_its_duration_and_reports_it() {
        let dir = tempfile::tempdir().unwrap();
        let router = Arc::new(Router::default());
        let context = TestContext::new();
        let ctx = context.builder().pipelines(router).build();
        let life = nurt_contracts::value::Duration::from_std(Duration::from_millis(150)).unwrap();
        let args = call(dir.path(), &[("duration", Value::Duration(life))]);
        let spec = Spec::from_args(&args).unwrap();
        let report = serve(spec, &args, &ctx).unwrap();
        assert_eq!(
            report.get("stopped"),
            Some(&Value::Text("duration".to_owned()))
        );
        assert_eq!(report.get("requests"), Some(&Value::Int(0)));
    }

    /// Checks that a wss client talks to an https server whose certificate it trusts.
    #[test]
    fn a_wss_client_talks_to_an_https_server_whose_certificate_it_trusts() {
        use crate::ws_client::WsConnect;
        use nurt_testkit::fixtures::begin_request;

        let dir = tempfile::tempdir().unwrap();
        let certified = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).unwrap();
        let cert = dir.path().join("cert.pem");
        let key = dir.path().join("key.pem");
        std::fs::write(&cert, certified.cert.pem()).unwrap();
        std::fs::write(&key, certified.signing_key.serialize_pem()).unwrap();
        let router = Arc::new(Router::default());
        let context = TestContext::new();
        let ctx = context.builder().pipelines(router.clone()).build();
        let path = |file: &std::path::Path| Value::Path(file.to_string_lossy().replace('\\', "/"));
        let args = call(
            dir.path(),
            &[
                ("host", Value::Text("localhost".to_owned())),
                ("cert", path(&cert)),
                ("key", path(&key)),
            ],
        );
        let spec = Spec::from_args(&args).unwrap();
        let stop = ctx.cancel().clone();
        let ca = cert.clone();
        let client = {
            let router = Arc::clone(&router);
            thread::spawn(move || {
                let address = router.wait_address();
                let url = format!("wss://localhost:{}/ws", address.port());
                let bound = BoundArgs::new("ws.connect")
                    .with("url", ArgValue::Value(Value::Text(url)), false)
                    .with("ca", ArgValue::Value(path(&ca)), false)
                    .with(
                        "send",
                        ArgValue::Value(Value::Text("ping".to_owned())),
                        false,
                    )
                    .with("receive", ArgValue::Value(Value::Int(2)), false);
                let client_context = TestContext::new();
                let client_ctx = client_context.ctx();
                let stage = WsConnect;
                let effect = stage.as_effect().unwrap();
                let plan = effect
                    .plan(&bound, StageInput::none(), &client_ctx)
                    .unwrap();
                let mut tx = client_context.log().begin(begin_request("ws.connect"));
                let outcome = effect.apply(&bound, plan, tx.as_mut(), &client_ctx);
                stop.cancel(nurt_contracts::stage::CancelReason::Requested);
                let records = match outcome.unwrap().output.data {
                    StageData::Records(stream) => stream.collect::<Result<Vec<_>>>().unwrap(),
                    other => panic!("unexpected output {other:?}"),
                };
                records
                    .iter()
                    .map(|record| {
                        record
                            .get("data")
                            .and_then(Value::as_str)
                            .unwrap()
                            .to_owned()
                    })
                    .collect::<Vec<_>>()
            })
        };
        let error = serve(spec, &args, &ctx).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Cancelled);
        assert_eq!(client.join().unwrap(), ["hi", "echo ping"]);
    }

    /// Covers the case: a cancelled execution ends the server with the error of the cancellation.
    #[test]
    fn a_cancelled_execution_ends_the_server_with_the_error_of_the_cancellation() {
        let dir = tempfile::tempdir().unwrap();
        let router = Arc::new(Router::default());
        let context = TestContext::new();
        let ctx = context.builder().pipelines(router).build();
        let args = call(dir.path(), &[]);
        let spec = Spec::from_args(&args).unwrap();
        let token = ctx.cancel().clone();
        let canceller = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            token.cancel(nurt_contracts::stage::CancelReason::Requested);
        });
        let error = serve(spec, &args, &ctx).unwrap_err();
        canceller.join().unwrap();
        assert_eq!(error.code(), ErrorCode::Cancelled);
    }

    /// Covers the case: an address that is taken and a missing root are reported.
    #[test]
    fn an_address_that_is_taken_and_a_missing_root_are_reported() {
        let dir = tempfile::tempdir().unwrap();
        let router = Arc::new(Router::default());
        let context = TestContext::new();
        let ctx = context.builder().pipelines(router).build();
        let taken = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = i64::from(taken.local_addr().unwrap().port());
        let mut args = call(dir.path(), &[]);
        args.insert("port", ArgValue::Value(Value::Int(port)), false);
        let spec = Spec::from_args(&args).unwrap();
        assert_eq!(
            serve(spec, &args, &ctx).unwrap_err().code(),
            ErrorCode::InUse
        );
        let missing = dir.path().join("missing");
        let args = call(&missing, &[]);
        let spec = Spec::from_args(&args).unwrap();
        assert_eq!(
            serve(spec, &args, &ctx).unwrap_err().code(),
            ErrorCode::NotFound
        );
    }

    /// Covers the case: the report names what the server did.
    #[test]
    fn the_report_names_what_the_server_did() {
        let shared = Shared::new(
            Spec::from_args(
                &BoundArgs::new(COMMAND)
                    .with("port", ArgValue::Value(Value::Int(1)), false)
                    .with(
                        "root",
                        ArgValue::Value(Value::Path("/srv".to_owned())),
                        false,
                    ),
            )
            .unwrap(),
            None,
        );
        Counters::bump(&shared.counters.requests);
        let local: SocketAddr = "127.0.0.1:8080".parse().unwrap();
        let report = result_record(
            &shared,
            local,
            Duration::from_millis(1500),
            "duration",
            None,
        );
        assert_eq!(report.get("on_listen"), None);
        assert_eq!(
            report.get("url"),
            Some(&Value::Text("http://127.0.0.1:8080".to_owned()))
        );
        assert_eq!(report.get("elapsed_ms"), Some(&Value::Int(1500)));
        assert_eq!(report.get("requests"), Some(&Value::Int(1)));
        assert_eq!(report.get("port"), Some(&Value::Int(8080)));
        let unused = AtomicU64::new(0);
        assert_eq!(counter(&unused), Value::Int(0));
    }

    /// Covers the case: the command is an effect that reports the endpoint.
    #[test]
    fn the_command_is_an_effect_that_reports_the_endpoint() {
        let stage = HttpServe;
        assert!(stage.as_effect().is_some());
        let descriptor = stage.descriptor();
        assert!(descriptor.source);
        assert_eq!(descriptor.command, "http.serve");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
