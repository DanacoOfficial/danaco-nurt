// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bench::replacement::measure
// Responsibility:   Computation of the measures M1, M2 and M3 of the shell replacement.
// Dependencies:     classify, corpus, driver, error
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Computation of the measures M1, M2 and M3 of the shell replacement.
//!
//! | Measure | Subject | Result |
//! |---|---|---|
//! | M1 | commands of agents | class of every command, weighted by its frequency, and the ranked gaps |
//! | M2 | reference tasks | calls and characters of the bash and Nurt solutions |
//! | M3 | scripts | number of scripts that `nurt migrate` translates in whole, and the ranked gaps |
//!
//! The result depends only on the corpus and on the answers of `nurt`; it does
//! not depend on the number of threads, on the time or on the machine.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::error::{BenchError, Result};
use crate::replacement::classify::{Class, Classifier, WORK_PREFIX};
use crate::replacement::corpus::{
    CommandRecord, Language, ReferenceTask, ScriptFile, Shell, load_commands, load_scripts,
    load_tasks,
};
use crate::replacement::driver::{Migrator, parallel_map};

/// Name and version of the JSON form of the report.
pub const FORMAT: &str = "nurt-shell-replacement/1";

/// Longest example of a gap, in characters.
const EXAMPLE_LIMIT: usize = 160;

/// Key of the gap of a command or script that `nurt migrate` could not
/// translate at all.
const MIGRATE_FAILURE_GAP: &str = "migrate-failure";

/// Options of a measurement.
#[derive(Debug, Clone)]
pub struct Options {
    /// Corpus directory with `agent-commands`, `scripts` and `reference-tasks`.
    pub corpus: PathBuf,
    /// Further directories with command files of the format of
    /// `agent-commands`, for example the private commands of the user.
    pub extra_commands: Vec<PathBuf>,
    /// The `nurt` executable that translates the corpus.
    pub nurt: PathBuf,
    /// Number of threads that call `nurt`.
    pub jobs: usize,
    /// Whether every Nurt call of a reference task is checked with `nurt check`.
    pub check_tasks: bool,
    /// Number of the first commands and scripts to measure; 0 measures all.
    pub limit: usize,
}

/// Counts of statements, commands or scripts by class.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ClassCounts {
    /// Translated to Nurt commands only.
    pub native: u64,
    /// Translated to `run` without a shell.
    pub run: u64,
    /// Depend on the current directory, which the parameter `base` supplies.
    pub needs_base: u64,
    /// Need a shell.
    pub requires_shell: u64,
    /// Refused by the translation.
    pub rejected: u64,
}

impl ClassCounts {
    /// Adds `amount` to the count of `class`.
    pub fn add(&mut self, class: Class, amount: u64) {
        match class {
            Class::Native => self.native += amount,
            Class::Run => self.run += amount,
            Class::NeedsBase => self.needs_base += amount,
            Class::RequiresShell => self.requires_shell += amount,
            Class::Rejected => self.rejected += amount,
        }
    }

    /// Returns the sum of all counts.
    #[must_use]
    pub const fn total(&self) -> u64 {
        self.native + self.run + self.needs_base + self.requires_shell + self.rejected
    }

    /// Returns the count of the classes that need no shell.
    #[must_use]
    pub const fn passing(&self) -> u64 {
        self.native + self.run + self.needs_base
    }
}

/// Counts by class of the distinct commands and of their occurrences.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CountPair {
    /// Every distinct command counts once.
    pub unique: ClassCounts,
    /// Every command counts as many times as it occurs.
    pub weighted: ClassCounts,
}

/// One gap: a form that blocks commands or scripts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GapRow {
    /// Key of the gap.
    pub key: String,
    /// Occurrences of the blocked commands, or number of blocked scripts.
    pub occurrences: u64,
    /// Number of distinct blocked commands or scripts.
    pub commands: u64,
    /// The shortest blocked command or script, on one line.
    pub example: String,
}

/// Result of the measure M1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct M1Report {
    /// Counts of all sources.
    pub total: CountPair,
    /// Counts of each source.
    pub by_source: BTreeMap<String, CountPair>,
    /// Gaps, the most frequent first.
    pub gaps: Vec<GapRow>,
}

