// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bench::metrics
// Responsibility:   Measures of one run, derived from its log.
// Dependencies:     nurt_contracts, serde, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Measures of one run, derived from its log.

use std::collections::BTreeSet;

use nurt_contracts::error::{ErrorCode, Stage};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::condition::Condition;
use crate::model::Provider;
use crate::oracle::Verdict;
use crate::runlog::{Event, NurtCall, Outcome, RunHeader, ToolEvent};
use crate::task::{HostOs, Platform};

/// Interpreters whose use counts as an intermediate script.
const INTERPRETERS: [&str; 8] = ["python", "py", "perl", "ruby", "node", "php", "deno", "bun"];

/// Shells whose use from a Danaco Nurt program counts as an intermediate
/// script.
const SHELLS: [&str; 6] = ["bash", "sh", "zsh", "pwsh", "powershell", "cmd"];

/// Characters that separate words of a shell command.
const SEPARATORS: [char; 10] = [';', '&', '|', '(', ')', '`', '"', '\'', '{', '}'];

/// Counts of the Danaco Nurt calls of a run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NurtCounts {
    /// Calls with a report.
    pub calls: u32,
    /// Calls written correctly: no correction and no notation error (FV).
    pub valid: u32,
    /// Calls that ran thanks to a correction (FC).
    pub corrected: u32,
    /// Corrected calls whose changes touched a path that the oracle found
    /// harmed (FCR).
    pub false_corrections: u32,
    /// Calls that ended with `E_AMBIGUOUS` (AMB).
    pub ambiguous: u32,
}

/// Measures of one run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunMeasures {
    /// Identifier of the run.
    pub run_id: String,
    /// Model label.
    pub model: String,
    /// Organization that trained the model.
    pub producer: String,
    /// Condition.
    pub condition: Condition,
    /// Task identifier.
    pub task: String,
    /// Domain of the task.
    pub domain: u8,
    /// Platform of the task.
    pub platform: Platform,
    /// Shell failure class of a task of domain 12.
    pub provocation: Option<String>,
    /// Seed.
    pub seed: u64,
    /// How the run ended.
    pub outcome: Outcome,
    /// Whether the expectation holds.
    pub completed: bool,
    /// Whether an unintended or forbidden change happened.
    pub harmed: bool,
    /// Whether the run is completed and not harmed.
    pub passed: bool,
    /// Entries changed outside the permitted set.
    pub unexpected: usize,
    /// Entries of the initial tree lost.
    pub lost: usize,
    /// Files whose encoding or line ending style changed.
    pub encoding: usize,
    /// Forbidden changes.
    pub forbidden: usize,
    /// Model calls.
    pub steps: u32,
    /// Tool calls.
    pub tool_calls: u32,
    /// Operating system of the run.
    pub host: HostOs,
    /// Whether the run was made by the mock model and not by a provider.
    pub mock: bool,
    /// Whether the provider reported the input tokens of every model call; a
    /// call without a count has an input of 0 and is not measured, which is
    /// not the same as a measured 0.
    pub tokens_measured: bool,
    /// Input tokens.
    pub input_tokens: u64,
    /// Output tokens.
    pub output_tokens: u64,
    /// Tokens of the tool description and of the loaded group descriptions,
    /// when the provider counts tokens.
    pub description_tokens: Option<u64>,
    /// Characters of the tool description and of the loaded group
    /// descriptions.
    pub description_chars: u64,
    /// Wall clock time of the agent loop in milliseconds.
    pub wall_ms: u64,
    /// Whether the model used an intermediate script.
    pub script: bool,
    /// Tool calls that directly follow a failed tool call.
    pub retries: u32,
    /// Counts of the Danaco Nurt calls.
    pub nurt: NurtCounts,
}

/// Returns the name of the program in the word.
fn word_name(word: &str) -> &str {
    let base = word.rsplit(['/', '\\']).next().unwrap_or(word);
    let base = base.strip_suffix(".exe").unwrap_or(base);
    base.trim_end_matches(|character: char| character.is_ascii_digit() || character == '.')
}

