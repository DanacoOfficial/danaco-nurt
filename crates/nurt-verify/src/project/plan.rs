// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::project::plan
// Responsibility:   Plan of the steps of a project check from the rule table and the commands of the call.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Plan of the steps of a project check.
//!
//! The plan is a function of the files of the directory, the steps asked for
//! and the commands given: it holds no choice that depends on anything else.

use std::collections::BTreeMap;
use std::path::Path;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::FindingKind;
use serde::{Deserialize, Serialize};

use super::diag::Parser;
use super::rules::{RuleStep, StepName, Via, rules};
use crate::test::detect::{ProjectKind, project_kinds};

/// Project name of a check without a recognised project.
const CUSTOM_PROJECT: &str = "custom";

/// Reason of a step that no rule plans.
pub(crate) const REASON_NOT_PLANNED: &str = "not_planned";

/// Reason of a step whose script `package.json` does not define.
pub(crate) const REASON_NO_SCRIPT: &str = "no_script";

/// What a planned step does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Action {
    /// Rewrites the files with the formatters of `analyze.format`.
    Format,
    /// Runs checks of `analyze.check`.
    Lint {
        /// Names of the checks.
        checks: Vec<String>,
    },
    /// Runs `test.run`, with the command of the call when there is one.
    Test {
        /// Command that replaces the detected framework command.
        command: Option<Vec<String>>,
    },
    /// Runs a program and reads its output with a parser.
    Command {
        /// Program and arguments.
        argv: Vec<String>,
        /// Name of the parser of the output.
        parser: String,
    },
}

/// One step of the plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PlannedStep {
    /// Name of the step.
    pub(crate) name: String,
    /// What it does; `None` for a step that is skipped.
    pub(crate) action: Option<Action>,
    /// Why the step is skipped before it starts.
    pub(crate) skip: Option<String>,
}

impl PlannedStep {
    /// Reader of the output of a command step.
    pub(crate) fn parser(&self) -> Parser {
        match &self.action {
            Some(Action::Command { parser, .. }) => {
                Parser::from_name(parser).unwrap_or(Parser::Generic)
            }
            _ => Parser::Generic,
        }
    }

    /// Command of the step, when it runs one.
    pub(crate) fn command(&self) -> Option<Vec<String>> {
        match &self.action {
            Some(Action::Command { argv, .. }) => Some(argv.clone()),
            Some(Action::Test {
                command: Some(argv),
            }) => Some(argv.clone()),
            _ => None,
        }
    }
}

/// Plan of a check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Plan {
    /// Kind of project, for example `cargo`, or `custom`.
    pub(crate) project: String,
    /// Steps in the order they run.
    pub(crate) steps: Vec<PlannedStep>,
}

/// A step of the call that is not a step of the table: its name and the
/// program with its arguments.
pub(crate) type CustomStep = (String, Vec<String>);

/// What the plan is made from.
pub(crate) struct PlanRequest<'a> {
    /// Project directory.
    pub(crate) dir: &'a Path,
    /// Steps asked for; all steps of the project when empty.
    pub(crate) steps: &'a [StepName],
    /// Commands that replace the steps of the table.
    pub(crate) commands: &'a BTreeMap<StepName, Vec<String>>,
    /// Steps of the call: they run after the steps of the table, in the order
    /// of the call, and read the output of their program as plain text.
    pub(crate) custom: &'a [CustomStep],
}

/// Creates the error of a project without a plan.
fn no_plan(dir: &Path) -> Error {
    Error::new(
        ErrorCode::MissingParam,
        format!(
            "no project recognised in {} and no commands given",
            dir.display()
        ),
    )
    .with_fix("project.check commands: {build: [\"<program>\", \"<argument>\"]}")
}

/// Reports whether the package file has the script.
fn has_script(dir: &Path, script: &str) -> bool {
    std::fs::read_to_string(dir.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .is_some_and(|manifest| {
            manifest
                .pointer("/scripts")
                .and_then(|scripts| scripts.get(script))
                .is_some()
        })
}

/// Creates the step of the rule.
fn from_rule(dir: &Path, name: StepName, rule: &RuleStep) -> PlannedStep {
    let mut step = PlannedStep {
        name: name.as_str().to_owned(),
        action: None,
        skip: None,
    };
    if let Some(script) = &rule.needs_script
        && !has_script(dir, script)
    {
        step.skip = Some(REASON_NO_SCRIPT.to_owned());
        return step;
    }
    step.action = Some(match rule.via {
        Via::AnalyzeFormat => Action::Format,
        Via::AnalyzeCheck => Action::Lint {
            checks: rule.checks.iter().map(FindingKind::to_string).collect(),
        },
        Via::TestRun => Action::Test { command: None },
        Via::Command => Action::Command {
            argv: rule.command.clone(),
            parser: parser_name(rule.parser).to_owned(),
        },
    });
    step
}

/// Returns the name of the parser.
fn parser_name(parser: Parser) -> &'static str {
    match parser {
        Parser::Rustc => "rustc",
        Parser::Go => "go",
        Parser::Tsc => "tsc",
        Parser::Generic => "generic",
    }
}

