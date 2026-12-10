// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::recipe
// Responsibility:   Saved programs, called recipes: the command `recipe` and its files.
// Dependencies:     expand, stage, store
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Saved programs, called recipes.
//!
//! A recipe is a program of the language kept under a name, so that a caller
//! does not compose the same pipeline again for every task. The command
//! `recipe` saves, lists, shows and removes recipes ([`stage`]), the files are
//! described in [`store`], and the engine runs a recipe by replacing the call
//! with the program of the recipe ([`expand`]).

pub(crate) mod expand;
pub(crate) mod stage;
pub(crate) mod store;

use nurt_contracts::error::Result;
use nurt_contracts::stage::StageRegistrar;

/// Adds the stage of the command `recipe` to `registrar`.
///
/// # Errors
///
/// Fails with the first error of the registrar, such as `E_UNKNOWN_COMMAND`
/// when `recipe` is not in the catalog of the registry.
pub(crate) fn register(registrar: &mut dyn StageRegistrar) -> Result<()> {
    stage::stages()
        .into_iter()
        .try_for_each(|stage| registrar.register(stage))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
