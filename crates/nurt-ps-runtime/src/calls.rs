// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::calls
// Responsibility:   Command lookup, function and script block invocation, pipeline stages.
// Dependencies:     nurt_ps_syntax, parking_lot
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Commands and their invocation.
//!
//! A command name resolves in the order of PowerShell: alias, function,
//! cmdlet, script file, program. Every kind becomes a [`StageRun`] that the
//! pipeline executor drives. Functions and script blocks share one stage that
//! runs their `begin`, `process`, `end` and `clean` blocks; cmdlets written
//! in Rust run through the same parameter binder.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nurt_ps_syntax::Span;
use nurt_ps_syntax::ast::{
    CommandAst, CommandBaseAst, CommandElementAst, ExpressionAst, InvocationOperator,
    NamedBlockAst, RedirectionAst,
};
use parking_lot::Mutex;

use crate::binder::{Arg, Binding, CommandMeta, CommonParams};
use crate::callctx::CmdletCx;
use crate::cmdlet::{Cmdlet, CmdletInstance, CommandKind, CommandSummary};
use crate::error::{ErrorCategory, RuntimeError};
use crate::exec::StageRun;
use crate::interp::{
    Collect, Discard, Flow, Frame, FunctionDef, Interp, R, RedirectFrame, Route, Scope, Sink,
    rt_err,
};
use crate::operators::wildcard_match;
use crate::streams::Stream;
use crate::value::{PsHashtable, ScriptBlockRef, ScriptBlockValue, Value, fold_case};

/// Output a script cmdlet (`$PSCmdlet`) wrote while its code ran.
#[derive(Default)]
pub(crate) struct CmdletOut {
    /// Objects of `WriteObject`.
    pub(crate) objects: Vec<Value>,
    /// Records of the other streams.
    pub(crate) streams: Vec<(Stream, Value)>,
}

/// What a command name stands for.
pub(crate) enum Resolved {
    /// A function or filter.
    Function(FunctionDef),
    /// A cmdlet written in Rust.
    Cmdlet(Arc<dyn Cmdlet>),
    /// A script file.
    Script(PathBuf),
    /// A program.
    Native(PathBuf),
}

/// Builds the error for the command that is not recognized.
fn not_recognized(name: &str) -> RuntimeError {
    let mut error = RuntimeError::new(
        "System.Management.Automation.CommandNotFoundException",
        format!(
            "The term '{name}' is not recognized as a name of a cmdlet, function, script file, or executable program.\nCheck the spelling of the name, or if a path was included, verify that the path is correct and try again."
        ),
    )
    .with_id("CommandNotFoundException")
    .with_category(ErrorCategory::ObjectNotFound);
    error.target = Some(Value::from(name));
    error
}

/// Returns whether the name looks like a path.
fn is_path_like(name: &str) -> bool {
    name.contains('/')
        || name.starts_with('.')
        || name.starts_with('~')
        || (cfg!(windows) && (name.contains('\\') || name.chars().nth(1) == Some(':')))
}

/// Returns whether the file is executable.
fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

impl Interp {
    /// Searches `PATH` of the session for a program or script `name`.
    pub(crate) fn find_in_path(&self, name: &str, scripts: bool) -> Option<PathBuf> {
        let path_text = self.env_get("PATH").or_else(|| self.env_get("Path"))?;
        let separator = if cfg!(windows) { ';' } else { ':' };
        let extensions: Vec<String> = if cfg!(windows) {
            self.env_get("PATHEXT")
                .unwrap_or_else(|| ".COM;.EXE;.BAT;.CMD".to_owned())
                .split(';')
                .map(str::to_owned)
                .collect()
        } else {
            Vec::new()
        };
        for directory in path_text.split(separator) {
            if directory.is_empty() {
                continue;
            }
            let base = Path::new(directory);
            if scripts {
                let candidate = base.join(format!("{name}.ps1"));
                if candidate.is_file() {
                    return Some(candidate);
                }
                continue;
            }
            let direct = base.join(name);
            if is_executable(&direct) && (!cfg!(windows) || Path::new(name).extension().is_some()) {
                return Some(direct);
            }
            for extension in &extensions {
                let candidate = base.join(format!("{name}{extension}"));
                if is_executable(&candidate) {
                    return Some(candidate);
                }
            }
        }
        None
    }

