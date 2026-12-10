// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::session
// Responsibility:   The public session: construction, running scripts, output and exit codes.
// Dependencies:     nurt_ps_syntax, indexmap, parking_lot
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The PowerShell session.
//!
//! [`Session`] is what the facade crate uses: it owns the state of one
//! runspace, runs parsed scripts and text, shows the output through the host
//! and keeps the exit code. Execution happens on a thread with a large stack
//! because the interpreter recurses once per call of a script function.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64};

use indexmap::IndexMap;
use nurt_ps_syntax::ParsedScript;
use nurt_ps_syntax::ast::UsingStatementKind;
use parking_lot::Mutex;

use crate::binder::Arg;
use crate::cmdlet::PsLocation;
use crate::context::{HostStream, Platform, PsHost};
use crate::error::RuntimeError;
use crate::errors::concise_view;
use crate::gateway::SystemGateway;
use crate::interp::{Collect, Flow, Frame, Interp, R, Scope, Shared, Sink, VarOptions};
use crate::jobs::{JobSerializer, JobTable};
use crate::lang_types::LanguageTypes;
use crate::module::ModuleLoader;
use crate::psobject::PsObject;
use crate::registry::CommandRegistry;
use crate::types::TypeRegistry;
use crate::value::{PsHashtable, ScriptBlockValue, SessionStateId, Value};

/// Stack size of the thread that runs scripts.
const STACK_SIZE: usize = 256 * 1024 * 1024;

/// Everything a session is built from.
pub struct SessionOptions {
    /// The types: the registry holds the providers of `nurt-ps-bcl`; the
    /// session adds the types of the language after them.
    pub types: Arc<TypeRegistry>,
    /// The cmdlets; the session adds those of [`crate::corelib::register_core`].
    pub commands: CommandRegistry,
    /// The host user interface.
    pub host: Box<dyn PsHost>,
    /// Executor of system changes.
    pub gateway: Option<Arc<dyn SystemGateway>>,
    /// The system.
    pub platform: Platform,
    /// Finder of modules.
    pub module_loader: Option<Arc<dyn ModuleLoader>>,
    /// Serializer of job results.
    pub serializer: Option<Arc<dyn JobSerializer>>,
    /// Environment of the session; the environment of the process when
    /// `None`.
    pub environment: Option<Vec<(String, String)>>,
    /// Initial location; the current directory of the process when `None`.
    pub location: Option<PathBuf>,
}

impl SessionOptions {
    /// Options with an empty registry of types and commands, the host and
    /// the platform this program was built for.
    #[must_use]
    pub fn new(host: Box<dyn PsHost>) -> Self {
        SessionOptions {
            types: Arc::new(TypeRegistry::new()),
            commands: CommandRegistry::new(),
            host,
            gateway: None,
            platform: Platform::current(),
            module_loader: None,
            serializer: None,
            environment: None,
            location: None,
        }
    }
}

/// A host that keeps what is written, for tests and for embedding.
#[derive(Clone, Debug, Default)]
pub struct BufferHost {
    /// Text of the output stream.
    pub output: Arc<Mutex<String>>,
    /// Text of the error and the other streams, in order.
    pub other: Arc<Mutex<String>>,
    /// Lines to answer `Read-Host` with, in order.
    pub input: Arc<Mutex<Vec<String>>>,
}

impl BufferHost {
    /// A host with empty buffers.
    #[must_use]
    pub fn new() -> Self {
        BufferHost::default()
    }

    /// The text written to the output stream so far.
    #[must_use]
    pub fn output_text(&self) -> String {
        self.output.lock().clone()
    }

    /// The text written to the other streams so far.
    #[must_use]
    pub fn other_text(&self) -> String {
        self.other.lock().clone()
    }
}

impl PsHost for BufferHost {
    /// Returns the name of the host.
    fn name(&self) -> &str {
        "ConsoleHost"
    }

