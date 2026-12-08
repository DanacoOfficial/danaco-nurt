// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git/src/revwalk/record_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (record_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::revwalk::changes::{Detect, tree_changes};
use crate::revwalk::fixture::Fixture;
use nurt_contracts::record::GitFileState;
use std::collections::BTreeSet;

fn all() -> FieldDemand {
    FieldDemand::All
}

#[test]
fn builds_commit_records_with_subject_and_trailers() {
    let mut fixture = Fixture::new();
    let id = fixture.commit(
            "feat: add parser\n\nLonger body.\n\nSigned-off-by: A <a@example.com>\nSigned-off-by: B <b@example.com>\n",
            &[("a.txt", Some("a\n"))],
        );
    fixture.tag("v1", id);
    let repo = fixture.open();
    let records = CommitRecords::new(&repo, &all());
    let record = records.commit(id).unwrap();
    assert_eq!(record.id, id.to_string());
    assert_eq!(record.subject, "feat: add parser");
    assert!(record.message.ends_with("B <b@example.com>"));
    assert_eq!(record.author, "Author");
    assert_eq!(record.author_email.as_deref(), Some("author@example.com"));
    assert!(record.parents.is_empty());
    assert_eq!(record.time, instant(fixture.time_of(id)));
    let trailers = record.trailers.unwrap();
    assert_eq!(
        trailers["Signed-off-by"],
        "A <a@example.com>\nB <b@example.com>"
    );
    assert_eq!(record.refs.unwrap(), ["HEAD -> main", "tag: v1"]);
    assert!(record.signature.is_none());
}

#[test]
fn maps_identities_through_mailmap() {
    let mut fixture = Fixture::new();
    fixture.write_file(
        ".mailmap",
        "Proper Name <proper@example.com> <author@example.com>\n",
    );
    let id = fixture.commit("first", &[("a.txt", Some("a\n"))]);
    let repo = fixture.open();
    let records = CommitRecords::new(&repo, &all());
    let record = records.commit(id).unwrap();
    assert_eq!(record.author, "Proper Name");
    assert_eq!(record.author_email.as_deref(), Some("proper@example.com"));
    assert_eq!(records.author(id).unwrap().name, "Proper Name");
}

/// A commit signed with an SSH key, as `git commit -S` writes it.
const SIGNED_COMMIT: &str = "tree 08585692ce06452da6f82ae66b90d98b55536fca
author Tester <tester@example.test> 1767225600 +0000
committer Tester <tester@example.test> 1767225600 +0000
gpgsig -----BEGIN SSH SIGNATURE-----
 U1NIU0lHAAAAAQAAADMAAAALc3NoLWVkMjU1MTkAAAAg6kpsY+KcUgq+9VB7Ey7F+ZVHdq
 6+vnuSQh7qaRRG0iwAAAADZ2l0AAAAAAAAAAZzaGE1MTIAAABTAAAAC3NzaC1lZDI1NTE5
 AAAAQEApspBvUHXfArdtPu/9u4OCqb0TgwpRINAzTAJ1YG2KrMBjaOgGghYnKkeKoENnye
 F4XiKcKSFJrlSKMn1QzAg=
 -----END SSH SIGNATURE-----

signed commit
";

const SIGNING_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOpKbGPinFIKvvVQexMuxfmVR3auvr57kkIe6mkURtIs";

const SIGNING_FINGERPRINT: &str = "SHA256:z/fSv0Z0RZS+Lccbc6ZoOWwt/fbj1VFJGSBKQbo4icE";

fn signature_demand() -> FieldDemand {
    FieldDemand::Only(BTreeSet::from(["signature".to_owned()]))
}

/// Verified signature of `commit` in a repository that trusts the key
/// of the fixture when `trusted`.
fn verified(commit: &str, trusted: bool) -> CommitSignature {
    let mut fixture = Fixture::new();
    let id = fixture.commit_object(commit.as_bytes());
    if trusted {
        let signers = fixture.path("allowed_signers");
        std::fs::write(&signers, format!("tester@example.test {SIGNING_KEY}\n")).unwrap();
        let config = std::path::Path::new(&fixture.root()).join(".git/config");
        let mut text = std::fs::read_to_string(&config).unwrap();
        text.push_str(&format!(
            "[gpg \"ssh\"]\n\tallowedSignersFile = {signers}\n"
        ));
        std::fs::write(&config, text).unwrap();
    }
    let repo = fixture.open();
    let records = CommitRecords::new(&repo, &signature_demand());
    records.commit(id).unwrap().signature.unwrap()
}

