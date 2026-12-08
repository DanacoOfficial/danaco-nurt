// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-trash/src/volumes/registry_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (registry_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::sync::Arc;
use std::thread;

use nurt_contracts::config::StateConfig;
use nurt_contracts::env::{Host, HostInfo, Os, PathStyle};
use nurt_contracts::fs::{FsErrorKind, SpaceInfo, VolumeKind};

use super::{Lookup, Registry, RegistryChange, VolumeRecord, state_dir};
use crate::volumes::testfs::{TestFs, abs, volume_info};

const SPACE: SpaceInfo = SpaceInfo {
    total: 1 << 30,
    available: 1 << 29,
    quota_remaining: None,
    quota_limit: None,
    purgeable_system: None,
};

fn record(dev: u64, mount: &str, journal: &str) -> VolumeRecord {
    VolumeRecord {
        id: volume_info(dev, mount, "ext4", VolumeKind::Fixed).id,
        mount: abs(mount),
        fs_type: "ext4".to_owned(),
        journal: abs(journal),
        previous: Vec::new(),
    }
}

/// State directory `/home/user/.local/state/nurt` (not yet created) on the
/// volume `/home`, and the volume `/mnt/data` with a journal directory.
fn setup() -> (TestFs, Registry) {
    let fs = TestFs::new();
    fs.add_volume(
        "/home",
        volume_info(1, "/home", "ext4", VolumeKind::Fixed),
        SPACE,
    );
    fs.add_volume(
        "/mnt/data",
        volume_info(2, "/mnt/data", "ext4", VolumeKind::Fixed),
        SPACE,
    );
    fs.mkdir_p("/home/user");
    fs.mkdir_p("/mnt/data/nurt.trash");
    let registry = Registry::new(abs("/home/user/.local/state/nurt"));
    (fs, registry)
}

#[test]
fn stores_records_atomically_and_reads_them_back() {
    let (fs, registry) = setup();
    assert!(registry.load(&fs).unwrap().is_empty());
    registry
        .store(&fs, record(2, "/mnt/data", "/mnt/data/nurt.trash"))
        .unwrap();
    registry
        .store(&fs, record(1, "/home", "/home/user/nurt.trash"))
        .unwrap();
    let records = registry.load(&fs).unwrap();
    assert_eq!(
        records,
        [
            record(1, "/home", "/home/user/nurt.trash"),
            record(2, "/mnt/data", "/mnt/data/nurt.trash"),
        ]
    );
    assert_eq!(fs.mode("/home/user/.local/state"), Some(0o700));
    let calls = fs.calls();
    let write = calls
        .iter()
        .position(|call| {
            call.starts_with(&format!(
                "create_temp_in {}/",
                nurt_testkit::paths::abs("/home/user/.local/state/nurt")
            ))
        })
        .unwrap();
    let rename = calls
        .iter()
        .position(|call| {
            *call
                == format!(
                    "rename {}",
                    nurt_testkit::paths::abs("/home/user/.local/state/nurt/volumes.json")
                )
        })
        .unwrap();
    assert!(write < rename);
    let mut children = fs.children("/home/user/.local/state/nurt");
    children.sort();
    assert_eq!(children, ["volumes.json", "volumes.json.lock"]);
}

#[test]
fn keeps_previous_registry_when_writing_fails() {
    let (fs, registry) = setup();
    registry
        .store(&fs, record(2, "/mnt/data", "/mnt/data/nurt.trash"))
        .unwrap();
    let before = fs.read("/home/user/.local/state/nurt/volumes.json");
    fs.fail("rename", "/home/user/.local/state/nurt", FsErrorKind::Io);
    let error = registry
        .store(&fs, record(1, "/home", "/home/user/nurt.trash"))
        .unwrap_err();
    assert_eq!(error.kind, FsErrorKind::Io);
    assert_eq!(fs.read("/home/user/.local/state/nurt/volumes.json"), before);
    let mut children = fs.children("/home/user/.local/state/nurt");
    children.sort();
    assert_eq!(children, ["volumes.json", "volumes.json.lock"]);
}

#[test]
fn treats_unreadable_registry_as_empty() {
    let (fs, registry) = setup();
    fs.mkdir_p("/home/user/.local/state/nurt");
    fs.write_file("/home/user/.local/state/nurt/volumes.json", b"{ not json");
    assert!(registry.load(&fs).unwrap().is_empty());
    fs.write_file(
        "/home/user/.local/state/nurt/volumes.json",
        br#"{"version": 99, "volumes": []}"#,
    );
    assert!(registry.load(&fs).unwrap().is_empty());
    fs.fail("open_read", "/home/user/.local/state/nurt", FsErrorKind::Io);
    assert_eq!(registry.load(&fs).unwrap_err().kind, FsErrorKind::Io);
}