/// Sums of the calls and characters of the solutions of reference tasks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TaskTotals {
    /// Number of tasks.
    pub tasks: u64,
    /// Calls of the bash tool.
    pub bash_calls: u64,
    /// Characters of the calls of the bash tool.
    pub bash_chars: u64,
    /// Calls of the Nurt tool.
    pub nurt_calls: u64,
    /// Characters of the calls of the Nurt tool.
    pub nurt_chars: u64,
}

/// Calls and characters of one reference task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskRow {
    /// Identifier of the task.
    pub id: String,
    /// Category of the task.
    pub category: String,
    /// Calls of the bash tool.
    pub bash_calls: u64,
    /// Characters of the calls of the bash tool.
    pub bash_chars: u64,
    /// Calls of the Nurt tool.
    pub nurt_calls: u64,
    /// Characters of the calls of the Nurt tool.
    pub nurt_chars: u64,
}

/// Result of checking the Nurt calls of the reference tasks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Validation {
    /// Number of the checked calls.
    pub checked: u64,
    /// Refused calls, each as `task#number: diagnostic`.
    pub failed: Vec<String>,
}

/// Result of the measure M2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct M2Report {
    /// Rows of the tasks, sorted by identifier.
    pub tasks: Vec<TaskRow>,
    /// Sums by category.
    pub categories: BTreeMap<String, TaskTotals>,
    /// Sums of all tasks.
    pub total: TaskTotals,
    /// Whether the Nurt solutions need no more calls than the bash solutions.
    pub calls_not_more_than_bash: bool,
    /// Number of tasks whose Nurt solution needs more calls than the bash one.
    pub tasks_with_more_calls: u64,
    /// Characters of the Nurt calls per thousand characters of the bash calls.
    pub chars_permille: u64,
    /// Result of checking the Nurt calls; absent without the option.
    pub validation: Option<Validation>,
}

/// Counts of scripts and of the scripts translated in whole.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct WholeCounts {
    /// Number of scripts.
    pub scripts: u64,
    /// Number of scripts translated in whole.
    pub whole: u64,
}

/// Result of the migration of one script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScriptRow {
    /// Path of the script below the script directory.
    pub name: String,
    /// First component of the name.
    pub group: String,
    /// Language of the script.
    pub language: String,
    /// Number of statements of the script.
    pub statements: u64,
    /// Number of statements that are not translated.
    pub untranslated: u64,
    /// Number of statements whose translation runs a shell interpreter.
    pub interpreter_runs: u64,
    /// Whether the script is translated in whole.
    pub whole: bool,
}

/// Result of the measure M3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct M3Report {
    /// Counts by group of scripts.
    pub groups: BTreeMap<String, WholeCounts>,
    /// Counts by set of scripts.
    pub by_set: BTreeMap<String, WholeCounts>,
    /// Rows of the scripts, sorted by name.
    pub scripts: Vec<ScriptRow>,
    /// Gaps, the most frequent first.
    pub gaps: Vec<GapRow>,
}

/// Size of the measured corpus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CorpusInfo {
    /// Number of distinct commands.
    pub records: u64,
    /// Number of occurrences of the commands.
    pub occurrences: u64,
    /// Number of scripts.
    pub scripts: u64,
    /// Number of reference tasks.
    pub tasks: u64,
}

/// Report of a measurement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    /// Name and version of the format, [`FORMAT`].
    pub format: String,
    /// Output of `nurt -V`.
    pub nurt_version: String,
    /// Size of the corpus.
    pub corpus: CorpusInfo,
    /// Result of M1.
    pub m1: M1Report,
    /// Result of M2.
    pub m2: M2Report,
    /// Result of M3.
    pub m3: M3Report,
}

