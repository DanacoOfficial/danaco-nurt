// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::lexical
// Responsibility:   Lexical correction rules.
// Dependencies:     front, rules
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Lexical correction rules.
//!
//! The rules `L01` to `L25` correct the notation of a program: names, quotes,
//! brackets, pipes, separators, white space and the notation of paths. Each
//! rule has one certainty class (see [`RULES`]). Rules that need the type of
//! an argument place (`L01`, `L02`, `L05`, `L06`, `L19`, `L22`, `L23`, `L24`
//! and the joining of units for `L17`) are functions called by the binder;
//! the other rules run in [`mod@front`], from the program text to a surface tree.
//!
//! Rules apply to names and syntax only. The bytes of literals, numbers, the
//! stages that select targets, the kind of a changing stage, the parameters of
//! the effect mode and the base directory are never changed.

pub mod front;
mod literal;
mod locate;
pub mod names;
pub mod paths;
pub mod repairs;
mod rules;
pub(crate) mod scan;
pub mod spacing;
pub mod tokens;
pub mod tree;

pub use front::{Front, front, front_for_binding};
pub use rules::{RULES, Rule, RuleInfo, number_corrections};

/// Shape of a token that may follow the arguments of a stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ArgumentShape {
    /// Bare word, such as a command name or a value name.
    Word,
    /// Text in quotes.
    Text,
    /// Regular expression.
    Regex,
    /// Number, size or duration.
    Number,
    /// Integer without a unit, which a place of type size or duration does
    /// not take (`sleep 5`).
    Integer,
}

/// View of the command catalog needed by the lexical rules.
///
/// The binder implements it on the loaded catalog; tests implement it on a
/// fixed list of commands.
pub trait CatalogView {
    /// Whether `name` is the name of a command, such as `find` or
    /// `git.status`.
    fn is_command(&self, name: &str) -> bool;

    /// Names of every command, in a stable order.
    fn command_names(&self) -> &[&str];

    /// Whether the command changes something or runs a program.
    fn is_mutating(&self, name: &str) -> bool;

    /// Whether the command accepts a positional argument of the given shape at
    /// the given position, counted from 0.
    fn can_take_argument(&self, command: &str, position: usize, shape: ArgumentShape) -> bool;

    /// Whether `name` names a program of the system, found in the search path
    /// of the environment (on Windows with the extensions of `PATHEXT`).
    ///
    /// A line that starts with the name of such a program, and not with the
    /// name of a command, runs the program as `run ["name", ...]`. The default
    /// is no program, so a view without access to the system never turns a
    /// line into a program run.
    fn is_program(&self, _name: &str) -> bool {
        false
    }
}

/// Whether `name` is the name of a command or a name close to one (`remvoe`).
///
/// A word after a pipe of another shell that is close to a command name is
/// read as a command, so the pipe is corrected and the binder decides about
/// the name with its own distance rules and the policy of changing commands.
pub(crate) fn names_command(catalog: &dyn CatalogView, name: &str) -> bool {
    let folded = crate::distance::fold(name);
    if catalog.is_command(&folded) {
        return true;
    }
    let limit = if folded.chars().count() > 4 { 2 } else { 1 };
    catalog
        .command_names()
        .iter()
        .any(|command| crate::distance::osa(&folded, command) <= limit)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