    /// Finds what `name` stands for.
    pub(crate) fn resolve_command(&mut self, name: &str, depth: u32) -> R<Resolved> {
        if depth > 16 {
            return Err(Flow::from(RuntimeError::runtime(format!(
                "The alias '{name}' refers to itself."
            ))));
        }
        if name.contains('\\')
            && !is_path_like(name)
            && let Some(cmdlet) = self.shared.commands.get(name)
        {
            return Ok(Resolved::Cmdlet(cmdlet));
        }
        if is_path_like(name) {
            let resolved = self.resolve_fs_path(name);
            if resolved.is_file() {
                let is_script = resolved
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("ps1"));
                return Ok(if is_script {
                    Resolved::Script(resolved)
                } else {
                    Resolved::Native(resolved)
                });
            }
            return Err(Flow::from(not_recognized(name)));
        }
        if let Some(target) = self.alias_target(name) {
            return self.resolve_command(&target, depth + 1);
        }
        if let Some(function) = self.find_function(name) {
            return Ok(Resolved::Function(function));
        }
        if let Some(target) = self.shared.commands.alias_target(name).map(str::to_owned) {
            return self.resolve_command(&target, depth + 1);
        }
        if let Some(cmdlet) = self.shared.commands.get(name) {
            return Ok(Resolved::Cmdlet(cmdlet));
        }
        if self.try_auto_load_module(name)? {
            if let Some(function) = self.find_function(name) {
                return Ok(Resolved::Function(function));
            }
            if let Some(cmdlet) = self.shared.commands.get(name) {
                return Ok(Resolved::Cmdlet(cmdlet));
            }
        }
        if let Some(path) = self.find_in_path(name, true) {
            return Ok(Resolved::Script(path));
        }
        if let Some(path) = self.find_in_path(name, false) {
            return Ok(Resolved::Native(path));
        }
        Err(Flow::from(not_recognized(name)))
    }

    /// Lists the commands whose names match a wildcard.
    pub(crate) fn discover_commands(
        &self,
        pattern: &str,
        kinds: &[CommandKind],
    ) -> Vec<CommandSummary> {
        let wants = |kind: CommandKind| kinds.is_empty() || kinds.contains(&kind);
        let mut found = Vec::new();
        if wants(CommandKind::Alias) {
            let mut seen = std::collections::HashSet::new();
            for (alias, target) in self.aliases.values() {
                if wildcard_match(pattern, alias, true) && seen.insert(fold_case(alias)) {
                    found.push(CommandSummary {
                        name: alias.clone(),
                        kind: CommandKind::Alias,
                        module: String::new(),
                        definition: target.clone(),
                        path: None,
                    });
                }
            }
            for (alias, target) in self.shared.commands.aliases() {
                if wildcard_match(pattern, alias, true) && seen.insert(fold_case(alias)) {
                    found.push(CommandSummary {
                        name: alias.to_owned(),
                        kind: CommandKind::Alias,
                        module: String::new(),
                        definition: target.to_owned(),
                        path: None,
                    });
                }
            }
        }
        if wants(CommandKind::Function) || wants(CommandKind::Filter) {
            for function in self.function_list() {
                let kind = if function.is_filter {
                    CommandKind::Filter
                } else {
                    CommandKind::Function
                };
                if wants(kind) && wildcard_match(pattern, &function.name, true) {
                    found.push(CommandSummary {
                        name: function.name.clone(),
                        kind,
                        module: function.module.clone().unwrap_or_default(),
                        definition: crate::convert::script_block_text(&function.block),
                        path: None,
                    });
                }
            }
        }
        if wants(CommandKind::Cmdlet) {
            for cmdlet in self.shared.commands.cmdlets() {
                let info = cmdlet.info();
                if wildcard_match(pattern, info.name, true) {
                    found.push(CommandSummary {
                        name: info.name.to_owned(),
                        kind: CommandKind::Cmdlet,
                        module: info.module.to_owned(),
                        definition: info.synopsis.to_owned(),
                        path: None,
                    });
                }
            }
        }
        let literal = !pattern.contains('*') && !pattern.contains('?');
        if literal
            && wants(CommandKind::ExternalScript)
            && let Some(path) = self.find_in_path(pattern, true)
        {
            found.push(CommandSummary {
                name: format!("{pattern}.ps1"),
                kind: CommandKind::ExternalScript,
                module: String::new(),
                definition: path.to_string_lossy().into_owned(),
                path: Some(path),
            });
        }
        if literal
            && wants(CommandKind::Application)
            && let Some(path) = self.find_in_path(pattern, false)
        {
            found.push(CommandSummary {
                name: path
                    .file_name()
                    .map_or_else(|| pattern.to_owned(), |n| n.to_string_lossy().into_owned()),
                kind: CommandKind::Application,
                module: String::new(),
                definition: path.to_string_lossy().into_owned(),
                path: Some(path),
            });
        }
        found
    }

    /// Evaluates the elements after the command name.
    pub(crate) fn eval_command_args(&mut self, elements: &[CommandElementAst]) -> R<Vec<Arg>> {
        let mut args = Vec::new();
        let mut verbatim = false;
        for element in elements {
            match element {
                CommandElementAst::Parameter(parameter) => {
                    if verbatim {
                        args.push(Arg::Value(Value::from(format!(
                            "-{}",
                            parameter.parameter_name
                        ))));
                        continue;
                    }
                    let value = match &parameter.argument {
                        Some(expression) => Some(self.eval_expr(expression)?),
                        None => None,
                    };
                    args.push(Arg::Param {
                        name: parameter.parameter_name.clone(),
                        value,
                        raw: format!("-{}", parameter.parameter_name),
                    });
                }
                CommandElementAst::Expression(expression) => {
                    if let ExpressionAst::StringConstant(constant) = expression
                        && constant.value == "--%"
                        && !verbatim
                    {
                        verbatim = true;
                        args.push(Arg::Value(Value::from("--%")));
                        continue;
                    }
                    if verbatim {
                        let value = self.eval_expr(expression)?;
                        args.push(Arg::Value(Value::from(self.text_of(&value))));
                        continue;
                    }
                    if let ExpressionAst::Variable(variable) = expression
                        && variable.splatted
                    {
                        let value = self.eval_expr(expression)?;
                        self.splat_into(&mut args, value);
                        continue;
                    }
                    let value = self.eval_expr(expression)?;
                    if matches!(value, Value::AutomationNull) {
                        continue;
                    }
                    args.push(Arg::Value(value));
                }
            }
        }
        Ok(args)
    }

    /// Expands the splatted value into the arguments.
    fn splat_into(&mut self, args: &mut Vec<Arg>, value: Value) {
        match value {
            Value::Hashtable(table) => {
                for (key, entry) in table.entries() {
                    let name = self.text_of(&key);
                    args.push(Arg::Param {
                        raw: format!("-{name}"),
                        name,
                        value: Some(entry),
                    });
                }
            }
            Value::Array(array) => {
                for item in array.to_vec() {
                    args.push(Arg::Value(item));
                }
            }
            Value::Null | Value::AutomationNull => {}
            other => args.push(Arg::Value(other)),
        }
    }

    /// Prepares one element of a pipeline.
    pub(crate) fn prepare_stage(
        &mut self,
        element: &CommandBaseAst,
        id: u64,
        index: usize,
        last: bool,
    ) -> R<Box<dyn StageRun>> {
        let inner: Box<dyn StageRun> = match element {
            CommandBaseAst::Expression(node) => {
                let value = self.eval_expr(&node.expression)?;
                Box::new(ExprStage { value })
            }
            CommandBaseAst::Command(command) => self.prepare_command(command, id, index, last)?,
        };
        let redirections = element.redirections();
        if redirections.is_empty() {
            return Ok(inner);
        }
        Ok(Box::new(RedirectStage {
            inner,
            redirections: redirections.to_vec(),
            frame: None,
            position: 0,
        }))
    }

    /// Prepares the command for the execution.
    fn prepare_command(
        &mut self,
        command: &CommandAst,
        id: u64,
        index: usize,
        last: bool,
    ) -> R<Box<dyn StageRun>> {
        let Some(CommandElementAst::Expression(name_expression)) = command.command_elements.first()
        else {
            return Err(rt_err("The command name is missing."));
        };
        let name_value = self.eval_expr(name_expression)?;
        let args = self.eval_command_args(command.command_elements.get(1..).unwrap_or_default())?;
        let dot = command.invocation_operator == Some(InvocationOperator::Dot);
        let expecting_input = index > 0;
        self.frame_mut().span = command.span;
        let block = match &name_value {
            Value::ScriptBlock(block) => Some(block.clone()),
            Value::Object(object) => match object.base_value() {
                Some(Value::ScriptBlock(block)) => Some(block),
                _ => None,
            },
            _ => None,
        };
        if let Some(block) = block {
            let stage =
                self.block_stage("<ScriptBlock>", &block, args, expecting_input, dot, None)?;
            return Ok(wrap_capture(self, Box::new(stage)));
        }
        let name = self.text_of(&name_value);
        if name.is_empty() {
            return Err(rt_err(
                "The expression after '&' in a pipeline element produced an object that was not valid. It must result in a command name, a script block, or a CommandInfo object.",
            ));
        }
        self.stage_for_name(&name, args, id, index, last, expecting_input, dot)
    }

    /// Builds the stage that runs the command `name`.
    #[allow(
        clippy::too_many_arguments,
        reason = "the call passes every part of the request as its own argument"
    )]
    /// Builds the stage of the command with the name.
    pub(crate) fn stage_for_name(
        &mut self,
        name: &str,
        args: Vec<Arg>,
        id: u64,
        index: usize,
        last: bool,
        expecting_input: bool,
        dot: bool,
    ) -> R<Box<dyn StageRun>> {
        let resolved = self.resolve_command(name, 0)?;
        match resolved {
            Resolved::Function(function) => {
                let stage = self.block_stage(
                    &function.name,
                    &function.block,
                    args,
                    expecting_input,
                    dot,
                    function.module.clone(),
                )?;
                Ok(wrap_capture(self, Box::new(stage)))
            }
            Resolved::Cmdlet(cmdlet) => {
                self.cmdlet_stage(cmdlet, name, args, id, index, expecting_input)
            }
            Resolved::Script(path) => {
                let parsed = crate::parse::parse_file(&path)?;
                let block = Arc::new(ScriptBlockValue {
                    ast: parsed.ast.clone(),
                    source: parsed.source.clone(),
                    file: Some(path.clone()),
                    session_state: Some(self.frame().state),
                    is_filter: false,
                    captured: None,
                });
                let mut stage = self.block_stage(
                    &path.to_string_lossy(),
                    &block,
                    args,
                    expecting_input,
                    dot,
                    None,
                )?;
                if !dot {
                    stage.scope = Scope::new(true);
                }
                Ok(wrap_capture(self, Box::new(stage)))
            }
            Resolved::Native(path) => self.native_stage(&path, name, args, last, expecting_input),
        }
    }

    /// Builds the stage of the cmdlet.
    fn cmdlet_stage(
        &mut self,
        cmdlet: Arc<dyn Cmdlet>,
        name: &str,
        args: Vec<Arg>,
        id: u64,
        index: usize,
        expecting_input: bool,
    ) -> R<Box<dyn StageRun>> {
        let info = cmdlet.info().clone();
        let meta = Arc::new(self.meta_from_cmdlet(&info));
        let binding = self.bind_command_line(&meta, args)?;
        let stage = CmdletStage {
            cmdlet,
            name: info.name.to_owned(),
            typed_name: name.to_owned(),
            binding,
            instance: None,
            id,
            index,
            expecting_input,
            overrides: None,
            span: self.frame().span,
        };
        Ok(wrap_capture(self, Box::new(stage)))
    }

    /// Runs one command with `args` and `input` and returns its output.
    pub(crate) fn call_command_by_name(
        &mut self,
        name: &str,
        args: Vec<Value>,
        input: Vec<Value>,
    ) -> R<Vec<Value>> {
        let mut arguments = Vec::new();
        for value in args {
            let parameter_name = match &value {
                Value::String(text)
                    if text.len() > 1
                        && text.starts_with('-')
                        && text.chars().nth(1).is_some_and(char::is_alphabetic) =>
                {
                    Some(text[1..].to_owned())
                }
                _ => None,
            };
            match parameter_name {
                Some(parameter) => arguments.push(Arg::Param {
                    raw: format!("-{parameter}"),
                    name: parameter,
                    value: None,
                }),
                None => arguments.push(Arg::Value(value)),
            }
        }
        let id = self.next_id();
        let expecting = !input.is_empty();
        let stage = self.stage_for_name(
            name,
            arguments,
            id,
            usize::from(expecting),
            true,
            expecting,
            false,
        )?;
        let mut sink = Collect::default();
        self.run_single_stage(stage, input, &mut sink)?;
        Ok(sink.0)
    }

    /// Drives one stage with the given input.
    pub(crate) fn run_single_stage(
        &mut self,
        mut stage: Box<dyn StageRun>,
        input: Vec<Value>,
        sink: &mut dyn Sink,
    ) -> R<()> {
        stage.begin(self, sink)?;
        if input.is_empty() {
            stage.source(self, sink)?;
        } else {
            for item in input {
                stage.process(self, item, sink)?;
            }
        }
        stage.end(self, sink)
    }

    /// Runs a script block with its output and returns it.
    pub(crate) fn invoke_script_block_values(
        &mut self,
        block: &ScriptBlockRef,
        input: Option<Value>,
        args: Vec<Value>,
    ) -> R<Vec<Value>> {
        let mut sink = Collect::default();
        self.run_block_simple(block, input, None, args, false, &mut sink)?;
        Ok(sink.0)
    }

    /// Runs a script block with `$this` set.
    pub(crate) fn invoke_with_this(
        &mut self,
        block: &ScriptBlockRef,
        this: Value,
        args: Vec<Value>,
    ) -> R<Vec<Value>> {
        let mut sink = Collect::default();
        self.run_block_simple(block, None, Some(this), args, true, &mut sink)?;
        Ok(sink.0)
    }

    /// Runs a script block to completion; `underscore` becomes `$_`.
    pub(crate) fn run_block_simple(
        &mut self,
        block: &ScriptBlockRef,
        underscore: Option<Value>,
        this: Option<Value>,
        args: Vec<Value>,
        new_scope: bool,
        sink: &mut dyn Sink,
    ) -> R<()> {
        let arguments: Vec<Arg> = args.into_iter().map(Arg::Value).collect();
        let mut stage =
            self.block_stage("<ScriptBlock>", block, arguments, false, !new_scope, None)?;
        stage.this = this;
        let top = self.scopes.last().cloned();
        let mut saved: Vec<(&str, Option<Value>)> = Vec::new();
        if let (Some(scope), Some(_)) = (&top, &underscore) {
            for name in ["_", "PSItem"] {
                let value = scope
                    .data
                    .read()
                    .vars
                    .get(&fold_case(name))
                    .map(|variable| variable.cell.read().clone());
                saved.push((name, value));
            }
        }
        let result = (|| -> R<()> {
            stage.begin(self, sink)?;
            match &underscore {
                Some(item) => {
                    if !new_scope {
                        self.set_plain("_", item.clone());
                        self.set_plain("PSItem", item.clone());
                    }
                    if stage.has_process() {
                        stage.process(self, item.clone(), sink)?;
                    }
                }
                None => {
                    if stage.has_process() {
                        stage.source(self, sink)?;
                    }
                }
            }
            stage.end(self, sink)
        })();
        if let Some(scope) = &top {
            for (name, value) in saved {
                match value {
                    Some(value) => Interp::set_in_scope(scope, name, value),
                    None => {
                        scope.data.write().vars.remove(&fold_case(name));
                    }
                }
            }
        }
        result
    }

    /// Runs PowerShell text in the current scope.
    pub(crate) fn run_text_in_scope(&mut self, text: &str) -> R<Vec<Value>> {
        let parsed = crate::parse::parse_text(text)?;
        let block = Arc::new(ScriptBlockValue {
            ast: parsed.ast.clone(),
            source: parsed.source.clone(),
            file: None,
            session_state: Some(self.frame().state),
            is_filter: false,
            captured: None,
        });
        let mut sink = Collect::default();
        self.run_block_simple(&block, None, None, Vec::new(), false, &mut sink)?;
        Ok(sink.0)
    }

    /// Moves the output of a running `$PSCmdlet` to its streams and `sink`.
    pub(crate) fn flush_cmdlet_out(&mut self, sink: &mut dyn Sink) -> R<()> {
        let Some(out) = self.frame().cmdlet_out.clone() else {
            return Ok(());
        };
        let (objects, streams) = {
            let mut guard = out.lock();
            (
                std::mem::take(&mut guard.objects),
                std::mem::take(&mut guard.streams),
            )
        };
        for (stream, value) in streams {
            self.write_stream(stream, value);
        }
        for object in objects {
            sink.emit(self, object)?;
        }
        Ok(())
    }

    /// Starts a pipeline that ends with `&` as a job.
    pub(crate) fn start_background_pipeline(
        &mut self,
        pipeline: &nurt_ps_syntax::ast::PipelineAst,
        sink: &mut dyn Sink,
    ) -> R<()> {
        let source = self.frame().source.clone();
        let text = pipeline
            .span
            .text(&source)
            .trim_end_matches('&')
            .trim()
            .to_owned();
        let job = self.start_text_job(&text, None)?;
        sink.emit(self, job)
    }

    /// Sets a variable of `scope` directly.
    pub(crate) fn set_in_scope(scope: &Scope, name: &str, value: Value) {
        let mut data = scope.data.write();
        let key = fold_case(name);
        match data.vars.get(&key) {
            Some(existing) => *existing.cell.write() = value,
            None => {
                data.vars.insert(
                    key,
                    crate::interp::Variable {
                        name: name.to_owned(),
                        cell: crate::value::new_cell(value),
                        options: crate::interp::VarOptions::default(),
                        constraint: None,
                        validators: Vec::new(),
                        description: None,
                    },
                );
            }
        }
    }
}

