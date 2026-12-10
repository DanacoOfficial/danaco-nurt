// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/report.rs
// Responsibility:   The internalBinding('report') binding: the settings of process.report and a diagnostic report built in JavaScript.
// Dependencies:     nurt_js, crate::environment
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `report` binding.
//!
//! `process.report` reads and changes its settings through the getters and
//! setters of this binding (`compact`, `directory`, `filename`, `signal`,
//! `excludeNetwork`, `excludeEnv` and the three `reportOn*` switches).
//! `getReport(error)` returns the JSON text of a report with the sections
//! `header`, `javascriptStack`, `javascriptHeap` (empty), `resourceUsage` and
//! `environmentVariables`. `writeReport(event, trigger, file, error)` writes
//! the same report to `file`, to the configured `filename` or to
//! `report.<date>.<time>.<pid>.0.<sequence>.json`, in the configured
//! `directory` or the current directory; the names `stdout` and `stderr` write
//! to the standard streams. It prints `Writing Node.js report to file: <name>`
//! and `Node.js report completed` on standard error, as Node does, and
//! returns the name.

use nurt_js::{CallInfo, JsResult, Scope, ScopeExt, ScriptOptions, Value};

use crate::environment::Environment;

const REPORT_SOURCE: &str = r##"
'use strict';
const state = {
  compact: false, directory: '', filename: '', signal: 'SIGUSR2', excludeNetwork: false, excludeEnv: false,
  onFatalError: false, onSignal: false, onUncaughtException: false,
};
let sequence = 0;
const buildReport = (error, event, trigger, filename) => {
  const process = globalThis.process;
  const stack = error && typeof error.stack === 'string' ? error.stack : new Error().stack;
  const lines = String(stack).split('\n');
  const report = {
    header: {
      reportVersion: 5,
      event,
      trigger,
      filename,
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
const getReport = (error) => buildReport(error, 'JavaScript API', 'GetReport', null);
const two = (number) => String(number).padStart(2, '0');
const defaultName = () => {
  const now = new Date();
  const date = `${now.getFullYear()}${two(now.getMonth() + 1)}${two(now.getDate())}`;
  const time = `${two(now.getHours())}${two(now.getMinutes())}${two(now.getSeconds())}`;
  const pid = globalThis.process ? globalThis.process.pid : 0;
  return `report.${date}.${time}.${pid}.0.${String(sequence).padStart(3, '0')}.json`;
};
const writeReport = (event, trigger, file, error) => {
  sequence += 1;
  let name = file !== undefined && file !== null && file !== '' ? String(file) : state.filename;
  if (name === '') name = defaultName();
  const text = buildReport(error, event, trigger, name);
  if (name === 'stdout' || name === 'stderr') {
    const failure = writeFile(name, `${text}\n`);
    if (failure !== null) throw new Error(failure);
    return name;
  }
  const absolute = /^([A-Za-z]:)?[\\/]/.test(name);
  const target = absolute || state.directory === '' ? name : `${state.directory.replace(/[\\/]+$/, '')}/${name}`;
  writeFile('stderr', `\nWriting Node.js report to file: ${name}\n`);
  const failure = writeFile(target, `${text}\n`);
  if (failure !== null) {
    writeFile('stderr', `\nFailed to open Node.js report file: ${name} (${failure})\n`);
    return name;
  }
  writeFile('stderr', 'Node.js report completed\n');
  return name;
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

/// Writes the text of a report: `stdout` and `stderr` name the standard
/// streams, any other target is a file path that is created or replaced.
fn write_text(target: &str, text: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    match target {
        "stdout" => {
            let mut out = std::io::stdout().lock();
            out.write_all(text.as_bytes())?;
            out.flush()
        }
        "stderr" => {
            let mut out = std::io::stderr().lock();
            out.write_all(text.as_bytes())?;
            out.flush()
        }
        path => std::fs::write(path, text),
    }
}

/// Defines the members of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    let factory = scope.compile_function(&["writeFile"], REPORT_SOURCE, &ScriptOptions::new("node:internal/nurt/report").strict())?;
    let write_file = scope.function_from("writeFile", 2, |scope: &mut dyn Scope, call: &CallInfo<'_>| {
        let target = call.arg(scope, 0);
        let target = scope.to_rust_string(target)?;
        let text = call.arg(scope, 1);
        let text = scope.to_rust_string(text)?;
        match write_text(&target, &text) {
            Ok(()) => Ok(scope.null()),
            Err(error) => scope.string(&error.to_string()),
        }
    })?;
    let receiver = scope.undefined();
    let members = scope.call(factory, receiver, &[write_file])?;
    for name in MEMBERS {
        let value = scope.get_named(members, name)?;
        scope.set_named(exports, name, value)?;
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