/// Measures M1, M2 and M3 with the options.
///
/// # Errors
///
/// Returns an error when the corpus cannot be read, when `nurt` cannot be
/// run or when a worker thread fails.
pub fn run(options: &Options) -> Result<Report> {
    let mut records = load_commands(&options.corpus, &options.extra_commands)?;
    let mut scripts = load_scripts(&options.corpus)?;
    let tasks = load_tasks(&options.corpus)?;
    if options.limit > 0 {
        records.truncate(options.limit);
        scripts.truncate(options.limit);
    }
    let work = tempfile::tempdir()
        .map_err(|source| BenchError::io(Path::new("temporary directory"), source))?;
    let migrator = Migrator::new(options.nurt.clone(), work.path())?;
    let classifier = Classifier::new()?;
    let nurt_version = migrator.version()?;
    let corpus = CorpusInfo {
        records: records.len() as u64,
        occurrences: records.iter().map(|record| record.count).sum(),
        scripts: scripts.len() as u64,
        tasks: tasks.len() as u64,
    };
    Ok(Report {
        format: FORMAT.to_owned(),
        nurt_version,
        corpus,
        m1: measure_commands(&migrator, &classifier, &records, options.jobs)?,
        m2: measure_tasks(&migrator, &tasks, options.check_tasks)?,
        m3: measure_scripts(&migrator, &classifier, &scripts, options.jobs)?,
    })
}

/// Measures M1: classifies every command of the records.
///
/// A single-line bash command is translated with the prefix
/// `cd /home/user/work && `, which stands for the working directory that the
/// tool of an agent has; every other command is translated as it is.
///
/// # Errors
///
/// Returns an error when a worker thread fails.
pub fn measure_commands(
    migrator: &Migrator,
    classifier: &Classifier,
    records: &[CommandRecord],
    jobs: usize,
) -> Result<M1Report> {
    let verdicts = parallel_map(records, jobs, |index, record| {
        let language = match record.shell {
            Shell::Bash => Language::Bash,
            Shell::Pwsh => Language::PowerShell,
            Shell::Cmd => Language::Cmd,
        };
        let report = migrator.migrate(index, &prepared(record), language, "command");
        classifier.classify_command(report.as_ref())
    })?;
    let mut total = CountPair::default();
    let mut by_source: BTreeMap<String, CountPair> = BTreeMap::new();
    let mut gaps = GapTable::default();
    for (record, (class, keys)) in records.iter().zip(verdicts) {
        total.unique.add(class, 1);
        total.weighted.add(class, record.count);
        let pair = by_source.entry(record.source.clone()).or_default();
        pair.unique.add(class, 1);
        pair.weighted.add(class, record.count);
        for key in keys {
            gaps.add(&key, record.count, &record.command);
        }
    }
    Ok(M1Report {
        total,
        by_source,
        gaps: gaps.ranked(),
    })
}

/// Measures M2: counts the calls and characters of the reference tasks and,
/// when `check` is set, checks every Nurt call with `nurt check -e`.
///
/// # Errors
///
/// Returns [`BenchError::Process`] when `nurt` cannot be run.
pub fn measure_tasks(
    migrator: &Migrator,
    tasks: &[ReferenceTask],
    check: bool,
) -> Result<M2Report> {
    let mut rows = Vec::with_capacity(tasks.len());
    let mut categories: BTreeMap<String, TaskTotals> = BTreeMap::new();
    let mut total = TaskTotals::default();
    let mut failed = Vec::new();
    let mut checked = 0_u64;
    for task in tasks {
        let row = TaskRow {
            id: task.id.clone(),
            category: task.category.clone(),
            bash_calls: task.bash.len() as u64,
            bash_chars: characters(&task.bash),
            nurt_calls: task.nurt.len() as u64,
            nurt_chars: characters(&task.nurt),
        };
        for sums in [
            categories.entry(task.category.clone()).or_default(),
            &mut total,
        ] {
            sums.tasks += 1;
            sums.bash_calls += row.bash_calls;
            sums.bash_chars += row.bash_chars;
            sums.nurt_calls += row.nurt_calls;
            sums.nurt_chars += row.nurt_chars;
        }
        rows.push(row);
        if check {
            for (number, call) in task.nurt.iter().enumerate() {
                checked += 1;
                let outcome = migrator.check(call)?;
                if !outcome.accepted {
                    failed.push(format!(
                        "{}#{}: {}",
                        task.id,
                        number + 1,
                        outcome.message.as_deref().unwrap_or("check failed")
                    ));
                }
            }
        }
    }
    let tasks_with_more_calls = rows
        .iter()
        .filter(|row| row.nurt_calls > row.bash_calls)
        .count() as u64;
    let chars_permille = (total.nurt_chars * 1000)
        .checked_div(total.bash_chars)
        .unwrap_or(0);
    Ok(M2Report {
        tasks: rows,
        categories,
        calls_not_more_than_bash: total.nurt_calls <= total.bash_calls,
        tasks_with_more_calls,
        chars_permille,
        total,
        validation: check.then_some(Validation { checked, failed }),
    })
}

