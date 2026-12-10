// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::utility
// Responsibility:   Registration of the utility cmdlets.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The utility cmdlets: objects of the pipeline, conversions, dates, text,
//! files by content, the web and small services of the session.

use nurt_ps_runtime::{CommandRegistry, Platform};

pub(crate) mod compare;
pub(crate) mod content;
pub(crate) mod csv;
pub(crate) mod date;
pub(crate) mod group;
pub(crate) mod json;
pub(crate) mod misc;
pub(crate) mod secure;
pub(crate) mod select;
pub(crate) mod selectstring;
pub(crate) mod sort;
pub(crate) mod strings;
pub(crate) mod web;
pub(crate) mod xmlcmd;

pub use secure::{secure_string, secure_text};

/// Registers the utility cmdlets.
pub fn register(registry: &mut CommandRegistry, platform: Platform) {
    select::register(registry, platform);
    sort::register(registry, platform);
    group::register(registry, platform);
    compare::register(registry, platform);
    json::register(registry, platform);
    csv::register(registry, platform);
    xmlcmd::register(registry, platform);
    strings::register(registry, platform);
    selectstring::register(registry, platform);
    date::register(registry, platform);
    misc::register(registry, platform);
    secure::register(registry, platform);
    web::register(registry, platform);
    content::register(registry, platform);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
