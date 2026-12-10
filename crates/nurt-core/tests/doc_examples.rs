// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/doc_examples.rs
// Responsibility:   Binds and runs the examples of the documentation and binds the example programs with the real engine.
// Dependencies:     nurt-core, nurt-contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The examples of the command pages, the guides, the groups and the cookbook
//! (the blocks `nurt example`) go through the real engine.
//!
//! The first test binds every example with the call parameter `base` set, as
//! `nurt_check` does, so that a relative path that the language refuses, an
//! unknown parameter, a parameter of the wrong type and a command that does not
//! exist fail the build. The second test runs the examples that only work on
//! files, in a sandbox that holds the snapshot of the block `json fs-before`,
//! so that an example has to work as it is written. The third test binds
//! every program of `examples/nurt`, the ready-made programs that the site
//! shows.
//!
//! The examples of `journal.*`, `log.*` and `trash.*` are left out: those
//! commands change with the work on the log. An example that cannot work in
//! a bare directory for a reason that is not a defect of the example is named,
//! with the reason, in [`NOT_BOUND`] and [`NOT_RUN`].

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nurt_contracts::envelope::{Request, RequestOptions};
use nurt_core::config::ConfigSources;
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

/// Directories of the documentation that hold examples.
const DIRECTORIES: &[&str] = &["commands", "guides", "groups", "cookbook"];

/// Directory of the example programs, relative to the root of the repository.
const PROGRAMS_DIRECTORY: &str = "examples/nurt";

/// Groups of commands whose examples are not tested here.
const SKIPPED_PREFIXES: &[&str] = &["journal.", "log.", "trash."];

/// Examples that do not bind in a bare directory, as a part of the program text
/// and the reason.
const NOT_BOUND: &[(&str, &str)] = &[];

/// Codes of the errors of an example written for another system: the command,
/// the scope or the path exists on that system only.
const OTHER_SYSTEM: &[&str] = &["E_OS_ONLY", "E_PATH_FOREIGN"];

/// Examples that do not run in a sandbox of their snapshot, as a part of the
/// program text and the reason.
const NOT_RUN: &[(&str, &str)] = &[
    (
        "rename \".jpeg\" \".jpg\"",
        "the snapshot of the page has no name with the old extension",
    ),
    (
        "if_match: \"1a2b3c4d\"",
        "the etag of the page is a placeholder, not a hash",
    ),
    (
        "lines: 10..20 line_numbers: true",
        "the file of the snapshot has one line",
    ),
];

/// Commands that work on files and records only, so that an example with a
/// snapshot can run in a sandbox.
const FILE_COMMANDS: &[&str] = &[
    "read", "list", "find", "search", "lines", "info", "write", "copy", "move", "remove",
    "replace", "insert", "edit", "rename", "create", "count", "filter", "sort", "select", "first",
    "last", "skip",
];

/// An example of a page.
struct Example {
    /// Page it comes from.
    file: String,
    /// Program text.
    program: String,
    /// Snapshot of the files, as JSON text.
    snapshot: Option<String>,
}

fn docs_directory(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("docs")
        .join(name)
}

/// The examples of a page: a block `nurt example`, and the block
/// `json fs-before` that follows it before the next heading.
fn examples_of(file: &Path) -> Vec<Example> {
    let text = fs::read_to_string(file).unwrap();
    let name = file.file_name().unwrap().to_string_lossy().into_owned();
    let mut found: Vec<Example> = Vec::new();
    let mut open = false;
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let line = line.trim();
        if line.starts_with('#') {
            open = false;
            continue;
        }
        let Some(info) = line.strip_prefix("```") else {
            continue;
        };
        let body: Vec<&str> = lines
            .by_ref()
            .take_while(|text| text.trim() != "```")
            .collect();
        match info.trim() {
            "nurt example" => {
                found.push(Example {
                    file: name.clone(),
                    program: body.join("\n"),
                    snapshot: None,
                });
                open = true;
            }
            "json fs-before" if open => {
                if let Some(last) = found.last_mut() {
                    last.snapshot = Some(body.join("\n"));
                }
            }
            _ => {}
        }
    }
    found
}

