// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-remote::tls
// Responsibility:   An HTTP/1.1 connection over TLS that stays open between the requests of an authentication.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! An HTTP/1.1 connection over TLS that stays open between the requests of an
//! authentication.
//!
//! NTLM authenticates a connection, not a request, so the three steps of the
//! exchange must use the same connection. A client library that pools
//! connections does not promise that; this client keeps one connection and
//! sends the requests one after another on it. It posts a body, reads the
//! status line, the headers and a body that has a `Content-Length` or the
//! chunked coding, and reconnects when the server closed the connection
//! between two calls.

use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, RootCertStore, SignatureScheme,
    StreamOwned,
};

use crate::winrm::{Http, Reply};

/// Largest body that the client reads, in bytes.
const MAX_BODY: usize = 64 * 1024 * 1024;
/// Largest block of headers that the client reads, in bytes.
const MAX_HEADERS: usize = 64 * 1024;

type Connection = StreamOwned<ClientConnection, TcpStream>;

/// A verifier that accepts every certificate; the signatures of the
/// handshake are still checked.
#[derive(Debug)]
struct AcceptAny(Arc<CryptoProvider>);

impl ServerCertVerifier for AcceptAny {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            signature,
            &self.0.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            signature,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

fn network(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::Network, message)
}

fn io_error(what: &str, error: &std::io::Error) -> Error {
    if matches!(
        error.kind(),
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
    ) {
        Error::new(
            ErrorCode::Timeout,
            format!("{what}: the host did not answer in time"),
        )
    } else {
        network(format!("{what}: {error}"))
    }
}

/// The client configuration: the roots of the system, or no check of the
/// certificate when `verify` is false.
///
/// # Errors
///
/// `E_NETWORK` when the TLS library has no usable protocol version.
pub fn client_config(verify: bool) -> Result<Arc<ClientConfig>> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let builder = ClientConfig::builder_with_provider(Arc::clone(&provider))
        .with_safe_default_protocol_versions()
        .map_err(|error| network(format!("TLS cannot be set up: {error}")))?;
    let config = if verify {
        let mut roots = RootCertStore::empty();
        for certificate in rustls_native_certs::load_native_certs().certs {
            let _ = roots.add(certificate);
        }
        builder.with_root_certificates(roots).with_no_client_auth()
    } else {
        builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(AcceptAny(provider)))
            .with_no_client_auth()
    };
    Ok(Arc::new(config))
}

/// The authority and the path of a URL with the scheme `https`.
pub(crate) fn split_url(url: &str) -> Result<(String, u16, String, String)> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| network(format!("`{url}` is not an https address")))?;
    let (authority, path) = rest
        .split_once('/')
        .map_or((rest, "/".to_owned()), |(a, p)| (a, format!("/{p}")));
    let (host, port) = if let Some(bracketed) = authority.strip_prefix('[') {
        let (host, tail) = bracketed
            .split_once(']')
            .ok_or_else(|| network("an address of version 6 is not closed"))?;
        (host.to_owned(), tail.strip_prefix(':').map(str::to_owned))
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host.to_owned(), Some(port.to_owned())),
            None => (authority.to_owned(), None),
        }
    };
    let port = match port {
        Some(text) => text
            .parse::<u16>()
            .map_err(|_| network(format!("`{text}` is not a port")))?,
        None => 443,
    };
    Ok((host, port, path, authority.to_owned()))
}

/// The HTTP client of a run.
pub struct TlsHttp {
    config: Arc<ClientConfig>,
    timeout: Duration,
    connection: RefCell<Option<Connection>>,
}

impl TlsHttp {
    /// A client that waits at most `timeout` for each read and write.
    #[must_use]
    pub fn new(config: Arc<ClientConfig>, timeout: Duration) -> Self {
        Self {
            config,
            timeout,
            connection: RefCell::new(None),
        }
    }

