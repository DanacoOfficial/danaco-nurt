// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::jobs
// Responsibility:   Background jobs, thread jobs and parallel execution.
// Dependencies:     std::thread, std::process, parking_lot
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Jobs.
//!
//! `Start-Job` runs the script in a child process of the current program,
//! started as `pwsh -NoProfile -NonInteractive -OutputFormat XML
//! -EncodedCommand …`; its CLIXML output is turned into objects by a
//! [`JobSerializer`], which the facade crate implements. `Start-ThreadJob`
//! and `ForEach-Object -Parallel` run script blocks on threads of this
//! process, each with its own interpreter that holds a copy of the variables
//! of the caller.

use std::any::Any;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use parking_lot::Mutex;

use crate::context::{CallContext, HostStream, PsHost};
use crate::error::{ErrorCategory, RuntimeError};
use crate::instance::NetInstance;
use crate::interp::{Flow, Interp, R, Scope};
use crate::lang_types::plain_type_direct;
use crate::types::{MemberInfo, TypeRef};
use crate::value::{ScriptBlockRef, ScriptBlockValue, Value, fold_case};

/// Converts the values of a job to the text the child process writes and
/// back; implemented by the facade with CLIXML.
pub trait JobSerializer: Send + Sync {
    /// The text of `values`.
    ///
    /// # Errors
    ///
    /// The error of the serializer.
    fn serialize(&self, values: &[Value]) -> Result<String, RuntimeError>;

    /// The values in `text`.
    ///
    /// # Errors
    ///
    /// The error of the deserializer.
    fn deserialize(&self, text: &str) -> Result<Vec<Value>, RuntimeError>;
}

/// State of a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JobState {
    Running,
    Completed,
    Failed,
    Stopped,
}

impl JobState {
    /// Returns the name of the state of the job.
    fn name(self) -> &'static str {
        match self {
            JobState::Running => "Running",
            JobState::Completed => "Completed",
            JobState::Failed => "Failed",
            JobState::Stopped => "Stopped",
        }
    }
}

/// What a job produced.
#[derive(Default)]
pub(crate) struct JobResult {
    pub(crate) output: Vec<Value>,
    pub(crate) errors: Vec<Value>,
    pub(crate) messages: Vec<(HostStream, String)>,
    pub(crate) delivered: usize,
    pub(crate) error_delivered: usize,
}

/// A job.
pub(crate) struct Job {
    pub(crate) id: i32,
    pub(crate) name: String,
    pub(crate) kind: &'static str,
    pub(crate) command: String,
    pub(crate) state: Mutex<JobState>,
    pub(crate) result: Mutex<JobResult>,
    child: Mutex<Option<Child>>,
    handle: Mutex<Option<std::thread::JoinHandle<()>>>,
    ty: TypeRef,
}

/// The jobs of a session.
#[derive(Default)]
pub(crate) struct JobTable {
    next_id: i32,
    pub(crate) jobs: Vec<Arc<Job>>,
}

impl JobTable {
    /// Allocates the next identifier of the job.
    fn allocate(&mut self) -> i32 {
        self.next_id += 1;
        self.next_id
    }
}

impl std::fmt::Debug for Job {
    /// Writes the debug form of the job to the formatter.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Job")
            .field("id", &self.id)
            .field("name", &self.name)
            .finish()
    }
}

/// The job value a script sees.
#[derive(Debug)]
pub(crate) struct JobInstance {
    pub(crate) job: Arc<Job>,
}

impl NetInstance for JobInstance {
    /// Returns the type of the job object.
    fn ps_type(&self) -> TypeRef {
        self.job.ty.clone()
    }

    /// Returns the object for downcasting.
    fn as_any(&self) -> &dyn Any {
        self
    }

    /// Returns the value of the property.
    fn get_property(
        &self,
        name: &str,
        _cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let job = &self.job;
        Ok(match name.to_ascii_lowercase().as_str() {
            "id" => Some(Value::Int32(job.id)),
            "name" => Some(Value::from(job.name.as_str())),
            "state" => Some(Value::from(job.state.lock().name())),
            "command" => Some(Value::from(job.command.as_str())),
            "psjobtypename" => Some(Value::from(job.kind)),
            "location" => Some(Value::from("localhost")),
            "hasmoredata" => {
                let result = job.result.lock();
                Some(Value::Bool(
                    result.delivered < result.output.len()
                        || result.error_delivered < result.errors.len(),
                ))
            }
            "output" => Some(Value::array(job.result.lock().output.clone())),
            "error" => Some(Value::array(job.result.lock().errors.clone())),
            "childjobs" => Some(Value::array(Vec::new())),
            _ => None,
        })
    }

