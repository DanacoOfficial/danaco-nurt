// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/h2engine.rs
// Responsibility:   The HTTP/2 engine of the Node layer: the h2 crate driven by hand over byte buffers, and the H2Engine class that exposes it to scripts.
// Dependencies:     h2, http, bytes, tokio, nurt_js, crate::bindings::fs::codec
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The HTTP/2 engine.
//!
//! The `h2` crate is asynchronous. The engine polls its futures by hand on the
//! loop thread over a transport made of two byte buffers, so there is no
//! runtime and no thread: the owner passes the bytes read from the socket to
//! [`Engine::feed`], writes what [`Engine::output`] returns and collects the
//! events with [`Engine::pump`].
//!
//! The `H2Engine` class of scripts wraps one engine. Its events are plain
//! objects: `{ type: 'headers', id, category, end, headers }` (`category` 0 for a
//! request, 1 for a response, 3 for informational headers; `headers` is a flat
//! list of names and values with the pseudo-headers first), `{ type: 'data', id,
//! data }`, `{ type: 'end', id }`, `{ type: 'trailers', id, headers }`,
//! `{ type: 'close', id, code, peer }`, `{ type: 'ping', payload }`,
//! `{ type: 'goaway', code }`, `{ type: 'settings' }` and
//! `{ type: 'error', message, code }`.

#![allow(
    clippy::cognitive_complexity,
    reason = "the pump polls every source of events of the connection in one place"
)]

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, Wake, Waker};

use bytes::Bytes;
use h2::client::{self, ResponseFuture, SendRequest};
use h2::server::{self, SendResponse};
use h2::{Ping, PingPong, Reason, RecvStream, SendStream};
use http::{HeaderMap, HeaderName, HeaderValue, Method, Request, Response, StatusCode, Uri};
use nurt_js::{
    CallInfo, ClassSpec, JsResult, MemberSpec, PropertyKey, Scope, ScopeExt, Value, native_fn,
};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

use crate::bindings::fs::codec;
use crate::errors;

#[derive(Default)]
struct Buffers {
    inbound: VecDeque<u8>,
    outbound: Vec<u8>,
    closed: bool,
}

/// The transport of the connection: two buffers shared with the engine.
struct MemoryIo(Rc<RefCell<Buffers>>);