    /// Writes the text to the stream of the host.
    fn write(&mut self, stream: HostStream, text: &str) {
        match stream {
            HostStream::Output | HostStream::Information => self.output.lock().push_str(text),
            _ => self.other.lock().push_str(text),
        }
    }

    /// Returns the next line of the input.
    fn read_line(&mut self, _prompt: Option<&str>) -> Option<String> {
        let mut input = self.input.lock();
        if input.is_empty() {
            None
        } else {
            Some(input.remove(0))
        }
    }

    /// Returns the next line of the input as a secure line.
    fn read_line_secure(&mut self, prompt: Option<&str>) -> Option<String> {
        self.read_line(prompt)
    }

    /// Returns the width of the host.
    fn width(&self) -> usize {
        120
    }

    /// Returns false because the host is not interactive.
    fn is_interactive(&self) -> bool {
        false
    }

    /// Returns false because the host does not support ANSI sequences.
    fn supports_ansi(&self) -> bool {
        false
    }
}

/// The sink of the top level of a script: objects are shown through the
/// host as they arrive.
struct DisplaySink;

impl Sink for DisplaySink {
    /// Displays the emitted value.
    fn emit(&mut self, ip: &mut Interp, value: Value) -> R<()> {
        ip.display_object(value);
        Ok(())
    }
}

/// A PowerShell session.
pub struct Session {
    ip: Interp,
    terminating: bool,
}

/// Builds the table of the version of the language.
fn make_version_table(platform: Platform) -> Value {
    let table = PsHashtable::new(true);
    table.insert(Value::from("PSVersion"), Value::from("7.5.0"));
    table.insert(Value::from("PSEdition"), Value::from("Core"));
    table.insert(Value::from("GitCommitId"), Value::from("7.5.0"));
    table.insert(
        Value::from("OS"),
        Value::from(format!("Danaco Nurt on {}", platform.name())),
    );
    table.insert(Value::from("Platform"), Value::from(platform.ps_platform()));
    table.insert(
        Value::from("PSCompatibleVersions"),
        Value::array(vec![
            Value::from("1.0"),
            Value::from("2.0"),
            Value::from("3.0"),
            Value::from("4.0"),
            Value::from("5.0"),
            Value::from("5.1"),
            Value::from("6.0"),
            Value::from("7.0"),
        ]),
    );
    table.insert(Value::from("PSRemotingProtocolVersion"), Value::from("2.3"));
    table.insert(Value::from("SerializationVersion"), Value::from("1.1.0.1"));
    table.insert(Value::from("WSManStackVersion"), Value::from("3.0"));
    table.insert(
        Value::from("Nurt"),
        Value::from("Danaco Nurt 0.1.6 (PowerShell 7.5 compatible)"),
    );
    Value::Hashtable(table)
}

/// Builds the object of the host.
fn make_host_object(name: &str) -> Value {
    let host = PsObject::custom();
    host.set_note("Name", Value::from(name));
    host.set_note("Version", Value::from("7.5.0"));
    let ui = PsObject::custom();
    let raw = PsObject::custom();
    let window = PsObject::custom();
    window.set_note("WindowTitle", Value::from("Danaco Nurt"));
    raw.set_note("WindowSize", Value::Null);
    ui.set_note("RawUI", Value::Object(Arc::new(raw)));
    host.set_note("UI", Value::Object(Arc::new(ui)));
    host.set_note("PrivateData", Value::Null);
    host.set_note(
        "InstanceId",
        Value::from("00000000-0000-0000-0000-000000000000"),
    );
    host.set_note("CurrentCulture", Value::from("en-US"));
    host.set_note("CurrentUICulture", Value::from("en-US"));
    Value::Object(Arc::new(host))
}

