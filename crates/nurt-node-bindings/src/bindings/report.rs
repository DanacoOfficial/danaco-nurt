// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/report.rs
// Responsibility:   The internalBinding('report') binding: the settings of process.report and a diagnostic report built in JavaScript.
// Dependencies:     nurt_js, crate::environment
// Author:           Danaco Official
// Version:          0.1.8
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `report` binding.
//!
//! `process.report` reads and changes its settings through the getters and
//! setters of this binding (`compact`, `directory`, `filename`, `signal`,
//! `excludeNetwork`, `excludeEnv` and the three `reportOn*` switches).
//! `getReport(error)` returns the JSON text of a report with the sections
//! `header`, `javascriptStack`, `javascriptHeap` (empty), `resourceUsage` and
//! `environmentVariables`. `writeReport` fails with
//! `ERR_METHOD_NOT_IMPLEMENTED`: the binding does not write report files.

use nurt_js::{JsResult, Scope, ScopeExt, ScriptOptions, Value};

use crate::environment::Environment;

const REPORT_SOURCE: &str = r##"
'use strict';
const state = {
  compact: false, directory: '', filename: '', signal: 'SIGUSR2', excludeNetwork: false, excludeEnv: false,
  onFatalError: false, onSignal: false, onUncaughtException: false,
};
const getReport = (error) => {
  const process = globalThis.process;
  const stack = error && typeof error.stack === 'string' ? error.stack : new Error().stack;
  const lines = String(stack).split('\n');
  const report = {
    header: {
      reportVersion: 5,
      event: 'JavaScript API',
      trigger: 'GetReport',
      filename: null,
      dumpEventTime: new Date().toISOString(),
      processId: process ? process.pid : 0,
      threadId: 0,
      cwd: process ? process.cwd() : '',
      commandLine: process ? process.argv : [],
      nodejsVersion: process ? process.version : '',
      arch: process ? process.arch : '',
      platform: process ? process.platform : '',
      componentVersions: process ? process.versions : {},
    },
    javascriptStack: { message: lines[0] || '', stack: lines.slice(1).map((line) => line.trim()) },
    javascriptHeap: {},
    resourceUsage: process && typeof process.resourceUsage === 'function' ? process.resourceUsage() : {},
    environmentVariables: state.excludeEnv || !process ? {} : { ...process.env },
  };
  return state.compact ? JSON.stringify(report) : JSON.stringify(report, null, 2);
};
const writeReport = () => {
  const error = new Error('process.report.writeReport is not implemented');
  error.code = 'ERR_METHOD_NOT_IMPLEMENTED';
  throw error;
};
return {
  getReport,
  writeReport,
  getCompact: () => state.compact,
  setCompact: (value) => { state.compact = Boolean(value); },
  getDirectory: () => state.directory,
  setDirectory: (value) => { state.directory = String(value); },
  getFilename: () => state.filename,
  setFilename: (value) => { state.filename = String(value); },
  getSignal: () => state.signal,
  setSignal: (value) => { state.signal = String(value); },
  getExcludeNetwork: () => state.excludeNetwork,
  setExcludeNetwork: (value) => { state.excludeNetwork = Boolean(value); },
  getExcludeEnv: () => state.excludeEnv,
  setExcludeEnv: (value) => { state.excludeEnv = Boolean(value); },
  shouldReportOnFatalError: () => state.onFatalError,
  setReportOnFatalError: (value) => { state.onFatalError = Boolean(value); },
  shouldReportOnSignal: () => state.onSignal,
  setReportOnSignal: (value) => { state.onSignal = Boolean(value); },
  shouldReportOnUncaughtException: () => state.onUncaughtException,
  setReportOnUncaughtException: (value) => { state.onUncaughtException = Boolean(value); },
};
"##;

/// Names of the members of the binding.
const MEMBERS: [&str; 20] = [
    "getReport",
    "writeReport",
    "getCompact",
    "setCompact",
    "getDirectory",
    "setDirectory",
    "getFilename",
    "setFilename",
    "getSignal",
    "setSignal",
    "getExcludeNetwork",
    "setExcludeNetwork",
    "getExcludeEnv",
    "setExcludeEnv",
    "shouldReportOnFatalError",
    "setReportOnFatalError",
    "shouldReportOnSignal",
    "setReportOnSignal",
    "shouldReportOnUncaughtException",
    "setReportOnUncaughtException",
];

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let factory = scope.compile_function(&[], REPORT_SOURCE, &ScriptOptions::new("node:internal/nurt/report").strict())?;
    let receiver = scope.undefined();
    let members = scope.call(factory, receiver, &[])?;
    for name in MEMBERS {
        let value = scope.get_named(members, name)?;
        scope.set_named(exports, name, value)?;
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
