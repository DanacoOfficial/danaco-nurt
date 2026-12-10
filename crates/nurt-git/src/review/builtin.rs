// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::review::builtin
// Responsibility:   Built-in content rules of `git.review`: a table of data, matched against added lines.
// Dependencies:     nurt_contracts, regex, serde, toml
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Built-in content rules of `git.review`.
//!
//! The rules are a table of data, `data/review-rules.toml`, compiled into the
//! crate. They need no service and no network: `git.review` finds secrets and
//! work-in-progress markers in added lines with them alone. The rules of a
//! [`ReviewRuleProvider`] that the engine or an extension registers are
//! added to the built-in rules. The file `data/review-corpus.toml` holds the
//! lines that every rule must and must not report.
//!
//! A value that a rule found is never put into a finding as a whole: the
//! message gives the first characters and the length ([`redact`]).

use std::collections::BTreeMap;
use std::sync::LazyLock;

use nurt_contracts::record::FindingSeverity;
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::services::{ReviewRuleProvider, RuleSeverity};
use regex::bytes::Regex;
use serde::Deserialize;

use super::Check;

/// The table of the built-in rules.
const RULES: &str = include_str!("../../data/review-rules.toml");

/// Most characters of a value that [`redact`] shows.
const REDACT_PREFIX_MAX: usize = 4;

/// A content rule with its compiled pattern.
#[derive(Debug, Clone)]
pub(crate) struct ContentRule {
    /// Identifier, reported as the rule of a finding.
    pub(crate) id: String,
    /// Check the rule belongs to: [`Check::Secrets`] or [`Check::WorkMarkers`].
    pub(crate) check: Check,
    /// Severity of a finding.
    pub(crate) severity: FindingSeverity,
    /// Description in English.
    pub(crate) summary: String,
    pattern: Regex,
    group: usize,
    entropy_min: Option<f64>,
    placeholder: Option<Regex>,
}

/// What a rule found in a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    /// The value, as the rule defines it; for display through [`redact`] only.
    value: Vec<u8>,
}

impl Found {
    /// The value in the form a finding may carry.
    pub(crate) fn display(&self, rule: &ContentRule) -> String {
        if rule.check == Check::Secrets {
            redact(&self.value)
        } else {
            String::from_utf8_lossy(&self.value).into_owned()
        }
    }
}

impl ContentRule {
    /// The first value of `line` that the rule reports, or `None`.
    ///
    /// A value is left out when its entropy is below `entropy_min` or when it
    /// matches the placeholder pattern.
    pub(crate) fn find(&self, line: &[u8]) -> Option<Found> {
        for captures in self.pattern.captures_iter(line) {
            let Some(found) = captures.get(self.group).or_else(|| captures.get(0)) else {
                continue;
            };
            let value = found.as_bytes();
            if self
                .entropy_min
                .is_some_and(|minimum| entropy(value) < minimum)
            {
                continue;
            }
            if self
                .placeholder
                .as_ref()
                .is_some_and(|placeholder| placeholder.is_match(value))
            {
                continue;
            }
            return Some(Found {
                value: value.to_vec(),
            });
        }
        None
    }
}

#[derive(Debug, Deserialize)]
struct RuleFile {
    settings: SettingsDef,
    rule: Vec<RuleDef>,
}

#[derive(Debug, Deserialize)]
struct SettingsDef {
    placeholder: String,
}

#[derive(Debug, Deserialize)]
struct RuleDef {
    id: String,
    check: String,
    severity: String,
    summary: String,
    pattern: String,
    #[serde(default)]
    group: usize,
    entropy_min: Option<f64>,
}

/// Why the table of rules cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TableError(pub(crate) String);

/// Returns the severity with the given name when it exists.
fn severity(name: &str) -> Option<FindingSeverity> {
    match name {
        "error" => Some(FindingSeverity::Error),
        "warning" => Some(FindingSeverity::Warning),
        "info" => Some(FindingSeverity::Info),
        _ => None,
    }
}