impl Interp {
    /// Creates the interpreter of the session.
    pub(crate) fn new_interp(
        shared: Arc<Shared>,
        host: Box<dyn PsHost>,
        environment: Vec<(String, String)>,
        location: PathBuf,
    ) -> Interp {
        let platform = shared.platform;
        let global = Scope::new(false);
        let mut interp = Interp {
            shared,
            host,
            scopes: vec![global],
            frames: vec![Frame::new(Arc::from(""), None, "")],
            spare_frame: Frame::new(Arc::from(""), None, ""),
            aliases: IndexMap::new(),
            drives: Interp::initial_drives(platform),
            location: PsLocation {
                drive: if platform == Platform::Windows {
                    String::new()
                } else {
                    "/".to_owned()
                },
                provider: "FileSystem".to_owned(),
                path: location.to_string_lossy().into_owned(),
            },
            fs_dir: location.clone(),
            process_dir: location,
            stacks: HashMap::new(),
            env: environment.into_iter().collect(),
            last_ok: true,
            failures: 0,
            exit_code: None,
            redirects: Vec::new(),
            namespaces: Vec::new(),
            depth: 0,
            current_pipeline: 0,
            module_state_scopes: HashMap::new(),
            stop_marks: HashMap::new(),
            meta_cache: HashMap::new(),
            error_log: Vec::new(),
            export_requests: Vec::new(),
            display_pending: Vec::new(),
            dsc: None,
            dsc_applied: Vec::new(),
        };
        interp.init_variables();
        interp
    }

    /// Initializes the variables of the session.
    fn init_variables(&mut self) {
        self.init_variables_psversiontable();
        self.init_variables_profile();
    }

    /// Performs the step of `init_variables` that covers `PSVersionTable`.
    fn init_variables_psversiontable(&mut self) {
        let platform = self.shared.platform;
        let constant = VarOptions {
            constant: true,
            all_scope: true,
            ..VarOptions::default()
        };
        let read_only = VarOptions {
            read_only: true,
            ..VarOptions::default()
        };
        let version_table = make_version_table(platform);
        self.set_global("PSVersionTable", version_table, read_only);
        self.set_global(
            "IsWindows",
            Value::Bool(platform == Platform::Windows),
            read_only,
        );
        self.set_global(
            "IsLinux",
            Value::Bool(platform == Platform::Linux),
            read_only,
        );
        self.set_global(
            "IsMacOS",
            Value::Bool(platform == Platform::MacOs),
            read_only,
        );
        self.set_global("IsCoreCLR", Value::Bool(true), read_only);
        self.set_global("ShellId", Value::from("Microsoft.PowerShell"), constant);
        self.set_global("PSHOME", Value::from(""), read_only);
        self.set_global("PSEdition", Value::from("Core"), VarOptions::default());
        let host_name = self.host.name().to_owned();
        self.set_global("Host", make_host_object(&host_name), VarOptions::default());
        self.set_global(
            "ErrorActionPreference",
            Value::from("Continue"),
            VarOptions::default(),
        );
        self.set_global(
            "WarningPreference",
            Value::from("Continue"),
            VarOptions::default(),
        );
        self.set_global(
            "VerbosePreference",
            Value::from("SilentlyContinue"),
            VarOptions::default(),
        );
        self.set_global(
            "DebugPreference",
            Value::from("SilentlyContinue"),
            VarOptions::default(),
        );
        self.set_global(
            "InformationPreference",
            Value::from("SilentlyContinue"),
            VarOptions::default(),
        );
        self.set_global(
            "ProgressPreference",
            Value::from("Continue"),
            VarOptions::default(),
        );
        self.set_global(
            "ConfirmPreference",
            Value::from("High"),
            VarOptions::default(),
        );
        self.set_global(
            "WhatIfPreference",
            Value::Bool(false),
            VarOptions::default(),
        );
        self.set_global(
            "ErrorView",
            Value::from("ConciseView"),
            VarOptions::default(),
        );
        self.set_global(
            "OutputEncoding",
            Value::from("utf-8"),
            VarOptions::default(),
        );
        self.set_global(
            "MaximumHistoryCount",
            Value::Int32(4096),
            VarOptions::default(),
        );
        self.set_global(
            "PSNativeCommandArgumentPassing",
            Value::from(if platform == Platform::Windows {
                "Windows"
            } else {
                "Standard"
            }),
            VarOptions::default(),
        );
        self.set_global(
            "PSNativeCommandUseErrorActionPreference",
            Value::Bool(false),
            VarOptions::default(),
        );
        self.set_global("LASTEXITCODE", Value::Int32(0), VarOptions::default());
        self.set_global("Error", Value::array(Vec::new()), VarOptions::default());
        self.set_global("StackTrace", Value::Null, VarOptions::default());
        let context = PsObject::custom();
        context.set_note("SessionState", Value::Null);
        context.set_note("InvokeCommand", Value::Null);
        self.set_global(
            "ExecutionContext",
            Value::Object(Arc::new(context)),
            read_only,
        );
    }

