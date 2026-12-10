// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::defender::backend
// Responsibility:   The WMI provider of Microsoft Defender on the host of the program.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The provider `root\Microsoft\Windows\Defender` of the host, read and
//! called through the CIM layer of `windows.cim`.

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::CimObject;
use nurt_contracts::stage::ExecCtx;

use super::plan::{NAMESPACE, Provider};
use crate::cim::invoke::Argument;
use crate::cim::{call_methods, read_instances};

/// The provider of the host of the program.
pub(crate) struct WindowsDefender<'a> {
    ctx: &'a ExecCtx,
}

impl<'a> WindowsDefender<'a> {
    /// The provider, with the context of the stage that waits and cancels.
    pub(crate) const fn new(ctx: &'a ExecCtx) -> Self {
        Self { ctx }
    }
}

impl Provider for WindowsDefender<'_> {
    /// Reads the properties of the class.
    fn read(&mut self, class: &str, properties: &[&str]) -> Result<Vec<CimObject>> {
        let properties: Vec<String> = properties.iter().map(|name| (*name).to_owned()).collect();
        read_instances(NAMESPACE, class, None, &properties, None, self.ctx)
    }

    /// Calls the static method of the class.
    fn call_static(
        &mut self,
        class: &str,
        method: &str,
        arguments: Vec<(String, Argument)>,
    ) -> Result<i64> {
        let called = call_methods(NAMESPACE, class, None, method, arguments, self.ctx)?;
        called
            .first()
            .map(|one| one.return_value.unwrap_or(0))
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::StageFailed,
                    format!("`{class}.{method}` returned no result"),
                )
            })
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