    /// Invokes the method of the job object.
    fn invoke_method(
        &self,
        _name: &str,
        _args: &[Value],
        _cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        Ok(None)
    }

    /// Returns the members of the job object.
    fn members(&self) -> Vec<MemberInfo> {
        vec![
            MemberInfo::property("Command", "string Command {get;}"),
            MemberInfo::property("HasMoreData", "bool HasMoreData {get;}"),
            MemberInfo::property("Id", "int Id {get;}"),
            MemberInfo::property("Location", "string Location {get;}"),
            MemberInfo::property("Name", "string Name {get;set;}"),
            MemberInfo::property("PSJobTypeName", "string PSJobTypeName {get;}"),
            MemberInfo::property(
                "State",
                "System.Management.Automation.JobState State {get;}",
            ),
        ]
    }

    /// Returns the text of the job object.
    fn to_text(&self, _cx: &mut dyn CallContext) -> String {
        self.job.name.clone()
    }
}

/// A host that keeps what the child interpreter writes.
struct ForwardHost {
    log: Arc<Mutex<Vec<(HostStream, String)>>>,
    width: usize,
}

impl PsHost for ForwardHost {
    /// Returns the name of the host of the job.
    fn name(&self) -> &str {
        "ConsoleHost"
    }

    /// Records the text written to the stream.
    fn write(&mut self, stream: HostStream, text: &str) {
        self.log.lock().push((stream, text.to_owned()));
    }

    /// Returns none because the job host has no input.
    fn read_line(&mut self, _prompt: Option<&str>) -> Option<String> {
        None
    }

    /// Returns none because the job host has no input.
    fn read_line_secure(&mut self, _prompt: Option<&str>) -> Option<String> {
        None
    }

    /// Returns the width of the host.
    fn width(&self) -> usize {
        self.width
    }

    /// Returns false because the job host is not interactive.
    fn is_interactive(&self) -> bool {
        false
    }

    /// Returns false because the job host does not support ANSI sequences.
    fn supports_ansi(&self) -> bool {
        false
    }
}

/// Returns the text as a single quoted literal.
fn single_quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Writes a value as a PowerShell literal that gives back the value.
pub(crate) fn literal_of(ip: &mut Interp, value: &Value) -> String {
    match value {
        Value::Null | Value::AutomationNull => "$null".to_owned(),
        Value::Bool(flag) | Value::Switch(flag) => {
            if *flag { "$true" } else { "$false" }.to_owned()
        }
        Value::String(text) => single_quoted(text),
        Value::Array(array) => {
            let items: Vec<String> = array
                .to_vec()
                .iter()
                .map(|item| literal_of(ip, item))
                .collect();
            format!("@({})", items.join(","))
        }
        Value::Hashtable(table) => {
            let pairs: Vec<String> = table
                .entries()
                .iter()
                .map(|(key, entry)| {
                    let key_text = single_quoted(&ip.text_of(key));
                    format!("{key_text}={}", literal_of(ip, entry))
                })
                .collect();
            format!("@{{{}}}", pairs.join(";"))
        }
        other if other.is_numeric() => ip.text_of(other),
        other => single_quoted(&ip.text_of(other)),
    }
}

impl Interp {
    /// A copy of the interpreter for another thread: the same shared state,
    /// a copy of the visible variables and functions, a fresh stack.
    pub(crate) fn fork(&self, log: Arc<Mutex<Vec<(HostStream, String)>>>) -> Interp {
        let host: Box<dyn PsHost> = Box::new(ForwardHost {
            log,
            width: self.host.width(),
        });
        let environment: Vec<(String, String)> = self
            .env
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        let mut child =
            Interp::new_interp(self.shared.clone(), host, environment, self.fs_dir.clone());
        child.process_dir = self.process_dir.clone();
        child.location = self.location.clone();
        child.aliases = self.aliases.clone();
        child.drives = self.drives.clone();
        child.namespaces = self.namespaces.clone();
        child.module_state_scopes = self.module_state_scopes.clone();
        let global = child.global_scope();
        for scope in &self.scopes {
            let data = scope.data.read();
            for (key, variable) in &data.vars {
                if variable.options.constant {
                    continue;
                }
                let copy = crate::interp::Variable {
                    name: variable.name.clone(),
                    cell: crate::value::new_cell(variable.cell.read().clone()),
                    options: crate::interp::VarOptions::default(),
                    constraint: variable.constraint.clone(),
                    validators: variable.validators.clone(),
                    description: None,
                };
                global.data.write().vars.insert(key.clone(), copy);
            }
            for (key, function) in &data.funcs {
                global
                    .data
                    .write()
                    .funcs
                    .insert(key.clone(), function.clone());
            }
        }
        child
    }

