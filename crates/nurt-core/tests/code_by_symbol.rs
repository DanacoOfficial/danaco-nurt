// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/code_by_symbol.rs
// Responsibility:   `code.read` and `code.edit` run end to end over a real directory.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `code.read` and `code.edit` run end to end over a real directory: the
//! language front end, the planner, the executor, the journal and `undo`.
//!
//! A definition is read and changed by the name of its symbol; a change is
//! one journal entry that `undo` restores, takes part in a `steps` block, and
//! is not written when it adds a syntax error.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::{Request, RequestOptions, Response};
use nurt_contracts::error::ErrorCode;
use nurt_contracts::report::ReportStatus;
use nurt_core::config::ConfigSources;
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

/// The engine over `state`, with `project` declared as the project and a
/// reserve of 1 MiB, so that a write there is neither a write in the home
/// directory outside the project nor left without a journal, whatever the
/// place of the target directory of the build and the free space of its
/// volume.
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

struct World {
    _temp: tempfile::TempDir,
    root: std::path::PathBuf,
    engine: Engine,
}

fn world() -> World {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir_all(&root).unwrap();
    let engine = engine(&temp.path().join("state"), &root);
    World {
        _temp: temp,
        root,
        engine,
    }
}

impl World {
    /// A path of the work directory as program text.
    fn at(&self, name: &str) -> String {
        self.root.join(name).to_string_lossy().replace('\\', "/")
    }

    fn put(&self, name: &str, text: &str) {
        let path = self.root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.root.join(name)).unwrap()
    }

    fn run(&self, program: &str) -> Response {
        let response = self.engine.run(&Request::program(program));
        response.validate().unwrap();
        response
    }

    fn preview(&self, program: &str) -> Response {
        let options = RequestOptions {
            preview: Some(true),
            ..RequestOptions::default()
        };
        let response = self
            .engine
            .run(&Request::program(program).with_options(options));
        response.validate().unwrap();
        response
    }

    /// `code.edit` of `symbol` in `file` with the rest of the call.
    fn edit(&self, file: &str, symbol: &str, rest: &str) -> Response {
        self.run(&self.edit_program(file, symbol, rest))
    }

    fn edit_program(&self, file: &str, symbol: &str, rest: &str) -> String {
        format!("code.edit \"{}\" \"{symbol}\" {rest}", self.at(file))
    }
}

fn code_of(response: &Response) -> Option<ErrorCode> {
    response.report.error.as_ref().map(|error| error.code)
}

fn message(response: &Response) -> String {
    response
        .report
        .error
        .as_ref()
        .map(|error| match &error.cause {
            Some(cause) => format!(
                "{} (cause {}: {})",
                error.message, cause.code, cause.message
            ),
            None => error.message.clone(),
        })
        .unwrap_or_default()
}

fn assert_ok(response: &Response) {
    assert_eq!(
        response.report.status,
        ReportStatus::Ok,
        "{} {}",
        code_of(response).map_or("no error", ErrorCode::as_str),
        message(response)
    );
}

const STACK_PY: &str = "class Stack:
    def __init__(self):
        self.items = []

    def push(self, item):
        self.items.append(item)

    def pop(self):
        return self.items.pop()
";

const LIB_RS: &str = "pub struct Counter {
    pub count: u32,
}

impl Counter {
    pub fn new() -> Self {
        Counter { count: 0 }
    }
}

pub fn total(a: u32, b: u32) -> u32 {
    a + b
}
";

const SERVER_GO: &str = "package server

import \"fmt\"

func Start(port int) error {
\tfmt.Println(port)
\treturn nil
}
";

#[test]
fn code_read_gives_the_lines_of_one_definition() {
    let world = world();
    world.put("stack.py", STACK_PY);
    let response = world.run(&format!(
        "code.read \"{}\" \"Stack.pop\"",
        world.at("stack.py")
    ));
    assert_ok(&response);
    let text = serde_json::to_string(&response.report).unwrap();
    assert!(text.contains("return self.items.pop()"), "{text}");
    assert!(!text.contains("self.items = []"), "{text}");
}

#[test]
fn replace_body_keeps_the_signature_and_indents_the_new_lines() {
    let world = world();
    world.put("stack.py", STACK_PY);
    let response = world.edit(
        "stack.py",
        "Stack.push",
        "action: replace_body with: \"self.items.append(item)\\nreturn len(self.items)\"",
    );
    assert_ok(&response);
    assert_eq!(
        world.read("stack.py"),
        STACK_PY.replace(
            "        self.items.append(item)\n",
            "        self.items.append(item)\n        return len(self.items)\n"
        )
    );
}

