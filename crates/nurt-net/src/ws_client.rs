// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-net::ws_client
// Responsibility:   The command `ws.connect`: a WebSocket client that sends messages and returns what it receives.
// Dependencies:     nurt_contracts, rustls, url
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The command `ws.connect`: a WebSocket client that sends messages and
//! returns what it receives.
//!
//! The command connects to a `ws://` or `wss://` address, performs the
//! handshake of RFC 6455, sends the messages of `send`, waits for `receive`
//! messages of the server and closes the connection. Every message that
//! arrives is a `map` record with its `index`, `type` (`text` or `binary`),
//! `data` (binary data as base64) and the `url`; when the server closes
//! first, the last record has the `type` `close` with the `code` and the
//! reason as `data`. The whole exchange is bound by `timeout`, and the size
//! of a message by `max_message`. `wss` verifies the certificate of the
//! server against the system roots and, when given, the PEM file `ca`.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::report::{Irreversible, IrreversibleEntry};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds,
    NetworkTarget, RecordStream, StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, RecordKind, Value};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use url::Url;

use crate::serve::http_wire::{is_header_value, is_token};
use crate::serve::websocket::{Incoming, WsConnection, WsError, accept_key, new_client_key};

/// Name of the command in the catalog.
pub const COMMAND: &str = "ws.connect";

const PARAM_URL: &str = "url";
const PARAM_SEND: &str = "send";
const PARAM_RECEIVE: &str = "receive";
const PARAM_TIMEOUT: &str = "timeout";
const PARAM_HEADERS: &str = "headers";
const PARAM_PROTOCOL: &str = "protocol";
const PARAM_MAX_MESSAGE: &str = "max_message";
const PARAM_CA: &str = "ca";

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_MAX_MESSAGE: u64 = 1 << 20;
/// Longest head of the answer to the handshake.
const MAX_HANDSHAKE_HEAD: usize = 16 * 1024;
/// Time a receive waits before it looks at the deadline and at cancellation.
const SLICE: Duration = Duration::from_millis(50);
/// Names of headers that the handshake sets itself.
const RESERVED_HEADERS: [&str; 7] = [
    "host",
    "upgrade",
    "connection",
    "sec-websocket-key",
    "sec-websocket-version",
    "sec-websocket-protocol",
    "sec-websocket-extensions",
];

/// A message to send.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Outgoing {
    Text(String),
    Binary(Vec<u8>),
}

/// The parameters of one call.
#[derive(Debug, Clone)]
struct Spec {
    url: Url,
    secure: bool,
    host: String,
    port: u16,
    target: String,
    send: Vec<Outgoing>,
    receive: u64,
    timeout: Duration,
    headers: Vec<(String, String)>,
    protocol: Option<String>,
    max_message: usize,
    ca: Option<PathBuf>,
}

/// Builds the error for the invalid value of the parameter.
fn invalid(name: &str, reason: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!("`{COMMAND}` does not accept this `{name}`: {reason}"),
    )
}

/// Builds the error for the value of the wrong type.
fn wrong_type(name: &str, expected: &str, found: &Value) -> Error {
    Error::new(
        ErrorCode::Type,
        format!(
            "`{COMMAND}` takes {expected} for `{name}`, found {}",
            found.type_name()
        ),
    )
}

/// Parses the address of the server.
fn parse_url(text: &str) -> Result<Url> {
    let url = Url::parse(text).map_err(|error| invalid(PARAM_URL, error))?;
    if url.scheme() != "ws" && url.scheme() != "wss" {
        return Err(invalid(PARAM_URL, "the scheme must be `ws` or `wss`"));
    }
    if url.host_str().is_none() {
        return Err(invalid(PARAM_URL, "it has no host"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(invalid(
            PARAM_URL,
            "credentials do not belong in the address; send them in `headers`",
        ));
    }
    Ok(url)
}

/// Returns the messages to send from the arguments.
fn messages(args: &BoundArgs) -> Result<Vec<Outgoing>> {
    let item = |value: &Value| match value {
        Value::Text(text) => Ok(Outgoing::Text(text.clone())),
        Value::Bytes(bytes) => Ok(Outgoing::Binary(bytes.as_slice().to_vec())),
        other => Err(wrong_type(
            PARAM_SEND,
            "text or bytes for every message",
            other,
        )),
    };
    match args.value(PARAM_SEND) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::List(items)) => items.iter().map(item).collect(),
        Some(single) => item(single).map(|message| vec![message]),
    }
}