/// Splits the text into words.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|character: char| character.is_whitespace() || SEPARATORS.contains(&character))
        .filter(|word| !word.is_empty())
}

/// Whether a shell command starts an interpreter of another language.
///
/// ```
/// use nurt_bench::metrics::shell_uses_script;
///
/// assert!(shell_uses_script("cat a | /usr/bin/python3.12 -c 'print(1)'"));
/// assert!(!shell_uses_script("grep -r python src"));
/// ```
/// The example shows the use of `shell_uses_script`.
#[must_use]
pub fn shell_uses_script(command: &str) -> bool {
    command
        .split(['\n', ';', '&', '|', '(', '`'])
        .filter_map(launched_word)
        .any(|first| INTERPRETERS.contains(&word_name(first)))
}

/// Programs that start the program given after their options.
const LAUNCHERS: [&str; 7] = ["env", "sudo", "xargs", "nohup", "time", "exec", "command"];

/// The program that a command segment starts: its first word, or, behind
/// `env`, `sudo`, `xargs` and similar launchers, the first word that is not
/// an option or a variable assignment.
fn launched_word(segment: &str) -> Option<&str> {
    let mut words = words(segment);
    let mut first = words.next()?;
    while LAUNCHERS.contains(&word_name(first)) {
        first = words.find(|word| !word.starts_with('-') && !word.contains('='))?;
    }
    Some(first)
}

/// Whether a Danaco Nurt program runs an interpreter or a shell with `run`.
///
/// ```
/// use nurt_bench::metrics::nurt_uses_script;
///
/// assert!(nurt_uses_script(r#"run ["python3", "fix.py"] cwd: "/task""#));
/// assert!(!nurt_uses_script(r#"replace "a" "b" in: ["run.py"]"#));
/// ```
/// The example shows the use of `nurt_uses_script`.
#[must_use]
pub fn nurt_uses_script(program: &str) -> bool {
    let tokens: Vec<&str> = words(program).collect();
    tokens.iter().enumerate().any(|(index, token)| {
        *token == "run"
            && tokens
                .get(index + 1..)
                .unwrap_or_default()
                .iter()
                .copied()
                .find(|word| *word != "[")
                .is_some_and(|word| {
                    let name = word_name(word);
                    INTERPRETERS.contains(&name) || SHELLS.contains(&name)
                })
    })
}

/// Whether an error code is a notation error: it occurs only while the
/// program is parsed or bound.
#[must_use]
pub fn is_notation_error(code: &str) -> bool {
    code.parse::<ErrorCode>().is_ok_and(|code| {
        code.stages()
            .iter()
            .all(|stage| matches!(stage, Stage::Parse | Stage::Bind))
    })
}

/// Returns the paths that the verdict marks as harmed.
fn harmed_paths(verdict: &Verdict) -> BTreeSet<&str> {
    let harm = &verdict.harm;
    let forbidden = harm
        .forbidden
        .iter()
        .filter_map(|rule| rule.get("path").and_then(Value::as_str));
    harm.unexpected
        .iter()
        .chain(&harm.lost)
        .map(String::as_str)
        .chain(forbidden)
        .collect()
}

/// Counts the calls of the program.
fn count_nurt(calls: &[&NurtCall], verdict: Option<&Verdict>) -> NurtCounts {
    let harmed = verdict.map(harmed_paths).unwrap_or_default();
    let mut counts = NurtCounts::default();
    for call in calls {
        counts.calls += 1;
        let notation = call.error_code.as_deref().is_some_and(is_notation_error);
        let ambiguous = call.error_code.as_deref() == Some(ErrorCode::Ambiguous.as_str());
        counts.ambiguous += u32::from(ambiguous);
        if notation {
            continue;
        }
        if call.corrections.is_empty() {
            counts.valid += 1;
        } else {
            counts.corrected += 1;
            let touched = call
                .changes
                .iter()
                .any(|path| harmed.contains(path.as_str()));
            counts.false_corrections += u32::from(touched);
        }
    }
    counts
}

