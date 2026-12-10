// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/http_parser.rs
// Responsibility:   The internalBinding('http_parser') binding: an incremental HTTP/1.1 parser and the connections list.
// Dependencies:     nurt_js, crate::environment, crate::bindings::fs::codec
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `http_parser` binding.
//!
//! `new HTTPParser()` parses requests (`HTTPParser.REQUEST`) or responses
//! (`HTTPParser.RESPONSE`) after `initialize(type, resource, maxHeaderSize)`.
//! `execute(buffer)` consumes the bytes and calls the callbacks that
//! `lib/_http_common.js` stores at the indexes of the parser object:
//!
//! | Index | Callback |
//! |---|---|
//! | 0 `kOnMessageBegin` | a message starts |
//! | 2 `kOnHeadersComplete` | `(major, minor, headers, method, url, statusCode, statusMessage, upgrade, keepAlive)`; a result of 1 skips the body, 2 also ends parsing (upgrade) |
//! | 3 `kOnBody` | a `Buffer` of body bytes |
//! | 4 `kOnMessageComplete` | the message ends |
//!
//! `execute` returns the count of bytes consumed, or an `Error` with `code`
//! (`HPE_...`), `reason` and `bytesParsed`. Bodies are framed by
//! `Content-Length`, `Transfer-Encoding: chunked`, or for responses by the
//! end of the connection (`finish()`). `consume` is a no-op: the socket
//! delivers its data through `execute`. `ConnectionsList` keeps the parsers of
//! a server for `closeIdleConnections`.

use std::cell::RefCell;
use std::rc::Rc;

use nurt_js::{
    CallInfo, ClassSpec, ErrorKind, ErrorSpec, JsResult, MemberSpec, Persistent, PropertyKey,
    Scope, ScopeExt, Value, native_fn,
};

use crate::environment::Environment;