/// Returns the headers of the request from the arguments.
fn headers(args: &BoundArgs) -> Result<Vec<(String, String)>> {
    let fields = match args.value(PARAM_HEADERS) {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Map(fields)) => fields,
        Some(other) => return Err(wrong_type(PARAM_HEADERS, "a map of text", other)),
    };
    let mut headers = Vec::with_capacity(fields.len());
    for (name, value) in fields {
        let Value::Text(text) = value else {
            return Err(wrong_type(PARAM_HEADERS, "text for every header", value));
        };
        if !is_token(name) || !is_header_value(text) {
            return Err(invalid(
                PARAM_HEADERS,
                format!("`{name}` is not a valid header"),
            ));
        }
        if RESERVED_HEADERS.contains(&name.to_ascii_lowercase().as_str()) {
            return Err(invalid(
                PARAM_HEADERS,
                format!("`{name}` is set by the handshake"),
            ));
        }
        headers.push((name.clone(), text.clone()));
    }
    Ok(headers)
}

impl Spec {
    /// Builds the specification from the bound arguments.
    fn from_args(args: &BoundArgs) -> Result<Self> {
        let url = match args.value(PARAM_URL) {
            Some(Value::Text(text)) => parse_url(text)?,
            Some(other) => return Err(wrong_type(PARAM_URL, "text", other)),
            None => {
                return Err(Error::new(
                    ErrorCode::MissingParam,
                    format!("`{COMMAND}` needs the `url` to connect to"),
                )
                .with_fix(format!("{COMMAND} \"ws://localhost:8080/ws\"")));
            }
        };
        let secure = url.scheme() == "wss";
        let host = url
            .host_str()
            .unwrap_or_default()
            .trim_matches(['[', ']'])
            .to_owned();
        let port = url.port().unwrap_or(if secure { 443 } else { 80 });
        let mut target = url.path().to_owned();
        if let Some(query) = url.query() {
            target.push('?');
            target.push_str(query);
        }
        let receive = match args.value(PARAM_RECEIVE) {
            None | Some(Value::Null) => 1,
            Some(Value::Int(number)) => u64::try_from(*number)
                .map_err(|_| invalid(PARAM_RECEIVE, "it must not be negative"))?,
            Some(other) => return Err(wrong_type(PARAM_RECEIVE, "an integer", other)),
        };
        let timeout = match args.value(PARAM_TIMEOUT) {
            None | Some(Value::Null) => DEFAULT_TIMEOUT,
            Some(Value::Duration(duration)) => duration
                .to_std()
                .filter(|duration| !duration.is_zero())
                .ok_or_else(|| invalid(PARAM_TIMEOUT, "it must be longer than zero"))?,
            Some(other) => return Err(wrong_type(PARAM_TIMEOUT, "a duration", other)),
        };
        let max_message = match args.value(PARAM_MAX_MESSAGE) {
            None | Some(Value::Null) => DEFAULT_MAX_MESSAGE,
            Some(Value::Size(size)) => size.bytes(),
            Some(Value::Int(number)) => u64::try_from(*number)
                .map_err(|_| invalid(PARAM_MAX_MESSAGE, "it must not be negative"))?,
            Some(other) => return Err(wrong_type(PARAM_MAX_MESSAGE, "a size", other)),
        };
        if max_message == 0 {
            return Err(invalid(PARAM_MAX_MESSAGE, "it must be larger than zero"));
        }
        let protocol = match args.value(PARAM_PROTOCOL) {
            None | Some(Value::Null) => None,
            Some(Value::Text(text)) if is_token(text) => Some(text.clone()),
            Some(Value::Text(_)) => {
                return Err(invalid(PARAM_PROTOCOL, "it must be a protocol name"));
            }
            Some(other) => return Err(wrong_type(PARAM_PROTOCOL, "text", other)),
        };
        let ca = match args.value(PARAM_CA) {
            None | Some(Value::Null) => None,
            Some(Value::Text(path) | Value::Path(path)) => Some(PathBuf::from(path)),
            Some(other) => return Err(wrong_type(PARAM_CA, "a path", other)),
        };
        Ok(Self {
            url,
            secure,
            host,
            port,
            target,
            send: messages(args)?,
            receive,
            timeout,
            headers: headers(args)?,
            protocol,
            max_message: usize::try_from(max_message).unwrap_or(usize::MAX),
            ca,
        })
    }

