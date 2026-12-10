// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::diag
// Responsibility:   System.Diagnostics.Process, ProcessStartInfo, Stopwatch and the System.Threading types scripts use.
// Dependencies:     nurt-ps-runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Processes, timing and the small part of `System.Threading` that scripts
//! use.
//!
//! A process is started with the Nurt command `run` through the system
//! gateway, so the program is subject to the zones, consent and effect
//! report of the engine, and the files it changes can be undone. Three
//! start modes follow from the redirections in `ProcessStartInfo`:
//!
//! * Neither stream nor input redirected: the program starts as a background
//!   job at once and `Start` returns; `WaitForExit`, `HasExited` and
//!   `ExitCode` ask the job.
//! * Output redirected: the program runs to its end inside `Start`, and
//!   `StandardOutput` and `StandardError` read the captured text.
//! * Input redirected: the program runs when the script first needs a result
//!   (`StandardInput.Close()`, `WaitForExit`, a read of the output), with
//!   everything written to `StandardInput` so far as its input.
//!
//! Without a gateway nothing can be started and `Start` reports that the
//! engine is needed.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::gateway::{GatewayResult, nurt_string};
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{DateTimeKind, PsDateTime, PsHashtable, PsTimeSpan, Value, arg};
use parking_lot::Mutex;

use crate::base::{BclObject, BclType, MemberResult, Module, ValueResult, defs, make, state_of};
use crate::io::reader_value;
use crate::net::run_gateway;
use crate::text::EncData;
use crate::util::{
    arg_null, arg_range, no_ctor, no_overload, not_supported, plain_i128, text_arg, to_bool,
    to_i32, to_i64, value_list,
};

// ---------------------------------------------------------------------------
// Task
// ---------------------------------------------------------------------------

struct TaskData {
    result: Value,
}

/// A task that has completed with `value`.
pub(crate) fn completed_task(value: Value) -> ValueResult {
    make("System.Threading.Tasks.Task", TaskData { result: value })
}

/// `System.Threading.Tasks.Task`.
pub(crate) struct TaskModule;

impl Module for TaskModule {
    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        if name == "completedtask" {
            return Ok(Some(completed_task(Value::AutomationNull)?));
        }
        Ok(None)
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("fromresult", 1) => Ok(Some(completed_task(arg(args, 0))?)),
            ("waitall" | "waitany", _) => Ok(Some(Value::AutomationNull)),
            ("whenall", 1) => {
                let mut results = Vec::new();
                for task in value_list(cx, &arg(args, 0)) {
                    match state_of::<TaskData>(&task) {
                        Some(data) => results.push(data.result.clone()),
                        None => return Err(arg_null("tasks")),
                    }
                }
                Ok(Some(completed_task(Value::array(results))?))
            }
            ("delay", 1) => {
                let milliseconds = sleep_milliseconds(cx, &arg(args, 0))?;
                sleep_for(cx, milliseconds);
                Ok(Some(completed_task(Value::AutomationNull)?))
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(data) = obj.data::<TaskData>() else {
            return Ok(None);
        };
        Ok(match name {
            "result" => Some(data.result.clone()),
            "iscompleted" | "iscompletedsuccessfully" => Some(Value::Bool(true)),
            "isfaulted" | "iscanceled" => Some(Value::Bool(false)),
            "status" => Some(Value::string("RanToCompletion")),
            "exception" => Some(Value::Null),
            _ => None,
        })
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(data) = obj.data::<TaskData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("wait", 0) => Ok(Some(Value::AutomationNull)),
            ("wait", 1) => Ok(Some(Value::Bool(true))),
            ("getresult", 0) => Ok(Some(data.result.clone())),
            ("getawaiter" | "configureawait", _) => Ok(Some(make(
                "System.Runtime.CompilerServices.TaskAwaiter",
                TaskData {
                    result: data.result.clone(),
                },
            )?)),
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Wait", "void Wait()"),
                (
                    "GetAwaiter",
                    "System.Runtime.CompilerServices.TaskAwaiter GetAwaiter()",
                ),
                ("GetResult", "object GetResult()"),
                ("Result", "object Result {get;}"),
                ("IsCompleted", "bool IsCompleted {get;}"),
                ("IsFaulted", "bool IsFaulted {get;}"),
                ("IsCanceled", "bool IsCanceled {get;}"),
                ("Status", "string Status {get;}"),
                ("Exception", "object Exception {get;}"),
            ],
            false,
        )
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "FromResult",
                    "System.Threading.Tasks.Task FromResult(object result)",
                ),
                (
                    "WhenAll",
                    "System.Threading.Tasks.Task WhenAll(object tasks)",
                ),
                ("WaitAll", "void WaitAll(object tasks)"),
                (
                    "Delay",
                    "System.Threading.Tasks.Task Delay(int millisecondsDelay)",
                ),
                (
                    "CompletedTask",
                    "System.Threading.Tasks.Task CompletedTask {get;}",
                ),
            ],
            true,
        )
    }
}

// ---------------------------------------------------------------------------
// Thread and Interlocked
// ---------------------------------------------------------------------------

/// Returns the number of milliseconds given by the value.
fn sleep_milliseconds(cx: &mut dyn CallContext, value: &Value) -> Result<u64, RuntimeError> {
    let milliseconds = match value {
        Value::TimeSpan(span) => span.ticks / 10_000,
        other => i64::from(to_i32(cx, other)?),
    };
    if milliseconds < -1 {
        return Err(arg_range("millisecondsTimeout"));
    }
    Ok(u64::try_from(milliseconds).unwrap_or(0))
}

