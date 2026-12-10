// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::project::rules
// Responsibility:   Rule table `nurt-project-rules/1`: the steps of a project check for each kind of project.
// Dependencies:     nurt_contracts, serde, toml
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Rule table `nurt-project-rules/1`: the steps of a project check for each
//! kind of project.

use std::sync::LazyLock;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::FindingKind;
use serde::Deserialize;

use super::diag::Parser;
use crate::test::detect::ProjectKind;

/// Format name of the table.
const FORMAT: &str = "nurt-project-rules/1";

/// The table that ships with the program.
const TABLE: &str = include_str!("../../data/project-rules.toml");

/// Step of a project check. The steps run in the order of the variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum StepName {
    /// Formatting of the sources.
    Format,
    /// Build.
    Build,
    /// Type checks and linters.
    Lint,
    /// Tests.
    Test,
}

impl StepName {
    /// Every step, in the order they run.
    pub(crate) const ALL: [Self; 4] = [Self::Format, Self::Build, Self::Lint, Self::Test];

    /// Name of the step, as written in the call and in records.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Format => "format",
            Self::Build => "build",
            Self::Lint => "lint",
            Self::Test => "test",
        }
    }

    /// Step of a name; `None` for an unknown name.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|step| step.as_str() == name)
    }
}

/// How a step runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Via {
    /// Rewrites the files with the formatters of `analyze.format`.
    AnalyzeFormat,
    /// Runs checks of `analyze.check`.
    AnalyzeCheck,
    /// Runs `test.run`.
    TestRun,
    /// Runs a program and reads its output.
    Command,
}

/// Step of a kind of project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RuleStep {
    /// Name of the step.
    pub(crate) name: StepName,
    /// How it runs.
    pub(crate) via: Via,
    /// Program and arguments of a `command` step.
    pub(crate) command: Vec<String>,
    /// Reader of the output of a `command` step.
    pub(crate) parser: Parser,
    /// Checks of an `analyze_check` step.
    pub(crate) checks: Vec<FindingKind>,
    /// Script of `package.json` that the command runs.
    pub(crate) needs_script: Option<String>,
}

/// Steps of one kind of project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectRule {
    /// Kind of project.
    pub(crate) kind: ProjectKind,
    /// Steps, in the order of the table.
    pub(crate) steps: Vec<RuleStep>,
}

/// The whole table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Rules {
    projects: Vec<ProjectRule>,
}

impl Rules {
    /// Rule of a kind of project.
    pub(crate) fn project(&self, kind: ProjectKind) -> Option<&ProjectRule> {
        self.projects.iter().find(|rule| rule.kind == kind)
    }
}

