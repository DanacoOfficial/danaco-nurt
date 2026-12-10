// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bench::suite::compare
// Responsibility:   Comparison of suite results with the gate files `nurt-bench-gates/1` and the fact files `nurt-bench-facts/1`.
// Dependencies:     measure, serde, toml
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Comparison of suite results with the gate files `nurt-bench-gates/1` and
//! the fact files `nurt-bench-facts/1`.
//!
//! A gate states a limit for one measured value: the ratio of the median time
//! of a subject to the median time of the reference, a median time, or the
//! growth of the executable in bytes. Facts are values that are measured
//! outside the suites and entered by hand: sizes of executables, build times
//! and counts of test262.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{BenchError, Result};
use crate::suite::measure::{RESULT_FORMAT, ScenarioResult, Status, SuiteResult};

/// Format identifier of a gates file.
pub const GATES_FORMAT: &str = "nurt-bench-gates/1";

/// Format identifier of a facts file.
pub const FACTS_FORMAT: &str = "nurt-bench-facts/1";

/// Kind of the value that a gate limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateKind {
    /// Median time of the subject divided by the median time of the
    /// reference, for one scenario of one suite.
    Ratio,
    /// Median time of the subject in milliseconds, for one scenario of one
    /// suite.
    MedianMs,
    /// Size of the executable of the subject minus the size of its baseline,
    /// in bytes, from the facts.
    BinaryGrowthBytes,
}

/// A limit for a measured value.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gate {
    /// Identifier of the gate.
    pub id: String,
    /// Description of the gate.
    pub description: String,
    /// Kind of the value.
    pub kind: GateKind,
    /// Suite of the scenario; required for `ratio` and `median_ms`.
    #[serde(default)]
    pub suite: Option<String>,
    /// Scenario; required for `ratio` and `median_ms`.
    #[serde(default)]
    pub scenario: Option<String>,
    /// Largest permitted value.
    pub max: f64,
}

/// The gates of a measurement.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GatesFile {
    /// Format identifier, [`GATES_FORMAT`].
    pub format: String,
    /// The gates.
    #[serde(rename = "gate")]
    pub gates: Vec<Gate>,
}

/// Values of one subject that are measured outside the suites.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    /// Name of the subject.
    pub name: String,
    /// Version of the engine as reported by the subject.
    #[serde(default)]
    pub engine: Option<String>,
    /// Size of the executable of the subject in bytes.
    #[serde(default)]
    pub binary_bytes: Option<u64>,
    /// Size of the executable without the engine, in bytes.
    #[serde(default)]
    pub baseline_binary_bytes: Option<u64>,
    /// Time of a clean release build in seconds.
    #[serde(default)]
    pub build_seconds: Option<f64>,
    /// Number of test262 tests that passed.
    #[serde(default)]
    pub test262_passed: Option<u64>,
    /// Number of test262 tests that failed.
    #[serde(default)]
    pub test262_failed: Option<u64>,
    /// Number of test262 tests that were skipped.
    #[serde(default)]
    pub test262_skipped: Option<u64>,
}

/// The facts of a measurement.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactsFile {
    /// Format identifier, [`FACTS_FORMAT`].
    #[serde(default)]
    pub format: String,
    /// The facts, one entry per subject.
    #[serde(rename = "subject", default)]
    pub subjects: Vec<Fact>,
}

/// Verdict of a gate for one subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GateStatus {
    /// The value is within the limit.
    Pass,
    /// The value exceeds the limit.
    Fail,
    /// The value cannot be computed because a result or a fact is missing.
    NoData,
}

/// Verdict of one gate for one subject.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Outcome {
    /// Identifier of the gate.
    pub gate: String,
    /// Name of the subject.
    pub subject: String,
    /// Verdict.
    pub status: GateStatus,
    /// The measured value.
    pub value: Option<f64>,
    /// The limit of the gate.
    pub limit: f64,
    /// The values the verdict is computed from.
    pub detail: String,
}