impl AsyncRead for MemoryIo {
    /// Reads the available bytes into the buffer.
    fn poll_read(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let mut shared = self.0.borrow_mut();
        if shared.inbound.is_empty() {
            return if shared.closed {
                Poll::Ready(Ok(()))
            } else {
                Poll::Pending
            };
        }
        let count = shared.inbound.len().min(buffer.remaining());
        let chunk: Vec<u8> = shared.inbound.drain(..count).collect();
        buffer.put_slice(&chunk);
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for MemoryIo {
    /// Writes the data to the output buffer.
    fn poll_write(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        self.0.borrow_mut().outbound.extend_from_slice(data);
        Poll::Ready(Ok(data.len()))
    }

    /// Flushes the output, which completes immediately.
    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    /// Shuts down the output, which completes immediately.
    fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

struct Flag(AtomicBool);

impl Wake for Flag {
    /// Marks the waker as woken.
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// Marks the waker as woken through a reference.
    fn wake_by_ref(self: &Arc<Self>) {
        self.0.store(true, Ordering::SeqCst);
    }
}

type ClientHandshake = Pin<
    Box<
        dyn Future<
            Output = Result<(SendRequest<Bytes>, client::Connection<MemoryIo, Bytes>), h2::Error>,
        >,
    >,
>;
type ServerHandshake =
    Pin<Box<dyn Future<Output = Result<server::Connection<MemoryIo, Bytes>, h2::Error>>>>;

enum Connection {
    ClientHandshake(ClientHandshake),
    Client {
        connection: Box<client::Connection<MemoryIo, Bytes>>,
        sender: SendRequest<Bytes>,
    },
    ServerHandshake(ServerHandshake),
    Server(Box<server::Connection<MemoryIo, Bytes>>),
    Closed,
}

/// An event for the script.
pub(crate) enum Event {
    Headers {
        id: u32,
        category: u32,
        end: bool,
        headers: Vec<(String, String)>,
    },
    Data {
        id: u32,
        data: Vec<u8>,
    },
    End {
        id: u32,
    },
    Trailers {
        id: u32,
        headers: Vec<(String, String)>,
    },
    Close {
        id: u32,
        code: u32,
        peer: bool,
    },
    Ping {
        payload: Vec<u8>,
    },
    Goaway {
        code: u32,
    },
    Settings,
    Error {
        message: String,
        code: u32,
    },
}

#[derive(Default)]
struct StreamParts {
    receiver: Option<RecvStream>,
    sender: Option<SendStream<Bytes>>,
    response: Option<ResponseFuture>,
    responder: Option<SendResponse<Bytes>>,
    remote_ended: bool,
    local_ended: bool,
}

/// One HTTP/2 connection.
pub(crate) struct Engine {
    io: Rc<RefCell<Buffers>>,
    flag: Arc<Flag>,
    connection: Connection,
    streams: BTreeMap<u32, StreamParts>,
    events: Vec<Event>,
    pings: Option<PingPong>,
    awaiting_pong: bool,
    announced_settings: bool,
    server: bool,
    ended: bool,
}

/// Converts the header map into a vector of name and value pairs.
fn header_pairs(map: &HeaderMap) -> Vec<(String, String)> {
    map.iter()
        .map(|(name, value)| {
            (
                name.as_str().to_owned(),
                String::from_utf8_lossy(value.as_bytes()).into_owned(),
            )
        })
        .collect()
}

/// Fills the header map with the given name and value pairs.
fn fill(map: &mut HeaderMap, pairs: &[(String, String)]) {
    for (name, value) in pairs {
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(value),
        ) {
            map.append(name, value);
        }
    }
}

impl Engine {
    /// A client or server connection with the given settings.
    pub(crate) fn new(server: bool, settings: &Settings) -> Engine {
        let io = Rc::new(RefCell::new(Buffers::default()));
        let transport = MemoryIo(io.clone());
        let connection = if server {
            let mut builder = server::Builder::new();
            builder.initial_window_size(settings.initial_window_size);
            builder.max_frame_size(settings.max_frame_size);
            builder.max_concurrent_streams(settings.max_concurrent_streams);
            if let Some(size) = settings.max_header_list_size {
                builder.max_header_list_size(size);
            }
            if settings.enable_connect_protocol {
                builder.enable_connect_protocol();
            }
            Connection::ServerHandshake(Box::pin(builder.handshake::<_, Bytes>(transport)))
        } else {
            let mut builder = client::Builder::new();
            builder.initial_window_size(settings.initial_window_size);
            builder.max_frame_size(settings.max_frame_size);
            builder.enable_push(settings.enable_push);
            if let Some(size) = settings.max_header_list_size {
                builder.max_header_list_size(size);
            }
            Connection::ClientHandshake(Box::pin(builder.handshake::<_, Bytes>(transport)))
        };
        let mut engine = Engine {
            io,
            flag: Arc::new(Flag(AtomicBool::new(true))),
            connection,
            streams: BTreeMap::new(),
            events: Vec::new(),
            pings: None,
            awaiting_pong: false,
            announced_settings: false,
            server,
            ended: false,
        };
        engine.pump();
        engine
    }

    /// Passes bytes received from the peer.
    pub(crate) fn feed(&mut self, data: &[u8]) {
        self.io.borrow_mut().inbound.extend(data.iter().copied());
        self.flag.0.store(true, Ordering::SeqCst);
        self.pump();
    }

    /// Tells the engine that the peer closed the transport.
    pub(crate) fn close_input(&mut self) {
        self.io.borrow_mut().closed = true;
        self.flag.0.store(true, Ordering::SeqCst);
        self.pump();
    }

    /// The bytes to send to the peer.
    pub(crate) fn output(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.io.borrow_mut().outbound)
    }

    /// Takes the events that were produced since the last call.
    pub(crate) fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Returns the number of the open streams.
    pub(crate) fn stream_count(&self) -> usize {
        self.streams.len()
    }

    /// Ends the connection after the given error and records the failure event.
    fn fail(&mut self, error: &h2::Error) {
        if self.ended {
            return;
        }
        self.ended = true;
        let code = error.reason().map_or(2, u32::from);
        self.events.push(Event::Error {
            message: error.to_string(),
            code,
        });
    }

    /// Polls every source of events until none makes progress.
    pub(crate) fn pump(&mut self) {
        let waker = Waker::from(self.flag.clone());
        let mut context = Context::from_waker(&waker);
        for _ in 0..64 {
            self.flag.0.store(false, Ordering::SeqCst);
            self.poll_connection(&mut context);
            self.poll_streams(&mut context);
            if !self.flag.0.load(Ordering::SeqCst) {
                break;
            }
        }
    }

    /// Polls the connection state and processes the frames that became available.
    fn poll_connection(&mut self, context: &mut Context<'_>) {
        match std::mem::replace(&mut self.connection, Connection::Closed) {
            Connection::ClientHandshake(mut future) => match future.as_mut().poll(context) {
                Poll::Ready(Ok((sender, mut connection))) => {
                    self.pings = connection.ping_pong();
                    self.connection = Connection::Client {
                        connection: Box::new(connection),
                        sender,
                    };
                    self.flag.0.store(true, Ordering::SeqCst);
                }
                Poll::Ready(Err(error)) => self.fail(&error),
                Poll::Pending => self.connection = Connection::ClientHandshake(future),
            },
            Connection::Client {
                mut connection,
                sender,
            } => {
                match Pin::new(&mut *connection).poll(context) {
                    Poll::Ready(Ok(())) => self.finish(),
                    Poll::Ready(Err(error)) => self.fail(&error),
                    Poll::Pending => self.connection = Connection::Client { connection, sender },
                }
                self.announce_settings();
            }
            Connection::ServerHandshake(mut future) => match future.as_mut().poll(context) {
                Poll::Ready(Ok(mut connection)) => {
                    self.pings = connection.ping_pong();
                    self.connection = Connection::Server(Box::new(connection));
                    self.flag.0.store(true, Ordering::SeqCst);
                }
                Poll::Ready(Err(error)) => self.fail(&error),
                Poll::Pending => self.connection = Connection::ServerHandshake(future),
            },
            Connection::Server(mut connection) => {
                let mut open = true;
                loop {
                    match connection.poll_accept(context) {
                        Poll::Ready(Some(Ok((request, responder)))) => {
                            self.accept(request, responder)
                        }
                        Poll::Ready(Some(Err(error))) => {
                            self.fail(&error);
                            open = false;
                            break;
                        }
                        Poll::Ready(None) => {
                            self.finish();
                            open = false;
                            break;
                        }
                        Poll::Pending => break,
                    }
                }
                if open {
                    self.connection = Connection::Server(connection);
                }
                self.announce_settings();
            }
            Connection::Closed => {}
        }
    }

    /// Records the settings event once the peer settings are known.
    fn announce_settings(&mut self) {
        if !self.announced_settings
            && matches!(
                self.connection,
                Connection::Client { .. } | Connection::Server(_)
            )
        {
            self.announced_settings = true;
            self.events.push(Event::Settings);
        }
    }

    /// Marks the connection as ended and records the closing event.
    fn finish(&mut self) {
        if !self.ended {
            self.ended = true;
            self.events.push(Event::Goaway { code: 0 });
        }
    }

    /// Accepts the request together with its responder and registers the new stream.
    fn accept(&mut self, request: Request<RecvStream>, responder: SendResponse<Bytes>) {
        let id = responder.stream_id().as_u32();
        let (parts, receiver) = request.into_parts();
        let mut headers = vec![(":method".to_owned(), parts.method.as_str().to_owned())];
        if let Some(scheme) = parts.uri.scheme_str() {
            headers.push((":scheme".to_owned(), scheme.to_owned()));
        }
        if let Some(authority) = parts.uri.authority() {
            headers.push((":authority".to_owned(), authority.as_str().to_owned()));
        }
        headers.push((
            ":path".to_owned(),
            parts
                .uri
                .path_and_query()
                .map_or("/", |path| path.as_str())
                .to_owned(),
        ));
        headers.extend(header_pairs(&parts.headers));
        let end = receiver.is_end_stream();
        self.events.push(Event::Headers {
            id,
            category: 0,
            end,
            headers,
        });
        self.streams.insert(
            id,
            StreamParts {
                receiver: Some(receiver),
                responder: Some(responder),
                remote_ended: end,
                ..StreamParts::default()
            },
        );
    }

    /// Polls the open streams for data and events.
    fn poll_streams(&mut self, context: &mut Context<'_>) {
        self.poll_streams_ids(context);
        self.poll_streams_step_2(context);
    }

    /// Performs the step of `poll_streams` that is number 1.
    fn poll_streams_ids(&mut self, context: &mut Context<'_>) {
        let ids: Vec<u32> = self.streams.keys().copied().collect();
        for id in ids {
            let Some(parts) = self.streams.get_mut(&id) else {
                continue;
            };
            if let Some(response) = parts.response.as_mut() {
                match Pin::new(response).poll(context) {
                    Poll::Ready(Ok(response)) => {
                        let (head, receiver) = response.into_parts();
                        let mut headers =
                            vec![(":status".to_owned(), head.status.as_u16().to_string())];
                        headers.extend(header_pairs(&head.headers));
                        let end = receiver.is_end_stream();
                        parts.response = None;
                        parts.receiver = Some(receiver);
                        parts.remote_ended = end;
                        self.events.push(Event::Headers {
                            id,
                            category: 1,
                            end,
                            headers,
                        });
                    }
                    Poll::Ready(Err(error)) => {
                        parts.response = None;
                        let code = error.reason().map_or(2, u32::from);
                        let peer = error.is_remote();
                        self.events.push(Event::Close { id, code, peer });
                        self.streams.remove(&id);
                        continue;
                    }
                    Poll::Pending => {}
                }
            }
            let Some(parts) = self.streams.get_mut(&id) else {
                continue;
            };
            if !parts.remote_ended {
                let mut reset = None;
                if let Some(receiver) = parts.receiver.as_mut() {
                    loop {
                        match receiver.poll_data(context) {
                            Poll::Ready(Some(Ok(data))) => {
                                let length = data.len();
                                receiver.flow_control().release_capacity(length).ok();
                                self.events.push(Event::Data {
                                    id,
                                    data: data.to_vec(),
                                });
                            }
                            Poll::Ready(Some(Err(error))) => {
                                reset = Some(error);
                                break;
                            }
                            Poll::Ready(None) => {
                                match receiver.poll_trailers(context) {
                                    Poll::Ready(Ok(Some(trailers))) => {
                                        self.events.push(Event::Trailers {
                                            id,
                                            headers: header_pairs(&trailers),
                                        });
                                        parts.remote_ended = true;
                                    }
                                    Poll::Ready(Ok(None)) => {
                                        self.events.push(Event::End { id });
                                        parts.remote_ended = true;
                                    }
                                    Poll::Ready(Err(error)) => reset = Some(error),
                                    Poll::Pending => {}
                                }
                                break;
                            }
                            Poll::Pending => break,
                        }
                    }
                }
                if let Some(error) = reset {
                    let code = error.reason().map_or(2, u32::from);
                    self.events.push(Event::Close {
                        id,
                        code,
                        peer: error.is_remote(),
                    });
                    self.streams.remove(&id);
                    continue;
                }
            }
            if let Some(parts) = self.streams.get_mut(&id)
                && parts.remote_ended
                && parts.local_ended
            {
                self.events.push(Event::Close {
                    id,
                    code: 0,
                    peer: false,
                });
                self.streams.remove(&id);
            }
        }
    }

    /// Performs the step of `poll_streams` that is number 2.
    fn poll_streams_step_2(&mut self, context: &mut Context<'_>) {
        if self.awaiting_pong {
            let answer = self.pings.as_mut().map(|pings| pings.poll_pong(context));
            if let Some(Poll::Ready(result)) = answer {
                self.awaiting_pong = false;
                if result.is_ok() {
                    self.events.push(Event::Ping {
                        payload: vec![0; 8],
                    });
                }
            }
        }
    }

    /// Opens a client stream; returns its identifier or a negative code.
    pub(crate) fn request(&mut self, headers: &[(String, String)], end: bool) -> i64 {
        let Connection::Client { sender, .. } = &mut self.connection else {
            return -501;
        };
        let find = |name: &str| {
            headers
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        };
        let method = find(":method")
            .and_then(|text| Method::from_bytes(text.as_bytes()).ok())
            .unwrap_or(Method::GET);
        let uri = Uri::builder()
            .scheme(
                find(":scheme")
                    .unwrap_or_else(|| "https".to_owned())
                    .as_str(),
            )
            .authority(
                find(":authority")
                    .unwrap_or_else(|| "localhost".to_owned())
                    .as_str(),
            )
            .path_and_query(find(":path").unwrap_or_else(|| "/".to_owned()).as_str())
            .build();
        let Ok(uri) = uri else { return -501 };
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(map) = builder.headers_mut() {
            let regular: Vec<(String, String)> = headers
                .iter()
                .filter(|(key, _)| !key.starts_with(':'))
                .cloned()
                .collect();
            fill(map, &regular);
        }
        let Ok(request) = builder.body(()) else {
            return -501;
        };
        match sender.send_request(request, end) {
            Ok((response, sender_stream)) => {
                let id = sender_stream.stream_id().as_u32();
                self.streams.insert(
                    id,
                    StreamParts {
                        response: Some(response),
                        sender: if end { None } else { Some(sender_stream) },
                        local_ended: end,
                        ..StreamParts::default()
                    },
                );
                self.pump();
                i64::from(id)
            }
            Err(_) => -509,
        }
    }

    /// Sends the response headers of a server stream.
    pub(crate) fn respond(&mut self, id: u32, headers: &[(String, String)], end: bool) -> i64 {
        let Some(parts) = self.streams.get_mut(&id) else {
            return -510;
        };
        let Some(mut responder) = parts.responder.take() else {
            return -510;
        };
        let status = headers
            .iter()
            .find(|(key, _)| key == ":status")
            .and_then(|(_, value)| value.parse::<u16>().ok())
            .and_then(|code| StatusCode::from_u16(code).ok())
            .unwrap_or(StatusCode::OK);
        let mut response = Response::new(());
        *response.status_mut() = status;
        let regular: Vec<(String, String)> = headers
            .iter()
            .filter(|(key, _)| !key.starts_with(':'))
            .cloned()
            .collect();
        fill(response.headers_mut(), &regular);
        match responder.send_response(response, end) {
            Ok(sender) => {
                parts.sender = if end { None } else { Some(sender) };
                parts.local_ended = end;
                self.pump();
                0
            }
            Err(_) => -510,
        }
    }

    /// Sends informational headers (1xx) of a server stream.
    pub(crate) fn info(&mut self, id: u32, headers: &[(String, String)]) -> i64 {
        let Some(parts) = self.streams.get_mut(&id) else {
            return -510;
        };
        let Some(responder) = parts.responder.as_mut() else {
            return -510;
        };
        let status = headers
            .iter()
            .find(|(key, _)| key == ":status")
            .and_then(|(_, value)| value.parse::<u16>().ok())
            .and_then(|code| StatusCode::from_u16(code).ok())
            .unwrap_or(StatusCode::CONTINUE);
        let mut response = Response::new(());
        *response.status_mut() = status;
        match responder.send_informational(response) {
            Ok(()) => {
                self.pump();
                0
            }
            Err(_) => -510,
        }
    }

    /// Sends body data; `end` ends the stream.
    pub(crate) fn data(&mut self, id: u32, data: &[u8], end: bool) -> i64 {
        let Some(parts) = self.streams.get_mut(&id) else {
            return -510;
        };
        let Some(sender) = parts.sender.as_mut() else {
            return -510;
        };
        sender.reserve_capacity(data.len());
        if sender.send_data(Bytes::copy_from_slice(data), end).is_err() {
            return -510;
        }
        if end {
            parts.sender = None;
            parts.local_ended = true;
        }
        self.pump();
        0
    }

    /// Sends the trailers of a stream and ends it.
    pub(crate) fn trailers(&mut self, id: u32, headers: &[(String, String)]) -> i64 {
        let Some(parts) = self.streams.get_mut(&id) else {
            return -510;
        };
        let Some(mut sender) = parts.sender.take() else {
            return -510;
        };
        let mut map = HeaderMap::new();
        fill(&mut map, headers);
        parts.local_ended = true;
        let result = if map.is_empty() {
            sender.send_data(Bytes::new(), true)
        } else {
            sender.send_trailers(map)
        };
        self.pump();
        if result.is_ok() { 0 } else { -510 }
    }

    /// Resets a stream.
    pub(crate) fn reset(&mut self, id: u32, code: u32) {
        if let Some(mut parts) = self.streams.remove(&id) {
            let reason = Reason::from(code);
            if let Some(sender) = parts.sender.as_mut() {
                sender.send_reset(reason);
            } else if let Some(responder) = parts.responder.as_mut() {
                responder.send_reset(reason);
            }
            self.events.push(Event::Close {
                id,
                code,
                peer: false,
            });
        }
        self.pump();
    }

    /// Sends a PING.
    pub(crate) fn ping(&mut self) -> bool {
        if self.awaiting_pong {
            return false;
        }
        let sent = self
            .pings
            .as_mut()
            .is_some_and(|pings| pings.send_ping(Ping::opaque()).is_ok());
        if sent {
            self.awaiting_pong = true;
            self.pump();
        }
        sent
    }

    /// Sends a GOAWAY and stops accepting streams.
    pub(crate) fn goaway(&mut self, code: u32) {
        // A client connection has no GOAWAY of its own in `h2`; it ends when dropped.
        if let Connection::Server(connection) = &mut self.connection {
            if code == 0 {
                connection.graceful_shutdown();
            } else {
                connection.abrupt_shutdown(Reason::from(code));
            }
        }
        self.pump();
    }

    /// Drops the connection.
    pub(crate) fn shutdown(&mut self) {
        self.connection = Connection::Closed;
        self.streams.clear();
    }

    /// Returns whether the engine works on the server side.
    pub(crate) fn is_server(&self) -> bool {
        self.server
    }
}

/// The settings that a connection starts with.
pub(crate) struct Settings {
    pub(crate) initial_window_size: u32,
    pub(crate) max_frame_size: u32,
    pub(crate) max_concurrent_streams: u32,
    pub(crate) max_header_list_size: Option<u32>,
    pub(crate) enable_push: bool,
    pub(crate) enable_connect_protocol: bool,
}

// The class of scripts.

struct Handle {
    engine: RefCell<Engine>,
}

/// Returns the engine handle wrapped in the given value.
fn handle_of(scope: &mut dyn Scope, value: Value) -> JsResult<Rc<Handle>> {
    scope
        .wrapped(value)?
        .and_then(|data| data.downcast::<Handle>().ok())
        .ok_or_else(|| errors::invalid_this("H2Engine"))
}

/// Returns the numeric property with the given name of the object when present.
fn number_property(scope: &mut dyn Scope, object: Value, name: &str) -> Option<f64> {
    let value = scope.get_named(object, name).ok()?;
    scope.as_number(value)
}

/// Constructs the engine from the arguments of the call.
fn construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let server = call.arg(scope, 0);
    let server = scope.to_boolean(server);
    let options = call.arg(scope, 1);
    let read = |scope: &mut dyn Scope, name: &str, default: f64| {
        number_property(scope, options, name).unwrap_or(default)
    };
    let settings = Settings {
        initial_window_size: num_traits::AsPrimitive::<u32>::as_(read(
            scope,
            "initialWindowSize",
            65_535.0,
        )),
        max_frame_size: num_traits::AsPrimitive::<u32>::as_(read(scope, "maxFrameSize", 16_384.0)),
        max_concurrent_streams: num_traits::AsPrimitive::<u32>::as_(read(
            scope,
            "maxConcurrentStreams",
            4_294_967_295.0,
        )),
        max_header_list_size: number_property(scope, options, "maxHeaderListSize")
            .map(num_traits::AsPrimitive::<u32>::as_),
        enable_push: read(scope, "enablePush", 1.0) != 0.0,
        enable_connect_protocol: read(scope, "enableConnectProtocol", 0.0) != 0.0,
    };
    let engine = Engine::new(server, &settings);
    scope.wrap(
        call.this,
        Rc::new(Handle {
            engine: RefCell::new(engine),
        }),
    )?;
    Ok(call.this)
}

