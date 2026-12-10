// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-net::serve::runtime
// Responsibility:   Connections of the server: accepting, reading requests, static files, WebSocket sessions and the hand-over of work to the event loop.
// Dependencies:     rustls, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Connections of the server: accepting, reading requests, static files,
//! WebSocket sessions and the hand-over of work to the event loop.
//!
//! Every connection has its own thread, and the number of connections is
//! limited. A thread reads one request, answers files itself and hands every
//! other request, and every WebSocket message, to the event loop through a
//! channel: the pipelines of the call run on the thread that runs the stage,
//! one at a time, because the context of the execution belongs to that
//! thread. The connection thread waits for the answer.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use nurt_contracts::stage::{CancelReason, CancelToken};
use nurt_contracts::value::{Record, Value};
use rustls::ServerConfig;

use super::files::serve_file;
use super::http_wire::{RateLimiter, ReadFailure, Request, Response, read_request, write_response};
use super::mapping::{WsOut, message_record, request_record};
use super::spec::Spec;
use super::tls::Conn;
use super::websocket::{
    Incoming, WsConnection, WsError, is_upgrade, validate_upgrade, write_upgrade_response,
};

/// Time between two looks at the listening socket.
const ACCEPT_POLL: Duration = Duration::from_millis(10);
/// Time between two looks of the watchdog at the running handler.
const WATCH_POLL: Duration = Duration::from_millis(20);
/// Time a WebSocket receive waits before it looks at the stop flag.
const WS_SLICE: Duration = Duration::from_millis(100);
/// Time after which a WebSocket without a frame is closed.
const WS_IDLE: Duration = Duration::from_secs(600);
/// Time a refusal may take to be written.
const REFUSE_TIMEOUT: Duration = Duration::from_secs(1);
/// Text of the answer when the event loop is gone.
const STOPPING: &str = "the server is stopping";

/// Counters of what the server did.
#[derive(Debug, Default)]
pub(super) struct Counters {
    /// Requests that were read.
    pub(super) requests: AtomicU64,
    /// Requests answered with a file below `root`.
    pub(super) static_files: AtomicU64,
    /// Requests and messages answered by a pipeline of the call.
    pub(super) handled: AtomicU64,
    /// Runs of a pipeline that failed.
    pub(super) failures: AtomicU64,
    /// Connections and requests refused by a limit.
    pub(super) rejected: AtomicU64,
    /// WebSocket connections that were opened.
    pub(super) websocket_connections: AtomicU64,
    /// WebSocket messages that were received.
    pub(super) websocket_messages: AtomicU64,
}

impl Counters {
    /// Adds one to a counter.
    pub(super) fn bump(counter: &AtomicU64) {
        counter.fetch_add(1, Ordering::Relaxed);
    }

    /// Value of a counter.
    pub(super) fn get(counter: &AtomicU64) -> u64 {
        counter.load(Ordering::Relaxed)
    }
}

/// Locks a mutex; a thread that panicked does not take the server with it.
pub(super) fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the connection threads and the event loop share.
pub(super) struct Shared {
    /// Parameters of the call.
    pub(super) spec: Spec,
    /// TLS configuration, when the server speaks TLS.
    pub(super) tls: Option<Arc<ServerConfig>>,
    /// The server stops accepting and ends its sessions.
    pub(super) stop: AtomicBool,
    /// The event loop has ended; the watchdog ends too.
    pub(super) finished: AtomicBool,
    /// HTTP responses written.
    pub(super) served: AtomicU64,
    /// Connections being served.
    pub(super) active: AtomicUsize,
    /// What the server did.
    pub(super) counters: Counters,
    /// The running handler: the time it must end by and its token.
    pub(super) watch: Mutex<Option<(Instant, CancelToken)>>,
    /// Code and message of the error of the last pipeline that failed, for
    /// the report of the command: the client only sees `500`.
    pub(super) last_error: Mutex<Option<String>>,
    next_id: AtomicU64,
    limiter: Mutex<RateLimiter>,
    streams: Mutex<HashMap<u64, TcpStream>>,
}

