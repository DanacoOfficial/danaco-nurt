// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::limits
// Responsibility:   The `limits` command: limits and file mode creation mask of the console process.
// Dependencies:     libc, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `limits` command: limits and file mode creation mask of the console
//! process.
//!
//! A program started by `run` inherits what this command reads, unless the
//! call or the session sets other values. On Unix systems the records are the
//! resource limits of the process (`getrlimit`), the equivalent of `ulimit
//! -a`, and the mask of the process (`umask`). On Windows the records are the
//! limits of the job object that holds the process, when it is in one, and the
//! mask has no equivalent: new files take the default access control list of
//! their directory, so the record of the mask is absent.

use std::sync::Arc;

use nurt_contracts::error::Result;
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, ExecCtx, InputKinds, ReadStage, RecordStream, StageDescriptor, StageImpl,
    StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, RecordKind, Value};

/// Name of the command.
const LIMITS: &str = "limits";

/// Stages of the command `limits`.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![Arc::new(Limits)]
}

/// One limit as the system reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    /// Name of the limit; the parameter of `run` that sets it.
    name: &'static str,
    /// Soft limit; `None` is no limit.
    soft: Option<u64>,
    /// Hard limit; `None` is no limit.
    hard: Option<u64>,
    /// Unit of the values.
    unit: &'static str,
}

/// The `limits` command.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Limits;

impl StageImpl for Limits {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: LIMITS.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the stage, which has none.
    fn check(&self, _args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        Ok(StaticInfo::default())
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Limits {
    /// Executes the stage and returns the limits of the process.
    fn execute<'a>(
        &'a self,
        _args: &'a BoundArgs,
        _input: StageInput<'a>,
        _ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let mut records: Vec<Record> = system_rows().iter().map(record).collect();
        if let Some(mask) = current_umask() {
            records.push(
                Record::new(RecordKind::Map)
                    .with("name", Value::Text("umask".to_owned()))
                    .with("soft", Value::Text(format!("{mask:03o}")))
                    .with("hard", Value::Null)
                    .with("unit", Value::Text("octal".to_owned())),
            );
        }
        Ok(StageOutput::records(RecordStream::from_records(records)))
    }
}

/// Record of one limit; a missing limit is `null`.
fn record(row: &Row) -> Record {
    let number = |value: Option<u64>| value.map_or(Value::Null, Value::from);
    Record::new(RecordKind::Map)
        .with("name", Value::Text(row.name.to_owned()))
        .with("soft", number(row.soft))
        .with("hard", number(row.hard))
        .with("unit", Value::Text(row.unit.to_owned()))
}

/// Limits the system reports, in the order of `ulimit -a`.
#[cfg(unix)]
fn system_rows() -> Vec<Row> {
    let wanted = [
        ("core_size", libc::RLIMIT_CORE, "bytes"),
        ("data_size", libc::RLIMIT_DATA, "bytes"),
        ("max_file_size", libc::RLIMIT_FSIZE, "bytes"),
        ("max_open_files", libc::RLIMIT_NOFILE, "files"),
        ("max_stack", libc::RLIMIT_STACK, "bytes"),
        ("max_cpu", libc::RLIMIT_CPU, "seconds"),
        ("max_processes", libc::RLIMIT_NPROC, "processes"),
        ("max_memory", libc::RLIMIT_AS, "bytes"),
    ];
    wanted
        .into_iter()
        .filter_map(|(name, resource, unit)| {
            let mut current = libc::rlimit {
                rlim_cur: 0,
                rlim_max: 0,
            };
            // SAFETY: `current` is a valid, writable `rlimit`.
            let status = unsafe { libc::getrlimit(resource, &raw mut current) };
            (status == 0).then(|| Row {
                name,
                soft: finite(current.rlim_cur),
                hard: finite(current.rlim_max),
                unit,
            })
        })
        .collect()
}

/// The value of a limit; `None` for `RLIM_INFINITY`.
#[cfg(unix)]
#[allow(
    clippy::useless_conversion,
    reason = "`rlim_t` is 32 bits wide on 32-bit systems"
)]
/// Returns the limit as a number or none when it is unlimited.
fn finite(value: libc::rlim_t) -> Option<u64> {
    (value != libc::RLIM_INFINITY).then(|| u64::from(value))
}