#[test]
fn replace_body_of_a_braced_function_keeps_the_signature() {
    let world = world();
    world.put("lib.rs", LIB_RS);
    let response = world.edit(
        "lib.rs",
        "total",
        "action: replace_body with: \"let sum = a + b;\\nsum\"",
    );
    assert_ok(&response);
    assert!(
        world
            .read("lib.rs")
            .ends_with("pub fn total(a: u32, b: u32) -> u32 {\n    let sum = a + b;\n    sum\n}\n")
    );
}

#[test]
fn replace_swaps_the_whole_definition() {
    let world = world();
    world.put("lib.rs", LIB_RS);
    let response = world.edit(
        "lib.rs",
        "total",
        "action: replace with: \"pub fn total(values: &[u32]) -> u32 {\\n    values.iter().sum()\\n}\"",
    );
    assert_ok(&response);
    assert!(
        world
            .read("lib.rs")
            .ends_with("pub fn total(values: &[u32]) -> u32 {\n    values.iter().sum()\n}\n")
    );
}

#[test]
fn insert_after_and_before_separate_the_text_with_a_blank_line() {
    let world = world();
    world.put("lib.rs", LIB_RS);
    let response = world.edit(
        "lib.rs",
        "total",
        "action: insert_after with: \"pub fn average(a: u32, b: u32) -> u32 {\\n    total(a, b) / 2\\n}\"",
    );
    assert_ok(&response);
    assert!(world.read("lib.rs").ends_with(
        "    a + b\n}\n\npub fn average(a: u32, b: u32) -> u32 {\n    total(a, b) / 2\n}\n"
    ));
    let response = world.edit(
        "lib.rs",
        "total",
        "action: insert_before with: \"pub const LIMIT: u32 = 9;\"",
    );
    assert_ok(&response);
    assert!(
        world
            .read("lib.rs")
            .contains("}\n\npub const LIMIT: u32 = 9;\n\npub fn total")
    );
}

#[test]
fn remove_deletes_the_definition_and_one_blank_line() {
    let world = world();
    world.put("stack.py", STACK_PY);
    let response = world.edit("stack.py", "Stack.pop", "action: remove");
    assert_ok(&response);
    assert_eq!(
        world.read("stack.py"),
        "class Stack:\n    def __init__(self):\n        self.items = []\n\n    def push(self, item):\n        self.items.append(item)\n"
    );
}

#[test]
fn add_member_appends_to_a_class_a_structure_and_an_impl_block() {
    let world = world();
    world.put("stack.py", STACK_PY);
    let response = world.edit(
        "stack.py",
        "Stack",
        "action: add_member with: \"def peek(self):\\n    return self.items[-1]\"",
    );
    assert_ok(&response);
    assert!(world.read("stack.py").ends_with(
        "        return self.items.pop()\n\n    def peek(self):\n        return self.items[-1]\n"
    ));

    world.put("lib.rs", LIB_RS);
    let response = world.edit(
        "lib.rs",
        "Counter",
        "action: add_member with: \"pub label: String,\"",
    );
    assert_ok(&response);
    assert!(
        world
            .read("lib.rs")
            .starts_with("pub struct Counter {\n    pub count: u32,\n    pub label: String,\n}\n")
    );
    let response = world.edit(
        "lib.rs",
        "Counter",
        "action: add_member with: \"pub fn get(&self) -> u32 {\\n    self.count\\n}\"",
    );
    assert_ok(&response);
    assert!(world.read("lib.rs").contains(
        "        Counter { count: 0 }\n    }\n\n    pub fn get(&self) -> u32 {\n        self.count\n    }\n}\n"
    ));
}

#[test]
fn a_go_function_body_is_indented_with_tabs() {
    let world = world();
    world.put("server.go", SERVER_GO);
    let response = world.edit(
        "server.go",
        "Start",
        "action: replace_body with: \"fmt.Println(\\\"start\\\", port)\\nreturn nil\"",
    );
    assert_ok(&response);
    assert!(world.read("server.go").ends_with(
        "func Start(port int) error {\n\tfmt.Println(\"start\", port)\n\treturn nil\n}\n"
    ));
}

#[test]
fn an_ambiguous_symbol_lists_programs_that_name_each_definition() {
    let world = world();
    world.put(
        "two.py",
        "class A:\n    def run(self):\n        return 1\n\n\nclass B:\n    def run(self):\n        return 2\n",
    );
    let response = world.edit("two.py", "run", "action: replace_body with: \"return 3\"");
    assert_eq!(
        code_of(&response),
        Some(ErrorCode::Ambiguous),
        "{}",
        message(&response)
    );
    let error = response.report.error.as_ref().unwrap();
    assert_eq!(error.candidates.len(), 2);
    assert!(
        error.candidates[0].program.ends_with(" line: 2"),
        "{}",
        error.candidates[0].program
    );
    assert!(
        error.candidates[1].program.ends_with(" line: 7"),
        "{}",
        error.candidates[1].program
    );
    let again = world.run(&error.candidates[1].program);
    assert_ok(&again);
    assert_eq!(
        world.read("two.py"),
        "class A:\n    def run(self):\n        return 1\n\n\nclass B:\n    def run(self):\n        return 3\n"
    );
    let qualified = world.edit("two.py", "A.run", "action: replace_body with: \"return 4\"");
    assert_ok(&qualified);
}

