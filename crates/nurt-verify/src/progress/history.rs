// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::progress::history
// Responsibility:   Durations of earlier passed runs, kept in the state directory, and the estimate taken from them.
// Dependencies:     nurt_contracts, serde
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Durations of earlier passed runs, kept in the state directory, and the
//! estimate taken from them.
//!
//! The history is one small file, `verify/progress.json`. It holds, for each
//! key (command, framework or tool, project directory), the durations of the
//! last [`RUNS_KEPT`] runs that passed and, for a test run, the number of
//! tests of the last of them. It holds numbers and names only, never output.
//! The file keeps at most [`KEYS_KEPT`] keys; the key used least recently is
//! dropped first. Reading and writing never fail a command: an unreadable
//! file is an empty history and a failed write loses one entry.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use nurt_contracts::stage::ExecCtx;
use serde::{Deserialize, Serialize};

/// Directory of the history inside the state directory.
const DIRECTORY: &str = "verify";

/// Name of the history file.
const FILE_NAME: &str = "progress.json";

/// Version of the file format.
const FORMAT: u32 = 1;

/// Number of runs per key whose median is the estimate.
pub(crate) const RUNS_KEPT: usize = 5;

/// Largest number of keys in the file.
pub(crate) const KEYS_KEPT: usize = 64;

/// Serializes the updates of the file within the process.
static UPDATE: Mutex<()> = Mutex::new(());

/// What a run is compared with: the command, the framework or tool and the
/// project directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Key {
    /// Command, for example `test.run`.
    pub(crate) command: String,
    /// Framework or tool, for example `cargo` or `lint`.
    pub(crate) tool: String,
    /// Project directory.
    pub(crate) dir: String,
}

impl Key {
    /// Key of a command run with a framework or tool in a directory.
    pub(crate) fn new(command: &str, tool: &str, dir: &str) -> Self {
        Self {
            command: command.to_owned(),
            tool: tool.to_owned(),
            dir: dir.to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    #[serde(flatten)]
    key: Key,
    runs_ms: Vec<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tests: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
struct History {
    format: u32,
    entries: Vec<Entry>,
}

impl Default for History {
    /// Creates the empty history.
    fn default() -> Self {
        Self {
            format: FORMAT,
            entries: Vec::new(),
        }
    }
}

/// What the history says about the next run of a key.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Expectation {
    /// Estimated duration: the median of the last passed runs.
    pub(crate) estimate: Option<Duration>,
    /// Number of tests of the last passed run.
    pub(crate) tests: Option<u64>,
}

/// Returns the path of the history file.
fn path(ctx: &ExecCtx) -> Option<PathBuf> {
    Some(ctx.state_dir()?.join(DIRECTORY).join(FILE_NAME))
}

/// Loads the history from the path.
fn load(path: &Path) -> History {
    let loaded = fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<History>(&bytes).ok());
    loaded
        .filter(|history| history.format == FORMAT)
        .unwrap_or_default()
}

/// Median of durations in milliseconds; the mean of the two middle ones for
/// an even number. `None` for no durations.
pub(crate) fn median(runs: &[u64]) -> Option<u64> {
    if runs.is_empty() {
        return None;
    }
    let mut sorted = runs.to_vec();
    sorted.sort_unstable();
    let middle = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted.get(middle).copied()
    } else {
        let low = sorted.get(middle - 1).copied()?;
        let high = sorted.get(middle).copied()?;
        Some(low / 2 + high / 2 + (low % 2 + high % 2) / 2)
    }
}

/// What the history holds for `key`; empty for a key that never passed and
/// when the state directory is not known.
pub(crate) fn expect(ctx: &ExecCtx, key: &Key) -> Expectation {
    let Some(path) = path(ctx) else {
        return Expectation::default();
    };
    let history = load(&path);
    history
        .entries
        .iter()
        .find(|entry| &entry.key == key)
        .map_or_else(Expectation::default, |entry| Expectation {
            estimate: median(&entry.runs_ms).map(Duration::from_millis),
            tests: entry.tests,
        })
}

