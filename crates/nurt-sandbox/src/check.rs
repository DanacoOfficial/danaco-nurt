// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sandbox::check
// Responsibility:   The command `sandbox.check`: what the host offers to the layers, in one record.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The command `sandbox.check`: what the host offers to the layers, in one
//! record.
//!
//! The record names the system and the kernel, whether the layers are turned
//! on, the mode a layer would use and the state of every check, and lists the
//! reasons that stop a layer with the way to remove each. The command only
//! reads files of `/proc` and the search path, so it runs without approval.

use nurt_contracts::error::Result;
use nurt_contracts::stage::{
    BoundArgs, ExecCtx, InputKinds, ReadStage, RecordStream, StageDescriptor, StageImpl,
    StageInput, StageOutput,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use crate::probe::{self, Probe};

/// Name of the command.
pub const CHECK: &str = "sandbox.check";

/// `sandbox.check`: the probe of the host.
#[derive(Debug, Clone, Copy, Default)]
pub struct Check;

impl StageImpl for Check {
    /// Describes the command as a source of records that takes no input.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: CHECK.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Returns the command as a stage that only reads.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Check {
    /// Probes the host with the configuration of the call and returns the
    /// record of the probe.
    fn execute<'a>(
        &'a self,
        _args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let env = |name: &str| {
            ctx.host()
                .env_var(name)
                .map(|value| value.to_string_lossy().into_owned())
        };
        let facts = crate::gather(&env);
        let found = probe::evaluate(&facts, &ctx.config().sandbox);
        Ok(StageOutput::records(RecordStream::once(record(&found))))
    }
}

/// The record of a probe.
#[must_use]
pub fn record(found: &Probe) -> Record {
    let text = |value: &str| Value::Text(value.to_owned());
    let list = |values: Vec<Value>| Value::List(values);
    let mut record = Record::new(RecordKind::Map);
    record.set("os", text(&found.os));
    if !found.kernel.is_empty() {
        record.set("kernel", text(&found.kernel));
    }
    record.set("enabled", Value::Bool(found.enabled));
    record.set("available", Value::Bool(found.available()));
    record.set(
        "mode",
        found.mode.map_or(Value::Null, |mode| text(mode.as_str())),
    );
    for (name, state) in [
        ("userns", found.userns),
        ("overlay", found.overlay),
        ("overlay_in_userns", found.overlay_in_userns),
        ("tmpfs_user_xattr", found.tmpfs_user_xattr),
        ("seccomp_notify", found.seccomp_notify),
        ("fuse_overlayfs", found.fuse_overlayfs),
    ] {
        record.set(name, text(state.as_str()));
    }
    if let Some(path) = &found.fusermount {
        record.set("fusermount", text(path));
    }
    record.set(
        "reasons",
        list(
            found
                .reasons
                .iter()
                .map(|reason| text(reason.code))
                .collect(),
        ),
    );
    record.set(
        "messages",
        list(
            found
                .reasons
                .iter()
                .map(|reason| text(&reason.message))
                .collect(),
        ),
    );
    record.set(
        "fix",
        list(
            found
                .reasons
                .iter()
                .map(|reason| text(&reason.fix))
                .collect(),
        ),
    );
    record
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe::{Facts, evaluate};
    use nurt_contracts::config::SandboxConfig;

    /// Covers the case: the record of a host without layers lists the reasons and their fixes.
    #[test]
    fn the_record_lists_the_reasons_and_their_fixes() {
        let facts = Facts {
            os: "linux".to_owned(),
            kernel: "7.0.0-38-generic".to_owned(),
            apparmor_restrict: Some(1),
            overlay: true,
            ..Facts::default()
        };
        let found = evaluate(&facts, &SandboxConfig::default());
        let record = record(&found);
        assert_eq!(record.get("available"), Some(&Value::Bool(false)));
        assert_eq!(record.get("mode"), Some(&Value::Null));
        assert_eq!(
            record.get("userns"),
            Some(&Value::Text("restricted".to_owned()))
        );
        let Some(Value::List(reasons)) = record.get("reasons") else {
            panic!("reasons is a list");
        };
        let codes: Vec<&Value> = reasons.iter().collect();
        assert_eq!(
            codes,
            [
                &Value::Text("disabled".to_owned()),
                &Value::Text("apparmor_userns_restricted".to_owned())
            ]
        );
        let Some(Value::List(fix)) = record.get("fix") else {
            panic!("fix is a list");
        };
        assert_eq!(fix.len(), 2);
        assert!(record.get("fusermount").is_none());
    }

    /// Covers the case: another system has no kernel field and a mode of null.
    #[test]
    fn another_system_has_no_kernel_field() {
        let facts = Facts {
            os: "macos".to_owned(),
            ..Facts::default()
        };
        let record = record(&evaluate(&facts, &SandboxConfig::default()));
        assert!(record.get("kernel").is_none());
        assert_eq!(
            record.get("overlay"),
            Some(&Value::Text("not_applicable".to_owned()))
        );
    }

    /// Covers the case: the stage is a source without input named sandbox.check.
    #[test]
    fn the_stage_is_a_source_without_input() {
        let descriptor = Check.descriptor();
        assert_eq!(descriptor.command, CHECK);
        assert!(descriptor.source);
        assert!(Check.as_read().is_some());
        assert!(Check.as_effect().is_none());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
