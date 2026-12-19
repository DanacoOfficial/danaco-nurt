// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sandbox::stub
// Responsibility:   Readings of a host other than Linux, which offers no layers.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Readings of a host other than Linux: only the system is known, and the
//! probe names the reason `os`.

use crate::probe::Facts;

/// Reads the facts of the host; on a system other than Linux only its name.
pub(crate) fn gather(_env: &dyn Fn(&str) -> Option<String>) -> Facts {
    Facts {
        os: std::env::consts::OS.to_owned(),
        ..Facts::default()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