/// Creates the step of the command.
fn from_command(name: StepName, argv: &[String], rule: Option<&RuleStep>) -> PlannedStep {
    let action = if name == StepName::Test {
        Action::Test {
            command: Some(argv.to_vec()),
        }
    } else {
        Action::Command {
            argv: argv.to_vec(),
            parser: parser_name(rule.map_or(Parser::Generic, |found| found.parser)).to_owned(),
        }
    };
    PlannedStep {
        name: name.as_str().to_owned(),
        action: Some(action),
        skip: None,
    }
}

/// Builds the plan.
///
/// # Errors
///
/// Fails with `E_MISSING_PARAM` and a `fix` that names `commands:` when the
/// directory holds no recognised project and no command is given.
pub(crate) fn build(request: &PlanRequest<'_>) -> Result<Plan> {
    let kind = project_kinds(request.dir).first().copied();
    if kind.is_none() && request.commands.is_empty() && request.custom.is_empty() {
        return Err(no_plan(request.dir));
    }
    let project_rule = match kind {
        Some(kind) => rules()?.project(kind),
        None => None,
    };
    let wanted: Vec<StepName> = if request.steps.is_empty() {
        StepName::ALL
            .into_iter()
            .filter(|name| {
                request.commands.contains_key(name)
                    || project_rule.is_some_and(|rule| rule.step(*name).is_some())
            })
            .collect()
    } else {
        StepName::ALL
            .into_iter()
            .filter(|name| request.steps.contains(name))
            .collect()
    };
    let mut steps: Vec<PlannedStep> = wanted
        .into_iter()
        .map(|name| {
            let rule = project_rule.and_then(|found| found.step(name));
            match (request.commands.get(&name), rule) {
                (Some(argv), rule) => from_command(name, argv, rule),
                (None, Some(rule)) => from_rule(request.dir, name, rule),
                (None, None) => PlannedStep {
                    name: name.as_str().to_owned(),
                    action: None,
                    skip: Some(REASON_NOT_PLANNED.to_owned()),
                },
            }
        })
        .collect();
    steps.extend(request.custom.iter().map(|(name, argv)| PlannedStep {
        name: name.clone(),
        action: Some(Action::Command {
            argv: argv.clone(),
            parser: parser_name(Parser::Generic).to_owned(),
        }),
        skip: None,
    }));
    Ok(Plan {
        project: kind.map_or(CUSTOM_PROJECT, ProjectKind::name).to_owned(),
        steps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Creates a project with the files for the tests.
    fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, content) in files {
            std::fs::write(dir.path().join(name), content).unwrap();
        }
        dir
    }

    /// Builds the plan of `dir` for the steps and the commands of the table given.
    fn plan_of(dir: &Path, steps: &[StepName], commands: &[(StepName, &[&str])]) -> Result<Plan> {
        let commands: BTreeMap<StepName, Vec<String>> = commands
            .iter()
            .map(|(name, argv)| (*name, argv.iter().map(|word| (*word).to_owned()).collect()))
            .collect();
        build(&PlanRequest {
            dir,
            steps,
            commands: &commands,
            custom: &[],
        })
    }

    /// Returns the names of the steps of the plan for the tests.
    fn names(plan: &Plan) -> Vec<&str> {
        plan.steps.iter().map(|step| step.name.as_str()).collect()
    }

    /// Covers the case: a cargo project gets the steps of the table.
    #[test]
    fn a_cargo_project_gets_the_steps_of_the_table() {
        let dir = project(&[("Cargo.toml", "[package]\nname = \"p\"\n")]);
        let plan = plan_of(dir.path(), &[], &[]).unwrap();
        assert_eq!(plan.project, "cargo");
        assert_eq!(names(&plan), ["format", "build", "lint", "test"]);
        let build = &plan.steps[1];
        assert_eq!(
            build.command().unwrap(),
            ["cargo", "build", "--workspace", "--message-format=short"]
        );
        assert_eq!(build.parser(), Parser::Rustc);
        assert_eq!(
            plan.steps[2].action,
            Some(Action::Lint {
                checks: vec!["types".to_owned(), "lint".to_owned()]
            })
        );
    }

    /// Covers the case: the plan is the same for the same directory.
    #[test]
    fn the_plan_is_the_same_for_the_same_directory() {
        let dir = project(&[("go.mod", "module example.com/p\n")]);
        assert_eq!(
            plan_of(dir.path(), &[], &[]).unwrap(),
            plan_of(dir.path(), &[], &[]).unwrap()
        );
    }

    /// Covers the case: the first kind of the detection order wins.
    #[test]
    fn the_first_kind_of_the_detection_order_wins() {
        let dir = project(&[
            ("Cargo.toml", "[package]\nname = \"p\"\n"),
            ("go.mod", "module example.com/p\n"),
        ]);
        assert_eq!(plan_of(dir.path(), &[], &[]).unwrap().project, "go");
        let both = project(&[("package.json", "{}"), ("Cargo.toml", "")]);
        assert_eq!(plan_of(both.path(), &[], &[]).unwrap().project, "node");
    }

    /// Covers the case: steps asked for keep the order in which steps run.
    #[test]
    fn steps_asked_for_keep_the_order_in_which_steps_run() {
        let dir = project(&[("Cargo.toml", "")]);
        let plan = plan_of(dir.path(), &[StepName::Test, StepName::Build], &[]).unwrap();
        assert_eq!(names(&plan), ["build", "test"]);
    }

    /// Steps of the call follow the steps of the table in the order of the call,
    /// and a directory without a project is planned with them alone.
    #[test]
    fn custom_steps_follow_the_steps_of_the_table_in_the_order_of_the_call() {
        let dir = project(&[("Cargo.toml", "")]);
        let custom = vec![
            (
                "seed".to_owned(),
                vec!["make".to_owned(), "seed".to_owned()],
            ),
            (
                "audit".to_owned(),
                vec!["make".to_owned(), "audit".to_owned()],
            ),
        ];
        let plan = build(&PlanRequest {
            dir: dir.path(),
            steps: &[StepName::Build],
            commands: &BTreeMap::new(),
            custom: &custom,
        })
        .unwrap();
        assert_eq!(names(&plan), ["build", "seed", "audit"]);
        assert_eq!(plan.steps[2].command().unwrap(), ["make", "audit"]);
        let only = project(&[]);
        let alone = build(&PlanRequest {
            dir: only.path(),
            steps: &[],
            commands: &BTreeMap::new(),
            custom: &custom,
        })
        .unwrap();
        assert_eq!(alone.project, "custom");
        assert_eq!(names(&alone), ["seed", "audit"]);
    }

    /// Covers the case: a command replaces the step of the table.
    #[test]
    fn a_command_replaces_the_step_of_the_table() {
        let dir = project(&[("Cargo.toml", "")]);
        let plan = plan_of(
            dir.path(),
            &[],
            &[
                (StepName::Build, &["make", "all"]),
                (StepName::Test, &["make", "test"]),
            ],
        )
        .unwrap();
        assert_eq!(plan.steps[1].command().unwrap(), ["make", "all"]);
        assert_eq!(plan.steps[1].parser(), Parser::Rustc);
        assert_eq!(
            plan.steps[3].action,
            Some(Action::Test {
                command: Some(vec!["make".to_owned(), "test".to_owned()])
            })
        );
    }

    /// Covers the case: commands make a plan without a project.
    #[test]
    fn commands_make_a_plan_without_a_project() {
        let dir = project(&[]);
        let plan = plan_of(dir.path(), &[], &[(StepName::Build, &["make"])]).unwrap();
        assert_eq!(plan.project, "custom");
        assert_eq!(names(&plan), ["build"]);
        assert_eq!(plan.steps[0].parser(), Parser::Generic);
    }

    /// Covers the case: a step without a rule or a command is skipped when asked for.
    #[test]
    fn a_step_without_a_rule_or_a_command_is_skipped_when_asked_for() {
        let dir = project(&[("pyproject.toml", "")]);
        let plan = plan_of(dir.path(), &[StepName::Build], &[]).unwrap();
        assert_eq!(plan.project, "python");
        assert_eq!(plan.steps[0].action, None);
        assert_eq!(plan.steps[0].skip.as_deref(), Some(REASON_NOT_PLANNED));
        assert_eq!(
            names(&plan_of(dir.path(), &[], &[]).unwrap()),
            ["format", "lint", "test"]
        );
    }

    /// Covers the case: a node build needs its script.
    #[test]
    fn a_node_build_needs_its_script() {
        let without = project(&[("package.json", "{\"scripts\":{\"test\":\"jest\"}}")]);
        let plan = plan_of(without.path(), &[], &[]).unwrap();
        let build = plan.steps.iter().find(|step| step.name == "build").unwrap();
        assert_eq!(build.skip.as_deref(), Some(REASON_NO_SCRIPT));
        let with = project(&[("package.json", "{\"scripts\":{\"build\":\"tsc\"}}")]);
        let plan = plan_of(with.path(), &[], &[]).unwrap();
        let build = plan.steps.iter().find(|step| step.name == "build").unwrap();
        assert_eq!(build.skip, None);
        assert_eq!(build.parser(), Parser::Tsc);
    }

    /// Covers the case: no project and no commands is refused with a fix.
    #[test]
    fn no_project_and_no_commands_is_refused_with_a_fix() {
        let dir = project(&[]);
        let error = plan_of(dir.path(), &[], &[]).unwrap_err();
        assert_eq!(error.code(), ErrorCode::MissingParam);
        let fix = error.data().fix.first().unwrap();
        assert!(fix.starts_with("project.check commands: {build:"), "{fix}");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
