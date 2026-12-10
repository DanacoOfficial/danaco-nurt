// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/tls/session.rs
// Responsibility:   One TLS connection as a state machine over byte buffers: handshake, application data and close.
// Dependencies:     rustls, crate::tls::context, crate::tls::verify
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! One TLS connection.
//!
//! A [`Session`] never touches a socket. The owner passes the bytes received
//! from the peer to [`Session::feed`], writes the bytes of
//! [`Session::take_output`] to the peer, reads the decrypted data with
//! [`Session::take_plain`] and passes the data to send with
//! [`Session::write_plain`]. `feed` returns a set of flags that tells the owner
//! what happened: the handshake is complete, the peer closed the connection, a
//! server received a ClientHello and waits for [`Session::client_hello_done`]
//! (the point at which `SNICallback` selects the context), or the connection
//! failed.
//!
//! A server reads the ClientHello first with the `Acceptor` of rustls, so the
//! context (certificate, protocols) can depend on the server name that the
//! client sent.

use std::cell::RefCell;
use std::io::{Cursor, Read, Write};
use std::net::{IpAddr, Ipv4Addr};
use std::rc::Rc;
use std::sync::Arc;

use rustls::pki_types::{CertificateDer, ServerName};
use rustls::server::{Accepted, Acceptor};
use rustls::{
    AlertDescription, ClientConnection, Connection, Error, PeerIncompatible, ProtocolVersion,
};

use crate::tls::context::{ContextData, suite_names};
use crate::tls::key_log::LineLog;
use crate::tls::verify::{SharedOutcome, VerifyFailure};

/// The handshake completed.
pub(crate) const HANDSHAKE_DONE: u32 = 1;
/// The peer closed the connection with a `close_notify` alert.
pub(crate) const PEER_CLOSED: u32 = 2;
/// A server read a ClientHello and waits for `client_hello_done`.
pub(crate) const CLIENT_HELLO: u32 = 4;
/// The connection failed; see [`Session::failure`].
pub(crate) const FAILED: u32 = 8;

/// A shared secure context.
pub(crate) type SharedContext = Rc<RefCell<ContextData>>;

/// A failure of the connection, with the properties of the error of Node.
#[derive(Debug, Clone)]
pub(crate) struct Failure {
    /// The `code` property, for example `ERR_SSL_WRONG_VERSION_NUMBER`.
    pub(crate) code: String,
    /// The `reason` property, for example `wrong version number`.
    pub(crate) reason: String,
    /// The message, `error:<number>:SSL routines::<reason>`.
    pub(crate) message: String,
}

enum Stage {
    /// A client that was not started.
    Idle,
    /// A server that waits for a ClientHello.
    Hello(Box<Acceptor>),
    /// A server that read a ClientHello and waits for the context.
    Pending(Box<Accepted>),
    /// The handshake runs or the connection is established.
    Active(Box<Connection>),
    /// The connection failed or was closed.
    Closed,
}

/// One TLS connection.
pub(crate) struct Session {
    server: bool,
    stage: Stage,
    context: SharedContext,
    sni_context: Option<SharedContext>,
    outcome: SharedOutcome,
    alpn: Vec<Vec<u8>>,
    servername: Option<String>,
    request_cert: bool,
    cert_callback: bool,
    alpn_callback: bool,
    client_alpn: Option<Vec<Vec<u8>>>,
    out: Vec<u8>,
    plain: Vec<u8>,
    pending_plain: Vec<u8>,
    leftover: Vec<u8>,
    reported_handshake: bool,
    reported_close: bool,
    failure: Option<Failure>,
    key_log: Option<Arc<LineLog>>,
}

/// Converts the text to the snake case.
fn snake(text: &str) -> String {
    let mut out = String::new();
    let mut previous_lower = false;
    for character in text.chars() {
        if character.is_ascii_uppercase() && previous_lower {
            out.push('_');
        }
        out.push(character.to_ascii_uppercase());
        previous_lower = character.is_ascii_lowercase();
    }
    out
}