/// The rules of the table `text`.
///
/// # Errors
///
/// [`TableError`] for a table that is not valid TOML, a rule with an unknown
/// check or severity, or a pattern that does not compile.
pub(crate) fn parse_table(text: &str) -> Result<Vec<ContentRule>, TableError> {
    let file: RuleFile = toml::from_str(text).map_err(|error| TableError(error.to_string()))?;
    let placeholder = Regex::new(&file.settings.placeholder)
        .map_err(|error| TableError(format!("placeholder pattern: {error}")))?;
    let mut rules = Vec::new();
    for def in file.rule {
        let check = match def.check.as_str() {
            "secrets" => Check::Secrets,
            "work_markers" => Check::WorkMarkers,
            other => {
                return Err(TableError(format!(
                    "rule `{}` has the unknown check `{other}`",
                    def.id
                )));
            }
        };
        let severity = severity(&def.severity).ok_or_else(|| {
            TableError(format!(
                "rule `{}` has the unknown severity `{}`",
                def.id, def.severity
            ))
        })?;
        let pattern = Regex::new(&def.pattern)
            .map_err(|error| TableError(format!("rule `{}`: {error}", def.id)))?;
        if def.group >= pattern.captures_len() {
            return Err(TableError(format!(
                "rule `{}` names the group {}, which its pattern does not have",
                def.id, def.group
            )));
        }
        rules.push(ContentRule {
            id: def.id,
            check,
            severity,
            summary: def.summary,
            pattern,
            group: def.group,
            entropy_min: def.entropy_min,
            placeholder: (check == Check::Secrets).then(|| placeholder.clone()),
        });
    }
    Ok(rules)
}

#[expect(
    clippy::panic,
    reason = "the table is a constant checked by the tests of this module"
)]
static BUILTIN: LazyLock<Vec<ContentRule>> = LazyLock::new(|| {
    parse_table(RULES).unwrap_or_else(|error| panic!("invalid table of review rules: {error:?}"))
});

/// The built-in rules, in the order of the table.
pub(crate) fn builtin() -> &'static [ContentRule] {
    &BUILTIN
}

/// The built-in rules and those of `provider`; an invalid pattern of the
/// provider is reported as a `source_unavailable` note and left out.
pub(crate) fn content_rules(
    provider: Option<&dyn ReviewRuleProvider>,
    notes: &mut Vec<NotableEntry>,
) -> Vec<ContentRule> {
    let mut rules = builtin().to_vec();
    let Some(provider) = provider else {
        return rules;
    };
    for rule in provider.rules() {
        match Regex::new(&rule.pattern) {
            Ok(pattern) => rules.push(ContentRule {
                id: rule.id,
                check: Check::Secrets,
                severity: match rule.severity {
                    RuleSeverity::Error => FindingSeverity::Error,
                    RuleSeverity::Warning => FindingSeverity::Warning,
                    _ => FindingSeverity::Info,
                },
                summary: rule.summary,
                pattern,
                group: 0,
                entropy_min: None,
                placeholder: None,
            }),
            Err(_) => {
                let mut note = NotableEntry::new(Notable::SourceUnavailable);
                note.detail = Some(format!(
                    "review rule `{}` has an invalid pattern and was not applied",
                    rule.id
                ));
                notes.push(note);
            }
        }
    }
    rules
}

/// Shannon entropy of `value` in bits per byte.
pub(crate) fn entropy(value: &[u8]) -> f64 {
    if value.is_empty() {
        return 0.0;
    }
    let mut counts: BTreeMap<u8, usize> = BTreeMap::new();
    for byte in value {
        *counts.entry(*byte).or_default() += 1;
    }
    let total = value.len() as f64;
    counts
        .values()
        .map(|count| {
            let share = *count as f64 / total;
            -share * share.log2()
        })
        .sum()
}