/// File mode creation mask of the process. The system has no call that only
/// reads it, so the mask is set and restored at once.
#[cfg(unix)]
#[allow(
    clippy::useless_conversion,
    reason = "`mode_t` is 16 bits wide on macOS and 32 bits wide on Linux"
)]
/// Returns the file creation mask of the process.
fn current_umask() -> Option<u32> {
    // SAFETY: `umask` takes a mode and returns the previous one; the second
    // call restores it.
    let mask = unsafe { libc::umask(0o077) };
    // SAFETY: as above.
    unsafe { libc::umask(mask) };
    Some(u32::from(mask))
}

/// Limits of the job object that holds the process.
#[cfg(windows)]
fn system_rows() -> Vec<Row> {
    use std::mem::size_of;
    use std::ptr;

    use windows_sys::Win32::System::JobObjects::{
        JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_JOB_MEMORY,
        JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOB_OBJECT_LIMIT_PROCESS_TIME,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        QueryInformationJobObject,
    };

    /// Units of a processor time limit in 100 nanoseconds per second.
    const TIME_UNITS_PER_SECOND: i64 = 10_000_000;

    let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    let size = u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>()).unwrap_or(0);
    // SAFETY: the null handle names the job of the calling process; `info` is
    // a writable structure of `size` bytes.
    let status = unsafe {
        QueryInformationJobObject(
            ptr::null_mut(),
            JobObjectExtendedLimitInformation,
            (&raw mut info).cast(),
            size,
            ptr::null_mut(),
        )
    };
    if status == 0 {
        return Vec::new();
    }
    let flags = info.BasicLimitInformation.LimitFlags;
    let mut rows = Vec::new();
    if flags & JOB_OBJECT_LIMIT_ACTIVE_PROCESS != 0 {
        let count = u64::from(info.BasicLimitInformation.ActiveProcessLimit);
        rows.push(Row {
            name: "max_processes",
            soft: Some(count),
            hard: Some(count),
            unit: "processes",
        });
    }
    if flags & JOB_OBJECT_LIMIT_JOB_MEMORY != 0 {
        let bytes = u64::try_from(info.JobMemoryLimit).ok();
        rows.push(Row {
            name: "max_memory",
            soft: bytes,
            hard: bytes,
            unit: "bytes",
        });
    }
    if flags & JOB_OBJECT_LIMIT_PROCESS_MEMORY != 0 {
        let bytes = u64::try_from(info.ProcessMemoryLimit).ok();
        rows.push(Row {
            name: "process_memory",
            soft: bytes,
            hard: bytes,
            unit: "bytes",
        });
    }
    if flags & JOB_OBJECT_LIMIT_PROCESS_TIME != 0 {
        let seconds = u64::try_from(
            info.BasicLimitInformation.PerProcessUserTimeLimit / TIME_UNITS_PER_SECOND,
        )
        .ok();
        rows.push(Row {
            name: "max_cpu",
            soft: seconds,
            hard: seconds,
            unit: "seconds",
        });
    }
    rows
}

/// Windows has no file mode creation mask.
#[cfg(windows)]
fn current_umask() -> Option<u32> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: a missing limit is null and a set limit is a number.
    #[test]
    fn a_missing_limit_is_null_and_a_set_limit_is_a_number() {
        let row = Row {
            name: "max_open_files",
            soft: Some(1024),
            hard: None,
            unit: "files",
        };
        let record = record(&row);
        assert_eq!(
            record.get("name"),
            Some(&Value::Text("max_open_files".into()))
        );
        assert_eq!(record.get("soft"), Some(&Value::from(1024_u64)));
        assert_eq!(record.get("hard"), Some(&Value::Null));
    }

    /// Covers the case: the limits of the running process are listed with the names of the parameters.
    #[cfg(unix)]
    #[test]
    fn the_limits_of_the_running_process_are_listed_with_the_names_of_the_parameters() {
        let names: Vec<&str> = system_rows().iter().map(|row| row.name).collect();
        for expected in ["max_open_files", "max_file_size", "max_stack", "core_size"] {
            assert!(names.contains(&expected), "{expected} in {names:?}");
        }
    }

    /// Covers the case: the mask is restored after it was read.
    #[cfg(unix)]
    #[test]
    fn the_mask_is_restored_after_it_was_read() {
        let first = current_umask().unwrap();
        let second = current_umask().unwrap();
        assert_eq!(first, second);
        assert!(first <= 0o777);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