/// The error of Node for a failure of rustls.
fn describe_error(error: &Error) -> Failure {
    let make = |code: &str, number: &str, reason: &str| Failure {
        code: code.to_owned(),
        reason: reason.to_owned(),
        message: format!("error:{number}:SSL routines::{reason}"),
    };
    match error {
        Error::AlertReceived(alert) => {
            let name = format!("{alert:?}");
            let legacy = matches!(
                alert,
                AlertDescription::CloseNotify
                    | AlertDescription::UnexpectedMessage
                    | AlertDescription::BadRecordMac
                    | AlertDescription::DecompressionFailure
                    | AlertDescription::HandshakeFailure
                    | AlertDescription::NoCertificate
                    | AlertDescription::BadCertificate
                    | AlertDescription::UnsupportedCertificate
                    | AlertDescription::CertificateRevoked
                    | AlertDescription::CertificateExpired
                    | AlertDescription::CertificateUnknown
                    | AlertDescription::IllegalParameter
            );
            let family = if legacy { "SSLV3_ALERT" } else { "TLSV1_ALERT" };
            let upper = snake(&name);
            let reason = format!(
                "{} alert {}",
                if legacy { "sslv3" } else { "tlsv1" },
                upper.to_ascii_lowercase().replace('_', " ")
            );
            make(&format!("ERR_SSL_{family}_{upper}"), "0A000418", &reason)
        }
        Error::InvalidMessage(_) => make(
            "ERR_SSL_WRONG_VERSION_NUMBER",
            "0A00010B",
            "wrong version number",
        ),
        Error::PeerIncompatible(PeerIncompatible::NoCipherSuitesInCommon) => {
            make("ERR_SSL_NO_SHARED_CIPHER", "0A0000C1", "no shared cipher")
        }
        Error::PeerIncompatible(_) => make(
            "ERR_SSL_UNSUPPORTED_PROTOCOL",
            "0A000102",
            "unsupported protocol",
        ),
        Error::NoApplicationProtocol => make(
            "ERR_SSL_TLSV1_ALERT_NO_APPLICATION_PROTOCOL",
            "0A000460",
            "tlsv1 alert no application protocol",
        ),
        Error::NoCertificatesPresented => make(
            "ERR_SSL_PEER_DID_NOT_RETURN_A_CERTIFICATE",
            "0A0000C7",
            "peer did not return a certificate",
        ),
        other => make(
            "ERR_SSL_HANDSHAKE_FAILURE",
            "0A000410",
            &format!("sslv3 alert handshake failure ({other})"),
        ),
    }
}

/// Moves the pending output of the connection to the output buffer.
fn drain_output(connection: &mut Connection, out: &mut Vec<u8>) {
    while connection.wants_write() {
        if connection.write_tls(out).is_err() {
            break;
        }
    }
}

impl Session {
    /// A session over `context`; a server waits for a ClientHello, a client
    /// waits for `start`.
    pub(crate) fn new(context: SharedContext, server: bool) -> Session {
        let stage = if server {
            Stage::Hello(Box::default())
        } else {
            Stage::Idle
        };
        Session {
            server,
            stage,
            context,
            sni_context: None,
            outcome: ContextData::new_outcome(),
            alpn: Vec::new(),
            servername: None,
            request_cert: false,
            cert_callback: false,
            alpn_callback: false,
            client_alpn: None,
            out: Vec::new(),
            plain: Vec::new(),
            pending_plain: Vec::new(),
            leftover: Vec::new(),
            reported_handshake: false,
            reported_close: false,
            failure: None,
            key_log: None,
        }
    }

    /// Sets the protocols to offer (client) or to accept (server).
    pub(crate) fn set_alpn(&mut self, protocols: Vec<Vec<u8>>) {
        self.alpn = protocols;
    }

    /// Sets the server name that a client sends.
    pub(crate) fn set_servername(&mut self, name: &str) {
        self.servername = Some(name.to_owned());
    }

    /// Requests a client certificate (server).
    pub(crate) fn set_request_cert(&mut self, request: bool) {
        self.request_cert = request;
    }

    /// Makes a server stop after the ClientHello that carries a server name.
    pub(crate) fn set_cert_callback(&mut self, enabled: bool) {
        self.cert_callback = enabled;
    }

    /// Makes a server stop after a ClientHello that offers protocols, so that
    /// the script selects the protocol (`ALPNCallback`).
    pub(crate) fn set_alpn_callback(&mut self, enabled: bool) {
        self.alpn_callback = enabled;
    }

    /// The protocols that the ClientHello offered, in the wire form of the
    /// extension (a length byte and the name of each protocol), or `None` when
    /// the client offered none.
    pub(crate) fn client_alpn_wire(&self) -> Option<Vec<u8>> {
        let protocols = self.client_alpn.as_ref()?;
        let mut wire = Vec::new();
        for protocol in protocols {
            wire.push(u8::try_from(protocol.len()).unwrap_or(u8::MAX));
            wire.extend_from_slice(protocol);
        }
        Some(wire)
    }

