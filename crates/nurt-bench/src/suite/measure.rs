// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bench::suite::measure
// Responsibility:   Timed runs of the scenarios of a suite and the result files `nurt-bench-suite-result/1`.
// Dependencies:     process, steps, expand, jiff, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Timed runs of the scenarios of a suite and the result files
//! `nurt-bench-suite-result/1`.
//!
//! A scenario is started as a child process. The time of a run is the wall
//! clock time from the start of the process to its exit. The runs of a
//! scenario are made one after the other, never in parallel, so that they do
//! not disturb each other.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::error::{BenchError, Result};
use crate::process::{self, ProcessSpec};
use crate::runner::path_label;
use crate::suite::definition::{Layer, Scenario, SubjectsFile, SuiteFile};
use crate::suite::expand::Context;
use crate::suite::steps::{self, tail};
use crate::task::HostOs;

/// Format identifier of a result file.
pub const RESULT_FORMAT: &str = "nurt-bench-suite-result/1";

/// Largest number of bytes kept from the output of one run.
const CAPTURE_LIMIT: u64 = 1024 * 1024;

/// Number of characters of the standard output that a result keeps.
const OUTPUT_CHARS: usize = 200;

/// Outcome of a scenario.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// All runs finished as expected.
    Ok,
    /// A run did not finish as expected, or a step failed.
    Failed,
    /// The subject does not offer the layer the scenario needs.
    Skipped,
}

/// Statistics of the times of one scenario, in milliseconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    /// Number of timed runs.
    pub count: usize,
    /// Shortest time.
    pub min_ms: f64,
    /// Median time.
    pub median_ms: f64,
    /// Mean time.
    pub mean_ms: f64,
    /// 90th percentile, nearest rank.
    pub p90_ms: f64,
    /// Longest time.
    pub max_ms: f64,
}

/// Result of one scenario for one subject.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScenarioResult {
    /// Identifier of the scenario.
    pub id: String,
    /// Layer of the scenario.
    pub layer: Layer,
    /// Outcome.
    pub status: Status,
    /// Whether the output is compared between the subjects.
    #[serde(default)]
    pub compare_output: bool,
    /// Reason of a failure or of a skip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// First characters of the standard output of the last run, to compare
    /// the output of the subjects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// Times of the timed runs in milliseconds, in the order of the runs.
    #[serde(default)]
    pub samples_ms: Vec<f64>,
    /// Statistics of the times.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<Summary>,
}

/// Result of one suite for one subject; the content of a result file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SuiteResult {
    /// Format identifier, [`RESULT_FORMAT`].
    pub format: String,
    /// Identifier of the suite.
    pub suite: String,
    /// Name of the subject.
    pub subject: String,
    /// Name of the reference subject of the measurement.
    pub reference: String,
    /// Layer of the subject.
    pub layer: Layer,
    /// Operating system of the machine.
    pub host: HostOs,
    /// Number of logical processors of the machine.
    pub cpus: usize,
    /// Time of the start of the suite, RFC 3339.
    pub started: String,
    /// Results of the scenarios in the order of the suite.
    pub scenarios: Vec<ScenarioResult>,
}

/// Settings of one invocation.
#[derive(Debug, Clone)]
pub struct SuiteSettings {
    /// Directory of the suite definitions, the value of `{suites}`.
    pub suites: PathBuf,
    /// Shared work directory, the value of `{work}`.
    pub work: PathBuf,
    /// Directory of the result files.
    pub out: PathBuf,
    /// Names of the subjects to run; empty means all.
    pub subjects: Vec<String>,
    /// Identifiers of the scenarios to run; empty means all.
    pub scenarios: Vec<String>,
    /// Number of timed runs that replaces the number of every scenario.
    pub repeats: Option<u32>,
}