    /// Returns the network target of the specification.
    fn network_target(&self) -> NetworkTarget {
        NetworkTarget {
            scheme: self.url.scheme().to_owned(),
            host: self.host.clone(),
            port: Some(self.port),
            url: None,
        }
    }

    /// Returns the irreversible entry of the specification.
    fn irreversible(&self) -> IrreversibleEntry {
        let mut entry = IrreversibleEntry::new(Irreversible::Network);
        entry.detail = Some(format!(
            "{} connect {}:{}",
            self.url.scheme(),
            self.host,
            self.port
        ));
        entry
    }
}

/// The TLS configuration of a client: the system roots and, when given, the
/// certificates of a PEM file.
///
/// # Errors
///
/// Fails with `E_FORMAT` when the PEM file cannot be read or holds no
/// certificate, and with `E_NETWORK` when no root is available.
pub(crate) fn client_config(ca: Option<&Path>) -> Result<Arc<ClientConfig>> {
    let mut roots = RootCertStore::empty();
    for der in rustls_native_certs::load_native_certs().certs {
        roots.add(der).ok();
    }
    if let Some(path) = ca {
        let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(path)
            .map_err(|error| {
                Error::new(
                    ErrorCode::Format,
                    format!("the file `{}` cannot be used: {error}", path.display()),
                )
            })?
            .collect::<std::result::Result<_, _>>()
            .map_err(|error| {
                Error::new(
                    ErrorCode::Format,
                    format!("the file `{}` cannot be used: {error}", path.display()),
                )
            })?;
        if certs.is_empty() {
            return Err(Error::new(
                ErrorCode::Format,
                format!("the file `{}` holds no PEM certificate", path.display()),
            ));
        }
        for der in certs {
            roots.add(der).map_err(|error| {
                Error::new(
                    ErrorCode::Format,
                    format!("the file `{}` cannot be used: {error}", path.display()),
                )
            })?;
        }
    }
    if roots.is_empty() {
        return Err(Error::new(
            ErrorCode::Network,
            "no trusted certificate is available for `wss`; give `ca`",
        ));
    }
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| Error::new(ErrorCode::Network, format!("TLS is not available: {error}")))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

/// A connection of the client: plain or TLS.
enum Stream {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl Stream {
    /// Returns the underlying socket of the stream.
    fn socket(&self) -> &TcpStream {
        match self {
            Self::Plain(stream) => stream,
            Self::Tls(stream) => &stream.sock,
        }
    }
}

impl Read for Stream {
    /// Reads from the plain or the encrypted stream.
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.read(buf),
            Self::Tls(stream) => stream.read(buf),
        }
    }
}

impl Write for Stream {
    /// Writes to the plain or the encrypted stream.
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.write(buf),
            Self::Tls(stream) => stream.write(buf),
        }
    }

    /// Flushes the plain or the encrypted stream.
    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Self::Plain(stream) => stream.flush(),
            Self::Tls(stream) => stream.flush(),
        }
    }
}

/// Builds the network error for the failed action.
fn network_error(spec: &Spec, action: &str, error: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorCode::Network,
        format!("cannot {action} {}:{}: {error}", spec.host, spec.port),
    )
    .with_found(spec.url.to_string())
}