fn all_examples() -> Vec<Example> {
    let mut found = Vec::new();
    for directory in DIRECTORIES {
        let mut files: Vec<PathBuf> = fs::read_dir(docs_directory(directory))
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                    .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        for file in files {
            let name = file.file_name().unwrap().to_string_lossy().into_owned();
            if SKIPPED_PREFIXES
                .iter()
                .any(|prefix| name.starts_with(prefix))
            {
                continue;
            }
            found.extend(examples_of(&file));
        }
    }
    found
        .into_iter()
        .filter(|example| !names_a_skipped_command(&example.program))
        .collect()
}

/// Words of a program that start a stage: the first word of a line and the
/// word after `|>`.
fn commands_of(program: &str) -> Vec<String> {
    let mut commands = Vec::new();
    for line in program.lines() {
        let line = line.trim();
        let line = line
            .split_once('=')
            .filter(|(head, _)| head.trim_start().starts_with("let "))
            .map_or(line, |(_, tail)| tail.trim());
        for (index, stage) in line.split("|>").enumerate() {
            let stage = stage.trim().trim_start_matches('(');
            if index == 0 && stage.starts_with('@') {
                continue;
            }
            if let Some(word) = stage.split_whitespace().next() {
                commands.push(word.to_owned());
            }
        }
    }
    commands
}

fn names_a_skipped_command(program: &str) -> bool {
    commands_of(program).iter().any(|word| {
        SKIPPED_PREFIXES
            .iter()
            .any(|prefix| word.starts_with(prefix))
    })
}

fn engine(state: &Path, project: &Path) -> Engine {
    let frontend = LanguageFrontend::new().expect("embedded front end");
    let scope = nurt_core::config::toml_table(
        &format!(
            "[scope]\nproject_roots = [{:?}]\n[space]\nreserve = \"1mib\"\n",
            project.to_string_lossy()
        ),
        "test",
    )
    .expect("the scope of the test is a table");
    Engine::open(
        EngineConfig::system()
            .with_sources(ConfigSources::isolated().with_embedded(scope))
            .with_state_dir(state)
            .with_frontend(Arc::new(frontend)),
    )
    .expect("engine opens in a temporary directory")
}

fn sandbox() -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir_all(&root).unwrap();
    (temp, root)
}