/// Loads and validates a gates file.
///
/// # Errors
///
/// Returns an error when the file cannot be read or is not a gates file.
pub fn load_gates(path: &Path) -> Result<GatesFile> {
    let text = fs::read_to_string(path).map_err(|error| BenchError::io(path, error))?;
    let gates: GatesFile = toml::from_str(&text)
        .map_err(|error| BenchError::format(path, "gates", error.to_string()))?;
    if gates.format != GATES_FORMAT {
        return Err(BenchError::format(
            path,
            "gates",
            format!("the format must be {GATES_FORMAT}"),
        ));
    }
    Ok(gates)
}

/// Loads and validates a facts file.
///
/// # Errors
///
/// Returns an error when the file cannot be read or is not a facts file.
pub fn load_facts(path: &Path) -> Result<FactsFile> {
    let text = fs::read_to_string(path).map_err(|error| BenchError::io(path, error))?;
    let facts: FactsFile = toml::from_str(&text)
        .map_err(|error| BenchError::format(path, "facts", error.to_string()))?;
    if facts.format != FACTS_FORMAT {
        return Err(BenchError::format(
            path,
            "facts",
            format!("the format must be {FACTS_FORMAT}"),
        ));
    }
    Ok(facts)
}

/// Loads the result files `<dir>/<suite>/<subject>.json`.
///
/// # Errors
///
/// Returns an error when a directory or a result file cannot be read or a
/// file is not a result file.
pub fn load_results(dir: &Path) -> Result<Vec<SuiteResult>> {
    let mut results = Vec::new();
    let suites = fs::read_dir(dir).map_err(|error| BenchError::io(dir, error))?;
    for suite in suites {
        let suite = suite.map_err(|error| BenchError::io(dir, error))?;
        if !suite.path().is_dir() {
            continue;
        }
        let files =
            fs::read_dir(suite.path()).map_err(|error| BenchError::io(&suite.path(), error))?;
        for file in files {
            let path = file
                .map_err(|error| BenchError::io(&suite.path(), error))?
                .path();
            if path.extension().is_none_or(|extension| extension != "json") {
                continue;
            }
            let text = fs::read_to_string(&path).map_err(|error| BenchError::io(&path, error))?;
            let result: SuiteResult = serde_json::from_str(&text)
                .map_err(|error| BenchError::format(&path, "suite result", error.to_string()))?;
            if result.format != RESULT_FORMAT {
                return Err(BenchError::format(
                    &path,
                    "suite result",
                    format!("the format must be {RESULT_FORMAT}"),
                ));
            }
            results.push(result);
        }
    }
    results.sort_by(|a, b| (&a.suite, &a.subject).cmp(&(&b.suite, &b.subject)));
    Ok(results)
}

/// Median time of a scenario of a subject, when the scenario finished.
fn median_ms(results: &[SuiteResult], suite: &str, subject: &str, scenario: &str) -> Option<f64> {
    results
        .iter()
        .find(|result| result.suite == suite && result.subject == subject)?
        .scenarios
        .iter()
        .find(|candidate| candidate.id == scenario && candidate.status == Status::Ok)?
        .summary
        .as_ref()
        .map(|summary| summary.median_ms)
}

/// The value of a gate for one subject and the values it comes from.
fn gate_value(
    gate: &Gate,
    subject: &str,
    reference: &str,
    results: &[SuiteResult],
    facts: &FactsFile,
) -> (Option<f64>, String) {
    let scenario = match (&gate.suite, &gate.scenario) {
        (Some(suite), Some(scenario)) => Some((suite.as_str(), scenario.as_str())),
        _ => None,
    };
    match (gate.kind, scenario) {
        (GateKind::Ratio, Some((suite, scenario))) => {
            let own = median_ms(results, suite, subject, scenario);
            let base = median_ms(results, suite, reference, scenario);
            match (own, base) {
                (Some(own), Some(base)) if base > 0.0 => (
                    Some(own / base),
                    format!("{own:.1} ms against {base:.1} ms of {reference}"),
                ),
                _ => (None, "a median time is missing".to_owned()),
            }
        }
        (GateKind::MedianMs, Some((suite, scenario))) => {
            match median_ms(results, suite, subject, scenario) {
                Some(own) => (Some(own), format!("{own:.1} ms")),
                None => (None, "the median time is missing".to_owned()),
            }
        }
        (GateKind::BinaryGrowthBytes, _) => {
            let fact = facts.subjects.iter().find(|fact| fact.name == subject);
            match fact.and_then(|fact| Some((fact.binary_bytes?, fact.baseline_binary_bytes?))) {
                Some((size, baseline)) => (
                    Some(size as f64 - baseline as f64),
                    format!("{size} bytes against {baseline} bytes"),
                ),
                None => (
                    None,
                    "binary_bytes or baseline_binary_bytes is missing".to_owned(),
                ),
            }
        }
        _ => (None, "the gate names no suite and scenario".to_owned()),
    }
}

