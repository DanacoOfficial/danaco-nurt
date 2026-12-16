// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::track::tests::preimage
// Responsibility:   Keeping previous content before a run: clone, copy, budget and limits.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Keeping previous content before a run: clone, copy, budget and limits.

use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::config::{Config, DurationSetting, PreimageMode, SizeSetting};
use nurt_contracts::log::PreserveMode;
use nurt_contracts::record::Preimage;
use nurt_contracts::report::Irreversible;

use super::support::{Harness, RecordingTx};
use crate::iface::{TrackMode, TrackSpec};

/// Number of files in the budget test; more than one declaration batch.
const MANY_FILES: usize = 100;

/// Files declared in one batch before the budget is checked again.
const BATCH: u64 = 64;

fn config(change: impl FnOnce(&mut Config)) -> Config {
    let mut config = Config::default();
    change(&mut config);
    config
}

#[test]
fn copied_content_is_restored_after_undo() {
    let h = Harness::new();
    let binary: String = (0u8..=255).map(char::from).collect();
    h.write("data/blob.bin", &binary);
    h.write("data/text.txt", "line one\nline two\n");
    let mut tx = RecordingTx::new();
    let outcome = h.run(&h.spec(TrackMode::Scan), &mut tx, |h| {
        h.write("data/blob.bin", "overwritten");
        std::fs::remove_file(h.path("data/text.txt")).unwrap();
    });
    assert_eq!(outcome.preimage, Preimage::Copy);
    assert_eq!(outcome.preimage_entries, 2);
    assert_eq!(
        outcome.preimage_bytes,
        (binary.len() + "line one\nline two\n".len()) as u64
    );
    let blob = h.change(&outcome, "data/blob.bin");
    assert_eq!(blob.store.as_deref(), Some("copy"));
    assert!(blob.hash_before.is_some());
    assert!(blob.hash_after.is_some());
    tx.undo();
    assert_eq!(h.read("data/blob.bin"), binary);
    assert_eq!(h.read("data/text.txt"), "line one\nline two\n");
}

#[test]
fn cloned_content_is_reported_as_clone_and_restored() {
    let h = Harness::with_config(config(|config| {
        config.run.preimage_copy_max = SizeSetting::from_bytes(4);
    }));
    for name in ["a", "b", "c", "d"] {
        h.write(name, "0123");
    }
    let mut tx = RecordingTx::with_mode(PreserveMode::Clone);
    let outcome = h.run(&h.spec(TrackMode::Scan), &mut tx, |h| {
        h.write("d", "changed")
    });
    assert_eq!(outcome.preimage, Preimage::Clone);
    assert_eq!(outcome.preimage_entries, 4);
    assert_eq!(h.change(&outcome, "d").store.as_deref(), Some("clone"));
    tx.undo();
    assert_eq!(h.read("d"), "0123");
}

#[test]
fn budget_stops_keeping_and_marks_the_rest() {
    let h = Harness::with_config(config(|config| {
        config.run.preimage_budget = DurationSetting::from_millis(100);
    }));
    for index in 0..MANY_FILES {
        h.write(&format!("f{index:03}"), "content");
    }
    let mut tx = RecordingTx::new();
    tx.clock = Some(Arc::clone(&h.clock));
    tx.delay = Duration::from_millis(30);
    let outcome = h.run(&h.spec(TrackMode::Scan), &mut tx, |h| {
        h.write("f000", "first changed");
        h.write("f099", "last changed");
    });
    assert_eq!(outcome.preimage, Preimage::Partial);
    assert_eq!(outcome.preimage_entries, BATCH);
    let first = h.change(&outcome, "f000");
    assert_eq!(first.store.as_deref(), Some("copy"));
    assert_eq!(first.irreversible, None);
    let last = h.change(&outcome, "f099");
    assert_eq!(last.store.as_deref(), Some("none"));
    assert_eq!(
        last.irreversible,
        Some(Irreversible::PreviousContentNotKept)
    );
    assert_eq!(last.flags, Some(vec!["preimage_budget".to_owned()]));
}

#[test]
fn entry_limit_marks_files_without_copy() {
    let h = Harness::with_config(config(|config| {
        config.run.preimage_max_entries = 3;
    }));
    for name in ["a", "b", "c", "d", "e"] {
        h.write(name, "x");
    }
    let mut tx = RecordingTx::new();
    let outcome = h.run(&h.spec(TrackMode::Scan), &mut tx, |h| {
        h.write("a", "changed");
        h.write("e", "changed");
    });
    assert_eq!(tx.declared.len(), 3);
    assert_eq!(outcome.preimage, Preimage::Partial);
    assert_eq!(h.change(&outcome, "a").irreversible, None);
    assert_eq!(
        h.change(&outcome, "e").flags,
        Some(vec!["preimage_limit".to_owned()])
    );
}

