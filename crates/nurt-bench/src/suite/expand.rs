// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bench::suite::expand
// Responsibility:   Expansion of the placeholders of suite files.
// Dependencies:     process
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Expansion of the placeholders of suite files.
//!
//! Command lines, paths and addresses of a suite file may contain
//! placeholders in braces. The placeholders `{node}`, `{npm}`, `{npx}`,
//! `{reference_node}`, `{reference_npm}` and `{reference_npx}` expand to the
//! words of a command; they must be a whole word of a command line. The
//! placeholders `{subject}`, `{work}`, `{dir}`, `{suites}` and `{cache}` expand
//! to text and may appear anywhere in a string.
//!
//! | Placeholder | Value |
//! |---|---|
//! | `{subject}` | name of the subject |
//! | `{work}` | the shared work directory |
//! | `{dir}` | the directory of the current scenario and subject |
//! | `{suites}` | the directory of the suite definitions, `bench/suites` |
//! | `{cache}` | the package cache directory of the subject, `{work}/cache/<subject>` |

use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::error::{BenchError, Result};
use crate::process::split_command;
use crate::suite::definition::Subject;

/// The values of the placeholders for one subject and one directory.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    /// The subject that runs the command.
    pub subject: &'a Subject,
    /// The reference subject, used by shared preparation steps.
    pub reference: &'a Subject,
    /// The shared work directory.
    pub work: &'a Path,
    /// The directory of the scenario and subject.
    pub dir: &'a Path,
    /// The directory of the suite definitions.
    pub suites: &'a Path,
}

impl Context<'_> {
    /// Expands a command line template to the words of the command line.
    ///
    /// # Errors
    ///
    /// Returns an error for an unknown placeholder, a command placeholder
    /// that is not a whole word, or a command that the subject does not have.
    pub fn argv(&self, template: &[String]) -> Result<Vec<String>> {
        let mut words = Vec::new();
        for item in template {
            match item.as_str() {
                "{node}" => words.extend(split_command(&self.subject.node)?),
                "{npm}" => words.extend(split_command(command(
                    self.subject,
                    &self.subject.npm,
                    "npm",
                )?)?),
                "{npx}" => words.extend(split_command(command(
                    self.subject,
                    &self.subject.npx,
                    "npx",
                )?)?),
                "{reference_node}" => words.extend(split_command(&self.reference.node)?),
                "{reference_npm}" => words.extend(split_command(command(
                    self.reference,
                    &self.reference.npm,
                    "npm",
                )?)?),
                "{reference_npx}" => words.extend(split_command(command(
                    self.reference,
                    &self.reference.npx,
                    "npx",
                )?)?),
                other => words.push(self.text(other)?),
            }
        }
        Ok(words)
    }

    /// Expands the text placeholders of a string.
    ///
    /// # Errors
    ///
    /// Returns an error for an unknown or unclosed placeholder.
    pub fn text(&self, template: &str) -> Result<String> {
        let mut result = String::with_capacity(template.len());
        let mut rest = template;
        while let Some(open) = rest.find('{') {
            result.push_str(&rest[..open]);
            let after = &rest[open + 1..];
            let Some(close) = after.find('}') else {
                return Err(BenchError::Argument(format!(
                    "unclosed placeholder in {template:?}"
                )));
            };
            result.push_str(&self.scalar(&after[..close], template)?);
            rest = &after[close + 1..];
        }
        result.push_str(rest);
        Ok(result)
    }

    /// Expands a path template; a relative path is relative to the directory
    /// of the scenario.
    ///
    /// # Errors
    ///
    /// Returns an error for an unknown or unclosed placeholder.
    pub fn path(&self, template: &str) -> Result<PathBuf> {
        let path = PathBuf::from(self.text(template)?);
        if path.is_absolute() {
            Ok(path)
        } else {
            Ok(self.dir.join(path))
        }
    }

    /// The environment variables that the processes of the subject get: the
    /// variable `PATH` with the directories of `path_prepend` in front.
    ///
    /// # Errors
    ///
    /// Returns an error when a directory cannot be part of `PATH`.
    pub fn environment(&self) -> Result<Vec<(String, String)>> {
        if self.subject.path_prepend.is_empty() {
            return Ok(Vec::new());
        }
        let mut directories: Vec<PathBuf> = Vec::new();
        for directory in &self.subject.path_prepend {
            directories.push(self.path(directory)?);
        }
        let current: OsString = env::var_os("PATH").unwrap_or_default();
        directories.extend(env::split_paths(&current));
        let joined = env::join_paths(directories)
            .map_err(|error| BenchError::Argument(format!("invalid path_prepend: {error}")))?;
        Ok(vec![(
            "PATH".to_owned(),
            joined.to_string_lossy().into_owned(),
        )])
    }

    /// Returns the value of the scalar variable in the template.
    fn scalar(&self, name: &str, template: &str) -> Result<String> {
        match name {
            "subject" => Ok(self.subject.name.clone()),
            "work" => Ok(self.work.to_string_lossy().into_owned()),
            "dir" => Ok(self.dir.to_string_lossy().into_owned()),
            "suites" => Ok(self.suites.to_string_lossy().into_owned()),
            "cache" => Ok(self
                .work
                .join("cache")
                .join(&self.subject.name)
                .to_string_lossy()
                .into_owned()),
            other => Err(BenchError::Argument(format!(
                "unknown placeholder {{{other}}} in {template:?}; command placeholders must be a whole word"
            ))),
        }
    }
}