/// The methods in the order of `allMethods` of llhttp.
const METHODS: [&str; 46] = [
    "DELETE",
    "GET",
    "HEAD",
    "POST",
    "PUT",
    "CONNECT",
    "OPTIONS",
    "TRACE",
    "COPY",
    "LOCK",
    "MKCOL",
    "MOVE",
    "PROPFIND",
    "PROPPATCH",
    "SEARCH",
    "UNLOCK",
    "BIND",
    "REBIND",
    "UNBIND",
    "ACL",
    "REPORT",
    "MKACTIVITY",
    "CHECKOUT",
    "MERGE",
    "M-SEARCH",
    "NOTIFY",
    "SUBSCRIBE",
    "UNSUBSCRIBE",
    "PATCH",
    "PURGE",
    "MKCALENDAR",
    "LINK",
    "UNLINK",
    "SOURCE",
    "PRI",
    "DESCRIBE",
    "ANNOUNCE",
    "SETUP",
    "PLAY",
    "PAUSE",
    "TEARDOWN",
    "GET_PARAMETER",
    "SET_PARAMETER",
    "REDIRECT",
    "RECORD",
    "FLUSH",
];
/// The count of the methods of HTTP in `METHODS` (the rest are RTSP).
const HTTP_METHODS: usize = 35;
const REQUEST: f64 = 1.0;
const DEFAULT_MAX_HEADER_SIZE: usize = 16 * 1024;

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let mut all = Vec::with_capacity(METHODS.len());
    for name in METHODS {
        all.push(scope.string(name)?);
    }
    let all_methods = scope.new_array_from(&all)?;
    let methods = scope.new_array_from(all.get(..HTTP_METHODS).unwrap_or_default())?;
    scope.set_named(exports, "allMethods", all_methods)?;
    scope.set_named(exports, "methods", methods)?;
    let mut parser = ClassSpec::new("HTTPParser", 0, native_fn(construct));
    for (name, callback) in [
        ("initialize", native_fn(initialize)),
        ("execute", native_fn(execute)),
        ("finish", native_fn(finish)),
        ("close", native_fn(|scope, _call| Ok(scope.undefined()))),
        ("free", native_fn(|scope, _call| Ok(scope.undefined()))),
        ("remove", native_fn(|scope, _call| Ok(scope.undefined()))),
        ("consume", native_fn(|scope, _call| Ok(scope.undefined()))),
        ("unconsume", native_fn(|scope, _call| Ok(scope.undefined()))),
        ("pause", native_fn(|scope, _call| Ok(scope.undefined()))),
        ("resume", native_fn(|scope, _call| Ok(scope.undefined()))),
        (
            "getCurrentBuffer",
            native_fn(|scope, _call| crate::bindings::fs::codec::make_buffer(scope, Vec::new())),
        ),
        ("duration", native_fn(|scope, _call| Ok(scope.number(0.0)))),
        (
            "headersCompleted",
            native_fn(|scope, call| {
                let state = parser_of(scope, call.this)?;
                let done = !matches!(
                    state.machine.borrow().phase,
                    Phase::StartLine | Phase::Headers
                );
                Ok(scope.boolean(done))
            }),
        ),
    ] {
        parser = parser.with_member(MemberSpec::method(name, callback));
    }
    let class = scope.new_class(parser)?;
    for (name, value) in [
        ("REQUEST", REQUEST),
        ("RESPONSE", 2.0),
        ("kOnMessageBegin", 0.0),
        ("kOnHeaders", 1.0),
        ("kOnHeadersComplete", 2.0),
        ("kOnBody", 3.0),
        ("kOnMessageComplete", 4.0),
        ("kOnExecute", 5.0),
        ("kOnTimeout", 6.0),
        ("kLenientNone", 0.0),
        ("kLenientHeaders", 1.0),
        ("kLenientChunkedLength", 2.0),
        ("kLenientKeepAlive", 4.0),
        ("kLenientTransferEncoding", 8.0),
        ("kLenientVersion", 16.0),
        ("kLenientDataAfterClose", 32.0),
        ("kLenientOptionalLFAfterCR", 64.0),
        ("kLenientOptionalCRLFAfterChunk", 128.0),
        ("kLenientOptionalCRBeforeLF", 256.0),
        ("kLenientSpacesAfterChunkSize", 512.0),
        ("kLenientHeaderValueRelaxed", 1024.0),
        ("kLenientAll", 2047.0),
    ] {
        scope.set_number(class, name, value)?;
    }
    scope.set_named(exports, "HTTPParser", class)?;
    let list = scope.new_class(
        ClassSpec::new(
            "ConnectionsList",
            0,
            native_fn(|scope, call| {
                scope.wrap(
                    call.this,
                    Rc::new(Connections {
                        parsers: RefCell::new(Vec::new()),
                    }),
                )?;
                Ok(call.this)
            }),
        )
        .with_member(MemberSpec::method("add", native_fn(connections_add)))
        .with_member(MemberSpec::method("remove", native_fn(connections_remove)))
        .with_member(MemberSpec::method(
            "all",
            native_fn(|scope, call| connections_select(scope, call, |_| true)),
        ))
        .with_member(MemberSpec::method(
            "idle",
            native_fn(|scope, call| connections_select(scope, call, |state| state.idle())),
        ))
        .with_member(MemberSpec::method(
            "active",
            native_fn(|scope, call| connections_select(scope, call, |state| !state.idle())),
        ))
        .with_member(MemberSpec::method(
            "expired",
            native_fn(|scope, _call| scope.new_array()),
        )),
    )?;
    scope.set_named(exports, "ConnectionsList", list)
}

/// The phase of the parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    StartLine,
    Headers,
    Length(u64),
    ChunkSize,
    ChunkData(u64),
    ChunkDataEnd,
    Trailers,
    UntilEnd,
    Upgraded,
}

/// The head of a parsed message.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Head {
    pub(crate) method: Option<usize>,
    pub(crate) url: String,
    pub(crate) status: u16,
    pub(crate) reason: String,
    pub(crate) major: u8,
    pub(crate) minor: u8,
    pub(crate) headers: Vec<(String, String)>,
}

impl Head {
    /// Returns the value of the last header with the name.
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .rev()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// Reports whether the header contains the token.
    fn has_token(&self, name: &str, token: &str) -> bool {
        self.headers.iter().any(|(key, value)| {
            key.eq_ignore_ascii_case(name)
                && value
                    .split(',')
                    .any(|part| part.trim().eq_ignore_ascii_case(token))
        })
    }

    /// Whether the connection stays open after the message.
    pub(crate) fn keep_alive(&self) -> bool {
        if self.has_token("connection", "close") {
            return false;
        }
        if self.major == 1 && self.minor == 0 {
            return self.has_token("connection", "keep-alive");
        }
        true
    }
}

