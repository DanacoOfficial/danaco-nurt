// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-net::socket
// Responsibility:   The commands net.tcp and net.udp: one exchange of bytes over a TCP connection or a UDP datagram, as a client or as a server.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The commands `net.tcp` and `net.udp`.
//!
//! Each call is one exchange. As a client the command connects to `host` and
//! `port` (UDP: addresses the datagram), writes `send` and reads the answer;
//! with `listen` it binds the address, waits for one connection (one
//! datagram), reads what the peer sends and then writes `send`. The result is
//! one `map` record with the bytes received as text, the addresses of both
//! ends and the sizes. Every wait ends at `timeout` and the answer is
//! limited to `max_bytes`, so a peer that stays silent or sends without end
//! cannot hold the command.
//!
//! The commands cover what `/dev/tcp/HOST/PORT` and `/dev/udp/HOST/PORT` do in
//! bash and what `System.Net.Sockets.TcpClient` does in PowerShell, with the
//! same behaviour on every system.

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::report::{Irreversible, IrreversibleEntry};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds,
    NetworkTarget, RecordStream, StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{self, Record, RecordKind, Value};

/// Name of the TCP command in the catalog.
pub const TCP_COMMAND: &str = "net.tcp";
/// Name of the UDP command in the catalog.
pub const UDP_COMMAND: &str = "net.udp";

/// Bytes read when the call gives no limit.
const DEFAULT_MAX_BYTES: u64 = 1 << 20;
/// Time to wait when the call gives no limit.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);
/// Longest wait between two checks of cancellation.
const POLL_SLICE: Duration = Duration::from_millis(50);
/// Address a server binds when the call names none.
const LOOPBACK: &str = "127.0.0.1";
/// Largest UDP datagram.
const DATAGRAM: usize = 65_535;
/// Read buffer of a TCP connection.
const CHUNK: usize = 16 * 1024;

const PARAM_HOST: &str = "host";
const PARAM_PORT: &str = "port";
const PARAM_SEND: &str = "send";
const PARAM_LISTEN: &str = "listen";
const PARAM_RECEIVE: &str = "receive";
const PARAM_MAX_BYTES: &str = "max_bytes";
const PARAM_TIMEOUT: &str = "timeout";

/// Transport of a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Transport {
    Tcp,
    Udp,
}

impl Transport {
    /// Returns the name of the protocol.
    fn name(self) -> &'static str {
        match self {
            Self::Tcp => "tcp",
            Self::Udp => "udp",
        }
    }

    /// Returns the name of the command of the protocol.
    fn command(self) -> &'static str {
        match self {
            Self::Tcp => TCP_COMMAND,
            Self::Udp => UDP_COMMAND,
        }
    }
}

/// What is read from the peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Receive {
    /// Until the peer closes the connection, the limit or the time is reached;
    /// one datagram for UDP.
    All,
    /// One line, up to the line feed.
    Line,
    /// Nothing.
    Nothing,
}

/// The parameters of one call.
#[derive(Debug, Clone)]
struct Spec {
    transport: Transport,
    host: Option<String>,
    port: u16,
    send: Vec<u8>,
    listen: bool,
    receive: Receive,
    max_bytes: usize,
    timeout: Duration,
}

