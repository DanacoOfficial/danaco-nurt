// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-transport/src/ssh/identity_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (identity_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use russh::keys::ssh_key::LineEnding;
use russh::keys::ssh_key::private::Ed25519Keypair;

fn private(seed: u8) -> PrivateKey {
    PrivateKey::from(Ed25519Keypair::from_seed(&[seed; 32]))
}

fn write_key(dir: &Path, name: &str, seed: u8, passphrase: Option<&str>) -> PathBuf {
    let mut key = private(seed);
    if let Some(passphrase) = passphrase {
        key = key
            .encrypt(&mut russh::keys::key::safe_rng(), passphrase)
            .unwrap();
    }
    let path = dir.join(name);
    std::fs::write(&path, key.to_openssh(LineEnding::LF).unwrap().as_bytes()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    path
}

#[cfg(unix)]
#[test]
fn key_file_readable_by_others_is_not_used() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = write_key(dir.path(), "id_ed25519", 1, None);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let file = load_key_file(&path, None).unwrap();
    assert!(matches!(file.state, KeyState::Unsupported(_)));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert!(matches!(
        load_key_file(&path, None).unwrap().state,
        KeyState::Ready(_)
    ));
}

#[test]
fn plain_key_file_is_ready() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_key(dir.path(), "id_ed25519", 1, None);
    let file = load_key_file(&path, None).unwrap();
    assert!(matches!(file.state, KeyState::Ready(_)));
    assert_eq!(
        file.public.unwrap().key_data(),
        private(1).public_key().key_data()
    );
}

#[test]
fn missing_key_file_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    assert!(load_key_file(&dir.path().join("id_rsa"), None).is_none());
}

#[test]
fn encrypted_key_needs_passphrase() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_key(dir.path(), "id_ed25519", 2, Some("secret words"));
    let public = private(2).public_key().to_openssh().unwrap();
    std::fs::write(dir.path().join("id_ed25519.pub"), public).unwrap();
    let locked = load_key_file(&path, None).unwrap();
    assert!(matches!(locked.state, KeyState::Locked));
    assert!(locked.public.is_some());
    let wrong = load_key_file(&path, Some("other")).unwrap();
    assert!(matches!(wrong.state, KeyState::Locked));
    let ready = load_key_file(&path, Some("secret words")).unwrap();
    assert!(matches!(ready.state, KeyState::Ready(_)));
}

#[test]
fn garbage_key_file_is_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("id_ecdsa");
    std::fs::write(&path, "not a key").unwrap();
    assert!(matches!(
        load_key_file(&path, None).unwrap().state,
        KeyState::Unsupported(_)
    ));
}

fn ready_file(seed: u8) -> KeyFile {
    let key = private(seed);
    KeyFile {
        path: PathBuf::from(format!("/keys/{seed}")),
        public: Some(key.public_key().clone()),
        state: KeyState::Ready(Arc::new(key)),
    }
}

#[test]
fn agent_keys_come_first_and_replace_matching_files() {
    let agent = vec![
        (private(9).public_key().clone(), "other".to_owned()),
        (private(1).public_key().clone(), "laptop".to_owned()),
    ];
    let identities = plan(vec![ready_file(1), ready_file(2)], agent, false);
    let order: Vec<String> = identities
        .credentials
        .iter()
        .map(|credential| match credential {
            Credential::Agent { comment, .. } => format!("agent:{comment}"),
            Credential::File { path, .. } => path.display().to_string(),
        })
        .collect();
    assert_eq!(order, ["agent:other", "agent:laptop", "/keys/2"]);
}

#[test]
fn identities_only_keeps_only_configured_agent_keys() {
    let agent = vec![
        (private(9).public_key().clone(), "other".to_owned()),
        (private(1).public_key().clone(), "laptop".to_owned()),
    ];
    let identities = plan(vec![ready_file(1)], agent, true);
    assert_eq!(identities.credentials.len(), 1);
    assert!(
        matches!(&identities.credentials[0], Credential::Agent { comment, .. } if comment == "laptop")
    );
}

#[test]
fn locked_and_unsupported_files_are_reported() {
    let locked = KeyFile {
        path: PathBuf::from("/keys/locked"),
        public: None,
        state: KeyState::Locked,
    };
    let token = KeyFile {
        path: PathBuf::from("/keys/token"),
        public: None,
        state: KeyState::Unsupported("security keys need a hardware token".into()),
    };
    let identities = plan(vec![locked, token], Vec::new(), false);
    assert!(identities.credentials.is_empty());
    assert_eq!(identities.locked, [PathBuf::from("/keys/locked")]);
    assert_eq!(identities.unsupported.len(), 1);
}

#[test]
fn locked_file_held_by_agent_is_used_through_agent() {
    let locked = KeyFile {
        path: PathBuf::from("/keys/locked"),
        public: Some(private(3).public_key().clone()),
        state: KeyState::Locked,
    };
    let identities = plan(
        vec![locked],
        vec![(private(3).public_key().clone(), String::new())],
        true,
    );
    assert_eq!(identities.credentials.len(), 1);
    assert!(identities.locked.is_empty());
    assert!(
        identities.credentials[0]
            .describe()
            .starts_with("agent SHA256:")
    );
}

#[cfg(unix)]
#[test]
fn passphrase_file_must_be_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pass");
    std::fs::write(&path, "secret words\nignored\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let error = read_passphrase_file(&path, dir.path()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::GitAuth);
    assert!(!error.data().fix.is_empty());
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(
        read_passphrase_file(&path, dir.path()).unwrap(),
        "secret words"
    );
}

#[test]
fn missing_passphrase_file_is_an_auth_error() {
    let dir = tempfile::tempdir().unwrap();
    let error = read_passphrase_file(&dir.path().join("absent"), dir.path()).unwrap_err();
    assert_eq!(error.data().problem.as_deref(), Some("passphrase_file"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
