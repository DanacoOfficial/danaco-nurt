// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bench::suite::definition
// Responsibility:   Suite files `nurt-bench-suite/1` and subject files `nurt-bench-subjects/1`.
// Dependencies:     serde, toml
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Suite files `nurt-bench-suite/1` and subject files `nurt-bench-subjects/1`.
//!
//! A suite file lists scenarios: command lines that are started repeatedly and
//! timed. A subjects file names the programs that run the scenarios, for
//! example a real Node.js and a build of Danaco Nurt. Both are TOML documents.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{BenchError, Result};

/// Format identifier of a suite file.
pub const SUITE_FORMAT: &str = "nurt-bench-suite/1";

/// Format identifier of a subjects file.
pub const SUBJECTS_FORMAT: &str = "nurt-bench-subjects/1";

/// Largest number of timed runs of one scenario.
pub const MAX_REPEATS: u32 = 1000;

/// Number of timed runs of a scenario that does not state it.
const DEFAULT_REPEATS: u32 = 10;

/// Time limit in seconds of one run of a scenario that does not state it.
const DEFAULT_TIMEOUT_SECONDS: u64 = 600;

/// Time limit in seconds of one step that does not state it.
const DEFAULT_STEP_TIMEOUT_SECONDS: u64 = 1800;

/// Returns the default number of repeats.
fn default_repeats() -> u32 {
    DEFAULT_REPEATS
}

/// Returns the default time limit of a scenario in seconds.
fn default_timeout_seconds() -> u64 {
    DEFAULT_TIMEOUT_SECONDS
}

/// Returns the default time limit of a step in seconds.
fn default_step_timeout_seconds() -> u64 {
    DEFAULT_STEP_TIMEOUT_SECONDS
}

/// Layer of a program or of a scenario.
///
/// A scenario of the layer `engine` needs only a JavaScript engine that runs
/// a script file and offers `print` or `console.log`; every subject runs it.
/// A scenario of the layer `node` needs the Node.js programming interface
/// (`require`, `process`, `fs`, `npm`); only subjects of the layer `node` run
/// it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    /// A bare JavaScript engine.
    Engine,
    /// An engine with the Node.js programming interface.
    Node,
}

impl Layer {
    /// Whether a scenario of this layer runs on a subject of the given layer.
    #[must_use]
    pub const fn runs_on(self, subject: Layer) -> bool {
        matches!(
            (self, subject),
            (Self::Engine, _) | (Self::Node, Self::Node)
        )
    }
}

/// One part of a generated script file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Part {
    /// Literal text, copied as it is.
    Text {
        /// The text.
        text: String,
    },
    /// The content of a file, copied as it is.
    File {
        /// Path of the file.
        path: String,
    },
    /// The content of a file inside a function whose parameters `exports`,
    /// `module`, `define` and `require` are undefined, so that a library in
    /// the universal module format registers itself as a global object.
    Wrapped {
        /// Path of the file.
        path: String,
    },
    /// The statement `var <name> = <JSON string of the file content>;`.
    JsonString {
        /// Name of the variable.
        name: String,
        /// Path of the file.
        path: String,
    },
}

/// One action of a preparation or of the setup of a run.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// Runs a program and requires exit code 0.
    Run {
        /// Command line; the first word is the program.
        argv: Vec<String>,
        /// Working directory; by default the directory of the scenario.
        #[serde(default)]
        cwd: Option<String>,
        /// Time limit in seconds.
        #[serde(default = "default_step_timeout_seconds")]
        timeout_seconds: u64,
        /// The step is skipped when this path exists.
        #[serde(default)]
        skip_if_exists: Option<String>,
    },
    /// Downloads a file and verifies its SHA-256; a file that exists with the
    /// same hash is kept.
    Download {
        /// Address of the file.
        url: String,
        /// Destination path.
        path: String,
        /// Expected SHA-256 in hexadecimal.
        sha256: String,
    },
    /// Removes a file or a directory; a missing path is not an error.
    Remove {
        /// The path.
        path: String,
    },
    /// Copies a file or a directory tree; existing files are overwritten and
    /// symbolic links are followed.
    Copy {
        /// Source path.
        from: String,
        /// Destination path.
        to: String,
        /// The step is skipped when this path exists.
        #[serde(default)]
        skip_if_exists: Option<String>,
    },
    /// Writes a script file from parts.
    Assemble {
        /// Destination path.
        output: String,
        /// Parts in the order of the file.
        parts: Vec<Part>,
    },
}

