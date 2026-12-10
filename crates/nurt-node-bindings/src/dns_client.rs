// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/dns_client.rs
// Responsibility:   DNS client of the cares_wrap binding: server list, query exchange over UDP and TCP, answer filtering and error codes.
// Dependencies:     hickory_resolver (message types only), std
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! DNS client of the `cares_wrap` binding.
//!
//! The client plays the role of c-ares in Node: it sends one query to the
//! configured servers, retries with a growing time limit, and reports a
//! failure with the name of the c-ares error that Node exposes as `err.code`
//! (`ENOTFOUND`, `ENODATA`, `ECONNREFUSED`, `ETIMEOUT`, ...). The messages are
//! built and parsed with the types of `hickory-proto`; the exchange itself is
//! blocking, one UDP datagram per attempt that falls back to TCP when the
//! answer is truncated (RFC 1035 section 4.2, RFC 7766). It runs on a thread
//! of the thread pool, never on the loop thread.
//!
//! The servers come from `/etc/resolv.conf` (or the network adapters on
//! Windows) until a program calls `setServers`. Queries are sent as written,
//! without search domains, as `ares_query` does.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream, UdpSocket};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use hickory_resolver::proto::op::{Message, MessageType, Query, ResponseCode};
use hickory_resolver::proto::rr::{Name, Record, RecordType};

/// Port of DNS servers.
pub(crate) const DNS_PORT: u16 = 53;

/// Time limit of the first attempt when the program does not give one (the
/// default of c-ares).
const DEFAULT_TIMEOUT: Duration = Duration::from_millis(2000);
/// Number of rounds over the servers when the program does not give one.
const DEFAULT_TRIES: u32 = 4;
/// Longest wait between two checks of a cancellation.
const POLL_SLICE: Duration = Duration::from_millis(100);
/// Receive buffer for UDP answers.
const UDP_BUFFER: usize = 4096;
/// Largest doubling of the time limit between rounds.
const MAX_DOUBLINGS: u32 = 6;

/// Reason that a query failed, named as the c-ares error that Node reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    /// The name exists but has no record of the type (`ENODATA`).
    NoData,
    /// The server could not interpret the query (`EFORMERR`).
    FormErr,
    /// The server failed to answer (`ESERVFAIL`).
    ServFail,
    /// The name does not exist (`ENOTFOUND`).
    NotFound,
    /// The server does not implement the query (`ENOTIMP`).
    NotImp,
    /// The server refused the query (`EREFUSED`).
    Refused,
    /// The name is not a valid domain name (`EBADNAME`).
    BadName,
    /// The answer cannot be read (`EBADRESP`).
    BadResp,
    /// No server accepted the connection (`ECONNREFUSED`).
    ConnRefused,
    /// No server answered in time (`ETIMEOUT`).
    Timeout,
    /// The program cancelled the query (`ECANCELLED`).
    Cancelled,
}

impl Failure {
    /// The code that Node puts into `err.code`.
    pub(crate) fn code(self) -> &'static str {
        match self {
            Failure::NoData => "ENODATA",
            Failure::FormErr => "EFORMERR",
            Failure::ServFail => "ESERVFAIL",
            Failure::NotFound => "ENOTFOUND",
            Failure::NotImp => "ENOTIMP",
            Failure::Refused => "EREFUSED",
            Failure::BadName => "EBADNAME",
            Failure::BadResp => "EBADRESP",
            Failure::ConnRefused => "ECONNREFUSED",
            Failure::Timeout => "ETIMEOUT",
            Failure::Cancelled => "ECANCELLED",
        }
    }
}

