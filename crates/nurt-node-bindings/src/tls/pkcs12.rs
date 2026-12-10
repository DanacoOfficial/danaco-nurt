// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/tls/pkcs12.rs
// Responsibility:   Reads a PKCS#12 bundle into the key, the chain and the trusted certificates of a TLS context.
// Dependencies:     p12-keystore, rustls, crate::tls::pem
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The PKCS#12 bundles of `SecureContext.loadPKCS12`.
//!
//! The bundle is opened with `p12-keystore`, which reads the MAC, the PBES1
//! and PBES2 encryption of the bags and the key bags. A wrong passphrase ends
//! as `mac verify failure`, like OpenSSL 3, and anything else that cannot be
//! read as `unsupported`.

use p12_keystore::error::Error;
use p12_keystore::{KeyStore, KeyStoreEntry, Pkcs12ImportPolicy};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

use crate::tls::context::ContextData;
use crate::tls::pem::OsslError;

/// What a bundle holds: the identity of the owner and the certificates to trust.
pub(crate) struct Bundle {
    /// The private key and its certificate chain, the certificate of the key first.
    pub(crate) identity: Option<(PrivateKeyDer<'static>, Vec<CertificateDer<'static>>)>,
    /// The certificates of the bundle that do not belong to the identity.
    pub(crate) trusted: Vec<CertificateDer<'static>>,
}

impl ContextData {
    /// Sets the key and the chain of a PKCS#12 bundle, trusting the rest of its
    /// certificates and the issuers in the chain.
    pub(crate) fn set_bundle(&mut self, bundle: Bundle) -> Result<(), OsslError> {
        self.ca.extend(bundle.trusted);
        if let Some((key, chain)) = bundle.identity {
            self.ca.extend(chain.iter().skip(1).cloned());
            self.chain = chain;
            self.key = Some(key);
            self.certified = None;
        }
        self.invalidate();
        self.rebuild_certified()
    }
}

/// The failure that OpenSSL 3 reports for a bundle that cannot be read.
fn unsupported() -> OsslError {
    OsslError::new(
        "ERR_OSSL_UNSUPPORTED",
        "error:1E08010C:DECODER routines::unsupported",
    )
}

/// The failure of OpenSSL 3 for a passphrase that does not match the MAC.
fn mac_failure() -> OsslError {
    OsslError::new(
        "ERR_OSSL_PKCS12_MAC_VERIFY_FAILURE",
        "error:11800071:PKCS12 routines::mac verify failure",
    )
}

/// The failure that the text of `error` stands for.
fn failure(error: &Error) -> OsslError {
    match error {
        Error::MacError(_) => mac_failure(),
        _ => unsupported(),
    }
}

/// Opens the PKCS#12 `bundle` with `passphrase`.
///
/// # Errors
///
/// Fails with `ERR_OSSL_PKCS12_MAC_VERIFY_FAILURE` for a wrong passphrase and
/// with `ERR_OSSL_UNSUPPORTED` for data that is not a readable bundle.
pub(crate) fn parse(bundle: &[u8], passphrase: &str) -> Result<Bundle, OsslError> {
    let store = KeyStore::from_pkcs12(bundle, passphrase, Pkcs12ImportPolicy::Strict)
        .map_err(|error| failure(&error))?;
    let mut identity = None;
    let mut trusted = Vec::new();
    for (_, entry) in store.entries() {
        match entry {
            KeyStoreEntry::PrivateKeyChain(chain) if identity.is_none() => {
                let key = PrivatePkcs8KeyDer::from(chain.key().as_der().to_vec());
                let certs = chain
                    .certs()
                    .iter()
                    .map(|cert| CertificateDer::from(cert.as_der().to_vec()))
                    .collect();
                identity = Some((PrivateKeyDer::Pkcs8(key), certs));
            }
            KeyStoreEntry::Certificate(cert) => {
                trusted.push(CertificateDer::from(cert.as_der().to_vec()));
            }
            _ => {}
        }
    }
    Ok(Bundle { identity, trusted })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