/// A command line that is timed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    /// Identifier, unique in the suite.
    pub id: String,
    /// Description of what the scenario measures.
    pub description: String,
    /// Layer the scenario needs.
    pub layer: Layer,
    /// Command line. The words `{node}`, `{npm}` and `{npx}` stand for the
    /// command of the subject and expand to several words.
    pub argv: Vec<String>,
    /// Number of timed runs.
    #[serde(default = "default_repeats")]
    pub repeats: u32,
    /// Number of runs before the timed runs; their times are dropped.
    #[serde(default)]
    pub warmup: u32,
    /// Time limit in seconds of one run.
    #[serde(default = "default_timeout_seconds")]
    pub timeout_seconds: u64,
    /// Expected exit code.
    #[serde(default)]
    pub expect_exit: i32,
    /// Text that the standard output must contain.
    #[serde(default)]
    pub expect_stdout: Option<String>,
    /// Whether the standard output is compared between the subjects: a
    /// subject whose output differs from the output of the reference computed
    /// a different result.
    #[serde(default)]
    pub compare_output: bool,
    /// Working directory; by default the directory of the scenario.
    #[serde(default)]
    pub cwd: Option<String>,
    /// Steps run once per subject before the first run.
    #[serde(default)]
    pub prepare: Vec<Step>,
    /// Steps run before every run, including the warm-up runs.
    #[serde(default)]
    pub each: Vec<Step>,
}

/// A suite: a set of scenarios with a shared preparation.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuiteFile {
    /// Format identifier, [`SUITE_FORMAT`].
    pub format: String,
    /// Identifier of the suite; the name of its result directory.
    pub id: String,
    /// Description of the suite.
    pub description: String,
    /// Steps run once per invocation, in the shared work directory.
    #[serde(default)]
    pub prepare: Vec<Step>,
    /// The scenarios.
    #[serde(rename = "scenario")]
    pub scenarios: Vec<Scenario>,
}

/// A program that runs the scenarios.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Subject {
    /// Name of the subject; the name of its result file.
    pub name: String,
    /// Layer the subject offers.
    pub layer: Layer,
    /// Command that runs a script file: the program and its leading
    /// arguments, split like a command line.
    pub node: String,
    /// Command of the package manager.
    #[serde(default)]
    pub npm: Option<String>,
    /// Command of the package runner.
    #[serde(default)]
    pub npx: Option<String>,
    /// Directories placed at the front of `PATH` for every process of the
    /// subject, so that scripts that start `node` reach the subject.
    #[serde(default)]
    pub path_prepend: Vec<String>,
}

/// The subjects of a measurement and the reference among them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubjectsFile {
    /// Format identifier, [`SUBJECTS_FORMAT`].
    pub format: String,
    /// Name of the subject that the other subjects are compared with.
    pub reference: String,
    /// The subjects.
    #[serde(rename = "subject")]
    pub subjects: Vec<Subject>,
}

impl SuiteFile {
    /// Checks the subject definition and reports the first error.
    fn validate(&self, path: &Path) -> Result<()> {
        let fail = |message: String| BenchError::format(path, "suite", message);
        if self.format != SUITE_FORMAT {
            return Err(fail(format!("the format must be {SUITE_FORMAT}")));
        }
        if self.id.trim().is_empty() {
            return Err(fail("the identifier of the suite is empty".to_owned()));
        }
        if self.scenarios.is_empty() {
            return Err(fail("the suite has no scenario".to_owned()));
        }
        let mut seen = HashSet::new();
        for scenario in &self.scenarios {
            if !seen.insert(scenario.id.as_str()) {
                return Err(fail(format!(
                    "the scenario {} is defined twice",
                    scenario.id
                )));
            }
            if scenario.argv.is_empty() {
                return Err(fail(format!("the scenario {} has no argv", scenario.id)));
            }
            if scenario.repeats == 0 || scenario.repeats > MAX_REPEATS {
                return Err(fail(format!(
                    "the scenario {} must have between 1 and {MAX_REPEATS} repeats",
                    scenario.id
                )));
            }
            if scenario.timeout_seconds == 0 {
                return Err(fail(format!(
                    "the scenario {} has a zero time limit",
                    scenario.id
                )));
            }
        }
        Ok(())
    }
}

impl SubjectsFile {
    /// Checks the scenario definition and reports the first error.
    fn validate(&self, path: &Path) -> Result<()> {
        let fail = |message: String| BenchError::format(path, "subjects", message);
        if self.format != SUBJECTS_FORMAT {
            return Err(fail(format!("the format must be {SUBJECTS_FORMAT}")));
        }
        let mut seen = HashSet::new();
        for subject in &self.subjects {
            if subject.name.trim().is_empty() || subject.node.trim().is_empty() {
                return Err(fail("a subject needs a name and a node command".to_owned()));
            }
            if !seen.insert(subject.name.as_str()) {
                return Err(fail(format!(
                    "the subject {} is defined twice",
                    subject.name
                )));
            }
        }
        if self.find(&self.reference).is_none() {
            return Err(fail(format!(
                "the reference {} is not among the subjects",
                self.reference
            )));
        }
        Ok(())
    }

