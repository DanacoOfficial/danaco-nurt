// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-nodehost/src/host/worker_host.rs
// Responsibility:   The host of a worker thread: its own runtime, event loop and environment, the script of the worker and the exit sequence.
// Dependencies:     std, nurt_js, nurt_node_bindings, crate::host, crate::exit_code
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The host of a worker thread.
//!
//! [`run`] is the entry function that the binding `worker` calls on the new
//! thread. It builds a runtime, an event loop and an environment of the role
//! `Worker` with the same steps as [`execute`](super::execute) takes for the main
//! thread, then runs the script `worker_main.js`. That script waits for the
//! message that loads the script of the worker, sends the standard streams of
//! the worker to the parent as messages and reports an uncaught exception to the
//! parent. The loop runs one iteration at a time, so that a request of the parent
//! to stop the worker (`worker.terminate()`) takes effect between the iterations
//! and, through the interrupt handle of the runtime, inside a running script.

use nurt_node_bindings::bindings::messaging::ports;
use nurt_node_bindings::bindings::worker::{
    WORKER_CONTEXT_KEY, WorkerContext, WorkerEnv, WorkerLaunch, WorkerOutcome,
};

use super::*;

const WORKER_MAIN_SOURCE: &str = include_str!("../worker_main.js");

/// The outcome of a worker that could not start or that failed inside the host.
fn failed(message: &str) -> WorkerOutcome {
    write_stream(2, &format!("node: {message}\n"));
    WorkerOutcome {
        exit_code: exit_code::UNCAUGHT_EXCEPTION,
        error: Some(("ERR_WORKER_INIT_FAILED".to_owned(), message.to_owned())),
    }
}

/// Creates the outcome of a worker that exited with the code.
fn outcome(exit_code: i32) -> WorkerOutcome {
    WorkerOutcome {
        exit_code,
        error: None,
    }
}

/// The object `context` of `worker_main.js`.
fn context_object(scope: &mut dyn Scope, launch: &WorkerContext) -> JsResult<Value> {
    let object = scope.new_object()?;
    scope.set_number(object, "threadId", f64::from(launch.thread_id))?;
    scope.set_string(object, "name", &launch.name)?;
    let variables = match &launch.env {
        WorkerEnv::Share => None,
        WorkerEnv::Copy(pairs) | WorkerEnv::Custom(pairs) => Some(pairs),
    };
    let env = match variables {
        None => scope.null(),
        Some(pairs) => {
            let env = scope.new_object()?;
            for (key, value) in pairs {
                scope.set_string(env, key, value)?;
            }
            env
        }
    };
    scope.set_named(object, "env", env)?;
    Ok(object)
}

/// Installs `workerRun(doEval, filename)` on the host object and runs
/// `worker_main.js`.
fn start_worker_script(
    scope: &mut dyn Scope,
    state: &Rc<HostState>,
    context: &WorkerContext,
) -> JsResult<()> {
    let Some(host) = state
        .host_object
        .get()
        .and_then(|handle| scope.persistent_get(handle))
    else {
        return Err(Thrown::error("the host object is not installed"));
    };
    let run_state = state.clone();
    scope.set_method(host, "workerRun", 2, move |scope, call| {
        let kind = call.arg(scope, 0);
        let text = call.arg(scope, 1);
        let text = scope.to_rust_string(text)?;
        let classic = scope.as_string(kind).is_some_and(|kind| kind == "classic");
        if classic {
            evaluate(
                scope,
                &run_state,
                "[worker eval]",
                &text,
                false,
                false,
                false,
            )?;
        } else if let Some(promise) = run_state.loaders.run_main(scope, &text)? {
            run_state.main_promise.set(Some(scope.persist(promise, 1)?));
        }
        Ok(scope.undefined())
    })?;
    let Some(internals) = state.internals(scope) else {
        return Err(Thrown::error("the bootstrap hooks are not installed"));
    };
    let start_library = scope.get_named(host, "startLibrary")?;
    let require = scope.call(start_library, host, &[])?;
    let info = context_object(scope, context)?;
    let function = scope.compile_function(
        &["host", "internals", "require", "context"],
        WORKER_MAIN_SOURCE,
        &ScriptOptions::new("node:internal/nurt/worker_main").strict(),
    )?;
    let receiver = scope.undefined();
    scope.call(function, receiver, &[host, internals, require, info])?;
    Ok(())
}

/// Runs a worker thread to its end and reports how it ended.
pub(crate) fn run(launch: WorkerLaunch) -> WorkerOutcome {
    let env_port = launch.env_port.clone();
    let result = run_worker(launch);
    ports::shutdown_thread();
    env_port.close_link();
    result
}

