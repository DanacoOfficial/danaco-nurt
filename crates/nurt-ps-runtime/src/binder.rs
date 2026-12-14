// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::binder
// Responsibility:   Parameter metadata, validation attributes and parameter binding.
// Dependencies:     nurt_ps_syntax, indexmap
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parameter binding.
//!
//! One binder serves functions, script blocks and cmdlets written in Rust.
//! The metadata of a function comes from its `param` block and attributes,
//! the metadata of a cmdlet from [`CmdletInfo`]. Binding resolves named
//! parameters (exact name, alias, unique prefix), assigns positional
//! arguments, selects a parameter set, converts and validates the values and
//! binds pipeline objects by value and by property name.

use std::sync::Arc;

use indexmap::IndexMap;
use nurt_ps_syntax::ast::{AttributeAst, AttributeBaseAst, ExpressionAst, ParameterAst};

use crate::cmdlet::{CmdletInfo, ConfirmImpact};
use crate::convert::{Prim, int_of, prim_of};
use crate::error::{ErrorCategory, RuntimeError};
use crate::interp::{Flow, Interp, R, rt_err};
use crate::types::TypeRef;
use crate::value::{ScriptBlockRef, Value, fold_case};

/// The name of the parameter set of parameters that belong to every set.
pub(crate) const ALL_SETS: &str = "__AllParameterSets";

/// The type of a parameter.
#[derive(Clone)]
pub(crate) enum ParamType {
    /// A resolved type.
    Resolved(TypeRef),
    /// A type name resolved when the value is converted.
    Text(String),
}

/// A validation attribute.
#[derive(Clone)]
pub(crate) enum Validator {
    /// `[ValidateRange(min, max)]`.
    Range {
        /// Lower bound.
        min: Option<Value>,
        /// Upper bound.
        max: Option<Value>,
    },
    /// `[ValidateSet('a','b')]`.
    Set {
        /// The allowed values.
        values: Vec<Value>,
        /// Whether case is ignored.
        ignore_case: bool,
    },
    /// `[ValidatePattern('regex')]`.
    Pattern {
        /// The pattern.
        pattern: String,
        /// Regex options.
        options: String,
    },
    /// `[ValidateScript({ … })]`.
    Script {
        /// The block.
        block: ScriptBlockRef,
    },
    /// `[ValidateNotNull()]`.
    NotNull,
    /// `[ValidateNotNullOrEmpty()]`.
    NotNullOrEmpty,
    /// `[ValidateNotNullOrWhiteSpace()]`.
    NotNullOrWhiteSpace,
    /// `[ValidateCount(min, max)]`.
    Count {
        /// Fewest elements.
        min: i64,
        /// Most elements.
        max: i64,
    },
    /// `[ValidateLength(min, max)]`.
    Length {
        /// Shortest text.
        min: i64,
        /// Longest text.
        max: i64,
    },
}

/// One `[Parameter()]` attribute.
#[derive(Clone, Debug)]
pub(crate) struct ParamAttr {
    /// The parameter set.
    pub(crate) set: String,
    /// `Position`.
    pub(crate) position: Option<u32>,
    /// `Mandatory`.
    pub(crate) mandatory: bool,
    /// `ValueFromPipeline`.
    pub(crate) from_pipeline: bool,
    /// `ValueFromPipelineByPropertyName`.
    pub(crate) from_pipeline_by_name: bool,
    /// `ValueFromRemainingArguments`.
    pub(crate) from_remaining: bool,
    /// `HelpMessage`.
    pub(crate) help: Option<String>,
}

impl Default for ParamAttr {
    /// Returns the default attribute of a parameter that belongs to all sets.
    fn default() -> Self {
        ParamAttr {
            set: ALL_SETS.to_owned(),
            position: None,
            mandatory: false,
            from_pipeline: false,
            from_pipeline_by_name: false,
            from_remaining: false,
            help: None,
        }
    }
}

/// A parameter of a command.
#[derive(Clone)]
pub(crate) struct ParamMeta {
    /// Declared name.
    pub(crate) name: String,
    /// `[Alias()]` names.
    pub(crate) aliases: Vec<String>,
    /// Type.
    pub(crate) ty: Option<ParamType>,
    /// Whether the parameter is a switch.
    pub(crate) is_switch: bool,
    /// `[Parameter()]` attributes, one per set.
    pub(crate) attrs: Vec<ParamAttr>,
    /// Validation attributes.
    pub(crate) validators: Vec<Arc<Validator>>,
    /// Default value expression of a function parameter.
    pub(crate) default: Option<ExpressionAst>,
    /// `[AllowNull()]`.
    pub(crate) allow_null: bool,
    /// `[AllowEmptyString()]`.
    pub(crate) allow_empty_string: bool,
    /// `[AllowEmptyCollection()]`.
    pub(crate) allow_empty_collection: bool,
    /// Whether the parameter is a common parameter.
    pub(crate) common: bool,
    /// Explicit or implicit position.
    pub(crate) position: Option<u32>,
}

impl ParamMeta {
    /// Returns the attribute of the parameter in the set.
    fn attr_for(&self, set: &str) -> Option<&ParamAttr> {
        self.attrs
            .iter()
            .find(|attr| attr.set == set)
            .or_else(|| self.attrs.iter().find(|attr| attr.set == ALL_SETS))
    }

    /// Returns whether the parameter belongs to the set.
    fn in_set(&self, set: &str) -> bool {
        self.attrs.is_empty()
            || self
                .attrs
                .iter()
                .any(|attr| attr.set == ALL_SETS || attr.set == set)
    }

    /// Returns whether the parameter is mandatory in the set.
    fn mandatory_in(&self, set: &str) -> bool {
        self.attr_for(set).is_some_and(|attr| attr.mandatory)
    }

    /// Returns whether the parameter accepts values from the pipeline.
    fn accepts_pipeline(&self) -> bool {
        self.attrs
            .iter()
            .any(|attr| attr.from_pipeline || attr.from_pipeline_by_name)
    }
}