/// Returns the time that remains until the deadline.
fn remaining(deadline: Instant, spec: &Spec) -> Result<Duration> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(Error::new(
            ErrorCode::Timeout,
            format!("`{COMMAND}` did not finish within {:?}", spec.timeout),
        ));
    }
    Ok(left)
}

/// Opens the stream to the server before the deadline.
fn open(spec: &Spec, deadline: Instant) -> Result<Stream> {
    let address = (spec.host.as_str(), spec.port)
        .to_socket_addrs()
        .map_err(|error| network_error(spec, "resolve", error))?
        .next()
        .ok_or_else(|| network_error(spec, "resolve", "the host has no address"))?;
    let socket = TcpStream::connect_timeout(&address, remaining(deadline, spec)?)
        .map_err(|error| network_error(spec, "connect to", error))?;
    socket.set_nodelay(true).ok();
    socket.set_read_timeout(Some(SLICE)).ok();
    socket
        .set_write_timeout(Some(remaining(deadline, spec)?))
        .ok();
    if !spec.secure {
        return Ok(Stream::Plain(socket));
    }
    let config = client_config(spec.ca.as_deref())?;
    let name = ServerName::try_from(spec.host.clone())
        .map_err(|error| network_error(spec, "use as a TLS name", error))?;
    let mut session = ClientConnection::new(config, name)
        .map_err(|error| network_error(spec, "start TLS with", error))?;
    let mut socket = socket;
    // The handshake waits for the answers of the server for the time that
    // remains: a read of the short slice would end it with `WouldBlock` before
    // the server answers.
    socket
        .set_read_timeout(Some(remaining(deadline, spec)?))
        .ok();
    while session.is_handshaking() {
        session
            .complete_io(&mut socket)
            .map_err(|error| network_error(spec, "complete TLS with", error))?;
    }
    socket.set_read_timeout(Some(SLICE)).ok();
    Ok(Stream::Tls(Box::new(StreamOwned::new(session, socket))))
}

/// Builds the handshake request with the key.
fn handshake_request(spec: &Spec, key: &str) -> String {
    let default_port = if spec.secure { 443 } else { 80 };
    let host = if spec.host.contains(':') {
        format!("[{}]", spec.host)
    } else {
        spec.host.clone()
    };
    let authority = if spec.port == default_port {
        host
    } else {
        format!("{host}:{}", spec.port)
    };
    let mut text = format!(
        "GET {} HTTP/1.1\r\nHost: {authority}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n",
        spec.target
    );
    if let Some(protocol) = &spec.protocol {
        text.push_str(&format!("Sec-WebSocket-Protocol: {protocol}\r\n"));
    }
    for (name, value) in &spec.headers {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    text.push_str("\r\n");
    text
}

/// Reads the head of the answer one byte at a time, so that no byte of the
/// first frame is read with it.
fn read_head(stream: &mut Stream, deadline: Instant, spec: &Spec) -> Result<String> {
    let mut head = Vec::with_capacity(512);
    let mut byte = [0_u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > MAX_HANDSHAKE_HEAD {
            return Err(network_error(
                spec,
                "complete the handshake with",
                "the answer is too long",
            ));
        }
        match stream.read(&mut byte) {
            Ok(0) => {
                return Err(network_error(
                    spec,
                    "complete the handshake with",
                    "the server closed the connection",
                ));
            }
            Ok(_) => head.push(byte[0]),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::Interrupted
                ) =>
            {
                remaining(deadline, spec)?;
            }
            Err(error) => return Err(network_error(spec, "read from", error)),
        }
    }
    String::from_utf8(head).map_err(|_| {
        network_error(
            spec,
            "complete the handshake with",
            "the answer is not text",
        )
    })
}

/// Checks the answer of the server to the handshake.
fn check_answer(head: &str, key: &str, spec: &Spec) -> Result<()> {
    let mut lines = head.split("\r\n");
    let status = lines.next().unwrap_or_default();
    if !status.starts_with("HTTP/1.1 101") {
        return Err(network_error(
            spec,
            "upgrade the connection to",
            format!("the server answered `{status}`"),
        ));
    }
    let accept = lines
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("sec-websocket-accept"))
        .map(|(_, value)| value.trim());
    if accept != Some(accept_key(key).as_str()) {
        return Err(network_error(
            spec,
            "upgrade the connection to",
            "the server did not confirm the handshake key",
        ));
    }
    Ok(())
}

