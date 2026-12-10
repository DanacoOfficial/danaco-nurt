// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::interp
// Responsibility:   State of the interpreter: scopes, frames, control flow and output sinks.
// Dependencies:     nurt_ps_syntax, indexmap, parking_lot
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! State of the interpreter.
//!
//! [`Interp`] is the single mutable state of one runspace: the dynamic scope
//! stack, the call frames, the session environment, the aliases, the drives
//! and the routing of the output streams. Every part of the evaluator is an
//! `impl Interp` block in its own file.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use indexmap::IndexMap;
use nurt_ps_syntax::Span;
use nurt_ps_syntax::ast::ScriptBlockAst;
use parking_lot::{Mutex, RwLock};

use crate::binder::{CommandMeta, Validator};
use crate::calls::CmdletOut;
use crate::cmdlet::{DriveInfo, PsLocation, VariableOptions};
use crate::context::{Platform, PsHost};
use crate::error::{RuntimeError, ScriptPosition};
use crate::gateway::SystemGateway;
use crate::jobs::JobTable;
use crate::module::{ModuleInfo, ModuleLoader};
use crate::registry::CommandRegistry;
use crate::types::{TypeRef, TypeRegistry};
use crate::value::{PsHashtable, ScriptBlockRef, SessionStateId, Value, ValueCell, fold_case};

/// Exception type that carries `exit N` through code that returns
/// [`RuntimeError`].
pub(crate) const EXIT_TYPE: &str = "System.Management.Automation.ExitException";

/// Exception type that carries the stop of a pipeline through code that
/// returns [`RuntimeError`]; the message is the number of the pipeline.
pub(crate) const STOP_TYPE: &str = "System.Management.Automation.PipelineStoppedException";

/// Maximum depth of nested calls before the interpreter reports an error.
pub(crate) const MAX_DEPTH: usize = 900;

/// Non-local exits of the evaluator.
#[derive(Debug)]
pub(crate) enum Flow {
    /// `break` with an optional label.
    Break(Option<String>),
    /// `continue` with an optional label.
    Continue(Option<String>),
    /// `return`; the returned values were already written to the output.
    Return,
    /// `exit N`.
    Exit(i32),
    /// A terminating error.
    Error(Box<RuntimeError>),
    /// The pipeline with this number was stopped by a downstream command.
    Stop(u64),
}

/// Result of an evaluation step.
pub(crate) type R<T> = Result<T, Flow>;

impl From<RuntimeError> for Flow {
    /// Converts the runtime error to a flow.
    fn from(error: RuntimeError) -> Self {
        if error.exception_type == EXIT_TYPE {
            return Flow::Exit(error.message.parse::<i32>().unwrap_or(0));
        }
        if error.exception_type == STOP_TYPE {
            return Flow::Stop(error.message.parse::<u64>().unwrap_or(0));
        }
        Flow::Error(Box::new(error))
    }
}

impl Flow {
    /// Converts the exit into a [`RuntimeError`] for interfaces that return
    /// only errors.
    pub(crate) fn into_error(self) -> RuntimeError {
        match self {
            Flow::Error(error) => *error,
            Flow::Exit(code) => RuntimeError::new(EXIT_TYPE, code.to_string()),
            Flow::Stop(id) => RuntimeError::new(STOP_TYPE, id.to_string()),
            Flow::Break(_) | Flow::Continue(_) | Flow::Return => {
                RuntimeError::runtime("The statement cannot be used here.")
            }
        }
    }
}

/// A runtime error with the given message as a [`Flow`].
pub(crate) fn rt_err(message: impl Into<String>) -> Flow {
    Flow::Error(Box::new(RuntimeError::runtime(message)))
}

/// Receiver of the objects a command writes.
pub(crate) trait Sink {
    /// Takes one object.
    fn emit(&mut self, ip: &mut Interp, value: Value) -> R<()>;
}

/// A sink that keeps the objects.
#[derive(Default)]
pub(crate) struct Collect(pub(crate) Vec<Value>);

impl Sink for Collect {
    /// Collects the value emitted by the stage.
    fn emit(&mut self, _ip: &mut Interp, value: Value) -> R<()> {
        self.0.push(value);
        Ok(())
    }
}

/// A sink that drops the objects.
pub(crate) struct Discard;

