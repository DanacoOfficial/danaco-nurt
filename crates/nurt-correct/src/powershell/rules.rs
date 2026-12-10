// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::powershell::rules
// Responsibility:   Translation of PowerShell statements into Nurt statements by the translation table.
// Dependencies:     nurt_contracts, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of PowerShell statements into Nurt statements by the
//! translation table.
//!
//! A command is bound against the parameters of its table entry, a variant
//! of the entry is chosen by the bound parameters and the place of the
//! command in the pipeline, and the variant gives the Nurt stages. Every
//! translated command is reported as one correction with the rule and class
//! of the variant; every path written in Windows or registry notation is
//! reported with the path rule.

use nurt_contracts::ast::{
    Arg, AstDocument, BinOp, Exit, Expr, Head, Let, MapEntry, Pipeline as NurtPipeline, Program,
    Ref, Span, Stage as NurtStage, Statement as NurtStatement,
};
use nurt_contracts::envelope::RequestOptions;
use nurt_contracts::error::{At, Error, ErrorCode, Stage as ErrorStage};
use nurt_contracts::report::TextPosition;
use nurt_syntax::parse::Variant as SyntaxVariant;
use nurt_syntax::print::{print, print_expr};

use super::LetBinding;
use super::convert::{self, PathProblem};
use super::lex::{Positions, StrPart};
use super::script_block;
use super::syntax::{
    Command, Element, Pipeline, RawArg, Redirection, Statement, StatementKind, Value, ValueKind,
};
use super::table::{
    Absent, Cmdlet, Handler, Param, PowerShellTable, Record, Role, SetValue, ValueType, Variant,
};
use super::{Assumption, Mode, TranslateContext};
use crate::policy::Class;
use crate::record::{Correction, CorrectionKind, RuleFamily, RuleId};

/// Help topic of corrections.
pub(crate) const HELP_CORRECTIONS: &str = "help corrections";

/// Prefix written before a glob of a recursive search.
const RECURSIVE_GLOB: &str = "**/";

/// Nurt stage that runs a program.
const RUN_COMMAND: &str = "run";

/// Parameter of `run` that names the working directory.
const CWD_PARAMETER: &str = "cwd";

/// Number of the rule of the process cmdlets, `P22`.
const PROCESS_RULE_NUMBER: u8 = 22;

/// Nurt stage that changes the priority of processes.
const RENICE_COMMAND: &str = "renice";

/// Nurt stage of a web request, a read or a change by its method.
const HTTP_REQUEST: &str = "http.request";

/// Methods of a request that do not change the server, in lower case.
const READ_ONLY_METHODS: [&str; 3] = ["get", "head", "options"];

/// Nurt stage that reads a file as a whole.
const READ_COMMAND: &str = "read";

/// Nurt stage that reads a file as lines.
const LINES_COMMAND: &str = "lines";

/// Nurt stage that filters records, for `-Include` and `-Exclude`.
const FILTER_COMMAND: &str = "filter";

/// Nurt stage that keeps fields, for `ForEach-Object { $_.Name }`.
const SELECT_COMMAND: &str = "select";

/// Nurt stage that reads an entry, for `icacls P` and `attrib F`.
const INFO_COMMAND: &str = "info";

/// Nurt stage that changes attributes, for `attrib +r F`.
const ATTRIBUTES_COMMAND: &str = "attributes";

/// Field of an entry compared by `-Include` and `-Exclude`.
const NAME_FIELD: &str = "name";

/// Field of an entry compared by `Test-Path -PathType`.
const TYPE_FIELD: &str = "type";

/// Parameters of `search` for `-Context`.
const CONTEXT_ARG: &str = "context";
const BEFORE_ARG: &str = "before";
const AFTER_ARG: &str = "after";

/// Unit of `-Milliseconds`.
const MILLISECOND_UNIT: &str = "ms";

/// Unit of `-Seconds`.
const SECOND_UNIT: &str = "s";

/// Regex flag that ignores case.
const IGNORE_CASE_FLAG: &str = "i";

/// Entry of the table used for redirections, `> F` and `>> F`.
const REDIRECTION_CMDLET: &str = "Out-File";

/// Parameter of `Out-File` for `>>`.
const APPEND_PARAM: &str = "Append";