/// Converts the websocket error to the error of the stage.
fn ws_failure(spec: &Spec, error: &WsError) -> Error {
    match error {
        WsError::Timeout => Error::new(
            ErrorCode::Timeout,
            format!(
                "a frame from {}:{} did not arrive in time",
                spec.host, spec.port
            ),
        ),
        other => network_error(spec, "talk to", other),
    }
}

/// Builds the record of the received message.
fn message_record(index: u64, kind: &str, data: String, spec: &Spec) -> Record {
    Record::new(RecordKind::Map)
        .with(
            "index",
            Value::Int(i64::try_from(index).unwrap_or(i64::MAX)),
        )
        .with("type", Value::Text(kind.to_owned()))
        .with("data", Value::Text(data))
        .with("url", Value::Text(spec.url.to_string()))
}

/// Sends all messages of the specification.
fn send_all(socket: &mut WsConnection<Stream>, spec: &Spec) -> Result<()> {
    for message in &spec.send {
        let sent = match message {
            Outgoing::Text(text) => socket.send_text(text),
            Outgoing::Binary(bytes) => socket.send_binary(bytes),
        };
        sent.map_err(|error| ws_failure(spec, &error))?;
    }
    Ok(())
}

/// Receives the messages until the deadline.
fn receive_all(
    socket: &mut WsConnection<Stream>,
    spec: &Spec,
    deadline: Instant,
    ctx: &ExecCtx,
) -> Result<Vec<Record>> {
    let mut records = Vec::new();
    let mut count = 0_u64;
    while count < spec.receive {
        ctx.checkpoint()?;
        remaining(deadline, spec).map_err(|error| {
            Error::new(
                ErrorCode::Timeout,
                format!(
                    "{count} of {} messages arrived within {:?}; {}",
                    spec.receive, spec.timeout, error.message
                ),
            )
        })?;
        match socket.receive() {
            Ok(Incoming::Idle) => {}
            Ok(Incoming::Text(text)) => {
                count += 1;
                records.push(message_record(count, "text", text, spec));
            }
            Ok(Incoming::Binary(bytes)) => {
                count += 1;
                let data = base64::engine::general_purpose::STANDARD.encode(bytes);
                records.push(message_record(count, "binary", data, spec));
            }
            Ok(Incoming::Close(code, reason)) => {
                let closed = message_record(count + 1, "close", reason, spec)
                    .with("code", Value::Int(i64::from(code.unwrap_or(1005))));
                records.push(closed);
                return Ok(records);
            }
            Err(WsError::Closed) => return Ok(records),
            Err(error) => return Err(ws_failure(spec, &error)),
        }
    }
    socket.send_close(1000, "").ok();
    Ok(records)
}

/// Connects, exchanges the messages and returns the records received.
fn connect(spec: &Spec, ctx: &ExecCtx) -> Result<Vec<Record>> {
    ctx.checkpoint()?;
    let deadline = Instant::now() + spec.timeout;
    let mut stream = open(spec, deadline)?;
    let key = new_client_key().map_err(|error| ws_failure(spec, &error))?;
    stream
        .write_all(handshake_request(spec, &key).as_bytes())
        .and_then(|()| stream.flush())
        .map_err(|error| network_error(spec, "write to", error))?;
    let head = read_head(&mut stream, deadline, spec)?;
    check_answer(&head, &key, spec)?;
    stream.socket().set_read_timeout(Some(SLICE)).ok();
    let mut socket = WsConnection::new(stream, true, spec.max_message);
    send_all(&mut socket, spec)?;
    receive_all(&mut socket, spec, deadline, ctx)
}

/// Implementation of the `ws.connect` command.
///
/// ```
/// use nurt_contracts::stage::StageImpl;
/// use nurt_net::ws_client::WsConnect;
///
/// assert_eq!(WsConnect.descriptor().command, "ws.connect");
/// ```
#[derive(Debug, Default, Clone, Copy)]
pub struct WsConnect;