/// One finished process.
struct Timed {
    elapsed: Duration,
    code: Option<i32>,
    timed_out: bool,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// Statistics of the times of a scenario; `None` without samples.
#[must_use]
pub fn summarize(samples: &[f64]) -> Option<Summary> {
    if samples.is_empty() {
        return None;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let count = sorted.len();
    let sum: f64 = sorted.iter().sum();
    let (Some(&min_ms), Some(&max_ms)) = (sorted.first(), sorted.last()) else {
        return None;
    };
    Some(Summary {
        count,
        min_ms,
        median_ms: median(&sorted),
        mean_ms: sum / count as f64,
        p90_ms: nearest_rank(&sorted, 0.9),
        max_ms,
    })
}

/// Median of a sorted, non-empty list.
fn median(sorted: &[f64]) -> f64 {
    let middle = sorted.len() / 2;
    if sorted.len().is_multiple_of(2) {
        (value_at(sorted, middle - 1) + value_at(sorted, middle)) / 2.0
    } else {
        value_at(sorted, middle)
    }
}

/// Element `index` of `sorted`; `NaN` outside the list.
fn value_at(sorted: &[f64], index: usize) -> f64 {
    sorted.get(index).copied().unwrap_or(f64::NAN)
}

/// Nearest-rank percentile of a sorted, non-empty list.
fn nearest_rank(sorted: &[f64], fraction: f64) -> f64 {
    let rank = num_traits::AsPrimitive::<usize>::as_((fraction * sorted.len() as f64).ceil());
    value_at(sorted, rank.saturating_sub(1).min(sorted.len() - 1))
}

/// Starts a thread that reads the source to its end.
fn drain(mut source: impl Read + Send + 'static) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut kept = Vec::new();
        let mut limited = Read::take(&mut source, CAPTURE_LIMIT);
        limited.read_to_end(&mut kept).ok();
        io::copy(&mut source, &mut io::sink()).ok();
        kept
    })
}

/// Starts a process and measures the wall clock time until its exit.
fn time_process(spec: &ProcessSpec) -> Result<Timed> {
    let mut command = spec.command();
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let started = Instant::now();
    let mut child = command
        .spawn()
        .map_err(|error| BenchError::Process(format!("cannot start {}: {error}", spec.program)))?;
    let id = child.id();
    let stdout = child.stdout.take().map(drain);
    let stderr = child.stderr.take().map(drain);
    let (sender, receiver) = mpsc::channel();
    let waiter = thread::spawn(move || {
        sender.send(child.wait()).ok();
    });
    let received = match receiver.recv_timeout(spec.timeout) {
        Ok(status) => Some((status, false)),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            process::kill_tree_by_id(id);
            receiver.recv().ok().map(|status| (status, true))
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => None,
    };
    let elapsed = started.elapsed();
    waiter.join().ok();
    let (status, timed_out) = received
        .ok_or_else(|| BenchError::Process(format!("lost the wait for {}", spec.program)))?;
    let status = status.map_err(|error| {
        BenchError::Process(format!("cannot wait for {}: {error}", spec.program))
    })?;
    Ok(Timed {
        elapsed,
        code: status.code(),
        timed_out,
        stdout: stdout
            .map(|handle| handle.join().unwrap_or_default())
            .unwrap_or_default(),
        stderr: stderr
            .map(|handle| handle.join().unwrap_or_default())
            .unwrap_or_default(),
    })
}

/// Checks a finished run against the expectations of the scenario.
fn check(timed: &Timed, scenario: &Scenario) -> Result<()> {
    if timed.timed_out {
        return Err(BenchError::Process(format!(
            "a run exceeded {} seconds",
            scenario.timeout_seconds
        )));
    }
    if timed.code != Some(scenario.expect_exit) {
        let ended = timed
            .code
            .map_or_else(|| "a signal".to_owned(), |code| format!("exit code {code}"));
        return Err(BenchError::Process(format!(
            "a run ended with {ended}, expected exit code {}: {}",
            scenario.expect_exit,
            tail(&timed.stderr)
        )));
    }
    if let Some(expected) = &scenario.expect_stdout
        && !String::from_utf8_lossy(&timed.stdout).contains(expected.as_str())
    {
        return Err(BenchError::Process(format!(
            "the standard output lacks {expected:?}: {}",
            tail(&timed.stdout)
        )));
    }
    Ok(())
}