/// The metadata of a command.
#[derive(Clone)]
pub(crate) struct CommandMeta {
    /// Name of the command.
    pub(crate) name: String,
    /// Parameters, common ones last.
    pub(crate) params: Vec<ParamMeta>,
    /// `DefaultParameterSetName`.
    pub(crate) default_set: Option<String>,
    /// Whether the command binds like a cmdlet (`[CmdletBinding()]` or a
    /// `[Parameter()]` attribute).
    pub(crate) cmdlet_binding: bool,
    /// `SupportsShouldProcess`.
    pub(crate) supports_should_process: bool,
    /// `ConfirmImpact`.
    pub(crate) confirm_impact: ConfirmImpact,
}

/// An argument of a command invocation.
#[derive(Clone, Debug)]
pub(crate) enum Arg {
    /// `-Name` or `-Name:value`.
    Param {
        /// The name without the dash.
        name: String,
        /// The value written after a colon.
        value: Option<Value>,
        /// The text as written.
        raw: String,
    },
    /// A positional value.
    Value(Value),
}

/// Values of the common parameters of a command.
#[derive(Clone, Debug, Default)]
pub(crate) struct CommonParams {
    /// `-Verbose`.
    pub(crate) verbose: Option<bool>,
    /// `-Debug`.
    pub(crate) debug: Option<bool>,
    /// `-ErrorAction`.
    pub(crate) error_action: Option<String>,
    /// `-WarningAction`.
    pub(crate) warning_action: Option<String>,
    /// `-InformationAction`.
    pub(crate) information_action: Option<String>,
    /// `-ErrorVariable`.
    pub(crate) error_variable: Option<String>,
    /// `-WarningVariable`.
    pub(crate) warning_variable: Option<String>,
    /// `-InformationVariable`.
    pub(crate) information_variable: Option<String>,
    /// `-OutVariable`.
    pub(crate) out_variable: Option<String>,
    /// `-PipelineVariable`.
    pub(crate) pipeline_variable: Option<String>,
    /// `-WhatIf`.
    pub(crate) what_if: bool,
    /// `-Confirm`.
    pub(crate) confirm: Option<bool>,
}

/// The result of binding the command line.
#[derive(Clone)]
pub(crate) struct Binding {
    /// The metadata bound against.
    pub(crate) meta: Arc<CommandMeta>,
    /// Bound values by declared name.
    pub(crate) values: IndexMap<String, Value>,
    /// The parameter sets still possible.
    pub(crate) candidates: Vec<String>,
    /// The selected set.
    pub(crate) set: String,
    /// Common parameters.
    pub(crate) common: CommonParams,
    /// Arguments no parameter took (`$args` of a simple function).
    pub(crate) unbound: Vec<Value>,
}

const COMMON_PARAMETERS: &[(&str, &str, &[&str])] = &[
    ("Verbose", "switch", &["vb"]),
    ("Debug", "switch", &["db"]),
    ("ErrorAction", "string", &["ea"]),
    ("WarningAction", "string", &["wa"]),
    ("InformationAction", "string", &["infa"]),
    ("ProgressAction", "string", &["proga"]),
    ("ErrorVariable", "string", &["ev"]),
    ("WarningVariable", "string", &["wv"]),
    ("InformationVariable", "string", &["iv"]),
    ("OutVariable", "string", &["ov"]),
    ("OutBuffer", "int", &["ob"]),
    ("PipelineVariable", "string", &["pv"]),
];

/// Builds the binding error with the identifier and the message.
fn bind_error(id: &str, message: String) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.ParameterBindingException",
        message,
    )
    .with_id(id)
    .with_category(ErrorCategory::InvalidArgument)
}

/// Builds the error for the failed validation of the parameter.
fn validation_error(parameter: &str, detail: &str) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.ParameterBindingValidationException",
        format!("Cannot validate argument on parameter '{parameter}'. {detail}"),
    )
    .with_id("ParameterArgumentValidationError")
    .with_category(ErrorCategory::InvalidData)
}

/// Returns the name of the attribute.
fn attribute_name(attribute: &AttributeAst) -> String {
    let full = attribute.type_name.full_name();
    let short = full
        .rsplit('.')
        .next()
        .unwrap_or(&full)
        .to_ascii_lowercase();
    short
        .strip_suffix("attribute")
        .map_or(short.clone(), str::to_owned)
}

impl ParamMeta {
    /// Creates the metadata of the parameter with the name.
    fn new(name: &str) -> ParamMeta {
        ParamMeta {
            name: name.to_owned(),
            aliases: Vec::new(),
            ty: None,
            is_switch: false,
            attrs: Vec::new(),
            validators: Vec::new(),
            default: None,
            allow_null: false,
            allow_empty_string: false,
            allow_empty_collection: false,
            common: false,
            position: None,
        }
    }
}

impl Interp {
    /// Metadata of a cmdlet.
    pub(crate) fn meta_from_cmdlet(&self, info: &CmdletInfo) -> CommandMeta {
        let mut params = Vec::new();
        for spec in &info.parameters {
            let mut meta = ParamMeta::new(spec.name);
            meta.aliases = spec
                .aliases
                .iter()
                .map(|alias| (*alias).to_owned())
                .collect();
            meta.is_switch = spec.is_switch();
            meta.ty = if meta.is_switch {
                None
            } else {
                Some(ParamType::Text(spec.type_name.to_owned()))
            };
            let sets: Vec<String> = if spec.parameter_sets.is_empty() {
                vec![ALL_SETS.to_owned()]
            } else {
                spec.parameter_sets
                    .iter()
                    .map(|s| (*s).to_owned())
                    .collect()
            };
            for set in sets {
                meta.attrs.push(ParamAttr {
                    set,
                    position: spec.position,
                    mandatory: spec.mandatory,
                    from_pipeline: spec.from_pipeline,
                    from_pipeline_by_name: spec.from_pipeline_by_property_name,
                    from_remaining: spec.from_remaining_arguments,
                    help: None,
                });
            }
            meta.position = spec.position;
            if !spec.validate_set.is_empty() {
                meta.validators.push(Arc::new(Validator::Set {
                    values: spec.validate_set.iter().map(|v| Value::from(*v)).collect(),
                    ignore_case: true,
                }));
            }
            params.push(meta);
        }
        let mut command = CommandMeta {
            name: info.name.to_owned(),
            params,
            default_set: info.default_parameter_set.map(str::to_owned),
            cmdlet_binding: true,
            supports_should_process: info.supports_should_process,
            confirm_impact: info.confirm_impact,
        };
        add_common_parameters(&mut command);
        command
    }

