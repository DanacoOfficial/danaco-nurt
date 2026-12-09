// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::cim
// Responsibility:   The `windows.cim` command: instances of CIM classes read through WMI.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `windows.cim` command: instances of CIM classes read through WMI.
//!
//! The command builds a WQL data query from its parameters, runs it against
//! the local WMI service through COM and returns one `cim_object` record per
//! instance: the class, the object path and the requested properties
//! converted to language values. On other operating systems the command
//! fails with `E_OS_ONLY`.
//!
//! When `properties` leaves out the key properties of the class, WMI does
//! not report the object path and the `path` field is empty.

#[cfg(any(windows, test))]
mod convert;
#[cfg(any(windows, test))]
mod datetime;
pub(crate) mod invoke;
pub(crate) mod wql;

#[cfg(windows)]
mod com;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::journal::MutationTx;
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, ReadStage,
    StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::Value;

use self::wql::CimQuery;

/// Name of the command in the catalog.
pub const COMMAND: &str = "windows.cim";

const PARAM_CLASS: &str = "class";
const PARAM_WHERE: &str = "where";
const PARAM_NAMESPACE: &str = "namespace";
const PARAM_PROPERTIES: &str = "properties";

/// Namespace used when the parameter is absent, as in the catalog.
const DEFAULT_NAMESPACE: &str = "root/cimv2";

/// Implementation of the `windows.cim` command.
///
/// The static check validates the class, the property names, the namespace
/// and the condition on every system, so a malformed query is reported
/// before execution; the query itself runs only on Windows.
///
/// ```
/// use nurt_contracts::stage::StageImpl;
/// use nurt_sys::cim::WindowsCim;
///
/// assert_eq!(WindowsCim.descriptor().command, "windows.cim");
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct WindowsCim;

impl WindowsCim {
    /// Creates the command implementation.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

fn query_from_args(args: &BoundArgs) -> Result<CimQuery> {
    args.require(PARAM_CLASS)?;
    let class = args.text(PARAM_CLASS)?.unwrap_or_default();
    let condition = args.text(PARAM_WHERE)?;
    let namespace = args.text(PARAM_NAMESPACE)?.unwrap_or(DEFAULT_NAMESPACE);
    let properties = match args.value(PARAM_PROPERTIES) {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::List(items)) => items
            .iter()
            .map(|item| match item {
                Value::Text(name) => Ok(name.clone()),
                other => Err(Error::new(
                    ErrorCode::Type,
                    format!(
                        "`windows.cim` expects text items in `properties`, not {}",
                        other.type_name()
                    ),
                )),
            })
            .collect::<Result<Vec<_>>>()?,
        Some(other) => {
            return Err(Error::new(
                ErrorCode::Type,
                format!(
                    "`windows.cim` expects list<text> for `properties`, not {}",
                    other.type_name()
                ),
            ));
        }
    };
    CimQuery::new(class, condition, namespace, &properties)
}

/// `E_OS_ONLY` for a run outside Windows.
#[cfg(not(windows))]
fn os_only() -> Error {
    Error::new(
        ErrorCode::OsOnly,
        "`windows.cim` is available only on Windows; use `host` or `processes` on this system",
    )
    .with_detail("os", serde_json::json!(["windows"]))
}

/// Number of records used by the rest of the pipeline, when limited, and the
/// number of records a stage may hold.
#[cfg(any(windows, test))]
fn read_budget(ctx: &ExecCtx) -> (Option<u64>, u64) {
    (ctx.demand().limit, ctx.limits().max_records)
}

/// `E_LIMIT` when the query returns more instances than a stage may hold.
#[cfg(any(windows, test))]
fn too_many(max: u64) -> Error {
    Error::new(
        ErrorCode::Limit,
        format!("the query returns more than {max} instances; narrow it with `where`"),
    )
}

