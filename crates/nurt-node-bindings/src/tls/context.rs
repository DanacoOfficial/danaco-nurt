// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/tls/context.rs
// Responsibility:   The state of a SecureContext and the construction of the rustls client and server configurations from it.
// Dependencies:     rustls, rustls-native-certs, crate::tls::pem, crate::tls::verify
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The state of a `SecureContext`.
//!
//! The context collects what `tls.createSecureContext()` sets: the protocol
//! range, the cipher list, the trusted certificates, the certificate chain and
//! the private key. A connection takes a snapshot of it when it starts, by
//! building a rustls configuration with [`ContextData::client_config`] or
//! [`ContextData::server_config`].

use std::sync::{Arc, Mutex, OnceLock};

use rustls::client::ClientConfig;
use rustls::crypto::{CryptoProvider, aws_lc_rs};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::{ClientHello, ResolvesServerCert, ServerConfig};
use rustls::sign::CertifiedKey;
use rustls::version::{TLS12, TLS13};
use rustls::{CipherSuite, RootCertStore, SupportedCipherSuite, SupportedProtocolVersion};

use crate::tls::pem::{self, OsslError};
use crate::tls::verify::{NodeClientVerifier, NodeServerVerifier, Outcome, SharedOutcome};

/// The protocol numbers of OpenSSL that `tls` passes in `minVersion` and
/// `maxVersion`; TLS 1.0 and 1.1 are not supported by rustls and count as
/// TLS 1.2.
const TLS1_2_VERSION: u32 = 0x0303;
const TLS1_3_VERSION: u32 = 0x0304;
/// `SSL_OP_CIPHER_SERVER_PREFERENCE`.
const OPTION_SERVER_PREFERENCE: u32 = 0x0040_0000;

/// A cipher suite with the two names that Node reports.
struct SuiteEntry {
    /// The name of OpenSSL, for example `ECDHE-RSA-AES128-GCM-SHA256`.
    openssl: &'static str,
    /// The IANA name, for example `TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256`.
    standard: &'static str,
    tls13: bool,
    suite: SupportedCipherSuite,
}

/// Returns the table of the supported cipher suites.
fn suite_table() -> Vec<SuiteEntry> {
    use aws_lc_rs::cipher_suite as cs;
    let entry = |openssl, standard, tls13, suite| SuiteEntry {
        openssl,
        standard,
        tls13,
        suite,
    };
    vec![
        entry(
            "TLS_AES_256_GCM_SHA384",
            "TLS_AES_256_GCM_SHA384",
            true,
            cs::TLS13_AES_256_GCM_SHA384,
        ),
        entry(
            "TLS_CHACHA20_POLY1305_SHA256",
            "TLS_CHACHA20_POLY1305_SHA256",
            true,
            cs::TLS13_CHACHA20_POLY1305_SHA256,
        ),
        entry(
            "TLS_AES_128_GCM_SHA256",
            "TLS_AES_128_GCM_SHA256",
            true,
            cs::TLS13_AES_128_GCM_SHA256,
        ),
        entry(
            "ECDHE-ECDSA-AES256-GCM-SHA384",
            "TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384",
            false,
            cs::TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384,
        ),
        entry(
            "ECDHE-ECDSA-AES128-GCM-SHA256",
            "TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256",
            false,
            cs::TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
        ),
        entry(
            "ECDHE-ECDSA-CHACHA20-POLY1305",
            "TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256",
            false,
            cs::TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256,
        ),
        entry(
            "ECDHE-RSA-AES256-GCM-SHA384",
            "TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384",
            false,
            cs::TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384,
        ),
        entry(
            "ECDHE-RSA-AES128-GCM-SHA256",
            "TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256",
            false,
            cs::TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256,
        ),
        entry(
            "ECDHE-RSA-CHACHA20-POLY1305",
            "TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256",
            false,
            cs::TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256,
        ),
    ]
}

/// The OpenSSL name and the IANA name of a negotiated suite.
pub(crate) fn suite_names(suite: CipherSuite) -> Option<(&'static str, &'static str)> {
    suite_table()
        .into_iter()
        .find(|entry| entry.suite.suite() == suite)
        .map(|entry| (entry.openssl, entry.standard))
}