impl StageImpl for WsConnect {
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
            paths: spec
                .ca
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            ..StaticInfo::default()
        };
        info.network.push(spec.network_target());
        Ok(info)
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for WsConnect {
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

    /// Applies the effect of the stage.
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
        let records = connect(&spec, ctx)?;
        let mut outcome =
            EffectOutcome::new(StageOutput::records(RecordStream::from_records(records)));
        outcome.irreversible = vec![entry];
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread;

    use nurt_contracts::stage::ArgValue;
    use nurt_testkit::ctx::TestContext;

    use super::*;
    use crate::serve::http_wire::read_request;
    use crate::serve::websocket::{validate_upgrade, write_upgrade_response};

    /// Builds the bound arguments for the tests.
    fn args(pairs: &[(&str, Value)]) -> BoundArgs {
        let mut bound = BoundArgs::new(COMMAND);
        for (name, value) in pairs {
            bound.insert(*name, ArgValue::Value(value.clone()), false);
        }
        bound
    }

    /// Builds the text value for the tests.
    fn text(value: &str) -> Value {
        Value::Text(value.to_owned())
    }

    /// Builds the duration value from the milliseconds for the tests.
    fn duration(millis: u64) -> Value {
        Value::Duration(
            nurt_contracts::value::Duration::from_std(Duration::from_millis(millis)).unwrap(),
        )
    }

    /// How a test server behaves after the handshake.
    #[derive(Clone, Copy)]
    enum Mode {
        Echo,
        CloseAfterOne,
        Silent,
        NotAWebSocket,
    }

    /// A server of one connection; returns its address and the request
    /// head it saw.
    fn server(mode: Mode) -> (String, thread::JoinHandle<Vec<(String, String)>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}/chat?room=1", listener.local_addr().unwrap());
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let request = read_request(&mut stream, 1024).unwrap();
            assert_eq!(request.target, "/chat?room=1");
            if matches!(mode, Mode::NotAWebSocket) {
                stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .unwrap();
                return request.headers;
            }
            let accept = validate_upgrade(&request).unwrap();
            write_upgrade_response(&mut stream, &accept).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_millis(50)))
                .unwrap();
            let mut socket = WsConnection::new(stream, false, 1024);
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline {
                match socket.receive() {
                    Ok(Incoming::Text(text)) => {
                        socket.send_text(&format!("echo {text}")).ok();
                        if matches!(mode, Mode::CloseAfterOne) {
                            socket.send_close(4001, "enough").ok();
                            break;
                        }
                    }
                    Ok(Incoming::Binary(bytes)) => {
                        socket.send_binary(&bytes).ok();
                    }
                    Ok(Incoming::Idle) => {}
                    Ok(Incoming::Close(..)) | Err(_) => break,
                }
            }
            request.headers
        });
        (url, handle)
    }

    /// Runs the stage with the pairs and returns the records.
    fn run(pairs: &[(&str, Value)]) -> Result<Vec<Record>> {
        let spec = Spec::from_args(&args(pairs))?;
        let context = TestContext::new();
        connect(&spec, &context.ctx())
    }

    /// Returns the data of the record for the tests.
    fn data(record: &Record) -> &str {
        record.get("data").and_then(Value::as_str).unwrap()
    }

    /// Covers the case: messages are sent and the answers are returned in order.
    #[test]
    fn messages_are_sent_and_the_answers_are_returned_in_order() {
        let (url, server) = server(Mode::Echo);
        let records = run(&[
            ("url", text(&url)),
            ("send", Value::List(vec![text("one"), text("two")])),
            ("receive", Value::Int(2)),
            ("timeout", duration(5000)),
            (
                "headers",
                Value::Map([("X-Token".to_owned(), text("t"))].into_iter().collect()),
            ),
            ("protocol", text("chat")),
        ])
        .unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(data(&records[0]), "echo one");
        assert_eq!(data(&records[1]), "echo two");
        assert_eq!(records[1].get("index"), Some(&Value::Int(2)));
        assert_eq!(records[0].get("type"), Some(&text("text")));
        let headers = server.join().unwrap();
        assert!(headers.contains(&("x-token".to_owned(), "t".to_owned())));
        assert!(headers.contains(&("sec-websocket-protocol".to_owned(), "chat".to_owned())));
    }

    /// Covers the case: binary messages come back as base64.
    #[test]
    fn binary_messages_come_back_as_base64() {
        let (url, server) = server(Mode::Echo);
        let records = run(&[
            ("url", text(&url)),
            (
                "send",
                Value::Bytes(nurt_contracts::value::Bytes::new(vec![0, 1, 2])),
            ),
            ("timeout", duration(5000)),
        ])
        .unwrap();
        assert_eq!(records[0].get("type"), Some(&text("binary")));
        assert_eq!(data(&records[0]), "AAEC");
        server.join().unwrap();
    }

    /// Covers the case: a `wss` server that answers the TLS handshake later
    /// than the short read slice of the client is still reached.
    #[test]
    fn a_wss_server_that_answers_the_handshake_slowly_is_reached() {
        let dir = tempfile::tempdir().unwrap();
        let certified = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).unwrap();
        let cert = dir.path().join("cert.pem");
        let key = dir.path().join("key.pem");
        std::fs::write(&cert, certified.cert.pem()).unwrap();
        std::fs::write(&key, certified.signing_key.serialize_pem()).unwrap();
        let config = crate::serve::tls::server_config(&cert, &key).unwrap();
        let listener = TcpListener::bind("localhost:0").unwrap();
        let url = format!("wss://localhost:{}/", listener.local_addr().unwrap().port());
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            thread::sleep(Duration::from_millis(300));
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let session = rustls::ServerConnection::new(config).unwrap();
            let mut tls = StreamOwned::new(session, stream);
            let request = read_request(&mut tls, 1024).unwrap();
            let accept = validate_upgrade(&request).unwrap();
            write_upgrade_response(&mut tls, &accept).unwrap();
            let mut socket = WsConnection::new(tls, false, 1024);
            socket.send_text("hello").unwrap();
            socket.send_close(1000, "").ok();
        });
        let records = run(&[
            ("url", text(&url)),
            ("receive", Value::Int(1)),
            ("timeout", duration(5000)),
            ("ca", Value::Path(cert.to_string_lossy().replace('\\', "/"))),
        ])
        .unwrap();
        assert_eq!(data(&records[0]), "hello");
        server.join().unwrap();
    }

    /// Covers the case: a server that closes first ends the result with a close record.
    #[test]
    fn a_server_that_closes_first_ends_the_result_with_a_close_record() {
        let (url, server) = server(Mode::CloseAfterOne);
        let records = run(&[
            ("url", text(&url)),
            ("send", text("hi")),
            ("receive", Value::Int(5)),
            ("timeout", duration(5000)),
        ])
        .unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(data(&records[0]), "echo hi");
        assert_eq!(records[1].get("type"), Some(&text("close")));
        assert_eq!(records[1].get("code"), Some(&Value::Int(4001)));
        assert_eq!(data(&records[1]), "enough");
        server.join().unwrap();
    }

    /// Covers the case: a silent server ends with a timeout that counts the messages.
    #[test]
    fn a_silent_server_ends_with_a_timeout_that_counts_the_messages() {
        let (url, server) = server(Mode::Silent);
        let error = run(&[
            ("url", text(&url)),
            ("receive", Value::Int(1)),
            ("timeout", duration(300)),
        ])
        .unwrap_err();
        assert_eq!(error.code(), ErrorCode::Timeout);
        assert!(error.message.contains("0 of 1 messages"));
        server.join().unwrap();
    }

    /// Covers the case: nothing to receive sends and closes.
    #[test]
    fn nothing_to_receive_sends_and_closes() {
        let (url, server) = server(Mode::Echo);
        let records = run(&[
            ("url", text(&url)),
            ("send", text("fire")),
            ("receive", Value::Int(0)),
            ("timeout", duration(5000)),
        ])
        .unwrap();
        assert!(records.is_empty());
        server.join().unwrap();
    }

    /// Covers the case: a server that does not upgrade is reported with its answer.
    #[test]
    fn a_server_that_does_not_upgrade_is_reported_with_its_answer() {
        let (url, server) = server(Mode::NotAWebSocket);
        let error = run(&[("url", text(&url)), ("timeout", duration(5000))]).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Network);
        assert!(error.message.contains("HTTP/1.1 200 OK"));
        server.join().unwrap();
    }

    /// Covers the case: a closed port is a network error.
    #[test]
    fn a_closed_port_is_a_network_error() {
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        let error = run(&[("url", text(&format!("ws://127.0.0.1:{port}/")))]).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Network);
    }

    /// Covers the case: the address and the options are validated.
    #[test]
    fn the_address_and_the_options_are_validated() {
        let cases: Vec<(Vec<(&str, Value)>, ErrorCode)> = vec![
            (vec![], ErrorCode::MissingParam),
            (
                vec![("url", text("http://example.test/"))],
                ErrorCode::InvalidValue,
            ),
            (vec![("url", text("not a url"))], ErrorCode::InvalidValue),
            (
                vec![("url", text("ws://user:pw@example.test/"))],
                ErrorCode::InvalidValue,
            ),
            (vec![("url", Value::Int(1))], ErrorCode::Type),
            (
                vec![
                    ("url", text("ws://example.test/")),
                    ("receive", Value::Int(-1)),
                ],
                ErrorCode::InvalidValue,
            ),
            (
                vec![("url", text("ws://example.test/")), ("send", Value::Int(1))],
                ErrorCode::Type,
            ),
            (
                vec![
                    ("url", text("ws://example.test/")),
                    ("max_message", Value::Int(0)),
                ],
                ErrorCode::InvalidValue,
            ),
            (
                vec![
                    ("url", text("ws://example.test/")),
                    (
                        "headers",
                        Value::Map([("Upgrade".to_owned(), text("x"))].into_iter().collect()),
                    ),
                ],
                ErrorCode::InvalidValue,
            ),
            (
                vec![
                    ("url", text("ws://example.test/")),
                    ("protocol", text("a b")),
                ],
                ErrorCode::InvalidValue,
            ),
        ];
        for (pairs, code) in cases {
            let error = Spec::from_args(&args(&pairs)).unwrap_err();
            assert_eq!(error.code(), code, "{pairs:?}");
        }
    }

    /// Covers the case: defaults and the target follow the address.
    #[test]
    fn defaults_and_the_target_follow_the_address() {
        let spec = Spec::from_args(&args(&[("url", text("wss://example.test/a/b?x=1"))])).unwrap();
        assert!(spec.secure);
        assert_eq!(spec.port, 443);
        assert_eq!(spec.target, "/a/b?x=1");
        assert_eq!(spec.receive, 1);
        assert_eq!(spec.timeout, Duration::from_secs(10));
        assert_eq!(spec.network_target().scheme, "wss");
        let plain = Spec::from_args(&args(&[("url", text("ws://example.test"))])).unwrap();
        assert_eq!(plain.port, 80);
        assert_eq!(plain.target, "/");
        let request = handshake_request(&plain, "KEY");
        assert!(request.starts_with("GET / HTTP/1.1\r\nHost: example.test\r\n"));
        assert!(request.contains("Sec-WebSocket-Key: KEY\r\n"));
        assert!(request.ends_with("\r\n\r\n"));
        assert!(
            plain
                .irreversible()
                .detail
                .unwrap()
                .starts_with("ws connect example.test:80")
        );
    }

    /// Covers the case: a missing or empty ca file is reported.
    #[test]
    fn a_missing_or_empty_ca_file_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.pem");
        assert_eq!(
            client_config(Some(&missing)).unwrap_err().code(),
            ErrorCode::Format
        );
        let empty = dir.path().join("empty.pem");
        std::fs::write(&empty, "nothing\n").unwrap();
        assert_eq!(
            client_config(Some(&empty)).unwrap_err().code(),
            ErrorCode::Format
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