/// An expression used as a pipeline element.
pub(crate) struct ExprStage {
    pub(crate) value: Value,
}

impl StageRun for ExprStage {
    /// Begins the stage, which has no effect.
    fn begin(&mut self, _ip: &mut Interp, _out: &mut dyn Sink) -> R<()> {
        Ok(())
    }

    /// Processes the item, which has no effect.
    fn process(&mut self, _ip: &mut Interp, _item: Value, _out: &mut dyn Sink) -> R<()> {
        Ok(())
    }

    /// Emits the value of the source stage.
    fn source(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()> {
        let value = std::mem::replace(&mut self.value, Value::Null);
        ip.emit_enumerated(value, out)
    }

    /// Ends the stage, which has no effect.
    fn end(&mut self, _ip: &mut Interp, _out: &mut dyn Sink) -> R<()> {
        Ok(())
    }
}

/// Applies `-OutVariable`, `-ErrorVariable` and `-PipelineVariable`.
struct CaptureStage {
    inner: Box<dyn StageRun>,
    out_variable: Option<String>,
    error_variable: Option<String>,
    pipeline_variable: Option<String>,
    scope: Scope,
    collected: Vec<Value>,
    errors_from: usize,
}

struct TeeSink<'a> {
    out: &'a mut dyn Sink,
    collected: &'a mut Vec<Value>,
    keep: bool,
    pipeline_variable: Option<&'a str>,
    scope: &'a Scope,
}

