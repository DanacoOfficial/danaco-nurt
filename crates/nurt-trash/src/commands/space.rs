// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::commands::space
// Responsibility:   Stage of the `trash.space` command.
// Dependencies:     nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Stage of the `trash.space` command: free space, reclaimable log
//! space and the thresholds of each volume, as reported by the space service
//! through the log store.

use nurt_contracts::error::Result;
use nurt_contracts::log::VolumeSpace;
use nurt_contracts::record::Volume;
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, ExecCtx, ReadStage, RecordStream, StageDescriptor, StageImpl, StageInput,
    StageOutput, StaticInfo,
};
use nurt_contracts::value::{Path, Record, Size};

use super::Params;

const NAME: &str = "trash.space";

/// Arguments of `trash.space`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct SpaceArgs {
    /// Path on the volume; `None` selects every volume of the space service.
    volume: Option<String>,
}

/// Reads the arguments of `trash.space`.
pub(super) fn parse(args: &BoundArgs) -> Result<SpaceArgs> {
    Ok(SpaceArgs {
        volume: Params::new(args).path("volume")?,
    })
}

/// Converts the volume space into a volume record.
fn volume_record(space: &VolumeSpace) -> Volume {
    Volume {
        mount: Path::from(space.mount.to_language_string()),
        filesystem: space.filesystem.clone(),
        total: Size::from_bytes(space.total),
        free: Size::from_bytes(space.free),
        free_without_trash: Size::from_bytes(space.free_without_trash),
        reclaimable: Size::from_bytes(space.reclaimable),
        reserve: Size::from_bytes(space.reserve),
        soft: Size::from_bytes(space.soft),
        trash_bytes: Size::from_bytes(space.trash_bytes),
        bytes_expiring: Some(Size::from_bytes(space.bytes_expiring)),
        trash: space.inactive.is_none(),
        trash_reason: space.inactive.map(|reason| reason.as_str().to_owned()),
    }
}

/// The `trash.space` command.
pub(super) struct Space;

impl StageImpl for Space {
    /// Returns the descriptor of the space stage.
    fn descriptor(&self) -> StageDescriptor {
        super::source(NAME)
    }

    /// Checks the arguments statically and returns the static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        Ok(super::static_info(
            parse(args)?.volume.into_iter().collect(),
        ))
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Space {
    /// Executes the read operation of the stage and returns its output.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let parsed = parse(args)?;
        let volume = super::resolve_opt(ctx, parsed.volume.as_deref())?;
        let volumes = super::store(ctx)?.space(volume.as_ref())?;
        let records = volumes
            .iter()
            .map(|space| Record::from(volume_record(space)))
            .collect();
        Ok(StageOutput::records(RecordStream::from_records(records)))
    }
}

#[cfg(test)]
mod tests {
    use nurt_contracts::error::ErrorCode;
    use nurt_contracts::log::InactiveReason;
    use nurt_contracts::value::Value;

    use super::super::testing::{Env, call, read};
    use super::*;

    /// Covers the case: reports the volumes of the space service.
    #[test]
    fn reports_the_volumes_of_the_space_service() {
        let env = Env::with_space();
        let ctx = env.ctx(NAME);
        let listed = read(&Space, &call(NAME, &[]), &ctx).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(
            listed[0].get("mount"),
            Some(&Value::Path(nurt_testkit::paths::abs("/home")))
        );
        assert_eq!(listed[0].get("trash"), Some(&Value::Bool(true)));
        assert_eq!(listed[1].get("trash"), Some(&Value::Bool(false)));
        assert_eq!(
            listed[1].get("trash_reason"),
            Some(&Value::Text(InactiveReason::NoAnchor.as_str().to_owned()))
        );

        let home = call(
            NAME,
            &[(
                "volume",
                Value::Path(nurt_testkit::paths::abs("/home/user/docs")),
            )],
        );
        let listed = read(&Space, &home, &ctx).unwrap();
        assert_eq!(listed.len(), 1);
        let error = read(
            &Space,
            &call(
                NAME,
                &[("volume", Value::Path(nurt_testkit::paths::abs("/srv")))],
            ),
            &ctx,
        )
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::NotFound);
    }

    /// Covers the case: fails while the space service is not running.
    #[test]
    fn fails_while_the_space_service_is_not_running() {
        let env = Env::new();
        let ctx = env.ctx(NAME);
        let error = read(&Space, &call(NAME, &[]), &ctx).unwrap_err();
        assert_eq!(error.code, ErrorCode::ServiceNotRunning);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
