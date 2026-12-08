// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/src/elevation_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (elevation_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn configured_backends_replace_the_default_order() {
    let mut config = PrivilegeConfig::default();
    assert_eq!(
        backends_of(&config, System::Windows).unwrap(),
        vec![Backend::SelfProcess, Backend::Broker]
    );
    config.backends = Some(vec!["doas".to_owned(), "self".to_owned()]);
    assert_eq!(
        backends_of(&config, System::Linux).unwrap(),
        vec![Backend::Doas, Backend::SelfProcess]
    );
    config.backends = Some(vec!["su".to_owned()]);
    assert_eq!(
        backends_of(&config, System::Linux).unwrap_err().code(),
        ErrorCode::Arg
    );
}

#[test]
fn refusal_error_lists_every_backend_and_the_way_forward() {
    let error = refused_error(
        &[
            (Backend::SelfProcess, Refusal::NotAdministrator),
            (Backend::Broker, Refusal::NotInstalled),
            (Backend::Sudo, Refusal::PasswordRequired),
        ],
        None,
    );
    assert_eq!(error.code(), ErrorCode::Privilege);
    let detail = error.details.get("backend").cloned().unwrap();
    assert_eq!(
        detail,
        json!([
            {"backend": "self", "result": "not_administrator"},
            {"backend": "broker", "result": "not_installed"},
            {"backend": "sudo", "result": "password_required"},
        ])
    );
    assert!(
        error
            .next_steps
            .iter()
            .any(|step| step.contains("NOPASSWD"))
    );
}

#[test]
fn disabled_error_names_the_reason() {
    let error = disabled_error();
    assert_eq!(error.code(), ErrorCode::Privilege);
    assert_eq!(
        error.details.get("reason"),
        Some(&json!(DISABLED_BY_CONFIGURATION))
    );
    assert!(!error.next_steps.is_empty());
}

#[cfg(unix)]
#[test]
fn an_owner_must_own_its_state_directory_and_match_the_backend() {
    let dir = tempfile::tempdir().unwrap();
    let uid = std::os::unix::fs::MetadataExt::uid(&std::fs::metadata(dir.path()).unwrap());
    let owner = ElevatedOwner {
        uid,
        gid: uid,
        state_dir: dir.path().to_string_lossy().into_owned(),
        backend: "sudo".to_owned(),
    };
    assert!(verify_owner(&owner, None).is_ok());
    assert!(verify_owner(&owner, Some(uid)).is_ok());
    assert!(verify_owner(&owner, Some(uid + 1)).is_err());
    let other = ElevatedOwner {
        uid: uid + 1,
        ..owner.clone()
    };
    assert!(verify_owner(&other, None).is_err());
    let relative = ElevatedOwner {
        state_dir: "state".to_owned(),
        ..owner.clone()
    };
    assert!(verify_owner(&relative, None).is_err());
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(dir.path(), &link).unwrap();
    let linked = ElevatedOwner {
        state_dir: link.to_string_lossy().into_owned(),
        ..owner
    };
    assert!(verify_owner(&linked, None).is_err(), "a link is refused");
}

#[test]
fn a_bare_request_and_an_envelope_are_both_read() {
    let request = "{\"nurt\":\"1.0\",\"program\":\"find \\\"/\\\"\"}";
    let bare = parse_envelope(request.as_bytes()).unwrap();
    assert!(bare.owner.is_none());
    let wrapped = format!(
        "{{\"nurt_elevated\":\"nurt-elevated/1\",\"owner\":{{\"uid\":1000,\"gid\":1000,\"state_dir\":\"/home/user/.local/state/nurt\",\"backend\":\"sudo\"}},\"request\":{request}}}"
    );
    let envelope = parse_envelope(wrapped.as_bytes()).unwrap();
    assert_eq!(envelope.owner.unwrap().uid, 1000);
    assert_eq!(envelope.request, bare.request);
    assert!(parse_envelope(b"nonsense").is_err());
}

#[test]
fn mark_stamps_the_report() {
    let mark = Mark {
        backend: Backend::Sudo,
        as_user: Some("deploy".to_owned()),
        reason: Some(REASON_AUTO),
    };
    let mut report = Report::new(nurt_contracts::report::ReportStatus::Ok, "write");
    mark.apply(&mut report);
    assert!(report.elevated);
    assert_eq!(report.backend.as_deref(), Some("sudo"));
    assert_eq!(report.as_user.as_deref(), Some("deploy"));
    assert_eq!(
        report.elevation_reason.as_deref(),
        Some("permission_denied")
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