/// Suspends the current thread for the number of milliseconds.
fn sleep_for(cx: &mut dyn CallContext, milliseconds: u64) {
    let deadline = Instant::now() + Duration::from_millis(milliseconds);
    while !cx.stopping() {
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        std::thread::sleep((deadline - now).min(Duration::from_millis(50)));
    }
}

/// `System.Threading.Thread`: only `Sleep`.
pub(crate) struct ThreadModule;

impl Module for ThreadModule {
    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        if name == "sleep" && args.len() == 1 {
            let milliseconds = sleep_milliseconds(cx, &arg(args, 0))?;
            sleep_for(cx, milliseconds);
            return Ok(Some(Value::AutomationNull));
        }
        if name == "yield" && args.is_empty() {
            std::thread::yield_now();
            return Ok(Some(Value::Bool(true)));
        }
        Ok(None)
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Sleep", "void Sleep(int millisecondsTimeout)"),
                ("Yield", "bool Yield()"),
            ],
            true,
        )
    }
}

/// Returns the cell that the reference value points to.
fn reference_cell(value: &Value) -> Result<&nurt_ps_runtime::value::ValueCell, RuntimeError> {
    match value {
        Value::Reference(reference) => Ok(&reference.cell),
        _ => Err(arg_null("location")),
    }
}

/// Converts the number to the numeric type of the current value.
fn number_like(current: &Value, number: i128) -> Value {
    match current {
        Value::Int64(_) => Value::Int64(i64::try_from(number).unwrap_or(i64::MAX)),
        Value::UInt32(_) => Value::UInt32(u32::try_from(number).unwrap_or(u32::MAX)),
        Value::UInt64(_) => Value::UInt64(u64::try_from(number).unwrap_or(u64::MAX)),
        _ => Value::Int32(i32::try_from(number).unwrap_or(i32::MAX)),
    }
}

/// `System.Threading.Interlocked`.
pub(crate) struct InterlockedModule;

impl Module for InterlockedModule {
    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(first) = args.first() else {
            return Ok(None);
        };
        if !matches!(
            name,
            "increment" | "decrement" | "add" | "exchange" | "compareexchange" | "read"
        ) {
            return Ok(None);
        }
        let cell = reference_cell(first)?;
        let mut guard = cell.write();
        let current = guard.clone();
        let present = plain_i128(&current).unwrap_or(0);
        match (name, args.len()) {
            ("increment", 1) => {
                *guard = number_like(&current, present + 1);
                Ok(Some(guard.clone()))
            }
            ("decrement", 1) => {
                *guard = number_like(&current, present - 1);
                Ok(Some(guard.clone()))
            }
            ("add", 2) => {
                let delta = i128::from(to_i64(cx, &arg(args, 1))?);
                *guard = number_like(&current, present + delta);
                Ok(Some(guard.clone()))
            }
            ("exchange", 2) => {
                *guard = arg(args, 1);
                Ok(Some(current))
            }
            ("compareexchange", 3) => {
                if cx.equals(&current, &arg(args, 2), true) {
                    *guard = arg(args, 1);
                }
                Ok(Some(current))
            }
            ("read", 1) => Ok(Some(current)),
            _ => Err(no_overload(name, args.len())),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Increment", "int Increment([ref] int location)"),
                ("Decrement", "int Decrement([ref] int location)"),
                ("Add", "int Add([ref] int location, int value)"),
                (
                    "Exchange",
                    "object Exchange([ref] object location, object value)",
                ),
                (
                    "CompareExchange",
                    "object CompareExchange([ref] object location, object value, object comparand)",
                ),
                ("Read", "long Read([ref] long location)"),
            ],
            true,
        )
    }
}

// ---------------------------------------------------------------------------
// Stopwatch
// ---------------------------------------------------------------------------

struct WatchState {
    started: Option<Instant>,
    accumulated: Duration,
}

struct WatchData(Mutex<WatchState>);

static EPOCH: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);

/// Returns the elapsed time of the stopwatch state.
fn elapsed_of(state: &WatchState) -> Duration {
    state.accumulated + state.started.map_or(Duration::ZERO, |at| at.elapsed())
}

/// Creates the stopwatch value, running or stopped.
fn new_watch(running: bool) -> ValueResult {
    make(
        "System.Diagnostics.Stopwatch",
        WatchData(Mutex::new(WatchState {
            started: if running { Some(Instant::now()) } else { None },
            accumulated: Duration::ZERO,
        })),
    )
}

/// `System.Diagnostics.Stopwatch`.
pub(crate) struct StopwatchModule;