    /// Performs the step of `init_variables` that covers `PROFILE`.
    fn init_variables_profile(&mut self) {
        let profile = self.profile_path();
        self.set_global("PROFILE", Value::from(profile), VarOptions::default());
        if let Some(loader) = self.shared.module_loader.clone()
            && self.env_get("PSModulePath").is_none()
        {
            let path = loader.default_module_path();
            self.env_set("PSModulePath", Some(path));
        }
    }

    /// Returns the path of the profile.
    fn profile_path(&self) -> String {
        let home = self.home_dir();
        let relative = if self.shared.platform == Platform::Windows {
            "Documents\\PowerShell\\Microsoft.PowerShell_profile.ps1"
        } else {
            ".config/powershell/Microsoft.PowerShell_profile.ps1"
        };
        home.join(relative).to_string_lossy().into_owned()
    }

    /// Applies the `using` statements of a script.
    fn apply_usings(&mut self, ast: &nurt_ps_syntax::ast::ScriptBlockAst) -> R<()> {
        for statement in &ast.using_statements {
            match statement.kind {
                UsingStatementKind::Namespace => {
                    if let Some(name) = &statement.name
                        && !self
                            .namespaces
                            .iter()
                            .any(|n| n.eq_ignore_ascii_case(&name.value))
                    {
                        self.namespaces.push(name.value.clone());
                    }
                }
                UsingStatementKind::Module => {
                    self.using_module(statement)?;
                }
                UsingStatementKind::Assembly => {
                    let name = statement
                        .name
                        .as_ref()
                        .map_or_else(String::new, |n| n.value.clone());
                    let known = self.shared.types.resolve(&name, &[], &[]).is_some()
                        || name.starts_with("System");
                    if !known {
                        return Err(Flow::from(RuntimeError::dotnet_unavailable(&name)));
                    }
                }
                UsingStatementKind::Command | UsingStatementKind::Type => {}
            }
        }
        if let Some(requirements) = &ast.script_requirements {
            self.check_requirements(requirements)?;
        }
        Ok(())
    }

    /// Runs a parsed script. A script read from a file gets its own script
    /// scope; text runs in the global scope so that its variables stay.
    pub(crate) fn run_parsed(
        &mut self,
        script: &ParsedScript,
        args: Vec<Value>,
        sink: &mut dyn Sink,
    ) -> R<()> {
        self.apply_usings(&script.ast)?;
        let block = Arc::new(ScriptBlockValue {
            ast: script.ast.clone(),
            source: script.source.clone(),
            file: script.file.clone(),
            session_state: Some(SessionStateId::GLOBAL),
            is_filter: false,
            captured: None,
        });
        let arguments: Vec<Arg> = args.into_iter().map(Arg::Value).collect();
        let is_file = script.file.is_some();
        let name = script.file.as_ref().map_or_else(
            || "<ScriptBlock>".to_owned(),
            |f| f.to_string_lossy().into_owned(),
        );
        let mut stage = self.block_stage(&name, &block, arguments, false, !is_file, None)?;
        if is_file {
            stage.scope = Scope::new(true);
        }
        self.run_single_stage(Box::new(stage), Vec::new(), sink)
    }

