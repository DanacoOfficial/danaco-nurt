// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bench::replacement::classify
// Responsibility:   Classification of the statements of a migration report by the way Danaco Nurt runs them.
// Dependencies:     error
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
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

fn untranslated(class: Class, gap: String) -> ItemVerdict {
    ItemVerdict {
        class,
        gap: Some(gap),
        translated: false,
        interpreter: None,
    }
}

fn text_of<'a>(item: &'a Value, key: &str) -> &'a str {
    item.get(key).and_then(Value::as_str).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn classifier() -> Result<Classifier> {
        Classifier::new()
    }

    #[test]
    fn native_statement_has_no_gap() -> Result<()> {
        let verdict = classifier()?.classify_item(&json!({
            "status": "translated", "output": "list \"/srv\"", "source": "ls /srv"
        }));
        assert_eq!(verdict.class, Class::Native);
        assert_eq!(verdict.gap, None);
        assert!(verdict.translated);
        Ok(())
    }

    #[test]
    fn run_without_shell_is_run() -> Result<()> {
        let verdict = classifier()?.classify_item(&json!({
            "status": "assumption",
            "output": "run [\"cargo\", \"test\"] cwd: \"/home/user/work\""
        }));
        assert_eq!(verdict.class, Class::Run);
        assert_eq!(verdict.interpreter, None);
        Ok(())
    }

    #[test]
    fn explicit_shell_invocations_require_a_shell() -> Result<()> {
        let classifier = classifier()?;
        for (output, name) in [
            ("run [\"bash\", \"-c\", \"echo hi\"] cwd: \"/a\"", "bash"),
            ("run [\"/bin/sh\", \"-c\", \"echo hi\"] cwd: \"/a\"", "sh"),
            ("run [\"bash\", \"-lc\", \"echo hi\"] cwd: \"/a\"", "bash"),
            (
                "run [\"pwsh\", \"-Command\", \"Get-Date\"] cwd: \"/a\"",
                "pwsh",
            ),
            ("run [\"cmd\", \"/C\", \"dir\"] cwd: \"/a\"", "cmd"),
        ] {
            let verdict =
                classifier.classify_item(&json!({"status": "translated", "output": output}));
            assert_eq!(verdict.class, Class::RequiresShell, "{output}");
            assert_eq!(
                verdict.gap,
                Some(format!("shell-invocation: {name}")),
                "{output}"
            );
        }
        let parameter = classifier.classify_item(&json!({
            "status": "translated", "output": "run [\"make\"] cwd: \"/a\" shell: true"
        }));
        assert_eq!(parameter.class, Class::RequiresShell);
        Ok(())
    }

    #[test]
    fn running_a_script_file_is_a_run_with_an_interpreter() -> Result<()> {
        let verdict = classifier()?.classify_item(&json!({
            "status": "translated", "output": "run [\"bash\", \"/srv/x.sh\"] cwd: \"/srv\""
        }));
        assert_eq!(verdict.class, Class::Run);
        assert_eq!(verdict.interpreter.as_deref(), Some("bash"));
        Ok(())
    }

    #[test]
    fn untranslated_statements_are_classified_by_reason_and_tag() -> Result<()> {
        let classifier = classifier()?;
        let base = classifier.classify_item(&json!({
            "status": "impossible", "code": "E_PATH_RELATIVE", "reason": "current_directory",
            "problem": "relative path `a.txt` without the call parameter `base` (relative_path)"
        }));
        assert_eq!(base.class, Class::NeedsBase);
        assert_eq!(base.gap.as_deref(), Some("base: relative_path"));
        let construct = classifier.classify_item(&json!({
            "status": "impossible", "code": "E_UNCORRECTABLE", "reason": "loop",
            "problem": "loops have no equivalent"
        }));
        assert_eq!(construct.class, Class::RequiresShell);
        assert_eq!(construct.gap.as_deref(), Some("loop"));
        let stage = classifier.classify_item(&json!({
            "status": "impossible", "code": "E_UNCORRECTABLE", "reason": "rule",
            "problem": "`tail` after `|` has no translation (unsupported_stage)",
            "source": "FOO=1 /usr/bin/tail -n 3"
        }));
        assert_eq!(stage.class, Class::Rejected);
        assert_eq!(stage.gap.as_deref(), Some("unsupported_stage: tail"));
        Ok(())
    }

    #[test]
    fn command_takes_the_worst_class_and_collects_gaps() -> Result<()> {
        let classifier = classifier()?;
        let report = json!({"items": [
            {"status": "translated", "output": "list \"/srv\""},
            {"status": "impossible", "reason": "loop", "problem": "x"},
            {"status": "impossible", "code": "E_UNCORRECTABLE", "reason": "rule",
             "problem": "p (unknown_command)", "source": "frob"}
        ]});
        let (class, gaps) = classifier.classify_command(Some(&report));
        assert_eq!(class, Class::Rejected);
        assert_eq!(
            gaps.into_iter().collect::<Vec<_>>(),
            vec!["loop".to_owned(), "unknown_command: frob".to_owned()]
        );
        let (missing, keys) = classifier.classify_command(None);
        assert_eq!(missing, Class::Rejected);
        assert!(keys.contains("migrate-failure"));
        let (empty, none) = classifier.classify_command(Some(&json!({"items": []})));
        assert_eq!(empty, Class::Native);
        assert!(none.is_empty());
        Ok(())
    }

    #[test]
    fn first_word_skips_assignments_prefixes_and_directories() -> Result<()> {
        let classifier = classifier()?;
        assert_eq!(classifier.first_word("CI=1 sudo /usr/bin/npm test"), "npm");
        assert_eq!(classifier.first_word("(cd x"), "cd");
        assert_eq!(classifier.first_word(""), "?");
        Ok(())
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