/// Converts the given list value into name and value pairs.
fn pairs_of(scope: &mut dyn Scope, list: Value) -> JsResult<Vec<(String, String)>> {
    let count = scope.array_length(list)?;
    let mut pairs = Vec::new();
    let mut index = 0;
    while index + 1 < count {
        let name = scope.get(list, PropertyKey::Index(index))?;
        let value = scope.get(list, PropertyKey::Index(index + 1))?;
        pairs.push((scope.to_rust_string(name)?, scope.to_rust_string(value)?));
        index += 2;
    }
    Ok(pairs)
}

/// Converts the name and value pairs into an array value.
fn pairs_array(scope: &mut dyn Scope, pairs: &[(String, String)]) -> JsResult<Value> {
    let mut items = Vec::with_capacity(pairs.len() * 2);
    for (name, value) in pairs {
        items.push(scope.string(name)?);
        items.push(scope.string(value)?);
    }
    scope.new_array_from(&items)
}

/// Returns the bytes of the given buffer value.
fn bytes_of(scope: &mut dyn Scope, value: Value) -> JsResult<Vec<u8>> {
    let mut out = Vec::new();
    if scope.with_bytes(value, &mut |bytes: &mut [u8]| out.extend_from_slice(bytes)) {
        Ok(out)
    } else {
        Err(errors::invalid_arg_type(
            scope,
            "data",
            &["Buffer", "TypedArray", "ArrayBuffer"],
            value,
        ))
    }
}

