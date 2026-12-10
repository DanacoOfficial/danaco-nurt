// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bench::suite::steps
// Responsibility:   Execution of the preparation steps of a suite.
// Dependencies:     process, expand, sha2, ureq
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Execution of the preparation steps of a suite.
//!
//! Steps write only below the work directory; a step whose destination lies
//! elsewhere is refused. Downloads are verified by SHA-256, so that a
//! measurement uses the same input files on every machine.

use std::fs;
use std::io;
use std::path::{Component, Path};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::error::{BenchError, Result};
use crate::process::{self, ProcessOutput, ProcessSpec};
use crate::suite::definition::{Part, Step};
use crate::suite::expand::Context;

/// Time limit of one download.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);

/// Largest accepted size of a downloaded file.
const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;

/// Number of characters of the error output that an error message keeps.
const ERROR_TAIL_CHARS: usize = 600;

/// Start of the wrapper that hides `exports`, `module`, `define` and
/// `require` from a library in the universal module format.
const WRAP_HEAD: &str = "(function (exports, module, define, require) {\n";

/// End of the wrapper; the library runs with `globalThis` as `this`.
const WRAP_TAIL: &str = "\n}).call(globalThis);\n";

/// Runs one step.
///
/// # Errors
///
/// Returns an error when a placeholder cannot be expanded, a destination lies
/// outside the work directory, or the action fails.
pub fn run_step(step: &Step, context: &Context<'_>) -> Result<()> {
    match step {
        Step::Run {
            argv,
            cwd,
            timeout_seconds,
            skip_if_exists,
        } => run_program(
            argv,
            cwd.as_deref(),
            *timeout_seconds,
            skip_if_exists.as_deref(),
            context,
        ),
        Step::Download { url, path, sha256 } => {
            let destination = inside_work(context.path(path)?, context)?;
            download(&context.text(url)?, &destination, sha256)
        }
        Step::Remove { path } => remove(&inside_work(context.path(path)?, context)?),
        Step::Copy {
            from,
            to,
            skip_if_exists,
        } => {
            if let Some(marker) = skip_if_exists
                && context.path(marker)?.exists()
            {
                return Ok(());
            }
            let destination = inside_work(context.path(to)?, context)?;
            copy_tree(&context.path(from)?, &destination)
        }
        Step::Assemble { output, parts } => assemble(
            &inside_work(context.path(output)?, context)?,
            parts,
            context,
        ),
    }
}

/// The last characters of the text of an output, for error messages.
#[must_use]
pub fn tail(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let skip = text.chars().count().saturating_sub(ERROR_TAIL_CHARS);
    text.chars()
        .skip(skip)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Describes how a finished process ended.
#[must_use]
pub fn describe_exit(output: &ProcessOutput) -> String {
    if output.timed_out {
        "a timeout".to_owned()
    } else if let Some(code) = output.code {
        format!("exit code {code}")
    } else {
        "a signal".to_owned()
    }
}

/// Returns the path after checking that it lies inside the work directory.
fn inside_work(path: std::path::PathBuf, context: &Context<'_>) -> Result<std::path::PathBuf> {
    let escapes = path
        .components()
        .any(|component| matches!(component, Component::ParentDir));
    if escapes || !path.starts_with(context.work) {
        return Err(BenchError::Argument(format!(
            "the step writes to {}, which is outside the work directory {}",
            path.display(),
            context.work.display()
        )));
    }
    Ok(path)
}

/// Runs the program with the arguments.
fn run_program(
    argv: &[String],
    cwd: Option<&str>,
    timeout_seconds: u64,
    skip_if_exists: Option<&str>,
    context: &Context<'_>,
) -> Result<()> {
    if let Some(marker) = skip_if_exists
        && context.path(marker)?.exists()
    {
        return Ok(());
    }
    let words = context.argv(argv)?;
    let (program, args) = words
        .split_first()
        .ok_or_else(|| BenchError::Argument("a run step has no program".to_owned()))?;
    let directory = match cwd {
        Some(value) => context.path(value)?,
        None => context.dir.to_path_buf(),
    };
    fs::create_dir_all(&directory).map_err(|error| BenchError::io(&directory, error))?;
    let mut spec = ProcessSpec::new(
        program.clone(),
        args.to_vec(),
        directory,
        Duration::from_secs(timeout_seconds),
    );
    spec.env = context.environment()?;
    let output = process::run(&spec)?;
    if output.success() {
        return Ok(());
    }
    Err(BenchError::Process(format!(
        "the step `{}` ended with {}: {}",
        words.join(" "),
        describe_exit(&output),
        tail(&output.stderr)
    )))
}

/// SHA-256 of bytes in hexadecimal.
fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Downloads the address to the path and checks the expected hash.
fn download(url: &str, path: &Path, expected: &str) -> Result<()> {
    let expected = expected.to_ascii_lowercase();
    if fs::read(path).is_ok_and(|existing| sha256_hex(&existing) == expected) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| BenchError::io(parent, error))?;
    }
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(DOWNLOAD_TIMEOUT))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let mut response = agent
        .get(url)
        .call()
        .map_err(|error| BenchError::Process(format!("cannot download {url}: {error}")))?;
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_DOWNLOAD_BYTES)
        .read_to_vec()
        .map_err(|error| BenchError::Process(format!("cannot read {url}: {error}")))?;
    let actual = sha256_hex(&bytes);
    if actual != expected {
        return Err(BenchError::Process(format!(
            "the SHA-256 of {url} is {actual}, expected {expected}"
        )));
    }
    fs::write(path, &bytes).map_err(|error| BenchError::io(path, error))
}

