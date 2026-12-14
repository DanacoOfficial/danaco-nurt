// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bench::replacement::classify
// Responsibility:   Classification of the statements of a migration report by the way Danaco Nurt runs them.
// Dependencies:     error
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Classification of the statements of a migration report by the way Danaco
//! Nurt runs them.
//!
//! A migration report (`nurt-migrate-report/1`, produced by `nurt migrate
//! --format json`) has one item per statement. The classes, from the best to
//! the worst:
//!
//! | Class | Meaning |
//! |---|---|
//! | `native` | The statement is translated to Nurt commands only. |
//! | `run` | The statement is translated and runs a program with `run` and no shell. |
//! | `needs_base` | The statement depends on the current directory; the call parameter `base` supplies it. |
//! | `requires_shell` | The statement is a shell construct without translation, or the translation runs a shell (`run ["bash", "-c", ...]`, `run ["sh", "-c", ...]`, `run ["pwsh", "-Command", ...]`, `run ["cmd", "/C", ...]`, or the parameter `shell:`). |
//! | `rejected` | The statement is refused: an unknown flag, program, operand or an unsupported form. |
//!
//! The class of a command or script is the worst class of its statements.

use std::collections::BTreeSet;

use regex::Regex;
use serde_json::Value;

use crate::error::Result;

/// Reasons of an untranslated statement that name a construct of the shell
/// language without a translation.
const SHELL_REASONS: [&str; 10] = [
    "loop",
    "condition",
    "function",
    "block",
    "eval",
    "source",
    "parameters",
    "control",
    "or_list",
    "here_document",
];

/// Problem tags that a call parameter `base` resolves.
const BASE_TAGS: [&str; 4] = [
    "working_directory",
    "relative_path",
    "no_current_directory",
    "repository_directory",
];

/// First words that do not name the program of a statement.
const PREFIX_WORDS: [&str; 7] = ["sudo", "time", "env", "nohup", "exec", "command", "builtin"];

/// Text that the measure puts before a single-line command so that the
/// relative paths and programs of the command have a working directory.
pub const WORK_PREFIX: &str = "cd /home/user/work && ";

/// Characters removed from the start of the first word of a statement.
const WORD_PREFIX_CHARACTERS: &str = "({\"'`$";

/// Class of a statement, a command or a script.
///
/// The variants are ordered from the best to the worst class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Class {
    /// Translated to Nurt commands only.
    Native,
    /// Translated to `run` without a shell.
    Run,
    /// Depends on the current directory, which the parameter `base` supplies.
    NeedsBase,
    /// Needs a shell.
    RequiresShell,
    /// Refused by the translation.
    Rejected,
}

impl Class {
    /// All classes, from the best to the worst.
    pub const ALL: [Self; 5] = [
        Self::Native,
        Self::Run,
        Self::NeedsBase,
        Self::RequiresShell,
        Self::Rejected,
    ];

    /// Returns the name used in reports.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Run => "run",
            Self::NeedsBase => "needs_base",
            Self::RequiresShell => "requires_shell",
            Self::Rejected => "rejected",
        }
    }
}

/// Classification of one statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemVerdict {
    /// Class of the statement.
    pub class: Class,
    /// Key of the gap that the statement shows, when it has one.
    pub gap: Option<String>,
    /// Whether the statement is translated.
    pub translated: bool,
    /// Name of the shell interpreter that the translation runs, when it runs
    /// one in any form.
    pub interpreter: Option<String>,
}

/// Classifier of migration report items; holds the compiled patterns.
#[derive(Debug, Clone)]
pub struct Classifier {
    run: Regex,
    interpreter: Regex,
    shell_run: Regex,
    shell_parameter: Regex,
    problem_tag: Regex,
    assignment: Regex,
}

impl Classifier {
    /// Compiles the patterns of the classifier.
    ///
    /// # Errors
    ///
    /// Returns [`crate::BenchError::Pattern`] when a pattern is invalid.
    pub fn new() -> Result<Self> {
        Ok(Self {
            run: Regex::new(r"\brun\s*\[")?,
            interpreter: Regex::new(
                r#"\brun\s*\[\s*"(?:[^"\\]*/)?(bash|sh|dash|zsh|ksh|fish|pwsh|powershell|cmd)(?:\.exe)?""#,
            )?,
            shell_run: Regex::new(
                r#"\brun\s*\[\s*"(?:[^"\\]*/)?(bash|sh|dash|zsh|ksh|fish|pwsh|powershell|cmd)(?:\.exe)?"\s*,\s*"(?:-[a-z]*c|-(?i:command)|/[cC])""#,
            )?,
            shell_parameter: Regex::new(r"\bshell\s*:")?,
            problem_tag: Regex::new(r"\(([a-z_]+)\)\s*$")?,
            assignment: Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*=")?,
        })
    }