#[test]
fn copy_limit_marks_files_without_copy() {
    let h = Harness::with_config(config(|config| {
        config.run.preimage_copy_max = SizeSetting::from_bytes(10);
    }));
    for name in ["a", "b", "c", "d"] {
        h.write(name, "1234");
    }
    let mut tx = RecordingTx::new();
    let outcome = h.run(&h.spec(TrackMode::Scan), &mut tx, |h| {
        h.write("c", "changed")
    });
    assert_eq!(tx.declared.len(), 2);
    assert_eq!(outcome.preimage_bytes, 8);
    assert_eq!(
        h.change(&outcome, "c").flags,
        Some(vec!["preimage_limit".to_owned()])
    );
}

#[test]
fn a_first_file_above_the_copy_limit_does_not_stop_the_files_after_it() {
    let h = Harness::with_config(config(|config| {
        config.run.preimage_copy_max = SizeSetting::from_bytes(4);
    }));
    h.write("a", "0123456789");
    h.write("b", "0123");
    h.write("c", "0123");
    let mut tx = RecordingTx::new();
    let outcome = h.run(&h.spec(TrackMode::Scan), &mut tx, |h| {
        h.write("a", "changed");
        h.write("b", "changed");
    });
    assert_eq!(tx.declared.len(), 1);
    assert_eq!(h.change(&outcome, "b").irreversible, None);
    assert_eq!(
        h.change(&outcome, "a").flags,
        Some(vec!["preimage_limit".to_owned()])
    );
}

#[test]
fn a_file_above_the_copy_limit_is_kept_on_a_volume_that_clones() {
    let h = Harness::with_config(config(|config| {
        config.run.preimage_copy_max = SizeSetting::from_bytes(4);
    }));
    h.write("a", "0123456789");
    h.write("b", "0123");
    let mut tx = RecordingTx::with_mode(PreserveMode::Clone);
    let outcome = h.run(&h.spec(TrackMode::Scan), &mut tx, |h| {
        h.write("a", "changed");
    });
    assert_eq!(tx.declared.len(), 2);
    assert_eq!(outcome.preimage, Preimage::Clone);
    assert_eq!(h.change(&outcome, "a").store.as_deref(), Some("clone"));
}

#[test]
fn excluded_names_are_not_kept() {
    let h = Harness::new();
    h.write_racy("node_modules/pkg/index.js", "module.exports = 1");
    h.write("src/main.js", "main");
    let kept = h.modified("node_modules/pkg/index.js");
    let mut tx = RecordingTx::new();
    let outcome = h.run(&h.spec(TrackMode::Scan), &mut tx, |h| {
        h.write_keeping_time("node_modules/pkg/index.js", "module.exports = 2", kept);
    });
    assert_eq!(tx.declared.len(), 1);
    let change = h.change(&outcome, "node_modules/pkg/index.js");
    assert_eq!(change.store.as_deref(), Some("none"));
    assert_eq!(change.flags, Some(vec!["preimage_excluded".to_owned()]));
    assert_eq!(
        change.irreversible, None,
        "a cache is not announced as lost"
    );
    assert_eq!(outcome.preimage, Preimage::Copy);
}

#[test]
fn a_cache_of_a_tool_that_nobody_keeps_is_not_irreversible() {
    let h = Harness::with_config(config(|config| {
        config.run.preimage = PreimageMode::Off;
    }));
    h.write(".pytest_cache/v/cache/lastfailed", "{}");
    h.write("pkg/__pycache__/a.pyc", "old byte-code");
    h.write("src/main.py", "print(1)");
    let mut tx = RecordingTx::new();
    let outcome = h.run(&h.spec(TrackMode::Scan), &mut tx, |h| {
        h.write(".pytest_cache/v/cache/lastfailed", "{\"a\": true}");
        h.write("pkg/__pycache__/a.pyc", "new byte-code of another size");
        h.write("pkg/__pycache__/b.pyc", "created");
        h.write("src/main.py", "print(22)");
    });
    assert_eq!(
        h.change(&outcome, "pkg/__pycache__/a.pyc").irreversible,
        None
    );
    assert_eq!(
        h.change(&outcome, "pkg/__pycache__/b.pyc").irreversible,
        None
    );
    assert_eq!(
        h.change(&outcome, ".pytest_cache/v/cache/lastfailed")
            .irreversible,
        None
    );
    assert_eq!(
        h.change(&outcome, "src/main.py").irreversible,
        Some(Irreversible::PreviousContentNotKept)
    );
}

