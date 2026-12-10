// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-transport/src/local/tests/mod.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::testrepo::TestRepo;
use super::*;
use gix::ObjectId;
use gix::remote::fetch::{Shallow, Status};
use gix_transport::client::blocking_io::Transport as _;
use std::num::NonZeroU32;
use std::sync::atomic::AtomicBool;

fn url_of(repo: &TestRepo) -> gix_url::Url {
    gix_url::parse(
        gix::path::into_bstr(repo.path())
            .expect("UTF-8 path")
            .as_ref(),
    )
    .expect("valid path")
}

fn fetch(
    client: &TestRepo,
    source: &TestRepo,
    shallow: Option<u32>,
) -> gix::remote::fetch::Outcome {
    let url = url_of(source);
    let remote = client
        .repo
        .remote_at(url.clone())
        .expect("remote")
        .with_refspecs(
            ["+refs/heads/*:refs/remotes/origin/*"],
            gix::remote::Direction::Fetch,
        )
        .expect("refspec");
    let transport = connect(url, Protocol::V2).expect("source opened");
    let prepare = remote
        .to_connection_with_transport(transport)
        .prepare_fetch(gix::progress::Discard, Default::default())
        .expect("references listed");
    let prepare = match shallow.and_then(NonZeroU32::new) {
        Some(depth) => prepare.with_shallow(Shallow::DepthAtRemote(depth)),
        None => prepare,
    };
    prepare
        .receive(gix::progress::Discard, &AtomicBool::new(false))
        .expect("pack received")
}

fn tracking(client: &TestRepo, branch: &str) -> Option<ObjectId> {
    client
        .repo
        .find_reference(format!("refs/remotes/origin/{branch}").as_str())
        .ok()
        .and_then(|r| r.target().try_id().map(ToOwned::to_owned))
}

fn received_objects(outcome: &gix::remote::fetch::Outcome) -> u32 {
    match &outcome.status {
        Status::Change {
            write_pack_bundle, ..
        } => write_pack_bundle.index.num_objects,
        Status::NoPackReceived { .. } => 0,
    }
}

#[test]
fn fetches_all_branches_into_an_empty_repository() {
    let source = TestRepo::init();
    let first = source.commit("main", &[("a.txt", "one\n")], &[], "first");
    let second = source.commit(
        "main",
        &[("a.txt", "two\n"), ("b.txt", "b\n")],
        &[first],
        "second",
    );
    let topic = source.commit("topic", &[("c.txt", "c\n")], &[first], "topic");
    let client = TestRepo::init();
    let outcome = fetch(&client, &source, None);
    assert_eq!(tracking(&client, "main"), Some(second));
    assert_eq!(tracking(&client, "topic"), Some(topic));
    assert!(client.repo.find_commit(first).is_ok());
    assert_eq!(
        received_objects(&outcome),
        10,
        "three commits, three trees, four blobs"
    );
}

#[test]
fn incremental_fetch_sends_only_new_objects() {
    let source = TestRepo::init();
    let first = source.commit(
        "main",
        &[("a.txt", "one\n"), ("b.txt", "b\n")],
        &[],
        "first",
    );
    let client = TestRepo::init();
    fetch(&client, &source, None);
    let second = source.commit(
        "main",
        &[("a.txt", "two\n"), ("b.txt", "b\n")],
        &[first],
        "second",
    );
    let outcome = fetch(&client, &source, None);
    assert_eq!(tracking(&client, "main"), Some(second));
    assert_eq!(
        received_objects(&outcome),
        3,
        "commit, tree and changed blob"
    );
}

#[test]
fn up_to_date_fetch_receives_no_pack() {
    let source = TestRepo::init();
    source.commit("main", &[("a.txt", "one\n")], &[], "first");
    let client = TestRepo::init();
    fetch(&client, &source, None);
    assert_eq!(received_objects(&fetch(&client, &source, None)), 0);
}

#[test]
fn shallow_fetch_stops_at_the_requested_depth() {
    let source = TestRepo::init();
    let first = source.commit("main", &[("a.txt", "one\n")], &[], "first");
    let second = source.commit("main", &[("a.txt", "two\n")], &[first], "second");
    let client = TestRepo::init();
    fetch(&client, &source, Some(1));
    assert_eq!(tracking(&client, "main"), Some(second));
    assert!(client.repo.find_commit(first).is_err());
    let shallow = client
        .repo
        .shallow_commits()
        .expect("readable")
        .expect("shallow");
    assert_eq!(shallow.iter().copied().collect::<Vec<_>>(), [second]);
}

#[test]
fn annotated_tags_on_fetched_commits_follow() {
    let source = TestRepo::init();
    let first = source.commit("main", &[("a.txt", "one\n")], &[], "first");
    let tag = source.tag("v1", first);
    let client = TestRepo::init();
    fetch(&client, &source, None);
    let local = client
        .repo
        .find_reference("refs/tags/v1")
        .expect("tag followed");
    assert_eq!(local.target().try_id().map(ToOwned::to_owned), Some(tag));
}

#[test]
fn lists_unborn_head_of_an_empty_repository() {
    let source = TestRepo::init();
    let client = TestRepo::init();
    let remote = client
        .repo
        .remote_at(url_of(&source))
        .expect("remote")
        .with_refspecs(
            ["+refs/heads/*:refs/remotes/origin/*"],
            gix::remote::Direction::Fetch,
        )
        .expect("refspec");
    let transport = connect(url_of(&source), Protocol::V2).expect("source opened");
    let prepare = remote
        .to_connection_with_transport(transport)
        .prepare_fetch(
            gix::progress::Discard,
            gix::remote::ref_map::Options {
                prefix_from_spec_as_filter_on_remote: false,
                ..Default::default()
            },
        )
        .expect("references listed");
    let unborn = prepare.ref_map().remote_refs.iter().any(|r| {
        matches!(r, gix::protocol::handshake::Ref::Unborn { full_ref_name, target }
                if full_ref_name == "HEAD" && target == "refs/heads/main")
    });
    assert!(unborn);
}

#[test]
fn refuses_push_and_missing_repositories() {
    let source = TestRepo::init();
    let mut transport = connect(url_of(&source), Protocol::V2).expect("source opened");
    assert!(transport.handshake(Service::ReceivePack, &[]).is_err());
    assert_eq!(transport.path(), source.path());
    let missing = source.path().join("missing");
    let url = gix_url::parse(
        gix::path::into_bstr(missing.as_path())
            .expect("UTF-8 path")
            .as_ref(),
    )
    .expect("valid path");
    let error = connect(url, Protocol::V2).expect_err("missing");
    assert!(error.to_string().contains("is not a git repository"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