/// Converts the event into an object value.
fn event_object(scope: &mut dyn Scope, event: Event) -> JsResult<Value> {
    let object = scope.new_object()?;
    match event {
        Event::Headers {
            id,
            category,
            end,
            headers,
        } => {
            scope.set_string(object, "type", "headers")?;
            scope.set_number(object, "id", f64::from(id))?;
            scope.set_number(object, "category", f64::from(category))?;
            scope.set_bool(object, "end", end)?;
            let list = pairs_array(scope, &headers)?;
            scope.set_named(object, "headers", list)?;
        }
        Event::Data { id, data } => {
            scope.set_string(object, "type", "data")?;
            scope.set_number(object, "id", f64::from(id))?;
            let buffer = scope.new_array_buffer_from_vec(data)?;
            scope.set_named(object, "data", buffer)?;
        }
        Event::End { id } => {
            scope.set_string(object, "type", "end")?;
            scope.set_number(object, "id", f64::from(id))?;
        }
        Event::Trailers { id, headers } => {
            scope.set_string(object, "type", "trailers")?;
            scope.set_number(object, "id", f64::from(id))?;
            let list = pairs_array(scope, &headers)?;
            scope.set_named(object, "headers", list)?;
        }
        Event::Close { id, code, peer } => {
            scope.set_string(object, "type", "close")?;
            scope.set_number(object, "id", f64::from(id))?;
            scope.set_number(object, "code", f64::from(code))?;
            scope.set_bool(object, "peer", peer)?;
        }
        Event::Ping { payload } => {
            scope.set_string(object, "type", "ping")?;
            let buffer = codec::make_buffer(scope, payload)?;
            scope.set_named(object, "payload", buffer)?;
        }
        Event::Goaway { code } => {
            scope.set_string(object, "type", "goaway")?;
            scope.set_number(object, "code", f64::from(code))?;
        }
        Event::Settings => scope.set_string(object, "type", "settings")?,
        Event::Error { message, code } => {
            scope.set_string(object, "type", "error")?;
            scope.set_string(object, "message", &message)?;
            scope.set_number(object, "code", f64::from(code))?;
        }
    }
    Ok(object)
}