impl Sink for TeeSink<'_> {
    /// Collects or passes the value on.
    fn emit(&mut self, ip: &mut Interp, value: Value) -> R<()> {
        if self.keep {
            self.collected.push(value.clone());
        }
        if let Some(name) = self.pipeline_variable {
            Interp::set_in_scope(self.scope, name, value.clone());
        }
        self.out.emit(ip, value)
    }
}

/// Assigns the captured values to the variable.
fn assign_capture(scope: &Scope, name: &str, values: Vec<Value>) {
    match name.strip_prefix('+') {
        Some(plain) => {
            let existing = scope
                .data
                .read()
                .vars
                .get(&fold_case(plain))
                .map(|variable| variable.cell.read().clone());
            let mut items = match existing {
                Some(Value::Array(array)) => array.to_vec(),
                Some(Value::Null) | None => Vec::new(),
                Some(other) => vec![other],
            };
            items.extend(values);
            Interp::set_in_scope(scope, plain, Value::array(items));
        }
        None => Interp::set_in_scope(scope, name, Value::array(values)),
    }
}

impl StageRun for CaptureStage {
    /// Begins the stage and records the position of the error list.
    fn begin(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()> {
        self.errors_from = ip.error_log.len();
        let mut tee = TeeSink {
            out,
            collected: &mut self.collected,
            keep: self.out_variable.is_some(),
            pipeline_variable: self.pipeline_variable.as_deref(),
            scope: &self.scope,
        };
        self.inner.begin(ip, &mut tee)
    }

    /// Processes the item and captures the output.
    fn process(&mut self, ip: &mut Interp, item: Value, out: &mut dyn Sink) -> R<()> {
        let mut tee = TeeSink {
            out,
            collected: &mut self.collected,
            keep: self.out_variable.is_some(),
            pipeline_variable: self.pipeline_variable.as_deref(),
            scope: &self.scope,
        };
        self.inner.process(ip, item, &mut tee)
    }

    /// Runs the source stage and captures the output.
    fn source(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()> {
        let mut tee = TeeSink {
            out,
            collected: &mut self.collected,
            keep: self.out_variable.is_some(),
            pipeline_variable: self.pipeline_variable.as_deref(),
            scope: &self.scope,
        };
        self.inner.source(ip, &mut tee)
    }

    /// Ends the stage and stores the captured values.
    fn end(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()> {
        let result = {
            let mut tee = TeeSink {
                out,
                collected: &mut self.collected,
                keep: self.out_variable.is_some(),
                pipeline_variable: self.pipeline_variable.as_deref(),
                scope: &self.scope,
            };
            self.inner.end(ip, &mut tee)
        };
        if let Some(name) = &self.out_variable {
            assign_capture(&self.scope, name, std::mem::take(&mut self.collected));
        }
        if let Some(name) = &self.error_variable {
            let start = self.errors_from.min(ip.error_log.len());
            let errors = ip.error_log.get(start..).unwrap_or_default().to_vec();
            assign_capture(&self.scope, name, errors);
        }
        result
    }

    /// Aborts the inner stage.
    fn abort(&mut self, ip: &mut Interp) {
        self.inner.abort(ip);
    }

    /// Returns whether the inner stage wants raw input.
    fn wants_raw_input(&self) -> bool {
        self.inner.wants_raw_input()
    }

    /// Sets the raw output mode of the inner stage.
    fn set_raw_output(&mut self, raw: bool) {
        self.inner.set_raw_output(raw);
    }
}

/// A stage that knows its common parameters.
trait HasCommon {
    fn common(&self) -> CommonParams;
}

impl HasCommon for BlockStage {
    /// Returns the common parameters of the call.
    fn common(&self) -> CommonParams {
        self.binding.common.clone()
    }
}

impl HasCommon for CmdletStage {
    /// Returns the common parameters of the call.
    fn common(&self) -> CommonParams {
        self.binding.common.clone()
    }
}

/// Wraps the stage with the capture of the common variables.
fn wrap_capture<S>(ip: &mut Interp, stage: Box<S>) -> Box<dyn StageRun>
where
    S: StageRun + HasCommon + 'static,
{
    let common = stage.common();
    if common.out_variable.is_none()
        && common.error_variable.is_none()
        && common.pipeline_variable.is_none()
    {
        return stage;
    }
    let Some(scope) = ip.scopes.last().cloned() else {
        return stage;
    };
    Box::new(CaptureStage {
        inner: stage,
        out_variable: common.out_variable,
        error_variable: common.error_variable,
        pipeline_variable: common.pipeline_variable,
        scope,
        collected: Vec::new(),
        errors_from: 0,
    })
}

/// Applies the redirections of one pipeline element to a stage.
pub(crate) struct RedirectStage {
    inner: Box<dyn StageRun>,
    redirections: Vec<RedirectionAst>,
    frame: Option<RedirectFrame>,
    position: usize,
}

struct RouteSink<'a> {
    out: &'a mut dyn Sink,
    position: usize,
}

impl Sink for RouteSink<'_> {
    /// Routes the value to the redirection of its stream.
    fn emit(&mut self, ip: &mut Interp, value: Value) -> R<()> {
        let route = ip
            .redirects
            .get(self.position)
            .map(|frame| frame.routes[1].clone())
            .unwrap_or(Route::Default);
        match route {
            Route::File(file) => {
                let bytes = match crate::native::native_bytes_of(&value) {
                    Some(bytes) => bytes,
                    None => {
                        let mut text = ip.display_text(&value);
                        text.push('\n');
                        text.into_bytes()
                    }
                };
                if let Some(target) = ip
                    .redirects
                    .get_mut(self.position)
                    .and_then(|frame| frame.files.get_mut(file))
                {
                    target.data.extend_from_slice(&bytes);
                }
                Ok(())
            }
            Route::Null => Ok(()),
            _ => {
                let merging = ip
                    .redirects
                    .get(self.position)
                    .is_some_and(|frame| frame.routes.contains(&Route::Success));
                if merging {
                    if let Some(frame) = ip.redirects.get_mut(self.position) {
                        frame.merged.push(value);
                    }
                    Ok(())
                } else {
                    self.out.emit(ip, value)
                }
            }
        }
    }
}

impl RedirectStage {
    /// Enters the redirection frame once.
    fn enter(&mut self, ip: &mut Interp) -> R<()> {
        if self.frame.is_none() {
            ip.push_redirections(&self.redirections)?;
            self.frame = ip.redirects.pop();
            if let Some(frame) = &self.frame
                && matches!(frame.routes[1], Route::File(_))
            {
                self.inner.set_raw_output(true);
            }
        }
        if let Some(frame) = self.frame.take() {
            ip.redirects.push(frame);
        }
        self.position = ip.redirects.len() - 1;
        Ok(())
    }