/// Removes the file, link or directory at the path.
fn remove(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => {
            fs::remove_dir_all(path).map_err(|error| BenchError::io(path, error))
        }
        Ok(_) => fs::remove_file(path).map_err(|error| BenchError::io(path, error)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(BenchError::io(path, error)),
    }
}

/// Copies the tree of the directory.
fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    let metadata = fs::metadata(from).map_err(|error| BenchError::io(from, error))?;
    if metadata.is_dir() {
        fs::create_dir_all(to).map_err(|error| BenchError::io(to, error))?;
        let entries = fs::read_dir(from).map_err(|error| BenchError::io(from, error))?;
        for entry in entries {
            let entry = entry.map_err(|error| BenchError::io(from, error))?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
        return Ok(());
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|error| BenchError::io(parent, error))?;
    }
    fs::copy(from, to)
        .map(|_| ())
        .map_err(|error| BenchError::io(to, error))
}

/// Reads the text of the file.
fn read_text(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|error| BenchError::io(path, error))
}

/// Assembles the output file from the parts.
fn assemble(output: &Path, parts: &[Part], context: &Context<'_>) -> Result<()> {
    let mut text = String::new();
    for part in parts {
        match part {
            Part::Text { text: value } => text.push_str(value),
            Part::File { path } => text.push_str(&read_text(&context.path(path)?)?),
            Part::Wrapped { path } => {
                text.push_str(WRAP_HEAD);
                text.push_str(&read_text(&context.path(path)?)?);
                text.push_str(WRAP_TAIL);
            }
            Part::JsonString { name, path } => {
                let source = context.path(path)?;
                let literal = serde_json::to_string(&read_text(&source)?).map_err(|error| {
                    BenchError::format(&source, "JSON string", error.to_string())
                })?;
                text.push_str("var ");
                text.push_str(name);
                text.push_str(" = ");
                text.push_str(&literal);
                text.push_str(";\n");
            }
        }
    }
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent).map_err(|error| BenchError::io(parent, error))?;
    }
    fs::write(output, text).map_err(|error| BenchError::io(output, error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::suite::definition::{Layer, Subject};

    /// Creates the subject used by the tests.
    fn subject() -> Subject {
        Subject {
            name: "s".to_owned(),
            layer: Layer::Engine,
            node: "engine".to_owned(),
            npm: None,
            npx: None,
            path_prepend: Vec::new(),
        }
    }

    /// Covers the case: assemble joins the parts.
    #[test]
    fn assemble_joins_the_parts() {
        let directory = tempfile::tempdir().unwrap();
        let work = directory.path();
        fs::write(work.join("lib.js"), "var lib = 1;").unwrap();
        fs::write(work.join("input.txt"), "a\"b\n").unwrap();
        let subject = subject();
        let context = Context {
            subject: &subject,
            reference: &subject,
            work,
            dir: work,
            suites: work,
        };
        let step = Step::Assemble {
            output: "{work}/out/bundle.js".to_owned(),
            parts: vec![
                Part::Wrapped {
                    path: "lib.js".to_owned(),
                },
                Part::JsonString {
                    name: "INPUT".to_owned(),
                    path: "input.txt".to_owned(),
                },
                Part::Text {
                    text: "tail();\n".to_owned(),
                },
            ],
        };
        run_step(&step, &context).unwrap();
        let bundle = fs::read_to_string(work.join("out").join("bundle.js")).unwrap();
        assert!(bundle.starts_with(WRAP_HEAD));
        assert!(bundle.contains("var lib = 1;"));
        assert!(bundle.contains("var INPUT = \"a\\\"b\\n\";\n"));
        assert!(bundle.ends_with("tail();\n"));
    }

    /// Covers the case: a step outside the work directory is refused.
    #[test]
    fn a_step_outside_the_work_directory_is_refused() {
        let directory = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let subject = subject();
        let context = Context {
            subject: &subject,
            reference: &subject,
            work: directory.path(),
            dir: directory.path(),
            suites: directory.path(),
        };
        let step = Step::Remove {
            path: outside.path().to_string_lossy().into_owned(),
        };
        assert!(run_step(&step, &context).is_err());
        assert!(outside.path().exists());
    }

    /// Covers the case: copy and remove handle trees.
    #[test]
    fn copy_and_remove_handle_trees() {
        let directory = tempfile::tempdir().unwrap();
        let work = directory.path();
        fs::create_dir_all(work.join("src").join("nested")).unwrap();
        fs::write(work.join("src").join("nested").join("a.txt"), "a").unwrap();
        let subject = subject();
        let context = Context {
            subject: &subject,
            reference: &subject,
            work,
            dir: work,
            suites: work,
        };
        let copy = Step::Copy {
            from: "src".to_owned(),
            to: "dst".to_owned(),
            skip_if_exists: None,
        };
        run_step(&copy, &context).unwrap();
        assert!(work.join("dst").join("nested").join("a.txt").exists());
        let remove = Step::Remove {
            path: "dst".to_owned(),
        };
        run_step(&remove, &context).unwrap();
        run_step(&remove, &context).unwrap();
        assert!(!work.join("dst").exists());
    }

    /// Covers the case: the tail keeps the end of the text.
    #[test]
    fn the_tail_keeps_the_end_of_the_text() {
        let long = "x".repeat(ERROR_TAIL_CHARS + 50) + "end";
        let kept = tail(long.as_bytes());
        assert_eq!(kept.chars().count(), ERROR_TAIL_CHARS);
        assert!(kept.ends_with("end"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