/// Servers and limits of one resolver channel.
#[derive(Clone, Debug)]
pub(crate) struct Settings {
    /// Servers in the order in which they are asked.
    pub(crate) servers: Vec<SocketAddr>,
    /// Time limit of the first round.
    pub(crate) timeout: Duration,
    /// Number of rounds over the servers.
    pub(crate) tries: u32,
    /// Upper bound of the time limit of a round; `None` for no bound.
    pub(crate) max_timeout: Option<Duration>,
    /// Local address of the IPv4 sockets.
    pub(crate) local_v4: Option<Ipv4Addr>,
    /// Local address of the IPv6 sockets.
    pub(crate) local_v6: Option<Ipv6Addr>,
}

impl Settings {
    /// Settings with the servers of the system and the limits the program
    /// gave: `timeout_ms` below zero and `tries` of zero select the defaults,
    /// `max_timeout_ms` of zero means no bound.
    pub(crate) fn new(timeout_ms: i64, tries: i64, max_timeout_ms: i64) -> Settings {
        let timeout = u64::try_from(timeout_ms)
            .ok()
            .filter(|millis| *millis > 0)
            .map_or(DEFAULT_TIMEOUT, Duration::from_millis);
        let tries = u32::try_from(tries)
            .ok()
            .filter(|count| *count > 0)
            .unwrap_or(DEFAULT_TRIES);
        let max_timeout = u64::try_from(max_timeout_ms)
            .ok()
            .filter(|millis| *millis > 0)
            .map(Duration::from_millis);
        Settings {
            servers: system_servers(),
            timeout,
            tries,
            max_timeout,
            local_v4: None,
            local_v6: None,
        }
    }

    /// The time limit of round `round` (counted from zero): the base limit
    /// doubled for every earlier round, bounded by `max_timeout`.
    fn wait_for(&self, round: u32) -> Duration {
        let wait = self.timeout.saturating_mul(1 << round.min(MAX_DOUBLINGS));
        self.max_timeout
            .map_or(wait, |bound| wait.min(bound.max(self.timeout)))
    }
}

/// The servers of the system configuration; the local host when there is none.
pub(crate) fn system_servers() -> Vec<SocketAddr> {
    let servers = read_system_servers();
    if servers.is_empty() {
        vec![SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), DNS_PORT)]
    } else {
        servers
    }
}

/// Reads the name servers from the system resolver configuration.
#[cfg(unix)]
fn read_system_servers() -> Vec<SocketAddr> {
    std::fs::read_to_string("/etc/resolv.conf")
        .map(|text| parse_resolv_conf(&text))
        .unwrap_or_default()
}

/// Reads the name servers from the system resolver configuration.
#[cfg(windows)]
fn read_system_servers() -> Vec<SocketAddr> {
    hickory_resolver::system_conf::read_system_conf()
        .map(|(config, _options)| {
            let mut servers: Vec<SocketAddr> = config
                .name_servers()
                .iter()
                .map(|server| SocketAddr::new(server.ip, DNS_PORT))
                .collect();
            servers.dedup();
            servers
        })
        .unwrap_or_default()
}

/// The `nameserver` lines of the text of a `resolv.conf` file; a scope after
/// `%` is dropped.
#[cfg(any(unix, test))]
pub(crate) fn parse_resolv_conf(text: &str) -> Vec<SocketAddr> {
    let mut servers = Vec::new();
    for line in text.lines() {
        let content = line.split(['#', ';']).next().unwrap_or_default();
        let mut words = content.split_whitespace();
        if words.next() != Some("nameserver") {
            continue;
        }
        let address = words
            .next()
            .map(|word| word.split('%').next().unwrap_or(word))
            .and_then(|word| word.parse::<IpAddr>().ok());
        if let Some(ip) = address {
            servers.push(SocketAddr::new(ip, DNS_PORT));
        }
    }
    servers
}

/// Token that tells a running query that its channel was cancelled.
#[derive(Clone, Debug)]
pub(crate) struct Cancel {
    epoch: Arc<AtomicU64>,
    issued: u64,
}

impl Cancel {
    /// A token that is valid until the epoch counter changes.
    pub(crate) fn new(epoch: &Arc<AtomicU64>) -> Cancel {
        Cancel {
            epoch: epoch.clone(),
            issued: epoch.load(Ordering::SeqCst),
        }
    }

