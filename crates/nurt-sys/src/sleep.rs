// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::sleep
// Responsibility:   Waiting for a duration.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Waiting for a duration.
//!
//! The `sleep` command blocks the program for the given time. The wait is
//! performed on the clock of the execution context and is interrupted by
//! cancellation and by the time limit of the program, so it never holds a
//! cancelled program for longer than the clock needs to observe the signal.
//!
//! The command has no effect on the world: it opens no log operation and
//! reports no changes. The time spent waiting is reported as a progress event.

use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, ReadStage,
    StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Duration as ValueDuration, Value};

/// Name of the command in the catalog.
pub const COMMAND: &str = "sleep";

/// Name of the only parameter of the command.
const PARAM_DURATION: &str = "duration";

/// Key of the static information that holds the requested wait.
///
/// The executor raises the time limit of a program that does not state one to
/// the longest wait of its stages, so a long `sleep` is not cut short by the
/// default limit.
pub const DETAIL_WAIT: &str = "wait";

/// Phase name reported in the progress event of a finished wait.
const PROGRESS_PHASE: &str = "sleep";

/// Implementation of the `sleep` command.
///
/// The catalog declares the command in the category `run` with the effect
/// `read`; the implementation therefore provides both the read and the effect
/// interface, and the one the binder selects performs the same wait. The
/// planning step of the effect interface does not wait, so a preview returns
/// at once.
///
/// ```
/// use nurt_contracts::stage::StageImpl;
/// use nurt_sys::sleep::Sleep;
///
/// assert_eq!(Sleep.descriptor().command, "sleep");
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct Sleep;

impl Sleep {
    /// Creates the command implementation.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

/// Waits for `duration` on the clock of `ctx`.
///
/// Returns the time that elapsed on the clock. A zero duration returns at
/// once without touching the clock.
///
/// # Errors
///
/// * `E_INVALID_VALUE` when `duration` is negative or its end is beyond the
///   range of the clock.
/// * `E_CANCELLED` when the execution is cancelled before or during the wait.
/// * `E_TIMEOUT` when the time limit of the program ends the wait; the error
///   carries the requested time as `expected` and the elapsed time as
///   `actual`, both in milliseconds.
///
/// # Examples
///
/// ```
/// use nurt_contracts::stage::ExecCtx;
/// use nurt_contracts::value::Duration;
///
/// fn pause(ctx: &ExecCtx) -> nurt_contracts::error::Result<()> {
///     nurt_sys::sleep::wait(ctx, Duration::from_millis(500)).map(|_| ())
/// }
/// ```
/// The example shows the use of `wait`.
pub fn wait(ctx: &ExecCtx, duration: ValueDuration) -> Result<Duration> {
    let requested = to_std(duration, ctx)?;
    let started = ctx.clock().monotonic();
    if requested.is_zero() {
        ctx.checkpoint()?;
        return Ok(Duration::ZERO);
    }
    let outcome = ctx.sleep(requested);
    let elapsed = ctx.clock().monotonic().saturating_sub(started);
    match outcome {
        Ok(()) => Ok(elapsed),
        Err(error) if error.code() == ErrorCode::Timeout => Err(error
            .with_expected(millis_json(requested))
            .with_actual(millis_json(elapsed))),
        Err(error) => Err(error),
    }
}

/// Converts the duration to a standard duration.
fn to_std(duration: ValueDuration, ctx: &ExecCtx) -> Result<Duration> {
    let Some(requested) = duration.to_std() else {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            "duration must not be negative; give a value such as 500ms or 2s",
        )
        .with_found(format!("{}ms", duration.as_millis())));
    };
    if ctx.clock().monotonic().checked_add(requested).is_none() {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            "duration exceeds the range of the clock; give a shorter wait",
        )
        .with_found(format!("{}ms", duration.as_millis())));
    }
    Ok(requested)
}

/// Returns the milliseconds of the duration as a JSON value.
fn millis_json(duration: Duration) -> serde_json::Value {
    serde_json::Value::from(u64::try_from(duration.as_millis()).unwrap_or(u64::MAX))
}

/// Returns the requested duration of the arguments.
fn requested(args: &BoundArgs) -> Result<ValueDuration> {
    match args.value(PARAM_DURATION) {
        Some(Value::Duration(duration)) => Ok(*duration),
        _ => Err(Error::new(
            ErrorCode::InvalidValue,
            "duration must be a time value such as 500ms or 2s",
        )),
    }
}

/// Reports the elapsed time of the sleep.
fn report_elapsed(ctx: &ExecCtx, requested: ValueDuration, elapsed: Duration) {
    let done = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
    let total = u64::try_from(requested.as_millis()).ok();
    ctx.progress(PROGRESS_PHASE, done, total);
}

impl StageImpl for Sleep {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the command and returns its static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        let duration = requested(args)?;
        if duration.is_negative() {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                "duration must not be negative; give a value such as 500ms or 2s",
            )
            .with_found(format!("{}ms", duration.as_millis())));
        }
        let mut info = StaticInfo {
            waits: true,
            ..StaticInfo::default()
        };
        info.details
            .insert(DETAIL_WAIT.to_owned(), Value::Duration(duration));
        Ok(info)
    }

    /// Returns the command as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }

    /// Returns the command as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl ReadStage for Sleep {
    /// Runs the command as a read stage.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let duration = requested(args)?;
        let elapsed = wait(ctx, duration)?;
        report_elapsed(ctx, duration, elapsed);
        Ok(StageOutput::none())
    }
}

impl EffectStage for Sleep {
    /// Plans the effect of the command.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        _ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        requested(args)?;
        Ok(EffectPlan::new())
    }

    /// Applies the planned effect of the command.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        _plan: EffectPlan,
        _tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let duration = requested(args)?;
        let elapsed = wait(ctx, duration)?;
        report_elapsed(ctx, duration, elapsed);
        Ok(EffectOutcome::new(StageOutput::none()))
    }
}

#[cfg(test)]
#[path = "tests/sleep.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
