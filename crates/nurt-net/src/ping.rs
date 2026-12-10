// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-net::ping
// Responsibility:   ICMP echo requests.
// Dependencies:     nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! ICMP echo requests.
//!
//! `network.ping` sends echo requests to a host and reports how many replies
//! arrived and their round-trip times. No privilege is needed: Linux and
//! macOS use ICMP datagram sockets (`SOCK_DGRAM` with `IPPROTO_ICMP` or
//! `IPPROTO_ICMPV6`), Windows uses `IcmpSendEcho` and `Icmp6SendEcho2`. Raw
//! sockets are never opened. On Linux an ICMP datagram socket is allowed
//! only for the groups in `net.ipv4.ping_group_range`; for other accounts the
//! command fails with `E_PRIVILEGE` and a fix that widens the range.
//!
//! Requests are sent one second apart, as by the `ping` program. A host name
//! is resolved by the resolver of the operating system
//! ([`crate::dns::resolve_host`]) and the first address is used.

use std::net::IpAddr;
use std::time::{Duration, Instant};

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::PingResult;
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, ExecCtx, InputKinds, NetworkTarget, ReadStage, RecordStream,
    StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, Value};

use crate::dns::resolve_host;
use crate::interfaces::SysRoot;

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

/// Name of the command in the catalog.
pub const COMMAND: &str = "network.ping";

const PARAM_HOST: &str = "host";
const PARAM_COUNT: &str = "count";
const PARAM_TIMEOUT: &str = "timeout";

/// Requests sent when `count` is not given.
const DEFAULT_COUNT: u64 = 4;
/// Time to wait for each reply when `timeout` is not given.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(2);
/// Time between the starts of two requests.
const INTERVAL: Duration = Duration::from_secs(1);
/// Phase name of the progress events.
const PROGRESS_PHASE: &str = "echo";
/// Percent of a whole, for the loss.
const PERCENT: f64 = 100.0;
/// Milliseconds per second, for round-trip times.
const MILLIS_PER_SECOND: f64 = 1000.0;
/// Tenths of a millisecond in a millisecond, for the rounding of round-trip times.
const TENTHS_PER_MILLISECOND: f64 = 10.0;
/// Length of the payload of a request: an identifying token.
pub(crate) const PAYLOAD_LEN: usize = 8;
/// Longest wait between two checks of cancellation.
#[cfg(unix)]
const POLL_SLICE: Duration = Duration::from_millis(100);

/// Socket able to send one echo request and wait for its reply.
trait Echo {
    /// Sends request `sequence` and waits up to `timeout` for the reply.
    /// Returns the round-trip time, or `None` when no reply arrived in time.
    /// `check` is called while waiting and ends the wait with its error.
    fn echo(
        &mut self,
        sequence: u16,
        timeout: Duration,
        check: &dyn Fn() -> Result<()>,
    ) -> Result<Option<Duration>>;
}

/// Opens the echo channel to the address.
#[cfg(unix)]
fn open(address: IpAddr, root: &SysRoot) -> Result<Box<dyn Echo>> {
    Ok(Box::new(unix::DatagramEcho::open(address, root)?))
}

/// Opens the echo channel to the address.
#[cfg(windows)]
fn open(address: IpAddr, _root: &SysRoot) -> Result<Box<dyn Echo>> {
    Ok(Box::new(windows::IcmpEcho::open(address)?))
}

/// Reports that the echo channel is not supported on this platform.
#[cfg(not(any(unix, windows)))]
fn open(_address: IpAddr, _root: &SysRoot) -> Result<Box<dyn Echo>> {
    Err(Error::new(
        ErrorCode::OsOnly,
        "network.ping is available on Linux, macOS and Windows",
    ))
}