    /// Metadata of a function or script block.
    pub(crate) fn meta_from_block(&mut self, name: &str, block: &ScriptBlockRef) -> R<CommandMeta> {
        let mut command = CommandMeta {
            name: name.to_owned(),
            params: Vec::new(),
            default_set: None,
            cmdlet_binding: false,
            supports_should_process: false,
            confirm_impact: ConfirmImpact::Medium,
        };
        let ast = &block.ast;
        let mut positional_binding = true;
        let attributes: Vec<&AttributeAst> = ast
            .attributes
            .iter()
            .chain(ast.param_block.iter().flat_map(|p| p.attributes.iter()))
            .collect();
        for attribute in attributes {
            if attribute_name(attribute) == "cmdletbinding" {
                command.cmdlet_binding = true;
                for named in &attribute.named_arguments {
                    let value = self.eval_expr(&named.argument)?;
                    match named.argument_name.to_ascii_lowercase().as_str() {
                        "supportsshouldprocess" => {
                            command.supports_should_process = self.truth(&value);
                        }
                        "confirmimpact" => {
                            command.confirm_impact =
                                match self.text_of(&value).to_ascii_lowercase().as_str() {
                                    "none" => ConfirmImpact::None,
                                    "low" => ConfirmImpact::Low,
                                    "high" => ConfirmImpact::High,
                                    _ => ConfirmImpact::Medium,
                                };
                        }
                        "defaultparametersetname" => {
                            command.default_set = Some(self.text_of(&value));
                        }
                        "positionalbinding" => positional_binding = self.truth(&value),
                        _ => {}
                    }
                }
            }
        }
        if let Some(block_params) = &ast.param_block {
            for parameter in &block_params.parameters {
                let meta = self.meta_from_parameter(parameter)?;
                if meta.attrs.iter().any(|attr| {
                    attr.set != ALL_SETS
                        || attr.mandatory
                        || attr.position.is_some()
                        || attr.from_pipeline
                        || attr.from_pipeline_by_name
                }) || has_parameter_attribute(parameter)
                {
                    command.cmdlet_binding = true;
                }
                command.params.push(meta);
            }
        }
        let any_explicit = command.params.iter().any(|p| p.position.is_some());
        if positional_binding {
            let mut next = command
                .params
                .iter()
                .filter_map(|p| p.position)
                .max()
                .map_or(0, |max| max + 1);
            if !any_explicit {
                next = 0;
            }
            for param in &mut command.params {
                if param.position.is_none() && !param.is_switch {
                    param.position = Some(next);
                    next += 1;
                }
            }
        }
        if command.cmdlet_binding {
            add_common_parameters(&mut command);
        }
        Ok(command)
    }

    /// Metadata of one parameter of a `param` block.
    pub(crate) fn meta_from_parameter(&mut self, parameter: &ParameterAst) -> R<ParamMeta> {
        let mut meta = ParamMeta::new(&parameter.name.variable_path.name);
        meta.default = parameter.default_value.clone();
        for attribute in &parameter.attributes {
            match attribute {
                AttributeBaseAst::TypeConstraint(constraint) => {
                    let ty = self.resolve_type(&constraint.type_name)?;
                    meta.is_switch =
                        ty.full_name() == "System.Management.Automation.SwitchParameter";
                    meta.ty = Some(ParamType::Resolved(ty));
                }
                AttributeBaseAst::Attribute(attribute) => {
                    self.apply_parameter_attribute(&mut meta, attribute)?;
                }
            }
        }
        if meta.attrs.iter().all(|attr| attr.position.is_none()) {
            meta.position = None;
        } else {
            meta.position = meta.attrs.iter().find_map(|attr| attr.position);
        }
        Ok(meta)
    }

    /// Applies the parameter attribute to the metadata.
    fn apply_parameter_attribute(
        &mut self,
        meta: &mut ParamMeta,
        attribute: &AttributeAst,
    ) -> R<()> {
        let name = attribute_name(attribute);
        if name == "parameter" {
            let mut attr = ParamAttr::default();
            for named in &attribute.named_arguments {
                let value = if named.expression_omitted {
                    Value::Bool(true)
                } else {
                    self.eval_expr(&named.argument)?
                };
                match named.argument_name.to_ascii_lowercase().as_str() {
                    "mandatory" => attr.mandatory = self.truth(&value),
                    "position" => {
                        attr.position = int_of(&value).and_then(|n| u32::try_from(n).ok())
                    }
                    "valuefrompipeline" => attr.from_pipeline = self.truth(&value),
                    "valuefrompipelinebypropertyname" => {
                        attr.from_pipeline_by_name = self.truth(&value)
                    }
                    "valuefromremainingarguments" => attr.from_remaining = self.truth(&value),
                    "parametersetname" => attr.set = self.text_of(&value),
                    "helpmessage" => attr.help = Some(self.text_of(&value)),
                    _ => {}
                }
            }
            meta.attrs.push(attr);
            return Ok(());
        }
        if name == "alias" {
            for argument in &attribute.positional_arguments {
                let value = self.eval_expr(argument)?;
                match &value {
                    Value::Array(array) => {
                        for item in array.to_vec() {
                            meta.aliases.push(self.text_of(&item));
                        }
                    }
                    other => meta.aliases.push(self.text_of(other)),
                }
            }
            return Ok(());
        }
        match name.as_str() {
            "allownull" => meta.allow_null = true,
            "allowemptystring" => meta.allow_empty_string = true,
            "allowemptycollection" => meta.allow_empty_collection = true,
            _ => {
                if let Some(validator) = self.build_validator(attribute)? {
                    meta.validators.push(Arc::new(validator));
                }
            }
        }
        Ok(())
    }

