// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-transport/src/sign/sshsig/tests/mod.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::fixtures::*;
use super::*;
use crate::sign::openpgp::fixtures::PAYLOAD;

const CREATED: i64 = 1_767_225_600;

fn config_for(key: &Path) -> SigningConfig {
    let mut config = SigningConfig::new(SignatureFormat::Ssh, CREATED);
    config.signing_key = Some(key.display().to_string());
    config
}

#[test]
fn signs_like_ssh_keygen_with_a_private_key_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let key = dir.path().join("id_ed25519");
    std::fs::write(&key, private_key_pem()).expect("write");
    let signature = sign(PAYLOAD, &config_for(&key)).expect("signed");
    assert_eq!(
        String::from_utf8(signature.armored).expect("utf-8"),
        PAYLOAD_SIGNATURE
    );
    assert_eq!(signature.key, FINGERPRINT);
    assert_eq!(signature.source, KeySource::KeyFile);
}

#[test]
fn expands_home_in_key_path() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("id_ed25519"), private_key_pem()).expect("write");
    let mut config = SigningConfig::new(SignatureFormat::Ssh, CREATED);
    config.signing_key = Some("~/id_ed25519".into());
    config.home = Some(dir.path().to_path_buf());
    assert_eq!(sign(PAYLOAD, &config).expect("signed").key, FINGERPRINT);
}

#[test]
fn falls_back_from_public_key_to_private_key_file_without_agent() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("id_ed25519"), private_key_pem()).expect("write");
    let public = dir.path().join("id_ed25519.pub");
    std::fs::write(&public, format!("{PUBLIC}\n")).expect("write");
    let signature = sign(PAYLOAD, &config_for(&public)).expect("signed");
    assert_eq!(
        String::from_utf8(signature.armored).expect("utf-8"),
        PAYLOAD_SIGNATURE
    );
}

#[test]
fn reports_missing_key_and_agent() {
    let dir = tempfile::tempdir().expect("tempdir");
    let error =
        sign(PAYLOAD, &SigningConfig::new(SignatureFormat::Ssh, CREATED)).expect_err("no key");
    assert_eq!(error.data().problem.as_deref(), Some(NO_KEY));
    let error = sign(PAYLOAD, &config_for(&dir.path().join("absent"))).expect_err("no file");
    assert_eq!(error.data().problem.as_deref(), Some(NO_KEY));
    let mut literal = SigningConfig::new(SignatureFormat::Ssh, CREATED);
    literal.signing_key = Some(format!("key::{PUBLIC}"));
    let error = sign(PAYLOAD, &literal).expect_err("no agent");
    assert_eq!(error.data().problem.as_deref(), Some(AGENT_UNAVAILABLE));
    literal.signing_key = Some("key::ssh-ed25519 !!".into());
    let error = sign(PAYLOAD, &literal).expect_err("bad literal");
    assert_eq!(error.data().problem.as_deref(), Some(NO_KEY));
    let garbage = dir.path().join("garbage");
    std::fs::write(&garbage, "not a key").expect("write");
    let error = sign(PAYLOAD, &config_for(&garbage)).expect_err("garbage");
    assert_eq!(error.data().problem.as_deref(), Some(NO_KEY));
}

#[cfg(unix)]
#[test]
fn decrypts_encrypted_key_with_passphrase_file() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("tempdir");
    let mut rng = rand::rng();
    let encrypted = private_key()
        .encrypt(&mut rng, "correct horse")
        .expect("encrypt");
    let key = dir.path().join("id_ed25519");
    std::fs::write(
        &key,
        encrypted
            .to_openssh(LineEnding::LF)
            .expect("encode")
            .as_bytes(),
    )
    .expect("write");
    let mut config = config_for(&key);
    let error = sign(PAYLOAD, &config).expect_err("locked");
    assert_eq!(error.data().problem.as_deref(), Some("key_locked"));
    let passphrase = dir.path().join("passphrase");
    std::fs::write(&passphrase, "wrong\n").expect("write");
    std::fs::set_permissions(&passphrase, std::fs::Permissions::from_mode(0o600)).expect("chmod");
    config.ssh_passphrase_file = Some(passphrase.clone());
    let error = sign(PAYLOAD, &config).expect_err("wrong passphrase");
    assert_eq!(error.data().problem.as_deref(), Some("key_locked"));
    std::fs::write(&passphrase, "correct horse\n").expect("write");
    let signature = sign(PAYLOAD, &config).expect("signed");
    assert_eq!(
        String::from_utf8(signature.armored).expect("utf-8"),
        PAYLOAD_SIGNATURE
    );
}

