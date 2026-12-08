// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-transport/src/sign/external_program_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (external_program_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The programs of `gpg.x509.program`, `gpg.ssh.program` and
//! `gpg.ssh.defaultKeyCommand` are scripts that write what the real
//! programs write, so that the arguments and the handling of the output are
//! checked without GnuPG or OpenSSH.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use nurt_contracts::stage::CancelToken;

use super::super::error::{NO_KEY, UNSUPPORTED_FORMAT, is_problem};
use super::*;
use crate::send_pack::testing::ScriptHost;

fn script(dir: &Path, name: &str, body: &str) -> String {
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("mode");
    path.to_string_lossy().into_owned()
}

const GPGSM_OK: &str = r"cat >/dev/null
echo '[GNUPG:] SIG_CREATED D 22 8 00 1700000000 abcdef0123' >&2
printf -- '-----BEGIN SIGNED MESSAGE-----\nMIIB\n-----END SIGNED MESSAGE-----\n'";

const SSH_KEYGEN_OK: &str = r#"for last; do :; done
printf -- '-----BEGIN SSH SIGNATURE-----\nAAAA\n-----END SSH SIGNATURE-----\n' > "$last.sig""#;

#[test]
fn x509_runs_the_program_with_the_arguments_of_git() {
    let dir = tempfile::tempdir().expect("tempdir");
    let program = script(dir.path(), "gpgsm", GPGSM_OK);
    let host = ScriptHost::default();
    let cancel = CancelToken::new();
    let runner = Some(Runner {
        host: &host,
        cancel: &cancel,
    });
    let mut config = SigningConfig::new(SignatureFormat::X509, 1);
    config.x509_program = Some(program.clone());
    config.signing_key = Some("me@example.test".to_owned());
    let signature = sign_x509(runner, b"payload", &config).expect("signed");
    assert_eq!(signature.format, SignatureFormat::X509);
    assert_eq!(signature.key, "ABCDEF0123");
    assert!(signature.armored.starts_with(X509_ARMOR_HEADER));
    let calls = host.calls.lock().expect("calls");
    assert_eq!(calls[0].0, program);
    assert_eq!(calls[0].1, ["--status-fd=2", "-bsau", "me@example.test"]);
}

#[test]
fn x509_without_a_program_service_or_a_key_is_an_error_of_signing() {
    let config = SigningConfig::new(SignatureFormat::X509, 1);
    let error = sign_x509(None, b"payload", &config).expect_err("no host");
    assert!(is_problem(&error, UNSUPPORTED_FORMAT));
    let dir = tempfile::tempdir().expect("tempdir");
    let program = script(
        dir.path(),
        "gpgsm",
        "cat >/dev/null\necho '[GNUPG:] INV_SGNR 9 nobody' >&2\nexit 2",
    );
    let host = ScriptHost::default();
    let cancel = CancelToken::new();
    let mut config = SigningConfig::new(SignatureFormat::X509, 1);
    config.x509_program = Some(program);
    config.signing_key = Some("nobody".to_owned());
    let error = sign_x509(
        Some(Runner {
            host: &host,
            cancel: &cancel,
        }),
        b"payload",
        &config,
    )
    .expect_err("no key");
    assert!(is_problem(&error, NO_KEY));
}

#[test]
fn ssh_runs_the_program_as_git_does_for_a_key_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let program = script(dir.path(), "ssh-keygen", SSH_KEYGEN_OK);
    let host = ScriptHost::default();
    let cancel = CancelToken::new();
    let mut config = SigningConfig::new(SignatureFormat::Ssh, 1);
    config.ssh_program = Some(program.clone());
    config.signing_key = Some("/keys/id_ed25519".to_owned());
    let signature = sign_ssh(
        Some(Runner {
            host: &host,
            cancel: &cancel,
        }),
        b"payload",
        &config,
    )
    .expect("signed");
    assert_eq!(signature.format, SignatureFormat::Ssh);
    assert!(
        signature
            .armored
            .starts_with(b"-----BEGIN SSH SIGNATURE-----\n")
    );
    let calls = host.calls.lock().expect("calls");
    assert_eq!(calls[0].0, program);
    assert_eq!(
        &calls[0].1[..6],
        ["-Y", "sign", "-n", "git", "-f", "/keys/id_ed25519"]
    );
    assert_eq!(calls[0].1.len(), 7);
}

#[test]
fn ssh_starts_a_relative_program_in_the_work_tree_as_git_does() {
    let work = tempfile::tempdir().expect("tempdir");
    script(work.path(), "ssh-keygen-wrapper", SSH_KEYGEN_OK);
    let host = ScriptHost::default();
    let cancel = CancelToken::new();
    let mut config = SigningConfig::new(SignatureFormat::Ssh, 1).in_work_dir(work.path());
    config.ssh_program = Some("./ssh-keygen-wrapper".to_owned());
    config.signing_key = Some("/keys/id_ed25519".to_owned());
    let signature = sign_ssh(
        Some(Runner {
            host: &host,
            cancel: &cancel,
        }),
        b"payload",
        &config,
    )
    .expect("signed");
    assert_eq!(signature.format, SignatureFormat::Ssh);
    let calls = host.calls.lock().expect("calls");
    assert_eq!(calls[0].0, "./ssh-keygen-wrapper");
}

#[test]
fn the_default_key_command_names_a_literal_key_that_goes_to_the_agent() {
    let dir = tempfile::tempdir().expect("tempdir");
    let program = script(dir.path(), "ssh-keygen", SSH_KEYGEN_OK);
    let lister = script(
        dir.path(),
        "ssh-add",
        "echo 'The agent has 1 identity'\necho 'ssh-ed25519 AAAAC3Nza me@example.test'",
    );
    let host = ScriptHost::default();
    let cancel = CancelToken::new();
    let mut config = SigningConfig::new(SignatureFormat::Ssh, 1);
    config.ssh_program = Some(program);
    config.ssh_default_key_command = Some(format!("{lister} -L"));
    let error = sign_ssh(
        Some(Runner {
            host: &host,
            cancel: &cancel,
        }),
        b"payload",
        &config,
    )
    .expect_err("the first line is not a key");
    assert!(is_problem(&error, NO_KEY), "{error}");
    let lister = script(
        dir.path(),
        "ssh-add2",
        "echo 'ssh-ed25519 AAAAC3Nza me@example.test'",
    );
    config.ssh_default_key_command = Some(format!("{lister} -L"));
    sign_ssh(
        Some(Runner {
            host: &host,
            cancel: &cancel,
        }),
        b"payload",
        &config,
    )
    .expect("signed");
    let calls = host.calls.lock().expect("calls");
    let signing = calls.last().expect("call");
    assert!(signing.1.contains(&"-U".to_owned()), "{:?}", signing.1);
}

#[test]
fn without_a_program_the_ssh_signature_is_made_in_process() {
    let config = SigningConfig::new(SignatureFormat::Ssh, 1);
    let error = sign_ssh(None, b"payload", &config).expect_err("no key");
    assert!(is_problem(&error, NO_KEY));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