    /// Leaves the redirection frame and optionally finishes the routes.
    fn leave(&mut self, ip: &mut Interp, out: &mut dyn Sink, finish: bool) -> R<()> {
        self.frame = ip.redirects.pop();
        let merged = match self.frame.as_mut() {
            Some(frame) => std::mem::take(&mut frame.merged),
            None => Vec::new(),
        };
        for value in merged {
            out.emit(ip, value)?;
        }
        if finish && let Some(frame) = self.frame.take() {
            ip.write_redirect_files(&frame)?;
        }
        Ok(())
    }
}

impl StageRun for RedirectStage {
    /// Begins the stage with the redirections applied.
    fn begin(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()> {
        self.enter(ip)?;
        let mut route = RouteSink {
            out: &mut *out,
            position: self.position,
        };
        let result = self.inner.begin(ip, &mut route);
        let left = self.leave(ip, out, false);
        result.and(left)
    }

    /// Processes the item with the redirections applied.
    fn process(&mut self, ip: &mut Interp, item: Value, out: &mut dyn Sink) -> R<()> {
        self.enter(ip)?;
        let mut route = RouteSink {
            out: &mut *out,
            position: self.position,
        };
        let result = self.inner.process(ip, item, &mut route);
        let left = self.leave(ip, out, false);
        result.and(left)
    }

    /// Runs the source stage with the redirections applied.
    fn source(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()> {
        self.enter(ip)?;
        let mut route = RouteSink {
            out: &mut *out,
            position: self.position,
        };
        let result = self.inner.source(ip, &mut route);
        let left = self.leave(ip, out, false);
        result.and(left)
    }

    /// Ends the stage with the redirections applied.
    fn end(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()> {
        self.enter(ip)?;
        let mut route = RouteSink {
            out: &mut *out,
            position: self.position,
        };
        let result = self.inner.end(ip, &mut route);
        let left = self.leave(ip, out, true);
        result.and(left)
    }

    /// Aborts the inner stage.
    fn abort(&mut self, ip: &mut Interp) {
        self.inner.abort(ip);
    }

    /// Returns whether the inner stage wants raw input.
    fn wants_raw_input(&self) -> bool {
        self.inner.wants_raw_input()
    }

    /// Sets the raw output mode of the inner stage.
    fn set_raw_output(&mut self, raw: bool) {
        self.inner.set_raw_output(raw);
    }
}

/// A cmdlet written in Rust.
pub(crate) struct CmdletStage {
    cmdlet: Arc<dyn Cmdlet>,
    name: String,
    typed_name: String,
    binding: Binding,
    instance: Option<Box<dyn CmdletInstance>>,
    id: u64,
    index: usize,
    expecting_input: bool,
    overrides: Option<Scope>,
    span: Span,
}

impl CmdletStage {
    /// Enters the scope with the common parameter preferences.
    fn enter(&mut self, ip: &mut Interp) {
        let common = &self.binding.common;
        let any = common.verbose.is_some()
            || common.debug.is_some()
            || common.error_action.is_some()
            || common.warning_action.is_some()
            || common.information_action.is_some()
            || common.what_if;
        if !any {
            return;
        }
        let scope = self
            .overrides
            .get_or_insert_with(|| Scope::new(false))
            .clone();
        if common.verbose == Some(true) {
            Interp::set_in_scope(&scope, "VerbosePreference", Value::from("Continue"));
        }
        if common.debug == Some(true) {
            Interp::set_in_scope(&scope, "DebugPreference", Value::from("Continue"));
        }
        if let Some(action) = &common.error_action {
            Interp::set_in_scope(
                &scope,
                "ErrorActionPreference",
                Value::from(action.as_str()),
            );
        }
        if let Some(action) = &common.warning_action {
            Interp::set_in_scope(&scope, "WarningPreference", Value::from(action.as_str()));
        }
        if let Some(action) = &common.information_action {
            Interp::set_in_scope(
                &scope,
                "InformationPreference",
                Value::from(action.as_str()),
            );
        }
        if common.what_if {
            Interp::set_in_scope(&scope, "WhatIfPreference", Value::Bool(true));
        }
        ip.scopes.push(scope);
    }

    /// Leaves the scope with the common parameter preferences.
    fn leave(&mut self, ip: &mut Interp) {
        if self.overrides.is_some() {
            ip.scopes.pop();
        }
    }

    /// Runs the work on the instance of the cmdlet.
    fn run<F>(
        &mut self,
        ip: &mut Interp,
        out: &mut dyn Sink,
        input: Option<&Value>,
        call: F,
    ) -> R<()>
    where
        F: FnOnce(&mut dyn CmdletInstance, &mut CmdletCx<'_>) -> Result<(), RuntimeError>,
    {
        let Some(mut instance) = self.instance.take() else {
            return Ok(());
        };
        self.enter(ip);
        let result = {
            let mut cx = CmdletCx::new(
                ip,
                out,
                &self.name,
                &self.binding,
                input,
                self.expecting_input,
                self.id,
                self.index,
            );
            call(instance.as_mut(), &mut cx)
        };
        self.leave(ip);
        self.instance = Some(instance);
        match result {
            Ok(()) => Ok(()),
            Err(error) => match Flow::from(error) {
                Flow::Error(mut error) => {
                    if error.position.is_none() {
                        error.position = Some(ip.position_at(self.span));
                    }
                    Err(Flow::Error(error))
                }
                other => Err(other),
            },
        }
    }

    /// Returns whether the command takes values from the pipeline.
    fn takes_pipeline(&self) -> bool {
        self.binding.meta.params.iter().any(|p| {
            p.attrs
                .iter()
                .any(|a| a.from_pipeline || a.from_pipeline_by_name)
        })
    }
}

impl StageRun for CmdletStage {
    /// Begins the cmdlet and creates its instance.
    fn begin(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()> {
        self.instance = Some(self.cmdlet.create());
        let mut missing = ip.missing_mandatory(&self.binding, &indexmap::IndexMap::new());
        if self.expecting_input {
            let meta = self.binding.meta.clone();
            missing.retain(|name| {
                !meta
                    .params
                    .iter()
                    .find(|p| &p.name == name)
                    .is_some_and(|p| {
                        p.attrs
                            .iter()
                            .any(|a| a.from_pipeline || a.from_pipeline_by_name)
                    })
            });
        }
        if !missing.is_empty() {
            let name = self.typed_name.clone();
            let mut binding = self.binding.clone();
            ip.ensure_mandatory(&mut binding, &indexmap::IndexMap::new(), &name)?;
            self.binding = binding;
        }
        self.run(ip, out, None, |instance, cx| instance.begin(cx))
    }

    /// Processes the item with the cmdlet.
    fn process(&mut self, ip: &mut Interp, item: Value, out: &mut dyn Sink) -> R<()> {
        let saved = self.binding.values.clone();
        if self.takes_pipeline() {
            let extra = ip.bind_pipeline_item(&self.binding, &item)?;
            for (key, value) in extra {
                self.binding.values.insert(key, value);
            }
        }
        let missing = ip.missing_mandatory(&self.binding, &indexmap::IndexMap::new());
        if !missing.is_empty() {
            let name = self.typed_name.clone();
            let mut binding = self.binding.clone();
            ip.ensure_mandatory(&mut binding, &indexmap::IndexMap::new(), &name)?;
            self.binding = binding;
        }
        let result = self.run(ip, out, Some(&item), |instance, cx| instance.process(cx));
        self.binding.values = saved;
        result
    }

    /// Runs the cmdlet as the source of the pipeline.
    fn source(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()> {
        self.run(ip, out, None, |instance, cx| instance.process(cx))
    }

    /// Ends the cmdlet.
    fn end(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()> {
        self.run(ip, out, None, |instance, cx| instance.end(cx))
    }
}

/// A function, filter, script file or script block.
pub(crate) struct BlockStage {
    block: ScriptBlockRef,
    meta: Arc<CommandMeta>,
    binding: Binding,
    pub(crate) scope: Scope,
    frame: Frame,
    dot_source: bool,
    buffered: Vec<Value>,
    pub(crate) this: Option<Value>,
    cmdlet_out: Option<Arc<Mutex<CmdletOut>>>,
    saved_scopes: Option<Vec<Scope>>,
    initialized: bool,
}

impl Interp {
    /// Prepares the invocation of a function, filter, script or script
    /// block: binds the arguments and builds the frame.
    pub(crate) fn block_stage(
        &mut self,
        name: &str,
        block: &ScriptBlockRef,
        args: Vec<Arg>,
        expecting_input: bool,
        dot_source: bool,
        module: Option<String>,
    ) -> R<BlockStage> {
        let key = Arc::as_ptr(&block.ast) as usize;
        let cached = self.meta_cache.get(&key).map(|(_, meta)| meta.clone());
        let meta = match cached {
            Some(meta) => meta,
            None => {
                let meta = Arc::new(self.meta_from_block(name, block)?);
                self.meta_cache
                    .insert(key, (block.ast.clone(), meta.clone()));
                meta
            }
        };
        let binding = self.bind_command_line(&meta, args)?;
        let state = block.session_state.unwrap_or(self.frame().state);
        let mut frame = Frame::new(block.source.clone(), block.file.clone(), name);
        frame.state = state;
        frame.args = binding.unbound.clone();
        frame.expecting_input = expecting_input;
        frame.function = if module.is_some() || block.file.is_none() {
            name.to_owned()
        } else {
            String::new()
        };
        let bound = PsHashtable::new(false);
        for (key, value) in &binding.values {
            bound.insert(Value::from(key.as_str()), value.clone());
        }
        frame.bound = bound;
        let cmdlet_out = if meta.cmdlet_binding {
            let out = Arc::new(Mutex::new(CmdletOut::default()));
            frame.cmdlet_out = Some(out.clone());
            frame.cmdlet = Some(crate::cmdlet_obj::new_ps_cmdlet(
                out.clone(),
                name,
                &binding.set,
                meta.supports_should_process,
                binding.common.what_if,
            ));
            Some(out)
        } else {
            None
        };
        let scope = Scope::new(false);
        if let Some(captured) = &block.captured {
            let mut data = scope.data.write();
            for (variable, value) in captured.iter() {
                data.vars.insert(
                    fold_case(variable),
                    crate::interp::Variable {
                        name: variable.clone(),
                        cell: crate::value::new_cell(value.clone()),
                        options: crate::interp::VarOptions::default(),
                        constraint: None,
                        validators: Vec::new(),
                        description: None,
                    },
                );
            }
        }
        Ok(BlockStage {
            block: block.clone(),
            meta,
            binding,
            scope,
            frame,
            dot_source,
            buffered: Vec::new(),
            this: None,
            cmdlet_out,
            saved_scopes: None,
            initialized: false,
        })
    }
}

/// Runs one named block with its traps and flushes what `$PSCmdlet` wrote.
fn run_named(ip: &mut Interp, block: &NamedBlockAst, out: &mut dyn Sink) -> R<()> {
    match ip.exec_with_traps(&block.statements, &block.traps, out) {
        Ok(()) | Err(Flow::Return) => {}
        Err(other) => return Err(other),
    }
    ip.flush_merged(out)
}

impl BlockStage {
    /// Makes the block a method of `class`: only what `return` writes
    /// counts as its result, which is collected in the returned store.
    pub(crate) fn set_method(&mut self, class: &str) -> Arc<Mutex<Vec<Value>>> {
        let store = Arc::new(Mutex::new(Vec::new()));
        self.frame.class_name = Some(class.to_owned());
        self.frame.method_return = Some(store.clone());
        store
    }

    /// Whether the block has a `process` block (a filter counts).
    pub(crate) fn has_process(&self) -> bool {
        self.block.ast.process_block.is_some() || self.block.is_filter
    }

    /// Enters the scope of the script block.
    fn enter(&mut self, ip: &mut Interp) {
        if !self.dot_source {
            let module_scope = ip
                .module_state_scopes
                .get(&self.frame.state.0)
                .cloned()
                .filter(|_| self.frame.state != ip.frame().state);
            if let Some(module_scope) = module_scope {
                let saved = std::mem::take(&mut ip.scopes);
                if let Some(global) = saved.first().cloned() {
                    ip.scopes.push(global);
                }
                ip.scopes.push(module_scope);
                self.saved_scopes = Some(saved);
            }
            ip.scopes.push(self.scope.clone());
        }
        let mut frame = self.frame.clone();
        frame.this = self.this.clone();
        if frame.cmdlet_out.is_none() {
            frame.cmdlet_out = self.cmdlet_out.clone();
        }
        ip.frames.push(frame);
        ip.depth += 1;
    }

    /// Leaves the scope of the script block.
    fn leave(&mut self, ip: &mut Interp) {
        ip.depth = ip.depth.saturating_sub(1);
        if let Some(frame) = ip.frames.pop() {
            self.frame.input = frame.input;
        }
        if !self.dot_source {
            ip.scopes.pop();
            if let Some(saved) = self.saved_scopes.take() {
                ip.scopes = saved;
            }
        }
    }

    /// Sets the current item variable.
    fn set_underscore(&mut self, ip: &mut Interp, item: Value) {
        ip.set_plain("_", item.clone());
        ip.set_plain("PSItem", item);
    }

    /// Initializes the parameters of the script block.
    fn initialize(&mut self, ip: &mut Interp) -> R<()> {
        if self.initialized {
            return Ok(());
        }
        self.initialized = true;
        if ip.depth > crate::interp::MAX_DEPTH {
            return Err(Flow::from(
                RuntimeError::new(
                    "System.Management.Automation.ScriptCallDepthException",
                    format!(
                        "The script failed due to call depth overflow. The call depth reached {} and the maximum is {}.",
                        ip.depth,
                        crate::interp::MAX_DEPTH
                    ),
                )
                .with_id("CallDepthOverflow")
                .with_category(ErrorCategory::InvalidOperation),
            ));
        }
        let common = self.binding.common.clone();
        if common.verbose == Some(true) {
            ip.set_plain("VerbosePreference", Value::from("Continue"));
        }
        if common.debug == Some(true) {
            ip.set_plain("DebugPreference", Value::from("Continue"));
        }
        if let Some(action) = &common.error_action {
            ip.set_plain("ErrorActionPreference", Value::from(action.as_str()));
        }
        if let Some(action) = &common.warning_action {
            ip.set_plain("WarningPreference", Value::from(action.as_str()));
        }
        if let Some(action) = &common.information_action {
            ip.set_plain("InformationPreference", Value::from(action.as_str()));
        }
        if common.what_if {
            ip.set_plain("WhatIfPreference", Value::Bool(true));
        }
        let meta = self.meta.clone();
        for param in &meta.params {
            if param.common {
                continue;
            }
            let value = match self.binding.values.get(&param.name) {
                Some(value) => value.clone(),
                None => match &param.default {
                    Some(expression) => {
                        let value = ip.eval_expr(expression)?;
                        if value.is_null() {
                            value
                        } else {
                            ip.convert_parameter(param, value).map_err(Flow::from)?
                        }
                    }
                    None => ip.default_for_type(param).unwrap_or(Value::Null),
                },
            };
            ip.set_plain(&param.name, value);
            let ty = ip.declared_type(param);
            if ty.is_some() || !param.validators.is_empty() {
                ip.constrain_var(&param.name, ty, param.validators.clone());
            }
        }
        Ok(())
    }

    /// Begins the script block and runs its begin block.
    fn begin(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()> {
        self.enter(ip);
        let ast = self.block.ast.clone();
        let result = (|| -> R<()> {
            self.initialize(ip)?;
            if let Some(block) = &ast.begin_block {
                run_named(ip, block, out)?;
            }
            Ok(())
        })();
        self.leave(ip);
        result
    }

    /// Processes the item with the process block.
    fn process(&mut self, ip: &mut Interp, item: Value, out: &mut dyn Sink) -> R<()> {
        let takes_pipeline = self.meta.params.iter().any(|p| {
            p.attrs
                .iter()
                .any(|a| a.from_pipeline || a.from_pipeline_by_name)
        });
        let extra = if takes_pipeline {
            Some(ip.bind_pipeline_item(&self.binding, &item)?)
        } else {
            None
        };
        if !self.has_process() {
            self.buffered.push(item);
            return Ok(());
        }
        self.enter(ip);
        let ast = self.block.ast.clone();
        let result = (|| -> R<()> {
            self.initialize(ip)?;
            self.set_underscore(ip, item.clone());
            if let Some(values) = extra {
                for (name, value) in values {
                    ip.set_plain(&name, value);
                }
            }
            let block = ast.process_block.as_ref().or(ast.end_block.as_ref());
            if let Some(block) = block {
                run_named(ip, block, out)?;
            }
            Ok(())
        })();
        self.leave(ip);
        result
    }

    /// Runs the script block as the source of the pipeline.
    fn source(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()> {
        if !self.has_process() {
            return Ok(());
        }
        self.enter(ip);
        let ast = self.block.ast.clone();
        let result = (|| -> R<()> {
            self.initialize(ip)?;
            let block = ast.process_block.as_ref().or(ast.end_block.as_ref());
            if let Some(block) = block {
                run_named(ip, block, out)?;
            }
            Ok(())
        })();
        self.leave(ip);
        result
    }

    /// Ends the script block and runs its end block.
    fn end(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()> {
        self.enter(ip);
        let ast = self.block.ast.clone();
        let result = (|| -> R<()> {
            self.initialize(ip)?;
            if !self.block.is_filter {
                if ast.process_block.is_none() {
                    ip.frame_mut().input = Some(std::mem::take(&mut self.buffered));
                }
                if let Some(block) = &ast.end_block {
                    run_named(ip, block, out)?;
                }
            }
            Ok(())
        })();
        if let Some(clean) = &ast.clean_block {
            run_named(ip, clean, &mut Discard).ok();
        }
        self.leave(ip);
        result
    }
}

impl StageRun for BlockStage {
    /// Begins the stage of the function.
    fn begin(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()> {
        BlockStage::begin(self, ip, out)
    }

    /// Processes the item with the function.
    fn process(&mut self, ip: &mut Interp, item: Value, out: &mut dyn Sink) -> R<()> {
        BlockStage::process(self, ip, item, out)
    }

    /// Runs the function as the source of the pipeline.
    fn source(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()> {
        BlockStage::source(self, ip, out)
    }

    /// Ends the function.
    fn end(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()> {
        BlockStage::end(self, ip, out)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