#[test]
fn finds_current_journal_directory() {
    let (fs, registry) = setup();
    registry
        .store(&fs, record(2, "/mnt/data", "/mnt/data/nurt.trash"))
        .unwrap();
    let volume = volume_info(2, "/mnt/data", "ext4", VolumeKind::Fixed);
    assert_eq!(
        registry.lookup(&fs, &volume).unwrap(),
        Lookup::Current(abs("/mnt/data/nurt.trash"))
    );
    let other = volume_info(1, "/home", "ext4", VolumeKind::Fixed);
    assert_eq!(registry.lookup(&fs, &other).unwrap(), Lookup::Unknown);
}

#[test]
fn detects_other_volume_under_the_same_mount_point() {
    let (fs, registry) = setup();
    registry
        .store(&fs, record(2, "/mnt/data", "/mnt/data/nurt.trash"))
        .unwrap();
    let replacement = volume_info(9, "/mnt/data", "ext4", VolumeKind::Fixed);
    assert_eq!(
        registry.lookup(&fs, &replacement).unwrap(),
        Lookup::Changed(RegistryChange::VolumeReplaced {
            previous: record(2, "/mnt/data", "/mnt/data/nurt.trash").id,
        })
    );
}

#[test]
fn detects_missing_journal_directory() {
    let (fs, registry) = setup();
    registry
        .store(&fs, record(2, "/mnt/data", "/mnt/data/nurt.trash"))
        .unwrap();
    fs.remove_all("/mnt/data/nurt.trash");
    let volume = volume_info(2, "/mnt/data", "ext4", VolumeKind::Fixed);
    assert_eq!(
        registry.lookup(&fs, &volume).unwrap(),
        Lookup::Changed(RegistryChange::JournalMissing {
            previous: abs("/mnt/data/nurt.trash"),
        })
    );
}

#[test]
fn follows_volume_mounted_at_another_place() {
    let (fs, registry) = setup();
    registry
        .store(&fs, record(2, "/media/old", "/media/old/nurt.trash"))
        .unwrap();
    let mut volume = volume_info(2, "/mnt/data", "ext4", VolumeKind::Fixed);
    volume.id.dev = 77;
    assert_eq!(
        registry.lookup(&fs, &volume).unwrap(),
        Lookup::Relocated {
            dir: abs("/mnt/data/nurt.trash"),
            previous: abs("/media/old"),
        }
    );
    fs.remove_all("/mnt/data/nurt.trash");
    assert_eq!(
        registry.lookup(&fs, &volume).unwrap(),
        Lookup::Changed(RegistryChange::Remounted {
            previous: abs("/media/old"),
        })
    );
}

#[test]
fn compares_device_numbers_without_uuid() {
    let (fs, registry) = setup();
    let mut stored = record(2, "/mnt/data", "/mnt/data/nurt.trash");
    stored.id.uuid = None;
    registry.store(&fs, stored).unwrap();
    let mut volume = volume_info(2, "/mnt/data", "ext4", VolumeKind::Fixed);
    volume.id.uuid = None;
    assert_eq!(
        registry.lookup(&fs, &volume).unwrap(),
        Lookup::Current(abs("/mnt/data/nurt.trash"))
    );
    volume.id.dev = 3;
    assert!(matches!(
        registry.lookup(&fs, &volume).unwrap(),
        Lookup::Changed(RegistryChange::VolumeReplaced { .. })
    ));
}

#[test]
fn concurrent_writers_keep_every_record() {
    let (fs, registry) = setup();
    let fs = Arc::new(fs);
    let workers: Vec<_> = (0..6_u64)
        .map(|index| {
            let fs = Arc::clone(&fs);
            let registry = registry.clone();
            thread::spawn(move || {
                let mount = format!("/mnt/v{index}");
                let journal = format!("{mount}/nurt.trash");
                registry
                    .store(&*fs, record(10 + index, &mount, &journal))
                    .unwrap();
            })
        })
        .collect();
    for worker in workers {
        worker.join().unwrap();
    }
    assert_eq!(registry.load(&*fs).unwrap().len(), 6);
}

