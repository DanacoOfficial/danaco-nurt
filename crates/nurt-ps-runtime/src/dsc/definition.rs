// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::dsc::definition
// Responsibility:   Defining and running a configuration, and the keywords Node and the resource names.
// Dependencies:     nurt_ps_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A `configuration` becomes a function whose parameters are its own plus
//! `-OutputPath` and `-ConfigurationData`, and whose body is the statement
//! again, marked as the invocation. Running the invocation collects the
//! resources and writes the documents.

use std::sync::Arc;

use nurt_ps_syntax::ast::{
    BlockKind, CommandAst, CommandBaseAst, CommandElementAst, ConfigurationDefinitionAst,
    ExpressionAst, NamedBlockAst, ParamBlockAst, PipelineAst, PipelineBaseAst, ScriptBlockAst,
    StatementAst,
};

use super::{Collector, DEFAULT_NODE, MofValue, RESOURCES, Resource, canonical_kind, mof};
use crate::error::RuntimeError;
use crate::interp::{Discard, Flow, Interp, R, Sink};
use crate::psobject::PsObject;
use crate::value::{PsHashtable, ScriptBlockValue, Value};

/// The parameters every configuration gets besides its own.
const EXTRA_PARAMETERS: &str = "param([string]$OutputPath, [hashtable]$ConfigurationData)";

/// The text of a constant expression, such as the name of a configuration.
fn constant_text(expression: &ExpressionAst) -> String {
    match expression {
        ExpressionAst::StringConstant(node) => node.value.clone(),
        _ => String::new(),
    }
}

/// The script block literal at the end of a command, and the expressions
/// before it, after the command name.
fn split_block(command: &CommandAst) -> Option<(Vec<&ExpressionAst>, Arc<ScriptBlockAst>)> {
    let (last, before) = command.command_elements.split_last()?;
    let CommandElementAst::Expression(ExpressionAst::ScriptBlock(block)) = last else {
        return None;
    };
    let arguments = before
        .iter()
        .skip(1)
        .filter_map(|element| match element {
            CommandElementAst::Expression(expression) => Some(expression),
            CommandElementAst::Parameter(_) => None,
        })
        .collect();
    Some((arguments, block.script_block.clone()))
}

/// The property a statement of a resource block sets: `Name = value`.
fn property_of(statement: &StatementAst) -> Option<(&str, &ExpressionAst)> {
    let StatementAst::Pipeline(PipelineBaseAst::Pipeline(pipeline)) = statement else {
        return None;
    };
    let [CommandBaseAst::Command(command)] = pipeline.pipeline_elements.as_slice() else {
        return None;
    };
    match command.command_elements.as_slice() {
        [
            _,
            CommandElementAst::Expression(ExpressionAst::StringConstant(equals)),
            CommandElementAst::Expression(value),
        ] if equals.value == "=" => Some((command.command_name()?, value)),
        _ => None,
    }
}

impl Interp {
    /// Defines the function that runs the configuration `node`.
    pub(crate) fn define_configuration(&mut self, node: &ConfigurationDefinitionAst) -> R<()> {
        let name = constant_text(&node.instance_name);
        let mut body = (*node.body).clone();
        let mut parameters = body
            .param_block
            .take()
            .map(|block| block.parameters)
            .unwrap_or_default();
        let extra = crate::parse::parse_text(EXTRA_PARAMETERS)?;
        if let Some(block) = &extra.ast.param_block {
            parameters.extend(block.parameters.iter().cloned());
        }
        let invocation = ConfigurationDefinitionAst {
            span: node.span,
            instance_name: node.instance_name.clone(),
            body: Arc::new(body),
            invocation: true,
        };
        let ast = ScriptBlockAst {
            span: node.span,
            using_statements: Vec::new(),
            attributes: Vec::new(),
            param_block: Some(ParamBlockAst {
                span: node.span,
                attributes: Vec::new(),
                parameters,
            }),
            dynamic_param_block: None,
            begin_block: None,
            process_block: None,
            end_block: Some(NamedBlockAst {
                span: node.span,
                kind: BlockKind::End,
                unnamed: true,
                statements: vec![StatementAst::Configuration(invocation)],
                traps: Vec::new(),
            }),
            clean_block: None,
            script_requirements: None,
        };
        let frame = self.frame();
        let block = Arc::new(ScriptBlockValue {
            ast: Arc::new(ast),
            source: frame.source.clone(),
            file: frame.file.clone(),
            session_state: Some(frame.state),
            is_filter: false,
            captured: None,
        });
        self.define_function(&name, block, false);
        Ok(())
    }

