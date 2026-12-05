// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/signal_handlers.rs
// Responsibility:   The handlers `on_signal` run when a signal cancels the program, and `exec` ends the program.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The handlers `on_signal` run when a signal cancels the program, and `exec`
//! ends the program: the language front end, the planner, the executor and
//! the journal over a real directory, with the cancellation that the command
//! line makes of a received signal.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use nurt_contracts::envelope::{Request, Response};
use nurt_contracts::stage::{CancelReason, CancelToken};
use nurt_core::config::ConfigSources;
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

/// Longest wait for the program to report that it runs, and the interval at
/// which the report is looked for. The start of the program takes as long as
/// the machine needs, so the signal does not arrive after a fixed time but
/// after the program has registered its handlers.
const READY_WAIT: Duration = Duration::from_secs(60);
const READY_POLL: Duration = Duration::from_millis(10);

/// Name of the file that a program writes when its handlers are registered.
const READY: &str = "ready";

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
    root: PathBuf,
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

    fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.root.join(name)).ok()
    }

    /// Runs `program`, which writes the file [`READY`] when it sleeps, and
    /// cancels it with `reason` as soon as the file exists, as the command line
    /// does when the process receives a signal.
    fn run_until(&self, program: &str, reason: CancelReason) -> Response {
        let cancel = CancelToken::new();
        let signal = cancel.clone();
        let ready = self.root.join(READY);
        let raiser = thread::spawn(move || {
            let started = Instant::now();
            while !ready.exists() && started.elapsed() < READY_WAIT {
                thread::sleep(READY_POLL);
            }
            signal.cancel(reason);
        });
        let mut request = Request::program(program);
        request.options.script = Some(true);
        let response = self.engine.run_cancellable(&request, &cancel);
        raiser.join().unwrap();
        response
    }
}

/// A program that registers one handler per signal, each leaving its own
/// file, and then sleeps.
fn handlers(world: &World) -> String {
    let mut text = String::new();
    for name in ["interrupt", "terminate", "hangup"] {
        text.push_str(&format!(
            "on_signal {name} {{\n    write \"{path}\" \"{name}\" mode: overwrite\n}}\n",
            path = world.at(name),
        ));
    }
    text.push_str(&ready_line(world));
    text.push_str("sleep 30s\n");
    text
}

/// The statement with which a program reports that it runs.
fn ready_line(world: &World) -> String {
    format!("write \"{}\" \"1\" mode: overwrite\n", world.at(READY))
}

#[test]
fn an_interrupt_runs_the_handler_of_interrupt_only() {
    let world = world();
    let response = world.run_until(&handlers(&world), CancelReason::Requested);
    assert_ne!(
        response.report.status,
        nurt_contracts::report::ReportStatus::Ok
    );
    assert_eq!(world.read("interrupt").as_deref(), Some("interrupt"));
    assert_eq!(world.read("terminate"), None);
    assert_eq!(world.read("hangup"), None);
}

#[test]
fn a_termination_runs_the_handlers_of_terminate_and_hangup() {
    let world = world();
    world.run_until(&handlers(&world), CancelReason::Shutdown);
    assert_eq!(world.read("terminate").as_deref(), Some("terminate"));
    assert_eq!(world.read("hangup").as_deref(), Some("hangup"));
    assert_eq!(world.read("interrupt"), None);
}

#[test]
fn a_hangup_runs_the_handler_of_hangup_only() {
    let world = world();
    world.run_until(&handlers(&world), CancelReason::Hangup);
    assert_eq!(world.read("hangup").as_deref(), Some("hangup"));
    assert_eq!(world.read("terminate"), None);
    assert_eq!(world.read("interrupt"), None);
}

#[test]
fn a_program_that_ends_by_itself_runs_no_handler_of_a_signal() {
    let world = world();
    let program = format!(
        "on_signal interrupt {{\n    write \"{}\" \"x\" mode: overwrite\n}}\nsleep 10ms\n",
        world.at("interrupt")
    );
    let response = world.engine.run(&Request::program(program));
    assert_eq!(
        response.report.status,
        nurt_contracts::report::ReportStatus::Ok
    );
    assert_eq!(world.read("interrupt"), None);
}

#[test]
fn a_cleanup_of_on_exit_runs_after_a_signal() {
    let world = world();
    let program = format!(
        "on_exit {{\n    write \"{}\" \"cleaned\" mode: overwrite\n}}\n{}sleep 30s\n",
        world.at("out"),
        ready_line(&world)
    );
    world.run_until(&program, CancelReason::Hangup);
    assert_eq!(world.read("out").as_deref(), Some("cleaned"));
}

/// `exec` hands the process over: the statements after it do not run, the
/// cleanups do, and the program has the exit code 0.
#[cfg(unix)]
#[test]
fn no_statement_runs_after_exec() {
    let world = world();
    nurt_core::allow_replacement();
    drop(nurt_core::take_replacement());
    // The program `true` lies in `/usr/bin` on Linux and on macOS, which has no
    // `/bin/true`.
    let program = format!(
        "on_exit {{\n    write \"{cleaned}\" \"cleaned\" mode: overwrite\n}}\nexec [\"/usr/bin/true\"] cwd: \"{root}\"\nwrite \"{after}\" \"after\" mode: overwrite\n",
        cleaned = world.at("cleaned"),
        root = world.at(""),
        after = world.at("after"),
    );
    let mut request = Request::program(program);
    request.options.script = Some(true);
    request.options.approve = Some(true);
    let response = world.engine.run(&request);
    let replacement = nurt_core::take_replacement();
    assert_eq!(
        response.report.status,
        nurt_contracts::report::ReportStatus::Ok,
        "{:?}",
        response.report.error
    );
    assert_eq!(response.report.exit, Some(0));
    assert!(replacement.is_some(), "the program was handed over");
    assert_eq!(world.read("after"), None);
    assert_eq!(world.read("cleaned").as_deref(), Some("cleaned"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