    /// Builds the validator an attribute describes; `None` for other
    /// attributes.
    pub(crate) fn build_validator(&mut self, attribute: &AttributeAst) -> R<Option<Validator>> {
        let name = attribute_name(attribute);
        let mut args = Vec::new();
        for argument in &attribute.positional_arguments {
            args.push(self.eval_expr(argument)?);
        }
        let mut named = Vec::new();
        for argument in &attribute.named_arguments {
            let value = if argument.expression_omitted {
                Value::Bool(true)
            } else {
                self.eval_expr(&argument.argument)?
            };
            named.push((argument.argument_name.to_ascii_lowercase(), value));
        }
        let validator = match name.as_str() {
            "validaterange" => match args.as_slice() {
                [Value::String(kind)] => {
                    let zero = Value::Int32(0);
                    match kind.to_ascii_lowercase().as_str() {
                        "positive" => Validator::Range {
                            min: Some(Value::Double(f64::MIN_POSITIVE)),
                            max: None,
                        },
                        "negative" => Validator::Range {
                            min: None,
                            max: Some(Value::Double(-f64::MIN_POSITIVE)),
                        },
                        "nonnegative" => Validator::Range {
                            min: Some(zero),
                            max: None,
                        },
                        "nonpositive" => Validator::Range {
                            min: None,
                            max: Some(zero),
                        },
                        _ => return Err(rt_err("The ValidateRange kind is not valid.")),
                    }
                }
                [low, high] => Validator::Range {
                    min: Some(low.clone()),
                    max: Some(high.clone()),
                },
                _ => return Err(rt_err("ValidateRange needs a minimum and a maximum.")),
            },
            "validateset" => {
                let mut values = Vec::new();
                for arg in &args {
                    match arg {
                        Value::Array(array) => values.extend(array.to_vec()),
                        other => values.push(other.clone()),
                    }
                }
                let ignore_case = named
                    .iter()
                    .find(|(n, _)| n == "ignorecase")
                    .is_none_or(|(_, v)| self.truth(v));
                Validator::Set {
                    values,
                    ignore_case,
                }
            }
            "validatepattern" => {
                let pattern = args.first().map(|v| self.text_of(v)).unwrap_or_default();
                let options = named
                    .iter()
                    .find(|(n, _)| n == "options")
                    .map(|(_, v)| self.text_of(v))
                    .unwrap_or_default();
                Validator::Pattern { pattern, options }
            }
            "validatescript" => match args.first() {
                Some(Value::ScriptBlock(block)) => Validator::Script {
                    block: block.clone(),
                },
                _ => return Err(rt_err("ValidateScript needs a script block.")),
            },
            "validatenotnull" => Validator::NotNull,
            "validatenotnullorempty" => Validator::NotNullOrEmpty,
            "validatenotnullorwhitespace" => Validator::NotNullOrWhiteSpace,
            "validatecount" => Validator::Count {
                min: num_traits::AsPrimitive::<i64>::as_(
                    args.first().and_then(int_of).unwrap_or(0),
                ),
                max: num_traits::AsPrimitive::<i64>::as_(
                    args.get(1).and_then(int_of).unwrap_or(i64::MAX as i128),
                ),
            },
            "validatelength" => Validator::Length {
                min: num_traits::AsPrimitive::<i64>::as_(
                    args.first().and_then(int_of).unwrap_or(0),
                ),
                max: num_traits::AsPrimitive::<i64>::as_(
                    args.get(1).and_then(int_of).unwrap_or(i64::MAX as i128),
                ),
            },
            _ => return Ok(None),
        };
        Ok(Some(validator))
    }