/// Measures M3: migrates every script and records whether it is translated in
/// whole, that is without an untranslated statement and without a call of a
/// shell interpreter.
///
/// # Errors
///
/// Returns an error when a worker thread fails.
pub fn measure_scripts(
    migrator: &Migrator,
    classifier: &Classifier,
    scripts: &[ScriptFile],
    jobs: usize,
) -> Result<M3Report> {
    let reports = parallel_map(scripts, jobs, |index, script| {
        let bytes = fs::read(&script.path).ok()?;
        let text = String::from_utf8_lossy(&bytes);
        migrator.migrate(index, &text, script.language, &script.name)
    })?;
    let mut gaps = GapTable::default();
    let mut rows = Vec::with_capacity(scripts.len());
    let mut groups: BTreeMap<String, WholeCounts> = BTreeMap::new();
    let mut by_set: BTreeMap<String, WholeCounts> = BTreeMap::new();
    for (script, report) in scripts.iter().zip(reports) {
        let (summary, keys) = summarize_script(classifier, report.as_ref());
        let whole = summary.untranslated == 0 && summary.interpreter_runs == 0;
        rows.push(ScriptRow {
            name: script.name.clone(),
            group: script.group.clone(),
            language: script.language.option().to_owned(),
            statements: summary.statements,
            untranslated: summary.untranslated,
            interpreter_runs: summary.interpreter_runs,
            whole,
        });
        for counts in [
            groups.entry(script.group.clone()).or_default(),
            by_set.entry(script.set.clone()).or_default(),
        ] {
            counts.scripts += 1;
            counts.whole += u64::from(whole);
        }
        for key in keys {
            gaps.add(&key, 1, &script.name);
        }
    }
    Ok(M3Report {
        groups,
        by_set,
        scripts: rows,
        gaps: gaps.ranked(),
    })
}

/// Counts of the statements of a migrated script.
#[derive(Debug, Default)]
struct ScriptSummary {
    statements: u64,
    untranslated: u64,
    interpreter_runs: u64,
}

/// Counts the statements of a migration report and collects the gap keys of
/// the script. A missing report is one untranslated statement.
fn summarize_script(
    classifier: &Classifier,
    report: Option<&Value>,
) -> (ScriptSummary, BTreeSet<String>) {
    let mut summary = ScriptSummary::default();
    let mut keys: BTreeSet<String> = BTreeSet::new();
    let Some(items) = report
        .and_then(|value| value.get("items"))
        .and_then(Value::as_array)
    else {
        summary.untranslated = 1;
        keys.insert(MIGRATE_FAILURE_GAP.to_owned());
        return (summary, keys);
    };
    for item in items {
        summary.statements += 1;
        let verdict = classifier.classify_item(item);
        summary.untranslated += u64::from(!verdict.translated);
        let runs_shell = verdict.interpreter.is_some()
            || (verdict.class == Class::RequiresShell && verdict.translated);
        if runs_shell {
            summary.interpreter_runs += 1;
            keys.insert(format!(
                "interpreter-run: {}",
                verdict.interpreter.as_deref().unwrap_or("shell")
            ));
        } else {
            keys.extend(verdict.gap);
        }
    }
    (summary, keys)
}