/// Measures the scenario for the subject and returns its result.
fn measure_scenario(
    scenario: &Scenario,
    context: &Context<'_>,
    repeats: u32,
) -> Result<ScenarioResult> {
    if context.dir.exists() {
        fs::remove_dir_all(context.dir).map_err(|error| BenchError::io(context.dir, error))?;
    }
    fs::create_dir_all(context.dir).map_err(|error| BenchError::io(context.dir, error))?;
    for step in &scenario.prepare {
        steps::run_step(step, context)?;
    }
    let words = context.argv(&scenario.argv)?;
    let (program, args) = words
        .split_first()
        .ok_or_else(|| BenchError::Argument(format!("the scenario {} has no argv", scenario.id)))?;
    let directory = match &scenario.cwd {
        Some(value) => context.path(value)?,
        None => context.dir.to_path_buf(),
    };
    let mut spec = ProcessSpec::new(
        program.clone(),
        args.to_vec(),
        directory,
        Duration::from_secs(scenario.timeout_seconds),
    );
    spec.env = context.environment()?;
    let mut samples = Vec::new();
    let mut output = String::new();
    for round in 0..scenario.warmup + repeats {
        for step in &scenario.each {
            steps::run_step(step, context)?;
        }
        let timed = time_process(&spec)?;
        check(&timed, scenario)?;
        if round >= scenario.warmup {
            samples.push(timed.elapsed.as_secs_f64() * 1000.0);
        }
        output = String::from_utf8_lossy(&timed.stdout)
            .trim()
            .chars()
            .take(OUTPUT_CHARS)
            .collect();
    }
    Ok(ScenarioResult {
        id: scenario.id.clone(),
        layer: scenario.layer,
        status: Status::Ok,
        compare_output: scenario.compare_output,
        message: None,
        output: Some(output),
        summary: summarize(&samples),
        samples_ms: samples,
    })
}

/// Builds the result of a scenario that failed.
fn failed(scenario: &Scenario, message: String) -> ScenarioResult {
    ScenarioResult {
        id: scenario.id.clone(),
        layer: scenario.layer,
        status: Status::Failed,
        compare_output: scenario.compare_output,
        message: Some(message),
        output: None,
        samples_ms: Vec::new(),
        summary: None,
    }
}

/// Builds the result of a scenario that was skipped.
fn skipped(scenario: &Scenario, subject_layer: Layer) -> ScenarioResult {
    ScenarioResult {
        id: scenario.id.clone(),
        layer: scenario.layer,
        status: Status::Skipped,
        compare_output: scenario.compare_output,
        message: Some(format!(
            "the scenario needs the layer {:?}, the subject offers {:?}",
            scenario.layer, subject_layer
        )),
        output: None,
        samples_ms: Vec::new(),
        summary: None,
    }
}

/// Writes a result file `<out>/<suite>/<subject>.json` and returns its path.
///
/// # Errors
///
/// Returns an error when the file cannot be written.
pub fn write_result(out: &Path, result: &SuiteResult) -> Result<PathBuf> {
    let directory = out.join(path_label(&result.suite));
    fs::create_dir_all(&directory).map_err(|error| BenchError::io(&directory, error))?;
    let path = directory.join(format!("{}.json", path_label(&result.subject)));
    let text = serde_json::to_string_pretty(result)
        .map_err(|error| BenchError::format(&path, "suite result", error.to_string()))?;
    fs::write(&path, text + "\n").map_err(|error| BenchError::io(&path, error))?;
    Ok(path)
}

/// Runs a suite for the selected subjects and writes one result file per
/// subject.
///
/// The preparation of the suite runs once, in the work directory, with the
/// reference subject. A scenario that fails does not stop the others: its
/// result carries the reason.
///
/// # Errors
///
/// Returns an error when the preparation of the suite fails, a subject is
/// unknown, or a result file cannot be written.
pub fn run_suite(
    suite: &SuiteFile,
    subjects: &SubjectsFile,
    settings: &SuiteSettings,
) -> Result<Vec<SuiteResult>> {
    let reference = subjects.reference_subject()?;
    let selected = subjects.selected(&settings.subjects)?;
    fs::create_dir_all(&settings.work).map_err(|error| BenchError::io(&settings.work, error))?;
    let shared = Context {
        subject: reference,
        reference,
        work: &settings.work,
        dir: &settings.work,
        suites: &settings.suites,
    };
    for step in &suite.prepare {
        steps::run_step(step, &shared)?;
    }
    let started = jiff::Timestamp::now().to_string();
    let cpus = thread::available_parallelism().map_or(1, usize::from);
    let mut results = Vec::new();
    for subject in selected {
        let mut scenarios = Vec::new();
        for scenario in &suite.scenarios {
            if !settings.scenarios.is_empty() && !settings.scenarios.contains(&scenario.id) {
                continue;
            }
            if !scenario.layer.runs_on(subject.layer) {
                scenarios.push(skipped(scenario, subject.layer));
                continue;
            }
            let directory = settings
                .work
                .join("runs")
                .join(path_label(&subject.name))
                .join(path_label(&scenario.id));
            let context = Context {
                subject,
                reference,
                work: &settings.work,
                dir: &directory,
                suites: &settings.suites,
            };
            let repeats = settings.repeats.unwrap_or(scenario.repeats);
            scenarios.push(
                measure_scenario(scenario, &context, repeats)
                    .unwrap_or_else(|error| failed(scenario, error.to_string())),
            );
        }
        let result = SuiteResult {
            format: RESULT_FORMAT.to_owned(),
            suite: suite.id.clone(),
            subject: subject.name.clone(),
            reference: reference.name.clone(),
            layer: subject.layer,
            host: HostOs::current(),
            cpus,
            started: started.clone(),
            scenarios,
        };
        write_result(&settings.out, &result)?;
        results.push(result);
    }
    Ok(results)
}