/// Evaluates every gate for every subject other than the reference.
///
/// The subjects are those that appear in the results or in the facts.
#[must_use]
pub fn evaluate(
    gates: &GatesFile,
    results: &[SuiteResult],
    facts: &FactsFile,
    reference: &str,
) -> Vec<Outcome> {
    let mut subjects: BTreeSet<&str> = BTreeSet::new();
    subjects.extend(results.iter().map(|result| result.subject.as_str()));
    subjects.extend(facts.subjects.iter().map(|fact| fact.name.as_str()));
    subjects.remove(reference);
    let mut outcomes = Vec::new();
    for gate in &gates.gates {
        for subject in &subjects {
            let (value, detail) = gate_value(gate, subject, reference, results, facts);
            let status = match value {
                None => GateStatus::NoData,
                Some(measured) if measured <= gate.max => GateStatus::Pass,
                Some(_) => GateStatus::Fail,
            };
            outcomes.push(Outcome {
                gate: gate.id.clone(),
                subject: (*subject).to_owned(),
                status,
                value,
                limit: gate.max,
                detail,
            });
        }
    }
    outcomes
}

/// Scenarios of subjects whose output differs from the output of the
/// reference. Only scenarios with `compare_output` that finished in both
/// subjects are compared.
#[must_use]
pub fn output_differences(results: &[SuiteResult], reference: &str) -> Vec<String> {
    let mut differences = Vec::new();
    for result in results.iter().filter(|result| result.subject != reference) {
        let Some(base) = results
            .iter()
            .find(|candidate| candidate.suite == result.suite && candidate.subject == reference)
        else {
            continue;
        };
        for scenario in &result.scenarios {
            if !scenario.compare_output || scenario.status != Status::Ok {
                continue;
            }
            let Some(expected) = base
                .scenarios
                .iter()
                .find(|candidate| candidate.id == scenario.id && candidate.status == Status::Ok)
            else {
                continue;
            };
            if expected.output != scenario.output {
                differences.push(format!(
                    "{} {} {}: output {:?} differs from {:?} of {reference}",
                    result.suite, result.subject, scenario.id, scenario.output, expected.output
                ));
            }
        }
    }
    differences
}

/// Formats the cell of the comparison table.
fn cell(result: Option<&ScenarioResult>, base: Option<f64>, is_reference: bool) -> String {
    let Some(result) = result else {
        return "-".to_owned();
    };
    match (result.status, &result.summary) {
        (Status::Ok, Some(summary)) => match base {
            Some(base) if base > 0.0 && !is_reference => format!(
                "{:.1} ms ({:.2}x)",
                summary.median_ms,
                summary.median_ms / base
            ),
            _ => format!("{:.1} ms", summary.median_ms),
        },
        (Status::Failed, _) => "failed".to_owned(),
        _ => "-".to_owned(),
    }
}

