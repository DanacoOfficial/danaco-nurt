// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::control
// Responsibility:   Process groups, job objects, limits, signals and suspension.
// Dependencies:     nurt_contracts, process
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Process groups, job objects, limits, signals and suspension.
//!
//! Limits of a tree and how they are enforced:
//!
//! | Limit | Linux | macOS | Windows |
//! |---|---|---|---|
//! | `timeout`, `idle_timeout` | supervisor | supervisor | supervisor |
//! | `max_cpu` | measured tree, `RLIMIT_CPU` on the main process | measured tree, `RLIMIT_CPU` on the main process | `JOB_OBJECT_LIMIT_JOB_TIME`, measured job |
//! | `max_memory` | cgroup v2 `memory.max` when delegated, otherwise measured resident memory with an `RLIMIT_AS` bound | measured resident memory | `JOB_OBJECT_LIMIT_JOB_MEMORY` |
//!
//! A limit reached ends the whole tree: termination is requested, and after
//! the grace time every process of the tree is killed. The memory limit
//! kills at once.

use std::sync::Arc;

use nurt_contracts::error::Result;
use nurt_contracts::stage::CancelToken;

use crate::iface::{
    OutputSink, ProcessControl, RunningProcess, SpawnRequest, StdinSource, TerminalUse,
};
use crate::os::{Tree, spawn_error};
use crate::terminal;

mod process;
mod supervisor;
mod watchdog;

pub use process::{ProcessRef, StopEnd, resume_process, stop_process, suspend_process};

#[cfg(test)]
mod tests;

/// Process control of the operating system the console runs on.
struct SystemControl;

impl ProcessControl for SystemControl {
    /// Starts the process described by the request and sends its output to the sink.
    fn spawn(
        &self,
        request: SpawnRequest,
        sink: Arc<dyn OutputSink>,
        cancel: CancelToken,
    ) -> Result<Box<dyn RunningProcess>> {
        Ok(Box::new(start(request, sink, cancel)?))
    }
}

/// Starts the program of `request` and supervises its tree.
fn start(
    request: SpawnRequest,
    sink: Arc<dyn OutputSink>,
    cancel: CancelToken,
) -> Result<supervisor::Supervised> {
    let title = request.title();
    let stdin = match &request.stdin {
        StdinSource::Bytes(bytes) => Some(supervisor::Input::Bytes(bytes.clone())),
        StdinSource::Feed(feed) => feed.take().map(supervisor::Input::Feed),
        StdinSource::File(path) if request.terminal != TerminalUse::None => Some(
            supervisor::Input::Bytes(std::fs::read(path).map_err(|error| {
                spawn_error(
                    &request.program,
                    &std::io::Error::new(
                        error.kind(),
                        format!("cannot read the input file {}: {error}", path.display()),
                    ),
                )
            })?),
        ),
        StdinSource::Null | StdinSource::File(_) => None,
    };
    let answers = terminal::compile_answers(&request.answers)?;
    let (tree, streams) = Tree::spawn(&request)?;
    let setup = supervisor::TerminalSetup {
        title,
        capture: request.terminal == TerminalUse::Capture,
        answers,
    };
    supervisor::Supervised::start(tree, streams, &request.limits, sink, cancel, stdin, setup)
}

/// Process control of this system.
pub(crate) fn system() -> Arc<dyn ProcessControl> {
    Arc::new(SystemControl)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
