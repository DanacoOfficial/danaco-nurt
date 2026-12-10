// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::iis
// Responsibility:   The commands `iis.list`, `iis.site`, `iis.pool`, `iis.binding`, `iis.app` and `iis.state`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The commands `iis.list`, `iis.site`, `iis.pool`, `iis.binding`, `iis.app`
//! and `iis.state`: Internet Information Services without the PowerShell
//! module `WebAdministration`.
//!
//! The configuration of IIS is the file `applicationHost.config`. The
//! commands that change sites, application pools, bindings, applications and
//! virtual directories edit that file at the place of the change, keep the
//! rest of the text as it is and write it through the log, so that
//! `undo` restores the file; IIS reads it again when it changes. Starting,
//! stopping and recycling run `appcmd.exe`, because the state of a site or of
//! a pool lives in the service and not in the file.
//!
//! | Command | Effect | Undo |
//! |---|---|---|
//! | `iis.list` | reads sites, pools, bindings, applications and virtual directories, with the state when asked | none, read only |
//! | `iis.site`, `iis.pool`, `iis.binding`, `iis.app` | edit the configuration | the log restores the file |
//! | `iis.state` | `start`, `stop`, `recycle` | the opposite; a recycle is irreversible |
//!
//! Every command takes `config` to name another file than
//! `C:/Windows/System32/inetsrv/config/applicationHost.config`; without it the
//! commands need Windows. `iis.state` needs Windows always.

mod config;
mod request;
mod stage;
pub mod undo;
mod xml;

use std::sync::Arc;

use nurt_contracts::stage::StageImpl;

/// Every stage of the IIS commands, in catalog order.
///
/// ```
/// let stages = nurt_sys::iis::stages();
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
