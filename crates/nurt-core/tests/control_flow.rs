// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/control_flow.rs
// Responsibility:   Chains, `try`, cleanups, `return`, `exit`, `import`, `with` and numeric loops run end to end over a real directory.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Chains, `try`, cleanups, `return`, `exit`, `import`, `with` and numeric
//! loops run end to end: the language front end, the planner, the executor
//! and the journal, over a real directory.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::{Request, Response};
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

/// A directory with an engine over it.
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
        let path = self.root.join(name);
        path.to_string_lossy().replace('\\', "/")
    }

    fn put(&self, name: &str, text: &str) {
        let path = self.root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        // `import` refuses a file that its group can write, which a umask of
        // 002 gives; the files of the tests are written as with a umask of 022
        // whatever the umask of the host.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            fs::set_permissions(&path, fs::Permissions::from_mode(mode & !0o022)).unwrap();
        }
    }

    fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.root.join(name)).ok()
    }

    fn run(&self, program: &str) -> Response {
        let response = self.engine.run(&Request::program(program));
        response.validate().unwrap();
        response
    }
}

fn code(response: &Response) -> Option<ErrorCode> {
    response.report.error.as_ref().map(|error| error.code)
}

fn assert_ok(response: &Response) {
    assert_eq!(
        response.report.status,
        ReportStatus::Ok,
        "{:?}",
        response.report.error
    );
}

#[test]
fn a_chain_runs_the_second_statement_after_a_success() {
    let world = world();
    let response = world.run(&format!(
        "write \"{a}\" \"1\" mode: overwrite && write \"{b}\" \"2\" mode: overwrite\n",
        a = world.at("a"),
        b = world.at("b"),
    ));
    assert_ok(&response);
    assert_eq!(world.read("a").as_deref(), Some("1"));
    assert_eq!(world.read("b").as_deref(), Some("2"));
}

#[test]
fn a_chain_runs_the_alternative_after_an_error() {
    let world = world();
    let response = world.run(&format!(
        "remove \"{missing}\" on_missing: error || write \"{out}\" \"fallback\" mode: overwrite\n",
        missing = world.at("missing"),
        out = world.at("out"),
    ));
    assert_ok(&response);
    assert_eq!(world.read("out").as_deref(), Some("fallback"));
}

#[test]
fn a_chain_that_ends_with_an_error_is_rolled_back_as_a_whole() {
    let world = world();
    let response = world.run(&format!(
        "write \"{a}\" \"1\" mode: overwrite && remove \"{missing}\" on_missing: error\n",
        a = world.at("a"),
        missing = world.at("missing"),
    ));
    assert_ne!(response.report.status, ReportStatus::Ok);
    assert!(code(&response).is_some());
    assert!(world.read("a").is_none());
}

#[test]
fn try_restores_the_block_and_runs_the_handler_with_the_error() {
    let world = world();
    let probe = world.run(&format!(
        "remove \"{}\" on_missing: error\n",
        world.at("missing")
    ));
    let expected = code(&probe).expect("the removal of a missing file fails");
    let response = world.run(&format!(
        "try {{\n    write \"{a}\" \"1\" mode: overwrite\n    remove \"{missing}\" on_missing: error\n}} on_error as e {{\n    write \"{out}\" e.code mode: overwrite\n}}\n",
        a = world.at("a"),
        missing = world.at("missing"),
        out = world.at("out"),
    ));
    assert_ok(&response);
    assert!(world.read("a").is_none(), "the block was restored");
    assert_eq!(world.read("out").as_deref(), Some(expected.as_str()));
}

#[test]
fn finally_runs_after_a_block_that_succeeded_and_after_one_that_failed() {
    let world = world();
    let succeeded = world.run(&format!(
        "try {{\n    write \"{a}\" \"1\" mode: overwrite\n}} finally {{\n    write \"{done}\" \"done\" mode: overwrite\n}}\n",
        a = world.at("a"),
        done = world.at("done"),
    ));
    assert_ok(&succeeded);
    assert_eq!(world.read("a").as_deref(), Some("1"));
    assert_eq!(world.read("done").as_deref(), Some("done"));
    fs::remove_file(world.root.join("done")).unwrap();
    let failed = world.run(&format!(
        "try {{\n    remove \"{missing}\" on_missing: error\n}} finally {{\n    write \"{done}\" \"done\" mode: overwrite\n}}\n",
        missing = world.at("missing"),
        done = world.at("done"),
    ));
    assert!(code(&failed).is_some());
    assert_ne!(failed.report.status, ReportStatus::Ok);
}