impl Module for StopwatchModule {
    /// Constructs the stopwatch from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], _cx: &mut dyn CallContext) -> ValueResult {
        if args.is_empty() {
            new_watch(false)
        } else {
            Err(no_ctor("System.Diagnostics.Stopwatch"))
        }
    }

    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        Ok(match name {
            "frequency" => Some(Value::Int64(1_000_000_000)),
            "ishighresolution" => Some(Value::Bool(true)),
            _ => None,
        })
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("startnew", 0) => Ok(Some(new_watch(true)?)),
            ("gettimestamp", 0) => Ok(Some(Value::Int64(
                i64::try_from(EPOCH.elapsed().as_nanos()).unwrap_or(i64::MAX),
            ))),
            _ => Ok(None),
        }
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(data) = obj.data::<WatchData>() else {
            return Ok(None);
        };
        if !args.is_empty() {
            return Ok(None);
        }
        let mut state = data.0.lock();
        match name {
            "start" => {
                if state.started.is_none() {
                    state.started = Some(Instant::now());
                }
            }
            "stop" => {
                if let Some(at) = state.started.take() {
                    state.accumulated += at.elapsed();
                }
            }
            "reset" => {
                state.started = None;
                state.accumulated = Duration::ZERO;
            }
            "restart" => {
                state.started = Some(Instant::now());
                state.accumulated = Duration::ZERO;
            }
            _ => return Ok(None),
        }
        Ok(Some(Value::AutomationNull))
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(data) = obj.data::<WatchData>() else {
            return Ok(None);
        };
        let state = data.0.lock();
        let elapsed = elapsed_of(&state);
        Ok(match name {
            "isrunning" => Some(Value::Bool(state.started.is_some())),
            "elapsed" => Some(Value::TimeSpan(PsTimeSpan::from_ticks(
                i64::try_from(elapsed.as_nanos() / 100).unwrap_or(i64::MAX),
            ))),
            "elapsedmilliseconds" => Some(Value::Int64(
                i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX),
            )),
            "elapsedticks" => Some(Value::Int64(
                i64::try_from(elapsed.as_nanos()).unwrap_or(i64::MAX),
            )),
            _ => None,
        })
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        match obj.data::<WatchData>() {
            Some(data) => {
                let elapsed = elapsed_of(&data.0.lock());
                let total = elapsed.as_secs();
                format!(
                    "{:02}:{:02}:{:02}.{:07}",
                    total / 3600,
                    (total / 60) % 60,
                    total % 60,
                    elapsed.subsec_nanos() / 100
                )
            }
            None => String::new(),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("StartNew", "System.Diagnostics.Stopwatch StartNew()"),
                ("GetTimestamp", "long GetTimestamp()"),
                ("Frequency", "long Frequency {get;}"),
                ("IsHighResolution", "bool IsHighResolution {get;}"),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Start", "void Start()"),
                ("Stop", "void Stop()"),
                ("Reset", "void Reset()"),
                ("Restart", "void Restart()"),
                ("IsRunning", "bool IsRunning {get;}"),
                ("Elapsed", "timespan Elapsed {get;}"),
                ("ElapsedMilliseconds", "long ElapsedMilliseconds {get;}"),
                ("ElapsedTicks", "long ElapsedTicks {get;}"),
            ],
            false,
        )
    }
}

// ---------------------------------------------------------------------------
// ProcessStartInfo
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct StartInfo {
    file_name: String,
    arguments: String,
    argument_list: Vec<String>,
    working_directory: String,
    use_shell_execute: bool,
    redirect_input: bool,
    redirect_output: bool,
    redirect_error: bool,
    create_no_window: bool,
    verb: String,
    window_style: i128,
    environment: PsHashtable,
}

struct StartInfoData(Arc<Mutex<StartInfo>>);

/// Creates the start information for the file name and the arguments.
fn fresh_info(file_name: String, arguments: String) -> StartInfo {
    StartInfo {
        file_name,
        arguments,
        argument_list: Vec::new(),
        working_directory: String::new(),
        use_shell_execute: true,
        redirect_input: false,
        redirect_output: false,
        redirect_error: false,
        create_no_window: false,
        verb: String::new(),
        window_style: 0,
        environment: PsHashtable::new(false),
    }
}

/// Builds the start information value.
fn info_value(info: StartInfo) -> ValueResult {
    make(
        "System.Diagnostics.ProcessStartInfo",
        StartInfoData(Arc::new(Mutex::new(info))),
    )
}

/// Splits an `Arguments` string the way the Windows command line parser
/// does: whitespace separates, double quotes group, and backslashes before a
/// quote follow the doubling rule.
pub(crate) fn split_arguments(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quoted = false;
    let mut at = 0;
    while let Some(&c) = chars.get(at) {
        if c == '\\' {
            let mut slashes = 0;
            while chars.get(at) == Some(&'\\') {
                slashes += 1;
                at += 1;
            }
            started = true;
            if chars.get(at) == Some(&'"') {
                current.extend(std::iter::repeat_n('\\', slashes / 2));
                if slashes % 2 == 1 {
                    current.push('"');
                    at += 1;
                }
            } else {
                current.extend(std::iter::repeat_n('\\', slashes));
            }
            continue;
        }
        if c == '"' {
            quoted = !quoted;
            started = true;
            at += 1;
            continue;
        }
        if c.is_whitespace() && !quoted {
            if started {
                out.push(std::mem::take(&mut current));
                started = false;
            }
            at += 1;
            continue;
        }
        current.push(c);
        started = true;
        at += 1;
    }
    if started {
        out.push(current);
    }
    out
}

/// Returns the argument vector of the start information.
fn argv_of(info: &StartInfo) -> Vec<String> {
    let mut argv = vec![info.file_name.clone()];
    if info.argument_list.is_empty() {
        argv.extend(split_arguments(&info.arguments));
    } else {
        argv.extend(info.argument_list.iter().cloned());
    }
    argv
}