    /// Accepts the protocol that starts at `offset` of the wire form of the
    /// offered protocols, or, for `None` and for an offset that starts no
    /// protocol, rejects all of them: the handshake then fails with the alert
    /// `no_application_protocol`, as in Node.js.
    pub(crate) fn select_alpn(&mut self, offset: Option<usize>) {
        let offered = self.client_alpn.clone().unwrap_or_default();
        let mut start = 0;
        let mut chosen = None;
        for protocol in &offered {
            if Some(start) == offset {
                chosen = Some(protocol.clone());
                break;
            }
            start += 1 + protocol.len();
        }
        self.alpn = vec![chosen.unwrap_or_else(|| {
            let mut none = vec![0_u8];
            while offered.contains(&none) {
                none.push(0);
            }
            none
        })];
    }

    /// Keeps the key log of the handshake that starts after the call.
    pub(crate) fn enable_key_log(&mut self) {
        self.key_log.get_or_insert_with(Arc::default);
    }

    /// Takes the lines of the key log written since the last call.
    pub(crate) fn take_key_log(&self) -> Vec<Vec<u8>> {
        self.key_log
            .as_ref()
            .map(|log| log.take())
            .unwrap_or_default()
    }

    /// Replaces the context after the ClientHello (`SNICallback`).
    pub(crate) fn set_sni_context(&mut self, context: SharedContext) {
        self.sni_context = Some(context);
    }

    /// The server name: the one a client sent to us or the one we send.
    pub(crate) fn servername(&self) -> Option<&str> {
        self.servername.as_deref()
    }

