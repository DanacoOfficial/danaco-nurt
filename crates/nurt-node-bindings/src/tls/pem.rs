// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/tls/pem.rs
// Responsibility:   Parsing of PEM certificates and private keys for the TLS engine.
// Dependencies:     rustls
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! PEM parsing shared by the code that loads certificates and keys.
//!
//! The functions return an [`OsslError`] that carries the code and the message
//! that Node reports for the same failure, so that a caller throws it without
//! translation.

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};

/// A failure with the code and the message that Node reports.
#[derive(Debug, Clone)]
pub(crate) struct OsslError {
    /// The `code` property of the thrown error.
    pub(crate) code: &'static str,
    /// The message of the thrown error.
    pub(crate) message: String,
}

impl OsslError {
    /// Creates the error with the given code and message.
    pub(crate) fn new(code: &'static str, message: &str) -> OsslError {
        OsslError {
            code,
            message: message.to_owned(),
        }
    }
}

/// The certificates of a PEM text, in order. A text without a certificate is
/// an error.
pub(crate) fn certificates(text: &[u8]) -> Result<Vec<CertificateDer<'static>>, OsslError> {
    let mut found = Vec::new();
    for item in CertificateDer::pem_slice_iter(text) {
        match item {
            Ok(certificate) => found.push(certificate),
            Err(_) => {
                return Err(OsslError::new(
                    "ERR_OSSL_PEM_BAD_BASE64_DECODE",
                    "error:0480006C:PEM routines::bad base64 decode",
                ));
            }
        }
    }
    if found.is_empty() {
        return Err(OsslError::new(
            "ERR_OSSL_PEM_NO_START_LINE",
            "error:04800066:PEM routines::no start line",
        ));
    }
    Ok(found)
}

/// The first private key of a PEM text (PKCS#8, PKCS#1 or SEC1).
///
/// An encrypted key is rejected: the passphrase is not applied.
pub(crate) fn private_key(
    text: &[u8],
    passphrase: Option<&str>,
) -> Result<PrivateKeyDer<'static>, OsslError> {
    let encrypted = text
        .windows(10)
        .any(|window| window == b"ENCRYPTED " || window == b"Proc-Type:");
    if encrypted {
        return Err(if passphrase.is_some() {
            OsslError::new(
                "ERR_OSSL_UNSUPPORTED",
                "error:1E08010C:DECODER routines::unsupported",
            )
        } else {
            OsslError::new(
                "ERR_MISSING_PASSPHRASE",
                "Passphrase required for encrypted key",
            )
        });
    }
    PrivateKeyDer::from_pem_slice(text).map_err(|_| {
        OsslError::new(
            "ERR_OSSL_UNSUPPORTED",
            "error:1E08010C:DECODER routines::unsupported",
        )
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
