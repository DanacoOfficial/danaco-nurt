// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::classify::transient
// Responsibility:   Rule table `nurt-transient-rules/1`: transient failures of programs and command lines that are safe to repeat.
// Dependencies:     regex, serde
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Rule table `nurt-transient-rules/1`: transient failures of programs and
//! command lines that are safe to repeat.
//!
//! The table is data (`data/transient-rules.toml`); the same output always
//! gives the same decision. `[[transient]]` rules name the causes a repeated
//! run can overcome, `[[never]]` rules name output that is never repeated
//! (compiler errors, failed tests) and `[[idempotent]]` rules name command
//! lines whose repetition after a change of files is harmless.

use regex::Regex;
use serde::Deserialize;

use super::argv::invocations;
use super::table::Rule;

/// Format name of the table.
const FORMAT: &str = "nurt-transient-rules/1";

/// The table built into the program.
const TABLE: &str = include_str!("../../data/transient-rules.toml");

/// Number of last output lines the rules are matched against.
pub(crate) const TAIL_LINES: usize = 200;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    format: String,
    #[serde(default)]
    transient: Vec<OutputRuleEntry>,
    #[serde(default)]
    never: Vec<OutputRuleEntry>,
    #[serde(default)]
    idempotent: Vec<CommandRuleEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OutputRuleEntry {
    name: String,
    pattern: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CommandRuleEntry {
    pattern: String,
}

/// Decision of the table about the output of a failed run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Judgement {
    /// A transient cause matched; the name of the rule.
    Transient(String),
    /// Output that is never repeated matched; the name of the rule.
    Never(String),
    /// No rule matched.
    Unknown,
}

/// Compiled rule on output text.
#[derive(Debug, Clone)]
struct OutputRule {
    name: String,
    regex: Regex,
}

/// Compiled table.
#[derive(Debug, Clone)]
pub(crate) struct TransientRules {
    transient: Vec<OutputRule>,
    never: Vec<OutputRule>,
    idempotent: Vec<Rule>,
}

impl TransientRules {
    /// Table built into the program, parsed once; `None` only when the
    /// embedded table is malformed, which the tests exclude.
    pub(crate) fn builtin() -> Option<&'static Self> {
        static RULES: std::sync::OnceLock<Option<TransientRules>> = std::sync::OnceLock::new();
        RULES.get_or_init(|| Self::load(TABLE).ok()).as_ref()
    }

    /// Compiles a table.
    pub(crate) fn load(text: &str) -> Result<Self, String> {
        let document: Document = toml::from_str(text).map_err(|error| error.to_string())?;
        if document.format != FORMAT {
            return Err(format!(
                "unknown table format `{}`, expected `{FORMAT}`",
                document.format
            ));
        }
        Ok(Self {
            transient: compile(document.transient)?,
            never: compile(document.never)?,
            idempotent: document
                .idempotent
                .iter()
                .map(|entry| Rule::from_pattern(&entry.pattern))
                .collect::<Result<Vec<_>, _>>()?,
        })
    }

    /// Decision about the output of a failed run: the last
    /// [`TAIL_LINES`] lines are matched, `never` rules first.
    pub(crate) fn judge(&self, output: &str) -> Judgement {
        let tail = last_lines(output, TAIL_LINES);
        if let Some(rule) = self.never.iter().find(|rule| rule.regex.is_match(tail)) {
            return Judgement::Never(rule.name.clone());
        }
        match self.transient.iter().find(|rule| rule.regex.is_match(tail)) {
            Some(rule) => Judgement::Transient(rule.name.clone()),
            None => Judgement::Unknown,
        }
    }

    /// Whether the command line `argv` (program first), also behind wrappers
    /// such as `sudo` or `timeout`, matches an `[[idempotent]]` rule.
    pub(crate) fn is_idempotent(&self, argv: &[String]) -> bool {
        let Some(tables) = super::builtin() else {
            return false;
        };
        let chain = invocations(argv, &tables.wrappers, &tables.value_options);
        chain.iter().any(|invocation| {
            self.idempotent
                .iter()
                .any(|rule| rule.matches(invocation).is_some())
        })
    }
}

/// Compiles the entries into output rules.
fn compile(entries: Vec<OutputRuleEntry>) -> Result<Vec<OutputRule>, String> {
    entries
        .into_iter()
        .map(|entry| {
            Regex::new(&entry.pattern)
                .map(|regex| OutputRule {
                    name: entry.name.clone(),
                    regex,
                })
                .map_err(|error| format!("rule `{}`: {error}", entry.name))
        })
        .collect()
}