/// Returns the engine handle wrapped in the receiver of the call.
fn this_engine(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Rc<Handle>> {
    handle_of(scope, call.this)
}

/// Defines `H2Engine` on `exports`.
pub(crate) fn register(scope: &mut dyn Scope, exports: Value) -> JsResult<()> {
    let methods: Vec<(&str, nurt_js::NativeFn)> = vec![
        (
            "feed",
            native_fn(|scope, call| {
                let handle = this_engine(scope, call)?;
                let value = call.arg(scope, 0);
                let bytes = bytes_of(scope, value)?;
                handle.engine.borrow_mut().feed(&bytes);
                Ok(scope.undefined())
            }),
        ),
        (
            "closeInput",
            native_fn(|scope, call| {
                this_engine(scope, call)?.engine.borrow_mut().close_input();
                Ok(scope.undefined())
            }),
        ),
        (
            "output",
            native_fn(|scope, call| {
                let bytes = this_engine(scope, call)?.engine.borrow_mut().output();
                if bytes.is_empty() {
                    Ok(scope.null())
                } else {
                    codec::make_buffer(scope, bytes)
                }
            }),
        ),
        (
            "events",
            native_fn(|scope, call| {
                let events = this_engine(scope, call)?.engine.borrow_mut().take_events();
                let mut items = Vec::with_capacity(events.len());
                for event in events {
                    items.push(event_object(scope, event)?);
                }
                scope.new_array_from(&items)
            }),
        ),
        (
            "request",
            native_fn(|scope, call| {
                let handle = this_engine(scope, call)?;
                let list = call.arg(scope, 0);
                let headers = pairs_of(scope, list)?;
                let end = call.arg(scope, 1);
                let end = scope.to_boolean(end);
                let result = handle.engine.borrow_mut().request(&headers, end);
                Ok(scope.number(result as f64))
            }),
        ),
        (
            "respond",
            native_fn(|scope, call| {
                let handle = this_engine(scope, call)?;
                let id = call.arg(scope, 0);
                let id = num_traits::AsPrimitive::<u32>::as_(scope.to_number(id)?);
                let list = call.arg(scope, 1);
                let headers = pairs_of(scope, list)?;
                let end = call.arg(scope, 2);
                let end = scope.to_boolean(end);
                let result = handle.engine.borrow_mut().respond(id, &headers, end);
                Ok(scope.number(result as f64))
            }),
        ),
        (
            "info",
            native_fn(|scope, call| {
                let handle = this_engine(scope, call)?;
                let id = call.arg(scope, 0);
                let id = num_traits::AsPrimitive::<u32>::as_(scope.to_number(id)?);
                let list = call.arg(scope, 1);
                let headers = pairs_of(scope, list)?;
                let result = handle.engine.borrow_mut().info(id, &headers);
                Ok(scope.number(result as f64))
            }),
        ),
        (
            "data",
            native_fn(|scope, call| {
                let handle = this_engine(scope, call)?;
                let id = call.arg(scope, 0);
                let id = num_traits::AsPrimitive::<u32>::as_(scope.to_number(id)?);
                let value = call.arg(scope, 1);
                let bytes = bytes_of(scope, value)?;
                let end = call.arg(scope, 2);
                let end = scope.to_boolean(end);
                let result = handle.engine.borrow_mut().data(id, &bytes, end);
                Ok(scope.number(result as f64))
            }),
        ),
        (
            "trailers",
            native_fn(|scope, call| {
                let handle = this_engine(scope, call)?;
                let id = call.arg(scope, 0);
                let id = num_traits::AsPrimitive::<u32>::as_(scope.to_number(id)?);
                let list = call.arg(scope, 1);
                let headers = pairs_of(scope, list)?;
                let result = handle.engine.borrow_mut().trailers(id, &headers);
                Ok(scope.number(result as f64))
            }),
        ),
        (
            "reset",
            native_fn(|scope, call| {
                let handle = this_engine(scope, call)?;
                let id = call.arg(scope, 0);
                let id = num_traits::AsPrimitive::<u32>::as_(scope.to_number(id)?);
                let code = call.arg(scope, 1);
                let code = num_traits::AsPrimitive::<u32>::as_(scope.to_number(code)?);
                handle.engine.borrow_mut().reset(id, code);
                Ok(scope.undefined())
            }),
        ),
        (
            "ping",
            native_fn(|scope, call| {
                let sent = this_engine(scope, call)?.engine.borrow_mut().ping();
                Ok(scope.boolean(sent))
            }),
        ),
        (
            "goaway",
            native_fn(|scope, call| {
                let handle = this_engine(scope, call)?;
                let code = call.arg(scope, 0);
                let code = num_traits::AsPrimitive::<u32>::as_(scope.to_number(code)?);
                handle.engine.borrow_mut().goaway(code);
                Ok(scope.undefined())
            }),
        ),
        (
            "streamCount",
            native_fn(|scope, call| {
                let count = this_engine(scope, call)?.engine.borrow().stream_count();
                Ok(scope.number(count as f64))
            }),
        ),
        (
            "shutdown",
            native_fn(|scope, call| {
                this_engine(scope, call)?.engine.borrow_mut().shutdown();
                Ok(scope.undefined())
            }),
        ),
        (
            "isServer",
            native_fn(|scope, call| {
                let server = this_engine(scope, call)?.engine.borrow().is_server();
                Ok(scope.boolean(server))
            }),
        ),
    ];
    let mut spec = ClassSpec::new("H2Engine", 2, native_fn(construct));
    for (name, callback) in methods {
        spec = spec.with_member(MemberSpec::method(name, callback));
    }
    let class = scope.new_class(spec)?;
    scope.set_named(exports, "H2Engine", class)
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "a failed step must fail the test"
)]
mod tests {
    use super::*;