#[test]
fn reports_lock_and_directory_failures() {
    let (fs, registry) = setup();
    fs.fail(
        "lock_exclusive",
        "/home/user/.local/state/nurt",
        FsErrorKind::InUse,
    );
    let error = registry
        .store(&fs, record(2, "/mnt/data", "/mnt/data/nurt.trash"))
        .unwrap_err();
    assert_eq!(error.kind, FsErrorKind::InUse);

    let fs = TestFs::new();
    fs.add_volume(
        "/home",
        volume_info(1, "/home", "ext4", VolumeKind::Fixed),
        SPACE,
    );
    fs.write_file("/home/state", b"");
    let blocked = Registry::new(abs("/home/state/nurt"));
    let error = blocked
        .store(&fs, record(2, "/mnt/data", "/mnt/data/nurt.trash"))
        .unwrap_err();
    assert_eq!(error.kind, FsErrorKind::NotADirectory);

    fs.mkdir_p("/home/user");
    fs.deny_write("/home/user");
    let denied = Registry::new(abs("/home/user/state"));
    let error = denied
        .store(&fs, record(2, "/mnt/data", "/mnt/data/nurt.trash"))
        .unwrap_err();
    assert_eq!(error.kind, FsErrorKind::PermissionDenied);

    fs.fail("metadata", "/home/user", FsErrorKind::Io);
    let error = denied
        .store(&fs, record(2, "/mnt/data", "/mnt/data/nurt.trash"))
        .unwrap_err();
    assert_eq!(error.kind, FsErrorKind::Io);
}

struct TestHost {
    info: HostInfo,
    vars: BTreeMap<String, String>,
}

impl TestHost {
    fn new(os: Os, vars: &[(&str, &str)]) -> Self {
        Self {
            info: HostInfo {
                os,
                os_version: "1".to_owned(),
                architecture: "x86_64".to_owned(),
                hostname: "example".to_owned(),
                user: "user".to_owned(),
                home: nurt_testkit::paths::abs_path("/home/user"),
                temp: nurt_testkit::paths::abs_path("/tmp"),
                path_style: PathStyle::Posix,
                timezone: "UTC".to_owned(),
                locale: None,
                cpus: 1,
            },
            vars: vars
                .iter()
                .map(|(name, value)| {
                    let value = if value.starts_with('/') {
                        nurt_testkit::paths::abs(value)
                    } else {
                        (*value).to_owned()
                    };
                    ((*name).to_owned(), value)
                })
                .collect(),
        }
    }
}

impl Host for TestHost {
    fn info(&self) -> &HostInfo {
        &self.info
    }

    fn env_var(&self, name: &str) -> Option<OsString> {
        self.vars.get(name).map(OsString::from)
    }

    fn env_vars(&self) -> Vec<(OsString, OsString)> {
        self.vars
            .iter()
            .map(|(name, value)| (name.into(), value.into()))
            .collect()
    }
}

#[test]
fn locates_state_directory_per_system() {
    let config = StateConfig::default();
    let cases = [
        (Os::Linux, vec![], "/home/user/.local/state/nurt"),
        (
            Os::Linux,
            vec![("XDG_STATE_HOME", "/var/state")],
            "/var/state/nurt",
        ),
        (
            Os::Linux,
            vec![("XDG_STATE_HOME", "relative")],
            "/home/user/.local/state/nurt",
        ),
        (
            Os::Macos,
            vec![],
            "/home/user/Library/Application Support/Nurt",
        ),
        (
            Os::Windows,
            vec![("LOCALAPPDATA", "/home/user/local")],
            "/home/user/local/Nurt",
        ),
        (Os::Windows, vec![], "/home/user/AppData/Local/Nurt"),
    ];
    for (os, vars, expected) in cases {
        let host = TestHost::new(os, &vars);
        assert_eq!(state_dir(&host, &config).unwrap(), abs(expected), "{os:?}");
    }
}

#[test]
fn state_directory_setting_takes_precedence() {
    let host = TestHost::new(Os::Linux, &[("XDG_STATE_HOME", "/var/state")]);
    let mut config = StateConfig::default();
    config.dir = Some(nurt_testkit::paths::abs("/srv/nurt-state"));
    assert_eq!(state_dir(&host, &config).unwrap(), abs("/srv/nurt-state"));
    config.dir = Some("relative".to_owned());
    assert_eq!(
        state_dir(&host, &config).unwrap_err().kind,
        FsErrorKind::InvalidPath
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