/// Parameter that suppresses the line break of written values.
const NO_NEWLINE_PARAM: &str = "NoNewline";

/// Entry of the table read by `Compare-Object` arguments.
const CONTENT_CMDLET: &str = "Get-Content";

/// Preference variables of PowerShell.
const PREFERENCE_VARIABLES: [&str; 8] = [
    "ErrorActionPreference",
    "WarningPreference",
    "VerbosePreference",
    "DebugPreference",
    "InformationPreference",
    "ProgressPreference",
    "ConfirmPreference",
    "WhatIfPreference",
];

/// Words of the language that cannot name a `let` result.
const RESERVED_NAMES: [&str; 8] = ["let", "true", "false", "null", "and", "or", "not", "in"];

/// Attribute flags of `attrib`.
const ATTRIB_FLAGS: [(&str, &str, bool); 4] = [
    ("+r", "readonly", true),
    ("-r", "readonly", false),
    ("+h", "hidden", true),
    ("-h", "hidden", false),
];

/// Result of a translated statement.
pub(crate) struct TranslatedStatement {
    pub(crate) statement: NurtStatement,
    pub(crate) effect: bool,
}

/// An alternative stage of a probable translation.
pub(crate) struct AlternativeStage {
    pub(crate) statement: usize,
    pub(crate) position: usize,
    pub(crate) stage: NurtStage,
}

/// State of one translation.
pub(crate) struct Session<'a> {
    pub(crate) table: &'a PowerShellTable,
    pub(crate) context: &'a TranslateContext<'a>,
    pub(crate) input: &'a str,
    positions: Positions,
    pub(crate) corrections: Vec<Correction>,
    pub(crate) assumptions: Vec<Assumption>,
    pub(crate) notes: Vec<Assumption>,
    pub(crate) options: RequestOptions,
    pub(crate) alternatives: Vec<AlternativeStage>,
    lets: Vec<(String, Option<String>)>,
    location: Option<String>,
    statement: usize,
}

/// Stages of a pipeline under construction.
#[derive(Default)]
struct Chain {
    head: Option<Head>,
    stages: Vec<NurtStage>,
    record: Option<String>,
    merge_next: Option<Vec<Arg>>,
    literal: Option<Value>,
    hypothetical: bool,
}

impl Chain {
    /// Pushes the stage to the pipeline.
    fn push(&mut self, stage: NurtStage) {
        if self.head.is_none() {
            self.head = Some(Head::Stage(stage));
        } else {
            self.stages.push(stage);
        }
    }

    /// Reports whether the pipeline is empty.
    fn is_empty(&self) -> bool {
        self.head.is_none()
    }

    /// Returns the number of stages of the pipeline.
    fn len(&self) -> usize {
        usize::from(self.head.is_some()) + self.stages.len()
    }

    /// Returns the last stage for modification.
    fn last_mut(&mut self) -> Option<&mut NurtStage> {
        match self.stages.last_mut() {
            Some(stage) => Some(stage),
            None => match &mut self.head {
                Some(Head::Stage(stage)) => Some(stage),
                _ => None,
            },
        }
    }

    /// Every stage, head first.
    fn all_stages(&self) -> Vec<NurtStage> {
        let head = match &self.head {
            Some(Head::Stage(stage)) => Some(stage.clone()),
            _ => None,
        };
        head.into_iter()
            .chain(self.stages.iter().cloned())
            .collect()
    }

    /// Builds the pipeline with the span.
    fn pipeline(self, span: Span) -> Option<NurtPipeline> {
        Some(NurtPipeline {
            head: self.head?,
            stages: self.stages,
            span: Some(span),
        })
    }
}

/// A parameter bound to its argument.
#[derive(Clone)]
struct BoundParam<'t> {
    param: &'t Param,
    value: Option<Value>,
    start: usize,
    end: usize,
}

/// Arguments of a command bound to the parameters of its entry.
struct Bound<'t> {
    items: Vec<BoundParam<'t>>,
}

impl<'t> Bound<'t> {
    /// Reports whether the parameter with the name was bound.
    fn has(&self, name: &str) -> bool {
        self.items
            .iter()
            .any(|item| item.param.name.eq_ignore_ascii_case(name))
    }