    /// `true` after the channel was cancelled.
    pub(crate) fn is_cancelled(&self) -> bool {
        self.epoch.load(Ordering::SeqCst) != self.issued
    }
}

/// What a query asks, to recognize the answer to it.
struct Question {
    name: Name,
    record_type: RecordType,
}

/// The domain name of `text`, as a fully qualified name.
pub(crate) fn domain_name(text: &str) -> Result<Name, Failure> {
    let mut name = Name::from_utf8(text).map_err(|_| Failure::BadName)?;
    name.set_fqdn(true);
    Ok(name)
}

/// The name of the pointer record of `ip` (`in-addr.arpa` or `ip6.arpa`).
pub(crate) fn reverse_name(ip: IpAddr) -> Result<Name, Failure> {
    let text = match ip {
        IpAddr::V4(address) => {
            let octets = address.octets();
            format!(
                "{}.{}.{}.{}.in-addr.arpa.",
                octets[3], octets[2], octets[1], octets[0]
            )
        }
        IpAddr::V6(address) => {
            let mut text = String::with_capacity(73);
            for byte in address.octets().iter().rev() {
                text.push_str(&format!("{:x}.{:x}.", byte & 0x0f, byte >> 4));
            }
            text.push_str("ip6.arpa.");
            text
        }
    };
    domain_name(&text)
}

/// The names of the lines of a hosts file whose address is `ip`.
pub(crate) fn hosts_names(path: &Path, ip: IpAddr) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    for line in text.lines() {
        let content = line.split('#').next().unwrap_or_default();
        let mut words = content.split_whitespace();
        let Some(address) = words.next() else {
            continue;
        };
        let address = address.split('%').next().unwrap_or(address);
        if address.parse::<IpAddr>().ok() == Some(ip) {
            let names: Vec<String> = words.map(str::to_owned).collect();
            if !names.is_empty() {
                return names;
            }
        }
    }
    Vec::new()
}

/// The hosts file of the system.
pub(crate) fn system_hosts_path() -> std::path::PathBuf {
    #[cfg(windows)]
    {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        Path::new(&root)
            .join("System32")
            .join("drivers")
            .join("etc")
            .join("hosts")
    }
    #[cfg(not(windows))]
    {
        std::path::PathBuf::from("/etc/hosts")
    }
}

/// Sends the query for `name` and `record_type` to the servers of `settings`
/// and returns the first usable answer: a message with the code `NoError` or
/// `NXDomain`. A server that fails, refuses or stays silent is skipped; the
/// failure of the last attempt is the result when no server gives an answer.
pub(crate) fn lookup(
    settings: &Settings,
    name: &Name,
    record_type: RecordType,
    cancel: &Cancel,
) -> Result<Message, Failure> {
    let mut query = Message::query();
    query.metadata.recursion_desired = true;
    query.add_query(Query::query(name.clone(), record_type));
    let id = query.metadata.id;
    let bytes = query.to_vec().map_err(|_| Failure::BadName)?;
    let question = Question {
        name: name.clone(),
        record_type,
    };
    let mut last = Failure::ConnRefused;
    for round in 0..settings.tries.max(1) {
        let wait = settings.wait_for(round);
        for server in &settings.servers {
            if cancel.is_cancelled() {
                return Err(Failure::Cancelled);
            }
            match exchange(settings, *server, &bytes, id, &question, wait, cancel) {
                Ok(message) => match message.metadata.response_code {
                    ResponseCode::NoError | ResponseCode::NXDomain => return Ok(message),
                    ResponseCode::ServFail => last = Failure::ServFail,
                    ResponseCode::NotImp => last = Failure::NotImp,
                    ResponseCode::Refused => last = Failure::Refused,
                    ResponseCode::FormErr => return Err(Failure::FormErr),
                    _ => last = Failure::BadResp,
                },
                Err(Failure::Cancelled) => return Err(Failure::Cancelled),
                Err(failure) => last = failure,
            }
        }
    }
    Err(last)
}