impl Sink for Discard {
    /// Discards the value emitted by the stage.
    fn emit(&mut self, _ip: &mut Interp, _value: Value) -> R<()> {
        Ok(())
    }
}

/// Options and constraints of a variable.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct VarOptions {
    /// `ReadOnly`.
    pub(crate) read_only: bool,
    /// `Constant`.
    pub(crate) constant: bool,
    /// `Private`.
    pub(crate) private: bool,
    /// `AllScope`.
    pub(crate) all_scope: bool,
}

/// A variable of a scope.
#[derive(Clone)]
pub(crate) struct Variable {
    /// Name as written.
    pub(crate) name: String,
    /// Storage.
    pub(crate) cell: ValueCell,
    /// Options.
    pub(crate) options: VarOptions,
    /// Type constraint of `[int]$x = 1`.
    pub(crate) constraint: Option<TypeRef>,
    /// Validation attributes of `[ValidateRange(1,5)]$x = 1`.
    pub(crate) validators: Vec<Arc<Validator>>,
    /// Description.
    pub(crate) description: Option<String>,
}

/// A function or filter.
#[derive(Clone)]
pub(crate) struct FunctionDef {
    /// Name as written.
    pub(crate) name: String,
    /// Body with its parameters.
    pub(crate) block: ScriptBlockRef,
    /// Whether it was declared with `filter`.
    pub(crate) is_filter: bool,
    /// Name of the module the function came from.
    pub(crate) module: Option<String>,
}

/// Contents of a scope.
#[derive(Default)]
pub(crate) struct ScopeData {
    /// Variables by folded name.
    pub(crate) vars: HashMap<String, Variable>,
    /// Functions by folded name.
    pub(crate) funcs: HashMap<String, FunctionDef>,
    /// `Set-StrictMode` version set in this scope.
    pub(crate) strict: Option<u32>,
}

/// A scope of the dynamic scope stack.
#[derive(Clone)]
pub(crate) struct Scope {
    /// Shared contents; module scopes outlive their calls.
    pub(crate) data: Arc<RwLock<ScopeData>>,
    /// Whether `$script:` refers to this scope.
    pub(crate) is_script: bool,
}

impl Scope {
    /// A new empty scope.
    pub(crate) fn new(is_script: bool) -> Scope {
        Scope {
            data: Arc::new(RwLock::new(ScopeData::default())),
            is_script,
        }
    }
}

/// A call frame: the context of one running script, function or script
/// block.
#[derive(Clone)]
pub(crate) struct Frame {
    /// Text the spans of the running code index into.
    pub(crate) source: Arc<str>,
    /// File of the running code.
    pub(crate) file: Option<PathBuf>,
    /// Name of the command the frame runs.
    pub(crate) command: String,
    /// `$args`.
    pub(crate) args: Vec<Value>,
    /// `$PSBoundParameters`.
    pub(crate) bound: PsHashtable,
    /// `$this` in script methods and class methods.
    pub(crate) this: Option<Value>,
    /// `$PSCmdlet` of an advanced function.
    pub(crate) cmdlet: Option<Value>,
    /// Extent of the statement being executed.
    pub(crate) span: Span,
    /// Session state of the running code.
    pub(crate) state: SessionStateId,
    /// Name of the function the frame runs; empty for a script block.
    pub(crate) function: String,
    /// `$input` of a function without a `process` block.
    pub(crate) input: Option<Vec<Value>>,
    /// Whether the command takes pipeline input.
    pub(crate) expecting_input: bool,
    /// Class whose method runs; used for `base` calls and `hidden` access.
    pub(crate) class_name: Option<String>,
    /// Output of `$PSCmdlet` methods waiting to be passed on.
    pub(crate) cmdlet_out: Option<Arc<Mutex<CmdletOut>>>,
    /// Where `return` of a class method puts its value.
    pub(crate) method_return: Option<Arc<Mutex<Vec<Value>>>>,
}

impl Frame {
    /// A frame for `source`.
    pub(crate) fn new(source: Arc<str>, file: Option<PathBuf>, command: &str) -> Frame {
        Frame {
            source,
            file,
            command: command.to_owned(),
            args: Vec::new(),
            bound: PsHashtable::new(false),
            this: None,
            cmdlet: None,
            span: Span::default(),
            state: SessionStateId::GLOBAL,
            function: String::new(),
            input: None,
            expecting_input: false,
            class_name: None,
            cmdlet_out: None,
            method_return: None,
        }
    }
}

