// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::native
// Responsibility:   Invocation of native programs from a pipeline.
// Dependencies:     std::process
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Native programs.
//!
//! A program found on `PATH` (or named by a path) runs as a child process
//! with the environment of the session. Its standard output becomes strings
//! in the pipeline, one per line; between two programs and into a file the
//! bytes pass unchanged. Standard error lines become error records, shown as
//! plain text unless the stream is redirected. The exit code goes to
//! `$LASTEXITCODE` and decides `$?`.

use std::any::Any;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;

use crate::binder::Arg;
use crate::context::CallContext;
use crate::error::{ErrorCategory, RuntimeError};
use crate::exec::StageRun;
use crate::instance::NetInstance;
use crate::interp::{Flow, Interp, R, Sink};
use crate::lang_types::plain_type_direct;
use crate::streams::Stream;
use crate::types::TypeRef;
use crate::value::Value;

/// The bytes a program wrote, passed unchanged to the next program or to a
/// file.
#[derive(Debug)]
pub(crate) struct NativeBytes {
    pub(crate) data: Vec<u8>,
    ty: TypeRef,
}

impl NativeBytes {
    /// Builds the value that holds the bytes of the native output.
    pub(crate) fn value(data: Vec<u8>) -> Value {
        Value::Instance(Arc::new(NativeBytes {
            data,
            ty: plain_type_direct("System.Byte[]"),
        }))
    }
}

impl NetInstance for NativeBytes {
    /// Returns the type of the object.
    fn ps_type(&self) -> TypeRef {
        self.ty.clone()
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
        Ok(match name.to_ascii_lowercase().as_str() {
            "length" | "count" => Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                self.data.len(),
            ))),
            _ => None,
        })
    }

    /// Invokes the method of the object.
    fn invoke_method(
        &self,
        _name: &str,
        _args: &[Value],
        _cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        Ok(None)
    }

    /// Returns the bytes as text.
    fn to_text(&self, _cx: &mut dyn CallContext) -> String {
        String::from_utf8_lossy(&self.data).into_owned()
    }
}

/// The bytes of a [`NativeBytes`] value.
pub(crate) fn native_bytes_of(value: &Value) -> Option<Vec<u8>> {
    if let Value::Instance(instance) = value
        && let Some(bytes) = instance.as_any().downcast_ref::<NativeBytes>()
    {
        return Some(bytes.data.clone());
    }
    None
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PassingMode {
    Standard,
    Windows,
    Legacy,
}

/// A native program as a pipeline stage.
pub(crate) struct NativeStage {
    path: PathBuf,
    display: String,
    args: Vec<String>,
    expecting_input: bool,
    raw_output: bool,
    #[cfg_attr(
        not(windows),
        expect(
            dead_code,
            reason = "only the Windows launch path reads the passing mode"
        )
    )]
    mode: PassingMode,
    directory: PathBuf,
    environment: Vec<(String, String)>,
    input: Vec<u8>,
    child: Option<Child>,
}

#[cfg_attr(
    not(windows),
    expect(
        dead_code,
        reason = "only the Windows launch path quotes a legacy command line"
    )
)]
/// Quotes the argument for the legacy command line.
fn quote_legacy(argument: &str) -> String {
    if argument.is_empty() {
        return "\"\"".to_owned();
    }
    if argument.contains(' ') || argument.contains('\t') {
        if argument.starts_with('"') && argument.ends_with('"') && argument.len() >= 2 {
            return argument.to_owned();
        }
        return format!("\"{argument}\"");
    }
    argument.to_owned()
}

/// Returns whether the path is a command script.
fn is_cmd_script(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    [".bat", ".cmd", ".js", ".vbs", ".wsf"]
        .iter()
        .any(|ext| name.ends_with(ext))
        || ["cmd.exe", "cscript.exe", "wscript.exe", "msiexec.exe"].contains(&name.as_str())
}