impl Shared {
    /// The state of a server that has served nothing.
    pub(super) fn new(spec: Spec, tls: Option<Arc<ServerConfig>>) -> Self {
        let limiter = RateLimiter::new(spec.rate_limit, Duration::from_secs(60));
        Self {
            spec,
            tls,
            stop: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            served: AtomicU64::new(0),
            active: AtomicUsize::new(0),
            counters: Counters::default(),
            watch: Mutex::new(None),
            last_error: Mutex::new(None),
            next_id: AtomicU64::new(0),
            limiter: Mutex::new(limiter),
            streams: Mutex::new(HashMap::new()),
        }
    }

    /// Whether the server was told to stop.
    pub(super) fn stopping(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    /// Closes the connections that are still open, so that the threads that
    /// wait for a peer end.
    pub(super) fn shutdown_streams(&self) {
        for stream in locked(&self.streams).values() {
            stream.shutdown(Shutdown::Both).ok();
        }
    }
}

/// Work for the event loop.
pub(super) enum Work {
    /// A request for the `handler` pipeline.
    Http(Record),
    /// A WebSocket event for the `websocket` pipeline.
    Ws(Record),
}

/// The answer of the event loop.
pub(super) enum Reply {
    /// The response to a request.
    Http(Response),
    /// The messages to send on a WebSocket.
    Ws(Vec<WsOut>),
    /// The work could not be done because the server is stopping.
    Failed,
}

/// A unit of work and the way back to the thread that waits for it.
pub(super) struct Job {
    /// What to do.
    pub(super) work: Work,
    /// Where to send the answer.
    pub(super) reply: Sender<Reply>,
}

/// Sends the work to the workers and waits for the reply.
fn dispatch(jobs: &Sender<Job>, work: Work) -> Reply {
    let (reply, wait) = mpsc::channel();
    if jobs.send(Job { work, reply }).is_err() {
        return Reply::Failed;
    }
    wait.recv().unwrap_or(Reply::Failed)
}

/// Ends a handler that runs longer than its time limit.
pub(super) fn watchdog(shared: &Shared) {
    while !shared.finished.load(Ordering::Acquire) {
        thread::sleep(WATCH_POLL);
        let due = locked(&shared.watch)
            .as_ref()
            .filter(|(deadline, _)| Instant::now() >= *deadline)
            .map(|(_, token)| token.clone());
        if let Some(token) = due {
            token.cancel(CancelReason::Timeout);
        }
    }
}

/// Accepts connections until the server stops and serves each on a thread of
/// `scope`.
pub(super) fn accept_loop<'scope, 'env: 'scope>(
    scope: &'scope thread::Scope<'scope, 'env>,
    shared: &'env Shared,
    listener: &TcpListener,
    jobs: &Sender<Job>,
) {
    while !shared.stopping() {
        match listener.accept() {
            Ok((stream, peer)) => admit(scope, shared, jobs, stream, peer),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => thread::sleep(ACCEPT_POLL),
        }
    }
}