/// Statistics of a run of echo requests.
///
/// `rtts` holds the round-trip times of the replies in milliseconds.
///
/// ```
/// use nurt_net::ping::statistics;
///
/// let result = statistics("host", "192.0.2.1".parse().unwrap(), 4, &[10.0, 20.0, 30.0]);
/// assert_eq!(result.received, 3);
/// assert_eq!(result.loss, 25.0);
/// assert_eq!(result.rtt_avg, Some(20.0));
/// ```
///
/// The standard deviation is the population deviation, as reported by `ping`;
/// the minimum, maximum, average and deviation are rounded to 0.1 ms.
#[must_use]
pub fn statistics(host: &str, address: IpAddr, sent: u64, rtts: &[f64]) -> PingResult {
    let received = u64::try_from(rtts.len()).unwrap_or(u64::MAX);
    let loss = if sent == 0 {
        0.0
    } else {
        (sent.saturating_sub(received)) as f64 * PERCENT / sent as f64
    };
    let mut result = PingResult {
        host: host.to_owned(),
        address: address.to_string(),
        sent,
        received,
        loss,
        ..PingResult::default()
    };
    if !rtts.is_empty() {
        let count = rtts.len() as f64;
        let average = rtts.iter().sum::<f64>() / count;
        let variance = rtts.iter().map(|rtt| (rtt - average).powi(2)).sum::<f64>() / count;
        result.rtt_min = rtts
            .iter()
            .copied()
            .reduce(f64::min)
            .map(tenth_of_millisecond);
        result.rtt_max = rtts
            .iter()
            .copied()
            .reduce(f64::max)
            .map(tenth_of_millisecond);
        result.rtt_avg = Some(tenth_of_millisecond(average));
        result.rtt_stddev = Some(tenth_of_millisecond(variance.sqrt()));
    }
    result
}

/// Rounds a time in milliseconds to a tenth of a millisecond, the precision
/// that a round trip of a request has.
fn tenth_of_millisecond(millis: f64) -> f64 {
    (millis * TENTHS_PER_MILLISECOND).round() / TENTHS_PER_MILLISECOND
}

/// Returns a duration in milliseconds.
fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * MILLIS_PER_SECOND
}

/// Statistics of a run of echo requests to an address.
///
/// The `count` requests are sent one second apart. System files
/// (`/proc/sys/net/ipv4/ping_group_range` for the error of a refused socket)
/// are read below `root`. Progress events report the requests sent.
///
/// # Errors
///
/// The function fails with `E_PRIVILEGE` when the system refuses an ICMP
/// socket to the account, with `E_NETWORK` (problem `icmp`) when a request
/// cannot be sent, and with `E_CANCELLED` or `E_TIMEOUT` when the execution
/// is cancelled or reaches its time limit.
///
/// # Examples
///
/// ```no_run
/// use std::time::Duration;
/// use nurt_net::interfaces::SysRoot;
/// use nurt_net::ping::ping;
///
/// # fn run(ctx: &nurt_contracts::stage::ExecCtx) -> nurt_contracts::error::Result<()> {
/// let address = "127.0.0.1".parse().unwrap();
/// let result = ping("localhost", address, 2, Duration::from_secs(1), &SysRoot::host(), ctx)?;
/// assert_eq!(result.sent, 2);
/// # Ok(())
/// # }
/// ```
/// The example shows the use of `ping`.
pub fn ping(
    host: &str,
    address: IpAddr,
    count: u64,
    timeout: Duration,
    root: &SysRoot,
    ctx: &ExecCtx,
) -> Result<PingResult> {
    ctx.checkpoint()?;
    let mut socket = open(address, root)?;
    series(socket.as_mut(), host, address, count, timeout, ctx)
}

/// Returns the statistics of `count` requests sent through `socket` one
/// interval apart.
fn series(
    socket: &mut dyn Echo,
    host: &str,
    address: IpAddr,
    count: u64,
    timeout: Duration,
    ctx: &ExecCtx,
) -> Result<PingResult> {
    let mut rtts = Vec::new();
    let mut sent = 0;
    let mut previous: Option<Instant> = None;
    let check = || ctx.checkpoint();
    for index in 0..count {
        if let Some(started) = previous {
            let wait = INTERVAL.saturating_sub(started.elapsed());
            if !wait.is_zero() {
                ctx.sleep(wait)?;
            }
        }
        previous = Some(Instant::now());
        let sequence = u16::try_from((index + 1) % (u64::from(u16::MAX) + 1)).unwrap_or(0);
        sent += 1;
        if let Some(rtt) = socket.echo(sequence, timeout, &check)? {
            rtts.push(millis(rtt));
        }
        ctx.progress(PROGRESS_PHASE, sent, Some(count));
    }
    Ok(statistics(host, address, sent, &rtts))
}

