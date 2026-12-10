// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::stage::test::support
// Responsibility:   Execution context and files for the tests of this crate.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Execution context and files for the tests of this crate.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nurt_contracts::env::{BootId, Clock, ClockStamp, Host, HostInfo, Os, PathStyle, WallTime};
use nurt_contracts::stage::{CancelReason, CancelToken, Event, EventSink, ExecCtx};

struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> WallTime {
        WallTime(0)
    }

    fn monotonic(&self) -> Duration {
        Duration::ZERO
    }

    fn stamp(&self) -> ClockStamp {
        ClockStamp {
            wall: WallTime(0),
            boot: BootId("test".to_owned()),
            since_boot_with_suspend: Duration::ZERO,
            since_boot_active: Duration::ZERO,
        }
    }

    fn sleep(&self, _duration: Duration, _cancel: &CancelToken) -> Result<(), CancelReason> {
        Ok(())
    }
}

struct EmptyHost(HostInfo);

impl Host for EmptyHost {
    fn info(&self) -> &HostInfo {
        &self.0
    }

    fn env_var(&self, _name: &str) -> Option<OsString> {
        None
    }

    fn env_vars(&self) -> Vec<(OsString, OsString)> {
        Vec::new()
    }
}

/// Events of a context, kept in the order they were emitted.
#[derive(Default)]
pub(crate) struct Recorder(Mutex<Vec<Event>>);

impl Recorder {
    /// Events emitted so far.
    pub(crate) fn events(&self) -> Vec<Event> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Messages of the progress events emitted so far.
    pub(crate) fn progress_messages(&self) -> Vec<String> {
        self.events()
            .into_iter()
            .filter_map(|event| match event {
                Event::Progress(progress) => progress.message,
                _ => None,
            })
            .collect()
    }
}

impl EventSink for Recorder {
    fn emit(&self, event: Event) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(event);
    }
}

/// Context whose state directory is `state`.
pub(crate) fn ctx(state: &Path) -> ExecCtx {
    ctx_with_events(state).0
}

/// Context whose state directory is `state`, with the recorder of its events.
pub(crate) fn ctx_with_events(state: &Path) -> (ExecCtx, Arc<Recorder>) {
    let recorder = Arc::new(Recorder::default());
    let info = HostInfo {
        os: Os::Linux,
        os_version: "test".to_owned(),
        architecture: "x86_64".to_owned(),
        hostname: "test".to_owned(),
        user: "test".to_owned(),
        home: PathBuf::from("/home/test"),
        temp: state.to_path_buf(),
        path_style: PathStyle::Posix,
        timezone: "UTC".to_owned(),
        locale: None,
        cpus: 1,
    };
    let ctx = ExecCtx::builder(Arc::new(FixedClock), Arc::new(EmptyHost(info)))
        .events(recorder.clone())
        .state_dir(state.to_path_buf())
        .build();
    (ctx, recorder)
}

/// Writes a file, creating its directories.
pub(crate) fn write(root: &Path, relative: &str, content: &str) -> PathBuf {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap_or_default();
    }
    std::fs::write(&path, content).unwrap_or_default();
    path
}

/// Content of a file of the recorded outputs.
pub(crate) fn corpus(relative: &str) -> String {
    let path = Path::new(
        std::env::var("CARGO_MANIFEST_DIR")
            .as_deref()
            .unwrap_or(env!("CARGO_MANIFEST_DIR")),
    )
    .join("tests/data/test")
    .join(relative);
    std::fs::read_to_string(path).unwrap_or_default()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