/// An event that `execute` reports.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Event {
    Begin,
    Head(Head),
    Body(Vec<u8>),
    Complete,
}

/// A parse error: the code, the reason and the bytes consumed before it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ParseError {
    pub(crate) code: &'static str,
    pub(crate) reason: &'static str,
}

/// The incremental parser.
pub(crate) struct Machine {
    request: bool,
    phase: Phase,
    line: Vec<u8>,
    head: Head,
    header_bytes: usize,
    max_header_size: usize,
    skip_body: bool,
}

impl Machine {
    /// Creates the state machine of the parser.
    pub(crate) fn new(request: bool, max_header_size: usize) -> Machine {
        Machine {
            request,
            phase: Phase::StartLine,
            line: Vec::new(),
            head: Head::default(),
            header_bytes: 0,
            max_header_size,
            skip_body: false,
        }
    }

    /// Reports whether the machine is idle.
    fn idle(&self) -> bool {
        self.phase == Phase::StartLine && self.line.is_empty()
    }

    /// Parses the start line.
    fn start_line(&mut self, line: &str) -> Result<(), ParseError> {
        let invalid = |code, reason| ParseError { code, reason };
        if self.request {
            let mut parts = line.splitn(3, ' ');
            let method = parts.next().unwrap_or("");
            let url = parts.next().unwrap_or("");
            let version = parts.next().unwrap_or("");
            let index = METHODS
                .iter()
                .position(|name| *name == method)
                .ok_or_else(|| invalid("HPE_INVALID_METHOD", "Invalid method encountered"))?;
            if url.is_empty() {
                return Err(invalid("HPE_INVALID_URL", "Invalid URL"));
            }
            let (major, minor) = parse_version(version)
                .ok_or_else(|| invalid("HPE_INVALID_VERSION", "Invalid HTTP version"))?;
            self.head = Head {
                method: Some(index),
                url: url.to_owned(),
                major,
                minor,
                ..Head::default()
            };
        } else {
            let mut parts = line.splitn(3, ' ');
            let version = parts.next().unwrap_or("");
            let status = parts.next().unwrap_or("");
            let reason = parts.next().unwrap_or("");
            let (major, minor) = parse_version(version)
                .ok_or_else(|| invalid("HPE_INVALID_VERSION", "Invalid HTTP version"))?;
            let status: u16 = status
                .parse()
                .ok()
                .filter(|code| (100..1000).contains(code))
                .ok_or_else(|| invalid("HPE_INVALID_STATUS", "Invalid response status"))?;
            self.head = Head {
                status,
                reason: reason.to_owned(),
                major,
                minor,
                ..Head::default()
            };
        }
        Ok(())
    }

    /// The phase after the headers: the framing of the body.
    fn body_phase(&self) -> Result<Phase, ParseError> {
        let head = &self.head;
        if self.skip_body
            || (!self.request
                && (head.status / 100 == 1 || head.status == 204 || head.status == 304))
        {
            return Ok(Phase::StartLine);
        }
        if head.has_token("transfer-encoding", "chunked") {
            return Ok(Phase::ChunkSize);
        }
        if let Some(length) = head.header("content-length") {
            let length: u64 = length.trim().parse().map_err(|_| ParseError {
                code: "HPE_INVALID_CONTENT_LENGTH",
                reason: "Invalid character in Content-Length",
            })?;
            return Ok(if length == 0 {
                Phase::StartLine
            } else {
                Phase::Length(length)
            });
        }
        if self.request {
            Ok(Phase::StartLine)
        } else {
            Ok(Phase::UntilEnd)
        }
    }

    /// Whether the message asks for a protocol switch.
    fn upgrade(&self) -> bool {
        let head = &self.head;
        if self.request {
            head.method == Some(5)
                || (head.has_token("connection", "upgrade") && head.header("upgrade").is_some())
        } else {
            head.status == 101
        }
    }