#[test]
fn a_path_ignored_by_gitignore_is_still_irreversible() {
    let h = Harness::with_config(config(|config| {
        config.run.preimage = PreimageMode::Off;
    }));
    h.write(".git/HEAD", "ref: refs/heads/main");
    h.write(".gitignore", "*.log\nout/\n.env\n");
    h.write(".env", "TOKEN=old");
    h.write("run.log", "old");
    h.write("out/result.bin", "old");
    h.write("notes.txt", "old");
    let mut tx = RecordingTx::new();
    let outcome = h.run(&h.spec(TrackMode::Scan), &mut tx, |h| {
        h.write(".env", "TOKEN=a longer new one");
        h.write("run.log", "a longer log");
        h.write("out/result.bin", "a longer result");
        h.write("notes.txt", "longer notes");
    });
    // Only the explicit list of caches is disposable: `.gitignore` also
    // lists configuration and data such as `.env`.
    for path in [".env", "run.log", "out/result.bin", "notes.txt"] {
        assert_eq!(
            h.change(&outcome, path).irreversible,
            Some(Irreversible::PreviousContentNotKept),
            "{path}"
        );
    }
    assert_eq!(
        tx.declared_indexes().len(),
        4,
        "every file without a copy is reported to the log"
    );
}

#[test]
fn explicit_paths_are_kept_regardless_of_limits() {
    let h = Harness::with_config(config(|config| {
        config.run.preimage_max_entries = 0;
    }));
    h.write_racy("important/state.json", "{\"v\":1}");
    h.write("other.txt", "other");
    let spec = TrackSpec {
        preserve: vec![h.path("important")],
        ..h.spec(TrackMode::Scan)
    };
    let kept = h.modified("important/state.json");
    let mut tx = RecordingTx::new();
    let outcome = h.run(&spec, &mut tx, |h| {
        h.write_keeping_time("important/state.json", "{\"v\":2}", kept);
        h.write("other.txt", "changed");
    });
    assert_eq!(
        h.change(&outcome, "important/state.json").store.as_deref(),
        Some("copy")
    );
    assert_eq!(
        h.change(&outcome, "other.txt").flags,
        Some(vec!["preimage_limit".to_owned()])
    );
    tx.undo();
    assert_eq!(h.read("important/state.json"), "{\"v\":1}");
}

#[test]
fn disabled_preimage_marks_changes_without_flag() {
    let h = Harness::with_config(config(|config| {
        config.run.preimage = PreimageMode::Off;
    }));
    h.write("a.txt", "alpha");
    let mut tx = RecordingTx::new();
    let outcome = h.run(&h.spec(TrackMode::Scan), &mut tx, |h| {
        h.write("a.txt", "changed")
    });
    assert_eq!(tx.preserve_calls, 0);
    assert_eq!(outcome.preimage, Preimage::None);
    let change = h.change(&outcome, "a.txt");
    assert_eq!(
        change.irreversible,
        Some(Irreversible::PreviousContentNotKept)
    );
    assert_eq!(change.flags, None);
    assert_eq!(tx.declared_indexes(), vec![None]);
}

/// Covers the case: a run passes its watched directories to the program in
/// `NURT_RUN_WATCH` only when it keeps the previous content of every watched
/// file; with the previous content off, or a limit that kept only a part, or
/// without detection, the program records its own changes.
#[test]
fn the_watched_directories_are_passed_only_when_every_previous_content_is_kept() {
    use crate::iface::PreparedScan;
    let kept = |h: &Harness, mode: TrackMode| {
        let mut tx = RecordingTx::new();
        crate::track::Tracker::default()
            .capture(&h.ctx, &h.spec(mode), &mut tx)
            .unwrap()
            .kept_watch()
    };
    let complete = Harness::new();
    complete.write("a", "x");
    assert_eq!(
        kept(&complete, TrackMode::Scan),
        std::slice::from_ref(&complete.root)
    );
    assert_eq!(
        kept(&complete, TrackMode::Auto),
        std::slice::from_ref(&complete.root)
    );
    assert!(kept(&complete, TrackMode::None).is_empty());

    let off = Harness::with_config(config(|config| {
        config.run.preimage = PreimageMode::Off;
    }));
    off.write("a", "x");
    assert!(kept(&off, TrackMode::Scan).is_empty());

    let partial = Harness::with_config(config(|config| {
        config.run.preimage_max_entries = 1;
    }));
    for name in ["a", "b", "c"] {
        partial.write(name, "x");
    }
    assert!(kept(&partial, TrackMode::Scan).is_empty());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