/// Markdown tables of the median times of every suite: one row per scenario,
/// one column per subject, with the ratio to the reference in parentheses.
#[must_use]
pub fn render_medians(results: &[SuiteResult], reference: &str) -> String {
    let suites: BTreeSet<&str> = results.iter().map(|result| result.suite.as_str()).collect();
    let mut text = String::new();
    for suite in suites {
        let members: Vec<&SuiteResult> = results
            .iter()
            .filter(|result| result.suite == suite)
            .collect();
        let mut scenarios: Vec<&str> = Vec::new();
        for member in &members {
            for scenario in &member.scenarios {
                if !scenarios.contains(&scenario.id.as_str()) {
                    scenarios.push(scenario.id.as_str());
                }
            }
        }
        writeln!(text, "### {suite}\n").ok();
        let mut header = String::from("| scenario |");
        let mut rule = String::from("|---|");
        for member in &members {
            write!(header, " {} |", member.subject).ok();
            rule.push_str("---|");
        }
        writeln!(text, "{header}\n{rule}").ok();
        for scenario in scenarios {
            let base = median_ms(results, suite, reference, scenario);
            let mut row = format!("| {scenario} |");
            for member in &members {
                let found = member
                    .scenarios
                    .iter()
                    .find(|candidate| candidate.id == scenario);
                write!(row, " {} |", cell(found, base, member.subject == reference)).ok();
            }
            writeln!(text, "{row}").ok();
        }
        text.push('\n');
    }
    text
}

/// Markdown table of the verdicts of the gates.
#[must_use]
pub fn render_gates(outcomes: &[Outcome]) -> String {
    let mut text = String::from(
        "| gate | subject | verdict | value | limit | detail |\n|---|---|---|---|---|---|\n",
    );
    for outcome in outcomes {
        let verdict = match outcome.status {
            GateStatus::Pass => "pass",
            GateStatus::Fail => "FAIL",
            GateStatus::NoData => "no data",
        };
        let value = outcome
            .value
            .map_or_else(|| "-".to_owned(), |value| format!("{value:.2}"));
        writeln!(
            text,
            "| {} | {} | {verdict} | {value} | {} | {} |",
            outcome.gate, outcome.subject, outcome.limit, outcome.detail
        )
        .ok();
    }
    text
}

/// Markdown table of the facts.
#[must_use]
pub fn render_facts(facts: &FactsFile) -> String {
    let mut text = String::from(
        "| subject | engine | binary bytes | baseline bytes | build seconds | test262 passed | failed | skipped |\n|---|---|---|---|---|---|---|---|\n",
    );
    let number =
        |value: Option<u64>| value.map_or_else(|| "-".to_owned(), |value| value.to_string());
    for fact in &facts.subjects {
        let seconds = fact
            .build_seconds
            .map_or_else(|| "-".to_owned(), |value| format!("{value:.0}"));
        writeln!(
            text,
            "| {} | {} | {} | {} | {seconds} | {} | {} | {} |",
            fact.name,
            fact.engine.as_deref().unwrap_or("-"),
            number(fact.binary_bytes),
            number(fact.baseline_binary_bytes),
            number(fact.test262_passed),
            number(fact.test262_failed),
            number(fact.test262_skipped),
        )
        .ok();
    }
    text
}