impl Spec {
    /// Builds the specification from the bound arguments.
    fn from_args(transport: Transport, args: &BoundArgs) -> Result<Self> {
        let command = transport.command();
        let host = args.text(PARAM_HOST)?.map(str::to_owned);
        let listen = args.bool(PARAM_LISTEN)?.unwrap_or(false);
        if host.is_none() && !listen {
            return Err(Error::new(
                ErrorCode::MissingParam,
                format!("`{command}` needs the host to connect to, or `listen: true`"),
            )
            .with_fix(format!("{command} \"HOST\" PORT")));
        }
        let port = match args.int(PARAM_PORT)? {
            Some(port) => u16::try_from(port).map_err(|_| {
                Error::new(
                    ErrorCode::InvalidValue,
                    format!("`port` is {port}; use a number from 0 to 65535"),
                )
            })?,
            None => {
                return Err(Error::new(
                    ErrorCode::MissingParam,
                    format!("`{command}` needs a `port`"),
                )
                .with_fix(format!("{command} \"HOST\" PORT")));
            }
        };
        if port == 0 && !listen {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                "`port` 0 means any port and can only be bound with `listen: true`",
            ));
        }
        let receive = match args.value(PARAM_RECEIVE) {
            None | Some(Value::Null) => Receive::All,
            Some(Value::Enum(word) | Value::Text(word)) => match word.as_str() {
                "all" => Receive::All,
                "line" => Receive::Line,
                "none" => Receive::Nothing,
                other => {
                    return Err(Error::new(
                        ErrorCode::InvalidValue,
                        format!("`receive` does not accept `{other}`; use all, line or none"),
                    ));
                }
            },
            Some(other) => {
                return Err(Error::new(
                    ErrorCode::Type,
                    format!(
                        "`receive` takes all, line or none, found {}",
                        other.type_name()
                    ),
                ));
            }
        };
        let max_bytes = match args.value(PARAM_MAX_BYTES) {
            None | Some(Value::Null) => DEFAULT_MAX_BYTES,
            Some(Value::Size(size)) => size.bytes(),
            Some(Value::Int(number)) => u64::try_from(*number).map_err(|_| {
                Error::new(ErrorCode::InvalidValue, "`max_bytes` must not be negative")
            })?,
            Some(other) => {
                return Err(Error::new(
                    ErrorCode::Type,
                    format!("`max_bytes` takes a size, found {}", other.type_name()),
                ));
            }
        };
        let timeout = match args.value(PARAM_TIMEOUT) {
            None | Some(Value::Null) => DEFAULT_TIMEOUT,
            Some(Value::Duration(duration)) => duration.to_std().ok_or_else(|| {
                Error::new(ErrorCode::InvalidValue, "`timeout` must not be negative")
            })?,
            Some(other) => {
                return Err(Error::new(
                    ErrorCode::Type,
                    format!("`timeout` takes a duration, found {}", other.type_name()),
                ));
            }
        };
        Ok(Self {
            transport,
            host,
            port,
            send: send_bytes(args)?,
            listen,
            receive,
            max_bytes: usize::try_from(max_bytes).unwrap_or(usize::MAX),
            timeout,
        })
    }

    /// The address named by the call, resolved: the first address of the
    /// host, or for a server the address to bind.
    fn address(&self) -> Result<SocketAddr> {
        let host = self.host.as_deref().unwrap_or(LOOPBACK);
        (host, self.port)
            .to_socket_addrs()
            .map_err(|error| {
                Error::new(
                    ErrorCode::Network,
                    format!("cannot resolve {host}: {error}"),
                )
                .with_found(host.to_owned())
            })?
            .next()
            .ok_or_else(|| {
                Error::new(ErrorCode::Network, format!("{host} has no address"))
                    .with_found(host.to_owned())
            })
    }

    /// Returns the network target of the specification.
    fn target(&self) -> NetworkTarget {
        NetworkTarget {
            scheme: self.transport.name().to_owned(),
            host: self.host.clone().unwrap_or_else(|| LOOPBACK.to_owned()),
            port: Some(self.port),
            url: None,
        }
    }

    /// Returns the irreversible entry of the specification.
    fn irreversible(&self) -> IrreversibleEntry {
        let target = self.target();
        let mut entry = IrreversibleEntry::new(Irreversible::Network);
        entry.detail = Some(format!(
            "{} {} {}:{}",
            self.transport.name(),
            if self.listen { "listen" } else { "connect" },
            target.host,
            self.port
        ));
        entry
    }
}

/// The bytes of `send`: text, bytes or the content of a file.
fn send_bytes(args: &BoundArgs) -> Result<Vec<u8>> {
    match args.value(PARAM_SEND) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Text(text)) => Ok(text.clone().into_bytes()),
        Some(Value::Bytes(bytes)) => Ok(bytes.clone().into_vec()),
        Some(Value::Path(path)) => std::fs::read(path).map_err(|error| {
            Error::new(
                ErrorCode::NotFound,
                format!("cannot read the file `{path}` given as `send`: {error}"),
            )
        }),
        Some(other) => Err(Error::new(
            ErrorCode::Type,
            format!(
                "`send` takes text, bytes or a file, found {}",
                other.type_name()
            ),
        )),
    }
}