    /// Classifies one item of a migration report.
    #[must_use]
    pub fn classify_item(&self, item: &Value) -> ItemVerdict {
        let status = text_of(item, "status");
        if status == "translated" || status == "assumption" {
            return self.classify_translated(text_of(item, "output"));
        }
        let code = text_of(item, "code");
        let reason = text_of(item, "reason");
        let problem = text_of(item, "problem").trim();
        let tag = self
            .problem_tag
            .captures(problem)
            .and_then(|captures| captures.get(1))
            .map_or("", |found| found.as_str());
        if code == "E_PATH_RELATIVE" || reason == "current_directory" || BASE_TAGS.contains(&tag) {
            let label = if tag.is_empty() { code } else { tag };
            return untranslated(Class::NeedsBase, format!("base: {label}"));
        }
        if SHELL_REASONS.contains(&reason) {
            return untranslated(Class::RequiresShell, reason.to_owned());
        }
        let label = [tag, code, reason, "unknown"]
            .into_iter()
            .find(|candidate| !candidate.is_empty())
            .unwrap_or("unknown");
        let source = text_of(item, "source");
        let word = self.first_word(source.strip_prefix(WORK_PREFIX).unwrap_or(source));
        untranslated(Class::Rejected, format!("{label}: {word}"))
    }

    /// Classifies a command from its migration report.
    ///
    /// Returns the worst class of the statements and the keys of the gaps of
    /// the statements that need a shell or are rejected. A missing report is
    /// a rejected command.
    #[must_use]
    pub fn classify_command(&self, report: Option<&Value>) -> (Class, BTreeSet<String>) {
        let Some(items) = report
            .and_then(|value| value.get("items"))
            .and_then(Value::as_array)
        else {
            return (
                Class::Rejected,
                BTreeSet::from(["migrate-failure".to_owned()]),
            );
        };
        let mut worst = Class::Native;
        let mut gaps = BTreeSet::new();
        for item in items {
            let verdict = self.classify_item(item);
            worst = worst.max(verdict.class);
            gaps.extend(
                verdict
                    .gap
                    .filter(|_| verdict.class >= Class::RequiresShell),
            );
        }
        (worst, gaps)
    }

    /// Returns the program name of a statement: the first word that is not
    /// an assignment or a prefix such as `sudo`, without directories.
    #[must_use]
    pub fn first_word(&self, source: &str) -> String {
        for token in source.split_whitespace() {
            if self.assignment.is_match(token) || PREFIX_WORDS.contains(&token) {
                continue;
            }
            let trimmed = token
                .trim_start_matches(|character: char| WORD_PREFIX_CHARACTERS.contains(character));
            let word = trimmed.rsplit('/').next().unwrap_or("");
            return if word.is_empty() {
                "?".to_owned()
            } else {
                word.to_owned()
            };
        }
        "?".to_owned()
    }

    /// Classifies the translated output of an item.
    fn classify_translated(&self, output: &str) -> ItemVerdict {
        let interpreter = self
            .interpreter
            .captures(output)
            .and_then(|captures| captures.get(1))
            .map(|found| found.as_str().to_owned());
        if let Some(found) = self
            .shell_run
            .captures(output)
            .and_then(|captures| captures.get(1))
        {
            return ItemVerdict {
                class: Class::RequiresShell,
                gap: Some(format!("shell-invocation: {}", found.as_str())),
                translated: true,
                interpreter,
            };
        }
        if self.shell_parameter.is_match(output) {
            return ItemVerdict {
                class: Class::RequiresShell,
                gap: Some("shell-invocation: shell parameter".to_owned()),
                translated: true,
                interpreter,
            };
        }
        let class = if self.run.is_match(output) {
            Class::Run
        } else {
            Class::Native
        };
        ItemVerdict {
            class,
            gap: None,
            translated: true,
            interpreter,
        }
    }
}

/// Builds the verdict of an item that has no translation.
fn untranslated(class: Class, gap: String) -> ItemVerdict {
    ItemVerdict {
        class,
        gap: Some(gap),
        translated: false,
        interpreter: None,
    }
}

/// Returns the text under the key, or an empty text.
fn text_of<'a>(item: &'a Value, key: &str) -> &'a str {
    item.get(key).and_then(Value::as_str).unwrap_or("")
}

#[cfg(test)]
#[path = "tests/classify.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