/// `HRESULT` values of WMI (`WBEMSTATUS`, `wbemcli.h`) and COM that map to
/// specific error codes.
#[cfg(any(windows, test))]
mod status {
    /// `WBEM_E_ACCESS_DENIED`.
    pub(super) const WBEM_E_ACCESS_DENIED: i32 = 0x8004_1003_u32.cast_signed();
    /// `WBEM_E_INVALID_NAMESPACE`.
    pub(super) const WBEM_E_INVALID_NAMESPACE: i32 = 0x8004_100E_u32.cast_signed();
    /// `WBEM_E_INVALID_CLASS`.
    pub(super) const WBEM_E_INVALID_CLASS: i32 = 0x8004_1010_u32.cast_signed();
    /// `WBEM_E_NOT_FOUND`.
    pub(super) const WBEM_E_NOT_FOUND: i32 = 0x8004_1002_u32.cast_signed();
    /// `WBEM_E_INVALID_QUERY`.
    pub(super) const WBEM_E_INVALID_QUERY: i32 = 0x8004_1017_u32.cast_signed();
    /// `WBEM_E_INVALID_PROPERTY`.
    pub(super) const WBEM_E_INVALID_PROPERTY: i32 = 0x8004_1031_u32.cast_signed();
    /// `E_ACCESSDENIED`.
    pub(super) const E_ACCESSDENIED: i32 = 0x8007_0005_u32.cast_signed();
}

/// Maps a failed `HRESULT` of WMI to an error of the language.
#[cfg(any(windows, test))]
fn status_error(code: i32, os_message: &str, query: &CimQuery) -> Error {
    let os_error = format!("0x{:08X}", code.cast_unsigned());
    let error = match code {
        status::WBEM_E_INVALID_CLASS | status::WBEM_E_NOT_FOUND => Error::new(
            ErrorCode::NotFound,
            format!(
                "no CIM class `{}` in namespace `{}`",
                query.class, query.namespace
            ),
        )
        .with_found(query.class.clone()),
        status::WBEM_E_INVALID_NAMESPACE => Error::new(
            ErrorCode::NotFound,
            format!("no CIM namespace `{}`", query.namespace),
        )
        .with_found(query.namespace.clone()),
        status::WBEM_E_INVALID_QUERY | status::WBEM_E_INVALID_PROPERTY => Error::new(
            ErrorCode::InvalidValue,
            format!(
                "WMI rejected the query `{}`; check the property names and the `where` condition",
                query.wql()
            ),
        )
        .with_found(query.wql()),
        status::WBEM_E_ACCESS_DENIED | status::E_ACCESSDENIED => Error::new(
            ErrorCode::Privilege,
            format!(
                "reading namespace `{}` requires the `administrator` privilege",
                query.namespace
            ),
        )
        .with_detail("required", serde_json::Value::from("administrator")),
        _ => Error::new(
            ErrorCode::Io,
            format!("WMI query failed with {os_error}: {}", os_message.trim()),
        ),
    };
    error
        .with_detail("os_error", serde_json::Value::from(os_error))
        .with_detail("os_message", serde_json::Value::from(os_message.trim()))
}

#[cfg(windows)]
fn run(query: &CimQuery, ctx: &ExecCtx) -> Result<Vec<nurt_contracts::value::Record>> {
    let (take, max) = read_budget(ctx);
    let objects = com::query(query, ctx, take, max)?;
    Ok(objects
        .into_iter()
        .map(nurt_contracts::value::Record::from)
        .collect())
}

#[cfg(not(windows))]
fn run(_query: &CimQuery, _ctx: &ExecCtx) -> Result<Vec<nurt_contracts::value::Record>> {
    Err(os_only())
}

impl StageImpl for WindowsCim {
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        query_from_args(args)?;
        invoke::invocation_from_args(args)?;
        Ok(StaticInfo::default())
    }

    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }

    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

#[cfg(windows)]
fn matched_instances(query: &CimQuery, ctx: &ExecCtx) -> Result<Option<u64>> {
    if query.condition.is_none() {
        return Ok(None);
    }
    let (take, max) = read_budget(ctx);
    let objects = com::query(query, ctx, take, max)?;
    Ok(Some(u64::try_from(objects.len()).unwrap_or(u64::MAX)))
}

