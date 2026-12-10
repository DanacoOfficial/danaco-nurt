// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/tls/mod.rs
// Responsibility:   The TLS engine of the Node layer on rustls: secure contexts, certificate verification and the handshake state machine.
// Dependencies:     rustls, rustls-native-certs, x509-parser
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The TLS engine behind `internalBinding('tls_wrap')` and the `SecureContext`
//! of `internalBinding('crypto')`.
//!
//! The engine is independent of the script engine:
//!
//! * [`context`]: the state of a `SecureContext` (protocol range, cipher list,
//!   trusted certificates, certificate chain and private key) and the
//!   construction of the client and server configurations of rustls from it;
//! * [`verify`]: the certificate verifiers. They follow the model of OpenSSL
//!   that Node uses: the verification never aborts the handshake, it records
//!   the outcome (an OpenSSL error code such as `CERT_HAS_EXPIRED`) and the
//!   `tls` module decides from `rejectUnauthorized`. The host name is not
//!   checked here, because `tls.checkServerIdentity` checks it in JavaScript;
//! * [`session`]: one connection as a pure state machine. The caller feeds
//!   received bytes with `Session::feed` and collects the bytes to send and
//!   the decrypted data, so the engine never touches a socket;
//! * [`pem`]: the parsing of PEM certificates and private keys, shared by every
//!   code that loads them;
//! * [`certificate`]: the description of a certificate for
//!   `getPeerCertificate()`;
//! * [`key_log`]: the lines of the NSS key log format for the event `keylog`;
//! * [`secure_context`] and [`engine`]: the classes `SecureContext` and
//!   `TlsEngine` that expose the state of a context and a session to scripts.
//!
//! The cryptography provider is `aws-lc-rs`; the OpenSSL library of the system
//! is not used.

pub(crate) mod certificate;
pub(crate) mod context;
pub(crate) mod engine;
pub(crate) mod key_log;
pub(crate) mod pem;
pub(crate) mod pkcs12;
pub(crate) mod secure_context;
pub(crate) mod session;
#[cfg(test)]
mod tests;
pub(crate) mod verify;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