/// Returns the text that is translated for a command.
fn prepared(record: &CommandRecord) -> String {
    if record.shell == Shell::Bash
        && !record.command.contains('\n')
        && !record.command.trim_start().starts_with("cd ")
    {
        format!("{WORK_PREFIX}{}", record.command)
    } else {
        record.command.clone()
    }
}

/// Counts the characters of the calls.
fn characters(calls: &[String]) -> u64 {
    calls.iter().map(|call| call.chars().count() as u64).sum()
}

/// Gaps by key with the counts and the shortest example.
#[derive(Debug, Default)]
struct GapTable {
    rows: BTreeMap<String, GapRow>,
}

impl GapTable {
    /// Adds an occurrence of the gap with an example.
    fn add(&mut self, key: &str, occurrences: u64, example: &str) {
        let row = self.rows.entry(key.to_owned()).or_insert_with(|| GapRow {
            key: key.to_owned(),
            occurrences: 0,
            commands: 0,
            example: String::new(),
        });
        let flat = one_line(example);
        let first = row.commands == 0;
        row.occurrences += occurrences;
        row.commands += 1;
        if first || example_rank(&flat) < example_rank(&row.example) {
            row.example = flat;
        }
    }

    /// Returns the rows ranked by the number of occurrences.
    fn ranked(self) -> Vec<GapRow> {
        let mut rows: Vec<GapRow> = self.rows.into_values().collect();
        rows.sort_by(|left, right| {
            right
                .occurrences
                .cmp(&left.occurrences)
                .then(right.commands.cmp(&left.commands))
                .then_with(|| left.key.cmp(&right.key))
        });
        rows
    }
}

/// Returns the key that ranks an example by its length.
fn example_rank(text: &str) -> (usize, &str) {
    (text.chars().count(), text)
}

/// Returns the text as a single line.
fn one_line(text: &str) -> String {
    let flat = text.replace('\n', "\\n");
    if flat.chars().count() > EXAMPLE_LIMIT {
        flat.chars().take(EXAMPLE_LIMIT).collect()
    } else {
        flat
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: class counts add total and passing.
    #[test]
    fn class_counts_add_total_and_passing() {
        let mut counts = ClassCounts::default();
        counts.add(Class::Native, 2);
        counts.add(Class::Run, 3);
        counts.add(Class::NeedsBase, 4);
        counts.add(Class::RequiresShell, 5);
        counts.add(Class::Rejected, 6);
        assert_eq!(counts.total(), 20);
        assert_eq!(counts.passing(), 9);
    }

    /// Covers the case: gaps are ranked by occurrences then commands then key.
    #[test]
    fn gaps_are_ranked_by_occurrences_then_commands_then_key() {
        let mut table = GapTable::default();
        table.add("b", 2, "second\nline");
        table.add("a", 2, "zz");
        table.add("a", 1, "y");
        table.add("c", 9, "long example text");
        table.add("c", 0, "x");
        let rows = table.ranked();
        let keys: Vec<&str> = rows.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(keys, ["c", "a", "b"]);
        assert_eq!(rows[0].example, "x");
        assert_eq!(rows[1].example, "y");
        assert_eq!(rows[2].example, "second\\nline");
    }

    /// Covers the case: examples are cut to the limit.
    #[test]
    fn examples_are_cut_to_the_limit() {
        let long = "é".repeat(EXAMPLE_LIMIT + 10);
        assert_eq!(one_line(&long).chars().count(), EXAMPLE_LIMIT);
    }

    /// Covers the case: single line bash commands get the working directory.
    #[test]
    fn single_line_bash_commands_get_the_working_directory() {
        let record = |command: &str, shell| CommandRecord {
            command: command.to_owned(),
            shell,
            os: crate::replacement::corpus::SystemKind::Linux,
            source: "test".to_owned(),
            count: 1,
        };
        assert_eq!(
            prepared(&record("make", Shell::Bash)),
            "cd /home/user/work && make"
        );
        assert_eq!(
            prepared(&record("cd /a && make", Shell::Bash)),
            "cd /a && make"
        );
        assert_eq!(prepared(&record("a\nb", Shell::Bash)), "a\nb");
        assert_eq!(prepared(&record("Get-Date", Shell::Pwsh)), "Get-Date");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