/// `System.Diagnostics.ProcessStartInfo`.
pub(crate) struct StartInfoModule;

impl Module for StartInfoModule {
    /// Constructs the start information from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args {
            [] => info_value(fresh_info(String::new(), String::new())),
            [file] => info_value(fresh_info(text_arg(cx, file), String::new())),
            [file, arguments] => {
                info_value(fresh_info(text_arg(cx, file), text_arg(cx, arguments)))
            }
            _ => Err(no_ctor(&ty.name)),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let Some(data) = obj.data::<StartInfoData>() else {
            return Ok(None);
        };
        let info = data.0.lock().clone();
        Ok(match name {
            "filename" => Some(Value::string(info.file_name)),
            "arguments" => Some(Value::string(info.arguments)),
            "workingdirectory" => Some(Value::string(info.working_directory)),
            "useshellexecute" => Some(Value::Bool(info.use_shell_execute)),
            "redirectstandardinput" => Some(Value::Bool(info.redirect_input)),
            "redirectstandardoutput" => Some(Value::Bool(info.redirect_output)),
            "redirectstandarderror" => Some(Value::Bool(info.redirect_error)),
            "createnowindow" => Some(Value::Bool(info.create_no_window)),
            "verb" => Some(Value::string(info.verb)),
            "windowstyle" => Some(crate::util::enum_value(
                "System.Diagnostics.ProcessWindowStyle",
                info.window_style,
            )),
            "environment" | "environmentvariables" => Some(Value::Hashtable(info.environment)),
            "argumentlist" => {
                let items: Vec<Value> = info
                    .argument_list
                    .iter()
                    .map(|text| Value::string(text.as_str()))
                    .collect();
                Some(crate::util::typed_array(cx, "System.String", items))
            }
            _ => None,
        })
    }

    /// Sets the property with the name to the value.
    fn obj_set(
        &self,
        obj: &BclObject,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some(data) = obj.data::<StartInfoData>() else {
            return Ok(false);
        };
        let mut info = data.0.lock();
        match name {
            "filename" => info.file_name = text_arg(cx, &value),
            "arguments" => info.arguments = text_arg(cx, &value),
            "workingdirectory" => info.working_directory = text_arg(cx, &value),
            "useshellexecute" => info.use_shell_execute = to_bool(cx, &value),
            "redirectstandardinput" => info.redirect_input = to_bool(cx, &value),
            "redirectstandardoutput" => info.redirect_output = to_bool(cx, &value),
            "redirectstandarderror" => info.redirect_error = to_bool(cx, &value),
            "createnowindow" => info.create_no_window = to_bool(cx, &value),
            "verb" => info.verb = text_arg(cx, &value),
            "windowstyle" => {
                info.window_style =
                    crate::util::enum_arg(&value, crate::enums::WINDOW_STYLE).unwrap_or(0);
            }
            "argumentlist" => {
                info.argument_list = value_list(cx, &value)
                    .iter()
                    .map(|item| text_arg(cx, item))
                    .collect();
            }
            "standardoutputencoding"
            | "standarderrorencoding"
            | "standardinputencoding"
            | "username"
            | "password"
            | "domain"
            | "loaduserprofile"
            | "errordialog" => {}
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("FileName", "string FileName {get;set;}"),
                ("Arguments", "string Arguments {get;set;}"),
                (
                    "ArgumentList",
                    "System.Collections.ObjectModel.Collection[string] ArgumentList {get;}",
                ),
                ("WorkingDirectory", "string WorkingDirectory {get;set;}"),
                ("UseShellExecute", "bool UseShellExecute {get;set;}"),
                (
                    "RedirectStandardInput",
                    "bool RedirectStandardInput {get;set;}",
                ),
                (
                    "RedirectStandardOutput",
                    "bool RedirectStandardOutput {get;set;}",
                ),
                (
                    "RedirectStandardError",
                    "bool RedirectStandardError {get;set;}",
                ),
                ("CreateNoWindow", "bool CreateNoWindow {get;set;}"),
                ("Verb", "string Verb {get;set;}"),
                (
                    "WindowStyle",
                    "System.Diagnostics.ProcessWindowStyle WindowStyle {get;set;}",
                ),
                (
                    "Environment",
                    "System.Collections.Generic.IDictionary[string,string] Environment {get;}",
                ),
                (
                    "EnvironmentVariables",
                    "System.Collections.Specialized.StringDictionary EnvironmentVariables {get;}",
                ),
            ],
            false,
        )
    }
}

// ---------------------------------------------------------------------------
// Process
// ---------------------------------------------------------------------------

struct InputState {
    text: String,
    closed: bool,
}

type SharedInput = Arc<Mutex<InputState>>;

#[derive(Clone)]
struct Outcome {
    exit_code: i32,
    stdout: String,
    stderr: String,
    pid: i64,
    started: i64,
    finished: i64,
}

enum Mode {
    NotStarted,
    Pending,
    Finished(Outcome),
    Job { id: String, pid: i64, started: i64 },
}

struct ProcessState {
    info: Arc<Mutex<StartInfo>>,
    mode: Mode,
    input: SharedInput,
}

struct ProcessData(Mutex<ProcessState>);

/// Returns the current time in ticks.
fn now_ticks() -> i64 {
    let stamp = jiff::Timestamp::now();
    PsDateTime::from_unix(stamp.as_second(), 0).ticks
}