    /// Starts a job that runs `block` on a thread of this process.
    pub(crate) fn start_thread_job(
        &mut self,
        block: &ScriptBlockRef,
        args: Vec<Value>,
        name: Option<String>,
    ) -> Value {
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut child = self.fork(log.clone());
        let command = crate::convert::script_block_text(block).trim().to_owned();
        let job = self.register_job("ThreadJob", name, command);
        let worker = job.clone();
        let block = block.clone();
        let handle = std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                let outcome = child.invoke_script_block_values(&block, None, args);
                finish_job(&worker, outcome, &log);
            });
        match handle {
            Ok(handle) => *job.handle.lock() = Some(handle),
            Err(error) => {
                *job.state.lock() = JobState::Failed;
                job.result
                    .lock()
                    .errors
                    .push(crate::errors::error_record_value(
                        &RuntimeError::runtime(format!("The job thread could not start: {error}")),
                        None,
                    ));
            }
        }
        Value::Instance(Arc::new(JobInstance { job }))
    }

    /// Registers the job of the kind with the name.
    fn register_job(
        &mut self,
        kind: &'static str,
        name: Option<String>,
        command: String,
    ) -> Arc<Job> {
        let mut table = self.shared.jobs.lock();
        let id = table.allocate();
        let job = Arc::new(Job {
            id,
            name: name.unwrap_or_else(|| format!("Job{id}")),
            kind,
            command,
            state: Mutex::new(JobState::Running),
            result: Mutex::new(JobResult::default()),
            child: Mutex::new(None),
            handle: Mutex::new(None),
            ty: plain_type_direct("System.Management.Automation.Job"),
        });
        table.jobs.push(job.clone());
        job
    }

    /// Starts `Start-Job`: runs `text` in a child process.
    pub(crate) fn start_text_job(&mut self, text: &str, name: Option<String>) -> R<Value> {
        self.start_process_job(text, Vec::new(), name)
    }

    /// Starts a job that runs `text` with the arguments in a child process.
    pub(crate) fn start_process_job(
        &mut self,
        text: &str,
        args: Vec<Value>,
        name: Option<String>,
    ) -> R<Value> {
        let mut script = String::new();
        let mut body = text.to_owned();
        let mut seen = std::collections::HashSet::new();
        let mut index = 0;
        let lower = body.to_ascii_lowercase();
        let mut replaced = String::new();
        while let Some(found) = lower[index..].find("$using:") {
            let start = index + found;
            replaced.push_str(&body[index..start]);
            let rest = &body[start + 7..];
            let length = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .map(char::len_utf8)
                .sum::<usize>();
            let variable = &rest[..length];
            if seen.insert(fold_case(variable))
                && let Some(value) = self.lookup_var(variable)
            {
                script.push_str(&format!("${variable} = {};\n", literal_of(self, &value)));
            }
            replaced.push('$');
            replaced.push_str(variable);
            index = start + 7 + length;
        }
        replaced.push_str(&body[index..]);
        body = replaced;
        let rendered: Vec<String> = args.iter().map(|arg| literal_of(self, arg)).collect();
        script.push_str(&format!("& {{ {body} }} {}", rendered.join(" ")));
        let encoded = encode_command(&script);
        let executable = std::env::current_exe().map_err(|error| {
            Flow::from(RuntimeError::runtime(format!(
                "The program path is not known: {error}"
            )))
        })?;
        let mut command = Command::new(executable);
        command
            .arg("-NoProfile")
            .arg("-NonInteractive")
            .arg("-OutputFormat")
            .arg("XML")
            .arg("-EncodedCommand")
            .arg(encoded)
            .current_dir(&self.fs_dir)
            .env_clear()
            .envs(self.env.iter())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|error| {
            Flow::from(
                RuntimeError::new(
                    "System.Management.Automation.RuntimeException",
                    format!("The job process could not start: {error}"),
                )
                .with_id("JobProcessFailed")
                .with_category(ErrorCategory::ResourceUnavailable),
            )
        })?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let job = self.register_job("BackgroundJob", name, text.trim().to_owned());
        *job.child.lock() = Some(child);
        let worker = job.clone();
        let serializer = self.shared.serializer.clone();
        let handle = std::thread::spawn(move || {
            let mut out_text = String::new();
            if let Some(mut stdout) = stdout {
                let mut bytes = Vec::new();
                stdout.read_to_end(&mut bytes).ok();
                out_text = String::from_utf8_lossy(&bytes).into_owned();
            }
            let mut err_text = String::new();
            if let Some(mut stderr) = stderr {
                let mut bytes = Vec::new();
                stderr.read_to_end(&mut bytes).ok();
                err_text = String::from_utf8_lossy(&bytes).into_owned();
            }
            let code = {
                let mut child = worker.child.lock();
                match child.as_mut() {
                    Some(process) => process.wait().ok().and_then(|status| status.code()),
                    None => None,
                }
            };
            let values: Vec<Value> = match &serializer {
                Some(serializer) => match serializer.deserialize(&out_text) {
                    Ok(items) => items,
                    Err(_) => out_text.lines().map(Value::from).collect(),
                },
                None => out_text.lines().map(Value::from).collect(),
            };
            let mut result = worker.result.lock();
            result.output = values;
            for line in err_text.lines().filter(|line| !line.trim().is_empty()) {
                result.errors.push(crate::errors::error_record_value(
                    &RuntimeError::runtime(line),
                    None,
                ));
            }
            drop(result);
            let mut state = worker.state.lock();
            if *state == JobState::Running {
                *state = if code == Some(0) {
                    JobState::Completed
                } else {
                    JobState::Failed
                };
            }
        });
        *job.handle.lock() = Some(handle);
        Ok(Value::Instance(Arc::new(JobInstance { job })))
    }

    /// The jobs a `-Job`, `-Id` or `-Name` selects.
    pub(crate) fn select_jobs(
        &mut self,
        values: &[Value],
        ids: &[Value],
        names: &[Value],
    ) -> Vec<Arc<Job>> {
        let table = self.shared.jobs.lock();
        let mut chosen: Vec<Arc<Job>> = Vec::new();
        let all = values.is_empty() && ids.is_empty() && names.is_empty();
        for job in &table.jobs {
            let by_value = values.iter().any(|value| match value {
                Value::Instance(instance) => instance
                    .as_any()
                    .downcast_ref::<JobInstance>()
                    .is_some_and(|candidate| candidate.job.id == job.id),
                other => crate::convert::int_of(other) == Some(i128::from(job.id)),
            });
            let by_id = ids
                .iter()
                .any(|id| crate::convert::int_of(id) == Some(i128::from(job.id)));
            let by_name = names.iter().any(|name| match name {
                Value::String(text) => crate::operators::wildcard_match(text, &job.name, true),
                _ => false,
            });
            if all || by_value || by_id || by_name {
                chosen.push(job.clone());
            }
        }
        chosen
    }

    /// Waits until the job leaves the running state.
    pub(crate) fn wait_job(&mut self, job: &Arc<Job>, timeout_ms: Option<u64>) -> bool {
        let start = std::time::Instant::now();
        loop {
            if *job.state.lock() != JobState::Running {
                let handle = job.handle.lock().take();
                if let Some(handle) = handle {
                    handle.join().ok();
                }
                return true;
            }
            if let Some(limit) = timeout_ms
                && num_traits::AsPrimitive::<u64>::as_(start.elapsed().as_millis()) >= limit
            {
                return false;
            }
            if self.shared.stop.load(Ordering::Relaxed) {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// Stops a job.
    pub(crate) fn stop_job(&mut self, job: &Arc<Job>) {
        {
            let mut state = job.state.lock();
            if *state == JobState::Running {
                *state = JobState::Stopped;
            }
        }
        if let Some(child) = job.child.lock().as_mut() {
            child.kill().ok();
        }
    }

    /// Removes a job from the table.
    pub(crate) fn remove_job(&mut self, job: &Arc<Job>) {
        self.shared
            .jobs
            .lock()
            .jobs
            .retain(|candidate| candidate.id != job.id);
    }

    /// Runs `block` once per item on up to `throttle` threads; returns the
    /// outputs in the order of the items.
    pub(crate) fn run_parallel(
        &mut self,
        block: &ScriptBlockRef,
        items: Vec<Value>,
        throttle: usize,
    ) -> R<Vec<Value>> {
        let throttle = throttle.max(1);
        let total = items.len();
        let results: Arc<Mutex<Vec<Option<R<Vec<Value>>>>>> =
            Arc::new(Mutex::new((0..total).map(|_| None).collect()));
        let logs: Arc<Mutex<Vec<(HostStream, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let queue = Arc::new(Mutex::new(
            items.into_iter().enumerate().collect::<Vec<_>>(),
        ));
        let mut forks: Vec<Interp> = Vec::new();
        for _ in 0..throttle.min(total) {
            forks.push(self.fork(logs.clone()));
        }
        std::thread::scope(|scope| {
            for mut child in forks {
                let queue = queue.clone();
                let results = results.clone();
                let block = block.clone();
                let builder = std::thread::Builder::new().stack_size(64 * 1024 * 1024);
                builder
                    .spawn_scoped(scope, move || {
                        loop {
                            let next = {
                                let mut guard = queue.lock();
                                if guard.is_empty() {
                                    None
                                } else {
                                    Some(guard.remove(0))
                                }
                            };
                            let Some((index, item)) = next else { break };
                            let outcome =
                                child.invoke_script_block_values(&block, Some(item), Vec::new());
                            if let Some(slot) = results.lock().get_mut(index) {
                                *slot = Some(outcome);
                            }
                        }
                    })
                    .ok();
            }
        });
        for (stream, text) in logs.lock().drain(..) {
            self.host.write(stream, &text);
        }
        let mut output = Vec::new();
        let outcomes = std::mem::take(&mut *results.lock());
        for outcome in outcomes.into_iter().flatten() {
            output.extend(outcome?);
        }
        Ok(output)
    }
}

/// Finishes the job with the outcome and the log.
fn finish_job(job: &Arc<Job>, outcome: R<Vec<Value>>, log: &Arc<Mutex<Vec<(HostStream, String)>>>) {
    let mut result = job.result.lock();
    result.messages.extend(log.lock().drain(..));
    let state = match outcome {
        Ok(values) => {
            result.output = values;
            JobState::Completed
        }
        Err(flow) => {
            let error = flow.into_error();
            result
                .errors
                .push(crate::errors::error_record_value(&error, None));
            JobState::Failed
        }
    };
    drop(result);
    let mut current = job.state.lock();
    if *current == JobState::Running {
        *current = state;
    }
}

/// `-EncodedCommand`: the text as UTF-16LE in Base64.
pub(crate) fn encode_command(text: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let sextet = |triple: u32, shift: u32| {
        char::from(
            TABLE
                .get(((triple >> shift) & 63) as usize)
                .copied()
                .unwrap_or(b'='),
        )
    };
    let mut bytes = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk.first().copied().unwrap_or(0));
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let triple = (b0 << 16) | (b1 << 8) | b2;
        encoded.push(sextet(triple, 18));
        encoded.push(sextet(triple, 12));
        encoded.push(if chunk.len() > 1 {
            sextet(triple, 6)
        } else {
            '='
        });
        encoded.push(if chunk.len() > 2 {
            sextet(triple, 0)
        } else {
            '='
        });
    }
    encoded
}

/// A script block value built from text, for jobs.
pub(crate) fn block_from_text(ip: &mut Interp, text: &str) -> Result<ScriptBlockRef, RuntimeError> {
    let value = ip.script_block_from_text(text)?;
    match value {
        Value::ScriptBlock(block) => Ok(block),
        _ => Err(RuntimeError::runtime("The text is not a script block.")),
    }
}

/// The scope a job's interpreter starts from.
pub(crate) fn fresh_scope() -> Scope {
    Scope::new(false)
}

/// Whether the script block value is bound to a block.
pub(crate) fn is_block(value: &ScriptBlockValue) -> bool {
    !value.ast.span.is_empty()
}

#[cfg(test)]
mod tests {
    use super::encode_command;

    /// Covers the case: encoded command is utf16 base64.
    #[test]
    fn encoded_command_is_utf16_base64() {
        assert_eq!(encode_command("a"), "YQA=");
        assert_eq!(encode_command("Hi"), "SABpAA==");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