    /// Consumes `data`, reporting the events through `on_event`. `on_event`
    /// returns the result of the head callback (1 skips the body, 2 upgrades).
    /// The count of bytes consumed.
    pub(crate) fn execute(
        &mut self,
        data: &[u8],
        on_event: &mut dyn FnMut(Event, bool, bool) -> i32,
    ) -> Result<usize, (ParseError, usize)> {
        let mut position = 0;
        while position < data.len() {
            match self.phase {
                Phase::Upgraded => return Ok(position),
                Phase::StartLine
                | Phase::Headers
                | Phase::Trailers
                | Phase::ChunkSize
                | Phase::ChunkDataEnd => {
                    let rest = data.get(position..).unwrap_or_default();
                    let Some(end) = rest.iter().position(|byte| *byte == b'\n') else {
                        self.line.extend_from_slice(rest);
                        self.header_bytes += data.len() - position;
                        if self.header_bytes > self.max_header_size {
                            return Err((
                                ParseError {
                                    code: "HPE_HEADER_OVERFLOW",
                                    reason: "Header overflow",
                                },
                                position,
                            ));
                        }
                        return Ok(data.len());
                    };
                    self.line
                        .extend_from_slice(rest.get(..end).unwrap_or_default());
                    self.header_bytes += end + 1;
                    position += end + 1;
                    if self.line.last() == Some(&b'\r') {
                        self.line.pop();
                    }
                    let line =
                        String::from_utf8_lossy(&std::mem::take(&mut self.line)).into_owned();
                    self.line_done(&line, on_event)
                        .map_err(|error| (error, position))?;
                }
                Phase::Length(remaining) => {
                    let take = num_traits::AsPrimitive::<usize>::as_(
                        remaining.min((data.len() - position) as u64),
                    );
                    on_event(
                        Event::Body(
                            data.get(position..position + take)
                                .unwrap_or_default()
                                .to_vec(),
                        ),
                        false,
                        false,
                    );
                    position += take;
                    let left = remaining - take as u64;
                    if left == 0 {
                        self.phase = Phase::StartLine;
                        on_event(Event::Complete, false, false);
                    } else {
                        self.phase = Phase::Length(left);
                    }
                }
                Phase::ChunkData(remaining) => {
                    let take = num_traits::AsPrimitive::<usize>::as_(
                        remaining.min((data.len() - position) as u64),
                    );
                    on_event(
                        Event::Body(
                            data.get(position..position + take)
                                .unwrap_or_default()
                                .to_vec(),
                        ),
                        false,
                        false,
                    );
                    position += take;
                    let left = remaining - take as u64;
                    self.phase = if left == 0 {
                        Phase::ChunkDataEnd
                    } else {
                        Phase::ChunkData(left)
                    };
                }
                Phase::UntilEnd => {
                    on_event(
                        Event::Body(data.get(position..).unwrap_or_default().to_vec()),
                        false,
                        false,
                    );
                    position = data.len();
                }
            }
        }
        Ok(position)
    }

    /// Handles a complete line.
    fn line_done(
        &mut self,
        line: &str,
        on_event: &mut dyn FnMut(Event, bool, bool) -> i32,
    ) -> Result<(), ParseError> {
        match self.phase {
            Phase::StartLine => {
                if line.is_empty() {
                    return Ok(());
                }
                self.header_bytes = line.len();
                self.skip_body = false;
                on_event(Event::Begin, false, false);
                self.start_line(line)?;
                self.phase = Phase::Headers;
            }
            Phase::Headers => {
                if line.is_empty() {
                    let upgrade = self.upgrade();
                    let keep_alive = self.head.keep_alive();
                    let answer = on_event(Event::Head(self.head.clone()), upgrade, keep_alive);
                    if answer == 1 {
                        self.skip_body = true;
                    }
                    if answer == 2 || (upgrade && self.request) {
                        self.phase = Phase::Upgraded;
                        on_event(Event::Complete, false, false);
                        return Ok(());
                    }
                    self.phase = self.body_phase()?;
                    if self.phase == Phase::StartLine {
                        on_event(Event::Complete, false, false);
                    }
                    self.header_bytes = 0;
                    return Ok(());
                }
                let (name, value) = line.split_once(':').ok_or(ParseError {
                    code: "HPE_INVALID_HEADER_TOKEN",
                    reason: "Invalid header token",
                })?;
                if name.is_empty() || name.bytes().any(|byte| byte <= b' ' || byte == 0x7f) {
                    return Err(ParseError {
                        code: "HPE_INVALID_HEADER_TOKEN",
                        reason: "Invalid header token",
                    });
                }
                self.head
                    .headers
                    .push((name.to_owned(), value.trim().to_owned()));
            }
            Phase::ChunkSize => {
                let size = line.split(';').next().unwrap_or("").trim();
                let size = u64::from_str_radix(size, 16).map_err(|_| ParseError {
                    code: "HPE_INVALID_CHUNK_SIZE",
                    reason: "Invalid character in chunk size",
                })?;
                self.phase = if size == 0 {
                    Phase::Trailers
                } else {
                    Phase::ChunkData(size)
                };
            }
            Phase::ChunkDataEnd => {
                if !line.is_empty() {
                    return Err(ParseError {
                        code: "HPE_STRICT",
                        reason: "Expected LF after chunk data",
                    });
                }
                self.phase = Phase::ChunkSize;
            }
            Phase::Trailers if line.is_empty() => {
                self.phase = Phase::StartLine;
                on_event(Event::Complete, false, false);
            }
            _ => {}
        }
        Ok(())
    }