impl ProjectRule {
    /// Step of a name.
    pub(crate) fn step(&self, name: StepName) -> Option<&RuleStep> {
        self.steps.iter().find(|step| step.name == name)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    format: String,
    #[serde(default)]
    project: Vec<ProjectEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectEntry {
    kind: String,
    #[serde(default)]
    step: Vec<StepEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StepEntry {
    name: String,
    via: Via,
    #[serde(default)]
    command: Vec<String>,
    parser: Option<String>,
    #[serde(default)]
    checks: Vec<String>,
    needs_script: Option<String>,
}

/// Creates the message of an invalid rule table.
fn invalid(detail: String) -> String {
    format!("the project rule table is invalid: {detail}")
}

/// Converts the entry of the project into a rule step.
fn step_of(project: &str, entry: StepEntry) -> std::result::Result<RuleStep, String> {
    let name = StepName::from_name(&entry.name)
        .ok_or_else(|| invalid(format!("`{project}` has the unknown step `{}`", entry.name)))?;
    if entry.via == Via::Command && entry.command.is_empty() {
        return Err(invalid(format!(
            "`{project}` step `{}` has no command",
            entry.name
        )));
    }
    let parser = match entry.parser.as_deref() {
        None => Parser::Generic,
        Some(word) => Parser::from_name(word).ok_or_else(|| {
            invalid(format!(
                "`{project}` step `{}` has the unknown parser `{word}`",
                entry.name
            ))
        })?,
    };
    let checks = entry
        .checks
        .iter()
        .map(|word| {
            word.parse::<FindingKind>().map_err(|_| {
                invalid(format!(
                    "`{project}` step `{}` has the unknown check `{word}`",
                    entry.name
                ))
            })
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(RuleStep {
        name,
        via: entry.via,
        command: entry.command,
        parser,
        checks,
        needs_script: entry.needs_script,
    })
}

/// Reads the rules from the text.
fn read(text: &str) -> std::result::Result<Rules, String> {
    let document: Document =
        toml::from_str(text).map_err(|failure| invalid(failure.to_string()))?;
    if document.format != FORMAT {
        return Err(invalid(format!("the format is `{}`", document.format)));
    }
    let mut projects: Vec<ProjectRule> = Vec::new();
    for entry in document.project {
        let kind = ProjectKind::from_name(&entry.kind)
            .ok_or_else(|| invalid(format!("the unknown kind `{}`", entry.kind)))?;
        if projects.iter().any(|rule| rule.kind == kind) {
            return Err(invalid(format!(
                "the kind `{}` is listed twice",
                entry.kind
            )));
        }
        let mut steps: Vec<RuleStep> = Vec::new();
        for step in entry.step {
            let step = step_of(&entry.kind, step)?;
            if steps.iter().any(|known| known.name == step.name) {
                return Err(invalid(format!(
                    "`{}` has the step `{}` twice",
                    entry.kind,
                    step.name.as_str()
                )));
            }
            steps.push(step);
        }
        projects.push(ProjectRule { kind, steps });
    }
    Ok(Rules { projects })
}

static RULES: LazyLock<std::result::Result<Rules, String>> = LazyLock::new(|| read(TABLE));

/// The rule table of the program.
///
/// # Errors
///
/// Fails with `E_INTERNAL` when the table that ships with the program cannot
/// be read; a test keeps that from happening.
pub(crate) fn rules() -> Result<&'static Rules> {
    RULES
        .as_ref()
        .map_err(|detail| Error::new(ErrorCode::Internal, detail.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: the table of the program is valid and covers every kind.
    #[test]
    fn the_table_of_the_program_is_valid_and_covers_every_kind() {
        let table = rules().unwrap();
        for kind in ProjectKind::ALL {
            assert!(table.project(kind).is_some(), "{}", kind.name());
        }
    }

    /// Covers the case: cargo plans format build lint and test.
    #[test]
    fn cargo_plans_format_build_lint_and_test() {
        let table = rules().unwrap();
        let cargo = table.project(ProjectKind::Cargo).unwrap();
        let names: Vec<&str> = cargo.steps.iter().map(|step| step.name.as_str()).collect();
        assert_eq!(names, ["format", "build", "lint", "test"]);
        let build = cargo.step(StepName::Build).unwrap();
        assert_eq!(build.via, Via::Command);
        assert_eq!(build.command[0], "cargo");
        assert_eq!(build.parser, Parser::Rustc);
        let lint = cargo.step(StepName::Lint).unwrap();
        assert_eq!(lint.checks, [FindingKind::Types, FindingKind::Lint]);
    }

    /// Covers the case: python has no build step and node builds by script.
    #[test]
    fn python_has_no_build_step_and_node_builds_by_script() {
        let table = rules().unwrap();
        assert!(
            table
                .project(ProjectKind::Python)
                .unwrap()
                .step(StepName::Build)
                .is_none()
        );
        let node = table.project(ProjectKind::Node).unwrap();
        assert_eq!(
            node.step(StepName::Build).unwrap().needs_script.as_deref(),
            Some("build")
        );
    }

    /// Covers the case: steps have the order in which they run.
    #[test]
    fn steps_have_the_order_in_which_they_run() {
        let mut shuffled = vec![
            StepName::Test,
            StepName::Format,
            StepName::Lint,
            StepName::Build,
        ];
        shuffled.sort();
        assert_eq!(shuffled, StepName::ALL);
    }

    /// Covers the case: a table with a defect is refused with the defect named.
    #[test]
    fn a_table_with_a_defect_is_refused_with_the_defect_named() {
        let cases = [
            ("format = \"other/1\"\n", "the format is `other/1`"),
            (
                "format = \"nurt-project-rules/1\"\n[[project]]\nkind = \"ruby\"\n",
                "the unknown kind `ruby`",
            ),
            (
                "format = \"nurt-project-rules/1\"\n[[project]]\nkind = \"go\"\n[[project.step]]\nname = \"deploy\"\nvia = \"command\"\n",
                "unknown step `deploy`",
            ),
            (
                "format = \"nurt-project-rules/1\"\n[[project]]\nkind = \"go\"\n[[project.step]]\nname = \"build\"\nvia = \"command\"\n",
                "has no command",
            ),
            (
                "format = \"nurt-project-rules/1\"\n[[project]]\nkind = \"go\"\n[[project.step]]\nname = \"build\"\nvia = \"command\"\ncommand = [\"go\"]\nparser = \"nope\"\n",
                "unknown parser `nope`",
            ),
            (
                "format = \"nurt-project-rules/1\"\n[[project]]\nkind = \"go\"\n[[project.step]]\nname = \"lint\"\nvia = \"analyze_check\"\nchecks = [\"mood\"]\n",
                "unknown check `mood`",
            ),
            (
                "format = \"nurt-project-rules/1\"\n[[project]]\nkind = \"go\"\n[[project]]\nkind = \"go\"\n",
                "listed twice",
            ),
        ];
        for (text, expected) in cases {
            let failure = read(text).unwrap_err();
            assert!(failure.contains(expected), "{failure}");
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