/// The records of `message` whose type is in `wanted`. A message without such
/// records is a failure: `NXDomain` gives `NotFound`, the other codes
/// `NoData`.
pub(crate) fn answers(message: &Message, wanted: &[RecordType]) -> Result<Vec<Record>, Failure> {
    if message.metadata.response_code == ResponseCode::NXDomain {
        return Err(Failure::NotFound);
    }
    let found: Vec<Record> = message
        .answers
        .iter()
        .filter(|record| wanted.contains(&record.record_type()))
        .cloned()
        .collect();
    if found.is_empty() {
        Err(Failure::NoData)
    } else {
        Ok(found)
    }
}

/// Sends the query to the server and returns the response.
fn exchange(
    settings: &Settings,
    server: SocketAddr,
    query: &[u8],
    id: u16,
    question: &Question,
    wait: Duration,
    cancel: &Cancel,
) -> Result<Message, Failure> {
    let answer = udp_exchange(settings, server, query, id, question, wait, cancel)?;
    if answer.metadata.truncation {
        return tcp_exchange(server, query, id, question, wait, cancel);
    }
    Ok(answer)
}

/// Maps the input and output error to the failure kind.
fn failure_of(error: &io::Error) -> Failure {
    match error.kind() {
        io::ErrorKind::ConnectionRefused
        | io::ErrorKind::ConnectionReset
        | io::ErrorKind::NotFound => Failure::ConnRefused,
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Failure::Timeout,
        _ => Failure::ConnRefused,
    }
}

/// Sends the query to the server over UDP and returns the response.
fn udp_exchange(
    settings: &Settings,
    server: SocketAddr,
    query: &[u8],
    id: u16,
    question: &Question,
    wait: Duration,
    cancel: &Cancel,
) -> Result<Message, Failure> {
    let local = match server {
        SocketAddr::V4(_) => SocketAddr::new(
            settings
                .local_v4
                .map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), IpAddr::V4),
            0,
        ),
        SocketAddr::V6(_) => SocketAddr::new(
            settings
                .local_v6
                .map_or(IpAddr::V6(Ipv6Addr::UNSPECIFIED), IpAddr::V6),
            0,
        ),
    };
    let socket = UdpSocket::bind(local).map_err(|error| failure_of(&error))?;
    socket.connect(server).map_err(|error| failure_of(&error))?;
    socket.send(query).map_err(|error| failure_of(&error))?;
    let started = Instant::now();
    let mut buffer = vec![0_u8; UDP_BUFFER];
    loop {
        if cancel.is_cancelled() {
            return Err(Failure::Cancelled);
        }
        let remaining = wait.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return Err(Failure::Timeout);
        }
        socket
            .set_read_timeout(Some(remaining.min(POLL_SLICE)))
            .map_err(|error| failure_of(&error))?;
        match socket.recv(&mut buffer) {
            Ok(length) => {
                let message = buffer
                    .get(..length)
                    .and_then(|bytes| Message::from_vec(bytes).ok());
                if let Some(message) = message.filter(|message| is_answer_to(message, id, question))
                {
                    return Ok(message);
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(error) => return Err(failure_of(&error)),
        }
    }
}