    /// Runs a configuration: collects the resources of its body and writes
    /// one document per node into `-OutputPath`; the files are the output.
    pub(crate) fn run_configuration(
        &mut self,
        node: &ConfigurationDefinitionAst,
        sink: &mut dyn Sink,
    ) -> R<()> {
        let name = constant_text(&node.instance_name);
        if let Some(Value::Hashtable(data)) = self.lookup_var("ConfigurationData")
            && let Some(nodes) = data.get_str("AllNodes")
        {
            self.set_plain("AllNodes", nodes);
        }
        self.dsc = Some(Collector::new(&name));
        let result = self.run_statements_of(&node.body);
        let collector = self.dsc.take();
        result?;
        let Some(collector) = collector else {
            return Ok(());
        };
        let directory = match self.lookup_var("OutputPath") {
            Some(value) if !value.is_null() => self.text_of(&value),
            _ => format!("{}/{}", self.location.path, name),
        };
        let paths = self.write_documents(&collector, &directory)?;
        for path in paths {
            let command = format!("Get-Item -LiteralPath '{}'", path.replace('\'', "''"));
            for value in self.run_text_in_scope(&command)? {
                sink.emit(self, value)?;
            }
        }
        Ok(())
    }

    /// Writes the document of every node of `collector` and returns the paths.
    fn write_documents(&mut self, collector: &Collector, directory: &str) -> R<Vec<String>> {
        let folder = self.resolve_fs_path(directory);
        std::fs::create_dir_all(&folder).map_err(|error| io_error(&folder, &error))?;
        let mut nodes = collector.nodes.clone();
        if nodes.is_empty() {
            nodes.push(DEFAULT_NODE.to_owned());
        }
        let mut paths = Vec::new();
        for node in nodes {
            let resources: Vec<&Resource> = collector
                .resources
                .iter()
                .filter(|(owner, _)| *owner == node)
                .map(|(_, resource)| resource)
                .collect();
            let path = folder.join(format!("{node}.mof"));
            std::fs::write(&path, mof::write(&collector.name, &node, &resources))
                .map_err(|error| io_error(&path, &error))?;
            paths.push(path.to_string_lossy().into_owned());
        }
        Ok(paths)
    }

    /// Runs the statements of a script block in the current scope.
    fn run_statements_of(&mut self, block: &ScriptBlockAst) -> R<()> {
        match &block.end_block {
            Some(end) => self.exec_with_traps(&end.statements, &end.traps, &mut Discard),
            None => Ok(()),
        }
    }

