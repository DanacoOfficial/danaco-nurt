// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::expand
// Responsibility:   Phase 1 of cmd.exe: percent expansion of a line.
// Dependencies:     env, limits, modifiers, paths, percent, substring
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Phase 1 of `cmd.exe`: percent expansion of a line.
//!
//! [`expand_percent`] replaces `%%`, `%0` to `%9`, `%*`, `%~modifiers`,
//! `%name%`, `%name:a=b%`, `%name:*a=b%` and `%name:~n,m%` by their values.
//! The caller describes the situation in an [`ExpansionContext`]: the mode
//! (a line of a batch file or a line typed at the prompt), the arguments of
//! the current batch frame, the environment and whether command extensions
//! are enabled.
//!
//! The expanded text is not scanned again: a `%` that comes from a value
//! stays a `%`.
//!
//! Phase 3, [`expand_delayed`], replaces `!name!` references when the command
//! runs and does not need an [`ExpansionContext`].

pub mod modifiers;
pub mod paths;

mod delayed;
mod percent;
mod substring;

use std::fmt;

use crate::env::{DynamicVariables, Environment};
use crate::limits::LINE_TOO_LONG;

pub use delayed::expand_delayed;
pub use percent::expand_percent;
pub use substring::{substitute, substring};

use modifiers::PathQuery;

/// Where the line being expanded comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpansionMode {
    /// A line of a batch file. `%%` becomes `%`, `%0` to `%9` and `%*` are
    /// replaced, an undefined variable becomes an empty text and a `%` that
    /// has no partner is removed.
    Batch,
    /// A line typed at the prompt. `%%`, `%1` and `%*` stay as they are and
    /// a reference to an undefined variable stays unchanged.
    Interactive,
}

/// Everything that percent expansion reads.
#[derive(Clone, Copy)]
pub struct ExpansionContext<'a> {
    /// Batch file line or line typed at the prompt.
    pub mode: ExpansionMode,
    /// Arguments of the current batch frame: element 0 is `%0` (the name of
    /// the batch file or label), element `n` is `%n`. Missing elements
    /// expand to an empty text.
    pub arguments: &'a [String],
    /// Text of `%*`: the arguments of the frame from `%1` on, as written.
    /// It does not change when `shift` is used.
    pub all_arguments: &'a str,
    /// Variables read by `%name%`.
    pub environment: &'a Environment,
    /// Dynamic variables such as `%CD%` and `%ERRORLEVEL%`.
    pub dynamic: &'a dyn DynamicVariables,
    /// Answers about files for the modifiers `%~f1` and the others.
    pub paths: &'a dyn PathQuery,
    /// Whether command extensions are enabled. Without them `%~` modifiers
    /// and the forms `%name:a=b%` and `%name:~n,m%` are not recognized.
    pub extensions: bool,
}

impl<'a> ExpansionContext<'a> {
    /// Context for a line of a batch file with command extensions enabled and
    /// without arguments.
    #[must_use]
    pub fn batch(
        environment: &'a Environment,
        dynamic: &'a dyn DynamicVariables,
        paths: &'a dyn PathQuery,
    ) -> Self {
        Self {
            mode: ExpansionMode::Batch,
            arguments: &[],
            all_arguments: "",
            environment,
            dynamic,
            paths,
            extensions: true,
        }
    }

    /// Context for a line typed at the prompt with command extensions
    /// enabled.
    #[must_use]
    pub fn interactive(
        environment: &'a Environment,
        dynamic: &'a dyn DynamicVariables,
        paths: &'a dyn PathQuery,
    ) -> Self {
        Self {
            mode: ExpansionMode::Interactive,
            ..Self::batch(environment, dynamic, paths)
        }
    }

    /// The same context with the arguments of a batch frame.
    #[must_use]
    pub fn with_arguments(self, arguments: &'a [String], all_arguments: &'a str) -> Self {
        Self {
            arguments,
            all_arguments,
            ..self
        }
    }

    /// The same context with command extensions enabled or disabled.
    #[must_use]
    pub fn with_extensions(self, extensions: bool) -> Self {
        Self { extensions, ..self }
    }
}

/// Failure of expansion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpansionError {
    /// The expanded line is longer than
    /// [`MAX_LINE_LENGTH`](crate::limits::MAX_LINE_LENGTH). `cmd.exe`
    /// writes [`LINE_TOO_LONG`] and sets ERRORLEVEL to 1.
    LineTooLong,
}

impl fmt::Display for ExpansionError {
    /// Writes the description of the error.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LineTooLong => formatter.write_str(LINE_TOO_LONG),
        }
    }
}

impl std::error::Error for ExpansionError {}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