/// The full report: median times, gates, facts and output differences.
#[must_use]
pub fn render_report(
    results: &[SuiteResult],
    outcomes: &[Outcome],
    facts: &FactsFile,
    reference: &str,
) -> String {
    let differences = output_differences(results, reference);
    let listed = if differences.is_empty() {
        "none\n".to_owned()
    } else {
        differences
            .iter()
            .map(|line| format!("- {line}\n"))
            .collect::<String>()
    };
    format!(
        "## Median times (reference: {reference})\n\n{}## Gates\n\n{}\n## Facts\n\n{}\n## Output differences\n\n{listed}",
        render_medians(results, reference),
        render_gates(outcomes),
        render_facts(facts)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::suite::definition::Layer;
    use crate::suite::measure::summarize;
    use crate::task::HostOs;

    /// Creates the result of a scenario for the tests.
    fn result(suite: &str, subject: &str, scenario: &str, samples: &[f64]) -> SuiteResult {
        SuiteResult {
            format: RESULT_FORMAT.to_owned(),
            suite: suite.to_owned(),
            subject: subject.to_owned(),
            reference: "node".to_owned(),
            layer: Layer::Node,
            host: HostOs::Linux,
            cpus: 1,
            started: String::new(),
            scenarios: vec![ScenarioResult {
                id: scenario.to_owned(),
                layer: Layer::Node,
                status: Status::Ok,
                compare_output: true,
                message: None,
                output: Some(subject.to_owned()),
                samples_ms: samples.to_vec(),
                summary: summarize(samples),
            }],
        }
    }

    /// Creates the gates file for the tests.
    fn gates() -> GatesFile {
        GatesFile {
            format: GATES_FORMAT.to_owned(),
            gates: vec![
                Gate {
                    id: "ratio".to_owned(),
                    description: String::new(),
                    kind: GateKind::Ratio,
                    suite: Some("js-compute".to_owned()),
                    scenario: Some("tsc-version".to_owned()),
                    max: 10.0,
                },
                Gate {
                    id: "growth".to_owned(),
                    description: String::new(),
                    kind: GateKind::BinaryGrowthBytes,
                    suite: None,
                    scenario: None,
                    max: 1000.0,
                },
            ],
        }
    }

    /// Covers the case: a ratio gate passes and fails.
    #[test]
    fn a_ratio_gate_passes_and_fails() {
        let results = vec![
            result("js-compute", "node", "tsc-version", &[100.0, 100.0]),
            result("js-compute", "fast", "tsc-version", &[900.0, 900.0]),
            result("js-compute", "slow", "tsc-version", &[1100.0, 1100.0]),
        ];
        let outcomes = evaluate(&gates(), &results, &FactsFile::default(), "node");
        let ratio: Vec<&Outcome> = outcomes.iter().filter(|o| o.gate == "ratio").collect();
        assert_eq!(ratio.len(), 2);
        let fast = ratio.iter().find(|o| o.subject == "fast").unwrap();
        let slow = ratio.iter().find(|o| o.subject == "slow").unwrap();
        assert_eq!(fast.status, GateStatus::Pass);
        assert_eq!(slow.status, GateStatus::Fail);
        assert!(
            outcomes
                .iter()
                .filter(|o| o.gate == "growth")
                .all(|o| o.status == GateStatus::NoData)
        );
    }

    /// Covers the case: the growth gate reads the facts.
    #[test]
    fn the_growth_gate_reads_the_facts() {
        let facts = FactsFile {
            format: FACTS_FORMAT.to_owned(),
            subjects: vec![Fact {
                name: "nurt".to_owned(),
                binary_bytes: Some(10_500),
                baseline_binary_bytes: Some(10_000),
                ..Fact::default()
            }],
        };
        let outcomes = evaluate(&gates(), &[], &facts, "node");
        let growth = outcomes.iter().find(|o| o.gate == "growth").unwrap();
        assert_eq!(growth.status, GateStatus::Pass);
        assert_eq!(growth.value, Some(500.0));
    }

    /// Covers the case: the report names every subject.
    #[test]
    fn the_report_names_every_subject() {
        let results = vec![
            result("js-compute", "node", "tsc-version", &[100.0]),
            result("js-compute", "nurt", "tsc-version", &[500.0]),
        ];
        let text = render_medians(&results, "node");
        assert!(text.contains("| tsc-version | 100.0 ms | 500.0 ms (5.00x) |"));
    }

    /// Covers the case: differing outputs are listed.
    #[test]
    fn differing_outputs_are_listed() {
        let results = vec![
            result("js-compute", "node", "tsc-version", &[1.0]),
            result("js-compute", "nurt", "tsc-version", &[1.0]),
        ];
        let differences = output_differences(&results, "node");
        assert_eq!(differences.len(), 1);
        assert!(differences[0].contains("nurt"));
        assert!(output_differences(&results[..1], "node").is_empty());
    }

    /// Covers the case: the shipped gates file loads.
    #[test]
    fn the_shipped_gates_file_loads() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("bench")
            .join("suites")
            .join("gates.toml");
        let gates = load_gates(&path).unwrap();
        assert!(gates.gates.iter().any(|gate| gate.id == "C17"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