/// Returns the command of the subject or an error naming what is missing.
fn command<'a>(subject: &Subject, value: &'a Option<String>, what: &str) -> Result<&'a str> {
    value.as_deref().ok_or_else(|| {
        BenchError::Argument(format!(
            "the subject {} has no {what} command",
            subject.name
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::suite::definition::Layer;

    /// Creates the subject used by the tests.
    fn subject(name: &str, node: &str, npm: Option<&str>) -> Subject {
        Subject {
            name: name.to_owned(),
            layer: Layer::Node,
            node: node.to_owned(),
            npm: npm.map(str::to_owned),
            npx: None,
            path_prepend: Vec::new(),
        }
    }

    /// Covers the case: command words expand to several words.
    #[test]
    fn command_words_expand_to_several_words() {
        let node = subject("nurt", "/opt/nurt node", Some("/opt/nurt npm"));
        let reference = subject("node", "node", Some("npm"));
        let context = Context {
            subject: &node,
            reference: &reference,
            work: Path::new("/w"),
            dir: Path::new("/w/runs/nurt/x"),
            suites: Path::new("/s"),
        };
        let template = vec![
            "{node}".to_owned(),
            "{work}/a.js".to_owned(),
            "{npm}".to_owned(),
            "{reference_npm}".to_owned(),
        ];
        assert_eq!(
            context.argv(&template).unwrap(),
            ["/opt/nurt", "node", "/w/a.js", "/opt/nurt", "npm", "npm"]
        );
    }

    /// Covers the case: unknown placeholders and missing commands are errors.
    #[test]
    fn unknown_placeholders_and_missing_commands_are_errors() {
        let node = subject("nurt", "nurt node", None);
        let context = Context {
            subject: &node,
            reference: &node,
            work: Path::new("/w"),
            dir: Path::new("/d"),
            suites: Path::new("/s"),
        };
        assert!(context.text("{missing}").is_err());
        assert!(context.text("{work").is_err());
        assert!(context.argv(&["{npm}".to_owned()]).is_err());
        assert!(context.text("a{node}b").is_err());
    }

    /// Covers the case: the cache directory belongs to the subject.
    #[cfg(unix)]
    #[test]
    fn the_cache_directory_belongs_to_the_subject() {
        let node = subject("nurt", "nurt node", None);
        let context = Context {
            subject: &node,
            reference: &node,
            work: Path::new("/w"),
            dir: Path::new("/d"),
            suites: Path::new("/s"),
        };
        assert_eq!(
            context.path("{cache}").unwrap(),
            Path::new("/w").join("cache").join("nurt")
        );
        assert_eq!(context.path("rel").unwrap(), Path::new("/d").join("rel"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