    fn connect(&self, host: &str, port: u16) -> Result<Connection> {
        let address = (host, port)
            .to_socket_addrs()
            .map_err(|error| network(format!("the host `{host}` cannot be found: {error}")))?
            .next()
            .ok_or_else(|| network(format!("the host `{host}` has no address")))?;
        let stream = TcpStream::connect_timeout(&address, self.timeout)
            .map_err(|error| io_error(&format!("connection to {host}:{port}"), &error))?;
        stream
            .set_read_timeout(Some(self.timeout))
            .and_then(|()| stream.set_write_timeout(Some(self.timeout)))
            .map_err(|error| io_error("the socket", &error))?;
        let name = ServerName::try_from(host.to_owned())
            .map_err(|_| network(format!("`{host}` is not a valid server name")))?;
        let session = ClientConnection::new(Arc::clone(&self.config), name)
            .map_err(|error| network(format!("TLS cannot be started: {error}")))?;
        Ok(StreamOwned::new(session, stream))
    }

    fn exchange(
        connection: &mut Connection,
        authority: &str,
        path: &str,
        headers: &[(String, String)],
        body: &str,
    ) -> std::io::Result<(Reply, bool)> {
        let mut request = format!(
            "POST {path} HTTP/1.1\r\nHost: {authority}\r\nContent-Length: {}\r\nConnection: keep-alive\r\n",
            body.len()
        );
        for (name, value) in headers {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        request.push_str("\r\n");
        connection.write_all(request.as_bytes())?;
        connection.write_all(body.as_bytes())?;
        connection.flush()?;
        read_reply(connection)
    }
}

impl Http for TlsHttp {
    fn post(&self, url: &str, headers: &[(String, String)], body: &str) -> Result<Reply> {
        let (host, port, path, authority) = split_url(url)?;
        let mut slot = self.connection.borrow_mut();
        let reused = slot.is_some();
        let mut connection = match slot.take() {
            Some(connection) => connection,
            None => self.connect(&host, port)?,
        };
        let mut outcome = Self::exchange(&mut connection, &authority, &path, headers, body);
        if outcome.is_err() && reused {
            connection = self.connect(&host, port)?;
            outcome = Self::exchange(&mut connection, &authority, &path, headers, body);
        }
        let (reply, keep) = outcome.map_err(|error| io_error(&format!("{host}:{port}"), &error))?;
        if keep {
            *slot = Some(connection);
        }
        Ok(reply)
    }
}

fn invalid(message: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, message.to_owned())
}

/// Reads a line up to `\r\n`, without the line end.
fn read_line(reader: &mut impl Read, limit: &mut usize) -> std::io::Result<String> {
    let mut line = Vec::new();
    let mut byte = [0_u8; 1];
    loop {
        if reader.read(&mut byte)? == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        *limit = limit
            .checked_sub(1)
            .ok_or_else(|| invalid("the headers are too long"))?;
        if byte[0] == b'\n' {
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            return String::from_utf8(line).map_err(|_| invalid("a header is not text"));
        }
        line.push(byte[0]);
    }
}

/// Reads one response; the flag tells whether the connection stays usable.
pub(crate) fn read_reply(reader: &mut impl Read) -> std::io::Result<(Reply, bool)> {
    let mut budget = MAX_HEADERS;
    let status_line = read_line(reader, &mut budget)?;
    let mut parts = status_line.split_whitespace();
    let version = parts.next().unwrap_or_default();
    let status = parts
        .next()
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| invalid("the status line is not valid"))?;
    let mut headers = Vec::new();
    loop {
        let line = read_line(reader, &mut budget)?;
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
        }
    }
    let header = |name: &str| {
        headers
            .iter()
            .find(|(held, _)| held == name)
            .map(|(_, value)| value.as_str())
    };
    let mut keep = version != "HTTP/1.0"
        && !header("connection").is_some_and(|value| value.eq_ignore_ascii_case("close"));
    let mut body = Vec::new();
    let bodiless = status == 204 || status == 304 || (100..200).contains(&status);
    if bodiless {
        keep = keep && header("content-length").is_none_or(|value| value == "0");
    } else if header("transfer-encoding").is_some_and(|value| value.eq_ignore_ascii_case("chunked"))
    {
        loop {
            let size_line = fresh_line(reader)?;
            let size_text = size_line.split(';').next().unwrap_or_default().trim();
            let size = usize::from_str_radix(size_text, 16)
                .map_err(|_| invalid("a chunk size is not valid"))?;
            if size == 0 {
                loop {
                    if fresh_line(reader)?.is_empty() {
                        break;
                    }
                }
                break;
            }
            if body.len() + size > MAX_BODY {
                return Err(invalid("the body is too long"));
            }
            let start = body.len();
            body.resize(start + size, 0);
            let Some(window) = body.get_mut(start..) else {
                return Err(invalid("the body is too long"));
            };
            reader.read_exact(window)?;
            let mut end = [0_u8; 2];
            reader.read_exact(&mut end)?;
        }
    } else if let Some(length) =
        header("content-length").and_then(|value| value.parse::<usize>().ok())
    {
        if length > MAX_BODY {
            return Err(invalid("the body is too long"));
        }
        body.resize(length, 0);
        reader.read_exact(&mut body)?;
    } else {
        reader.take(MAX_BODY as u64).read_to_end(&mut body)?;
        keep = false;
    }
    Ok((
        Reply {
            status,
            headers,
            body: String::from_utf8_lossy(&body).into_owned(),
        },
        keep,
    ))
}