#[test]
fn a_missing_symbol_names_the_closest_definitions() {
    let world = world();
    world.put("stack.py", STACK_PY);
    let response = world.edit("stack.py", "Stack.pus", "action: remove");
    assert_eq!(code_of(&response), Some(ErrorCode::SymbolNotFound));
    assert!(
        message(&response).contains("Stack.push"),
        "{}",
        message(&response)
    );
}

#[test]
fn a_change_that_adds_a_syntax_error_is_not_written() {
    let world = world();
    world.put("lib.rs", LIB_RS);
    let response = world.edit(
        "lib.rs",
        "total",
        "action: replace_body with: \"let sum = (a + b;\\nsum\"",
    );
    assert_eq!(
        code_of(&response),
        Some(ErrorCode::RolledBack),
        "{}",
        message(&response)
    );
    assert_eq!(world.read("lib.rs"), LIB_RS);
    let error = response.report.error.as_ref().unwrap();
    let cause = error
        .cause
        .as_ref()
        .expect("the first new error is the cause");
    assert!(cause.location.as_ref().and_then(|at| at.line).is_some());
}

#[test]
fn a_language_without_a_grammar_lists_the_supported_ones() {
    let world = world();
    world.put("notes.txt", "total\n");
    let response = world.edit("notes.txt", "total", "action: remove");
    assert_eq!(code_of(&response), Some(ErrorCode::UnsupportedLanguage));
    assert!(
        message(&response).contains("python"),
        "{}",
        message(&response)
    );
    assert!(
        message(&response).contains("rust"),
        "{}",
        message(&response)
    );
}

#[test]
fn the_preview_changes_nothing_and_states_the_lines() {
    let world = world();
    world.put("stack.py", STACK_PY);
    let response = world.preview(&world.edit_program(
        "stack.py",
        "Stack.pop",
        "action: replace_body with: \"return None\"",
    ));
    assert_eq!(
        response.report.status,
        ReportStatus::Planned,
        "{}",
        message(&response)
    );
    assert_eq!(world.read("stack.py"), STACK_PY);
    let text = serde_json::to_string(&response.report).unwrap();
    assert!(text.contains("8-9"), "{text}");
}

#[test]
fn one_undo_restores_a_change_and_if_match_guards_it() {
    let world = world();
    world.put("stack.py", STACK_PY);
    let response = world.edit(
        "stack.py",
        "Stack.pop",
        "action: replace_body with: \"return None\"",
    );
    assert_ok(&response);
    assert!(world.read("stack.py").ends_with("        return None\n"));
    assert_ok(&world.run("undo"));
    assert_eq!(world.read("stack.py"), STACK_PY);

    let stale = world.edit(
        "stack.py",
        "Stack.pop",
        "action: remove if_match: \"1-1-1-1-1\"",
    );
    assert_eq!(
        code_of(&stale),
        Some(ErrorCode::Stale),
        "{}",
        message(&stale)
    );
    assert_eq!(world.read("stack.py"), STACK_PY);
}

#[test]
fn code_edit_steps_in_one_block_stand_or_fall_together() {
    let world = world();
    world.put("stack.py", STACK_PY);
    world.put("lib.rs", LIB_RS);
    let program = format!(
        "steps {{\n    code.edit \"{}\" \"Stack.pop\" action: replace_body with: \"return None\"\n    code.edit \"{}\" \"total\" action: replace_body with: \"a * b\"\n}}\n",
        world.at("stack.py"),
        world.at("lib.rs")
    );
    let response = world.run(&program);
    assert_ok(&response);
    assert!(world.read("stack.py").ends_with("        return None\n"));
    assert!(world.read("lib.rs").contains("    a * b\n"));
    assert_ok(&world.run("undo"));
    assert_eq!(world.read("stack.py"), STACK_PY);
    assert_eq!(world.read("lib.rs"), LIB_RS);

    let failing = format!(
        "steps {{\n    code.edit \"{}\" \"Stack.pop\" action: replace_body with: \"return None\"\n    code.edit \"{}\" \"missing_name\" action: remove\n}}\n",
        world.at("stack.py"),
        world.at("lib.rs")
    );
    let response = world.run(&failing);
    assert!(response.report.error.is_some());
    assert_eq!(world.read("stack.py"), STACK_PY);
    assert_eq!(world.read("lib.rs"), LIB_RS);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