    /// Reports a terminating error through the host.
    pub(crate) fn show_error(&mut self, error: &RuntimeError) {
        let record = self.record_error(error, None);
        let command = crate::errors::command_of_value(&record);
        let ansi = self.host.supports_ansi();
        let text = concise_view(error, command.as_deref(), ansi);
        self.host.write(HostStream::Error, &text);
        self.last_ok = false;
        self.failures += 1;
    }
}

impl Session {
    /// Creates a session.
    #[must_use]
    pub fn new(options: SessionOptions) -> Session {
        let SessionOptions {
            types,
            mut commands,
            host,
            gateway,
            platform,
            module_loader,
            serializer,
            environment,
            location,
        } = options;
        crate::corelib::register_core(&mut commands, platform);
        let language = Arc::new(LanguageTypes::new());
        language.attach(types.clone());
        types.add_provider(language);
        let shared = Arc::new(Shared {
            types,
            commands: Arc::new(commands),
            gateway,
            platform,
            module_loader,
            serializer,
            jobs: Mutex::new(JobTable::default()),
            counter: AtomicU64::new(1),
            stop: Arc::new(AtomicBool::new(false)),
            modules: Mutex::new(Vec::new()),
            classes: Mutex::new(HashMap::new()),
        });
        let environment = environment.unwrap_or_else(|| std::env::vars().collect());
        let location = location
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("/"));
        let ip = Interp::new_interp(shared, host, environment, location);
        Session {
            ip,
            terminating: false,
        }
    }

    /// Runs the work on a thread with a big stack.
    fn on_big_stack<T, F>(&mut self, work: F) -> T
    where
        T: Send,
        F: FnOnce(&mut Interp) -> T + Send,
    {
        let input = Mutex::new(Some((work, &mut self.ip)));
        let output: Mutex<Option<T>> = Mutex::new(None);
        std::thread::scope(|scope| {
            let spawned = std::thread::Builder::new()
                .stack_size(STACK_SIZE)
                .spawn_scoped(scope, || {
                    if let Some((work, ip)) = input.lock().take() {
                        let value = work(ip);
                        *output.lock() = Some(value);
                    }
                });
            if let Ok(handle) = spawned
                && let Err(payload) = handle.join()
            {
                std::panic::resume_unwind(payload);
            }
        });
        if let Some(value) = output.lock().take() {
            return value;
        }
        match input.lock().take() {
            Some((work, ip)) => work(ip),
            None => std::process::abort(),
        }
    }

    /// Runs a parsed script with positional arguments and returns its
    /// output.
    ///
    /// # Errors
    ///
    /// The terminating error that ended the script; `exit` is not an error
    /// and sets [`Session::exit_code`].
    pub fn run_script(
        &mut self,
        script: &ParsedScript,
        args: Vec<Value>,
    ) -> Result<Vec<Value>, RuntimeError> {
        let result = self.on_big_stack(|ip| {
            let mut sink = Collect::default();
            ip.run_parsed(script, args, &mut sink).map(|()| sink.0)
        });
        self.finish(result)
    }

    /// Parses and runs `text` in the global scope.
    ///
    /// # Errors
    ///
    /// A syntax error or the terminating error that ended the text.
    pub fn run_text(&mut self, text: &str) -> Result<Vec<Value>, RuntimeError> {
        let parsed = crate::parse::parse_text(text)?;
        self.run_script(&parsed, Vec::new())
    }

    /// Reads and runs a script file as a script, with its own scope.
    ///
    /// # Errors
    ///
    /// The file cannot be read, a syntax error or a terminating error.
    pub fn run_file(&mut self, path: &Path, args: Vec<Value>) -> Result<Vec<Value>, RuntimeError> {
        let parsed = crate::parse::parse_file(path)?;
        self.run_script(&parsed, args)
    }

    /// Finishes the run and returns the values or the error.
    fn finish(&mut self, result: R<Vec<Value>>) -> Result<Vec<Value>, RuntimeError> {
        match result {
            Ok(values) => Ok(values),
            Err(Flow::Exit(code)) => {
                self.ip.exit_code = Some(code);
                Ok(Vec::new())
            }
            Err(Flow::Error(error)) => {
                self.terminating = true;
                Err(*error)
            }
            Err(Flow::Return) | Err(Flow::Break(_)) | Err(Flow::Continue(_)) => Ok(Vec::new()),
            Err(Flow::Stop(_)) => {
                self.terminating = true;
                Err(RuntimeError::new(
                    "System.Management.Automation.PipelineStoppedException",
                    "The pipeline has been stopped.",
                ))
            }
        }
    }

    /// Runs a parsed script the way `pwsh -File` and `pwsh -Command` do:
    /// the output goes through the host formatted as `Out-Default` formats
    /// it, a terminating error is shown through the host. Returns the exit
    /// code.
    pub fn execute(&mut self, script: &ParsedScript, args: Vec<Value>) -> i32 {
        if !script.is_valid() {
            for error in &script.errors {
                let text = format!("ParserError: {}\n", error.message);
                self.ip.host.write(HostStream::Error, &text);
            }
            return 1;
        }
        self.terminating = false;
        self.ip.exit_code = None;
        let result = self.on_big_stack(|ip| {
            let mut sink = DisplaySink;
            let outcome = ip.run_parsed(script, args, &mut sink).map(|()| Vec::new());
            ip.flush_display();
            outcome
        });
        if let Err(error) = self.finish(result) {
            self.ip.show_error(&error);
        }
        self.exit_code()
    }

    /// The exit code of the last run: the number of `exit`, 1 after a
    /// terminating error, 0 otherwise.
    #[must_use]
    pub fn exit_code(&self) -> i32 {
        match self.ip.exit_code {
            Some(code) => code,
            None if self.terminating => 1,
            None => 0,
        }
    }

    /// Whether the last run ended with an explicit `exit`; the interactive
    /// loop of the facade stops then, and `pwsh -Command` keeps the number
    /// of the `exit` instead of deriving the code from `$?`.
    #[must_use]
    pub fn exit_requested(&self) -> bool {
        self.ip.exit_code.is_some()
    }

    /// Whether the last statement succeeded (`$?`); `pwsh -Command` exits
    /// with 1 when it did not.
    #[must_use]
    pub fn last_succeeded(&self) -> bool {
        self.ip.last_ok && !self.terminating
    }

    /// The host of the session.
    pub fn host(&mut self) -> &mut dyn PsHost {
        self.ip.host.as_mut()
    }

    /// Formats values as `Out-Default` formats them.
    pub fn format_output(&mut self, values: &[Value]) -> String {
        let values = values.to_vec();
        self.on_big_stack(move |ip| ip.format_default(&values))
    }

    /// The value of a variable of the session.
    #[must_use]
    pub fn variable(&self, name: &str) -> Option<Value> {
        self.ip.lookup_var(name)
    }

    /// Sets a variable in the global scope.
    pub fn set_variable(&mut self, name: &str, value: Value) {
        self.ip.set_global(name, value, VarOptions::default());
    }

    /// The text of a value as a string conversion gives it.
    pub fn text_of(&mut self, value: &Value) -> String {
        self.ip.text_of(value)
    }

    /// Asks every running pipeline and job to stop (Ctrl+C).
    pub fn request_stop(&self) {
        self.ip
            .shared
            .stop
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// Clears a stop request.
    pub fn clear_stop(&self) {
        self.ip
            .shared
            .stop
            .store(false, std::sync::atomic::Ordering::Relaxed);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