/// Returns the number of the echo requests.
fn count(args: &BoundArgs) -> Result<u64> {
    match args.int(PARAM_COUNT)? {
        None => Ok(DEFAULT_COUNT),
        Some(count) => u64::try_from(count)
            .ok()
            .filter(|count| *count > 0)
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidValue,
                    "count must be at least 1; give a value such as count: 4",
                )
                .with_found(count.to_string())
            }),
    }
}

/// Returns the timeout of the echo request.
fn timeout(args: &BoundArgs) -> Result<Duration> {
    match args.value(PARAM_TIMEOUT) {
        None | Some(Value::Null) => Ok(DEFAULT_TIMEOUT),
        Some(Value::Duration(duration)) => duration
            .to_std()
            .filter(|duration| !duration.is_zero())
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidValue,
                    "timeout must be longer than zero; give a value such as timeout: 2s",
                )
                .with_found(format!("{}ms", duration.as_millis()))
            }),
        Some(other) => Err(Error::new(
            ErrorCode::Type,
            format!(
                "`{COMMAND}` expects a duration for `{PARAM_TIMEOUT}`, not {}",
                other.type_name()
            ),
        )),
    }
}

/// Returns the host to ping.
fn host(args: &BoundArgs) -> Result<&str> {
    args.require(PARAM_HOST)?;
    args.text(PARAM_HOST)?
        .filter(|host| !host.trim().is_empty())
        .ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidValue,
                "host must be a host name or an address such as 192.0.2.1",
            )
        })
}

/// Implementation of the `network.ping` command.
///
/// ```
/// use nurt_contracts::stage::StageImpl;
/// use nurt_net::ping::Ping;
///
/// assert_eq!(Ping::new().descriptor().command, "network.ping");
/// ```
#[derive(Debug, Clone, Default)]
pub struct Ping {
    root: SysRoot,
}

impl Ping {
    /// The command reading system files of the host.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The command reading system files below `root`.
    #[must_use]
    pub fn with_root(root: SysRoot) -> Self {
        Self { root }
    }
}

impl StageImpl for Ping {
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
        count(args)?;
        timeout(args)?;
        let mut info = StaticInfo::default();
        if let Some(host) = args.text(PARAM_HOST)? {
            info.network.push(NetworkTarget {
                scheme: "icmp".to_owned(),
                host: host.to_owned(),
                port: None,
                url: None,
            });
        }
        Ok(info)
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Ping {
    /// Executes the stage and returns the records of the replies.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let host = host(args)?;
        let count = count(args)?;
        let timeout = timeout(args)?;
        let address = resolve_host(host)?.into_iter().next().ok_or_else(|| {
            Error::new(ErrorCode::Network, format!("host `{host}` has no address"))
                .with_problem("dns")
        })?;
        let result = ping(host, address, count, timeout, &self.root, ctx)?;
        Ok(StageOutput::records(RecordStream::once(Record::from(
            result,
        ))))
    }
}

/// Internet checksum of RFC 1071 over `bytes`.
#[cfg(any(unix, test))]
pub(crate) fn checksum(bytes: &[u8]) -> u16 {
    let mut sum: u32 = bytes
        .chunks(2)
        .map(|pair| match pair {
            [high, low] => u32::from(u16::from_be_bytes([*high, *low])),
            [high] => u32::from(u16::from_be_bytes([*high, 0])),
            _ => 0,
        })
        .sum();
    while sum > u32::from(u16::MAX) {
        sum = (sum & u32::from(u16::MAX)) + (sum >> u16::BITS);
    }
    !u16::try_from(sum).unwrap_or(u16::MAX)
}

#[cfg(test)]
#[path = "tests/ping.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
