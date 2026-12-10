// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::hyperv::backend
// Responsibility:   The interface of the provider of Hyper-V on Windows, over the CIM layer of `windows.cim`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The interface of the provider of Hyper-V on Windows, over the CIM layer
//! of `windows.cim`.
//!
//! Every call goes to the namespace `root\virtualization\v2` of the host of
//! the program. A method that starts a job returns after the job has ended;
//! the layer reads the state of the job and fails with `E_STAGE_FAILED` when
//! it ends without success.

use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::CimObject;
use nurt_contracts::stage::ExecCtx;

use super::model::NAMESPACE;
use super::plan::{Outcome, Wmi};
use crate::cim::invoke::Argument;
use crate::cim::{call_methods, read_associated, read_instances};

/// The provider of the host of the program.
pub(crate) struct WindowsWmi<'a> {
    ctx: &'a ExecCtx,
}

impl<'a> WindowsWmi<'a> {
    /// The provider, with the context of the stage that waits and cancels.
    pub(crate) const fn new(ctx: &'a ExecCtx) -> Self {
        Self { ctx }
    }
}

impl Wmi for WindowsWmi<'_> {
    /// Reads the objects of the class that match the condition.
    fn read(
        &mut self,
        class: &str,
        condition: Option<&str>,
        properties: &[&str],
    ) -> Result<Vec<CimObject>> {
        let properties: Vec<String> = properties.iter().map(|name| (*name).to_owned()).collect();
        read_instances(NAMESPACE, class, condition, &properties, None, self.ctx)
    }

    /// Reads the objects associated with the source.
    fn associated(
        &mut self,
        source: &str,
        association: &str,
        result_class: &str,
    ) -> Result<Vec<CimObject>> {
        read_associated(NAMESPACE, source, association, result_class, self.ctx)
    }

    /// Calls the method of the class instance.
    fn call(
        &mut self,
        class: &str,
        condition: &str,
        method: &str,
        arguments: Vec<(String, Argument)>,
    ) -> Result<Outcome> {
        let called = call_methods(
            NAMESPACE,
            class,
            Some(condition),
            method,
            arguments,
            self.ctx,
        )?;
        match called.as_slice() {
            [] => Err(Error::new(
                ErrorCode::NotFound,
                format!("no instance of `{class}` meets `{condition}`"),
            )
            .with_found(class)),
            [one] => Ok(Outcome {
                return_value: one.return_value.unwrap_or(0),
                outputs: one.outputs.clone(),
            }),
            several => Err(Error::new(
                ErrorCode::InvalidValue,
                format!(
                    "{} instances of `{class}` meet `{condition}`; the call needs one",
                    several.len()
                ),
            )),
        }
    }

    /// Waits for the duration.
    fn pause(&mut self, duration: Duration) -> Result<()> {
        self.ctx.sleep(duration)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