/// Where the objects of a stream go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Route {
    /// The host.
    Default,
    /// The success stream of the redirected command.
    Success,
    /// A file; index into [`RedirectFrame::files`].
    File(usize),
    /// Nowhere (`$null`, `/dev/null`).
    Null,
}

/// A file a redirection writes to.
pub(crate) struct RedirectFile {
    /// Path as resolved at the start.
    pub(crate) path: PathBuf,
    /// Whether the content is appended.
    pub(crate) append: bool,
    /// Bytes collected until the redirection ends.
    pub(crate) data: Vec<u8>,
}

/// The redirections of one command.
pub(crate) struct RedirectFrame {
    /// Route per stream: index 1 success, 2 error, 3 warning, 4 verbose,
    /// 5 debug, 6 information.
    pub(crate) routes: [Route; 7],
    /// Files written.
    pub(crate) files: Vec<RedirectFile>,
    /// Objects merged into the success stream and not yet passed on.
    pub(crate) merged: Vec<Value>,
}

/// A module that was imported.
#[derive(Clone)]
pub(crate) struct LoadedModule {
    /// Description.
    pub(crate) info: ModuleInfo,
    /// Session state of the module.
    pub(crate) state: SessionStateId,
    /// The scope the module scripts ran in.
    pub(crate) scope: Scope,
    /// Names of the exported functions.
    pub(crate) functions: Vec<String>,
    /// Names of the exported aliases.
    pub(crate) aliases: Vec<(String, String)>,
    /// Names of the exported variables.
    pub(crate) variables: Vec<String>,
    /// Name of the module that was loaded as a prefix.
    pub(crate) prefix: Option<String>,
}

/// State shared by every runspace of a session.
pub(crate) struct Shared {
    /// The types.
    pub(crate) types: Arc<TypeRegistry>,
    /// The cmdlets.
    pub(crate) commands: Arc<CommandRegistry>,
    /// Executor of system changes.
    pub(crate) gateway: Option<Arc<dyn SystemGateway>>,
    /// The system.
    pub(crate) platform: Platform,
    /// Finder of modules.
    pub(crate) module_loader: Option<Arc<dyn ModuleLoader>>,
    /// Serializer of job results.
    pub(crate) serializer: Option<Arc<dyn crate::jobs::JobSerializer>>,
    /// The jobs of the session.
    pub(crate) jobs: Mutex<JobTable>,
    /// Source of numbers for pipelines.
    pub(crate) counter: AtomicU64,
    /// Set when the whole session must stop.
    pub(crate) stop: Arc<AtomicBool>,
    /// Modules imported by any runspace of the session.
    pub(crate) modules: Mutex<Vec<LoadedModule>>,
    /// The classes defined by scripts of the session.
    pub(crate) classes: Mutex<HashMap<String, Arc<crate::classes::ClassType>>>,
}

/// The state of one runspace.
pub(crate) struct Interp {
    pub(crate) shared: Arc<Shared>,
    pub(crate) host: Box<dyn PsHost>,
    pub(crate) scopes: Vec<Scope>,
    pub(crate) frames: Vec<Frame>,
    /// The frame handed out when `frames` is empty and cannot be extended.
    pub(crate) spare_frame: Frame,
    pub(crate) aliases: IndexMap<String, (String, String)>,
    pub(crate) drives: Vec<DriveInfo>,
    pub(crate) location: PsLocation,
    pub(crate) fs_dir: PathBuf,
    pub(crate) process_dir: PathBuf,
    pub(crate) stacks: HashMap<String, Vec<PsLocation>>,
    pub(crate) env: IndexMap<String, String>,
    pub(crate) last_ok: bool,
    /// Number of failures that cleared `$?` so far; an expression statement
    /// that adds none succeeds.
    pub(crate) failures: u64,
    pub(crate) exit_code: Option<i32>,
    pub(crate) redirects: Vec<RedirectFrame>,
    pub(crate) namespaces: Vec<String>,
    pub(crate) depth: usize,
    pub(crate) current_pipeline: u64,
    pub(crate) module_state_scopes: HashMap<u64, Scope>,
    pub(crate) stop_marks: HashMap<u64, usize>,
    pub(crate) meta_cache: HashMap<usize, (Arc<ScriptBlockAst>, Arc<CommandMeta>)>,
    pub(crate) error_log: Vec<Value>,
    pub(crate) export_requests: Vec<crate::modules::ExportRequest>,
    pub(crate) display_pending: Vec<Value>,
    /// The resources a running configuration has collected so far.
    pub(crate) dsc: Option<crate::dsc::Collector>,
    /// The resources of the configuration applied by `Start-DscConfiguration`.
    pub(crate) dsc_applied: Vec<crate::dsc::Resource>,
}