/// Adds the duration of a run that passed to the history of `key`, with the
/// number of its tests for a test run.
pub(crate) fn record(ctx: &ExecCtx, key: &Key, took: Duration, tests: Option<u64>) {
    let Some(path) = path(ctx) else {
        return;
    };
    let _guard = UPDATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut history = load(&path);
    let earlier = history
        .entries
        .iter()
        .position(|entry| &entry.key == key)
        .map(|position| history.entries.remove(position));
    let mut runs_ms = earlier
        .as_ref()
        .map_or_else(Vec::new, |entry| entry.runs_ms.clone());
    runs_ms.push(u64::try_from(took.as_millis()).unwrap_or(u64::MAX));
    if runs_ms.len() > RUNS_KEPT {
        let surplus = runs_ms.len() - RUNS_KEPT;
        runs_ms.drain(..surplus);
    }
    history.entries.push(Entry {
        key: key.clone(),
        runs_ms,
        tests: tests.or(earlier.and_then(|entry| entry.tests)),
    });
    if history.entries.len() > KEYS_KEPT {
        let surplus = history.entries.len() - KEYS_KEPT;
        history.entries.drain(..surplus);
    }
    write(&path, &history);
}

/// Writes the history to the path.
fn write(path: &Path, history: &History) {
    let Some(directory) = path.parent() else {
        return;
    };
    if fs::create_dir_all(directory).is_err() {
        return;
    }
    let Ok(bytes) = serde_json::to_vec(history) else {
        return;
    };
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    if fs::write(&temporary, bytes).is_err() || fs::rename(&temporary, path).is_err() {
        let _removed_or_absent = fs::remove_file(&temporary);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::test::support::ctx;

    /// Creates the key of the tool for the tests.
    fn key(tool: &str) -> Key {
        Key::new("test.run", tool, "/home/user/app")
    }

    /// Covers the case: the median of an odd and an even number of runs.
    #[test]
    fn the_median_of_an_odd_and_an_even_number_of_runs() {
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[7]), Some(7));
        assert_eq!(median(&[9, 1, 5]), Some(5));
        assert_eq!(median(&[10, 40, 20, 30]), Some(25));
        assert_eq!(median(&[1, 2]), Some(1));
        assert_eq!(median(&[u64::MAX, u64::MAX]), Some(u64::MAX));
    }

    /// Covers the case: a key without passed runs has no estimate.
    #[test]
    fn a_key_without_passed_runs_has_no_estimate() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx(dir.path());
        assert_eq!(expect(&ctx, &key("cargo")), Expectation::default());
    }

    /// Covers the case: the estimate is the median of the last runs only.
    #[test]
    fn the_estimate_is_the_median_of_the_last_runs_only() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx(dir.path());
        let key = key("cargo");
        for seconds in [100, 10, 20, 30, 40, 50] {
            record(&ctx, &key, Duration::from_secs(seconds), Some(seconds));
        }
        let expected = expect(&ctx, &key);
        assert_eq!(expected.estimate, Some(Duration::from_secs(30)));
        assert_eq!(expected.tests, Some(50));
    }

    /// Covers the case: keys are independent and the oldest key is dropped.
    #[test]
    fn keys_are_independent_and_the_oldest_key_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx(dir.path());
        record(&ctx, &key("first"), Duration::from_secs(1), None);
        for number in 0..KEYS_KEPT {
            let other = key(&format!("tool-{number}"));
            record(&ctx, &other, Duration::from_secs(2), None);
        }
        assert_eq!(expect(&ctx, &key("first")), Expectation::default());
        assert_eq!(
            expect(&ctx, &key("tool-0")).estimate,
            Some(Duration::from_secs(2))
        );
    }

    /// Covers the case: the file holds numbers and names only.
    #[test]
    fn the_file_holds_numbers_and_names_only() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx(dir.path());
        record(&ctx, &key("cargo"), Duration::from_millis(1500), Some(3));
        let text = fs::read_to_string(dir.path().join("verify/progress.json")).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["format"], 1);
        assert_eq!(value["entries"][0]["runs_ms"][0], 1500);
        assert_eq!(value["entries"][0]["tests"], 3);
        assert_eq!(value["entries"][0].as_object().unwrap().len(), 5);
    }

    /// Covers the case: an unreadable file is an empty history.
    #[test]
    fn an_unreadable_file_is_an_empty_history() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx(dir.path());
        fs::create_dir_all(dir.path().join("verify")).unwrap();
        fs::write(dir.path().join("verify/progress.json"), "{not json").unwrap();
        assert_eq!(expect(&ctx, &key("cargo")), Expectation::default());
        record(&ctx, &key("cargo"), Duration::from_secs(4), None);
        assert_eq!(
            expect(&ctx, &key("cargo")).estimate,
            Some(Duration::from_secs(4))
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