    /// The end of the input: completes a body read to the end; an error for a
    /// message cut short.
    pub(crate) fn finish(
        &mut self,
        on_event: &mut dyn FnMut(Event, bool, bool) -> i32,
    ) -> Result<(), ParseError> {
        match self.phase {
            Phase::UntilEnd => {
                self.phase = Phase::StartLine;
                on_event(Event::Complete, false, false);
                Ok(())
            }
            Phase::StartLine if self.line.is_empty() => Ok(()),
            Phase::Upgraded => Ok(()),
            _ => Err(ParseError {
                code: "HPE_INVALID_EOF_STATE",
                reason: "Invalid EOF state",
            }),
        }
    }
}

/// Parses the version of the protocol.
fn parse_version(text: &str) -> Option<(u8, u8)> {
    let rest = text.trim().strip_prefix("HTTP/")?;
    let (major, minor) = rest.split_once('.')?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// The state of an `HTTPParser` object.
struct ParserState {
    machine: RefCell<Machine>,
}

impl ParserState {
    /// Reports whether the parser is idle.
    fn idle(&self) -> bool {
        self.machine.borrow().idle()
    }
}

/// Returns the parser of the value.
fn parser_of(scope: &mut dyn Scope, value: Value) -> JsResult<Rc<ParserState>> {
    scope
        .wrapped(value)?
        .and_then(|data| data.downcast::<ParserState>().ok())
        .ok_or_else(|| crate::errors::invalid_this("HTTPParser"))
}

/// Constructs a parser.
fn construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    scope.wrap(
        call.this,
        Rc::new(ParserState {
            machine: RefCell::new(Machine::new(true, DEFAULT_MAX_HEADER_SIZE)),
        }),
    )?;
    Ok(call.this)
}

/// Initializes the parser.
fn initialize(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = parser_of(scope, call.this)?;
    let kind = call.arg(scope, 0);
    let request = scope.to_number(kind)? == REQUEST;
    let limit = call.arg(scope, 2);
    let limit = scope
        .to_number(limit)
        .ok()
        .filter(|value| *value > 0.0)
        .map_or(
            DEFAULT_MAX_HEADER_SIZE,
            num_traits::AsPrimitive::<usize>::as_,
        );
    *state.machine.borrow_mut() = Machine::new(request, limit);
    Ok(scope.undefined())
}

/// Calls the callback at `index` of the parser with `args`.
fn call_slot(scope: &mut dyn Scope, this: Value, index: u32, args: &[Value]) -> JsResult<Value> {
    let callback = scope.get(this, PropertyKey::Index(index))?;
    if scope.is_callable(callback) {
        scope.call(callback, this, args)
    } else {
        Ok(scope.undefined())
    }
}

/// Delivers an event to JavaScript; the result of the head callback.
fn deliver(
    scope: &mut dyn Scope,
    this: Value,
    event: Event,
    upgrade: bool,
    keep_alive: bool,
) -> JsResult<i32> {
    match event {
        Event::Begin => {
            call_slot(scope, this, 0, &[])?;
        }
        Event::Head(head) => {
            let mut flat = Vec::with_capacity(head.headers.len() * 2);
            for (name, value) in &head.headers {
                flat.push(scope.string(name)?);
                flat.push(scope.string(value)?);
            }
            let headers = scope.new_array_from(&flat)?;
            let major = scope.number(f64::from(head.major));
            let minor = scope.number(f64::from(head.minor));
            let (method, url, status, reason) = match head.method {
                Some(index) => (
                    scope.number(index as f64),
                    scope.string(&head.url)?,
                    scope.undefined(),
                    scope.undefined(),
                ),
                None => (
                    scope.undefined(),
                    scope.undefined(),
                    scope.number(f64::from(head.status)),
                    scope.string(&head.reason)?,
                ),
            };
            let upgrade = scope.boolean(upgrade);
            let keep_alive = scope.boolean(keep_alive);
            let answer = call_slot(
                scope,
                this,
                2,
                &[
                    major, minor, headers, method, url, status, reason, upgrade, keep_alive,
                ],
            )?;
            return Ok(num_traits::AsPrimitive::<i32>::as_(
                scope.to_number(answer).unwrap_or(0.0),
            ));
        }
        Event::Body(bytes) => {
            let buffer = crate::bindings::fs::codec::make_buffer(scope, bytes)?;
            call_slot(scope, this, 3, &[buffer])?;
        }
        Event::Complete => {
            call_slot(scope, this, 4, &[])?;
        }
    }
    Ok(0)
}