/// One-line description of the outcome of a scenario, for the report.
#[must_use]
pub fn describe(result: &ScenarioResult) -> String {
    match (&result.status, &result.summary) {
        (Status::Ok, Some(summary)) => format!(
            "{:.1} ms median over {} runs",
            summary.median_ms, summary.count
        ),
        (Status::Ok, None) => "no samples".to_owned(),
        (Status::Skipped, _) => "skipped".to_owned(),
        (Status::Failed, _) => result
            .message
            .clone()
            .unwrap_or_else(|| "failed".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: the summary of an odd and an even list.
    #[test]
    fn the_summary_of_an_odd_and_an_even_list() {
        let odd = summarize(&[3.0, 1.0, 2.0]).unwrap();
        assert_eq!(odd.count, 3);
        assert!((odd.median_ms - 2.0).abs() < 1e-12);
        assert!((odd.min_ms - 1.0).abs() < 1e-12);
        assert!((odd.max_ms - 3.0).abs() < 1e-12);
        assert!((odd.mean_ms - 2.0).abs() < 1e-12);
        let even = summarize(&[4.0, 1.0, 3.0, 2.0]).unwrap();
        assert!((even.median_ms - 2.5).abs() < 1e-12);
        assert!((even.p90_ms - 4.0).abs() < 1e-12);
        assert!(summarize(&[]).is_none());
    }

    /// Covers the case: the nearest rank of ten values.
    #[test]
    fn the_nearest_rank_of_ten_values() {
        let values: Vec<f64> = (1..=10).map(f64::from).collect();
        assert!((nearest_rank(&values, 0.9) - 9.0).abs() < 1e-12);
    }

    /// Covers the case: a process is timed and its output is kept.
    #[cfg(unix)]
    #[test]
    fn a_process_is_timed_and_its_output_is_kept() {
        let spec = ProcessSpec::new(
            "sh",
            vec!["-c".to_owned(), "echo hello; exit 3".to_owned()],
            std::env::temp_dir(),
            Duration::from_secs(30),
        );
        let timed = time_process(&spec).unwrap();
        assert_eq!(timed.code, Some(3));
        assert!(!timed.timed_out);
        assert_eq!(String::from_utf8_lossy(&timed.stdout).trim(), "hello");
        assert!(timed.elapsed < Duration::from_secs(30));
    }

    /// Covers the case: a process that exceeds its limit is killed.
    #[cfg(unix)]
    #[test]
    fn a_process_that_exceeds_its_limit_is_killed() {
        let spec = ProcessSpec::new(
            "sh",
            vec!["-c".to_owned(), "sleep 30".to_owned()],
            std::env::temp_dir(),
            Duration::from_millis(200),
        );
        let timed = time_process(&spec).unwrap();
        assert!(timed.timed_out);
        assert!(timed.elapsed < Duration::from_secs(20));
    }

    /// Covers the case: a result survives a round trip.
    #[test]
    fn a_result_survives_a_round_trip() {
        let result = SuiteResult {
            format: RESULT_FORMAT.to_owned(),
            suite: "js-compute".to_owned(),
            subject: "node".to_owned(),
            reference: "node".to_owned(),
            layer: Layer::Node,
            host: HostOs::Linux,
            cpus: 4,
            started: "2026-12-03T00:00:00Z".to_owned(),
            scenarios: vec![ScenarioResult {
                id: "fib30".to_owned(),
                layer: Layer::Engine,
                status: Status::Ok,
                compare_output: true,
                message: None,
                output: Some("fib30 832040".to_owned()),
                samples_ms: vec![10.0, 12.0],
                summary: summarize(&[10.0, 12.0]),
            }],
        };
        let directory = tempfile::tempdir().unwrap();
        let path = write_result(directory.path(), &result).unwrap();
        let text = fs::read_to_string(path).unwrap();
        let back: SuiteResult = serde_json::from_str(&text).unwrap();
        assert_eq!(back, result);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