/// The suites that the lists of a context allow, in the order of the lists.
///
/// A name of the table enables the suite, a name behind `!` or `-` disables it
/// and a group word (`HIGH`, `DEFAULT`, `ALL`) enables every remaining suite;
/// the other words of the OpenSSL syntax are ignored.
fn select_suites(list: &str, tls13: bool) -> Vec<SupportedCipherSuite> {
    let table: Vec<SuiteEntry> = suite_table()
        .into_iter()
        .filter(|entry| entry.tls13 == tls13)
        .collect();
    let mut chosen: Vec<&str> = Vec::new();
    let mut denied: Vec<String> = Vec::new();
    let mut group = false;
    for token in list
        .split(':')
        .map(str::trim)
        .filter(|token| !token.is_empty())
    {
        if let Some(name) = token.strip_prefix(['!', '-']) {
            denied.push(name.to_ascii_uppercase());
        } else if let Some(entry) = table
            .iter()
            .find(|entry| entry.openssl.eq_ignore_ascii_case(token))
        {
            chosen.push(entry.openssl);
        } else if matches!(
            token.to_ascii_uppercase().as_str(),
            "HIGH" | "DEFAULT" | "ALL" | "MEDIUM" | "COMPLEMENTOFDEFAULT"
        ) {
            group = true;
        }
    }
    let mut suites = Vec::new();
    for name in &chosen {
        if let Some(entry) = table.iter().find(|entry| entry.openssl == *name) {
            suites.push(entry);
        }
    }
    if group {
        for entry in &table {
            if !suites.iter().any(|known| known.openssl == entry.openssl) {
                suites.push(entry);
            }
        }
    }
    suites
        .into_iter()
        .filter(|entry| {
            !denied
                .iter()
                .any(|name| entry.openssl.eq_ignore_ascii_case(name))
        })
        .map(|entry| entry.suite)
        .collect()
}

/// The trusted certificates of a context: the anchors for `rustls-webpki` and
/// the certificates themselves, which are accepted when a server presents one
/// of them (OpenSSL accepts a CA certificate that is used as the end entity).
#[derive(Clone)]
pub(crate) struct Trust {
    pub(crate) store: Arc<RootCertStore>,
    pub(crate) certificates: Arc<Vec<CertificateDer<'static>>>,
}

/// The certificates that `tls` trusts when no `ca` is given: the system store
/// and the file of `NODE_EXTRA_CA_CERTS`. Loaded once, on first use.
fn default_trust() -> Trust {
    static TRUST: OnceLock<Trust> = OnceLock::new();
    TRUST
        .get_or_init(|| {
            let mut certificates = rustls_native_certs::load_native_certs().certs;
            if let Some(path) = std::env::var_os("NODE_EXTRA_CA_CERTS")
                && let Ok(text) = std::fs::read(path)
                && let Ok(extra) = pem::certificates(&text)
            {
                certificates.extend(extra);
            }
            let mut store = RootCertStore::empty();
            store.add_parsable_certificates(certificates.iter().cloned());
            Trust {
                store: Arc::new(store),
                certificates: Arc::new(certificates),
            }
        })
        .clone()
}

/// A resolver that always answers with one certificate.
#[derive(Debug)]
struct SingleCertificate(Option<Arc<CertifiedKey>>);

impl ResolvesServerCert for SingleCertificate {
    /// Returns the certificate key held by the resolver.
    fn resolve(&self, _hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        self.0.clone()
    }
}

/// The state of a `SecureContext`.
pub(crate) struct ContextData {
    min_version: u32,
    max_version: u32,
    cipher_list: Option<String>,
    cipher_suites: Option<String>,
    options: u32,
    pub(super) ca: Vec<CertificateDer<'static>>,
    use_default_roots: bool,
    pub(super) chain: Vec<CertificateDer<'static>>,
    pub(super) key: Option<PrivateKeyDer<'static>>,
    pub(super) certified: Option<Arc<CertifiedKey>>,
    trust: Mutex<Option<Trust>>,
}

