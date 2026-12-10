// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/tls/verify.rs
// Responsibility:   Certificate verifiers of the TLS engine that record the outcome with OpenSSL error codes instead of aborting the handshake.
// Dependencies:     rustls, x509-parser
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The certificate verifiers.
//!
//! OpenSSL, as Node configures it, completes the handshake when the chain of
//! the peer is not trusted and leaves the decision to the application, which
//! reads `verifyError()`. The verifiers here do the same: they run the
//! verification of `rustls-webpki`, store the failure in an [`Outcome`] and
//! accept the chain. The names of the failures are the names of OpenSSL
//! (`CERT_HAS_EXPIRED`, `DEPTH_ZERO_SELF_SIGNED_CERT`, ...), which user code
//! compares.
//!
//! A certificate that is itself listed as trusted is accepted when it is within
//! its validity period, also when it is a CA certificate used as the end
//! entity, which `rustls-webpki` rejects but OpenSSL accepts.

use std::sync::{Arc, Mutex, PoisonError};

use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::WebPkiClientVerifier;
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{
    CertificateError, DigitallySignedStruct, DistinguishedName, Error, RootCertStore,
    SignatureScheme,
};

/// A failed verification, named as OpenSSL names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VerifyFailure {
    /// The code, for example `CERT_HAS_EXPIRED`.
    pub(crate) code: &'static str,
    /// The message of OpenSSL, for example `certificate has expired`.
    pub(crate) reason: &'static str,
}

/// The outcome of a verification, shared between a verifier and its session.
#[derive(Debug, Default)]
pub(crate) struct Outcome {
    /// The first failure; `None` while the chain is trusted or not yet seen.
    pub(crate) failure: Option<VerifyFailure>,
}

/// The shared handle of an [`Outcome`].
pub(crate) type SharedOutcome = Arc<Mutex<Outcome>>;

/// Records the verification failure in the shared outcome.
fn record(outcome: &SharedOutcome, failure: VerifyFailure) {
    let mut guard = outcome.lock().unwrap_or_else(PoisonError::into_inner);
    if guard.failure.is_none() {
        guard.failure = Some(failure);
    }
}

/// Whether the certificate names itself as its issuer.
pub(crate) fn is_self_signed(der: &[u8]) -> bool {
    x509_parser::parse_x509_certificate(der)
        .map(|(_, certificate)| certificate.subject().as_raw() == certificate.issuer().as_raw())
        .unwrap_or(false)
}

/// The OpenSSL name of a failure of `rustls-webpki`, given the chain that the
/// peer sent.
fn classify(error: &Error, chain: &[CertificateDer<'_>]) -> VerifyFailure {
    let failure = |code, reason| VerifyFailure { code, reason };
    match error {
        Error::InvalidCertificate(
            CertificateError::Expired | CertificateError::ExpiredContext { .. },
        ) => failure("CERT_HAS_EXPIRED", "certificate has expired"),
        Error::InvalidCertificate(
            CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. },
        ) => failure("CERT_NOT_YET_VALID", "certificate is not yet valid"),
        // A certificate that is a CA used as the end entity (`Other`) and an unknown
        // issuer are told apart by the chain, as OpenSSL does.
        Error::InvalidCertificate(CertificateError::UnknownIssuer | CertificateError::Other(_)) => {
            match chain {
                [only] if is_self_signed(only) => {
                    failure("DEPTH_ZERO_SELF_SIGNED_CERT", "self-signed certificate")
                }
                [_] => failure(
                    "UNABLE_TO_VERIFY_LEAF_SIGNATURE",
                    "unable to verify the first certificate",
                ),
                [.., last] if is_self_signed(last) => failure(
                    "SELF_SIGNED_CERT_IN_CHAIN",
                    "self-signed certificate in certificate chain",
                ),
                _ => failure(
                    "UNABLE_TO_GET_ISSUER_CERT_LOCALLY",
                    "unable to get local issuer certificate",
                ),
            }
        }
        Error::InvalidCertificate(CertificateError::BadSignature) => {
            failure("CERT_SIGNATURE_FAILURE", "certificate signature failure")
        }
        Error::InvalidCertificate(CertificateError::Revoked) => {
            failure("CERT_REVOKED", "certificate revoked")
        }
        Error::InvalidCertificate(
            CertificateError::InvalidPurpose | CertificateError::InvalidPurposeContext { .. },
        ) => failure("INVALID_PURPOSE", "unsupported certificate purpose"),
        Error::InvalidCertificate(CertificateError::BadEncoding) => failure(
            "ERROR_IN_CERT_NOT_BEFORE_FIELD",
            "format error in certificate",
        ),
        _ => failure("CERT_REJECTED", "certificate rejected"),
    }
}

/// Whether `now` lies inside the validity period of the certificate.
fn within_validity(der: &[u8], now: UnixTime) -> Result<(), Error> {
    let Ok((_, certificate)) = x509_parser::parse_x509_certificate(der) else {
        return Err(Error::InvalidCertificate(CertificateError::BadEncoding));
    };
    let seconds = i64::try_from(now.as_secs()).unwrap_or(i64::MAX);
    let validity = certificate.validity();
    if seconds < validity.not_before.timestamp() {
        return Err(Error::InvalidCertificate(CertificateError::NotValidYet));
    }
    if seconds > validity.not_after.timestamp() {
        return Err(Error::InvalidCertificate(CertificateError::Expired));
    }
    Ok(())
}

