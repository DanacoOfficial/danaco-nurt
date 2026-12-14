// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::gateway
// Responsibility:   Implementation of the system gateway on the Nurt engine.
// Dependencies:     nurt_core, nurt_contracts, nurt_ps_runtime, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Implementation of [`SystemGateway`] on [`nurt_core::Engine`].
//!
//! A gateway call runs a program of the Nurt command language with
//! `Engine::run`. `-WhatIf` becomes the call option `preview`, the location
//! of the session becomes the call option `base`, and the records of the
//! report become JSON objects. Errors of the report become the exceptions
//! of PowerShell: `E_NOT_FOUND` is an
//! `System.Management.Automation.ItemNotFoundException` (`PathNotFound`),
//! `E_PERMISSION` and `E_PRIVILEGE` are a
//! `System.UnauthorizedAccessException`, `E_EXISTS` is a
//! `System.IO.IOException`; every other code is a `System.IO.IOException`
//! whose message ends with the Nurt code.

use std::sync::{Arc, Mutex, MutexGuard};

use nurt_contracts::envelope::{MAX_LIMIT, OutputFormat, Request};
use nurt_contracts::report::{Report, ReportStatus};
use nurt_core::{Engine, EngineConfig, Frontend, LanguageFrontend, UnavailableFrontend};
use nurt_ps_runtime::{
    ErrorCategory, GatewayOptions, GatewayResult, RuntimeError, SystemGateway, Value,
};

/// Time limit of one program: the cmdlets wait for programs that run long.
const PROGRAM_TIMEOUT: &str = "24h";

/// The system gateway of the interpreter: runs Nurt programs on an engine.
pub struct EngineGateway {
    engine: Mutex<Engine>,
}

impl std::fmt::Debug for EngineGateway {
    /// Writes the debug form of the gateway to the formatter.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineGateway").finish_non_exhaustive()
    }
}

impl EngineGateway {
    /// A gateway that runs programs on `engine`.
    #[must_use]
    pub fn new(engine: Engine) -> EngineGateway {
        EngineGateway {
            engine: Mutex::new(engine),
        }
    }