/// Admits the connection to the scope when the limit allows it.
fn admit<'scope, 'env: 'scope>(
    scope: &'scope thread::Scope<'scope, 'env>,
    shared: &'env Shared,
    jobs: &Sender<Job>,
    stream: TcpStream,
    peer: SocketAddr,
) {
    stream.set_nonblocking(false).ok();
    stream.set_nodelay(true).ok();
    if shared.active.load(Ordering::Acquire) >= shared.spec.max_connections {
        Counters::bump(&shared.counters.rejected);
        refuse(shared, stream);
        return;
    }
    let id = shared.next_id.fetch_add(1, Ordering::Relaxed) + 1;
    shared.active.fetch_add(1, Ordering::AcqRel);
    if let Ok(copy) = stream.try_clone() {
        locked(&shared.streams).insert(id, copy);
    }
    let jobs = jobs.clone();
    let spawned = thread::Builder::new()
        .name(format!("http-serve-{id}"))
        .spawn_scoped(scope, move || {
            connection(shared, &jobs, stream, peer, id);
            locked(&shared.streams).remove(&id);
            shared.active.fetch_sub(1, Ordering::AcqRel);
        });
    if spawned.is_err() {
        locked(&shared.streams).remove(&id);
        shared.active.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Answers a connection that is over the limit and closes it. A TLS server
/// closes without an answer, because the peer has not started a session.
fn refuse(shared: &Shared, mut stream: TcpStream) {
    if shared.tls.is_some() {
        return;
    }
    stream.set_write_timeout(Some(REFUSE_TIMEOUT)).ok();
    let mut response = Response::text(503, "too many connections");
    response.set_header("Retry-After", "1");
    write_response(&mut stream, &mut response, false).ok();
}

/// Serves the connection of the peer.
fn connection(shared: &Shared, jobs: &Sender<Job>, stream: TcpStream, peer: SocketAddr, id: u64) {
    let Ok(mut conn) = Conn::new(stream, shared.tls.as_ref()) else {
        return;
    };
    let timeout = Some(shared.spec.request_timeout);
    conn.set_read_timeout(timeout).ok();
    conn.set_write_timeout(timeout).ok();
    exchange(shared, jobs, &mut conn, peer, id);
    conn.finish();
}

/// Writes a response with the default headers of the call.
fn send(shared: &Shared, conn: &mut Conn, mut response: Response, head_only: bool) {
    for (name, value) in &shared.spec.headers {
        response.default_header(name, value);
    }
    response.default_header("X-Content-Type-Options", "nosniff");
    write_response(conn, &mut response, head_only).ok();
    shared.served.fetch_add(1, Ordering::AcqRel);
}

/// Builds the response for the failed read.
fn failure_response(failure: &ReadFailure, status: u16) -> Response {
    match failure {
        ReadFailure::Malformed(reason) => Response::text(status, reason.clone()),
        _ => Response::text(status, super::http_wire::reason(status)),
    }
}

/// Handles one exchange of the request and the response.
fn exchange(shared: &Shared, jobs: &Sender<Job>, conn: &mut Conn, peer: SocketAddr, id: u64) {
    if let Err(wait) = locked(&shared.limiter).allow(peer.ip(), Instant::now()) {
        Counters::bump(&shared.counters.rejected);
        let mut response = Response::text(429, "too many requests");
        response.set_header("Retry-After", &wait.as_secs().saturating_add(1).to_string());
        send(shared, conn, response, false);
        return;
    }
    let request = match read_request(conn, shared.spec.max_body) {
        Ok(request) => request,
        Err(failure) => {
            if let Some(status) = failure.status() {
                send(shared, conn, failure_response(&failure, status), false);
            }
            return;
        }
    };
    Counters::bump(&shared.counters.requests);
    if is_upgrade(&request) {
        upgrade(shared, jobs, conn, &request, peer, id);
        return;
    }
    let head_only = request.method == "HEAD";
    let response = answer(shared, jobs, &request, peer);
    send(shared, conn, response, head_only);
}

/// The response to a request: a file, the answer of the handler pipeline or
/// a 404.
fn answer(shared: &Shared, jobs: &Sender<Job>, request: &Request, peer: SocketAddr) -> Response {
    let spec = &shared.spec;
    if let Some(root) = &spec.root
        && let Some(response) = serve_file(root, &spec.index, request)
    {
        Counters::bump(&shared.counters.static_files);
        return response;
    }
    if !spec.has_handler {
        return Response::text(404, "not found");
    }
    if shared.stopping() {
        return Response::text(503, STOPPING);
    }
    let record = request_record(request, peer, spec.secure());
    match dispatch(jobs, Work::Http(record)) {
        Reply::Http(response) => response,
        Reply::Ws(_) | Reply::Failed => Response::text(503, STOPPING),
    }
}

/// Upgrades the connection to the websocket protocol.
fn upgrade(
    shared: &Shared,
    jobs: &Sender<Job>,
    conn: &mut Conn,
    request: &Request,
    peer: SocketAddr,
    id: u64,
) {
    let spec = &shared.spec;
    if !spec.has_websocket || request.path != spec.ws_path {
        send(shared, conn, Response::text(404, "not found"), false);
        return;
    }
    if shared.stopping() {
        send(shared, conn, Response::text(503, STOPPING), false);
        return;
    }
    let accept = match validate_upgrade(request) {
        Ok(accept) => accept,
        Err((status, reason)) => {
            send(shared, conn, Response::text(status, reason), false);
            return;
        }
    };
    if write_upgrade_response(conn, &accept).is_err() {
        return;
    }
    Counters::bump(&shared.counters.websocket_connections);
    conn.set_read_timeout(Some(WS_SLICE)).ok();
    let mut ws = WsConnection::new(&mut *conn, false, spec.max_message);
    websocket_loop(shared, jobs, &mut ws, &request.path, peer, id);
}

/// Builds the record of the connection event.
fn event(kind: &str, path: &str, peer: SocketAddr, id: u64) -> Record {
    message_record(&[], false, path, peer, id).with("type", Value::Text(kind.to_owned()))
}

/// Returns the valid close code.
fn close_code(code: Option<u16>) -> u16 {
    code.filter(|code| matches!(code, 1000..=1003 | 1007..=1011 | 3000..=4999))
        .unwrap_or(1000)
}

/// What the receive of one WebSocket message decided.
enum Step {
    /// A message to hand to the pipeline: its data and whether it is binary.
    Message(Vec<u8>, bool),
    /// Nothing arrived; look again.
    Again,
    /// The session is over.
    End,
}

/// Returns the next step of the websocket loop.
fn next_step<S: Read + Write>(ws: &mut WsConnection<S>, last: Instant) -> Step {
    match ws.receive() {
        Ok(Incoming::Text(text)) => Step::Message(text.into_bytes(), false),
        Ok(Incoming::Binary(bytes)) => Step::Message(bytes, true),
        Ok(Incoming::Idle) => {
            if last.elapsed() > WS_IDLE {
                ws.send_close(1001, "idle").ok();
                Step::End
            } else {
                Step::Again
            }
        }
        Ok(Incoming::Close(code, _)) => {
            ws.send_close(close_code(code), "").ok();
            Step::End
        }
        Err(WsError::Closed | WsError::Io(_)) => Step::End,
        Err(error) => {
            ws.send_close(error.close_code(), "protocol error").ok();
            Step::End
        }
    }
}

/// Runs the loop of the websocket connection.
fn websocket_loop<S: Read + Write>(
    shared: &Shared,
    jobs: &Sender<Job>,
    ws: &mut WsConnection<S>,
    path: &str,
    peer: SocketAddr,
    id: u64,
) {
    if ws_exchange(jobs, ws, event("open", path, peer, id)) {
        let mut last = Instant::now();
        loop {
            if shared.stopping() {
                ws.send_close(1001, "going away").ok();
                break;
            }
            match next_step(ws, last) {
                Step::Again => {}
                Step::End => break,
                Step::Message(data, binary) => {
                    last = Instant::now();
                    Counters::bump(&shared.counters.websocket_messages);
                    let record = message_record(&data, binary, path, peer, id);
                    if !ws_exchange(jobs, ws, record) {
                        break;
                    }
                }
            }
        }
    }
    let _ = dispatch(jobs, Work::Ws(event("close", path, peer, id)));
}

/// Hands a message to the pipeline and sends what it answers; `false` when
/// the session must end.
fn ws_exchange<S: Read + Write>(
    jobs: &Sender<Job>,
    ws: &mut WsConnection<S>,
    record: Record,
) -> bool {
    match dispatch(jobs, Work::Ws(record)) {
        Reply::Ws(outputs) => send_outputs(ws, outputs),
        Reply::Http(_) | Reply::Failed => {
            ws.send_close(1011, "the server cannot answer").ok();
            false
        }
    }
}

/// Sends the outputs and returns whether the connection stays open.
fn send_outputs<S: Read + Write>(ws: &mut WsConnection<S>, outputs: Vec<WsOut>) -> bool {
    for output in outputs {
        let sent = match output {
            WsOut::Text(text) => ws.send_text(&text),
            WsOut::Binary(bytes) => ws.send_binary(&bytes),
            WsOut::Close(code, reason) => {
                ws.send_close(code, &reason).ok();
                return false;
            }
        };
        if sent.is_err() {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::super::http_wire::Body;
    use super::super::websocket::{accept_key, new_client_key};
    use super::*;

    /// Builds the specification of the server for the tests.
    fn spec(root: Option<std::path::PathBuf>, has_handler: bool, has_websocket: bool) -> Spec {
        Spec {
            host: "127.0.0.1".to_owned(),
            port: 0,
            root,
            index: "index.html".to_owned(),
            has_handler,
            has_websocket,
            has_on_listen: false,
            ws_path: "/ws".to_owned(),
            cert: None,
            key: None,
            max_body: 64,
            max_response: 1024,
            max_message: 1024,
            max_connections: 8,
            rate_limit: 0,
            request_timeout: Duration::from_secs(5),
            handler_timeout: Duration::from_secs(5),
            headers: vec![("X-Test".to_owned(), "yes".to_owned())],
            max_requests: 0,
            lifetime: None,
        }
    }

    /// Runs a server whose event loop is `respond`, runs `body` against it
    /// and stops it.
    fn serving<R>(
        shared: &Shared,
        respond: impl Fn(Job) + Send,
        body: impl FnOnce(SocketAddr) -> R,
    ) -> R {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let (jobs, queue) = mpsc::channel::<Job>();
        thread::scope(|scope| {
            scope.spawn(|| accept_loop(scope, shared, &listener, &jobs));
            scope.spawn(move || {
                loop {
                    match queue.recv_timeout(Duration::from_millis(20)) {
                        Ok(job) => respond(job),
                        Err(mpsc::RecvTimeoutError::Timeout) if !shared.stopping() => {}
                        Err(_) => break,
                    }
                }
            });
            let result = body(address);
            shared.stop.store(true, Ordering::Release);
            shared.shutdown_streams();
            result
        })
    }

    /// Sends the request to the address and returns the response text.
    fn fetch(address: SocketAddr, request: &str) -> String {
        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).ok();
        text
    }

    /// Returns the status line of the response.
    fn status_of(response: &str) -> &str {
        response.lines().next().unwrap_or_default()
    }

    /// Answers the HTTP job with the echo of the path.
    fn echo_http(job: Job) {
        if let Work::Http(record) = job.work {
            let path = record
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let mut response = Response::text(200, format!("handled {path}"));
            response.set_header("X-Handler", "1");
            job.reply.send(Reply::Http(response)).ok();
        }
    }

    /// Covers the case: files are served and other paths go to the handler.
    #[test]
    fn files_are_served_and_other_paths_go_to_the_handler() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), "<p>home</p>").unwrap();
        let shared = Shared::new(spec(Some(dir.path().to_path_buf()), true, false), None);
        serving(&shared, echo_http, |address| {
            let home = fetch(address, "GET / HTTP/1.1\r\nHost: x\r\n\r\n");
            assert_eq!(status_of(&home), "HTTP/1.1 200 OK");
            assert!(home.contains("Content-Type: text/html"));
            assert!(home.contains("X-Test: yes"));
            assert!(home.ends_with("<p>home</p>"));
            let api = fetch(address, "GET /api/x HTTP/1.1\r\nHost: x\r\n\r\n");
            assert!(api.contains("X-Handler: 1"));
            assert!(api.ends_with("handled /api/x"));
            let head = fetch(address, "HEAD / HTTP/1.1\r\nHost: x\r\n\r\n");
            assert_eq!(status_of(&head), "HTTP/1.1 200 OK");
            assert!(head.contains("Content-Length: 11"));
            assert!(!head.contains("<p>"));
            let outside = fetch(address, "GET /../secret HTTP/1.1\r\nHost: x\r\n\r\n");
            assert!(outside.ends_with("handled /../secret") || status_of(&outside).contains("40"));
        });
        assert_eq!(Counters::get(&shared.counters.static_files), 2);
        assert_eq!(shared.served.load(Ordering::Acquire), 4);
    }

    /// Covers the case: without a handler an unknown path is a 404.
    #[test]
    fn without_a_handler_an_unknown_path_is_a_404() {
        let dir = tempfile::tempdir().unwrap();
        let shared = Shared::new(spec(Some(dir.path().to_path_buf()), false, false), None);
        serving(
            &shared,
            |_| {},
            |address| {
                let response = fetch(address, "GET /nothing HTTP/1.1\r\nHost: x\r\n\r\n");
                assert_eq!(status_of(&response), "HTTP/1.1 404 Not Found");
            },
        );
    }

    /// Covers the case: a body over the limit and a malformed request are refused.
    #[test]
    fn a_body_over_the_limit_and_a_malformed_request_are_refused() {
        let shared = Shared::new(spec(None, true, false), None);
        serving(&shared, echo_http, |address| {
            let large = fetch(address, "POST /p HTTP/1.1\r\nContent-Length: 1000\r\n\r\n");
            assert_eq!(status_of(&large), "HTTP/1.1 413 Content Too Large");
            let bad = fetch(address, "NONSENSE\r\n\r\n");
            assert_eq!(status_of(&bad), "HTTP/1.1 400 Bad Request");
            let both = fetch(
                address,
                "POST /p HTTP/1.1\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n",
            );
            assert_eq!(status_of(&both), "HTTP/1.1 400 Bad Request");
        });
    }

    /// Covers the case: requests over the rate limit get 429 with retry after.
    #[test]
    fn requests_over_the_rate_limit_get_429_with_retry_after() {
        let mut limited = spec(None, true, false);
        limited.rate_limit = 2;
        let shared = Shared::new(limited, None);
        serving(&shared, echo_http, |address| {
            let first = fetch(address, "GET /a HTTP/1.1\r\n\r\n");
            let second = fetch(address, "GET /a HTTP/1.1\r\n\r\n");
            let third = fetch(address, "GET /a HTTP/1.1\r\n\r\n");
            assert_eq!(status_of(&first), "HTTP/1.1 200 OK");
            assert_eq!(status_of(&second), "HTTP/1.1 200 OK");
            assert_eq!(status_of(&third), "HTTP/1.1 429 Too Many Requests");
            assert!(third.contains("Retry-After: "));
        });
        assert_eq!(Counters::get(&shared.counters.rejected), 1);
    }

    /// Covers the case: connections over the limit get 503.
    #[test]
    fn connections_over_the_limit_get_503() {
        let mut small = spec(None, true, false);
        small.max_connections = 1;
        let shared = Shared::new(small, None);
        serving(&shared, echo_http, |address| {
            let _idle = TcpStream::connect(address).unwrap();
            while shared.active.load(Ordering::Acquire) < 1 {
                thread::sleep(Duration::from_millis(5));
            }
            let refused = fetch(address, "GET /a HTTP/1.1\r\n\r\n");
            assert_eq!(status_of(&refused), "HTTP/1.1 503 Service Unavailable");
        });
    }

    /// Covers the case: a handler that is gone gives 503.
    #[test]
    fn a_handler_that_is_gone_gives_503() {
        let shared = Shared::new(spec(None, true, false), None);
        serving(
            &shared,
            |job| {
                job.reply.send(Reply::Failed).ok();
            },
            |address| {
                let response = fetch(address, "GET /a HTTP/1.1\r\n\r\n");
                assert_eq!(status_of(&response), "HTTP/1.1 503 Service Unavailable");
            },
        );
    }

    /// Performs the websocket handshake and returns the stream with the response head.
    fn handshake(address: SocketAddr, path: &str) -> (TcpStream, String) {
        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let key = new_client_key().unwrap();
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).unwrap();
        let mut head = Vec::new();
        let mut byte = [0_u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            if stream.read(&mut byte).unwrap() == 0 {
                break;
            }
            head.push(byte[0]);
        }
        let head = String::from_utf8(head).unwrap();
        assert!(head.contains(&accept_key(&key)) || !head.starts_with("HTTP/1.1 101"));
        (stream, head)
    }

    /// Answers the websocket job with the echo of the message.
    fn ws_responder(job: Job) {
        if let Work::Ws(record) = job.work {
            let kind = record
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let data = record
                .get("data")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let outputs = match kind {
                "open" => vec![WsOut::Text("welcome".to_owned())],
                "text" if data == "bye" => vec![WsOut::Close(4000, "done".to_owned())],
                "text" => vec![WsOut::Text(format!("echo {data}"))],
                _ => Vec::new(),
            };
            job.reply.send(Reply::Ws(outputs)).ok();
        }
    }

    /// Covers the case: a websocket session opens echoes and closes.
    #[test]
    fn a_websocket_session_opens_echoes_and_closes() {
        let shared = Shared::new(spec(None, false, true), None);
        serving(&shared, ws_responder, |address| {
            let (stream, head) = handshake(address, "/ws");
            assert!(head.starts_with("HTTP/1.1 101"));
            let mut client = WsConnection::new(stream, true, 1024);
            assert_eq!(
                client.receive().unwrap(),
                Incoming::Text("welcome".to_owned())
            );
            client.send_text("hello").unwrap();
            assert_eq!(
                client.receive().unwrap(),
                Incoming::Text("echo hello".to_owned())
            );
            client.send_text("bye").unwrap();
            assert_eq!(
                client.receive().unwrap(),
                Incoming::Close(Some(4000), "done".to_owned())
            );
        });
        assert_eq!(Counters::get(&shared.counters.websocket_connections), 1);
        assert_eq!(Counters::get(&shared.counters.websocket_messages), 2);
    }

    /// Covers the case: a websocket client that closes gets the close back.
    #[test]
    fn a_websocket_client_that_closes_gets_the_close_back() {
        let shared = Shared::new(spec(None, false, true), None);
        serving(&shared, ws_responder, |address| {
            let (stream, _) = handshake(address, "/ws");
            let mut client = WsConnection::new(stream, true, 1024);
            assert_eq!(
                client.receive().unwrap(),
                Incoming::Text("welcome".to_owned())
            );
            client.send_close(1000, "").unwrap();
            assert!(matches!(
                client.receive().unwrap(),
                Incoming::Close(Some(1000), _)
            ));
        });
    }

    /// Covers the case: a websocket on another path or without a pipeline is a 404.
    #[test]
    fn a_websocket_on_another_path_or_without_a_pipeline_is_a_404() {
        let shared = Shared::new(spec(None, true, true), None);
        serving(&shared, ws_responder, |address| {
            let (_, head) = handshake(address, "/elsewhere");
            assert!(head.starts_with("HTTP/1.1 404"));
        });
        let without = Shared::new(spec(None, true, false), None);
        serving(&without, echo_http, |address| {
            let (_, head) = handshake(address, "/ws");
            assert!(head.starts_with("HTTP/1.1 404"));
        });
    }

    /// Covers the case: a server that stops ends its websocket sessions with 1001.
    #[test]
    fn a_server_that_stops_ends_its_websocket_sessions_with_1001() {
        let shared = Shared::new(spec(None, false, true), None);
        serving(&shared, ws_responder, |address| {
            let (stream, _) = handshake(address, "/ws");
            let mut client = WsConnection::new(stream, true, 1024);
            assert_eq!(
                client.receive().unwrap(),
                Incoming::Text("welcome".to_owned())
            );
            shared.stop.store(true, Ordering::Release);
            assert!(matches!(
                client.receive().unwrap(),
                Incoming::Close(Some(1001), _)
            ));
        });
    }

    /// Covers the case: the watchdog cancels a handler after its time.
    #[test]
    fn the_watchdog_cancels_a_handler_after_its_time() {
        let shared = Shared::new(spec(None, true, false), None);
        let token = CancelToken::new();
        *locked(&shared.watch) = Some((Instant::now(), token.clone()));
        thread::scope(|scope| {
            scope.spawn(|| watchdog(&shared));
            let reason = token.wait_timeout(Duration::from_secs(5));
            assert_eq!(reason, Some(CancelReason::Timeout));
            shared.finished.store(true, Ordering::Release);
        });
    }

    /// Covers the case: a failed read gives the matching response.
    #[test]
    fn a_failed_read_gives_the_matching_response() {
        assert_eq!(
            failure_response(&ReadFailure::Timeout, 408).bytes(),
            b"Request Timeout"
        );
        assert_eq!(
            failure_response(&ReadFailure::Malformed("odd".to_owned()), 400).bytes(),
            b"odd"
        );
        assert!(matches!(
            failure_response(&ReadFailure::HeadTooLarge, 431).body,
            Body::Bytes(_)
        ));
        assert_eq!(close_code(Some(1005)), 1000);
        assert_eq!(close_code(Some(3001)), 3001);
        assert_eq!(close_code(None), 1000);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