fn allowed_config(dir: &Path, line: &str) -> VerifyConfig {
    let path = dir.join("allowed_signers");
    std::fs::write(&path, line).expect("write");
    VerifyConfig {
        allowed_signers_file: Some(path),
        signed_at: Some(CREATED),
        ..VerifyConfig::default()
    }
}

#[test]
fn verifies_ssh_keygen_signature_against_allowed_signers() {
    let dir = tempfile::tempdir().expect("tempdir");
    let config = allowed_config(
        dir.path(),
        &format!("tester@example.test namespaces=\"git\" {PUBLIC}\n"),
    );
    let result = verify(PAYLOAD, PAYLOAD_SIGNATURE.as_bytes(), &config).expect("verify");
    assert_eq!(result.status, SignatureStatus::Good);
    assert_eq!(result.signer.as_deref(), Some("tester@example.test"));
    assert_eq!(result.key.as_deref(), Some(FINGERPRINT));
}

#[test]
fn reports_a_binary_revocation_list_as_unsupported() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut config = allowed_config(dir.path(), &format!("tester@example.test {PUBLIC}\n"));
    let krl = dir.path().join("revoked.krl");
    std::fs::write(&krl, b"SSHKRL\n\0\0\0\0\x01").expect("write");
    config.revocation_file = Some(krl);
    let result = verify(PAYLOAD, PAYLOAD_SIGNATURE.as_bytes(), &config).expect("verify");
    assert_eq!(result.status, SignatureStatus::Unsupported);
    assert_eq!(result.key.as_deref(), Some(FINGERPRINT));
}

#[test]
fn classifies_unknown_bad_and_revoked_signatures() {
    let dir = tempfile::tempdir().expect("tempdir");
    let unknown = verify(
        PAYLOAD,
        PAYLOAD_SIGNATURE.as_bytes(),
        &VerifyConfig::default(),
    )
    .expect("verify");
    assert_eq!(unknown.status, SignatureStatus::UnknownKey);
    let other_namespace = allowed_config(
        dir.path(),
        &format!("tester@example.test namespaces=\"file\" {PUBLIC}\n"),
    );
    let result = verify(PAYLOAD, PAYLOAD_SIGNATURE.as_bytes(), &other_namespace).expect("verify");
    assert_eq!(result.status, SignatureStatus::UnknownKey);
    let config = allowed_config(dir.path(), &format!("tester@example.test {PUBLIC}\n"));
    let bad = verify(b"changed", PAYLOAD_SIGNATURE.as_bytes(), &config).expect("verify");
    assert_eq!(bad.status, SignatureStatus::Bad);
    let revoked = dir.path().join("revoked");
    std::fs::write(&revoked, format!("# revoked keys\n{PUBLIC}\n")).expect("write");
    let mut config = config;
    config.revocation_file = Some(revoked);
    let result = verify(PAYLOAD, PAYLOAD_SIGNATURE.as_bytes(), &config).expect("verify");
    assert_eq!(result.status, SignatureStatus::Bad);
    let garbage =
        verify(PAYLOAD, b"-----BEGIN SSH SIGNATURE-----\nAAAA\n", &config).expect("verify");
    assert_eq!(garbage.status, SignatureStatus::Bad);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