#[test]
fn a_cleanup_of_on_exit_runs_after_an_error_of_the_program() {
    let world = world();
    let response = world.run(&format!(
        "on_exit {{\n    write \"{out}\" \"cleaned\" mode: overwrite\n}}\nremove \"{missing}\" on_missing: error\n",
        out = world.at("out"),
        missing = world.at("missing"),
    ));
    assert!(code(&response).is_some());
    assert_eq!(world.read("out").as_deref(), Some("cleaned"));
}

#[test]
fn a_cleanup_is_not_allowed_inside_a_block() {
    let world = world();
    let response = world.run(&format!(
        "when true {{\n    on_exit {{\n        remove \"{}\"\n    }}\n}}\n",
        world.at("a")
    ));
    assert_eq!(code(&response), Some(ErrorCode::Arg));
}

#[test]
fn exit_gives_the_exit_code_to_the_report() {
    let world = world();
    let response = world.run("exit 3\n");
    assert_eq!(response.report.exit, Some(3));
    let beyond = world.run("exit 300\n");
    assert_eq!(code(&beyond), Some(ErrorCode::Type));
}

#[test]
fn exit_inside_a_function_and_return_outside_one_are_refused() {
    let world = world();
    let inside = world.run("define f() {\n    exit 1\n}\nf()\n");
    assert_eq!(code(&inside), Some(ErrorCode::Arg));
    let outside = world.run("return 1\n");
    assert_eq!(code(&outside), Some(ErrorCode::Arg));
}

#[test]
fn a_function_gives_the_value_of_return_in_a_condition() {
    let world = world();
    let response = world.run(&format!(
        "define twice(n: int): int {{\n    return @n * 2\n}}\nwhen twice(21) == 42 {{\n    write \"{out}\" \"yes\" mode: overwrite\n}}\n",
        out = world.at("out"),
    ));
    assert_ok(&response);
    assert_eq!(world.read("out").as_deref(), Some("yes"));
}

#[test]
fn a_call_in_a_condition_takes_named_arguments() {
    let world = world();
    let response = world.run(&format!(
        "define scale(x: int, n: int = 1, m: int = 10): int {{\n    return @x * @n + @m\n}}\nwhen scale(3, n: 2) == 16 and scale(3, m: 5) == 8 and scale(m: 0, x: 4) == 4 {{\n    write \"{out}\" \"named\" mode: overwrite\n}}\n",
        out = world.at("out"),
    ));
    assert_ok(&response);
    assert_eq!(world.read("out").as_deref(), Some("named"));
}

#[test]
fn a_call_in_the_argument_of_a_stage_takes_named_arguments() {
    let world = world();
    let response = world.run(&format!(
        "define label(n: int, prefix: text = \"id\"): text {{\n    return format(\"{{}}-{{}}\", @prefix, @n)\n}}\nwrite \"{out}\" label(7, prefix: \"x\") mode: overwrite\n",
        out = world.at("out"),
    ));
    assert_ok(&response);
    assert_eq!(world.read("out").as_deref(), Some("x-7"));
}

#[test]
fn a_call_with_an_unknown_or_repeated_name_fails_before_any_effect() {
    let world = world();
    let define = "define scale(x: int, n: int = 1): int {\n    return @x * @n\n}\n";
    let unknown = world.run(&format!(
        "{define}write \"{out}\" \"a\" mode: overwrite\nwhen scale(3, k: 2) == 6 {{\n    write \"{out}\" \"b\" mode: overwrite\n}}\n",
        out = world.at("out"),
    ));
    assert_eq!(code(&unknown), Some(ErrorCode::UnknownParam));
    let repeated = world.run(&format!(
        "{define}when scale(3, 2, n: 2) == 6 {{\n    write \"{out}\" \"b\" mode: overwrite\n}}\n",
        out = world.at("out"),
    ));
    assert_eq!(code(&repeated), Some(ErrorCode::ParamConflict));
    assert_eq!(world.read("out"), None);
}

#[test]
fn a_built_in_function_refuses_a_named_argument() {
    let world = world();
    let response = world.run(&format!(
        "when lower(\"A\", n: 2) == \"a\" {{\n    write \"{out}\" \"b\" mode: overwrite\n}}\n",
        out = world.at("out"),
    ));
    assert_eq!(code(&response), Some(ErrorCode::UnknownParam));
    assert_eq!(world.read("out"), None);
}

