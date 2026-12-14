// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::defender
// Responsibility:   The Microsoft Defender commands through WMI, without the PowerShell module.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The commands `defender.status`, `defender.scan`, `defender.update` and
//! `defender.exclusion`: Microsoft Defender without the PowerShell module
//! `Defender`.
//!
//! The commands work on the provider `root\Microsoft\Windows\Defender` of WMI
//! through the CIM layer of `windows.cim`. Planning and execution are written
//! against the trait `Provider`, so the calls are tested on every system with
//! a fake provider. On a system other than Windows every command ends with
//! `E_OS_ONLY`; the static check runs everywhere.
//!
//! | Command | Effect | Undo |
//! |---|---|---|
//! | `defender.status` | reads the state, the settings, the threats or the detections | none, read only |
//! | `defender.scan` | starts a quick, full or custom scan | irreversible |
//! | `defender.update` | updates the signatures | irreversible |
//! | `defender.exclusion` | adds or removes a path, an extension or a process | the opposite action |

#[cfg(windows)]
mod backend;
mod plan;
mod stage;
pub mod undo;

use std::sync::Arc;

use nurt_contracts::stage::StageImpl;

/// Every stage of the Defender commands, in catalog order.
///
/// ```
/// let stages = nurt_sys::defender::stages();
/// assert_eq!(stages.len(), 4);
/// ```
/// The example shows the use of `stages`.
#[must_use]
pub fn stages() -> Vec<Arc<dyn StageImpl>> {
    stage::stages()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