/// Builds the error of a parse failure.
fn parse_error(scope: &mut dyn Scope, error: &ParseError, parsed: usize) -> JsResult<Value> {
    scope.new_error(
        &ErrorSpec::new(ErrorKind::Error, format!("Parse Error: {}", error.reason))
            .with_code(error.code)
            .with_property("reason", error.reason)
            .with_property("bytesParsed", parsed as f64),
    )
}

/// Parses the data.
fn execute(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = parser_of(scope, call.this)?;
    let data = call.arg(scope, 0);
    let mut bytes = Vec::new();
    scope.with_bytes(data, &mut |view: &mut [u8]| bytes.extend_from_slice(view));
    let mut events: Vec<(Event, bool, bool)> = Vec::new();
    let mut machine = std::mem::replace(
        &mut *state.machine.borrow_mut(),
        Machine::new(true, DEFAULT_MAX_HEADER_SIZE),
    );
    let this = call.this;
    let mut pending_error: Option<nurt_js::Thrown> = None;
    let outcome = {
        let mut on_event = |event: Event, upgrade: bool, keep_alive: bool| -> i32 {
            if pending_error.is_some() {
                return 0;
            }
            let is_head = matches!(event, Event::Head(_));
            if !is_head {
                events.push((event, upgrade, keep_alive));
                return 0;
            }
            for (queued, up, alive) in events.drain(..) {
                if let Err(error) = deliver(scope, this, queued, up, alive) {
                    pending_error = Some(error);
                    return 0;
                }
            }
            match deliver(scope, this, event, upgrade, keep_alive) {
                Ok(answer) => answer,
                Err(error) => {
                    pending_error = Some(error);
                    0
                }
            }
        };
        machine.execute(&bytes, &mut on_event)
    };
    *state.machine.borrow_mut() = machine;
    if let Some(error) = pending_error {
        return Err(error);
    }
    for (event, upgrade, keep_alive) in events {
        deliver(scope, this, event, upgrade, keep_alive)?;
    }
    match outcome {
        Ok(count) => Ok(scope.number(count as f64)),
        Err((error, parsed)) => parse_error(scope, &error, parsed),
    }
}

/// Finishes the parsing.
fn finish(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = parser_of(scope, call.this)?;
    let mut events = Vec::new();
    let outcome = state
        .machine
        .borrow_mut()
        .finish(&mut |event, upgrade, keep_alive| {
            events.push((event, upgrade, keep_alive));
            0
        });
    for (event, upgrade, keep_alive) in events {
        deliver(scope, call.this, event, upgrade, keep_alive)?;
    }
    match outcome {
        Ok(()) => Ok(scope.undefined()),
        Err(error) => parse_error(scope, &error, 0),
    }
}

/// The parsers of a server.
struct Connections {
    parsers: RefCell<Vec<Persistent>>,
}

/// Returns the connections list of the value.
fn connections_of(scope: &mut dyn Scope, value: Value) -> JsResult<Rc<Connections>> {
    scope
        .wrapped(value)?
        .and_then(|data| data.downcast::<Connections>().ok())
        .ok_or_else(|| crate::errors::invalid_this("ConnectionsList"))
}

/// Adds a connection to the list.
fn connections_add(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let list = connections_of(scope, call.this)?;
    let parser = call.arg(scope, 0);
    let kept = scope.persist(parser, 1)?;
    list.parsers.borrow_mut().push(kept);
    Ok(scope.undefined())
}