    /// Returns the default settings used by the tests.
    fn defaults() -> Settings {
        Settings {
            initial_window_size: 65_535,
            max_frame_size: 16_384,
            max_concurrent_streams: 100,
            max_header_list_size: None,
            enable_push: false,
            enable_connect_protocol: false,
        }
    }

    /// Moves the output of each side to the other until both are quiet.
    fn exchange(client: &mut Engine, server: &mut Engine) -> (Vec<Event>, Vec<Event>) {
        let (mut from_client, mut from_server) = (Vec::new(), Vec::new());
        for _ in 0..16 {
            let to_server = client.output();
            let to_client = server.output();
            if to_server.is_empty() && to_client.is_empty() {
                break;
            }
            if !to_server.is_empty() {
                server.feed(&to_server);
            }
            if !to_client.is_empty() {
                client.feed(&to_client);
            }
            from_client.extend(client.take_events());
            from_server.extend(server.take_events());
        }
        (from_client, from_server)
    }

    /// Converts the given pairs of text into owned name and value pairs.
    fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
        items
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    /// Covers the case: request response trailers and close.
    #[test]
    fn request_response_trailers_and_close() {
        let mut client = Engine::new(false, &defaults());
        let mut server = Engine::new(true, &defaults());
        exchange(&mut client, &mut server);
        let request = pairs(&[
            (":method", "POST"),
            (":scheme", "http"),
            (":authority", "localhost"),
            (":path", "/x"),
            ("x-a", "1"),
        ]);
        let id = client.request(&request, false);
        assert!(id > 0, "stream id {id}");
        let id = u32::try_from(id).unwrap();
        assert_eq!(client.data(id, b"hello", true), 0);
        let (_, server_events) = exchange(&mut client, &mut server);
        let headers = server_events
            .iter()
            .find_map(|event| match event {
                Event::Headers {
                    headers,
                    category: 0,
                    ..
                } => Some(headers.clone()),
                _ => None,
            })
            .expect("the request headers reach the server");
        assert!(headers.contains(&(":method".to_owned(), "POST".to_owned())));
        assert!(headers.contains(&("x-a".to_owned(), "1".to_owned())));
        let body: Vec<u8> = server_events
            .iter()
            .filter_map(|event| match event {
                Event::Data { data, .. } => Some(data.clone()),
                _ => None,
            })
            .flatten()
            .collect();
        assert_eq!(body, b"hello");
        assert_eq!(
            server.respond(id, &pairs(&[(":status", "201"), ("x-b", "2")]), false),
            0
        );
        assert_eq!(server.data(id, b"world", false), 0);
        assert_eq!(server.trailers(id, &pairs(&[("x-t", "done")])), 0);
        let (client_events, _) = exchange(&mut client, &mut server);
        let status = client_events.iter().find_map(|event| match event {
            Event::Headers {
                headers,
                category: 1,
                ..
            } => headers.first().cloned(),
            _ => None,
        });
        assert_eq!(status, Some((":status".to_owned(), "201".to_owned())));
        assert!(
            client_events
                .iter()
                .any(|event| matches!(event, Event::Data { data, .. } if data == b"world"))
        );
        assert!(client_events.iter().any(
            |event| matches!(event, Event::Trailers { headers, .. } if headers[0].0 == "x-t")
        ));
        assert!(
            client_events
                .iter()
                .any(|event| matches!(event, Event::Close { code: 0, .. }))
        );
    }

    /// Covers the case: reset reaches the peer.
    #[test]
    fn reset_reaches_the_peer() {
        let mut client = Engine::new(false, &defaults());
        let mut server = Engine::new(true, &defaults());
        exchange(&mut client, &mut server);
        let request = pairs(&[
            (":method", "GET"),
            (":scheme", "http"),
            (":authority", "localhost"),
            (":path", "/"),
        ]);
        let id = u32::try_from(client.request(&request, true)).unwrap();
        exchange(&mut client, &mut server);
        server.reset(id, 8);
        let (client_events, _) = exchange(&mut client, &mut server);
        assert!(client_events.iter().any(|event| matches!(
            event,
            Event::Close {
                code: 8,
                peer: true,
                ..
            }
        )));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