/// Runs the program described by the start information and returns its text output.
fn run_program_text(
    info: &StartInfo,
    cx: &mut dyn CallContext,
    stdin: Option<&str>,
    background: bool,
) -> String {
    let argv: Vec<String> = argv_of(info).iter().map(|a| nurt_string(a)).collect();
    let mut program = format!("run [{}]", argv.join(", "));
    let directory = if info.working_directory.is_empty() {
        cx.process_directory()
    } else {
        crate::util::fs_path(cx, &info.working_directory)
    };
    program.push_str(&format!(
        " cwd: {}",
        nurt_string(&directory.to_string_lossy())
    ));
    let entries = info.environment.entries();
    if !entries.is_empty() {
        let pairs: Vec<String> = entries
            .iter()
            .map(|(key, value)| {
                format!(
                    "{}: {}",
                    nurt_string(&text_of(cx, key)),
                    nurt_string(&text_of(cx, value))
                )
            })
            .collect();
        program.push_str(&format!(" env: {{{}}}", pairs.join(", ")));
    }
    if let Some(text) = stdin {
        program.push_str(&format!(" stdin: {}", nurt_string(text)));
    }
    if background {
        program.push_str(" background: true");
    } else {
        program.push_str(" wait: forever show: both max_bytes: 0 head: 2147483647 tail: 0");
    }
    program
}

/// Returns the text of the value.
fn text_of(cx: &mut dyn CallContext, value: &Value) -> String {
    text_arg(cx, value)
}

/// Returns the integer field of the record when it is present.
fn json_i64(record: &serde_json::Value, key: &str) -> Option<i64> {
    record.get(key).and_then(serde_json::Value::as_i64)
}