    /// The subject with the given name.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<&Subject> {
        self.subjects.iter().find(|subject| subject.name == name)
    }

    /// The reference subject.
    ///
    /// # Errors
    ///
    /// Returns an error when the reference is not among the subjects.
    pub fn reference_subject(&self) -> Result<&Subject> {
        self.find(&self.reference).ok_or_else(|| {
            BenchError::Argument(format!(
                "the reference {} is not among the subjects",
                self.reference
            ))
        })
    }

    /// The subjects with the given names, or all subjects for an empty list.
    ///
    /// # Errors
    ///
    /// Returns an error for a name that is not among the subjects.
    pub fn selected(&self, names: &[String]) -> Result<Vec<&Subject>> {
        if names.is_empty() {
            return Ok(self.subjects.iter().collect());
        }
        names
            .iter()
            .map(|name| {
                self.find(name)
                    .ok_or_else(|| BenchError::Argument(format!("unknown subject {name}")))
            })
            .collect()
    }
}

/// Loads and validates a suite file.
///
/// # Errors
///
/// Returns an error when the file cannot be read, is not valid TOML of the
/// format, or fails validation.
pub fn load_suite(path: &Path) -> Result<SuiteFile> {
    let text = fs::read_to_string(path).map_err(|error| BenchError::io(path, error))?;
    let suite: SuiteFile = toml::from_str(&text)
        .map_err(|error| BenchError::format(path, "suite", error.to_string()))?;
    suite.validate(path)?;
    Ok(suite)
}

/// Loads and validates a subjects file.
///
/// # Errors
///
/// Returns an error when the file cannot be read, is not valid TOML of the
/// format, or fails validation.
pub fn load_subjects(path: &Path) -> Result<SubjectsFile> {
    let text = fs::read_to_string(path).map_err(|error| BenchError::io(path, error))?;
    let subjects: SubjectsFile = toml::from_str(&text)
        .map_err(|error| BenchError::format(path, "subjects", error.to_string()))?;
    subjects.validate(path)?;
    Ok(subjects)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUITE: &str = r#"
format = "nurt-bench-suite/1"
id = "sample"
description = "Sample."

[[scenario]]
id = "one"
description = "First."
layer = "engine"
argv = ["{node}", "file.js"]
"#;

    /// Covers the case: a minimal suite gets the defaults.
    #[test]
    fn a_minimal_suite_gets_the_defaults() {
        let suite: SuiteFile = toml::from_str(SUITE).unwrap();
        suite.validate(Path::new("sample.toml")).unwrap();
        let scenario = &suite.scenarios[0];
        assert_eq!(scenario.repeats, DEFAULT_REPEATS);
        assert_eq!(scenario.warmup, 0);
        assert_eq!(scenario.expect_exit, 0);
        assert!(scenario.prepare.is_empty());
    }

    /// Covers the case: a duplicate scenario is rejected.
    #[test]
    fn a_duplicate_scenario_is_rejected() {
        let text = format!(
            "{SUITE}\n[[scenario]]\nid = \"one\"\ndescription = \"Again.\"\nlayer = \"node\"\nargv = [\"x\"]\n"
        );
        let suite: SuiteFile = toml::from_str(&text).unwrap();
        assert!(suite.validate(Path::new("sample.toml")).is_err());
    }

    /// Covers the case: a step and its parts parse.
    #[test]
    fn a_step_and_its_parts_parse() {
        let text = format!(
            "{SUITE}\n[[prepare]]\nkind = \"assemble\"\noutput = \"{{work}}/a.js\"\nparts = [{{ kind = \"text\", text = \"x\" }}, {{ kind = \"wrapped\", path = \"p.js\" }}]\n"
        );
        let suite: SuiteFile = toml::from_str(&text).unwrap();
        assert!(matches!(suite.prepare[0], Step::Assemble { .. }));
    }

    /// Covers the case: the layers nest.
    #[test]
    fn the_layers_nest() {
        assert!(Layer::Engine.runs_on(Layer::Engine));
        assert!(Layer::Engine.runs_on(Layer::Node));
        assert!(Layer::Node.runs_on(Layer::Node));
        assert!(!Layer::Node.runs_on(Layer::Engine));
    }

    /// Covers the case: the reference must be a subject.
    #[test]
    fn the_reference_must_be_a_subject() {
        let text = "format = \"nurt-bench-subjects/1\"\nreference = \"missing\"\n\n[[subject]]\nname = \"node\"\nlayer = \"node\"\nnode = \"node\"\n";
        let subjects: SubjectsFile = toml::from_str(text).unwrap();
        assert!(subjects.validate(Path::new("subjects.toml")).is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
