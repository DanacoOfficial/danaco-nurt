// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git-ops::push::tests
// Responsibility:   Tests of push.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use nurt_git_transport::send_pack::testing::{Fixture, RecordingTx, ScriptHost};

/// Covers the case: update without a line in the report is an error.
#[test]
fn update_without_a_line_in_the_report_is_an_error() {
    let update = |name: &str| RefUpdate {
        local_ref: None,
        remote_ref: name.to_owned(),
        tracking_ref: None,
        old: None,
        new: None,
        status: GitRefStatus::New,
        reason: None,
    };
    let mut updates = vec![update("refs/heads/a"), update("refs/heads/b")];
    let report = PushReport {
        unpack_error: None,
        refs: vec![nurt_git_transport::send_pack::RefReport {
            name: "refs/heads/a".into(),
            status: RefStatus::Ok,
            updated_name: None,
            old: None,
            new: None,
            forced: false,
        }],
    };
    merge_report(&mut updates, Some(&report));
    assert_eq!(updates[0].status, GitRefStatus::New);
    assert_eq!(updates[1].status, GitRefStatus::Error);
    assert_eq!(updates[1].reason.as_deref(), Some(NOT_REPORTED));
}

/// Plans the push of the request.
fn plan_push(path: &Path, request: &PushRequest) -> Result<PlannedPush> {
    super::plan_push(path, request, &NetworkOptions::default())
}

/// Builds the identity of the pusher for the tests.
fn identity() -> Identity {
    Identity {
        name: "Pusher".into(),
        email: "pusher@example.com".into(),
        seconds: 1_700_000_500,
        offset: 3600,
    }
}

/// Builds the fixture linked to the remote.
fn linked(remote: &Fixture) -> Fixture {
    let local = Fixture::new();
    local.config(&format!(
        "[remote \"origin\"]\n\turl = {}\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n",
        remote.root().display().to_string().replace('\\', "/")
    ));
    local
}

/// Runs the push of the request and returns the result and the transaction.
fn run(local: &Fixture, request: &PushRequest) -> (Result<PushOutcome>, RecordingTx) {
    let host = ScriptHost::default();
    let cancel = CancelToken::new();
    let context = PushContext {
        identity: identity(),
        host: Some(&host),
        cancel: &cancel,
    };
    let mut tx = RecordingTx::new();
    let outcome =
        plan_push(local.root(), request).and_then(|planned| planned.apply(&mut tx, &context));
    (outcome, tx)
}

/// Pushes the request and expects success.
fn push(local: &Fixture, request: &PushRequest) -> (PushOutcome, RecordingTx) {
    let (outcome, tx) = run(local, request);
    (outcome.unwrap(), tx)
}

/// Returns the statuses of the updates of the outcome.
fn status(outcome: &PushOutcome) -> Vec<(String, GitRefStatus, Option<String>)> {
    outcome
        .updates
        .iter()
        .map(|update| {
            (
                update.remote_ref.clone(),
                update.status,
                update.reason.clone(),
            )
        })
        .collect()
}

/// Builds the expected status of the update.
fn one(
    name: &str,
    status: GitRefStatus,
    reason: Option<&str>,
) -> Vec<(String, GitRefStatus, Option<String>)> {
    vec![(name.to_owned(), status, reason.map(str::to_owned))]
}

/// Covers the case: pushes a new branch moves the tracking ref and undoes both.
#[test]
fn pushes_a_new_branch_moves_the_tracking_ref_and_undoes_both() {
    let remote = Fixture::bare();
    let local = linked(&remote);
    let tip = local.commit("main", &[("a.txt", "one\n")], &[]);
    let (outcome, mut tx) = push(&local, &PushRequest::new("main"));
    assert_eq!(
        status(&outcome),
        one("refs/heads/main", GitRefStatus::New, None)
    );
    assert_eq!(outcome.objects, 3);
    assert_eq!(remote.ref_value("refs/heads/main"), Some(tip));
    assert_eq!(local.ref_value("refs/remotes/origin/main"), Some(tip));
    let log =
        std::fs::read_to_string(local.git_dir().join("logs/refs/remotes/origin/main")).unwrap();
    assert!(log.ends_with("Pusher <pusher@example.com> 1700000500 +0100\tupdate by push\n"));
    assert_eq!(tx.exempt.len(), 1);
    assert!(outcome.check().is_ok());
    assert!(!outcome.changed_files.is_empty());
    tx.undo();
    assert_eq!(remote.ref_value("refs/heads/main"), None);
    assert_eq!(local.ref_value("refs/remotes/origin/main"), None);
}