/// Returns the text field of the record when it is present.
fn json_text(record: &serde_json::Value, key: &str) -> Option<String> {
    record
        .get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

/// Converts the result of the gateway into the outcome of the process.
fn outcome_of(result: &GatewayResult) -> Outcome {
    let record = result.records.first();
    let exit_code = result
        .exit_code
        .or_else(|| {
            record
                .and_then(|r| json_i64(r, "exit_code"))
                .map(num_traits::AsPrimitive::<i32>::as_)
        })
        .unwrap_or(-1);
    let stdout = result
        .stdout
        .clone()
        .or_else(|| record.and_then(|r| json_text(r, "stdout")))
        .unwrap_or_default();
    let stderr = result
        .stderr
        .clone()
        .or_else(|| record.and_then(|r| json_text(r, "stderr")))
        .unwrap_or_default();
    let pid = record.and_then(|r| json_i64(r, "pid")).unwrap_or(0);
    let finished = now_ticks();
    Outcome {
        exit_code,
        stdout,
        stderr,
        pid,
        started: finished,
        finished,
    }
}

/// Builds the error that reports that starting a process needs the engine.
fn need_engine() -> RuntimeError {
    not_supported("Starting a process needs the Nurt engine; this session has none.")
}

/// Starts the process described by the state.
fn start_process(cx: &mut dyn CallContext, state: &ProcessData) -> Result<(), RuntimeError> {
    let mut guard = state.0.lock();
    if !matches!(guard.mode, Mode::NotStarted) {
        return Err(RuntimeError::invalid_operation(
            "Cannot start a process that has been started.",
        ));
    }
    let info = guard.info.lock().clone();
    if info.file_name.is_empty() {
        return Err(RuntimeError::invalid_operation(
            "Cannot start process because a file name has not been provided.",
        ));
    }
    if !info.verb.is_empty() && !info.verb.eq_ignore_ascii_case("open") {
        return Err(not_supported(
            "Process verbs other than 'open' are not supported.",
        ));
    }
    if info.redirect_input {
        guard.mode = Mode::Pending;
        return Ok(());
    }
    if info.redirect_output || info.redirect_error {
        let program = run_program_text(&info, cx, None, false);
        let Some(result) = run_gateway(cx, &program)? else {
            return Err(need_engine());
        };
        let mut outcome = outcome_of(&result);
        outcome.started = now_ticks();
        guard.mode = Mode::Finished(outcome);
        return Ok(());
    }
    let program = run_program_text(&info, cx, None, true);
    let Some(result) = run_gateway(cx, &program)? else {
        return Err(need_engine());
    };
    let record = result.records.first();
    let id = record.and_then(|r| json_text(r, "id")).unwrap_or_default();
    let pid = record.and_then(|r| json_i64(r, "pid")).unwrap_or(0);
    if id.is_empty() {
        let mut outcome = outcome_of(&result);
        outcome.started = now_ticks();
        guard.mode = Mode::Finished(outcome);
    } else {
        guard.mode = Mode::Job {
            id,
            pid,
            started: now_ticks(),
        };
    }
    Ok(())
}

/// Settles the pending result of the process.
fn settle_pending(cx: &mut dyn CallContext, state: &ProcessData) -> Result<(), RuntimeError> {
    let mut guard = state.0.lock();
    if !matches!(guard.mode, Mode::Pending) {
        return Ok(());
    }
    let info = guard.info.lock().clone();
    let text = guard.input.lock().text.clone();
    let program = run_program_text(&info, cx, Some(&text), false);
    let Some(result) = run_gateway(cx, &program)? else {
        return Err(need_engine());
    };
    let mut outcome = outcome_of(&result);
    outcome.started = now_ticks();
    guard.mode = Mode::Finished(outcome);
    Ok(())
}

/// Returns the state of the job, waiting up to the given number of seconds.
fn job_state(
    cx: &mut dyn CallContext,
    id: &str,
    wait_seconds: u64,
) -> Result<Option<serde_json::Value>, RuntimeError> {
    let program = format!(
        "jobs {} wait: {wait_seconds}s view: result",
        nurt_string(id)
    );
    Ok(run_gateway(cx, &program)?.and_then(|result| result.records.into_iter().next()))
}

/// Returns whether the job record describes a finished job.
fn job_finished(record: &serde_json::Value) -> bool {
    !matches!(
        json_text(record, "state").as_deref(),
        Some("running" | "suspended")
    )
}

/// Brings a process to its end when `wait_seconds` allows and returns the
/// outcome when it has one.
fn finish(
    cx: &mut dyn CallContext,
    state: &ProcessData,
    wait_seconds: u64,
) -> Result<Option<Outcome>, RuntimeError> {
    settle_pending(cx, state)?;
    let (id, pid, started) = {
        let guard = state.0.lock();
        match &guard.mode {
            Mode::Finished(outcome) => return Ok(Some(outcome.clone())),
            Mode::NotStarted | Mode::Pending => {
                return Err(RuntimeError::invalid_operation(
                    "No process is associated with this object.",
                ));
            }
            Mode::Job { id, pid, started } => (id.clone(), *pid, *started),
        }
    };
    if id.is_empty() {
        return Ok(None);
    }
    let Some(record) = job_state(cx, &id, wait_seconds)? else {
        return Err(need_engine());
    };
    if !job_finished(&record) {
        return Ok(None);
    }
    let outcome = Outcome {
        exit_code: json_i64(&record, "exit_code").map_or(-1, num_traits::AsPrimitive::<i32>::as_),
        stdout: json_text(&record, "stdout").unwrap_or_default(),
        stderr: json_text(&record, "stderr").unwrap_or_default(),
        pid,
        started,
        finished: now_ticks(),
    };
    state.0.lock().mode = Mode::Finished(outcome.clone());
    Ok(Some(outcome))
}

/// Builds the process value from the start information.
fn process_value(info: StartInfo) -> ValueResult {
    make(
        "System.Diagnostics.Process",
        ProcessData(Mutex::new(ProcessState {
            info: Arc::new(Mutex::new(info)),
            mode: Mode::NotStarted,
            input: Arc::new(Mutex::new(InputState {
                text: String::new(),
                closed: false,
            })),
        })),
    )
}

/// Returns the start information given in the arguments.
fn info_from_arg(cx: &mut dyn CallContext, args: &[Value]) -> Result<StartInfo, RuntimeError> {
    match args {
        [one] => match state_of::<StartInfoData>(one) {
            Some(data) => Ok(data.0.lock().clone()),
            None => Ok(fresh_info(text_arg(cx, one), String::new())),
        },
        [file, arguments] => Ok(fresh_info(text_arg(cx, file), text_arg(cx, arguments))),
        _ => Err(no_overload("Start", args.len())),
    }
}

/// Starts the process and returns its value.
fn started_process(cx: &mut dyn CallContext, info: StartInfo) -> ValueResult {
    let value = process_value(info)?;
    if let Some(data) = state_of::<ProcessData>(&value) {
        start_process(cx, data)?;
    }
    Ok(value)
}

/// Builds the process value from the listed record.
fn listed_process(record: &serde_json::Value) -> ValueResult {
    let name = json_text(record, "name").unwrap_or_default();
    let pid = json_i64(record, "pid").unwrap_or(0);
    let mut info = fresh_info(
        json_text(record, "executable").unwrap_or(name),
        String::new(),
    );
    info.use_shell_execute = false;
    let value = process_value(info)?;
    if let Some(data) = state_of::<ProcessData>(&value) {
        data.0.lock().mode = Mode::Job {
            id: String::new(),
            pid,
            started: 0,
        };
    }
    Ok(value)
}

/// Returns the records of the listed processes.
fn process_listing(cx: &mut dyn CallContext) -> Result<Vec<serde_json::Value>, RuntimeError> {
    match run_gateway(cx, "processes")? {
        Some(result) => Ok(result.records),
        None => Err(need_engine()),
    }
}

/// Returns the value of the current process.
fn current_process() -> ValueResult {
    let path = std::env::current_exe().unwrap_or_default();
    let mut info = fresh_info(path.to_string_lossy().into_owned(), String::new());
    info.use_shell_execute = false;
    let value = process_value(info)?;
    if let Some(data) = state_of::<ProcessData>(&value) {
        let mut guard = data.0.lock();
        guard.mode = Mode::Job {
            id: String::new(),
            pid: i64::from(std::process::id()),
            started: now_ticks(),
        };
    }
    Ok(value)
}

/// Returns the name of the process from its file name.
fn process_name(info: &StartInfo) -> String {
    let base = PathBuf::from(&info.file_name);
    base.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Converts the ticks into a local date and time value.
fn display_time(ticks: i64) -> Value {
    Value::DateTime(PsDateTime::new(
        crate::datefmt::utc_to_local(ticks),
        DateTimeKind::Local,
    ))
}

/// `System.Diagnostics.Process`.
pub(crate) struct ProcessModule;

impl Module for ProcessModule {
    /// Constructs the process object.
    fn construct(&self, ty: &BclType, args: &[Value], _cx: &mut dyn CallContext) -> ValueResult {
        if args.is_empty() {
            process_value(fresh_info(String::new(), String::new()))
        } else {
            Err(no_ctor(&ty.name))
        }
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("start", 1 | 2) => {
                let info = info_from_arg(cx, args)?;
                Ok(Some(started_process(cx, info)?))
            }
            ("getcurrentprocess", 0) => Ok(Some(current_process()?)),
            ("getprocessbyid", 1) => {
                let wanted = to_i64(cx, &arg(args, 0))?;
                let listing = process_listing(cx)?;
                match listing.iter().find(|r| json_i64(r, "pid") == Some(wanted)) {
                    Some(record) => Ok(Some(listed_process(record)?)),
                    None => Err(RuntimeError::argument(format!(
                        "Process with an Id of {wanted} is not running."
                    ))),
                }
            }
            ("getprocessesbyname" | "getprocesses", 0 | 1) => {
                let wanted = args.first().map(|v| text_arg(cx, v).to_lowercase());
                let listing = process_listing(cx)?;
                let mut items = Vec::new();
                for record in &listing {
                    let found = json_text(record, "name").unwrap_or_default();
                    let stem = found.strip_suffix(".exe").unwrap_or(&found).to_lowercase();
                    if wanted.as_ref().is_none_or(|w| *w == stem) {
                        items.push(listed_process(record)?);
                    }
                }
                Ok(Some(crate::util::typed_array(
                    cx,
                    "System.Diagnostics.Process",
                    items,
                )))
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let Some(state) = obj.data::<ProcessData>() else {
            return Ok(None);
        };
        match name {
            "startinfo" => {
                let shared = state.0.lock().info.clone();
                Ok(Some(make(
                    "System.Diagnostics.ProcessStartInfo",
                    StartInfoData(shared),
                )?))
            }
            "id" => {
                let guard = state.0.lock();
                match &guard.mode {
                    Mode::Finished(outcome) => Ok(Some(Value::Int32(
                        num_traits::AsPrimitive::<i32>::as_(outcome.pid),
                    ))),
                    Mode::Job { pid, .. } => Ok(Some(Value::Int32(
                        num_traits::AsPrimitive::<i32>::as_(*pid),
                    ))),
                    Mode::Pending => Ok(Some(Value::Int32(0))),
                    Mode::NotStarted => Err(RuntimeError::invalid_operation(
                        "No process is associated with this object.",
                    )),
                }
            }
            "processname" => {
                let info = state.0.lock().info.lock().clone();
                Ok(Some(Value::string(process_name(&info))))
            }
            "hasexited" => {
                let outcome = finish(cx, state, 0)?;
                Ok(Some(Value::Bool(outcome.is_some())))
            }
            "exitcode" => match finish(cx, state, 0)? {
                Some(outcome) => Ok(Some(Value::Int32(outcome.exit_code))),
                None => Err(RuntimeError::invalid_operation(
                    "The process must exit before getting the requested information.",
                )),
            },
            "starttime" | "exittime" => match finish(cx, state, 0)? {
                Some(outcome) => Ok(Some(display_time(if name == "starttime" {
                    outcome.started
                } else {
                    outcome.finished
                }))),
                None => {
                    let guard = state.0.lock();
                    match (&guard.mode, name) {
                        (Mode::Job { started, .. }, "starttime") => {
                            Ok(Some(display_time(*started)))
                        }
                        _ => Err(RuntimeError::invalid_operation(
                            "The process must exit before getting the requested information.",
                        )),
                    }
                }
            },
            "standardoutput" | "standarderror" => {
                let wanted_stream = {
                    let guard = state.0.lock();
                    if name == "standardoutput" {
                        guard.info.lock().redirect_output
                    } else {
                        guard.info.lock().redirect_error
                    }
                };
                if !wanted_stream {
                    return Err(RuntimeError::invalid_operation(
                        if name == "standardoutput" {
                            "StandardOutput has not been redirected."
                        } else {
                            "StandardError has not been redirected."
                        },
                    ));
                }
                let outcome = finish(cx, state, 86_400)?;
                let text = outcome
                    .map(|o| {
                        if name == "standardoutput" {
                            o.stdout
                        } else {
                            o.stderr
                        }
                    })
                    .unwrap_or_default();
                Ok(Some(reader_value(
                    "System.IO.StreamReader",
                    &text,
                    EncData::UTF8,
                    None,
                )?))
            }
            "standardinput" => {
                let (redirected, input) = {
                    let guard = state.0.lock();
                    (guard.info.lock().redirect_input, guard.input.clone())
                };
                if !redirected {
                    return Err(RuntimeError::invalid_operation(
                        "StandardInput has not been redirected.",
                    ));
                }
                Ok(Some(make(
                    "System.Diagnostics.ProcessInputWriter",
                    InputHandle { input },
                )?))
            }
            "machinename" => Ok(Some(Value::string("."))),
            "responding" => Ok(Some(Value::Bool(true))),
            _ => Ok(None),
        }
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(state) = obj.data::<ProcessData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("start", 0) => {
                start_process(cx, state)?;
                Ok(Some(Value::Bool(true)))
            }
            ("waitforexit", 0) => {
                finish(cx, state, 86_400)?;
                Ok(Some(Value::AutomationNull))
            }
            ("waitforexit", 1) => {
                let milliseconds = to_i32(cx, &arg(args, 0))?;
                let seconds = if milliseconds < 0 {
                    86_400
                } else {
                    u64::try_from(milliseconds).unwrap_or(0).div_ceil(1000)
                };
                let outcome = finish(cx, state, seconds)?;
                Ok(Some(Value::Bool(outcome.is_some())))
            }
            ("kill", 0 | 1) => {
                let id = {
                    let guard = state.0.lock();
                    match &guard.mode {
                        Mode::Job { id, .. } if !id.is_empty() => Some(id.clone()),
                        _ => None,
                    }
                };
                if let Some(job) = id {
                    run_gateway(cx, &format!("stop {} signal: kill", nurt_string(&job)))?;
                }
                Ok(Some(Value::AutomationNull))
            }
            ("close" | "dispose", 0) => Ok(Some(Value::AutomationNull)),
            ("refresh", 0) => Ok(Some(Value::AutomationNull)),
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "Start",
                    "System.Diagnostics.Process Start(System.Diagnostics.ProcessStartInfo startInfo)",
                ),
                (
                    "GetCurrentProcess",
                    "System.Diagnostics.Process GetCurrentProcess()",
                ),
                (
                    "GetProcessById",
                    "System.Diagnostics.Process GetProcessById(int processId)",
                ),
                (
                    "GetProcessesByName",
                    "System.Diagnostics.Process[] GetProcessesByName(string processName)",
                ),
                (
                    "GetProcesses",
                    "System.Diagnostics.Process[] GetProcesses()",
                ),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Start", "bool Start()"),
                ("WaitForExit", "void WaitForExit()"),
                ("Kill", "void Kill()"),
                ("Close", "void Close()"),
                ("Dispose", "void Dispose()"),
                ("Refresh", "void Refresh()"),
                ("Id", "int Id {get;}"),
                ("ProcessName", "string ProcessName {get;}"),
                ("HasExited", "bool HasExited {get;}"),
                ("ExitCode", "int ExitCode {get;}"),
                ("StartTime", "datetime StartTime {get;}"),
                ("ExitTime", "datetime ExitTime {get;}"),
                (
                    "StartInfo",
                    "System.Diagnostics.ProcessStartInfo StartInfo {get;set;}",
                ),
                (
                    "StandardOutput",
                    "System.IO.StreamReader StandardOutput {get;}",
                ),
                (
                    "StandardError",
                    "System.IO.StreamReader StandardError {get;}",
                ),
                (
                    "StandardInput",
                    "System.IO.StreamWriter StandardInput {get;}",
                ),
                ("MachineName", "string MachineName {get;}"),
            ],
            false,
        )
    }

    /// Sets the property with the name to the value.
    fn obj_set(
        &self,
        obj: &BclObject,
        name: &str,
        value: Value,
        _cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some(state) = obj.data::<ProcessData>() else {
            return Ok(false);
        };
        if name == "startinfo" {
            let Some(source) = state_of::<StartInfoData>(&value) else {
                return Err(arg_null("value"));
            };
            state.0.lock().info = source.0.clone();
            return Ok(true);
        }
        Ok(false)
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        match obj.data::<ProcessData>() {
            Some(state) => format!(
                "System.Diagnostics.Process ({})",
                process_name(&state.0.lock().info.lock())
            ),
            None => String::new(),
        }
    }
}