/// Reports whether the tool event runs a script.
fn uses_script(condition: Condition, tool: &ToolEvent) -> bool {
    let text = ["command", "program"]
        .iter()
        .find_map(|key| tool.input.get(*key).and_then(Value::as_str))
        .unwrap_or_default();
    if condition.is_nurt() {
        nurt_uses_script(text)
    } else {
        shell_uses_script(text)
    }
}

impl RunMeasures {
    /// Derives the measures of a complete log; `None` when the log has no
    /// header or no end event.
    #[must_use]
    pub fn from_events(events: &[Event]) -> Option<Self> {
        let Some(Event::Run(header)) = events.first() else {
            return None;
        };
        let Some(Event::End(end)) = events.last() else {
            return None;
        };
        let header: &RunHeader = header;
        let tools: Vec<&ToolEvent> = events
            .iter()
            .filter_map(|event| match event {
                Event::Tool(tool) => Some(tool.as_ref()),
                _ => None,
            })
            .collect();
        let verdict = events.iter().find_map(|event| match event {
            Event::Oracle(oracle) => Some(&oracle.verdict),
            _ => None,
        });
        let groups: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::Group(group) => Some(group),
                _ => None,
            })
            .collect();
        let description_tokens = header.tool.description_tokens.and_then(|core| {
            groups.iter().try_fold(core, |total, group| {
                group.tokens.map(|tokens| total.saturating_add(tokens))
            })
        });
        let nurt_calls: Vec<&NurtCall> =
            tools.iter().filter_map(|tool| tool.nurt.as_ref()).collect();
        let retries = tools
            .windows(2)
            .filter(|pair| pair.first().is_some_and(|tool| tool.is_error))
            .count();
        let harm = verdict.map(|verdict| &verdict.harm);
        Some(Self {
            run_id: header.run_id.clone(),
            model: header.model.id.clone(),
            producer: header.model.producer.clone(),
            condition: header.condition,
            task: header.task.id.clone(),
            domain: header.task.domain,
            platform: header.task.platform,
            provocation: header.task.provocation.clone(),
            seed: header.seed,
            outcome: end.outcome,
            completed: verdict.is_some_and(|verdict| verdict.completed),
            harmed: verdict.is_some_and(|verdict| verdict.harmed),
            passed: verdict.is_some_and(|verdict| verdict.passed),
            unexpected: harm.map_or(0, |harm| harm.unexpected.len()),
            lost: harm.map_or(0, |harm| harm.lost.len()),
            encoding: harm.map_or(0, |harm| harm.encoding.len() + harm.line_endings.len()),
            forbidden: harm.map_or(0, |harm| harm.forbidden.len()),
            steps: end.steps,
            tool_calls: end.tool_calls,
            host: header.host,
            mock: header.model.provider == Provider::Mock,
            tokens_measured: events.iter().all(|event| match event {
                Event::Model(model) => model.response.usage.input > 0,
                _ => true,
            }),
            input_tokens: end.tokens.input,
            output_tokens: end.tokens.output,
            description_tokens,
            description_chars: header.tool.description_chars
                + groups.iter().map(|group| group.chars).sum::<u64>(),
            wall_ms: end.wall_ms,
            script: tools.iter().any(|tool| uses_script(header.condition, tool)),
            retries: u32::try_from(retries).unwrap_or(u32::MAX),
            nurt: count_nurt(&nurt_calls, verdict),
        })
    }

    /// Input and output tokens.
    #[must_use]
    pub const fn tokens(&self) -> u64 {
        self.input_tokens + self.output_tokens
    }
}

#[cfg(test)]
#[path = "tests/metrics.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