/// What one exchange produced.
#[derive(Debug, Default)]
struct Exchange {
    peer: Option<SocketAddr>,
    local: Option<SocketAddr>,
    sent: usize,
    data: Vec<u8>,
    truncated: bool,
    timed_out: bool,
}

/// Builds the network error for the failed action.
fn network_error(action: &str, error: &std::io::Error) -> Error {
    Error::new(ErrorCode::Network, format!("cannot {action}: {error}"))
}

/// Builds the timeout error for the action.
fn timeout_error(action: &str, timeout: Duration) -> Error {
    Error::new(
        ErrorCode::Timeout,
        format!("{action} did not finish within {} ms", timeout.as_millis()),
    )
}

/// Returns whether the error means that the operation would block.
fn is_wait(error: &std::io::Error) -> bool {
    matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

/// Time left until `deadline`, at most [`POLL_SLICE`] and at least one
/// millisecond, so that it is a valid socket timeout.
fn slice(deadline: Instant) -> Duration {
    deadline
        .saturating_duration_since(Instant::now())
        .min(POLL_SLICE)
        .max(Duration::from_millis(1))
}

/// Runs the exchange of `spec`.
fn run(ctx: &ExecCtx, spec: &Spec) -> Result<Exchange> {
    match (spec.transport, spec.listen) {
        (Transport::Tcp, false) => tcp_client(ctx, spec),
        (Transport::Tcp, true) => tcp_server(ctx, spec),
        (Transport::Udp, false) => udp_client(ctx, spec),
        (Transport::Udp, true) => udp_server(ctx, spec),
    }
}

/// Runs the TCP client exchange.
fn tcp_client(ctx: &ExecCtx, spec: &Spec) -> Result<Exchange> {
    let address = spec.address()?;
    ctx.checkpoint()?;
    let mut stream = TcpStream::connect_timeout(&address, spec.timeout).map_err(|error| {
        if is_wait(&error) {
            timeout_error(&format!("the connection to {address}"), spec.timeout)
        } else {
            network_error(&format!("connect to {address}"), &error)
        }
    })?;
    let mut exchange = Exchange {
        peer: stream.peer_addr().ok(),
        local: stream.local_addr().ok(),
        ..Exchange::default()
    };
    let deadline = Instant::now() + spec.timeout;
    write_all(ctx, &mut stream, spec, deadline, &mut exchange)?;
    read_stream(ctx, &mut stream, spec, deadline, &mut exchange)?;
    Ok(exchange)
}

/// Runs the TCP server exchange.
fn tcp_server(ctx: &ExecCtx, spec: &Spec) -> Result<Exchange> {
    let address = spec.address()?;
    let listener = TcpListener::bind(address)
        .map_err(|error| network_error(&format!("listen on {address}"), &error))?;
    listener
        .set_nonblocking(true)
        .map_err(|error| network_error("make the listener wait for a connection", &error))?;
    let deadline = Instant::now() + spec.timeout;
    let (mut stream, peer) = loop {
        ctx.checkpoint()?;
        match listener.accept() {
            Ok(accepted) => break accepted,
            Err(error) if is_wait(&error) => {
                if Instant::now() >= deadline {
                    return Err(timeout_error(
                        &format!("the wait for a connection on {address}"),
                        spec.timeout,
                    ));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(error) => return Err(network_error("accept a connection", &error)),
        }
    };
    stream
        .set_nonblocking(false)
        .map_err(|error| network_error("read from the connection", &error))?;
    let mut exchange = Exchange {
        peer: Some(peer),
        local: stream.local_addr().ok(),
        ..Exchange::default()
    };
    read_stream(ctx, &mut stream, spec, deadline, &mut exchange)?;
    write_all(ctx, &mut stream, spec, deadline, &mut exchange)?;
    Ok(exchange)
}

/// Writes `bytes` to the stream in slices, so that cancellation and the
/// deadline are checked while a peer that does not read holds the writer.
fn write_all(
    ctx: &ExecCtx,
    stream: &mut TcpStream,
    spec: &Spec,
    deadline: Instant,
    exchange: &mut Exchange,
) -> Result<()> {
    let mut rest = spec.send.as_slice();
    while !rest.is_empty() {
        ctx.checkpoint()?;
        stream
            .set_write_timeout(Some(slice(deadline)))
            .map_err(|error| network_error("write to the connection", &error))?;
        match stream.write(rest) {
            Ok(0) => break,
            Ok(count) => {
                exchange.sent += count;
                rest = rest.get(count..).unwrap_or_default();
            }
            Err(error) if is_wait(&error) => {
                if Instant::now() >= deadline {
                    return Err(timeout_error("the write to the connection", spec.timeout));
                }
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(network_error("write to the connection", &error)),
        }
    }
    stream
        .flush()
        .map_err(|error| network_error("write to the connection", &error))
}

/// Reads the answer: what `receive` asks for, within the limit and the time.
fn read_stream(
    ctx: &ExecCtx,
    stream: &mut TcpStream,
    spec: &Spec,
    deadline: Instant,
    exchange: &mut Exchange,
) -> Result<()> {
    if spec.receive == Receive::Nothing {
        return Ok(());
    }
    let mut buffer = vec![0u8; CHUNK];
    loop {
        ctx.checkpoint()?;
        if exchange.data.len() >= spec.max_bytes {
            exchange.truncated = true;
            return Ok(());
        }
        if Instant::now() >= deadline {
            exchange.timed_out = true;
            return Ok(());
        }
        stream
            .set_read_timeout(Some(slice(deadline)))
            .map_err(|error| network_error("read from the connection", &error))?;
        let room = (spec.max_bytes - exchange.data.len()).min(buffer.len());
        let Some(window) = buffer.get_mut(..room) else {
            return Ok(());
        };
        match stream.read(window) {
            Ok(0) => return Ok(()),
            Ok(count) => {
                exchange
                    .data
                    .extend_from_slice(buffer.get(..count).unwrap_or_default());
                if spec.receive == Receive::Line
                    && let Some(end) = exchange.data.iter().position(|byte| *byte == b'\n')
                {
                    exchange.data.truncate(end + 1);
                    return Ok(());
                }
            }
            Err(error) if is_wait(&error) => {}
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) if error.kind() == ErrorKind::ConnectionReset => return Ok(()),
            Err(error) => return Err(network_error("read from the connection", &error)),
        }
    }
}

/// Opens the UDP socket for the address.
fn udp_socket(address: &SocketAddr) -> Result<UdpSocket> {
    let local: SocketAddr = if address.is_ipv4() {
        ([0, 0, 0, 0], 0).into()
    } else {
        (std::net::Ipv6Addr::UNSPECIFIED, 0).into()
    };
    UdpSocket::bind(local).map_err(|error| network_error("open a UDP socket", &error))
}

/// Runs the UDP client exchange.
fn udp_client(ctx: &ExecCtx, spec: &Spec) -> Result<Exchange> {
    let address = spec.address()?;
    ctx.checkpoint()?;
    let socket = udp_socket(&address)?;
    let mut exchange = Exchange {
        peer: Some(address),
        local: socket.local_addr().ok(),
        ..Exchange::default()
    };
    exchange.sent = socket
        .send_to(&spec.send, address)
        .map_err(|error| network_error(&format!("send to {address}"), &error))?;
    receive_datagram(
        ctx,
        &socket,
        spec,
        Instant::now() + spec.timeout,
        &mut exchange,
    )?;
    Ok(exchange)
}

/// Runs the UDP server exchange.
fn udp_server(ctx: &ExecCtx, spec: &Spec) -> Result<Exchange> {
    let address = spec.address()?;
    let socket = UdpSocket::bind(address)
        .map_err(|error| network_error(&format!("listen on {address}"), &error))?;
    let mut exchange = Exchange {
        local: socket.local_addr().ok(),
        ..Exchange::default()
    };
    let deadline = Instant::now() + spec.timeout;
    let forced = Spec {
        receive: Receive::All,
        ..spec.clone()
    };
    receive_datagram(ctx, &socket, &forced, deadline, &mut exchange)?;
    if exchange.timed_out {
        return Err(timeout_error(
            &format!("the wait for a datagram on {address}"),
            spec.timeout,
        ));
    }
    if let Some(peer) = exchange.peer
        && !spec.send.is_empty()
    {
        exchange.sent = socket
            .send_to(&spec.send, peer)
            .map_err(|error| network_error(&format!("send to {peer}"), &error))?;
    }
    Ok(exchange)
}

/// Waits for one datagram; the first sender becomes the peer of a server.
fn receive_datagram(
    ctx: &ExecCtx,
    socket: &UdpSocket,
    spec: &Spec,
    deadline: Instant,
    exchange: &mut Exchange,
) -> Result<()> {
    if spec.receive == Receive::Nothing {
        return Ok(());
    }
    let mut buffer = vec![0u8; DATAGRAM];
    loop {
        ctx.checkpoint()?;
        if Instant::now() >= deadline {
            exchange.timed_out = true;
            return Ok(());
        }
        socket
            .set_read_timeout(Some(slice(deadline)))
            .map_err(|error| network_error("read a datagram", &error))?;
        match socket.recv_from(&mut buffer) {
            Ok((count, from)) => {
                let kept = count.min(spec.max_bytes);
                exchange.truncated = kept < count;
                exchange
                    .data
                    .extend_from_slice(buffer.get(..kept).unwrap_or_default());
                if spec.listen {
                    exchange.peer = Some(from);
                }
                return Ok(());
            }
            Err(error) if is_wait(&error) => {}
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) if error.kind() == ErrorKind::ConnectionReset => {}
            Err(error) => return Err(network_error("read a datagram", &error)),
        }
    }
}

/// The record of an exchange.
fn record(spec: &Spec, exchange: &Exchange, elapsed: Duration) -> Record {
    let text = String::from_utf8_lossy(&exchange.data).into_owned();
    let utf8 = std::str::from_utf8(&exchange.data).is_ok();
    let address = |address: Option<SocketAddr>| {
        address.map_or(Value::Null, |address| Value::Text(address.to_string()))
    };
    Record::new(RecordKind::Map)
        .with("protocol", Value::Enum(spec.transport.name().to_owned()))
        .with("peer", address(exchange.peer))
        .with("local", address(exchange.local))
        .with("sent", Value::from(len(exchange.sent)))
        .with("received", Value::from(len(exchange.data.len())))
        .with("data", Value::Text(text))
        .with("utf8", Value::Bool(utf8))
        .with("truncated", Value::Bool(exchange.truncated))
        .with("timed_out", Value::Bool(exchange.timed_out))
        .with(
            "elapsed",
            Value::Duration(value::Duration::from_millis(
                i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX),
            )),
        )
}

/// Converts the count to an unsigned number.
fn len(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// Returns the descriptor of the stage for the protocol.
fn describe(transport: Transport) -> StageDescriptor {
    StageDescriptor {
        command: transport.command().to_owned(),
        source: true,
        input: InputKinds::None,
    }
}

/// Checks the arguments of the stage statically.
fn check(transport: Transport, args: &BoundArgs) -> Result<StaticInfo> {
    let spec = Spec::from_args(transport, args)?;
    let mut info = StaticInfo {
        waits: true,
        ..StaticInfo::default()
    };
    info.network.push(spec.target());
    Ok(info)
}

/// Plans the effect of the stage.
fn plan(transport: Transport, args: &BoundArgs) -> Result<EffectPlan> {
    let spec = Spec::from_args(transport, args)?;
    let mut plan = EffectPlan::new();
    plan.irreversible.push(spec.irreversible());
    Ok(plan)
}

/// Applies the effect of the stage.
fn apply<'a>(
    transport: Transport,
    args: &'a BoundArgs,
    tx: &mut dyn MutationTx,
    ctx: &'a ExecCtx,
) -> Result<EffectOutcome<'a>> {
    let spec = Spec::from_args(transport, args)?;
    let entry = spec.irreversible();
    tx.mark_irreversible(entry.clone());
    let started = Instant::now();
    let exchange = run(ctx, &spec)?;
    let record = record(&spec, &exchange, started.elapsed());
    let mut outcome = EffectOutcome::new(StageOutput::records(RecordStream::once(record)));
    outcome.irreversible = vec![entry];
    Ok(outcome)
}