/// The first characters and the length of `value`, never the whole value.
///
/// Up to [`REDACT_PREFIX_MAX`] characters are shown, and no more than a
/// quarter of the value.
///
/// # Examples
///
/// ```text
/// redact(b"abcdefghijklmnop") == "abcd... (16 characters)"
/// redact(b"abcdefgh")         == "ab... (8 characters)"
/// redact(b"abc")              == "3 characters"
/// ```
/// The example shows the use of `redact`.
pub(crate) fn redact(value: &[u8]) -> String {
    let text = String::from_utf8_lossy(value);
    let length = text.chars().count();
    let keep = (length / 4).min(REDACT_PREFIX_MAX);
    if keep == 0 {
        return format!("{length} characters");
    }
    let prefix: String = text.chars().take(keep).collect();
    format!("{prefix}... ({length} characters)")
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    const CORPUS: &str = include_str!("../../data/review-corpus.toml");

    #[derive(Debug, Deserialize)]
    struct Corpus {
        case: Vec<Case>,
    }

    #[derive(Debug, Deserialize)]
    struct Case {
        rule: String,
        expect: bool,
        parts: Vec<String>,
    }

    /// Returns the cases of the test corpus.
    fn corpus() -> Vec<Case> {
        toml::from_str::<Corpus>(CORPUS).unwrap().case
    }

    /// Returns the built-in rule with the given identifier.
    fn rule(id: &str) -> &'static ContentRule {
        builtin().iter().find(|rule| rule.id == id).unwrap()
    }

    /// Covers the case: the table compiles and has unique identifiers.
    #[test]
    fn the_table_compiles_and_has_unique_identifiers() {
        let rules = parse_table(RULES).unwrap();
        let ids: BTreeSet<&str> = rules.iter().map(|rule| rule.id.as_str()).collect();
        assert_eq!(ids.len(), rules.len());
        assert!(rules.iter().any(|rule| rule.check == Check::Secrets));
        assert!(rules.iter().any(|rule| rule.check == Check::WorkMarkers));
    }

    /// Covers the case: the corpus holds a positive and a negative line for every rule.
    #[test]
    fn the_corpus_holds_a_positive_and_a_negative_line_for_every_rule() {
        let cases = corpus();
        for rule in builtin() {
            for expected in [true, false] {
                assert!(
                    cases
                        .iter()
                        .any(|case| case.rule == rule.id && case.expect == expected),
                    "rule `{}` has no corpus line with expect = {expected}",
                    rule.id
                );
            }
        }
        for case in &cases {
            assert!(
                builtin().iter().any(|rule| rule.id == case.rule),
                "the corpus names the unknown rule `{}`",
                case.rule
            );
        }
    }

    /// Covers the case: every rule reports the positive lines and leaves the negative ones.
    #[test]
    fn every_rule_reports_the_positive_lines_and_leaves_the_negative_ones() {
        for case in corpus() {
            let line = case.parts.concat();
            let found = rule(&case.rule).find(line.as_bytes());
            assert_eq!(
                found.is_some(),
                case.expect,
                "rule `{}` on `{}`",
                case.rule,
                redact(line.as_bytes())
            );
        }
    }

    /// Covers the case: an ordinary line is reported by no rule.
    #[test]
    fn an_ordinary_line_is_reported_by_no_rule() {
        let clean = "let total = items.len() + 1;";
        for rule in builtin() {
            assert!(rule.find(clean.as_bytes()).is_none(), "{}", rule.id);
        }
    }

    /// Covers the case: redaction keeps a short prefix and the length.
    #[test]
    fn redaction_keeps_a_short_prefix_and_the_length() {
        assert_eq!(redact(b"abcdefghijklmnop"), "abcd... (16 characters)");
        assert_eq!(redact(b"abcdefgh"), "ab... (8 characters)");
        assert_eq!(redact(b"abc"), "3 characters");
        assert_eq!(redact(b""), "0 characters");
        let long = redact(&[b'q'; 400]);
        assert_eq!(long, "qqqq... (400 characters)");
        assert_eq!(
            redact("caf\u{e9} cr\u{e8}me br\u{fb}l\u{e9}e".as_bytes()),
            "caf\u{e9}... (17 characters)"
        );
    }

    /// Covers the case: a found secret is displayed redacted and a marker whole.
    #[test]
    fn a_found_secret_is_displayed_redacted_and_a_marker_whole() {
        let key = ["AKIA", "Q7WXZ3M5N2LPD4RT"].concat();
        let found = rule("aws_access_key_id").find(key.as_bytes()).unwrap();
        let shown = found.display(rule("aws_access_key_id"));
        assert_eq!(shown, "AKIA... (20 characters)");
        assert!(!shown.contains(&key));
        let marker = ["// ", "TO", "DO", " x"].concat();
        let found = rule("work_marker").find(marker.as_bytes()).unwrap();
        assert_eq!(found.display(rule("work_marker")), ["TO", "DO"].concat());
    }

    /// Covers the case: entropy separates random values from repetitive ones.
    #[test]
    fn entropy_separates_random_values_from_repetitive_ones() {
        assert!(entropy(b"Zq8rT4vXm2LpW9sD") > 3.9);
        assert!(entropy(b"aaaaaaaaaaaaaaaa") < 0.1);
        assert!(entropy(b"passwordpassword") < 3.2);
        assert!(entropy(b"").total_cmp(&0.0).is_eq());
    }

    /// Covers the case: a broken table is refused with the reason.
    #[test]
    fn a_broken_table_is_refused_with_the_reason() {
        let unknown_check = RULES.replace("check = \"work_markers\"", "check = \"style\"");
        assert!(
            parse_table(&unknown_check)
                .unwrap_err()
                .0
                .contains("unknown check")
        );
        let fatal = RULES.replacen("severity = \"error\"", "severity = \"fatal\"", 1);
        assert!(parse_table(&fatal).unwrap_err().0.contains("severity"));
        let bad_pattern = RULES.replacen("npm_[A-Za-z0-9]{36}", "npm_[", 1);
        assert!(
            parse_table(&bad_pattern)
                .unwrap_err()
                .0
                .contains("npm_token")
        );
        let bad_group = RULES.replacen("group = 1", "group = 7", 1);
        assert!(parse_table(&bad_group).unwrap_err().0.contains("group 7"));
        assert!(parse_table("not a table [").is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