/// Returns the certificate chain made of the end entity and the intermediates.
fn chain_of(
    end_entity: &CertificateDer<'_>,
    intermediates: &[CertificateDer<'_>],
) -> Vec<CertificateDer<'static>> {
    let mut chain = vec![end_entity.clone().into_owned()];
    chain.extend(intermediates.iter().map(|item| item.clone().into_owned()));
    chain
}

/// The verifier of a client: checks the chain of the server.
#[derive(Debug)]
pub(crate) struct NodeServerVerifier {
    inner: Option<Arc<WebPkiServerVerifier>>,
    trusted: Arc<Vec<CertificateDer<'static>>>,
    algorithms: WebPkiSupportedAlgorithms,
    outcome: SharedOutcome,
}

impl NodeServerVerifier {
    /// A verifier over `roots`; `trusted` lists the certificates that are
    /// accepted as they are.
    pub(crate) fn new(
        roots: &Arc<RootCertStore>,
        trusted: Arc<Vec<CertificateDer<'static>>>,
        provider: &Arc<CryptoProvider>,
        outcome: SharedOutcome,
    ) -> NodeServerVerifier {
        let inner = if roots.is_empty() {
            None
        } else {
            WebPkiServerVerifier::builder_with_provider(roots.clone(), provider.clone())
                .build()
                .ok()
        };
        NodeServerVerifier {
            inner,
            trusted,
            algorithms: provider.signature_verification_algorithms,
            outcome,
        }
    }

    /// Checks the certificate chain and records the outcome.
    fn check(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<(), Error> {
        if self
            .trusted
            .iter()
            .any(|item| item.as_ref() == end_entity.as_ref())
        {
            return within_validity(end_entity.as_ref(), now);
        }
        let Some(inner) = &self.inner else {
            return Err(Error::InvalidCertificate(CertificateError::UnknownIssuer));
        };
        match inner.verify_server_cert(end_entity, intermediates, server_name, ocsp_response, now) {
            Ok(_) => Ok(()),
            Err(Error::InvalidCertificate(
                CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. },
            )) => Ok(()),
            Err(error) => Err(error),
        }
    }
}

impl ServerCertVerifier for NodeServerVerifier {
    /// Verifies the certificate of the server.
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        if let Err(error) = self.check(end_entity, intermediates, server_name, ocsp_response, now) {
            record(
                &self.outcome,
                classify(&error, &chain_of(end_entity, intermediates)),
            );
        }
        Ok(ServerCertVerified::assertion())
    }

    /// Verifies the TLS 1.2 signature of the message.
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    /// Verifies the TLS 1.3 signature of the message.
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    /// Returns the signature schemes supported by the verifier.
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// The verifier of a server that requests a client certificate.
#[derive(Debug)]
pub(crate) struct NodeClientVerifier {
    inner: Option<Arc<dyn ClientCertVerifier>>,
    trusted: Arc<Vec<CertificateDer<'static>>>,
    algorithms: WebPkiSupportedAlgorithms,
    outcome: SharedOutcome,
}

impl NodeClientVerifier {
    /// A verifier over `roots`; `trusted` lists the certificates that are
    /// accepted as they are.
    pub(crate) fn new(
        roots: &Arc<RootCertStore>,
        trusted: Arc<Vec<CertificateDer<'static>>>,
        provider: &Arc<CryptoProvider>,
        outcome: SharedOutcome,
    ) -> NodeClientVerifier {
        let inner = if roots.is_empty() {
            None
        } else {
            WebPkiClientVerifier::builder_with_provider(roots.clone(), provider.clone())
                .allow_unauthenticated()
                .build()
                .ok()
        };
        NodeClientVerifier {
            inner,
            trusted,
            algorithms: provider.signature_verification_algorithms,
            outcome,
        }
    }

    /// Checks the certificate chain of the client and records the outcome.
    fn check(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        now: UnixTime,
    ) -> Result<(), Error> {
        if self
            .trusted
            .iter()
            .any(|item| item.as_ref() == end_entity.as_ref())
        {
            return within_validity(end_entity.as_ref(), now);
        }
        let Some(inner) = &self.inner else {
            return Err(Error::InvalidCertificate(CertificateError::UnknownIssuer));
        };
        inner
            .verify_client_cert(end_entity, intermediates, now)
            .map(|_| ())
    }
}

impl ClientCertVerifier for NodeClientVerifier {
    /// Returns true because the server requests the client certificate.
    fn offer_client_auth(&self) -> bool {
        true
    }

    /// Returns false because the client certificate is not mandatory.
    fn client_auth_mandatory(&self) -> bool {
        false
    }

    /// Returns the subjects of the root certificates that the server announces.
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        match &self.inner {
            Some(inner) => inner.root_hint_subjects(),
            None => &[],
        }
    }

    /// Verifies the certificate of the client.
    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        if let Err(error) = self.check(end_entity, intermediates, now) {
            record(
                &self.outcome,
                classify(&error, &chain_of(end_entity, intermediates)),
            );
        }
        Ok(ClientCertVerified::assertion())
    }

    /// Verifies the TLS 1.2 signature of the message.
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    /// Verifies the TLS 1.3 signature of the message.
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    /// Returns the signature schemes supported by the verifier.
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
