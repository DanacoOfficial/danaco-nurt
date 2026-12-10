// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-net::serve::tls
// Responsibility:   TLS of the server from the PEM files of a certificate chain and a private key, and the connection type that is plain or TLS.
// Dependencies:     nurt_contracts, rustls
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! TLS of the server from the PEM files of a certificate chain and a private
//! key, and the connection type that is plain or TLS.
//!
//! The configuration offers TLS 1.2 and 1.3 with the default cipher suites of
//! the `aws-lc-rs` provider, asks for no certificate of the client and offers
//! the protocol `http/1.1`.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};

/// Builds the error for the invalid TLS file.
fn invalid(what: &str, path: &Path, reason: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorCode::Format,
        format!(
            "the {what} file `{}` cannot be used: {reason}",
            path.display()
        ),
    )
}

/// Reads the certificate chain and the private key and builds the
/// configuration of the server.
///
/// # Errors
///
/// Fails with `E_FORMAT` when a file cannot be read or holds no PEM item of
/// its kind, and when the key does not match the certificate.
pub(crate) fn server_config(cert: &Path, key: &Path) -> Result<Arc<ServerConfig>> {
    let chain: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(cert)
        .map_err(|error| invalid("certificate", cert, error))?
        .collect::<std::result::Result<_, _>>()
        .map_err(|error| invalid("certificate", cert, error))?;
    if chain.is_empty() {
        return Err(invalid("certificate", cert, "it holds no PEM certificate"));
    }
    let private_key =
        PrivateKeyDer::from_pem_file(key).map_err(|error| invalid("key", key, error))?;
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| invalid("certificate", cert, error))?
        .with_no_client_auth()
        .with_single_cert(chain, private_key)
        .map_err(|error| {
            invalid(
                "key",
                key,
                format!("it does not match the certificate: {error}"),
            )
        })?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(config))
}

/// A connection of the server: plain or TLS.
pub(crate) enum Conn {
    /// A TCP connection.
    Plain(TcpStream),
    /// A TLS session over a TCP connection.
    Tls(Box<StreamOwned<ServerConnection, TcpStream>>),
}

impl Conn {
    /// A connection over `stream`; with a configuration the TLS handshake
    /// runs on the first read.
    pub(crate) fn new(stream: TcpStream, tls: Option<&Arc<ServerConfig>>) -> Result<Self> {
        match tls {
            None => Ok(Self::Plain(stream)),
            Some(config) => {
                let session = ServerConnection::new(Arc::clone(config)).map_err(|error| {
                    Error::new(
                        ErrorCode::Network,
                        format!("cannot start a TLS session: {error}"),
                    )
                })?;
                Ok(Self::Tls(Box::new(StreamOwned::new(session, stream))))
            }
        }
    }

    /// Returns the underlying socket of the stream.
    fn socket(&self) -> &TcpStream {
        match self {
            Self::Plain(stream) => stream,
            Self::Tls(stream) => &stream.sock,
        }
    }

    /// Sets the time that a read waits.
    pub(crate) fn set_read_timeout(&self, timeout: Option<Duration>) -> std::io::Result<()> {
        self.socket().set_read_timeout(timeout)
    }

    /// Sets the time that a write waits.
    pub(crate) fn set_write_timeout(&self, timeout: Option<Duration>) -> std::io::Result<()> {
        self.socket().set_write_timeout(timeout)
    }

    /// Ends the connection: a TLS session says goodbye first.
    pub(crate) fn finish(&mut self) {
        if let Self::Tls(stream) = self {
            stream.conn.send_close_notify();
            stream.flush().ok();
        }
    }
}

impl Read for Conn {
    /// Reads from the plain or the encrypted stream.
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.read(buf),
            Self::Tls(stream) => stream.read(buf),
        }
    }
}

impl Write for Conn {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: missing and empty files are refused with the path.
    #[test]
    fn missing_and_empty_files_are_refused_with_the_path() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.pem");
        let error = server_config(&missing, &missing).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Format);
        assert!(error.message.contains("missing.pem"));
        let empty = dir.path().join("empty.pem");
        std::fs::write(&empty, "not a certificate\n").unwrap();
        let error = server_config(&empty, &empty).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Format);
    }

    /// Covers the case: a plain connection has no session.
    #[test]
    fn a_plain_connection_has_no_session() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let conn = Conn::new(stream, None).unwrap();
        assert!(matches!(conn, Conn::Plain(_)));
        assert!(
            conn.set_read_timeout(Some(Duration::from_millis(5)))
                .is_ok()
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