/// Runs the worker and returns its outcome.
fn run_worker(launch: WorkerLaunch) -> WorkerOutcome {
    let control = launch.control.clone();
    let flags = launch.config.flags.clone();
    let options = NodeOptions::default();
    let runtime_options = RuntimeOptions::unlimited()
        .with_max_old_space_mib(flags.max_old_space_mib)
        .with_stack_size_kib(flags.stack_size_kib);
    let runtime = match Runtime::new(&runtime_options) {
        Ok(runtime) => Rc::new(runtime),
        Err(error) => return failed(&error.to_string()),
    };
    let context: Context = match runtime.new_context() {
        Ok(context) => context,
        Err(error) => return failed(&error.to_string()),
    };
    let event_loop = match EventLoop::new(LoopConfig { threadpool_size: 1 }) {
        Ok(event_loop) => Rc::new(event_loop),
        Err(error) => return failed(&format!("cannot create the event loop: {error}")),
    };
    control.attach(runtime.interrupt_handle(), event_loop.remote());
    let state = Rc::new(HostState {
        runtime: runtime.clone(),
        lp: event_loop,
        env: OnceCell::new(),
        internals: Cell::new(None),
        host_object: Cell::new(None),
        origin: Cell::new("uncaughtException"),
        loaders: LoaderState::new(&options),
        main_promise: Cell::new(None),
        microtask_runner_wired: Cell::new(false),
        promise_hooks_active: Cell::new(false),
    });
    runtime.set_module_host(Some(state.loaders.module_host()));
    install_loop_hooks(&state);
    let mut config = launch.config.clone();
    config.argv = vec![config.exec_path.clone()];
    if let Some(exec_argv) = &launch.exec_argv {
        config.exec_argv.clone_from(exec_argv);
    }
    let role = ThreadRole::Worker {
        thread_id: launch.thread_id,
    };
    let worker_context = WorkerContext {
        thread_id: launch.thread_id,
        name: launch.name.clone(),
        env_port: launch.env_port.clone(),
        env: launch.env.clone(),
        exec_argv: launch.exec_argv.clone(),
    };
    let first = context.with(|scope| -> Result<(), Stop> {
        scope.store_host_data(
            WORKER_CONTEXT_KEY,
            WorkerContext {
                thread_id: worker_context.thread_id,
                name: worker_context.name.clone(),
                env_port: worker_context.env_port.clone(),
                env: worker_context.env.clone(),
                exec_argv: worker_context.exec_argv.clone(),
            },
        );
        if let Err(thrown) = setup(scope, &state, config.clone(), role) {
            return Err(Stop::Fatal(scope.describe_thrown(&thrown).to_string()));
        }
        let started = start_worker_script(scope, &state, &worker_context);
        settle(scope, &state, started)?;
        let drained = drain(scope, &state);
        settle(scope, &state, drained)
    });
    match first {
        Ok(Ok(())) => {}
        Ok(Err(stop)) => return stopped(&state, &control, stop),
        Err(error) => return failed(&error.to_string()),
    }
    loop {
        if control.stop_requested() {
            return outcome(1);
        }
        match state.lp.run(&context, RunMode::Once) {
            Ok(RunOutcome::Exit) => return outcome(exit_request_code(&state)),
            Ok(RunOutcome::Alive) => continue,
            Ok(RunOutcome::Drained) => {}
            Err(error) => {
                if control.stop_requested() {
                    return outcome(1);
                }
                return failed(&error.to_string());
            }
        }
        let before = context.with(|scope| -> Result<(), Stop> {
            let hook = call_hook(scope, &state, "beforeExit").map(|_| ());
            settle(scope, &state, hook)?;
            let drained = drain(scope, &state);
            settle(scope, &state, drained)
        });
        match before {
            Ok(Ok(())) => {}
            Ok(Err(stop)) => return stopped(&state, &control, stop),
            Err(error) => return failed(&error.to_string()),
        }
        if !state.lp.is_alive() {
            break;
        }
    }
    let ended = context.with(|scope| -> Result<i32, Stop> {
        match call_hook(scope, &state, "exit") {
            Ok(code) => Ok(num_traits::AsPrimitive::<i32>::as_(code.unwrap_or(0.0))),
            Err(thrown) => {
                settle(scope, &state, Err(thrown))?;
                Ok(0)
            }
        }
    });
    match ended {
        Ok(Ok(code)) => outcome(code),
        Ok(Err(stop)) => stopped(&state, &control, stop),
        Err(error) => failed(&error.to_string()),
    }
}

/// The outcome of a worker that a stop ended. A worker that was asked to stop
/// reports no error text.
fn stopped(
    state: &HostState,
    control: &nurt_node_bindings::bindings::worker::WorkerControl,
    stop: Stop,
) -> WorkerOutcome {
    if control.stop_requested() {
        return outcome(1);
    }
    outcome(report_stop(stop, state))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