    /// Returns the locked engine.
    fn engine(&self) -> MutexGuard<'_, Engine> {
        match self.engine.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

/// A gateway on an engine opened by the caller, for a front end of the
/// language that this crate cannot name.
#[must_use]
pub fn open_gateway(engine: Engine) -> Arc<dyn SystemGateway> {
    Arc::new(EngineGateway::new(engine))
}

/// Opens the system engine as the command line does (`EngineConfig::system()`
/// with the language front end of `nurt-core`) and returns its gateway.
///
/// # Errors
///
/// A `System.InvalidOperationException` when the engine cannot be opened.
pub fn open_system_gateway() -> Result<Arc<dyn SystemGateway>, RuntimeError> {
    let frontend: Arc<dyn Frontend> = match LanguageFrontend::new() {
        Ok(frontend) => Arc::new(frontend),
        Err(_) => Arc::new(UnavailableFrontend),
    };
    let config = EngineConfig::system().with_frontend(frontend);
    match Engine::open(config) {
        Ok(engine) => Ok(open_gateway(engine)),
        Err(error) => Err(RuntimeError::invalid_operation(format!(
            "The Nurt engine could not be opened: {error:?}"
        ))
        .with_id("EngineOpenFailed")),
    }
}

impl SystemGateway for EngineGateway {
    /// Runs the program of the engine with the options.
    fn run_program(
        &self,
        program: &str,
        options: &GatewayOptions,
    ) -> Result<GatewayResult, RuntimeError> {
        let mut request = Request::program(program);
        apply_options(&mut request, options);
        let engine = self.engine();
        let mut result = GatewayResult::default();
        let mut response = engine.run(&request);
        let mut first = true;
        loop {
            absorb(&response.report, first, &mut result)?;
            first = false;
            let next = response.report.next_cursor.as_ref().map(|c| c.to_string());
            match next {
                Some(cursor) => {
                    let mut page = Request::cursor(cursor);
                    apply_options(&mut page, options);
                    response = engine.run(&page);
                }
                None => break,
            }
        }
        Ok(result)
    }
}

/// Applies the options of the gateway to the request.
fn apply_options(request: &mut Request, options: &GatewayOptions) {
    if options.preview {
        request.options.preview = Some(true);
    }
    if let Some(base) = &options.base {
        request.options.base = Some(base.to_string_lossy().into_owned());
    }
    request.options.limit = Some(MAX_LIMIT);
    request.options.format = Some(OutputFormat::Json);
    request.options.timeout = Some(PROGRAM_TIMEOUT.to_owned());
}

/// Adds the records, the execution data, the job, the number of changes, the log id and the notes of `report` to `result`; the execution data, the job and the counts are taken from the first report only.
///
/// # Errors
///
/// Returns the mapped error when the report carries one, and an `IOException` when the program failed or was rolled back.
fn absorb(report: &Report, first: bool, result: &mut GatewayResult) -> Result<(), RuntimeError> {
    if let Some(error) = &report.error {
        return Err(map_error(error));
    }
    if matches!(
        report.status,
        ReportStatus::Failed | ReportStatus::RolledBack
    ) {
        return Err(RuntimeError::new(
            "System.IO.IOException",
            format!("The Nurt program did not complete: {:?}.", report.status),
        )
        .with_id("ProgramFailed"));
    }
    if let Some(page) = &report.records {
        for row in &page.rows {
            result.records.push(row.to_plain_json());
        }
    }
    if first {
        if let Some(exec) = &report.exec {
            let json = exec.to_plain_json();
            result.exit_code = json
                .get("exit_code")
                .and_then(|v| v.as_i64())
                .and_then(|v| i32::try_from(v).ok());
            result.stdout = json
                .get("stdout")
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            result.stderr = json
                .get("stderr")
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            result.records.push(json);
        }
        if let Some(job) = &report.job {
            result.records.push(job.to_plain_json());
        }
        result.changed = report.targets.map(|targets| targets.count).unwrap_or(0);
        result.log_id = report.op.map(|op| op.to_string());
        for entry in &report.notable {
            let code = serde_json::to_value(entry.code)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default();
            match &entry.detail {
                Some(detail) => result.notes.push(format!("{code}: {detail}")),
                None => result.notes.push(code),
            }
        }
    }
    Ok(())
}

/// The PowerShell exception of a Nurt error.
pub(crate) fn map_error(error: &nurt_contracts::error::Error) -> RuntimeError {
    let code = error.code().as_str();
    let data = error.data();
    let message = data.message.clone();
    let path = data
        .details
        .get("path")
        .and_then(|v| v.as_str())
        .map(str::to_owned);
    let subject = path.clone().unwrap_or_else(|| message.clone());
    let target = Value::from(subject.as_str());
    match code {
        "E_NOT_FOUND" => RuntimeError::new(
            "System.Management.Automation.ItemNotFoundException",
            format!("Cannot find path '{subject}' because it does not exist."),
        )
        .with_id("PathNotFound")
        .with_category(ErrorCategory::ObjectNotFound)
        .with_target(target),
        "E_PERMISSION" | "E_PRIVILEGE" => RuntimeError::new(
            "System.UnauthorizedAccessException",
            format!("Access to the path '{subject}' is denied."),
        )
        .with_id("UnauthorizedAccessError")
        .with_category(ErrorCategory::PermissionDenied)
        .with_target(target),
        "E_EXISTS" => RuntimeError::new(
            "System.IO.IOException",
            format!("An item with the specified name {subject} already exists."),
        )
        .with_id("AlreadyExists")
        .with_category(ErrorCategory::ResourceExists)
        .with_target(target),
        "E_IN_USE" => RuntimeError::new(
            "System.IO.IOException",
            format!("The process cannot access the file '{subject}' because it is being used by another process."),
        )
        .with_id("IOError")
        .with_category(ErrorCategory::ResourceBusy)
        .with_target(target),
        "E_TIMEOUT" => RuntimeError::new(
            "System.TimeoutException",
            format!("{message} ({code})"),
        )
        .with_id("OperationTimeout")
        .with_category(ErrorCategory::OperationTimeout),
        _ => RuntimeError::new("System.IO.IOException", format!("{message} ({code})"))
            .with_id(code)
            .with_category(ErrorCategory::NotSpecified),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
