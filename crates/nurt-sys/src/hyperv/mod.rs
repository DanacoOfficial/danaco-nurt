// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::hyperv
// Responsibility:   The commands `vm.list`, `vm.power`, `vm.checkpoint`, `vm.create`, `vm.modify` and `vm.remove`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The commands `vm.list`, `vm.power`, `vm.checkpoint`, `vm.create`,
//! `vm.modify` and `vm.remove`: Hyper-V without the PowerShell module.
//!
//! The commands work on the provider `root\virtualization\v2` of WMI through
//! the CIM layer of `windows.cim`. Planning and execution are written against
//! the trait `Wmi`, so the conditions of the queries, the texts of the
//! embedded instances and the order of the calls are tested on every system
//! with a fake provider. On a system other than Windows every command ends
//! with `E_OS_ONLY`; the static check runs everywhere.
//!
//! | Command | Effect | Undo |
//! |---|---|---|
//! | `vm.list` | reads machines, switches, checkpoints, memory, processors, disks and adapters | none, read only |
//! | `vm.power` | start, stop, save, pause, resume, reset | the opposite change; a reset is irreversible |
//! | `vm.checkpoint` | create, apply, remove | a created checkpoint is removed; apply and remove are irreversible |
//! | `vm.create` | defines a machine or creates a virtual hard disk | `vm.remove` of the machine, `remove` of the file |
//! | `vm.modify` | name, startup memory, processors | the previous values |
//! | `vm.remove` | destroys the definition of a machine | irreversible |
//!
//! The recorded targets are `vm:<guid>`, `vm:<guid>/checkpoint:<id>` and
//! `vhd:<path>`; [`undo::derive`] writes the programs of the inverse from
//! them.

#[cfg(windows)]
mod backend;
mod cimxml;
mod model;
mod plan;
mod stage;
pub mod undo;

use std::sync::Arc;

use nurt_contracts::stage::StageImpl;

/// Every stage of the Hyper-V commands, in catalog order.
///
/// ```
/// let stages = nurt_sys::hyperv::stages();
/// assert_eq!(stages.len(), 6);
/// ```
/// The example shows the use of `stages`.
#[must_use]
pub fn stages() -> Vec<Arc<dyn StageImpl>> {
    stage::stages()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