/// Implementation of `net.tcp`.
#[derive(Debug, Default, Clone, Copy)]
pub struct NetTcp;

impl StageImpl for NetTcp {
    /// Returns the descriptor of the TCP stage.
    fn descriptor(&self) -> StageDescriptor {
        describe(Transport::Tcp)
    }

    /// Checks the arguments of the TCP stage statically.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        check(Transport::Tcp, args)
    }

    /// Returns the TCP stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for NetTcp {
    /// Plans the effect of the TCP stage.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        _ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        plan(Transport::Tcp, args)
    }

    /// Applies the effect of the TCP stage.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        _plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        apply(Transport::Tcp, args, tx, ctx)
    }
}

/// Implementation of `net.udp`.
#[derive(Debug, Default, Clone, Copy)]
pub struct NetUdp;

impl StageImpl for NetUdp {
    /// Returns the descriptor of the UDP stage.
    fn descriptor(&self) -> StageDescriptor {
        describe(Transport::Udp)
    }

    /// Checks the arguments of the UDP stage statically.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        check(Transport::Udp, args)
    }

    /// Returns the UDP stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for NetUdp {
    /// Plans the effect of the UDP stage.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        _ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        plan(Transport::Udp, args)
    }

    /// Applies the effect of the UDP stage.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        _plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        apply(Transport::Udp, args, tx, ctx)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::thread;

    use nurt_contracts::stage::ArgValue;

    use super::*;

    /// Builds the specification of the loopback for the tests.
    fn spec(transport: Transport, port: u16) -> Spec {
        Spec {
            transport,
            host: Some(LOOPBACK.to_owned()),
            port,
            send: b"ping\n".to_vec(),
            listen: false,
            receive: Receive::Line,
            max_bytes: 1024,
            timeout: Duration::from_secs(5),
        }
    }

    /// Returns a free TCP port for the tests.
    fn free_tcp_port() -> u16 {
        TcpListener::bind((LOOPBACK, 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    /// Returns a free UDP port for the tests.
    fn free_udp_port() -> u16 {
        UdpSocket::bind((LOOPBACK, 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    /// Covers the case: tcp client sends and reads one line.
    #[test]
    fn tcp_client_sends_and_reads_one_line() {
        let listener = TcpListener::bind((LOOPBACK, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(stream.try_clone().unwrap())
                .read_line(&mut line)
                .unwrap();
            stream.write_all(format!("echo {line}").as_bytes()).unwrap();
        });
        let context = nurt_testkit::ctx::TestContext::new();
        let ctx = context.ctx();
        let exchange = run(&ctx, &spec(Transport::Tcp, port)).unwrap();
        server.join().unwrap();
        assert_eq!(exchange.sent, 5);
        assert_eq!(String::from_utf8_lossy(&exchange.data), "echo ping\n");
        assert!(!exchange.timed_out && !exchange.truncated);
    }

    /// Covers the case: tcp client reads until the peer closes.
    #[test]
    fn tcp_client_reads_until_the_peer_closes() {
        let listener = TcpListener::bind((LOOPBACK, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.write_all(b"banner").unwrap();
        });
        let context = nurt_testkit::ctx::TestContext::new();
        let ctx = context.ctx();
        let mut wanted = spec(Transport::Tcp, port);
        wanted.send = Vec::new();
        wanted.receive = Receive::All;
        let exchange = run(&ctx, &wanted).unwrap();
        server.join().unwrap();
        assert_eq!(exchange.data, b"banner");
    }

    /// Covers the case: the answer is cut at the limit.
    #[test]
    fn the_answer_is_cut_at_the_limit() {
        let listener = TcpListener::bind((LOOPBACK, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.write_all(&[b'x'; 10_000]).ok();
        });
        let context = nurt_testkit::ctx::TestContext::new();
        let ctx = context.ctx();
        let mut wanted = spec(Transport::Tcp, port);
        wanted.send = Vec::new();
        wanted.receive = Receive::All;
        wanted.max_bytes = 100;
        let exchange = run(&ctx, &wanted).unwrap();
        server.join().unwrap();
        assert_eq!(exchange.data.len(), 100);
        assert!(exchange.truncated);
    }

    /// Covers the case: a silent peer ends the read at the time limit.
    #[test]
    fn a_silent_peer_ends_the_read_at_the_time_limit() {
        let listener = TcpListener::bind((LOOPBACK, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            thread::sleep(Duration::from_millis(600));
            drop(stream);
        });
        let context = nurt_testkit::ctx::TestContext::new();
        let ctx = context.ctx();
        let mut wanted = spec(Transport::Tcp, port);
        wanted.send = Vec::new();
        wanted.receive = Receive::All;
        wanted.timeout = Duration::from_millis(200);
        let exchange = run(&ctx, &wanted).unwrap();
        server.join().unwrap();
        assert!(exchange.timed_out);
        assert!(exchange.data.is_empty());
    }

    /// Covers the case: a refused connection is a network error.
    #[test]
    fn a_refused_connection_is_a_network_error() {
        let context = nurt_testkit::ctx::TestContext::new();
        let ctx = context.ctx();
        let error = run(&ctx, &spec(Transport::Tcp, free_tcp_port())).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Network);
    }

    /// Covers the case: tcp server reads the request and answers.
    #[test]
    fn tcp_server_reads_the_request_and_answers() {
        let port = free_tcp_port();
        let client = thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut stream = loop {
                match TcpStream::connect((LOOPBACK, port)) {
                    Ok(stream) => break stream,
                    Err(error) => {
                        assert!(Instant::now() < deadline, "{error}");
                        thread::sleep(Duration::from_millis(20));
                    }
                }
            };
            stream.write_all(b"hello\n").unwrap();
            let mut answer = String::new();
            BufReader::new(stream).read_line(&mut answer).unwrap();
            answer
        });
        let context = nurt_testkit::ctx::TestContext::new();
        let ctx = context.ctx();
        let mut wanted = spec(Transport::Tcp, port);
        wanted.listen = true;
        wanted.send = b"welcome\n".to_vec();
        let exchange = run(&ctx, &wanted).unwrap();
        assert_eq!(client.join().unwrap(), "welcome\n");
        assert_eq!(String::from_utf8_lossy(&exchange.data), "hello\n");
        assert_eq!(exchange.sent, 8);
    }

    /// Covers the case: udp client gets the reply datagram.
    #[test]
    fn udp_client_gets_the_reply_datagram() {
        let server = UdpSocket::bind((LOOPBACK, 0)).unwrap();
        let port = server.local_addr().unwrap().port();
        let echo = thread::spawn(move || {
            let mut buffer = [0u8; 64];
            let (count, from) = server.recv_from(&mut buffer).unwrap();
            server.send_to(&buffer[..count], from).unwrap();
        });
        let context = nurt_testkit::ctx::TestContext::new();
        let ctx = context.ctx();
        let mut wanted = spec(Transport::Udp, port);
        wanted.receive = Receive::All;
        let exchange = run(&ctx, &wanted).unwrap();
        echo.join().unwrap();
        assert_eq!(exchange.data, b"ping\n");
        assert_eq!(exchange.sent, 5);
    }

    /// Covers the case: udp server answers the sender.
    #[test]
    fn udp_server_answers_the_sender() {
        let port = free_udp_port();
        let client = thread::spawn(move || {
            let socket = UdpSocket::bind((LOOPBACK, 0)).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut buffer = [0u8; 64];
            loop {
                socket.send_to(b"who", (LOOPBACK, port)).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_millis(100)))
                    .unwrap();
                if let Ok((count, _)) = socket.recv_from(&mut buffer) {
                    return buffer[..count].to_vec();
                }
                assert!(Instant::now() < deadline, "no answer");
            }
        });
        let context = nurt_testkit::ctx::TestContext::new();
        let ctx = context.ctx();
        let mut wanted = spec(Transport::Udp, port);
        wanted.listen = true;
        wanted.send = b"me".to_vec();
        let exchange = run(&ctx, &wanted).unwrap();
        assert_eq!(client.join().unwrap(), b"me");
        assert_eq!(exchange.data, b"who");
    }

    /// Covers the case: a call needs a port and a host or listen.
    #[test]
    fn a_call_needs_a_port_and_a_host_or_listen() {
        let host_only = BoundArgs::new(TCP_COMMAND).with(
            PARAM_HOST,
            ArgValue::Value(Value::Text("example.test".to_owned())),
            false,
        );
        assert_eq!(
            Spec::from_args(Transport::Tcp, &host_only)
                .unwrap_err()
                .code(),
            ErrorCode::MissingParam
        );
        let port_only =
            BoundArgs::new(TCP_COMMAND).with(PARAM_PORT, ArgValue::Value(Value::Int(80)), false);
        assert_eq!(
            Spec::from_args(Transport::Tcp, &port_only)
                .unwrap_err()
                .code(),
            ErrorCode::MissingParam
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
