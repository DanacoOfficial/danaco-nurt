// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-proc/src/track/watch_events_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (watch_events_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn root(dir: &tempfile::TempDir) -> AbsPath {
    AbsPath::new(dir.path().to_owned()).expect("an absolute path")
}

#[test]
fn an_event_of_the_barrier_directory_is_not_a_change() {
    let barrier = PathBuf::from("/tmp/nurt-track-barriers/nurt-track-barrier-1-0-0");
    let resolved = PathBuf::from("/private/tmp/nurt-track-barriers/nurt-track-barrier-1-0-0");
    let mut log = EventLog {
        barrier: OsString::from("nurt-track-barrier-1-0-0.mark"),
        barrier_dirs: vec![barrier.clone(), resolved.clone()],
        ..EventLog::default()
    };
    let created = |path: PathBuf| {
        Ok(notify::Event::new(EventKind::Create(notify::event::CreateKind::Any)).add_path(path))
    };
    log.record(created(resolved.clone()));
    log.record(created(barrier.join("other")));
    log.record(created(PathBuf::from("/data/changed.txt")));
    log.record(created(resolved.join("nurt-track-barrier-1-0-0.mark")));
    assert!(log.barrier_seen);
    assert_eq!(
        log.touched.into_iter().collect::<Vec<_>>(),
        vec![PathBuf::from("/data/changed.txt")]
    );
}

#[test]
fn delivery_is_confirmed_and_the_barrier_is_not_a_change() {
    let dir = tempfile::tempdir().unwrap();
    let watch = EventWatch::start(&[root(&dir)]).expect("the watch starts");
    let barrier = watch.barrier_dir().to_owned();
    assert!(barrier.is_dir());
    fs::write(dir.path().join("changed.txt"), "x").unwrap();
    let touched = watch.finish().expect("events are delivered");
    assert!(touched.iter().any(|path| path.ends_with("changed.txt")));
    assert!(
        !touched
            .iter()
            .any(|path| path.to_string_lossy().contains(BARRIER_PREFIX))
    );
    assert!(!barrier.exists());
}

#[test]
fn the_barrier_directory_is_removed_when_the_watch_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let watch = EventWatch::start(&[root(&dir)]).expect("the watch starts");
    let barrier = watch.barrier_dir().to_owned();
    drop(watch);
    assert!(!barrier.exists());
}

#[cfg(unix)]
#[test]
fn a_stale_barrier_directory_is_removed_and_a_recent_one_is_kept() {
    let parent = tempfile::tempdir().unwrap();
    let stale = parent.path().join(format!("{BARRIER_PREFIX}-1-0-0"));
    let recent = parent.path().join(format!("{BARRIER_PREFIX}-2-0-0"));
    let other = parent.path().join("other");
    for dir in [&stale, &recent, &other] {
        fs::create_dir(dir).unwrap();
    }
    let later = SystemTime::now() + BARRIER_STALE + Duration::from_secs(60);
    fs::File::open(&recent)
        .unwrap()
        .set_modified(later)
        .unwrap();
    sweep_stale(parent.path(), later);
    assert!(!stale.exists());
    assert!(recent.exists());
    assert!(other.exists());
}

#[test]
fn the_barrier_directories_lie_in_the_private_directory_of_the_account() {
    let dir = tempfile::tempdir().unwrap();
    let watch = EventWatch::start(&[root(&dir)]).expect("the watch starts");
    let parent = watch.barrier_dir().parent().unwrap().to_owned();
    assert_eq!(parent, std::env::temp_dir().join(BARRIER_PARENT));
    assert!(private_to_process(&fs::symlink_metadata(&parent).unwrap()));
}

#[test]
fn the_private_directory_goes_with_the_last_barrier_directory() {
    let base = tempfile::tempdir().unwrap();
    let first = BarrierDir::create_in(base.path()).expect("the first directory");
    let second = BarrierDir::create_in(base.path()).expect("the second directory");
    let parent = base.path().join(BARRIER_PARENT);
    drop(first);
    assert!(parent.is_dir() && second.path.is_dir());
    drop(second);
    assert!(!parent.exists());
    assert!(BarrierDir::create_in(base.path()).is_some());
}

#[test]
fn events_without_the_barrier_are_not_trusted() {
    let dir = tempfile::tempdir().unwrap();
    let watch = EventWatch::start(&[root(&dir)]).expect("the watch starts");
    fs::remove_dir_all(watch.barrier_dir()).unwrap();
    assert_eq!(watch.finish(), None);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