#[cfg(not(windows))]
fn matched_instances(_query: &CimQuery, _ctx: &ExecCtx) -> Result<Option<u64>> {
    Err(os_only())
}

#[cfg(windows)]
fn call_method(
    query: &CimQuery,
    invocation: &invoke::Invocation,
    ctx: &ExecCtx,
) -> Result<Vec<invoke::Called>> {
    com::invoke(query, invocation, ctx)
}

#[cfg(not(windows))]
fn call_method(
    _query: &CimQuery,
    _invocation: &invoke::Invocation,
    _ctx: &ExecCtx,
) -> Result<Vec<invoke::Called>> {
    Err(os_only())
}

/// Instances of `class` in `namespace` that meet `condition`, read for the
/// commands of this crate that manage a part of the system through WMI.
///
/// # Errors
///
/// The errors of a query of `windows.cim`.
#[cfg(windows)]
pub(crate) fn read_instances(
    namespace: &str,
    class: &str,
    condition: Option<&str>,
    properties: &[String],
    take: Option<u64>,
    ctx: &ExecCtx,
) -> Result<Vec<nurt_contracts::record::CimObject>> {
    let query = CimQuery::new(class, condition, namespace, properties)?;
    let (_, max) = read_budget(ctx);
    com::query(&query, ctx, take, max)
}

/// Objects of `result_class` that are associated with the object at
/// `source` through `association`.
///
/// # Errors
///
/// The errors of a query of `windows.cim`.
#[cfg(windows)]
pub(crate) fn read_associated(
    namespace: &str,
    source: &str,
    association: &str,
    result_class: &str,
    ctx: &ExecCtx,
) -> Result<Vec<nurt_contracts::record::CimObject>> {
    let query = CimQuery::associated(source, association, result_class, namespace)?;
    let (_, max) = read_budget(ctx);
    com::query(&query, ctx, None, max)
}

/// Calls `method` on the instances of `class` that meet `condition`, or on
/// the class when there is no condition. A method that starts a job returns
/// after the job has ended.
///
/// # Errors
///
/// The errors of a call of `windows.cim`, and `E_STAGE_FAILED` when a job
/// ends without success.
#[cfg(windows)]
pub(crate) fn call_methods(
    namespace: &str,
    class: &str,
    condition: Option<&str>,
    method: &str,
    arguments: Vec<(String, invoke::Argument)>,
    ctx: &ExecCtx,
) -> Result<Vec<invoke::Called>> {
    let query = CimQuery::new(class, condition, namespace, &[])?;
    let invocation = invoke::Invocation {
        method: method.to_owned(),
        arguments,
    };
    com::invoke(&query, &invocation, ctx)
}

impl EffectStage for WindowsCim {
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let query = query_from_args(args)?;
        let invocation = invoke::invocation_from_args(args)?.ok_or_else(|| {
            Error::new(
                ErrorCode::MissingParam,
                "`windows.cim` changes the system only with `invoke`",
            )
        })?;
        let matched = matched_instances(&query, ctx)?;
        Ok(invoke::plan(&query, &invocation, matched).with_state((query, invocation)))
    }

    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let (query, invocation) = plan
            .take_state::<(CimQuery, invoke::Invocation)>()
            .ok_or_else(|| Error::new(ErrorCode::StageFailed, "the CIM call has no plan"))?;
        invoke::apply(&query, &invocation, tx, ctx, call_method)
    }
}

impl ReadStage for WindowsCim {
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let query = query_from_args(args)?;
        if invoke::invocation_from_args(args)?.is_some() {
            return Err(Error::new(
                ErrorCode::Arg,
                "`windows.cim` with `invoke` runs as the effect of the program",
            ));
        }
        let records = run(&query, ctx)?;
        Ok(StageOutput::records(
            nurt_contracts::stage::RecordStream::from_records(records),
        ))
    }
}

#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
