// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-space/src/heartbeat_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (heartbeat_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use nurt_contracts::config::SpaceConfig;
use nurt_contracts::env::Clock;
use nurt_contracts::fs::{AbsPath, FsErrorKind};
use nurt_contracts::journal::ServiceLiveness;
use nurt_fs::clock::VirtualClock;
use nurt_fs::mem::{MemFault, MemFs, VolumeSpec};

use super::testing::TestProbe;
use super::{Heartbeat, RunState, liveness, read, write};
use crate::reclaim::maintenance_scope;

fn abs(path: &str) -> AbsPath {
    AbsPath::for_test(path)
}

/// File system with the journal directory `/data/nurt.trash` and a
/// virtual clock shared with it.
fn setup() -> (MemFs, Arc<VirtualClock>, AbsPath) {
    let clock = Arc::new(VirtualClock::default());
    let fs = MemFs::builder()
        .clock(clock.clone())
        .volume(VolumeSpec::posix(abs("/data")))
        .build()
        .unwrap();
    let dir = abs("/data/nurt.trash");
    fs.seed_dir(&dir).unwrap();
    (fs, clock, dir)
}

fn beat(clock: &VirtualClock, state: RunState) -> Heartbeat {
    Heartbeat::new(4242, 1, &clock.stamp(), state)
}

fn check(fs: &MemFs, clock: &VirtualClock, dir: &AbsPath, probe: &TestProbe) -> ServiceLiveness {
    liveness(
        fs,
        clock,
        std::slice::from_ref(dir),
        &SpaceConfig::default(),
        probe,
    )
}

#[test]
fn encodes_and_decodes_heartbeat_with_checksum() {
    let (_, clock, _) = setup();
    clock.advance(Duration::from_millis(1500));
    let heartbeat = beat(&clock, RunState::Running);
    let bytes = heartbeat.encode().unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.starts_with("{\"version\":1,\"pid\":4242,\"seq\":1,"));
    assert!(text.ends_with('\n'));
    assert_eq!(Heartbeat::decode(&bytes), Some(heartbeat.clone()));

    let mut corrupted = bytes.clone();
    corrupted[10] ^= 0x01;
    assert_eq!(Heartbeat::decode(&corrupted), None);
    assert_eq!(Heartbeat::decode(&bytes[..bytes.len() - 4]), None);
    assert_eq!(Heartbeat::decode(b"\xff\xfe"), None);
    assert_eq!(Heartbeat::decode(b"{}\nzzzzzzzz\n"), None);

    let mut other = heartbeat;
    other.version = 2;
    let json = serde_json::to_string(&other).unwrap();
    let foreign = format!("{json}\n{:08x}\n", crc32fast::hash(json.as_bytes()));
    assert_eq!(Heartbeat::decode(foreign.as_bytes()), None);
}

#[test]
fn writes_heartbeat_by_replacing_the_file() {
    let (fs, clock, dir) = setup();
    write(&fs, &dir, &beat(&clock, RunState::Running)).unwrap();
    clock.advance(Duration::from_millis(500));
    let second = Heartbeat::new(4242, 2, &clock.stamp(), RunState::Running);
    write(&fs, &dir, &second).unwrap();
    assert_eq!(read(&fs, &dir), Some(second));
    assert_eq!(names(&fs, &dir), ["service.hb"]);
}

fn names(fs: &MemFs, dir: &AbsPath) -> Vec<String> {
    nurt_contracts::fs::Fs::read_dir(fs, dir)
        .unwrap()
        .map(|entry| entry.unwrap().name.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn removes_temporary_file_when_rename_fails() {
    let (fs, clock, dir) = setup();
    fs.inject(MemFault::persistent(
        dir.join_name("service.hb").unwrap(),
        Some("rename"),
        FsErrorKind::Io,
    ))
    .unwrap();
    let error = write(&fs, &dir, &beat(&clock, RunState::Running)).unwrap_err();
    assert_eq!(error.kind, FsErrorKind::Io);
    fs.clear_faults();
    assert!(names(&fs, &dir).is_empty());
    assert_eq!(read(&fs, &dir), None);
}

#[test]
fn rejects_oversized_heartbeat_file() {
    let (fs, _, dir) = setup();
    fs.seed_file(&dir.join_name("service.hb").unwrap(), &[b'x'; 5000])
        .unwrap();
    assert_eq!(read(&fs, &dir), None);
}

#[test]
fn heartbeat_within_max_age_from_live_answering_process_is_alive() {
    let (fs, clock, dir) = setup();
    let probe = TestProbe::alive();
    write(&fs, &dir, &beat(&clock, RunState::Running)).unwrap();
    clock.advance(Duration::from_millis(2000));
    assert_eq!(check(&fs, &clock, &dir, &probe), ServiceLiveness::Alive);
    clock.advance(Duration::from_millis(1));
    assert_eq!(check(&fs, &clock, &dir, &probe), ServiceLiveness::Down);
}

#[test]
fn missing_process_or_unanswered_ping_is_down() {
    let (fs, clock, dir) = setup();
    let probe = TestProbe::alive();
    write(&fs, &dir, &beat(&clock, RunState::Running)).unwrap();
    probe.process.store(false, Ordering::SeqCst);
    assert_eq!(check(&fs, &clock, &dir, &probe), ServiceLiveness::Down);
    probe.process.store(true, Ordering::SeqCst);
    probe.answers.store(false, Ordering::SeqCst);
    assert_eq!(check(&fs, &clock, &dir, &probe), ServiceLiveness::Down);
}

#[test]
fn heartbeat_of_another_boot_stopped_service_or_corrupt_file_is_down() {
    let (fs, clock, dir) = setup();
    let probe = TestProbe::alive();
    write(&fs, &dir, &beat(&clock, RunState::Stopped)).unwrap();
    assert_eq!(check(&fs, &clock, &dir, &probe), ServiceLiveness::Down);

    write(&fs, &dir, &beat(&clock, RunState::Running)).unwrap();
    clock.reboot(Duration::from_secs(1));
    assert_eq!(check(&fs, &clock, &dir, &probe), ServiceLiveness::Down);

    write(&fs, &dir, &beat(&clock, RunState::Running)).unwrap();
    let path = dir.join_name("service.hb").unwrap();
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(
        &mut nurt_contracts::fs::Fs::open_read(&fs, &path).unwrap(),
        &mut bytes,
    )
    .unwrap();
    bytes[2] ^= 0x20;
    nurt_contracts::fs::FsWrite::remove_file(&fs, &maintenance_scope(), &path).unwrap();
    fs.seed_file(&path, &bytes).unwrap();
    assert_eq!(check(&fs, &clock, &dir, &probe), ServiceLiveness::Down);
}

#[test]
fn heartbeat_from_the_future_or_no_directory_is_down() {
    let (fs, clock, dir) = setup();
    let probe = TestProbe::alive();
    clock.advance(Duration::from_secs(10));
    write(&fs, &dir, &beat(&clock, RunState::Running)).unwrap();
    let mut future = read(&fs, &dir).unwrap();
    future.monotonic_ns += 1_000_000_000;
    write(&fs, &dir, &future).unwrap();
    assert_eq!(check(&fs, &clock, &dir, &probe), ServiceLiveness::Down);
    assert_eq!(
        liveness(&fs, &*clock, &[], &SpaceConfig::default(), &probe),
        ServiceLiveness::Down
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