impl Interp {
    /// Converts the evaluated arguments to the argument strings of a
    /// program.
    fn native_arguments(&mut self, args: Vec<Arg>) -> Vec<String> {
        let mut result = Vec::new();
        for arg in args {
            match arg {
                Arg::Param { raw, value, .. } => match value {
                    Some(value) => {
                        let text = self.text_of(&value);
                        result.push(format!("{raw}:{text}"));
                    }
                    None => result.push(raw),
                },
                Arg::Value(value) => match &value {
                    Value::Array(array) => {
                        for item in array.to_vec() {
                            result.push(self.text_of(&item));
                        }
                    }
                    Value::Null | Value::AutomationNull => result.push(String::new()),
                    Value::Bool(flag) | Value::Switch(flag) => {
                        result.push(if *flag { "True" } else { "False" }.to_owned());
                    }
                    other => result.push(self.text_of(other)),
                },
            }
        }
        result
    }

    /// Builds the stage that runs a program.
    pub(crate) fn native_stage(
        &mut self,
        path: &Path,
        name: &str,
        args: Vec<Arg>,
        _last: bool,
        expecting_input: bool,
    ) -> R<Box<dyn StageRun>> {
        let mut arguments = self.native_arguments(args);
        let verbatim = arguments.first().is_some_and(|first| first == "--%");
        if verbatim {
            arguments.remove(0);
        }
        let mode_text = self.preference(
            "PSNativeCommandArgumentPassing",
            if self.shared.platform == crate::context::Platform::Windows {
                "Windows"
            } else {
                "Standard"
            },
        );
        let mode = match mode_text.to_ascii_lowercase().as_str() {
            "legacy" => PassingMode::Legacy,
            "windows" => PassingMode::Windows,
            _ => PassingMode::Standard,
        };
        let effective = if mode == PassingMode::Windows && is_cmd_script(path) {
            PassingMode::Legacy
        } else {
            mode
        };
        if effective == PassingMode::Legacy || verbatim {
            arguments.retain(|argument| !argument.is_empty());
        }
        Ok(Box::new(NativeStage {
            path: path.to_path_buf(),
            display: name.to_owned(),
            args: arguments,
            expecting_input,
            raw_output: false,
            mode: if verbatim {
                PassingMode::Legacy
            } else {
                effective
            },
            directory: self.fs_dir.clone(),
            environment: self
                .env
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
            input: Vec::new(),
            child: None,
        }))
    }
}

/// Builds the error for the command that failed to start.
fn spawn_error(display: &str, error: &std::io::Error) -> RuntimeError {
    let (kind, id, category) = match error.kind() {
        std::io::ErrorKind::PermissionDenied => (
            "System.Management.Automation.ApplicationFailedException",
            "NativeCommandFailed",
            ErrorCategory::PermissionDenied,
        ),
        _ => (
            "System.Management.Automation.ApplicationFailedException",
            "NativeCommandFailed",
            ErrorCategory::ResourceUnavailable,
        ),
    };
    RuntimeError::new(kind, format!("Program '{display}' failed to run: {error}"))
        .with_id(id)
        .with_category(category)
}