impl ContextData {
    /// A context with the default protocol range (TLS 1.2 to TLS 1.3).
    pub(crate) fn new() -> ContextData {
        ContextData {
            min_version: TLS1_2_VERSION,
            max_version: TLS1_3_VERSION,
            cipher_list: None,
            cipher_suites: None,
            options: 0,
            ca: Vec::new(),
            use_default_roots: false,
            chain: Vec::new(),
            key: None,
            certified: None,
            trust: Mutex::new(None),
        }
    }

    /// Returns the minimum protocol version.
    pub(crate) fn min_version(&self) -> u32 {
        self.min_version
    }

    /// Returns the maximum protocol version.
    pub(crate) fn max_version(&self) -> u32 {
        self.max_version
    }

    /// Sets the minimum and the maximum protocol version when given.
    pub(crate) fn set_versions(&mut self, min: Option<u32>, max: Option<u32>) {
        if let Some(min) = min {
            self.min_version = min;
        }
        if let Some(max) = max {
            self.max_version = max;
        }
    }

    /// Sets the option flags of the context.
    pub(crate) fn set_options(&mut self, options: u32) {
        self.options = options;
    }

    /// Sets the list of the allowed cipher names.
    pub(crate) fn set_cipher_list(&mut self, list: &str) {
        self.cipher_list = Some(list.to_owned());
    }

    /// Sets the list of the allowed TLS 1.3 cipher suites.
    pub(crate) fn set_cipher_suites(&mut self, list: &str) {
        self.cipher_suites = Some(list.to_owned());
    }

    /// Trusts the certificates of a PEM text.
    pub(crate) fn add_ca(&mut self, text: &[u8]) -> Result<(), OsslError> {
        self.ca.extend(pem::certificates(text)?);
        self.invalidate();
        Ok(())
    }

    /// Trusts the default root certificates.
    pub(crate) fn add_default_roots(&mut self) {
        self.use_default_roots = true;
        self.invalidate();
    }

    /// Sets the certificate chain of the context from a PEM text.
    pub(crate) fn set_cert(&mut self, text: &[u8]) -> Result<(), OsslError> {
        self.chain = pem::certificates(text)?;
        self.certified = None;
        self.rebuild_certified()
    }

    /// Sets the private key of the context from a PEM text.
    pub(crate) fn set_key(
        &mut self,
        text: &[u8],
        passphrase: Option<&str>,
    ) -> Result<(), OsslError> {
        self.key = Some(pem::private_key(text, passphrase)?);
        self.certified = None;
        self.rebuild_certified()
    }

    /// Drops the trust store that was built from the trusted certificates, so
    /// that the next connection builds it again.
    pub(super) fn invalidate(&mut self) {
        *self
            .trust
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    /// Builds the signing key of the chain again after the key or the chain
    /// changed, and fails when the key does not belong to the certificate.
    pub(super) fn rebuild_certified(&mut self) -> Result<(), OsslError> {
        let (Some(key), false) = (&self.key, self.chain.is_empty()) else {
            return Ok(());
        };
        let provider = aws_lc_rs::default_provider();
        let signing = provider
            .key_provider
            .load_private_key(key.clone_key())
            .map_err(|_| {
                OsslError::new(
                    "ERR_OSSL_UNSUPPORTED",
                    "error:1E08010C:DECODER routines::unsupported",
                )
            })?;
        let certified = CertifiedKey::new(self.chain.clone(), signing);
        if certified.keys_match().is_err() {
            self.certified = None;
            return Err(OsslError::new(
                "ERR_OSSL_X509_KEY_VALUES_MISMATCH",
                "error:05800074:x509 certificate routines::key values mismatch",
            ));
        }
        self.certified = Some(Arc::new(certified));
        Ok(())
    }

    /// The trusted certificates.
    fn trust(&self) -> Trust {
        let mut cached = self
            .trust
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(trust) = cached.as_ref() {
            return trust.clone();
        }
        let trust = if self.use_default_roots && self.ca.is_empty() {
            default_trust()
        } else {
            let mut certificates = self.ca.clone();
            let mut store = RootCertStore::empty();
            if self.use_default_roots {
                let defaults = default_trust();
                store.extend(defaults.store.roots.iter().cloned());
                certificates.extend(defaults.certificates.iter().cloned());
            }
            store.add_parsable_certificates(self.ca.clone());
            Trust {
                store: Arc::new(store),
                certificates: Arc::new(certificates),
            }
        };
        *cached = Some(trust.clone());
        trust
    }

    /// The provider restricted to the suites that the cipher lists allow.
    fn provider(&self) -> Result<Arc<CryptoProvider>, OsslError> {
        let mut provider = aws_lc_rs::default_provider();
        if self.cipher_list.is_some() || self.cipher_suites.is_some() {
            let mut suites = select_suites(self.cipher_suites.as_deref().unwrap_or(""), true);
            suites.extend(select_suites(
                self.cipher_list.as_deref().unwrap_or(""),
                false,
            ));
            if suites.is_empty() {
                return Err(OsslError::new(
                    "ERR_SSL_NO_CIPHER_MATCH",
                    "error:0A0000B9:SSL routines::no cipher match",
                ));
            }
            provider.cipher_suites = suites;
        }
        Ok(Arc::new(provider))
    }

    /// Returns the protocol versions allowed by the context.
    fn versions(&self) -> Result<Vec<&'static SupportedProtocolVersion>, OsslError> {
        let mut versions = Vec::new();
        if self.min_version <= TLS1_2_VERSION && self.max_version >= TLS1_2_VERSION {
            versions.push(&TLS12);
        }
        if self.min_version <= TLS1_3_VERSION && self.max_version >= TLS1_3_VERSION {
            versions.push(&TLS13);
        }
        if versions.is_empty() {
            return Err(OsslError::new(
                "ERR_SSL_NO_PROTOCOLS_AVAILABLE",
                "error:0A0000BF:SSL routines::no protocols available",
            ));
        }
        Ok(versions)
    }