/// Reads one line with a full budget of its own.
fn fresh_line(reader: &mut impl Read) -> std::io::Result<String> {
    let mut budget = MAX_HEADERS;
    read_line(reader, &mut budget)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn splits_an_address_into_host_port_and_path() {
        assert_eq!(
            split_url("https://host:5986/wsman").unwrap(),
            (
                "host".to_owned(),
                5986,
                "/wsman".to_owned(),
                "host:5986".to_owned()
            )
        );
        assert_eq!(
            split_url("https://[fe80::1]:5986/wsman").unwrap(),
            (
                "fe80::1".to_owned(),
                5986,
                "/wsman".to_owned(),
                "[fe80::1]:5986".to_owned()
            )
        );
        assert_eq!(split_url("https://h").unwrap().1, 443);
        assert!(split_url("http://h/x").is_err());
        assert!(split_url("https://h:x/").is_err());
    }

    #[test]
    fn reads_a_body_with_a_length() {
        let text =
            "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: 5\r\n\r\nhelloEXTRA";
        let (reply, keep) = read_reply(&mut Cursor::new(text.as_bytes())).unwrap();
        assert_eq!(reply.status, 200);
        assert_eq!(reply.body, "hello");
        assert!(keep);
        assert!(reply.headers.iter().any(|(name, _)| name == "content-type"));
    }

    #[test]
    fn reads_a_chunked_body() {
        let text = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;x=1\r\nde\r\n0\r\n\r\n";
        let (reply, keep) = read_reply(&mut Cursor::new(text.as_bytes())).unwrap();
        assert_eq!(reply.body, "abcde");
        assert!(keep);
    }

    #[test]
    fn a_challenge_without_a_body_keeps_its_headers() {
        let text = "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Negotiate TlRMTVNTUAA=\r\nContent-Length: 0\r\n\r\n";
        let (reply, _) = read_reply(&mut Cursor::new(text.as_bytes())).unwrap();
        assert_eq!(reply.status, 401);
        assert_eq!(reply.headers[0].0, "www-authenticate");
        assert!(reply.body.is_empty());
    }

    #[test]
    fn a_closed_connection_and_a_body_without_a_length_end_the_reuse() {
        let closed = "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 1\r\n\r\nx";
        assert!(!read_reply(&mut Cursor::new(closed.as_bytes())).unwrap().1);
        let open_ended = "HTTP/1.1 200 OK\r\n\r\nuntil the end";
        let (reply, keep) = read_reply(&mut Cursor::new(open_ended.as_bytes())).unwrap();
        assert_eq!(reply.body, "until the end");
        assert!(!keep);
    }

    #[test]
    fn refuses_a_status_line_that_is_not_valid() {
        assert!(read_reply(&mut Cursor::new(b"garbage\r\n\r\n".as_slice())).is_err());
        assert!(
            read_reply(&mut Cursor::new(
                b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nab".as_slice()
            ))
            .is_err()
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