/// Sends the query to the server over TCP and returns the response.
fn tcp_exchange(
    server: SocketAddr,
    query: &[u8],
    id: u16,
    question: &Question,
    wait: Duration,
    cancel: &Cancel,
) -> Result<Message, Failure> {
    if cancel.is_cancelled() {
        return Err(Failure::Cancelled);
    }
    let length = u16::try_from(query.len()).map_err(|_| Failure::BadName)?;
    let mut stream =
        TcpStream::connect_timeout(&server, wait).map_err(|error| failure_of(&error))?;
    stream
        .set_read_timeout(Some(wait))
        .map_err(|error| failure_of(&error))?;
    stream
        .set_write_timeout(Some(wait))
        .map_err(|error| failure_of(&error))?;
    let mut framed = length.to_be_bytes().to_vec();
    framed.extend_from_slice(query);
    stream
        .write_all(&framed)
        .map_err(|error| failure_of(&error))?;
    let mut prefix = [0_u8; 2];
    stream
        .read_exact(&mut prefix)
        .map_err(|error| failure_of(&error))?;
    let mut body = vec![0_u8; usize::from(u16::from_be_bytes(prefix))];
    stream
        .read_exact(&mut body)
        .map_err(|error| failure_of(&error))?;
    Message::from_vec(&body)
        .ok()
        .filter(|message| is_answer_to(message, id, question))
        .ok_or(Failure::BadResp)
}