struct InputHandle {
    input: SharedInput,
}

/// The `StandardInput` writer of a process whose input is redirected: it
/// collects text until the process runs.
pub(crate) struct InputWriterModule;

impl Module for InputWriterModule {
    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(handle) = obj.data::<InputHandle>() else {
            return Ok(None);
        };
        let mut input = handle.input.lock();
        match (name, args.len()) {
            ("write", 1) => {
                if input.closed {
                    return Err(RuntimeError::new(
                        "System.ObjectDisposedException",
                        "Cannot write to a closed TextWriter.",
                    ));
                }
                let text = text_arg(cx, &arg(args, 0));
                input.text.push_str(&text);
                Ok(Some(Value::AutomationNull))
            }
            ("writeline", 0 | 1) => {
                if input.closed {
                    return Err(RuntimeError::new(
                        "System.ObjectDisposedException",
                        "Cannot write to a closed TextWriter.",
                    ));
                }
                if let Some(value) = args.first() {
                    let text = text_arg(cx, value);
                    input.text.push_str(&text);
                }
                input.text.push('\n');
                Ok(Some(Value::AutomationNull))
            }
            ("flush", 0) => Ok(Some(Value::AutomationNull)),
            ("close" | "dispose", 0) => {
                input.closed = true;
                Ok(Some(Value::AutomationNull))
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, _obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        Ok(match name {
            "autoflush" => Some(Value::Bool(true)),
            _ => None,
        })
    }

    /// Sets the property with the name to the value.
    fn obj_set(
        &self,
        _obj: &BclObject,
        name: &str,
        _value: Value,
        _cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        Ok(name == "autoflush")
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Write", "void Write(string value)"),
                ("WriteLine", "void WriteLine(string value)"),
                ("Flush", "void Flush()"),
                ("Close", "void Close()"),
                ("Dispose", "void Dispose()"),
                ("AutoFlush", "bool AutoFlush {get;set;}"),
            ],
            false,
        )
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