/// The last `count` lines of `text`.
fn last_lines(text: &str, count: usize) -> &str {
    let text = text.trim_end_matches('\n');
    match text.rmatch_indices('\n').nth(count.saturating_sub(1)) {
        Some((index, _)) => &text[index + 1..],
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Corpus of the table: output and the decision the table must give.
    const CORPUS: &str = include_str!("../../data/transient-corpus.toml");

    #[derive(Debug, Deserialize)]
    struct Corpus {
        format: String,
        case: Vec<Case>,
    }

    #[derive(Debug, Deserialize)]
    struct Case {
        text: String,
        expect: String,
    }

    /// Returns the built-in rules of transient failures.
    fn rules() -> &'static TransientRules {
        TransientRules::builtin().unwrap()
    }

    /// Returns the readable description of the judgement.
    fn describe(judgement: &Judgement) -> String {
        match judgement {
            Judgement::Transient(name) => name.clone(),
            Judgement::Never(name) => format!("never:{name}"),
            Judgement::Unknown => "none".to_owned(),
        }
    }

    /// Covers the case: the built in table is well formed.
    #[test]
    fn the_built_in_table_is_well_formed() {
        let rules = rules();
        assert!(rules.transient.len() >= 7);
        assert_eq!(rules.never.len(), 2);
        assert!(!rules.idempotent.is_empty());
    }

    /// Covers the case: the corpus gets the expected decision.
    #[test]
    fn the_corpus_gets_the_expected_decision() {
        let corpus: Corpus = toml::from_str(CORPUS).unwrap();
        assert_eq!(corpus.format, "nurt-transient-corpus/1");
        assert!(corpus.case.len() >= 30);
        let wrong: Vec<String> = corpus
            .case
            .iter()
            .filter_map(|case| {
                let found = describe(&rules().judge(&case.text));
                (found != case.expect)
                    .then(|| format!("{:?}: {found}, expected {}", case.text, case.expect))
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Covers the case: every transient rule is covered by a positive case.
    #[test]
    fn every_transient_rule_is_covered_by_a_positive_case() {
        let corpus: Corpus = toml::from_str(CORPUS).unwrap();
        for rule in &rules().transient {
            assert!(
                corpus.case.iter().any(|case| case.expect == rule.name),
                "no corpus case for `{}`",
                rule.name
            );
        }
        for rule in &rules().never {
            let expected = format!("never:{}", rule.name);
            assert!(
                corpus.case.iter().any(|case| case.expect == expected),
                "no corpus case for `{expected}`"
            );
        }
    }

    /// Covers the case: only the last lines are matched.
    #[test]
    fn only_the_last_lines_are_matched() {
        let mut text = String::from("Connection reset by peer\n");
        for index in 0..TAIL_LINES {
            text.push_str(&format!("line {index}\n"));
        }
        assert_eq!(rules().judge(&text), Judgement::Unknown);
        text.push_str("ETIMEDOUT\n");
        assert_eq!(
            rules().judge(&text),
            Judgement::Transient("ETIMEDOUT".to_owned())
        );
    }

    /// Covers the case: the last lines of a text are cut on a line boundary.
    #[test]
    fn the_last_lines_of_a_text_are_cut_on_a_line_boundary() {
        assert_eq!(last_lines("a\nb\nc\n", 2), "b\nc");
        assert_eq!(last_lines("a\nb\nc", 3), "a\nb\nc");
        assert_eq!(last_lines("a\nb\nc", 10), "a\nb\nc");
        assert_eq!(last_lines("", 5), "");
    }

    /// Covers the case: commands that are safe to repeat are idempotent also behind wrappers.
    #[test]
    fn commands_that_are_safe_to_repeat_are_idempotent_also_behind_wrappers() {
        let rules = rules();
        let idempotent = |argv: &[&str]| {
            let argv: Vec<String> = argv.iter().map(|arg| (*arg).to_owned()).collect();
            rules.is_idempotent(&argv)
        };
        assert!(idempotent(&["cargo", "fetch"]));
        assert!(idempotent(&["cargo", "build", "--release"]));
        assert!(idempotent(&["sudo", "-u", "ci", "npm", "ci"]));
        assert!(idempotent(&["timeout", "60", "git", "fetch", "origin"]));
        assert!(idempotent(&["pip", "install", "-r", "requirements.txt"]));
        assert!(!idempotent(&["cargo", "publish"]));
        assert!(!idempotent(&["git", "push"]));
        assert!(!idempotent(&["curl", "-X", "POST", "https://example.org"]));
        assert!(!idempotent(&[]));
    }

    /// Covers the case: a malformed table is refused.
    #[test]
    fn a_malformed_table_is_refused() {
        assert!(TransientRules::load("format = \"other/1\"").is_err());
        let bad_regex =
            "format = \"nurt-transient-rules/1\"\n[[transient]]\nname = \"x\"\npattern = \"(\"";
        assert!(TransientRules::load(bad_regex).is_err());
        let bad_command =
            "format = \"nurt-transient-rules/1\"\n[[idempotent]]\npattern = \"curl x=y|\"";
        assert!(TransientRules::load(bad_command).is_err());
        let unknown_key = "format = \"nurt-transient-rules/1\"\n[[never]]\nname = \"x\"\npattern = \"y\"\nextra = 1";
        assert!(TransientRules::load(unknown_key).is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