    /// Handles the keywords of a configuration body: `Node`, a resource name
    /// and `Import-DscResource`. Returns whether the pipeline was one.
    pub(crate) fn try_dsc_keyword(&mut self, pipeline: &PipelineAst) -> R<bool> {
        let [CommandBaseAst::Command(command)] = pipeline.pipeline_elements.as_slice() else {
            return Ok(false);
        };
        let Some(name) = command.command_name() else {
            return Ok(false);
        };
        if name.eq_ignore_ascii_case("Import-DscResource") {
            return Ok(true);
        }
        if name.eq_ignore_ascii_case("Node") {
            self.dsc_node(command)?;
            return Ok(true);
        }
        match RESOURCES
            .iter()
            .find(|(kind, _)| kind.eq_ignore_ascii_case(name))
        {
            Some((kind, _)) => {
                self.dsc_resource(kind, command)?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// `Node name, name { … }`: runs the block once per node with `$Node` set.
    fn dsc_node(&mut self, command: &CommandAst) -> R<()> {
        let (arguments, block) = split_block(command)
            .ok_or_else(|| Flow::from(RuntimeError::runtime("Node needs a statement block.")))?;
        let mut names = Vec::new();
        for expression in arguments {
            let value = self.eval_expr(expression)?;
            names.extend(self.texts_of(&value));
        }
        for name in names {
            let entry = self.node_entry(&name);
            self.set_plain("Node", entry);
            let previous = match self.dsc.as_mut() {
                Some(collector) => {
                    if !collector.nodes.contains(&name) {
                        collector.nodes.push(name.clone());
                    }
                    std::mem::replace(&mut collector.node, name.clone())
                }
                None => DEFAULT_NODE.to_owned(),
            };
            let result = self.run_statements_of(&block);
            if let Some(collector) = self.dsc.as_mut() {
                collector.node = previous;
            }
            result?;
        }
        Ok(())
    }

    /// `File Name { Property = value … }`: collects the resource.
    fn dsc_resource(&mut self, kind: &str, command: &CommandAst) -> R<()> {
        let (arguments, block) = split_block(command).ok_or_else(|| {
            Flow::from(RuntimeError::runtime(format!(
                "The resource {kind} needs a name and a statement block."
            )))
        })?;
        let Some(name_expression) = arguments.first() else {
            return Err(Flow::from(RuntimeError::runtime(format!(
                "The resource {kind} needs a name."
            ))));
        };
        let name_value = self.eval_expr(name_expression)?;
        let name = self.text_of(&name_value);
        let mut props = Vec::new();
        if let Some(end) = &block.end_block {
            for statement in &end.statements {
                if let Some((key, expression)) = property_of(statement) {
                    let value = self.eval_expr(expression)?;
                    props.push((key.to_owned(), self.mof_value(&value)));
                } else {
                    self.exec_statement(statement, &mut Discard)?;
                }
            }
        }
        let kind = canonical_kind(kind).unwrap_or(kind).to_owned();
        if let Some(collector) = self.dsc.as_mut() {
            let node = collector.node.clone();
            if !collector.nodes.contains(&node) {
                collector.nodes.push(node.clone());
            }
            collector
                .resources
                .push((node, Resource { kind, name, props }));
        }
        Ok(())
    }

    /// The hashtable `$Node` holds: the entry of `$AllNodes` with the name, or
    /// a table that has only the name.
    fn node_entry(&mut self, name: &str) -> Value {
        if let Some(Value::Array(items)) = self.lookup_var("AllNodes") {
            for item in items.to_vec() {
                if let Value::Hashtable(table) = &item
                    && let Some(found) = table.get_str("NodeName")
                    && self.text_of(&found).eq_ignore_ascii_case(name)
                {
                    return item;
                }
            }
        }
        let table = PsHashtable::new(true);
        table.insert(Value::from("NodeName"), Value::from(name));
        Value::Hashtable(table)
    }

    /// The texts of a value, an array giving one per item.
    fn texts_of(&mut self, value: &Value) -> Vec<String> {
        match value {
            Value::Array(items) => items.to_vec().iter().map(|v| self.text_of(v)).collect(),
            other => vec![self.text_of(other)],
        }
    }

    /// A property value as the document keeps it.
    pub(crate) fn mof_value(&mut self, value: &Value) -> MofValue {
        match value {
            Value::Bool(flag) => MofValue::Bool(*flag),
            Value::Switch(flag) => MofValue::Bool(*flag),
            Value::Array(items) => {
                MofValue::List(items.to_vec().iter().map(|v| self.mof_value(v)).collect())
            }
            Value::ScriptBlock(block) => {
                MofValue::Text(crate::convert::script_block_text(block).trim().to_owned())
            }
            other if other.is_numeric() => MofValue::Number(self.text_of(other)),
            other => MofValue::Text(self.text_of(other)),
        }
    }

    /// An object with the notes `pairs`, as `[pscustomobject]@{…}`.
    pub(crate) fn custom_object(pairs: Vec<(String, Value)>) -> Value {
        let object = PsObject::custom();
        for (name, value) in pairs {
            object.set_note(&name, value);
        }
        Value::Object(Arc::new(object))
    }
}

/// The error of a file operation on `path`.
fn io_error(path: &std::path::Path, error: &std::io::Error) -> Flow {
    Flow::from(
        RuntimeError::new(
            "System.IO.IOException",
            format!("{}: {error}", path.display()),
        )
        .with_id("DscFileError"),
    )
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
