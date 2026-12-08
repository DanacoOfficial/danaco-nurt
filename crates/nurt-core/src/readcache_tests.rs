// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/src/readcache_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (readcache_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_testkit::clock::VirtualClock;
use serde_json::json;

use super::*;

fn etag(size: u64) -> Etag {
    serde_json::from_value(json!({
        "size": size, "modified_ns": 1, "file_id": {"volume": 1, "low": 2, "high": 0}
    }))
    .unwrap()
}

fn cache(clock: &Arc<VirtualClock>) -> ReadCache {
    ReadCache::new(Arc::clone(clock) as Arc<dyn Clock>)
}

#[test]
fn content_is_found_by_path_and_tag() {
    let clock = Arc::new(VirtualClock::new());
    let cache = cache(&clock);
    let path = Path::new("/srv/a.txt");
    cache.put(path, etag(1), b"one".to_vec());
    cache.put(path, etag(2), b"two".to_vec());
    assert_eq!(cache.get(path, &etag(1)).as_deref(), Some(&b"one"[..]));
    assert_eq!(cache.get(path, &etag(2)).as_deref(), Some(&b"two"[..]));
    assert!(cache.get(path, &etag(3)).is_none());
    assert!(cache.get(Path::new("/srv/b.txt"), &etag(1)).is_none());
    assert_eq!(cache.entries(), 2);
    assert_eq!(cache.bytes(), 6);
}

#[test]
fn entries_expire_after_the_lifetime() {
    let clock = Arc::new(VirtualClock::new());
    let cache = cache(&clock).with_ttl(Duration::from_secs(60));
    let path = Path::new("/srv/a.txt");
    cache.put(path, etag(1), b"one".to_vec());
    clock.advance(Duration::from_secs(59));
    assert!(cache.get(path, &etag(1)).is_some());
    clock.advance(Duration::from_secs(1));
    assert!(cache.get(path, &etag(1)).is_none());
    assert_eq!(cache.entries(), 0);
}

#[test]
fn least_recently_used_entries_are_evicted() {
    let clock = Arc::new(VirtualClock::new());
    let cache = cache(&clock).with_capacity(8);
    cache.put(Path::new("/a"), etag(1), vec![0; 4]);
    cache.put(Path::new("/b"), etag(1), vec![0; 4]);
    assert!(cache.get(Path::new("/a"), &etag(1)).is_some());
    cache.put(Path::new("/c"), etag(1), vec![0; 4]);
    assert!(cache.get(Path::new("/a"), &etag(1)).is_some());
    assert!(cache.get(Path::new("/b"), &etag(1)).is_none());
    assert!(cache.get(Path::new("/c"), &etag(1)).is_some());
    assert_eq!(cache.bytes(), 8);
}

#[test]
fn content_larger_than_the_capacity_is_not_kept() {
    let clock = Arc::new(VirtualClock::new());
    let cache = cache(&clock).with_capacity(4);
    cache.put(Path::new("/a"), etag(1), vec![0; 5]);
    assert_eq!(cache.entries(), 0);
}

#[test]
fn putting_the_same_version_again_replaces_its_content() {
    let clock = Arc::new(VirtualClock::new());
    let cache = cache(&clock);
    let path = Path::new("/srv/a.txt");
    cache.put(path, etag(1), b"ab".to_vec());
    cache.put(path, etag(1), "ąę".as_bytes().to_vec());
    assert_eq!(cache.entries(), 1);
    assert_eq!(cache.bytes(), 4);
    assert_eq!(cache.get(path, &etag(1)).as_deref(), Some("ąę".as_bytes()));
}

#[test]
fn content_of_exactly_the_capacity_is_kept_and_empty_content_is_allowed() {
    let clock = Arc::new(VirtualClock::new());
    let cache = cache(&clock).with_capacity(4);
    cache.put(Path::new("/a"), etag(1), vec![0; 4]);
    cache.put(Path::new("/b"), etag(1), Vec::<u8>::new());
    assert_eq!(cache.entries(), 2);
    assert_eq!(cache.bytes(), 4);
    assert_eq!(
        cache.get(Path::new("/b"), &etag(1)).as_deref(),
        Some(&b""[..])
    );
}

#[test]
fn remove_forgets_every_version() {
    let clock = Arc::new(VirtualClock::new());
    let cache = cache(&clock);
    cache.put(Path::new("/a"), etag(1), b"1".to_vec());
    cache.put(Path::new("/a"), etag(2), b"2".to_vec());
    cache.put(Path::new("/b"), etag(1), b"3".to_vec());
    cache.remove(Path::new("/a"));
    assert_eq!(cache.entries(), 1);
}

#[test]
fn disk_entries_serve_a_new_process() {
    let temp = tempfile::tempdir().unwrap();
    let clock = Arc::new(VirtualClock::new());
    let first = cache(&clock).with_dir(temp.path().to_path_buf());
    first.put(Path::new("/srv/a.txt"), etag(1), b"kept".to_vec());
    let second = cache(&clock).with_dir(temp.path().to_path_buf());
    assert_eq!(
        second.get(Path::new("/srv/a.txt"), &etag(1)).as_deref(),
        Some(&b"kept"[..])
    );
    clock.advance(DEFAULT_TTL);
    let third = cache(&clock).with_dir(temp.path().to_path_buf());
    assert!(third.get(Path::new("/srv/a.txt"), &etag(1)).is_none());
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    assert!(format!("{third:?}").contains("ReadCache"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