    /// Returns the bound parameter with the name.
    fn get(&self, name: &str) -> Option<&BoundParam<'t>> {
        self.items
            .iter()
            .find(|item| item.param.name.eq_ignore_ascii_case(name))
    }

    /// Returns the bound value of the parameter.
    fn of(&self, param: &Param) -> Option<&BoundParam<'t>> {
        self.items
            .iter()
            .find(|item| std::ptr::eq(item.param, param))
    }

    /// Returns the text of the bound parameter with the name.
    fn text_of(&self, name: &str) -> Option<String> {
        self.get(name)?.value.as_ref()?.plain_text()
    }

    /// Returns the bound parameter with the role.
    fn with_role(&self, role: Role) -> Option<&BoundParam<'t>> {
        self.items.iter().find(|item| item.param.role == Some(role))
    }
}

/// Conditions of variant selection that do not come from parameters.
#[derive(Clone, Copy)]
struct Place {
    piped: bool,
    continued: bool,
    wildcard: bool,
    registry: bool,
}

/// Arguments collected for one Nurt stage.
struct StageArgs {
    name: String,
    positional: Vec<Arg>,
    named: Vec<Arg>,
}

impl StageArgs {
    /// Creates the builder of the stage with the name.
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            positional: Vec::new(),
            named: Vec::new(),
        }
    }

    /// Reports whether the named argument is present.
    fn has_named(&self, name: &str) -> bool {
        self.named
            .iter()
            .any(|arg| arg.name.as_deref() == Some(name))
    }

    /// Places the values as a named or a positional argument.
    fn place(&mut self, arg: Option<&str>, values: Vec<Expr>) {
        match arg {
            Some(name) => self
                .named
                .extend(values.into_iter().map(|value| named(name, value))),
            None => self.positional.extend(values.into_iter().map(positional)),
        }
    }

    /// Builds the stage with the span.
    fn into_stage(self, span: Span) -> NurtStage {
        let mut args = self.positional;
        args.extend(self.named);
        NurtStage {
            name: self.name,
            args,
            span: Some(span),
        }
    }
}

/// Stages a variant builds, before they are pushed to the chain.
struct Built {
    stages: Vec<StageArgs>,
    emitted: Vec<(usize, StageArgs)>,
    extra: Vec<NurtStage>,
    run_list: Vec<Expr>,
    alternative: Option<Vec<Expr>>,
    wildcard_head: Option<NurtStage>,
    class: Class,
}

/// Builds a text expression.
pub(crate) fn text(v: impl Into<String>, span: Span) -> Expr {
    Expr::Text {
        v: v.into(),
        span: Some(span),
    }
}

/// Builds an identifier expression.
pub(crate) fn ident(v: impl Into<String>, span: Span) -> Expr {
    Expr::Ident {
        v: v.into(),
        span: Some(span),
    }
}

/// Builds a positional argument.
fn positional(value: Expr) -> Arg {
    Arg {
        name: None,
        value,
        span: None,
    }
}

/// Builds a named argument.
fn named(name: &str, value: Expr) -> Arg {
    Arg {
        name: Some(name.to_owned()),
        value,
        span: None,
    }
}

/// Canonical text of a program without the final line break.
pub(crate) fn program_text(document: &AstDocument) -> String {
    print(document, SyntaxVariant::A).trim_end().to_owned()
}

/// Canonical text of one statement.
pub(crate) fn statement_text(statement: &NurtStatement) -> String {
    program_text(&AstDocument::new(Program {
        statements: vec![statement.clone()],
    }))
}

/// Text of translated stages on one line, for the `to` member of a
/// correction.
fn fragment_text(stages: &[NurtStage]) -> String {
    let Some((first, rest)) = stages.split_first() else {
        return String::new();
    };
    let pipeline = NurtPipeline {
        head: Head::Stage(first.clone()),
        stages: rest.to_vec(),
        span: None,
    };
    statement_text(&NurtStatement::Pipeline(pipeline)).replace("\n|> ", " |> ")
}

/// Returns the text of the expression.
fn expr_text(expr: &Expr) -> String {
    print_expr(expr, SyntaxVariant::A)
}

mod translation;
#[cfg(test)]
use self::translation::*;
#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