    /// Checks `value` against a validator; the error is the detail text.
    pub(crate) fn check_validator(
        &mut self,
        validator: &Validator,
        value: &Value,
    ) -> Result<(), String> {
        let elements: Vec<Value> = match value {
            Value::Array(array) => array.to_vec(),
            other => vec![other.clone()],
        };
        match validator {
            Validator::NotNull => {
                if value.is_null() {
                    return Err("The argument is null. Provide a valid value for the argument, and then try the command again.".to_owned());
                }
                if let Value::Array(array) = value
                    && array.to_vec().iter().any(Value::is_null)
                {
                    return Err("The argument is null. Provide a valid value for the argument, and then try the command again.".to_owned());
                }
            }
            Validator::NotNullOrEmpty => {
                let empty = match value {
                    Value::Null | Value::AutomationNull => true,
                    Value::String(text) => text.is_empty(),
                    Value::Array(array) => array.is_empty(),
                    _ => false,
                };
                if empty {
                    return Err("The argument is null or empty. Provide an argument that is not null or empty, and then try the command again.".to_owned());
                }
            }
            Validator::NotNullOrWhiteSpace => {
                let empty = match value {
                    Value::Null | Value::AutomationNull => true,
                    Value::String(text) => text.trim().is_empty(),
                    Value::Array(array) => array.is_empty(),
                    _ => false,
                };
                if empty {
                    return Err("The argument is null, empty, or contains only white space. Provide an argument that is not null, empty, or only white space, and then try the command again.".to_owned());
                }
            }
            Validator::Count { min, max } => {
                let count = num_traits::AsPrimitive::<i64>::as_(elements.len());
                if count < *min {
                    return Err(format!(
                        "The number of provided arguments ({count}) is fewer than the minimum number of allowed arguments ({min}). Specify more than {min} arguments and then try the command again."
                    ));
                }
                if count > *max {
                    return Err(format!(
                        "The number of provided arguments ({count}) exceeds the maximum number of allowed arguments ({max}). Specify less than {max} arguments and then try the command again."
                    ));
                }
            }
            Validator::Length { min, max } => {
                for item in &elements {
                    let text = self.text_of(item);
                    let length = num_traits::AsPrimitive::<i64>::as_(text.chars().count());
                    if length < *min {
                        return Err(format!(
                            "The character length of the {length} argument is too short. Specify an argument with a length that is greater than or equal to \"{min}\", and then try the command again."
                        ));
                    }
                    if length > *max {
                        return Err(format!(
                            "The character length of the {length} argument is too long. Shorten the character length of the argument so it is fewer than or equal to \"{max}\" characters, and then try the command again."
                        ));
                    }
                }
            }
            Validator::Range { min, max } => {
                for item in &elements {
                    if let Some(low) = min {
                        let order = self
                            .compare_ordering(item, low, false)
                            .map_err(|e| e.message)?;
                        if order == std::cmp::Ordering::Less {
                            let shown = self.text_of(item);
                            let bound = self.text_of(low);
                            return Err(format!(
                                "The {shown} argument is less than the minimum allowed range of {bound}. Supply an argument that is greater than or equal to {bound} and then try the command again."
                            ));
                        }
                    }
                    if let Some(high) = max {
                        let order = self
                            .compare_ordering(item, high, false)
                            .map_err(|e| e.message)?;
                        if order == std::cmp::Ordering::Greater {
                            let shown = self.text_of(item);
                            let bound = self.text_of(high);
                            return Err(format!(
                                "The {shown} argument is greater than the maximum allowed range of {bound}. Supply an argument that is less than or equal to {bound} and then try the command again."
                            ));
                        }
                    }
                }
            }
            Validator::Set {
                values,
                ignore_case,
            } => {
                for item in &elements {
                    let found = values
                        .iter()
                        .any(|candidate| self.values_equal(item, candidate, !*ignore_case));
                    if !found {
                        let shown = self.text_of(item);
                        let allowed: Vec<String> = values.iter().map(|v| self.text_of(v)).collect();
                        return Err(format!(
                            "The argument \"{shown}\" does not belong to the set \"{}\" specified by the ValidateSet attribute. Supply an argument that is in the set and then try the command again.",
                            allowed.join(",")
                        ));
                    }
                }
            }
            Validator::Pattern { pattern, options } => {
                let mut flags = crate::operators::RegexFlags {
                    ignore_case: true,
                    ..Default::default()
                };
                let lower = options.to_ascii_lowercase();
                if !lower.is_empty() {
                    flags.ignore_case = lower.contains("ignorecase");
                    flags.multiline = lower.contains("multiline");
                    flags.singleline = lower.contains("singleline");
                }
                let regex =
                    crate::operators::compile_regex(pattern, flags).map_err(|e| e.message)?;
                for item in &elements {
                    let text = self.text_of(item);
                    let matched = regex.is_match(&text).unwrap_or(false);
                    if !matched {
                        return Err(format!(
                            "The argument \"{text}\" does not match the \"{pattern}\" pattern. Supply an argument that matches \"{pattern}\" and try the command again."
                        ));
                    }
                }
            }
            Validator::Script { block } => {
                for item in &elements {
                    let output = self
                        .invoke_script_block_values(block, Some(item.clone()), vec![])
                        .map_err(|flow| flow.into_error().message)?;
                    let outcome = crate::eval::value_of_output(output);
                    if !self.truth(&outcome) {
                        let shown = self.text_of(item);
                        let text = crate::convert::script_block_text(block);
                        return Err(format!(
                            "The \"{}\" validation script for the argument with value \"{shown}\" did not return a result of True. Determine why the validation script failed, and then try the command again.",
                            text.trim()
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// Runs a validator on the value of a variable.
    pub(crate) fn run_validator(
        &mut self,
        validator: &Validator,
        value: &mut Value,
    ) -> Result<(), RuntimeError> {
        match self.check_validator(validator, value) {
            Ok(()) => Ok(()),
            Err(_) => {
                let shown = self.text_of(value);
                Err(RuntimeError::new(
                    "System.Management.Automation.ValidationMetadataException",
                    format!("The variable cannot be validated because the value {shown} is not a valid value for the variable."),
                )
                .with_id("ValidateSetFailure")
                .with_category(ErrorCategory::InvalidData))
            }
        }
    }

    /// The resolved type constraint of a parameter, when it has one.
    pub(crate) fn declared_type(&mut self, meta: &ParamMeta) -> Option<TypeRef> {
        match &meta.ty {
            Some(ParamType::Resolved(ty)) => {
                if ty.full_name() == "System.Management.Automation.SwitchParameter" {
                    None
                } else {
                    Some(ty.clone())
                }
            }
            Some(ParamType::Text(text)) => {
                if text.eq_ignore_ascii_case("object") || text.eq_ignore_ascii_case("switch") {
                    None
                } else {
                    self.resolve_type_text(text).ok()
                }
            }
            None => None,
        }
    }

    /// Converts a value to the type of a parameter.
    pub(crate) fn convert_parameter(
        &mut self,
        meta: &ParamMeta,
        value: Value,
    ) -> Result<Value, RuntimeError> {
        let converted = match &meta.ty {
            None => {
                if meta.is_switch {
                    Value::Switch(self.truth(&value))
                } else {
                    value
                }
            }
            Some(ParamType::Resolved(ty)) => {
                if ty.full_name() == "System.Management.Automation.SwitchParameter" {
                    Value::Switch(self.truth(&value))
                } else if value.is_null() && !matches!(prim_of(ty.full_name()), Some(Prim::Str)) {
                    if meta.allow_null || prim_of(ty.full_name()).is_none() {
                        value
                    } else {
                        return Err(null_to_value_type(&meta.name));
                    }
                } else {
                    self.convert_value(&value, ty)
                        .map_err(|error| transformation_error(&meta.name, &error))?
                }
            }
            Some(ParamType::Text(text)) => {
                if text.eq_ignore_ascii_case("object") {
                    value
                } else if text.eq_ignore_ascii_case("switch") {
                    Value::Switch(self.truth(&value))
                } else if value.is_null() {
                    value
                } else {
                    let ty = self.resolve_type_text(text)?;
                    self.convert_value(&value, &ty)
                        .map_err(|error| bind_convert_error(&meta.name, &error))?
                }
            }
        };
        Ok(converted)
    }

    /// Validates the value against the attributes of the parameter.
    fn validate_parameter(&mut self, meta: &ParamMeta, value: &Value) -> Result<(), RuntimeError> {
        if value.is_null() && !meta.allow_null && meta.validators.is_empty() {
            return Ok(());
        }
        if let Value::String(text) = value
            && text.is_empty()
            && !meta.allow_empty_string
            && meta.attrs.iter().any(|a| a.mandatory)
        {
            return Err(bind_error(
                "ParameterArgumentValidationErrorEmptyStringNotAllowed",
                format!(
                    "Cannot bind argument to parameter '{}' because it is an empty string.",
                    meta.name
                ),
            ));
        }
        for validator in meta.validators.clone() {
            if let Err(detail) = self.check_validator(&validator, value) {
                return Err(validation_error(&meta.name, &detail));
            }
        }
        Ok(())
    }

    /// Binds the arguments of a command line to the parameters.
    pub(crate) fn bind_command_line(
        &mut self,
        meta: &Arc<CommandMeta>,
        args: Vec<Arg>,
    ) -> R<Binding> {
        let mut values: IndexMap<String, Value> = IndexMap::new();
        let mut positional: Vec<Value> = Vec::new();
        let mut unbound: Vec<Value> = Vec::new();
        let mut common = CommonParams::default();
        let mut iterator = args.into_iter().peekable();
        while let Some(arg) = iterator.next() {
            match arg {
                Arg::Value(value) => positional.push(value),
                Arg::Param { name, value, raw } => {
                    let found = self.find_parameter(meta, &name)?;
                    let Some(index) = found else {
                        if meta.cmdlet_binding {
                            return Err(Flow::from(bind_error(
                                "NamedParameterNotFound",
                                format!(
                                    "A parameter cannot be found that matches parameter name '{name}'."
                                ),
                            )));
                        }
                        unbound.push(Value::from(raw));
                        if let Some(value) = value {
                            unbound.push(value);
                        }
                        continue;
                    };
                    let Some(param) = meta.params.get(index) else {
                        continue;
                    };
                    let supplied = if param.is_switch
                        || matches!(&param.ty, Some(ParamType::Text(t)) if t.eq_ignore_ascii_case("switch"))
                    {
                        match value {
                            Some(value) => Value::Switch(self.truth(&value)),
                            None => Value::Switch(true),
                        }
                    } else {
                        match value {
                            Some(value) => value,
                            None => match iterator.peek() {
                                Some(Arg::Value(_)) => match iterator.next() {
                                    Some(Arg::Value(next)) => next,
                                    _ => Value::Null,
                                },
                                _ => {
                                    return Err(Flow::from(bind_error(
                                        "MissingArgument",
                                        format!(
                                            "Missing an argument for parameter '{}'. Specify a parameter of type '{}' and try again.",
                                            param.name,
                                            type_label(param)
                                        ),
                                    )));
                                }
                            },
                        }
                    };
                    if values.contains_key(&param.name) && !param.common {
                        return Err(Flow::from(bind_error(
                            "ParameterAlreadyBound",
                            format!(
                                "Cannot bind parameter because parameter '{}' is specified more than once. To provide multiple values to parameters that can accept multiple values, use the array syntax. For example, \"-parameter value1,value2,value3\".",
                                param.name
                            ),
                        )));
                    }
                    if param.common {
                        self.apply_common(&mut common, &param.name, &supplied)?;
                        values.insert(param.name.clone(), supplied);
                    } else {
                        let converted = self.convert_parameter(param, supplied)?;
                        self.validate_parameter(param, &converted)?;
                        values.insert(param.name.clone(), converted);
                    }
                }
            }
        }
        let mut queue: std::collections::VecDeque<Value> = positional.into();
        let mut ordered: Vec<_> = meta
            .params
            .iter()
            .filter(|p| !values.contains_key(&p.name) && !p.common && p.position.is_some())
            .collect();
        ordered.sort_by_key(|p| p.position.unwrap_or(u32::MAX));
        for param in ordered {
            if queue.is_empty() {
                break;
            }
            if param.attrs.iter().any(|a| a.from_remaining) {
                let rest: Vec<Value> = queue.drain(..).collect();
                let converted = self.convert_parameter(param, Value::array(rest))?;
                self.validate_parameter(param, &converted)?;
                values.insert(param.name.clone(), converted);
                continue;
            }
            if let Some(next) = queue.pop_front() {
                let converted = self.convert_parameter(param, next)?;
                self.validate_parameter(param, &converted)?;
                values.insert(param.name.clone(), converted);
            }
        }
        if !queue.is_empty() {
            let remaining = meta.params.iter().find(|p| {
                p.attrs.iter().any(|a| a.from_remaining) && !values.contains_key(&p.name)
            });
            if let Some(param) = remaining {
                let rest: Vec<Value> = queue.drain(..).collect();
                values.insert(param.name.clone(), Value::array(rest));
            } else if meta.cmdlet_binding {
                let first = queue.pop_front().unwrap_or(Value::Null);
                let text = self.text_of(&first);
                return Err(Flow::from(bind_error(
                    "PositionalParameterNotFound",
                    format!(
                        "A positional parameter cannot be found that accepts argument '{text}'."
                    ),
                )));
            } else {
                unbound.extend(queue.drain(..));
            }
        }
        let candidates = self.candidate_sets(meta, &values)?;
        let set = self.choose_set(meta, &candidates);
        Ok(Binding {
            meta: meta.clone(),
            values,
            candidates,
            set,
            common,
            unbound,
        })
    }

    /// Returns the parameter sets that remain possible for the values.
    fn candidate_sets(
        &mut self,
        meta: &CommandMeta,
        values: &IndexMap<String, Value>,
    ) -> R<Vec<String>> {
        let mut all: Vec<String> = Vec::new();
        for param in &meta.params {
            for attr in &param.attrs {
                if attr.set != ALL_SETS && !all.contains(&attr.set) {
                    all.push(attr.set.clone());
                }
            }
        }
        if all.is_empty() {
            return Ok(vec![ALL_SETS.to_owned()]);
        }
        let mut candidates = all.clone();
        for (name, _) in values.iter() {
            if let Some(param) = meta.params.iter().find(|p| &p.name == name) {
                if param.common || param.attrs.is_empty() {
                    continue;
                }
                if param.attrs.iter().any(|a| a.set == ALL_SETS) {
                    continue;
                }
                candidates.retain(|set| param.attrs.iter().any(|a| &a.set == set));
            }
        }
        if candidates.is_empty() {
            return Err(Flow::from(bind_error(
                "AmbiguousParameterSet",
                "Parameter set cannot be resolved using the specified named parameters. One or more parameters issued cannot be used together or an insufficient number of parameters were provided.".to_owned(),
            )));
        }
        Ok(candidates)
    }

    /// Chooses the parameter set among the candidates.
    fn choose_set(&self, meta: &CommandMeta, candidates: &[String]) -> String {
        if let [only] = candidates {
            return only.clone();
        }
        if let Some(default) = &meta.default_set
            && candidates.iter().any(|c| c.eq_ignore_ascii_case(default))
        {
            return default.clone();
        }
        candidates
            .first()
            .cloned()
            .unwrap_or_else(|| ALL_SETS.to_owned())
    }

    /// Finds the parameter of the command by the name or the alias.
    fn find_parameter(&mut self, meta: &CommandMeta, name: &str) -> R<Option<usize>> {
        let wanted = fold_case(name);
        for (index, param) in meta.params.iter().enumerate() {
            if fold_case(&param.name) == wanted
                || param.aliases.iter().any(|alias| fold_case(alias) == wanted)
            {
                return Ok(Some(index));
            }
        }
        let mut hits: Vec<usize> = Vec::new();
        for (index, param) in meta.params.iter().enumerate() {
            if fold_case(&param.name).starts_with(&wanted) {
                hits.push(index);
            }
        }
        match hits.as_slice() {
            [] => Ok(None),
            [only] => Ok(Some(*only)),
            _ => {
                let names: Vec<String> = hits
                    .iter()
                    .filter_map(|&i| meta.params.get(i))
                    .map(|param| format!("-{}", param.name))
                    .collect();
                Err(Flow::from(bind_error(
                    "AmbiguousParameter",
                    format!(
                        "Parameter cannot be processed because the parameter name '{name}' is ambiguous. Possible matches include: {}.",
                        names.join(" ")
                    ),
                )))
            }
        }
    }

    /// Applies the value of a common parameter.
    fn apply_common(&mut self, common: &mut CommonParams, name: &str, value: &Value) -> R<()> {
        let text = || -> String {
            match value {
                Value::String(s) => s.to_string(),
                _ => String::new(),
            }
        };
        let flag = self.truth(value);
        match name {
            "Verbose" => common.verbose = Some(flag),
            "Debug" => common.debug = Some(flag),
            "ErrorAction" => common.error_action = Some(self.action_text(value)?),
            "WarningAction" => common.warning_action = Some(self.action_text(value)?),
            "InformationAction" => common.information_action = Some(self.action_text(value)?),
            "ErrorVariable" => common.error_variable = Some(text()),
            "WarningVariable" => common.warning_variable = Some(text()),
            "InformationVariable" => common.information_variable = Some(text()),
            "OutVariable" => common.out_variable = Some(text()),
            "PipelineVariable" => common.pipeline_variable = Some(text()),
            "WhatIf" => common.what_if = flag,
            "Confirm" => common.confirm = Some(flag),
            _ => {}
        }
        Ok(())
    }

    /// Returns the action preference text of the value.
    fn action_text(&mut self, value: &Value) -> R<String> {
        let text = self.text_of(value);
        let normalized = match text.to_ascii_lowercase().as_str() {
            "continue" => "Continue",
            "silentlycontinue" => "SilentlyContinue",
            "stop" => "Stop",
            "inquire" => "Inquire",
            "ignore" => "Ignore",
            "suspend" => "Suspend",
            "break" => "Break",
            _ => {
                return Err(Flow::from(bind_error(
                    "CannotConvertArgument",
                    format!(
                        "Cannot bind parameter 'ErrorAction'. Cannot convert value \"{text}\" to type \"System.Management.Automation.ActionPreference\". Error: \"Unable to match the identifier name {text} to a valid enumerator name. Specify one of the following enumerator names and try again: SilentlyContinue, Stop, Continue, Inquire, Ignore, Suspend, Break\""
                    ),
                )));
            }
        };
        Ok(normalized.to_owned())
    }

    /// Binds one pipeline object to the parameters that take pipeline input;
    /// returns the values bound from it.
    pub(crate) fn bind_pipeline_item(
        &mut self,
        binding: &Binding,
        item: &Value,
    ) -> R<IndexMap<String, Value>> {
        let meta = binding.meta.clone();
        let mut extra: IndexMap<String, Value> = IndexMap::new();
        let eligible = |param: &ParamMeta, binding: &Binding, by_name: bool| -> bool {
            if binding.values.contains_key(&param.name) || param.common {
                return false;
            }
            binding.candidates.iter().any(|set| {
                param.in_set(set)
                    && param.attr_for(set).is_some_and(|attr| {
                        if by_name {
                            attr.from_pipeline_by_name
                        } else {
                            attr.from_pipeline
                        }
                    })
            })
        };
        let mut by_value: Vec<_> = meta
            .params
            .iter()
            .filter(|param| eligible(param, binding, false))
            .collect();
        let mut bound_value = false;
        let mut sorted_pass: Vec<(_, bool)> = Vec::new();
        for &param in &by_value {
            let exact = match &param.ty {
                Some(ParamType::Resolved(ty)) => ty.is_instance(item),
                None => false,
                Some(ParamType::Text(text)) => {
                    text.eq_ignore_ascii_case("object")
                        || self
                            .resolve_type_text(text)
                            .map(|ty| ty.is_instance(item))
                            .unwrap_or(false)
                }
            };
            sorted_pass.push((param, exact));
        }
        sorted_pass.sort_by_key(|(_, exact)| !*exact);
        by_value = sorted_pass.iter().map(|(param, _)| *param).collect();
        for param in by_value {
            if let Ok(converted) = self.convert_parameter(param, item.clone()) {
                self.validate_parameter(param, &converted)?;
                extra.insert(param.name.clone(), converted);
                bound_value = true;
                break;
            }
        }
        let by_name: Vec<_> = meta
            .params
            .iter()
            .filter(|param| eligible(param, binding, true) && !extra.contains_key(&param.name))
            .collect();
        let mut bound_name = false;
        for param in by_name {
            let mut names = vec![param.name.clone()];
            names.extend(param.aliases.clone());
            for name in names {
                if let Some(found) = self.try_get_member(item, &name)? {
                    let converted = self.convert_parameter(param, found)?;
                    self.validate_parameter(param, &converted)?;
                    extra.insert(param.name.clone(), converted);
                    bound_name = true;
                    break;
                }
            }
        }
        let accepts_any = meta.params.iter().any(|p| p.accepts_pipeline());
        if !bound_value && !bound_name && accepts_any {
            let any_unbound_pipeline = meta
                .params
                .iter()
                .any(|p| p.accepts_pipeline() && !binding.values.contains_key(&p.name));
            if any_unbound_pipeline {
                return Err(Flow::from(bind_error(
                    "InputObjectNotBound",
                    "The input object cannot be bound to any parameters for the command either because the command does not take pipeline input or the input and its properties do not match any of the parameters that take pipeline input.".to_owned(),
                )));
            }
        }
        Ok(extra)
    }

    /// The parameters of the selected set that are mandatory and unbound.
    pub(crate) fn missing_mandatory(
        &self,
        binding: &Binding,
        extra: &IndexMap<String, Value>,
    ) -> Vec<String> {
        let set = &binding.set;
        let mut missing = Vec::new();
        for param in &binding.meta.params {
            if param.common
                || binding.values.contains_key(&param.name)
                || extra.contains_key(&param.name)
            {
                continue;
            }
            if param.in_set(set) && param.mandatory_in(set) {
                missing.push(param.name.clone());
            }
        }
        missing
    }

    /// Checks the mandatory parameters; prompts for them when the host is
    /// interactive.
    pub(crate) fn ensure_mandatory(
        &mut self,
        binding: &mut Binding,
        extra: &IndexMap<String, Value>,
        command: &str,
    ) -> R<()> {
        let missing = self.missing_mandatory(binding, extra);
        if missing.is_empty() {
            return Ok(());
        }
        if self.host.is_interactive() {
            for name in &missing {
                let prompt = format!("{name}: ");
                self.host.write(
                    crate::context::HostStream::Output,
                    &format!("cmdlet {command} at command pipeline position 1\nSupply values for the following parameters:\n"),
                );
                let Some(line) = self.host.read_line(Some(&prompt)) else {
                    return Err(Flow::from(missing_error(&missing)));
                };
                let Some(param) = binding
                    .meta
                    .params
                    .iter()
                    .find(|p| &p.name == name)
                    .cloned()
                else {
                    continue;
                };
                let converted = self.convert_parameter(&param, Value::from(line))?;
                binding.values.insert(name.clone(), converted);
            }
            return Ok(());
        }
        Err(Flow::from(missing_error(&missing)))
    }

    /// Converts unbound typed parameters to the default of their type and
    /// returns the declared parameters in order with their values.
    pub(crate) fn default_for_type(&mut self, meta: &ParamMeta) -> Option<Value> {
        let prim = match &meta.ty {
            Some(ParamType::Resolved(ty)) => prim_of(ty.full_name()),
            Some(ParamType::Text(text)) => self
                .resolve_type_text(text)
                .ok()
                .and_then(|ty| prim_of(ty.full_name())),
            None => None,
        }?;
        match prim {
            Prim::Str => Some(Value::from("")),
            Prim::Bool => Some(Value::Bool(false)),
            Prim::Switch => Some(Value::Switch(false)),
            p if p.is_numeric() => self.convert_prim(&Value::Int32(0), p).ok(),
            _ => None,
        }
    }
}

/// Returns the label of the type of the parameter.
fn type_label(param: &ParamMeta) -> String {
    match &param.ty {
        Some(ParamType::Resolved(ty)) => ty.full_name().to_owned(),
        Some(ParamType::Text(text)) => text.clone(),
        None => "System.Object".to_owned(),
    }
}

/// Returns whether the parameter has a parameter attribute.
fn has_parameter_attribute(parameter: &ParameterAst) -> bool {
    parameter
        .attributes
        .iter()
        .any(|attribute| match attribute {
            AttributeBaseAst::Attribute(attribute) => attribute_name(attribute) == "parameter",
            AttributeBaseAst::TypeConstraint(_) => false,
        })
}

/// Adds the common parameters to the command.
fn add_common_parameters(command: &mut CommandMeta) {
    for (name, type_name, aliases) in COMMON_PARAMETERS {
        if command
            .params
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(name))
        {
            continue;
        }
        let mut meta = ParamMeta::new(name);
        meta.common = true;
        meta.is_switch = *type_name == "switch";
        meta.ty = if meta.is_switch {
            None
        } else {
            Some(ParamType::Text((*type_name).to_owned()))
        };
        meta.aliases = aliases.iter().map(|a| (*a).to_owned()).collect();
        command.params.push(meta);
    }
    if command.supports_should_process {
        for (name, alias) in [("WhatIf", "wi"), ("Confirm", "cf")] {
            let mut meta = ParamMeta::new(name);
            meta.common = true;
            meta.is_switch = true;
            meta.aliases = vec![alias.to_owned()];
            command.params.push(meta);
        }
    }
}

/// Builds the error for the null value of a value type parameter.
fn null_to_value_type(name: &str) -> RuntimeError {
    bind_error(
        "ParameterArgumentTransformationError",
        format!(
            "Cannot process argument transformation on parameter '{name}'. Cannot convert null to type."
        ),
    )
}

/// Builds the error for the failed transformation of the argument.
fn transformation_error(name: &str, error: &RuntimeError) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.ParameterBindingArgumentTransformationException",
        format!(
            "Cannot process argument transformation on parameter '{name}'. {}",
            error.message
        ),
    )
    .with_id("ParameterArgumentTransformationError")
    .with_category(ErrorCategory::InvalidData)
}

/// Builds the error for the failed conversion of the argument.
fn bind_convert_error(name: &str, error: &RuntimeError) -> RuntimeError {
    bind_error(
        "CannotConvertArgument",
        format!("Cannot bind parameter '{name}'. {}", error.message),
    )
}

/// Builds the error for the missing mandatory parameters.
fn missing_error(missing: &[String]) -> RuntimeError {
    bind_error(
        "MissingMandatoryParameter",
        format!(
            "Cannot process command because of one or more missing mandatory parameters: {}.",
            missing.join(", ")
        ),
    )
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