impl Interp {
    /// The frame of the running code.
    pub(crate) fn frame(&self) -> &Frame {
        match self.frames.last() {
            Some(frame) => frame,
            None => &FALLBACK_FRAME_HOLDER,
        }
    }

    /// The frame of the running code, mutable.
    pub(crate) fn frame_mut(&mut self) -> &mut Frame {
        if self.frames.is_empty() {
            self.frames.push(Frame::new(Arc::from(""), None, ""));
        }
        match self.frames.last_mut() {
            Some(frame) => frame,
            None => &mut self.spare_frame,
        }
    }

    /// The position of the statement being executed.
    pub(crate) fn current_position(&self) -> ScriptPosition {
        let frame = self.frame();
        let span = frame.span;
        let source: &str = &frame.source;
        let line_start = source[..(span.start.offset as usize).min(source.len())]
            .rfind('\n')
            .map_or(0, |index| index + 1);
        let line_end = source[line_start..]
            .find('\n')
            .map_or(source.len(), |index| line_start + index);
        ScriptPosition {
            file: frame.file.clone(),
            span,
            line_text: source[line_start..line_end]
                .trim_end_matches('\r')
                .to_owned(),
        }
    }

    /// The next number for a pipeline.
    pub(crate) fn next_id(&self) -> u64 {
        self.shared.counter.fetch_add(1, Ordering::Relaxed)
    }

    /// The innermost scope.
    pub(crate) fn current_scope(&self) -> Scope {
        self.scopes
            .last()
            .cloned()
            .unwrap_or_else(|| Scope::new(false))
    }

    /// The global scope.
    pub(crate) fn global_scope(&self) -> Scope {
        self.scopes
            .first()
            .cloned()
            .unwrap_or_else(|| Scope::new(false))
    }

    /// Environment variable of the session, compared without regard to case
    /// on Windows.
    pub(crate) fn env_get(&self, name: &str) -> Option<String> {
        if let Some(value) = self.env.get(name) {
            return Some(value.clone());
        }
        if self.shared.platform == Platform::Windows {
            let folded = fold_case(name);
            return self
                .env
                .iter()
                .find(|(key, _)| fold_case(key) == folded)
                .map(|(_, value)| value.clone());
        }
        None
    }

    /// Sets or removes an environment variable of the session.
    pub(crate) fn env_set(&mut self, name: &str, value: Option<String>) {
        let key = if self.shared.platform == Platform::Windows {
            let folded = fold_case(name);
            self.env
                .keys()
                .find(|key| fold_case(key) == folded)
                .cloned()
                .unwrap_or_else(|| name.to_owned())
        } else {
            name.to_owned()
        };
        match value {
            Some(text) => {
                self.env.insert(key, text);
            }
            None => {
                self.env.shift_remove(&key);
            }
        }
    }

    /// The strict mode version in effect.
    pub(crate) fn strict_version(&self) -> u32 {
        for scope in self.scopes.iter().rev() {
            if let Some(version) = scope.data.read().strict {
                return version;
            }
        }
        0
    }

    /// Converts the options of a [`VariableOptions`] into [`VarOptions`].
    pub(crate) fn var_options(options: &VariableOptions) -> VarOptions {
        VarOptions {
            read_only: options.read_only,
            constant: options.constant,
            private: options.private,
            all_scope: options.all_scope,
        }
    }
}

static FALLBACK_FRAME_HOLDER: std::sync::LazyLock<Frame> =
    std::sync::LazyLock::new(|| Frame::new(Arc::from(""), None, ""));

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