    /// The failure that ended the connection.
    pub(crate) fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
    }

    /// Records the failure, moves the session to the failed stage and returns the status.
    fn fail(&mut self, failure: Failure) -> u32 {
        self.failure = Some(failure);
        self.stage = Stage::Closed;
        FAILED
    }

    /// Starts a client: builds the connection and queues the ClientHello.
    pub(crate) fn start(&mut self) -> u32 {
        if !matches!(self.stage, Stage::Idle) || self.server {
            return 0;
        }
        let config = self
            .context
            .borrow()
            .client_config(&self.alpn, self.outcome.clone());
        let mut config = match config {
            Ok(config) => config,
            Err(error) => {
                return self.fail(Failure {
                    code: error.code.to_owned(),
                    reason: error.message.clone(),
                    message: error.message,
                });
            }
        };
        if let Some(log) = &self.key_log {
            Arc::make_mut(&mut config).key_log = log.clone();
        }
        let name = self
            .servername
            .as_deref()
            .and_then(|text| ServerName::try_from(text.to_owned()).ok())
            .unwrap_or(ServerName::IpAddress(
                IpAddr::V4(Ipv4Addr::UNSPECIFIED).into(),
            ));
        match ClientConnection::new(config, name) {
            Ok(connection) => {
                let mut connection = Connection::Client(connection);
                drain_output(&mut connection, &mut self.out);
                self.stage = Stage::Active(Box::new(connection));
                0
            }
            Err(error) => self.fail(describe_error(&error)),
        }
    }

    /// Passes bytes received from the peer. Returns the flags of the events.
    pub(crate) fn feed(&mut self, data: &[u8]) -> u32 {
        match std::mem::replace(&mut self.stage, Stage::Closed) {
            Stage::Hello(acceptor) => self.feed_hello(acceptor, data),
            Stage::Pending(accepted) => {
                self.stage = Stage::Pending(accepted);
                self.leftover.extend_from_slice(data);
                0
            }
            Stage::Idle => {
                self.stage = Stage::Idle;
                self.leftover.extend_from_slice(data);
                0
            }
            Stage::Active(connection) => {
                self.stage = Stage::Active(connection);
                self.feed_active(data)
            }
            Stage::Closed => 0,
        }
    }

    /// Feeds the data to the acceptor until the client hello is complete.
    fn feed_hello(&mut self, mut acceptor: Box<Acceptor>, data: &[u8]) -> u32 {
        let mut cursor = Cursor::new(data);
        loop {
            match acceptor.read_tls(&mut cursor) {
                Ok(0) => break,
                Ok(_) => {}
                Err(error) => return self.fail(describe_error(&Error::General(error.to_string()))),
            }
            match acceptor.accept() {
                Ok(None) => {}
                Ok(Some(accepted)) => {
                    let consumed = usize::try_from(cursor.position()).unwrap_or(data.len());
                    self.leftover
                        .extend_from_slice(data.get(consumed..).unwrap_or_default());
                    return self.on_hello(accepted);
                }
                Err((error, mut alert)) => {
                    while alert.write(&mut self.out).is_ok_and(|written| written > 0) {}
                    return self.fail(describe_error(&error));
                }
            }
        }
        self.stage = Stage::Hello(acceptor);
        0
    }

    /// Reads the server name and the offered protocols of a ClientHello and
    /// stops for the script when a callback waits for them, otherwise
    /// continues the handshake; returns the flags of the events.
    fn on_hello(&mut self, accepted: Accepted) -> u32 {
        let name = accepted.client_hello().server_name().map(str::to_owned);
        if let Some(name) = name {
            self.servername = Some(name);
        }
        self.client_alpn = accepted
            .client_hello()
            .alpn()
            .map(|protocols| protocols.map(<[u8]>::to_vec).collect());
        let waits_for_alpn = self.alpn_callback && self.client_alpn.is_some();
        if (self.cert_callback && self.servername.is_some()) || waits_for_alpn {
            self.stage = Stage::Pending(Box::new(accepted));
            return CLIENT_HELLO;
        }
        self.proceed(accepted)
    }

    /// Continues a server after the ClientHello callback.
    pub(crate) fn client_hello_done(&mut self) -> u32 {
        match std::mem::replace(&mut self.stage, Stage::Closed) {
            Stage::Pending(accepted) => self.proceed(*accepted),
            other => {
                self.stage = other;
                0
            }
        }
    }

    /// Builds the server connection for the ClientHello `accepted` with the
    /// context that `SNICallback` selected, or the context of the session,
    /// and feeds it the bytes received after the ClientHello; returns the
    /// flags of `feed`, or `FAILED` when the configuration or the connection
    /// cannot be built.
    fn proceed(&mut self, accepted: Accepted) -> u32 {
        let context = self
            .sni_context
            .clone()
            .unwrap_or_else(|| self.context.clone());
        let config =
            context
                .borrow()
                .server_config(&self.alpn, self.request_cert, self.outcome.clone());
        let mut config = match config {
            Ok(config) => config,
            Err(error) => {
                return self.fail(Failure {
                    code: error.code.to_owned(),
                    reason: error.message.clone(),
                    message: error.message,
                });
            }
        };
        if let Some(log) = &self.key_log {
            Arc::make_mut(&mut config).key_log = log.clone();
        }
        match accepted.into_connection(config) {
            Ok(connection) => {
                let mut connection = Connection::Server(connection);
                drain_output(&mut connection, &mut self.out);
                self.stage = Stage::Active(Box::new(connection));
                let leftover = std::mem::take(&mut self.leftover);
                if leftover.is_empty() {
                    0
                } else {
                    self.feed_active(&leftover)
                }
            }
            Err((error, mut alert)) => {
                while alert.write(&mut self.out).is_ok_and(|written| written > 0) {}
                self.fail(describe_error(&error))
            }
        }
    }

    /// Feeds the data to the active connection and returns the status.
    fn feed_active(&mut self, data: &[u8]) -> u32 {
        let Stage::Active(connection) = &mut self.stage else {
            return 0;
        };
        let mut flags = 0;
        let mut failure = None;
        let mut cursor = Cursor::new(data);
        let total = u64::try_from(data.len()).unwrap_or(u64::MAX);
        while cursor.position() < total {
            match connection.read_tls(&mut cursor) {
                Ok(0) => break,
                Ok(_) => {}
                Err(error) => {
                    failure = Some(describe_error(&Error::General(error.to_string())));
                    break;
                }
            }
            if let Err(error) = connection.process_new_packets() {
                drain_output(connection, &mut self.out);
                failure = Some(describe_error(&error));
                break;
            }
            let mut buffer = [0_u8; 16 * 1024];
            loop {
                match connection.reader().read(&mut buffer) {
                    Ok(0) => {
                        if !self.reported_close {
                            self.reported_close = true;
                            flags |= PEER_CLOSED;
                        }
                        break;
                    }
                    Ok(count) => self
                        .plain
                        .extend_from_slice(buffer.get(..count).unwrap_or_default()),
                    Err(_) => break,
                }
            }
        }
        if let Some(failure) = failure {
            return self.fail(failure) | flags;
        }
        if !connection.is_handshaking() && !self.reported_handshake {
            self.reported_handshake = true;
            flags |= HANDSHAKE_DONE;
        }
        drain_output(connection, &mut self.out);
        self.pump_plain();
        flags
    }

    /// Queues application data for the peer.
    pub(crate) fn write_plain(&mut self, data: &[u8]) {
        self.pending_plain.extend_from_slice(data);
        self.pump_plain();
    }

    /// Moves the decrypted data of the connection to the plain output.
    fn pump_plain(&mut self) {
        let Stage::Active(connection) = &mut self.stage else {
            return;
        };
        while !self.pending_plain.is_empty() {
            match connection.writer().write(&self.pending_plain) {
                Ok(0) | Err(_) => break,
                Ok(written) => {
                    self.pending_plain.drain(..written);
                }
            }
            drain_output(connection, &mut self.out);
        }
        drain_output(connection, &mut self.out);
    }

    /// Queues a `close_notify` alert.
    pub(crate) fn shutdown(&mut self) {
        self.pump_plain();
        if let Stage::Active(connection) = &mut self.stage {
            connection.send_close_notify();
            drain_output(connection, &mut self.out);
        }
    }

    /// The bytes to send to the peer.
    pub(crate) fn take_output(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.out)
    }

    /// The decrypted data received so far.
    pub(crate) fn take_plain(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.plain)
    }

    /// Ends the session.
    pub(crate) fn close(&mut self) {
        self.stage = Stage::Closed;
    }

    /// Returns the active connection when the session has one.
    fn connection(&self) -> Option<&Connection> {
        match &self.stage {
            Stage::Active(connection) => Some(connection),
            _ => None,
        }
    }

    /// The failure of the verification of the peer chain.
    pub(crate) fn verify_failure(&self) -> Option<VerifyFailure> {
        self.outcome
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .failure
            .clone()
    }

    /// The certificates of the peer, leaf first.
    pub(crate) fn peer_certificates(&self) -> Vec<CertificateDer<'static>> {
        let chain = match self.connection() {
            Some(Connection::Client(client)) => client.peer_certificates(),
            Some(Connection::Server(server)) => server.peer_certificates(),
            None => None,
        };
        chain
            .map(|chain| chain.iter().map(|item| item.clone().into_owned()).collect())
            .unwrap_or_default()
    }

    /// The negotiated protocol, `TLSv1.3` or `TLSv1.2`.
    pub(crate) fn protocol(&self) -> Option<&'static str> {
        match self.connection()?.protocol_version()? {
            ProtocolVersion::TLSv1_3 => Some("TLSv1.3"),
            ProtocolVersion::TLSv1_2 => Some("TLSv1.2"),
            _ => None,
        }
    }

    /// The negotiated suite: the OpenSSL name and the IANA name.
    pub(crate) fn cipher(&self) -> Option<(&'static str, &'static str)> {
        let suite = self.connection()?.negotiated_cipher_suite()?;
        suite_names(suite.suite())
    }

    /// The key exchange of the handshake, as Node.js describes the ephemeral
    /// key: the kind (`ECDH` or `DH`), the name of the curve (none for `DH`)
    /// and the size of the key in bits. `None` before the handshake and for a
    /// group that Node.js does not describe, such as a hybrid group.
    pub(crate) fn key_exchange(&self) -> Option<(&'static str, Option<&'static str>, u32)> {
        use rustls::NamedGroup as Group;
        let group = match self.connection()? {
            Connection::Client(client) => client.negotiated_key_exchange_group(),
            Connection::Server(server) => server.negotiated_key_exchange_group(),
        }?;
        Some(match group.name() {
            Group::X25519 => ("ECDH", Some("X25519"), 253),
            Group::secp256r1 => ("ECDH", Some("prime256v1"), 256),
            Group::secp384r1 => ("ECDH", Some("secp384r1"), 384),
            Group::secp521r1 => ("ECDH", Some("secp521r1"), 521),
            Group::X448 => ("ECDH", Some("X448"), 448),
            Group::FFDHE2048 => ("DH", None, 2048),
            Group::FFDHE3072 => ("DH", None, 3072),
            Group::FFDHE4096 => ("DH", None, 4096),
            Group::FFDHE6144 => ("DH", None, 6144),
            Group::FFDHE8192 => ("DH", None, 8192),
            _ => return None,
        })
    }

    /// The negotiated application protocol.
    pub(crate) fn alpn_protocol(&self) -> Option<Vec<u8>> {
        self.connection()?.alpn_protocol().map(<[u8]>::to_vec)
    }

    /// Derives `length` bytes of keying material from the established
    /// session for `label` and the optional `context` (RFC 5705 and RFC 8446,
    /// section 7.5); `None` while the handshake is not complete or when the
    /// session refuses the derivation.
    pub(crate) fn export_keying_material(
        &self,
        length: usize,
        label: &[u8],
        context: Option<&[u8]>,
    ) -> Option<Vec<u8>> {
        let output = vec![0u8; length];
        match self.connection()? {
            Connection::Client(client) => client.export_keying_material(output, label, context),
            Connection::Server(server) => server.export_keying_material(output, label, context),
        }
        .ok()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