#[test]
fn reports_a_good_signature_of_a_trusted_key() {
    let signature = verified(SIGNED_COMMIT, true);
    assert_eq!(signature.status, SignatureStatus::Good);
    assert_eq!(signature.format, Some(SignatureFormat::Ssh));
    assert_eq!(signature.key.as_deref(), Some(SIGNING_FINGERPRINT));
}

#[test]
fn reports_an_unknown_key_without_allowed_signers() {
    let signature = verified(SIGNED_COMMIT, false);
    assert_eq!(signature.status, SignatureStatus::UnknownKey);
    assert_eq!(signature.format, Some(SignatureFormat::Ssh));
}

#[test]
fn reports_a_bad_signature_of_an_altered_commit() {
    let altered = SIGNED_COMMIT.replace("signed commit", "altered commit");
    let signature = verified(&altered, true);
    assert_eq!(signature.status, SignatureStatus::Bad);
    assert_eq!(signature.format, Some(SignatureFormat::Ssh));
}

#[test]
fn reports_an_unparsable_signature_as_bad() {
    let start = SIGNED_COMMIT.find(" U1NIU0lH").unwrap();
    let end = SIGNED_COMMIT.find(" -----END").unwrap();
    let malformed = format!("{} abc\n{}", &SIGNED_COMMIT[..start], &SIGNED_COMMIT[end..]);
    let signature = verified(&malformed, true);
    assert_eq!(signature.status, SignatureStatus::Bad);
    assert_eq!(signature.format, Some(SignatureFormat::Ssh));
}

#[test]
fn reports_signature_only_when_asked_for() {
    let mut fixture = Fixture::new();
    let plain = fixture.commit("plain", &[("a", Some("a\n"))]);
    let repo = fixture.open();
    let records = CommitRecords::new(&repo, &signature_demand());
    let record = records.commit(plain).unwrap();
    assert_eq!(record.signature.unwrap().status, SignatureStatus::None);
    assert!(record.refs.is_none());
    assert!(
        CommitRecords::new(&repo, &all())
            .commit(plain)
            .unwrap()
            .signature
            .is_none()
    );
    assert_eq!(
        signature_format(b"-----BEGIN PGP SIGNATURE".as_bstr()),
        SignatureFormat::Openpgp
    );
    assert_eq!(
        signature_format(b"-----BEGIN SIGNED MESSAGE".as_bstr()),
        SignatureFormat::X509
    );
}

#[test]
fn counts_lines_of_changed_files() {
    let mut fixture = Fixture::new();
    let first = fixture.commit("first", &[("a.txt", Some("a\nb\n")), ("bin", Some("x\0y"))]);
    let second = fixture.commit(
        "second",
        &[("a.txt", Some("a\nB\nc\n")), ("bin", Some("x\0z"))],
    );
    let repo = fixture.open();
    let records = CommitRecords::new(&repo, &all());
    let changes = tree_changes(
        &repo,
        Some(repo.tree_of(first).unwrap()),
        repo.tree_of(second).unwrap(),
        Detect::Renames,
        None,
    )
    .unwrap();
    let (files, stats) = records.file_stats(&changes).unwrap();
    assert_eq!((stats.files, stats.added, stats.removed), (2, 2, 1));
    assert_eq!(files[0].path, "a.txt");
    assert_eq!(files[0].status, GitFileState::Modified);
    assert_eq!(files[1].binary, Some(true));
    assert_eq!(files[1].added, None);
}

#[test]
fn decorations_follow_the_order_of_git() {
    let mut fixture = Fixture::new();
    let id = fixture.commit("first", &[("a", Some("a\n"))]);
    fixture.branch("alpha", id);
    fixture.branch("zeta", id);
    fixture.tag("v1", id);
    let repo = fixture.open();
    let records = CommitRecords::new(&repo, &all());
    assert_eq!(
        records.commit(id).unwrap().refs.unwrap(),
        ["HEAD -> main", "tag: v1", "zeta", "alpha"]
    );
}

#[test]
fn detached_head_is_named_head() {
    let mut fixture = Fixture::new();
    let id = fixture.commit("first", &[("a", Some("a\n"))]);
    fixture.detach_head(id);
    let repo = fixture.open();
    let records = CommitRecords::new(&repo, &all());
    assert_eq!(records.commit(id).unwrap().refs.unwrap(), ["HEAD", "main"]);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