/// Covers the case: fast forwards and reports up to date.
#[test]
fn fast_forwards_and_reports_up_to_date() {
    let remote = Fixture::bare();
    let local = linked(&remote);
    let base = local.commit("main", &[("a.txt", "one\n")], &[]);
    push(&local, &PushRequest::new("main"));
    let next = local.commit("main", &[("a.txt", "two\n")], &[base]);
    let (outcome, _) = push(&local, &PushRequest::new("main"));
    assert_eq!(
        status(&outcome),
        one("refs/heads/main", GitRefStatus::Updated, None)
    );
    assert_eq!(outcome.objects, 3);
    assert_eq!(remote.ref_value("refs/heads/main"), Some(next));
    let (outcome, tx) = push(&local, &PushRequest::new("main"));
    assert_eq!(
        status(&outcome),
        one("refs/heads/main", GitRefStatus::UpToDate, None)
    );
    assert_eq!(outcome.state(), GitEffectState::UpToDate);
    assert!(tx.targets().is_empty());
}

/// Covers the case: writes tracking refs and upstream to the common directory of a linked worktree.
#[test]
fn writes_tracking_refs_and_upstream_to_the_common_directory_of_a_linked_worktree() {
    let remote = Fixture::bare();
    let local = linked(&remote);
    let tip = local.commit("main", &[("a.txt", "one\n")], &[]);
    let admin = local.git_dir().join("worktrees").join("wt");
    let work = local.root().with_file_name("wt");
    std::fs::create_dir_all(&admin).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();
    std::fs::write(
        admin.join("gitdir"),
        format!("{}\n", work.join(".git").display()),
    )
    .unwrap();
    std::fs::write(admin.join("commondir"), "../..\n").unwrap();
    std::fs::write(admin.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    let mut request = PushRequest::new("main");
    request.set_upstream = true;
    let host = ScriptHost::default();
    let cancel = CancelToken::new();
    let context = PushContext {
        identity: identity(),
        host: Some(&host),
        cancel: &cancel,
    };
    let mut tx = RecordingTx::new();
    let outcome = plan_push(&work, &request)
        .and_then(|planned| planned.apply(&mut tx, &context))
        .unwrap();
    assert_eq!(remote.ref_value("refs/heads/main"), Some(tip));
    assert_eq!(local.ref_value("refs/remotes/origin/main"), Some(tip));
    assert_eq!(outcome.upstream.as_deref(), Some("origin/main"));
    assert!(!admin.join("refs").exists());
    assert!(!admin.join("config").exists());
    let config = std::fs::read_to_string(local.git_dir().join("config")).unwrap();
    assert!(config.contains("[branch \"main\"]"));
}

/// Covers the case: rejects fetch first and non fast forward.
#[test]
fn rejects_fetch_first_and_non_fast_forward() {
    let remote = Fixture::bare();
    let local = linked(&remote);
    let unknown = remote.commit("main", &[("r.txt", "remote\n")], &[]);
    local.commit("main", &[("a.txt", "one\n")], &[]);
    let (outcome, _) = push(&local, &PushRequest::new("main"));
    assert_eq!(
        status(&outcome),
        one(
            "refs/heads/main",
            GitRefStatus::Rejected,
            Some("fetch_first")
        )
    );
    let error = outcome.check().unwrap_err();
    assert_eq!(error.code(), ErrorCode::GitPushRejected);
    assert!(error.fix.iter().any(|fix| fix.starts_with("git.pull")));
    assert_eq!(remote.ref_value("refs/heads/main"), Some(unknown));

    let other = Fixture::bare();
    let local = linked(&other);
    local.commit("main", &[("a.txt", "one\n")], &[]);
    push(&local, &PushRequest::new("main"));
    local.commit("main", &[("b.txt", "unrelated\n")], &[]);
    let (outcome, _) = push(&local, &PushRequest::new("main"));
    assert_eq!(
        status(&outcome),
        one(
            "refs/heads/main",
            GitRefStatus::Rejected,
            Some("non_fast_forward")
        )
    );
}

/// Covers the case: forces updates with yes and with a valid lease.
#[test]
fn forces_updates_with_yes_and_with_a_valid_lease() {
    let remote = Fixture::bare();
    let local = linked(&remote);
    local.commit("main", &[("a.txt", "one\n")], &[]);
    push(&local, &PushRequest::new("main"));
    let rewritten = local.commit("main", &[("b.txt", "unrelated\n")], &[]);
    let lease = PushRequest {
        force: ForceMode::Lease,
        ..PushRequest::new("main")
    };
    let (outcome, mut tx) = push(&local, &lease);
    assert_eq!(
        status(&outcome),
        one("refs/heads/main", GitRefStatus::Forced, None)
    );
    let codes: Vec<Notable> = outcome.notable().iter().map(|entry| entry.code).collect();
    assert_eq!(codes, [Notable::ForcePush, Notable::HistoryRewritten]);
    assert_eq!(remote.ref_value("refs/heads/main"), Some(rewritten));
    tx.undo();
    let forced = PushRequest {
        force: ForceMode::Yes,
        ..PushRequest::new("main")
    };
    let (outcome, _) = push(&local, &forced);
    assert_eq!(
        status(&outcome),
        one("refs/heads/main", GitRefStatus::Forced, None)
    );
    assert_eq!(outcome.state(), GitEffectState::Completed);
}

/// Covers the case: rejects a stale lease.
#[test]
fn rejects_a_stale_lease() {
    let remote = Fixture::bare();
    let local = linked(&remote);
    let base = local.commit("main", &[("a.txt", "one\n")], &[]);
    push(&local, &PushRequest::new("main"));
    let rewritten = local.commit("main", &[("b.txt", "unrelated\n")], &[]);
    local.set_ref("refs/remotes/origin/main", rewritten);
    let lease = PushRequest {
        force: ForceMode::Lease,
        ..PushRequest::new("main")
    };
    let (outcome, _) = push(&local, &lease);
    assert_eq!(
        status(&outcome),
        one(
            "refs/heads/main",
            GitRefStatus::Rejected,
            Some("stale_info")
        )
    );
    assert!(!outcome.check().unwrap_err().next_steps.is_empty());
    let explicit = PushRequest {
        force_with_lease: Some(base.to_string()),
        ..PushRequest::new("main")
    };
    let (outcome, _) = push(&local, &explicit);
    assert_eq!(
        status(&outcome),
        one("refs/heads/main", GitRefStatus::Forced, None)
    );
}

/// Covers the case: deletes a remote branch and its tracking ref.
#[test]
fn deletes_a_remote_branch_and_its_tracking_ref() {
    let remote = Fixture::bare();
    let local = linked(&remote);
    let tip = local.commit("topic", &[("a.txt", "one\n")], &[]);
    push(&local, &PushRequest::new("topic"));
    assert_eq!(local.ref_value("refs/remotes/origin/topic"), Some(tip));
    let delete = PushRequest {
        delete: true,
        ..PushRequest::new("topic")
    };
    let (outcome, mut tx) = push(&local, &delete);
    assert_eq!(
        status(&outcome),
        one("refs/heads/topic", GitRefStatus::Deleted, None)
    );
    assert_eq!(remote.ref_value("refs/heads/topic"), None);
    assert_eq!(local.ref_value("refs/remotes/origin/topic"), None);
    tx.undo();
    assert_eq!(remote.ref_value("refs/heads/topic"), Some(tip));
    assert_eq!(local.ref_value("refs/remotes/origin/topic"), Some(tip));
    let (outcome, _) = push(&local, &PushRequest::new(":refs/heads/missing"));
    assert_eq!(
        status(&outcome),
        one(
            "refs/heads/missing",
            GitRefStatus::Error,
            Some(REMOTE_REF_MISSING)
        )
    );
    assert_eq!(
        outcome.check().unwrap_err().problem.as_deref(),
        Some(REMOTE_REF_MISSING)
    );
}

/// Covers the case: pushes tags and rejects a moved tag.
#[test]
fn pushes_tags_and_rejects_a_moved_tag() {
    let remote = Fixture::bare();
    let local = linked(&remote);
    let base = local.commit("main", &[("a.txt", "one\n")], &[]);
    let tag = local.tag("v1", base);
    let tags = PushRequest {
        tags: true,
        ..PushRequest::new("main")
    };
    let (outcome, _) = push(&local, &tags);
    assert_eq!(outcome.updates[1].remote_ref, "refs/tags/v1");
    assert_eq!(outcome.updates[1].status, GitRefStatus::New);
    assert_eq!(remote.ref_value("refs/tags/v1"), Some(tag));
    let next = local.commit("main", &[("a.txt", "two\n")], &[base]);
    local.set_ref("refs/tags/v1", next);
    let (outcome, _) = push(&local, &tags);
    assert_eq!(outcome.updates[0].status, GitRefStatus::Updated);
    assert_eq!(outcome.updates[1].reason.as_deref(), Some("already_exists"));
    assert_eq!(outcome.state(), GitEffectState::Stopped);
    assert!(outcome.check().is_ok(), "the branch was updated");
    let atomic = PushRequest {
        atomic: true,
        ..tags.clone()
    };
    local.commit("main", &[("a.txt", "three\n")], &[next]);
    let (outcome, _) = push(&local, &atomic);
    assert_eq!(outcome.updates[0].reason.as_deref(), Some("atomic_failed"));
    assert_eq!(remote.ref_value("refs/heads/main"), Some(next));
}

/// Covers the case: sets the upstream and restores the configuration on undo.
#[test]
fn sets_the_upstream_and_restores_the_configuration_on_undo() {
    let remote = Fixture::bare();
    let local = linked(&remote);
    local.commit("main", &[("a.txt", "one\n")], &[]);
    let before = std::fs::read(local.git_dir().join("config")).unwrap();
    let request = PushRequest {
        set_upstream: true,
        ..PushRequest::new("HEAD")
    };
    let (outcome, mut tx) = push(&local, &request);
    assert_eq!(outcome.upstream.as_deref(), Some("origin/main"));
    let config = std::fs::read_to_string(local.git_dir().join("config")).unwrap();
    assert!(
        config.ends_with("[branch \"main\"]\n\tremote = origin\n\tmerge = refs/heads/main\n")
    );
    assert!(
        outcome
            .notable()
            .iter()
            .any(|entry| entry.code == Notable::UpstreamSet)
    );
    tx.undo();
    assert_eq!(
        std::fs::read(local.git_dir().join("config")).unwrap(),
        before
    );
}

/// Covers the case: reports the checked out branch of a non bare remote.
#[test]
fn reports_the_checked_out_branch_of_a_non_bare_remote() {
    let remote = Fixture::new();
    let local = linked(&remote);
    local.commit("main", &[("a.txt", "one\n")], &[]);
    let (outcome, _) = push(&local, &PushRequest::new("main"));
    assert_eq!(
        status(&outcome),
        one(
            "refs/heads/main",
            GitRefStatus::Rejected,
            Some("checked_out")
        )
    );
    assert!(
        outcome
            .remote_messages
            .iter()
            .any(|line| line.contains("refusing to update checked out branch"))
    );
    assert_eq!(
        outcome.check().unwrap_err().problem.as_deref(),
        Some("checked_out")
    );
}

/// Covers the case: runs the pre push hook and skips it when disabled.
#[cfg(unix)]
#[test]
fn runs_the_pre_push_hook_and_skips_it_when_disabled() {
    let remote = Fixture::bare();
    let local = linked(&remote);
    let tip = local.commit("main", &[("a.txt", "one\n")], &[]);
    local.hook(
        "pre-push",
        "#!/bin/sh\ncat > pre-push.in\necho \"$1\" >> pre-push.in\nexit 1\n",
    );
    let (outcome, _) = run(&local, &PushRequest::new("main"));
    assert_eq!(outcome.unwrap_err().code(), ErrorCode::GitHook);
    let input = std::fs::read_to_string(local.root().join("pre-push.in")).unwrap();
    let zero = "0".repeat(40);
    assert_eq!(
        input,
        format!("refs/heads/main {tip} refs/heads/main {zero}\norigin\n")
    );
    assert_eq!(remote.ref_value("refs/heads/main"), None);
    let request = PushRequest {
        hooks: false,
        ..PushRequest::new("main")
    };
    let (outcome, _) = push(&local, &request);
    assert!(outcome.hooks_skipped);
    assert_eq!(remote.ref_value("refs/heads/main"), Some(tip));
}

/// Covers the case: resolves refspecs and reports bad input.
#[test]
fn resolves_refspecs_and_reports_bad_input() {
    let remote = Fixture::bare();
    let local = linked(&remote);
    let tip = local.commit("main", &[("a.txt", "one\n")], &[]);
    let (outcome, _) = push(&local, &PushRequest::new("main:other"));
    assert_eq!(
        status(&outcome),
        one("refs/heads/other", GitRefStatus::New, None)
    );
    assert_eq!(
        outcome.updates[0].tracking_ref.as_deref(),
        Some("refs/remotes/origin/other")
    );
    let (outcome, _) = push(&local, &PushRequest::new(format!("+{tip}:refs/heads/raw")));
    assert_eq!(outcome.updates[0].local_ref, None);
    assert_eq!(remote.ref_value("refs/heads/raw"), Some(tip));
    let planned = plan_push(local.root(), &PushRequest::new("main")).unwrap();
    assert_eq!(planned.updates()[0].status, GitRefStatus::New);
    assert!(planned.preview().records(EffectStatus::Planned).len() == 2);
    for (branch, code) in [
        ("nonexistent", ErrorCode::GitRevision),
        (&*tip.to_string(), ErrorCode::GitRevision),
        ("", ErrorCode::GitRef),
        ("main:bad..name", ErrorCode::GitRef),
    ] {
        let error = plan_push(local.root(), &PushRequest::new(branch)).unwrap_err();
        assert_eq!(error.code(), code, "{branch}");
    }
    let delete = PushRequest {
        delete: true,
        ..PushRequest::new("a:b")
    };
    assert_eq!(
        plan_push(local.root(), &delete).unwrap_err().code(),
        ErrorCode::GitRef
    );
}

/// Covers the case: reports unknown remotes and unsupported transports.
#[test]
fn reports_unknown_remotes_and_unsupported_transports() {
    let remote = Fixture::bare();
    let local = linked(&remote);
    local.commit("main", &[("a.txt", "one\n")], &[]);
    local.config("[remote \"web\"]\n\turl = git://example.com/r.git\n");
    let error = plan_push(
        local.root(),
        &PushRequest {
            remote: "web".to_owned(),
            ..PushRequest::new("main")
        },
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::GitUnsupported);
    let error = plan_push(
        local.root(),
        &PushRequest {
            remote: "nowhere".to_owned(),
            ..PushRequest::new("main")
        },
    )
    .unwrap_err();
    assert_eq!(error.problem.as_deref(), Some("unknown_remote"));
    let missing = local.root().join("missing.git").display().to_string();
    let error = plan_push(
        local.root(),
        &PushRequest {
            remote: missing,
            ..PushRequest::new("main")
        },
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::GitNotRepository);
    let error = plan_push(
        &tempfile::tempdir().unwrap().path().join("no-repository"),
        &PushRequest::new("main"),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::GitNotRepository);
    let direct = PushRequest {
        remote: remote.root().display().to_string(),
        ..PushRequest::new("main")
    };
    let (outcome, _) = push(&local, &direct);
    assert_eq!(outcome.updates[0].tracking_ref, None);
    assert_eq!(outcome.updates[0].status, GitRefStatus::New);
}

/// Covers the case: edits the upstream configuration like git config.
#[test]
fn edits_the_upstream_configuration_like_git_config() {
    let appended = set_upstream_config(
        b"[core]\n\tbare = false",
        "main",
        "origin",
        "refs/heads/main",
    );
    assert_eq!(
        appended,
        b"[core]\n\tbare = false\n[branch \"main\"]\n\tremote = origin\n\tmerge = refs/heads/main\n"
    );
    let existing = b"[branch \"main\"]\n\tmerge = refs/heads/old\n\trebase = true\n[core]\n\tbare = false\n";
    let replaced = set_upstream_config(existing, "main", "my remote", "refs/heads/main");
    assert_eq!(
        String::from_utf8(replaced).unwrap(),
        "[branch \"main\"]\n\tmerge = refs/heads/main\n\trebase = true\n\tremote = \"my remote\"\n[core]\n\tbare = false\n"
    );
}

/// Covers the case: escapes quotes in the branch section name.
#[test]
fn escapes_quotes_in_the_branch_section_name() {
    let injected = "a\"]pushRemote=https://h/r.git";
    let text = set_upstream_config(b"", injected, "origin", "refs/heads/a");
    let text = String::from_utf8(text).unwrap();
    assert!(text.starts_with("[branch \"a\\\"]pushRemote=https://h/r.git\"]\n"));
    let again = set_upstream_config(text.as_bytes(), injected, "other", "refs/heads/a");
    assert_eq!(
        String::from_utf8(again).unwrap().matches("[branch").count(),
        1
    );
    assert_eq!(escape_subsection("a\\b"), "a\\\\b");
}

/// Covers the case: keeps credentials of an address out of the remote name.
#[test]
fn keeps_credentials_of_an_address_out_of_the_remote_name() {
    let dir = tempfile::tempdir().unwrap();
    let repo = nurt_git::testutil::init_isolated(dir.path()).unwrap();
    let address = "https://user:secret@127.0.0.1:1/r.git";
    let remote = resolve_remote(&repo, dir.path(), address).unwrap();
    assert_eq!(remote.name, "https://127.0.0.1:1/r.git");
    assert!(!format!("{remote:?}").contains("secret"));
}

/// Covers the case: rejects set upstream with an address holding credentials.
#[test]
fn rejects_set_upstream_with_an_address_holding_credentials() {
    let dir = tempfile::tempdir().unwrap();
    let mut request = PushRequest::new("main");
    request.remote = "https://user:secret@127.0.0.1:1/r.git".to_owned();
    request.set_upstream = true;
    let error = plan_push(dir.path(), &request).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    assert!(!error.message.contains("secret"));
}

/// Covers the case: redacts credentials in debug output of remote types.
#[test]
fn redacts_credentials_in_debug_output_of_remote_types() {
    let address = "https://user:secret@example.com/r.git";
    let remote = Remote {
        name: redact_url(address),
        url: address.to_owned(),
        target: Target::Network(address.to_owned()),
        fetch: Vec::new(),
    };
    let text = format!("{remote:?}");
    assert!(!text.contains("secret"));
    assert!(text.contains("https://example.com/r.git"));
}

/// Covers the case: maps remote references to tracking references.
#[test]
fn maps_remote_references_to_tracking_references() {
    let fetch = vec![
        "+refs/heads/*:refs/remotes/origin/*".to_owned(),
        "refs/notes/commits:refs/notes/origin".to_owned(),
        "invalid".to_owned(),
    ];
    assert_eq!(
        tracking_name(&fetch, "refs/heads/a/b").as_deref(),
        Some("refs/remotes/origin/a/b")
    );
    assert_eq!(
        tracking_name(&fetch, "refs/notes/commits").as_deref(),
        Some("refs/notes/origin")
    );
    assert_eq!(tracking_name(&fetch, "refs/tags/v1"), None);
}

/// Covers the case: parses force modes.
#[test]
fn parses_force_modes() {
    assert_eq!(
        ForceMode::from_value(Some(&Value::Bool(true))).unwrap(),
        ForceMode::Lease
    );
    assert_eq!(
        ForceMode::from_value(Some(&Value::Bool(false))).unwrap(),
        ForceMode::No
    );
    assert_eq!(ForceMode::from_value(None).unwrap(), ForceMode::No);
    assert_eq!(
        ForceMode::from_value(Some(&Value::Enum("yes".into()))).unwrap(),
        ForceMode::Yes
    );
    assert_eq!(ForceMode::Yes.as_str(), "yes");
    assert_eq!(ForceMode::Lease.as_str(), "lease");
    for value in [Value::Int(1), Value::Text("always".into())] {
        assert_eq!(
            ForceMode::from_value(Some(&value)).unwrap_err().code(),
            ErrorCode::UnknownValue
        );
    }
}

/// Covers the case: an explicit lease applies to the pushed branch only.
#[test]
fn an_explicit_lease_applies_to_the_pushed_branch_only() {
    let remote = Fixture::bare();
    let local = linked(&remote);
    let base = local.commit("main", &[("a.txt", "one\n")], &[]);
    push(&local, &PushRequest::new("main"));
    local.tag("v1", base);
    let request = PushRequest {
        tags: true,
        force_with_lease: Some(base.to_string()),
        ..PushRequest::new("main")
    };
    let (outcome, _) = push(&local, &request);
    assert_eq!(outcome.updates[0].status, GitRefStatus::UpToDate);
    assert_eq!(outcome.updates[1].remote_ref, "refs/tags/v1");
    assert_eq!(outcome.updates[1].status, GitRefStatus::New);
    assert!(remote.ref_value("refs/tags/v1").is_some());
}

/// Covers the case: the retry call keeps every parameter that changes the push.
#[test]
fn the_retry_call_keeps_every_parameter_that_changes_the_push() {
    let request = PushRequest {
        remote: "https://user:secret@example.com/r.git".to_owned(),
        force: ForceMode::Lease,
        force_with_lease: Some("abc".to_owned()),
        tags: true,
        delete: true,
        ..PushRequest::new("topic")
    };
    assert_eq!(
        retry_command(Path::new("/home/user/repo"), &request),
        "git.push \"/home/user/repo\" remote: \"https://example.com/r.git\" branch: \"topic\" force: lease force_with_lease: \"abc\" tags: true delete: true"
    );
    assert_eq!(
        retry_command(Path::new("/home/user/repo"), &PushRequest::new("main")),
        "git.push \"/home/user/repo\" remote: \"origin\" branch: \"main\""
    );
}

/// Covers the case: the stage gives the accepted host key to the ssh settings.
#[test]
fn the_stage_gives_the_accepted_host_key_to_the_ssh_settings() {
    use nurt_contracts::stage::ArgValue;
    let remote = Fixture::bare();
    let local = linked(&remote);
    local.commit("main", &[("a.txt", "one\n")], &[]);
    let arguments = BoundArgs::new(COMMAND)
        .with(
            "repo",
            ArgValue::Value(Value::Path(local.root().display().to_string())),
            false,
        )
        .with(
            "branch",
            ArgValue::Value(Value::Text("main".to_owned())),
            false,
        )
        .with(
            "accept_host_key",
            ArgValue::Value(Value::Text("SHA256:AAAA".to_owned())),
            false,
        );
    let ctx = nurt_git::testutil::test_ctx();
    let mut plan = PushCommand
        .plan(&arguments, StageInput::none(), &ctx)
        .unwrap();
    let planned = plan.take_state::<PlannedPush>().unwrap();
    let ssh = planned.network.ssh.unwrap();
    assert_eq!(ssh.accept_host_key.as_deref(), Some("SHA256:AAAA"));
    assert!(ssh.retry_command.unwrap().starts_with("git.push \""));
}

/// Covers the case: describes the stage.
#[test]
fn describes_the_stage() {
    let descriptor = PushCommand.descriptor();
    assert_eq!(descriptor.command, "git.push");
    assert!(PushCommand.as_effect().is_some());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