    /// The configuration of a client connection that records the verification
    /// in `outcome` and offers `alpn`.
    pub(crate) fn client_config(
        &self,
        alpn: &[Vec<u8>],
        outcome: SharedOutcome,
    ) -> Result<Arc<ClientConfig>, OsslError> {
        let provider = self.provider()?;
        let versions = self.versions()?;
        let trust = self.trust();
        let verifier =
            NodeServerVerifier::new(&trust.store, trust.certificates, &provider, outcome);
        let builder = ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&versions)
            .map_err(internal)?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(verifier));
        let mut config = match (&self.key, self.chain.is_empty()) {
            (Some(key), false) => builder
                .with_client_auth_cert(self.chain.clone(), key.clone_key())
                .map_err(internal)?,
            _ => builder.with_no_client_auth(),
        };
        config.alpn_protocols = alpn.to_vec();
        Ok(Arc::new(config))
    }

    /// The configuration of a server connection. With `request_cert` the
    /// server asks the client for a certificate and records the verification
    /// in `outcome`.
    pub(crate) fn server_config(
        &self,
        alpn: &[Vec<u8>],
        request_cert: bool,
        outcome: SharedOutcome,
    ) -> Result<Arc<ServerConfig>, OsslError> {
        let provider = self.provider()?;
        let versions = self.versions()?;
        let builder = ServerConfig::builder_with_provider(provider.clone())
            .with_protocol_versions(&versions)
            .map_err(internal)?;
        let builder = if request_cert {
            let trust = self.trust();
            let verifier =
                NodeClientVerifier::new(&trust.store, trust.certificates, &provider, outcome);
            builder.with_client_cert_verifier(Arc::new(verifier))
        } else {
            builder.with_no_client_auth()
        };
        let mut config =
            builder.with_cert_resolver(Arc::new(SingleCertificate(self.certified.clone())));
        config.alpn_protocols = alpn.to_vec();
        config.ignore_client_order = self.options & OPTION_SERVER_PREFERENCE != 0;
        Ok(Arc::new(config))
    }

    /// A fresh outcome slot.
    pub(crate) fn new_outcome() -> SharedOutcome {
        Arc::new(Mutex::new(Outcome::default()))
    }
}

/// Converts the rustls error into an internal error.
fn internal(error: rustls::Error) -> OsslError {
    OsslError {
        code: "ERR_SSL_INTERNAL_ERROR",
        message: format!("error:0A000438:SSL routines::{error}"),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