#[test]
fn a_function_calls_itself() {
    let world = world();
    let response = world.run(&format!(
        "define fact(n: int): int {{\n    when @n <= 1 {{\n        return 1\n    }}\n    return @n * fact(@n - 1)\n}}\nwhen fact(5) == 120 {{\n    write \"{out}\" \"120\" mode: overwrite\n}}\n",
        out = world.at("out"),
    ));
    assert_ok(&response);
    assert_eq!(world.read("out").as_deref(), Some("120"));
}

#[test]
fn each_visits_the_integers_of_a_range_with_a_step() {
    let world = world();
    let response = world.run(&format!(
        "each 1..10 as n step: 3 {{\n    when n == 7 {{\n        write \"{out}\" \"seven\" mode: overwrite\n    }}\n}}\n",
        out = world.at("out"),
    ));
    assert_ok(&response);
    assert_eq!(world.read("out").as_deref(), Some("seven"));
    let skipped = world.run(&format!(
        "each 1..10 as n step: 3 {{\n    when n == 8 {{\n        write \"{out}\" \"eight\" mode: overwrite\n    }}\n}}\n",
        out = world.at("other"),
    ));
    assert_ok(&skipped);
    assert!(world.read("other").is_none());
}

#[test]
fn step_needs_a_range() {
    let world = world();
    let list = world.run("each [1, 2] as n step: 2 {\n    break\n}\n");
    assert_eq!(code(&list), Some(ErrorCode::Arg));
}

#[test]
fn return_ends_a_loop_inside_a_function() {
    let world = world();
    let response = world.run(&format!(
        "define first_big(limit: int): int {{\n    each 1..100 as n {{\n        when n * n > @limit {{\n            return n\n        }}\n    }}\n    return 0\n}}\nwhen first_big(50) == 8 {{\n    write \"{out}\" \"8\" mode: overwrite\n}}\n",
        out = world.at("out"),
    ));
    assert_ok(&response);
    assert_eq!(world.read("out").as_deref(), Some("8"));
}

#[test]
fn import_loads_the_functions_of_a_file_without_running_it() {
    let world = world();
    world.put(
        "lib.nurt",
        "define greet(out: path) {\n    write @out \"hi\" mode: overwrite\n}\n",
    );
    let response = world.run(&format!(
        "import \"{lib}\"\ngreet(\"{out}\")\n",
        lib = world.at("lib.nurt"),
        out = world.at("out"),
    ));
    assert_ok(&response);
    assert_eq!(world.read("out").as_deref(), Some("hi"));
}

#[test]
fn import_refuses_a_file_that_holds_a_statement_that_runs() {
    let world = world();
    world.put(
        "lib.nurt",
        &format!("write \"{}\" \"x\" mode: overwrite\n", world.at("side")),
    );
    let response = world.run(&format!("import \"{}\"\n", world.at("lib.nurt")));
    assert_eq!(code(&response), Some(ErrorCode::Arg));
    assert!(world.read("side").is_none());
}

#[test]
fn import_refuses_a_cycle_and_a_missing_file() {
    let world = world();
    world.put("a.nurt", &format!("import \"{}\"\n", world.at("b.nurt")));
    world.put("b.nurt", &format!("import \"{}\"\n", world.at("a.nurt")));
    let cycle = world.run(&format!("import \"{}\"\n", world.at("a.nurt")));
    assert_eq!(code(&cycle), Some(ErrorCode::Arg));
    let missing = world.run(&format!("import \"{}\"\n", world.at("none.nurt")));
    assert_eq!(code(&missing), Some(ErrorCode::NotFound));
}

#[cfg(unix)]
#[test]
fn import_refuses_a_file_that_others_can_write() {
    use std::os::unix::fs::PermissionsExt;

    let world = world();
    world.put("lib.nurt", "define f() {\n    return 1\n}\n");
    let path = world.root.join("lib.nurt");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o666)).unwrap();
    let response = world.run(&format!("import \"{}\"\n", world.at("lib.nurt")));
    assert_eq!(code(&response), Some(ErrorCode::Arg));
}

#[test]
fn with_needs_an_option_and_refuses_an_unknown_one() {
    let world = world();
    let empty = world.run("with {\n    break\n}\n");
    assert!(code(&empty).is_some());
    let unknown = world.run(&format!(
        "with shell: \"sh\" {{\n    remove \"{}\"\n}}\n",
        world.at("a")
    ));
    assert_eq!(code(&unknown), Some(ErrorCode::UnknownParam));
}
