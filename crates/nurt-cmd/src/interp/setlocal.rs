// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::interp::setlocal
// Responsibility:   Stack of setlocal snapshots of the environment, directories and switches.
// Dependencies:     env, limits
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The stack of `setlocal` snapshots.
//!
//! `setlocal` pushes a [`Snapshot`] of the environment variables (which hold
//! the current directory of every drive in the hidden variables `=C:`), of
//! the current directory of the process and of the switches for command
//! extensions and delayed expansion. `endlocal` pops it and restores the
//! state. The stack is shared by all frames; each frame remembers the depth
//! at which it began (`Frame::setlocal_base`), counts only the snapshots
//! above it against the limit of [`MAX_SETLOCAL_DEPTH`], and removes them at
//! its end, which is the implicit `endlocal` of `cmd.exe`.

use std::path::PathBuf;

use crate::env::Environment;
use crate::interp::Interpreter;
use crate::limits::MAX_SETLOCAL_DEPTH;

/// The state that `setlocal` saves.
pub(crate) struct Snapshot {
    environment: Environment,
    directory: Option<PathBuf>,
    extensions: bool,
    delayed_expansion: bool,
}

impl Interpreter {
    /// Number of snapshots made by the current frame.
    pub(crate) fn setlocal_depth(&self) -> usize {
        let base = self.frames.last().map_or(0, |frame| frame.setlocal_base);
        self.setlocals.len().saturating_sub(base)
    }

    /// Saves the state. Returns `false`, and saves nothing, when the current
    /// frame already holds [`MAX_SETLOCAL_DEPTH`] snapshots.
    pub(crate) fn push_setlocal(&mut self) -> bool {
        if self.setlocal_depth() >= MAX_SETLOCAL_DEPTH {
            return false;
        }
        self.setlocals.push(Snapshot {
            environment: self.env.clone(),
            directory: std::env::current_dir().ok(),
            extensions: self.extensions,
            delayed_expansion: self.delayed_expansion,
        });
        true
    }

    /// Restores the newest snapshot of the current frame. Returns `false`
    /// when the frame has none, in which case `endlocal` does nothing.
    pub(crate) fn pop_setlocal(&mut self) -> bool {
        if self.setlocal_depth() == 0 {
            return false;
        }
        self.restore_newest_snapshot()
    }

    /// Restores snapshots, newest first, until `base` remain.
    pub(crate) fn unwind_setlocals(&mut self, base: usize) {
        while self.setlocals.len() > base {
            if !self.restore_newest_snapshot() {
                break;
            }
        }
    }

    /// Pops the newest snapshot and makes it the current state.
    fn restore_newest_snapshot(&mut self) -> bool {
        let Some(snapshot) = self.setlocals.pop() else {
            return false;
        };
        self.env = snapshot.environment;
        self.extensions = snapshot.extensions;
        self.delayed_expansion = snapshot.delayed_expansion;
        if let Some(directory) = snapshot.directory {
            let current = std::env::current_dir().ok();
            if current.as_ref() != Some(&directory) {
                let _ = std::env::set_current_dir(directory);
            }
        }
        true
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