impl NativeStage {
    /// Builds the command of the native program.
    fn command(&self) -> Command {
        let mut command = Command::new(&self.path);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            if self.mode == PassingMode::Legacy {
                let line: Vec<String> = self.args.iter().map(|a| quote_legacy(a)).collect();
                command.raw_arg(line.join(" "));
            } else {
                command.args(&self.args);
            }
        }
        #[cfg(not(windows))]
        {
            command.args(&self.args);
        }
        command.current_dir(&self.directory);
        command.env_clear();
        command.envs(self.environment.iter().map(|(k, v)| (k, v)));
        command
    }

    /// Runs the native program and passes the output on.
    fn run(&mut self, ip: &mut Interp, out: &mut dyn Sink, with_input: bool) -> R<()> {
        let mut command = self.command();
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        if with_input {
            command.stdin(Stdio::piped());
        } else {
            command.stdin(Stdio::null());
        }
        let mut child = command
            .spawn()
            .map_err(|error| Flow::from(spawn_error(&self.display, &error)))?;
        if with_input && let Some(mut stdin) = child.stdin.take() {
            let data = std::mem::take(&mut self.input);
            std::thread::spawn(move || {
                stdin.write_all(&data).ok();
            });
        }
        let stderr_reader = child.stderr.take().map(|mut stderr| {
            std::thread::spawn(move || {
                let mut collected = Vec::new();
                stderr.read_to_end(&mut collected).ok();
                collected
            })
        });
        let stdout = child.stdout.take();
        self.child = Some(child);
        let mut stopped: Option<Flow> = None;
        if let Some(stdout) = stdout {
            let mut reader = BufReader::new(stdout);
            if self.raw_output {
                let mut data = Vec::new();
                reader.read_to_end(&mut data).ok();
                if let Err(flow) = out.emit(ip, NativeBytes::value(data)) {
                    stopped = Some(flow);
                }
            } else {
                let mut buffer = Vec::new();
                loop {
                    buffer.clear();
                    match reader.read_until(b'\n', &mut buffer) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            while matches!(buffer.last(), Some(b'\n' | b'\r')) {
                                buffer.pop();
                            }
                            let line = String::from_utf8_lossy(&buffer).into_owned();
                            if let Err(flow) = out.emit(ip, Value::from(line)) {
                                stopped = Some(flow);
                                break;
                            }
                        }
                    }
                }
            }
        }
        if stopped.is_some()
            && let Some(child) = self.child.as_mut()
        {
            child.kill().ok();
        }
        let status = match self.child.as_mut() {
            Some(child) => child.wait().ok(),
            None => None,
        };
        self.child = None;
        let stderr_bytes = match stderr_reader {
            Some(handle) => handle.join().unwrap_or_default(),
            None => Vec::new(),
        };
        let stderr_text = String::from_utf8_lossy(&stderr_bytes).into_owned();
        for line in stderr_text.lines() {
            let mut error = RuntimeError::new("System.Management.Automation.RemoteException", line)
                .with_id("NativeCommandError")
                .with_category(ErrorCategory::FromStdErr);
            error.target = Some(Value::from(self.display.as_str()));
            let record = crate::errors::error_record_value(&error, Some(&self.display));
            ip.write_stream(Stream::Error, record);
        }
        if let Some(flow) = stopped {
            return Err(flow);
        }
        let code = status.and_then(|s| s.code()).unwrap_or(-1);
        ip.set_global(
            "LASTEXITCODE",
            Value::Int32(code),
            crate::interp::VarOptions::default(),
        );
        ip.last_ok = code == 0;
        if code != 0 {
            ip.failures += 1;
        }
        if code != 0 && ip.flag_preference("PSNativeCommandUseErrorActionPreference") {
            let error = RuntimeError::new(
                "System.Management.Automation.RemoteException",
                format!(
                    "Program \"{}\" ended with non-zero exit code: {code}.",
                    self.display
                ),
            )
            .with_id("ProgramExitedWithNonZeroCode")
            .with_category(ErrorCategory::NotSpecified);
            ip.report_error(error, Some(&self.display))?;
        }
        Ok(())
    }
}

impl StageRun for NativeStage {
    /// Begins the stage, which has no effect.
    fn begin(&mut self, _ip: &mut Interp, _out: &mut dyn Sink) -> R<()> {
        Ok(())
    }

    /// Writes the item to the input of the program.
    fn process(&mut self, ip: &mut Interp, item: Value, _out: &mut dyn Sink) -> R<()> {
        if let Some(bytes) = native_bytes_of(&item) {
            self.input.extend(bytes);
            return Ok(());
        }
        let text = ip.text_of(&item);
        self.input.extend(text.as_bytes());
        self.input.push(b'\n');
        Ok(())
    }

    /// Runs the program as the source of the pipeline.
    fn source(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()> {
        self.run(ip, out, false)
    }

    /// Ends the stage and waits for the program.
    fn end(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()> {
        if self.expecting_input {
            self.run(ip, out, true)
        } else {
            Ok(())
        }
    }

    /// Kills the program.
    fn abort(&mut self, _ip: &mut Interp) {
        if let Some(child) = self.child.as_mut() {
            child.kill().ok();
        }
    }

    /// Returns true because the program reads raw input.
    fn wants_raw_input(&self) -> bool {
        true
    }

    /// Sets the raw output mode.
    fn set_raw_output(&mut self, raw: bool) {
        self.raw_output = raw;
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
