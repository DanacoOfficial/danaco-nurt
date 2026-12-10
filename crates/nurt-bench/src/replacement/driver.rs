// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bench::replacement::driver
// Responsibility:   Calls of the nurt executable that translate scripts and check programs without running them.
// Dependencies:     corpus, error
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Calls of the `nurt` executable that translate scripts and check programs
//! without running them.
//!
//! The measures call `nurt migrate FILE --format json`, which translates a
//! script and never runs it, and `nurt check -e PROGRAM`, which binds a
//! program and never runs it. Every call uses its own state directory, so a
//! measure leaves no log or cursor in the state of the user.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::Value;

use crate::error::{BenchError, Result};
use crate::replacement::corpus::Language;

/// Name of the state directory below the working directory of a measure.
const STATE_DIRECTORY: &str = "state";

/// Result of checking a program with `nurt check -e`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckOutcome {
    /// Whether the program is accepted.
    pub accepted: bool,
    /// First line of the diagnostic of a refused program.
    pub message: Option<String>,
}

/// Driver of the `nurt` executable in a working directory.
#[derive(Debug, Clone)]
pub struct Migrator {
    nurt: PathBuf,
    work: PathBuf,
    state: PathBuf,
}

impl Migrator {
    /// Creates a driver that writes its files below `work`.
    ///
    /// # Errors
    ///
    /// Returns [`BenchError::Io`] when the state directory cannot be created.
    pub fn new(nurt: PathBuf, work: &Path) -> Result<Self> {
        let state = work.join(STATE_DIRECTORY);
        fs::create_dir_all(&state).map_err(|source| BenchError::io(&state, source))?;
        Ok(Self {
            nurt,
            work: work.to_path_buf(),
            state,
        })
    }

    /// Returns the output of `nurt -V`, for example `nurt 0.1.5`.
    ///
    /// # Errors
    ///
    /// Returns [`BenchError::Process`] when the executable cannot be run.
    pub fn version(&self) -> Result<String> {
        let output = Command::new(&self.nurt)
            .arg("-V")
            .output()
            .map_err(|error| {
                BenchError::Process(format!("cannot run {}: {error}", self.nurt.display()))
            })?;
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    }

    /// Translates `text` with `nurt migrate` and returns the report, or
    /// `None` when the executable fails or does not answer with a report.
    ///
    /// `slot` names the temporary files, so calls with different slots may
    /// run at the same time; `label` is the script path written into the
    /// fallback program of the report.
    #[must_use]
    pub fn migrate(
        &self,
        slot: usize,
        text: &str,
        language: Language,
        label: &str,
    ) -> Option<Value> {
        let source = self.work.join(format!("s{slot}.{}", language.extension()));
        let target = self.work.join(format!("s{slot}.nurt"));
        let mut body = text.to_owned();
        if !body.ends_with('\n') {
            body.push('\n');
        }
        fs::write(&source, body).ok()?;
        let output = Command::new(&self.nurt)
            .arg("migrate")
            .arg(&source)
            .args(["--language", language.option(), "--format", "json"])
            .arg("--output")
            .arg(&target)
            .args(["--script", label])
            .env("NURT_STATE_DIR", &self.state)
            .env_remove("NURT_BASE")
            .current_dir(&self.work)
            .output();
        fs::remove_file(&source).ok();
        fs::remove_file(&target).ok();
        let report: Value = serde_json::from_slice(&output.ok()?.stdout).ok()?;
        report
            .get("items")
            .is_some_and(Value::is_array)
            .then_some(report)
    }

    /// Checks a program with `nurt check -e` in the working directory as the
    /// call parameter `base`.
    ///
    /// # Errors
    ///
    /// Returns [`BenchError::Process`] when the executable cannot be run.
    pub fn check(&self, program: &str) -> Result<CheckOutcome> {
        let output = Command::new(&self.nurt)
            .args(["check", "-e", program])
            .env("NURT_STATE_DIR", &self.state)
            .env("NURT_BASE", &self.work)
            .current_dir(&self.work)
            .output()
            .map_err(|error| {
                BenchError::Process(format!("cannot run {}: {error}", self.nurt.display()))
            })?;
        if output.status.success() {
            return Ok(CheckOutcome {
                accepted: true,
                message: None,
            });
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let text = if stderr.is_empty() { stdout } else { stderr };
        Ok(CheckOutcome {
            accepted: false,
            message: text.trim().lines().next().map(str::to_owned),
        })
    }
}

/// Applies `work` to every item with up to `jobs` threads and returns the
/// results in the order of the items.
///
/// # Errors
///
/// Returns [`BenchError::Process`] when a worker thread fails, so that fewer
/// results than items exist.
pub fn parallel_map<T, R, F>(items: &[T], jobs: usize, work: F) -> Result<Vec<R>>
where
    T: Sync,
    R: Send,
    F: Fn(usize, &T) -> R + Sync,
{
    let next = AtomicUsize::new(0);
    let slots: Mutex<Vec<Option<R>>> = Mutex::new((0..items.len()).map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..jobs.max(1) {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(index) else {
                        break;
                    };
                    let result = work(index, item);
                    if let Ok(mut guard) = slots.lock()
                        && let Some(slot) = guard.get_mut(index)
                    {
                        *slot = Some(result);
                    }
                }
            });
        }
    });
    let collected: Vec<R> = slots
        .into_inner()
        .map_err(|_| BenchError::Process("a worker thread failed".to_owned()))?
        .into_iter()
        .flatten()
        .collect();
    if collected.len() == items.len() {
        Ok(collected)
    } else {
        Err(BenchError::Process("a worker thread failed".to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: parallel map keeps the order of the items.
    #[test]
    fn parallel_map_keeps_the_order_of_the_items() -> Result<()> {
        let items: Vec<usize> = (0..200).collect();
        let doubled = parallel_map(&items, 8, |_, item| item * 2)?;
        assert_eq!(
            doubled,
            items.iter().map(|item| item * 2).collect::<Vec<_>>()
        );
        Ok(())
    }

    /// Covers the case: parallel map accepts an empty list and zero jobs.
    #[test]
    fn parallel_map_accepts_an_empty_list_and_zero_jobs() -> Result<()> {
        let none: Vec<u8> = Vec::new();
        assert!(parallel_map(&none, 0, |_, item| *item)?.is_empty());
        Ok(())
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