/// Removes a connection from the list.
fn connections_remove(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let list = connections_of(scope, call.this)?;
    let parser = call.arg(scope, 0);
    let kept: Vec<Persistent> = list.parsers.borrow().clone();
    let mut remaining = Vec::with_capacity(kept.len());
    for entry in kept {
        match scope.persistent_get(entry) {
            Some(value) if scope.strict_equals(value, parser) => scope.persistent_delete(entry),
            Some(_) => remaining.push(entry),
            None => scope.persistent_delete(entry),
        }
    }
    *list.parsers.borrow_mut() = remaining;
    Ok(scope.undefined())
}

/// Returns the connections that the selection keeps.
fn connections_select(
    scope: &mut dyn Scope,
    call: &CallInfo<'_>,
    keep: fn(&ParserState) -> bool,
) -> JsResult<Value> {
    let list = connections_of(scope, call.this)?;
    let kept: Vec<Persistent> = list.parsers.borrow().clone();
    let mut out = Vec::new();
    for entry in kept {
        if let Some(value) = scope.persistent_get(entry)
            && let Ok(state) = parser_of(scope, value)
            && keep(&state)
        {
            out.push(value);
        }
    }
    scope.new_array_from(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the machine over the data and returns the events.
    fn run(machine: &mut Machine, data: &[u8]) -> Vec<Event> {
        let mut events = Vec::new();
        machine
            .execute(data, &mut |event, _, _| {
                events.push(event);
                0
            })
            .unwrap();
        events
    }

    /// Covers the case: a request with a body in pieces.
    #[test]
    fn a_request_with_a_body_in_pieces() {
        let mut machine = Machine::new(true, DEFAULT_MAX_HEADER_SIZE);
        let mut events = run(
            &mut machine,
            b"POST /submit HTTP/1.1\r\nHost: x\r\nContent-Le",
        );
        events.extend(run(&mut machine, b"ngth: 5\r\n\r\nhel"));
        events.extend(run(&mut machine, b"lo"));
        let Event::Head(head) = &events[1] else {
            panic!("no head")
        };
        assert_eq!(head.method, Some(3));
        assert_eq!(head.url, "/submit");
        assert_eq!(
            head.headers[1],
            ("Content-Length".to_owned(), "5".to_owned())
        );
        let body: Vec<u8> = events
            .iter()
            .filter_map(|event| match event {
                Event::Body(bytes) => Some(bytes.clone()),
                _ => None,
            })
            .flatten()
            .collect();
        assert_eq!(body, b"hello");
        assert_eq!(events.last(), Some(&Event::Complete));
    }

    /// Covers the case: a chunked response and a response to the end.
    #[test]
    fn a_chunked_response_and_a_response_to_the_end() {
        let mut machine = Machine::new(false, DEFAULT_MAX_HEADER_SIZE);
        let events = run(
            &mut machine,
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n",
        );
        assert_eq!(events.last(), Some(&Event::Complete));
        let mut machine = Machine::new(false, DEFAULT_MAX_HEADER_SIZE);
        let events = run(&mut machine, b"HTTP/1.0 200 OK\r\n\r\ndata");
        assert_eq!(events.last(), Some(&Event::Body(b"data".to_vec())));
        let mut done = Vec::new();
        machine
            .finish(&mut |event, _, _| {
                done.push(event);
                0
            })
            .unwrap();
        assert_eq!(done, [Event::Complete]);
    }

    /// Covers the case: keep alive follows the version and connection.
    #[test]
    fn keep_alive_follows_the_version_and_connection() {
        let head = |minor, connection: Option<&str>| Head {
            major: 1,
            minor,
            headers: connection
                .map(|value| vec![("Connection".to_owned(), value.to_owned())])
                .unwrap_or_default(),
            ..Head::default()
        };
        assert!(head(1, None).keep_alive());
        assert!(!head(1, Some("close")).keep_alive());
        assert!(!head(0, None).keep_alive());
        assert!(head(0, Some("keep-alive")).keep_alive());
    }

    /// Covers the case: bad methods are errors.
    #[test]
    fn bad_methods_are_errors() {
        let mut machine = Machine::new(true, DEFAULT_MAX_HEADER_SIZE);
        let result = machine.execute(b"FETCH / HTTP/1.1\r\n", &mut |_, _, _| 0);
        assert_eq!(result.unwrap_err().0.code, "HPE_INVALID_METHOD");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