/// Whether `message` answers the query with the identifier `id` and the
/// question `question`: an answer to another question, whose identifier a
/// forger or a late reply may repeat, is not accepted.
fn is_answer_to(message: &Message, id: u16, question: &Question) -> bool {
    message.metadata.id == id
        && message.metadata.message_type == MessageType::Response
        && matches!(
            message.queries.as_slice(),
            [asked] if asked.name() == &question.name && asked.query_type() == question.record_type
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use hickory_resolver::proto::rr::RData;
    use hickory_resolver::proto::rr::rdata::A;

    /// A server on the loopback interface that answers every query with one
    /// `A` record (or the code `code` and no record) and stops after `limit`
    /// queries.
    fn serve(limit: usize, code: ResponseCode, with_record: bool) -> SocketAddr {
        let socket = UdpSocket::bind("127.0.0.1:0").expect("bind the fake server");
        let address = socket.local_addr().expect("address of the fake server");
        std::thread::spawn(move || {
            let mut buffer = [0_u8; 512];
            for _ in 0..limit {
                let Ok((length, peer)) = socket.recv_from(&mut buffer) else {
                    return;
                };
                let Ok(mut message) = Message::from_vec(&buffer[..length]) else {
                    continue;
                };
                message.metadata.message_type = MessageType::Response;
                message.metadata.response_code = code;
                if with_record {
                    let name = message.queries[0].name().clone();
                    message.add_answer(Record::from_rdata(
                        name,
                        42,
                        RData::A(A(Ipv4Addr::new(192, 0, 2, 7))),
                    ));
                }
                if let Ok(bytes) = message.to_vec() {
                    socket.send_to(&bytes, peer).ok();
                }
            }
        });
        address
    }

    /// Returns the settings for a test that uses the given server.
    fn settings_for(server: SocketAddr) -> Settings {
        Settings {
            servers: vec![server],
            timeout: Duration::from_millis(300),
            tries: 2,
            max_timeout: None,
            local_v4: None,
            local_v6: None,
        }
    }

    /// Returns a cancellation token that is not cancelled.
    fn cancel_token() -> Cancel {
        Cancel::new(&Arc::new(AtomicU64::new(0)))
    }

    /// Covers the case: resolv conf lists nameservers.
    #[test]
    fn resolv_conf_lists_nameservers() {
        let servers = parse_resolv_conf(
            "# comment\nnameserver 192.0.2.1\nsearch example.org\nnameserver fe80::1%eth0 # tail\nnameserver bad\n",
        );
        assert_eq!(
            servers,
            [
                "192.0.2.1:53".parse().unwrap(),
                "[fe80::1]:53".parse().unwrap()
            ]
        );
    }

    /// Covers the case: reverse names follow the arpa zones.
    #[test]
    fn reverse_names_follow_the_arpa_zones() {
        let v4 = reverse_name("8.8.4.4".parse().unwrap()).unwrap();
        assert_eq!(v4.to_ascii(), "4.4.8.8.in-addr.arpa.");
        let v6 = reverse_name("2001:db8::1".parse().unwrap()).unwrap();
        assert!(v6.to_ascii().starts_with("1.0.0.0.0.0.0.0."));
        assert!(v6.to_ascii().ends_with("8.b.d.0.1.0.0.2.ip6.arpa."));
    }

    /// Covers the case: answer of a server is returned.
    #[test]
    fn answer_of_a_server_is_returned() {
        let server = serve(1, ResponseCode::NoError, true);
        let name = domain_name("example.test").unwrap();
        let message = lookup(&settings_for(server), &name, RecordType::A, &cancel_token()).unwrap();
        let records = answers(&message, &[RecordType::A]).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].ttl, 42);
    }

    /// Covers the case: missing records report nodata and nxdomain reports notfound.
    #[test]
    fn missing_records_report_nodata_and_nxdomain_reports_notfound() {
        let name = domain_name("example.test").unwrap();
        let server = serve(1, ResponseCode::NoError, false);
        let message = lookup(&settings_for(server), &name, RecordType::A, &cancel_token()).unwrap();
        assert_eq!(
            answers(&message, &[RecordType::A]).unwrap_err(),
            Failure::NoData
        );
        let server = serve(1, ResponseCode::NXDomain, false);
        let message = lookup(&settings_for(server), &name, RecordType::A, &cancel_token()).unwrap();
        assert_eq!(
            answers(&message, &[RecordType::A]).unwrap_err(),
            Failure::NotFound
        );
    }

    /// Covers the case: server failure and refusal are reported.
    #[test]
    fn server_failure_and_refusal_are_reported() {
        let name = domain_name("example.test").unwrap();
        let server = serve(2, ResponseCode::ServFail, false);
        let failure =
            lookup(&settings_for(server), &name, RecordType::A, &cancel_token()).unwrap_err();
        assert_eq!(failure, Failure::ServFail);
        let server = serve(2, ResponseCode::Refused, false);
        let failure =
            lookup(&settings_for(server), &name, RecordType::A, &cancel_token()).unwrap_err();
        assert_eq!(failure, Failure::Refused);
    }

    /// Covers the case: closed port reports connrefused and silence reports timeout.
    #[test]
    fn closed_port_reports_connrefused_and_silence_reports_timeout() {
        let name = domain_name("example.test").unwrap();
        let closed = UdpSocket::bind("127.0.0.1:0").unwrap();
        let address = closed.local_addr().unwrap();
        drop(closed);
        let failure = lookup(
            &settings_for(address),
            &name,
            RecordType::A,
            &cancel_token(),
        )
        .unwrap_err();
        assert_eq!(failure, Failure::ConnRefused);
        let silent = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut settings = settings_for(silent.local_addr().unwrap());
        settings.timeout = Duration::from_millis(100);
        settings.tries = 1;
        assert_eq!(
            lookup(&settings, &name, RecordType::A, &cancel_token()).unwrap_err(),
            Failure::Timeout
        );
    }

    /// Covers the case: cancelled query stops.
    #[test]
    fn cancelled_query_stops() {
        let silent = UdpSocket::bind("127.0.0.1:0").unwrap();
        let settings = settings_for(silent.local_addr().unwrap());
        let epoch = Arc::new(AtomicU64::new(0));
        let token = Cancel::new(&epoch);
        epoch.fetch_add(1, Ordering::SeqCst);
        let name = domain_name("example.test").unwrap();
        assert_eq!(
            lookup(&settings, &name, RecordType::A, &token).unwrap_err(),
            Failure::Cancelled
        );
    }

    /// Covers the case: round limits double up to the bound.
    #[test]
    fn round_limits_double_up_to_the_bound() {
        let mut settings = settings_for("127.0.0.1:53".parse().unwrap());
        settings.timeout = Duration::from_millis(100);
        assert_eq!(settings.wait_for(0), Duration::from_millis(100));
        assert_eq!(settings.wait_for(2), Duration::from_millis(400));
        settings.max_timeout = Some(Duration::from_millis(250));
        assert_eq!(settings.wait_for(3), Duration::from_millis(250));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