fn text_of(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn excused(table: &[(&str, &str)], program: &str) -> bool {
    table.iter().any(|(part, _)| program.contains(part))
}

#[test]
fn every_example_binds_with_a_base() {
    let (temp, root) = sandbox();
    let engine = engine(&temp.path().join("state"), &root);
    let examples = all_examples();
    assert!(
        examples.len() > 100,
        "only {} examples found; is the documentation in place?",
        examples.len()
    );
    let mut failures = Vec::new();
    for example in &examples {
        if example.file.starts_with('_') || excused(NOT_BOUND, &example.program) {
            continue;
        }
        let options = RequestOptions {
            base: Some(text_of(&root)),
            ..RequestOptions::default()
        };
        let request = Request::program(example.program.clone()).with_options(options);
        if let Err(error) = engine.check(&request) {
            if OTHER_SYSTEM.contains(&error.code().as_str()) {
                continue;
            }
            failures.push(format!(
                "{}: {}\n    {}: {}",
                example.file,
                example.program.replace('\n', "\n    "),
                error.code(),
                error.data().message
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} examples do not bind:\n{}",
        failures.len(),
        examples.len(),
        failures.join("\n")
    );
}

/// Checks that every program of `examples/nurt` binds with a base, so that a
/// program kept in the repository and shown on the site stays valid.
#[test]
fn every_example_program_binds() {
    let (temp, root) = sandbox();
    let engine = engine(&temp.path().join("state"), &root);
    let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(PROGRAMS_DIRECTORY);
    let mut programs: Vec<PathBuf> = fs::read_dir(&directory)
        .unwrap()
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "nurt"))
        .collect();
    programs.sort();
    assert!(
        !programs.is_empty(),
        "no programs in {}",
        directory.display()
    );
    let mut failures = Vec::new();
    for path in &programs {
        let options = RequestOptions {
            base: Some(text_of(&root)),
            ..RequestOptions::default()
        };
        let program = fs::read_to_string(path).unwrap();
        let request = Request::program(program).with_options(options);
        if let Err(error) = engine.check(&request) {
            failures.push(format!(
                "{}: {}: {}",
                path.display(),
                error.code(),
                error.data().message
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Checks that the site shows every program of `examples/nurt` as it is kept
/// in the repository: the text after the comment lines of the head of the file
/// is a block `nurt` of the page of use cases in English and in Polish.
#[test]
fn the_site_shows_every_example_program_as_it_is_kept() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let pages: Vec<String> = ["en", "pl"]
        .iter()
        .map(|language| {
            let page = root
                .join("website/src/content/pages")
                .join(language)
                .join("product/use-cases.mdx");
            fs::read_to_string(page).unwrap()
        })
        .collect();
    let mut failures = Vec::new();
    for entry in fs::read_dir(root.join(PROGRAMS_DIRECTORY)).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "nurt") {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        let body: Vec<&str> = text
            .lines()
            .skip_while(|line| line.starts_with('#'))
            .collect();
        let block = format!("```nurt\n{}\n```", body.join("\n").trim_end());
        for (language, page) in ["en", "pl"].iter().zip(&pages) {
            if !page.contains(&block) {
                failures.push(format!("{language}: {}", path.display()));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The program and the snapshot of an example moved below `prefix`: every
/// absolute path of the snapshot, and every quoted path of the program that
/// starts with the first directory of one of them.
fn moved_below(example: &Example, prefix: &str) -> Option<(String, Vec<(String, String)>)> {
    let snapshot: serde_json::Value = serde_json::from_str(example.snapshot.as_deref()?).ok()?;
    let entries = snapshot.get("entries")?.as_array()?;
    let mut roots: Vec<String> = Vec::new();
    let mut files = Vec::new();
    for entry in entries {
        let path = entry.get("path")?.as_str()?;
        let kind = entry.get("type")?.as_str()?;
        let first = path.trim_start_matches('/').split('/').next()?.to_owned();
        if !roots.contains(&first) {
            roots.push(first);
        }
        let content = entry
            .get("content_utf8")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        files.push((format!("{prefix}{path}"), format!("{kind}\n{content}")));
    }
    let mut program = example.program.clone();
    for first in &roots {
        program = program
            .replace(&format!("\"/{first}/"), &format!("\"{prefix}/{first}/"))
            .replace(&format!("\"/{first}\""), &format!("\"{prefix}/{first}\""));
    }
    Some((program, files))
}

#[test]
fn the_examples_of_files_run_in_a_sandbox_of_their_snapshot() {
    let (temp, root) = sandbox();
    let engine = engine(&temp.path().join("state"), &root);
    let mut failures = Vec::new();
    let mut ran = 0;
    for (number, example) in all_examples().iter().enumerate() {
        let file_only = commands_of(&example.program)
            .iter()
            .all(|word| FILE_COMMANDS.contains(&word.as_str()));
        if !file_only || example.snapshot.is_none() || excused(NOT_RUN, &example.program) {
            continue;
        }
        let place = root.join(format!("example-{number}"));
        let prefix = text_of(&place);
        let Some((program, files)) = moved_below(example, &prefix) else {
            continue;
        };
        for (path, content) in &files {
            let (kind, content) = content.split_once('\n').unwrap_or(("file", ""));
            let path = PathBuf::from(path);
            if kind == "dir" {
                fs::create_dir_all(&path).unwrap();
            } else if kind == "file" {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(&path, content).unwrap();
            }
        }
        let options = RequestOptions {
            base: Some(prefix),
            approve: Some(true),
            ..RequestOptions::default()
        };
        let response = engine.run(&Request::program(program.clone()).with_options(options));
        ran += 1;
        if let Some(error) = &response.report.error {
            failures.push(format!(
                "{}: {}\n    {}: {}",
                example.file,
                example.program.replace('\n', "\n    "),
                error.code,
                error.message
            ));
        }
    }
    assert!(ran > 10, "only {ran} examples ran; do the snapshots parse?");
    assert!(
        failures.is_empty(),
        "{} of {ran} examples fail in their sandbox:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
