// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::powershell::rules::translation::parameters
// Responsibility:   Methods of the session that translate the parameters and values of cmdlets and the cmdlets with a form of their own.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Field of the record of `evaluate` that holds the value of a `let` name.
const VALUE_FIELD: &str = "value";

impl<'a> Session<'a> {
    /// Converts one bound parameter and places its values.
    #[expect(
        clippy::too_many_arguments,
        reason = "a parameter is placed by its entry, the variant, the other arguments and the place in the pipeline"
    )]
    /// Translates a bound parameter.
    pub(in super::super) fn bound_param(
        &mut self,
        item: &BoundParam<'a>,
        cmdlet: &'a Cmdlet,
        variant: &'a Variant,
        bound: &Bound<'a>,
        place: Place,
        chain: &Chain,
        built: &mut Built,
    ) -> Result<(), Error> {
        let param = item.param;
        let rule = variant.rule;
        if let Some(message) = &param.error {
            return Err(self.uncorrectable(
                "unsupported_parameter",
                message.clone(),
                item.start,
                item.end,
                HELP_CORRECTIONS,
            ));
        }
        if let Some((_, note)) = variant
            .drop
            .iter()
            .find(|(name, _)| param.name.eq_ignore_ascii_case(name))
        {
            self.note(rule, note);
            return Ok(());
        }
        if self.common_param(item, &mut built.stages, rule)? {
            return Ok(());
        }
        if let Some(note) = &param.drop {
            self.note(rule, note);
            return Ok(());
        }
        match param.role {
            Some(Role::Path) if item.value.as_ref().is_some_and(is_variable) => {
                if let Some(path) = self.value_let_path(item) {
                    let stage = built
                        .stages
                        .first_mut()
                        .ok_or_else(|| self.internal((item.start, item.end)))?;
                    stage.positional.insert(0, positional(path));
                }
                return Ok(());
            }
            Some(Role::Path) if place.wildcard => {
                built.wildcard_head =
                    self.wildcard_path(item, variant, bound, &mut built.stages)?;
                return Ok(());
            }
            Some(Role::Include | Role::Exclude) => {
                built
                    .extra
                    .push(self.name_filter(item, param.role == Some(Role::Exclude))?);
                return Ok(());
            }
            Some(
                Role::NoNewline
                | Role::Selector
                | Role::Location
                | Role::ChildName
                | Role::RegistryName,
            ) => {
                return Ok(());
            }
            Some(Role::Program) => {
                if let Some(value) = &item.value {
                    let program = self.program_expr(value)?;
                    built.run_list.insert(0, program);
                }
                return Ok(());
            }
            Some(Role::Arguments) => {
                let (items, alternative) = self.arguments(item)?;
                if alternative.is_some() {
                    built.class = Class::Probable;
                    if let Some(assumption) = &param.assumption {
                        self.assume(rule, assumption);
                    }
                    built.alternative = alternative;
                }
                built.run_list.extend(items);
                return Ok(());
            }
            _ => {}
        }
        if param.ty == Some(ValueType::Context) {
            let args = self.context_args(item)?;
            let stage = built
                .stages
                .first_mut()
                .ok_or_else(|| self.internal((item.start, item.end)))?;
            stage.named.extend(args);
            return Ok(());
        }
        if param.ty.is_none() && param.set.is_none() && param.emit.is_none() {
            return Ok(());
        }
        let values = match &param.emit_with {
            Some(name) => match bound.get(name) {
                Some(source) => {
                    self.param_values(source, bound, variant, chain, &mut built.class)?
                }
                None => Vec::new(),
            },
            None => self.param_values(item, bound, variant, chain, &mut built.class)?,
        };
        let arg_name = variant
            .args
            .iter()
            .find(|(name, _)| param.name.eq_ignore_ascii_case(name))
            .map(|(_, arg)| arg.as_str())
            .or(param.arg.as_deref());
        if let Some(emit) = &param.emit {
            let mut stage = StageArgs::new(emit);
            stage.place(
                arg_name.filter(|_| param.ty != Some(ValueType::IntEquals)),
                values,
            );
            let order = cmdlet
                .params
                .iter()
                .position(|candidate| std::ptr::eq(candidate, param))
                .unwrap_or(usize::MAX);
            built.emitted.push((order, stage));
            return Ok(());
        }
        if !param.positional && arg_name.is_none() {
            return Ok(());
        }
        let target = match (&param.stage, &variant.merge) {
            (Some(name), _) => built.stages.iter_mut().find(|stage| &stage.name == name),
            (None, Some(_)) => None,
            (None, None) => built.stages.first_mut(),
        };
        let target = target.ok_or_else(|| {
            self.uncorrectable(
                "parameter_not_applicable",
                format!(
                    "-{} has no Nurt form in this use of {}",
                    param.name,
                    cmdlet.name()
                ),
                item.start,
                item.end,
                HELP_CORRECTIONS,
            )
        })?;
        target.place(
            if param.positional && !renamed_by(variant, param) {
                None
            } else {
                arg_name
            },
            values,
        );
        Ok(())
    }

    /// Puts the program and its arguments into the list of `run`; a
    /// probable split of the arguments keeps the unsplit text as an
    /// alternative.
    pub(in super::super) fn finish_run(&mut self, built: &mut Built, position: usize, span: Span) {
        if built.run_list.is_empty() {
            return;
        }
        let Some(stage) = built
            .stages
            .iter_mut()
            .find(|stage| stage.name == RUN_COMMAND)
        else {
            return;
        };
        if let Some(alternative) = built.alternative.take() {
            let mut items: Vec<Expr> = built.run_list.first().cloned().into_iter().collect();
            items.extend(alternative);
            let mut other = StageArgs::new(RUN_COMMAND);
            other.positional.push(positional(Expr::List {
                items,
                span: Some(span),
            }));
            other.named = stage.named.clone();
            self.alternatives.push(AlternativeStage {
                statement: self.statement,
                position,
                stage: other.into_stage(span),
            });
        }
        let items = std::mem::take(&mut built.run_list);
        stage.positional.insert(
            0,
            positional(Expr::List {
                items,
                span: Some(span),
            }),
        );
    }

    /// Merges the variant into the translation of the command.
    pub(in super::super) fn merge(
        &mut self,
        variant: &Variant,
        merge: &str,
        span: Span,
        chain: &mut Chain,
        range: (usize, usize),
    ) -> Result<(), Error> {
        let args: Vec<Arg> = variant
            .set
            .iter()
            .map(|set| {
                let value = set_value(&set.value, span);
                match &set.arg {
                    Some(name) => named(name, value),
                    None => positional(value),
                }
            })
            .collect();
        if variant.merge_next {
            chain.merge_next = Some(args);
            return Ok(());
        }
        if chain.stages.is_empty()
            && let Some(Head::Stage(head)) = &mut chain.head
            && head.name == LINES_COMMAND
            && merge == READ_COMMAND
        {
            READ_COMMAND.clone_into(&mut head.name);
        }
        match chain.last_mut() {
            Some(stage) if stage.name == merge => {
                stage.args.extend(args);
                Ok(())
            }
            _ => Err(self.uncorrectable(
                "conversion_input",
                format!("the conversion applies to the output of {merge}; read the file first"),
                range.0,
                range.1,
                HELP_CORRECTIONS,
            )),
        }
    }

    /// Translates the parameter that is absent.
    pub(in super::super) fn absent(
        &self,
        absent: &Absent,
        chain: &Chain,
        stages: &mut [StageArgs],
        span: Span,
        range: (usize, usize),
    ) -> Result<(), Error> {
        let Some(stage) = stages.first_mut() else {
            return Ok(());
        };
        if absent.self_field {
            let field = chain
                .record
                .as_deref()
                .and_then(|name| self.table.record(name))
                .and_then(|record| record.self_field.clone())
                .ok_or_else(|| {
                    self.uncorrectable(
                        "missing_property",
                        "name the property; PowerShell uses the default properties of the object",
                        range.0,
                        range.1,
                        HELP_CORRECTIONS,
                    )
                })?;
            stage.positional.push(positional(ident(field, span)));
            return Ok(());
        }
        if let (Some(arg), Some(value)) = (&absent.arg, &absent.value)
            && !stage.has_named(arg)
        {
            stage.named.push(named(arg, set_value(value, span)));
        }
        Ok(())
    }

    /// Common parameters `-WhatIf`, `-Confirm`, `-ErrorAction`, `-Verbose`
    /// and `-Debug`; returns whether the item was one.
    pub(in super::super) fn common_param(
        &mut self,
        item: &BoundParam<'_>,
        stages: &mut [StageArgs],
        variant_rule: RuleId,
    ) -> Result<bool, Error> {
        let param = item.param;
        if !self.is_common(param) {
            return Ok(false);
        }
        let rule = param.rule.unwrap_or(variant_rule);
        let range = (item.start, item.end);
        match param.role {
            Some(Role::Preview) if item.value.is_none() => {
                self.options.preview = Some(true);
                self.record_correction(
                    rule,
                    range,
                    "preview: true".to_owned(),
                    CorrectionKind::Habit,
                );
            }
            Some(Role::ErrorAction) => {
                let written = item
                    .value
                    .as_ref()
                    .and_then(Value::plain_text)
                    .unwrap_or_default();
                let mapped = param
                    .mapped_value(&written)
                    .ok_or_else(|| self.unknown_value(item, &written))?;
                let target = param
                    .stage
                    .as_ref()
                    .and_then(|name| stages.iter_mut().find(|stage| &stage.name == name));
                match (target, param.arg.as_ref()) {
                    (Some(stage), Some(arg)) if !mapped.is_empty() => {
                        stage
                            .named
                            .push(named(arg, ident(mapped, self.span(item.start, item.end))));
                        self.record_correction(
                            rule,
                            range,
                            format!("{arg}: {mapped}"),
                            CorrectionKind::Habit,
                        );
                    }
                    _ => {
                        self.record_correction(rule, range, String::new(), CorrectionKind::Habit);
                        let note = param.drop.clone().unwrap_or_default();
                        self.note(rule, &note);
                    }
                }
            }
            _ => {
                self.record_correction(rule, range, String::new(), CorrectionKind::Habit);
                let note = param.drop.clone().unwrap_or_default();
                self.note(rule, &note);
            }
        }
        Ok(true)
    }

    /// Whether the parameter is a common parameter of every cmdlet.
    pub(in super::super) fn is_common(&self, param: &Param) -> bool {
        self.table
            .common
            .iter()
            .any(|common| std::ptr::eq(common, param))
    }

    /// Builds the error of a value of a parameter that is not known.
    pub(in super::super) fn unknown_value(&self, item: &BoundParam<'_>, written: &str) -> Error {
        let param = item.param;
        let values: Vec<&str> = param.values.iter().map(|(name, _)| name.as_str()).collect();
        self.uncorrectable(
            "unknown_value",
            format!(
                "-{} {written} has no Nurt form; values: {}",
                param.name,
                values.join(", ")
            ),
            item.start,
            item.end,
            HELP_CORRECTIONS,
        )
    }

    /// Converts the value of a bound parameter into Nurt expressions.
    pub(in super::super) fn param_values(
        &mut self,
        item: &BoundParam<'_>,
        bound: &Bound<'_>,
        variant: &Variant,
        chain: &Chain,
        class: &mut Class,
    ) -> Result<Vec<Expr>, Error> {
        let param = item.param;
        let Some(value) = &item.value else {
            let span = self.span(item.start, item.end);
            return Ok(param.set.iter().map(|set| set_value(set, span)).collect());
        };
        let span = self.span(value.start, value.end);
        let Some(ty) = param.ty else {
            return Ok(Vec::new());
        };
        let expr = match ty {
            ValueType::Path => self.path_expr(value)?,
            ValueType::Text | ValueType::Output => self.output_value(value)?,
            ValueType::Texts => Expr::List {
                items: list_items(value)
                    .into_iter()
                    .map(|item| self.plain(item).map(|plain| text(plain, span)))
                    .collect::<Result<_, _>>()?,
                span: Some(span),
            },
            ValueType::CimEquals => {
                let written = self.plain(value)?;
                if convert::has_wildcard(&written) || written.contains(['\'', '\\']) {
                    return Err(self.value_error(
                        item,
                        "a name with wildcards, quotation marks or backslashes has no filter form; write the filter with windows.cim where:",
                    ));
                }
                text(format!("{} = '{written}'", param.name), span)
            }
            ValueType::IntEquals => Expr::Bin {
                op: BinOp::Eq,
                l: Box::new(ident(param.arg.as_deref().unwrap_or_default(), span)),
                r: Box::new(Expr::Int {
                    v: self.int(value)?,
                    span: Some(span),
                }),
                span: Some(span),
            },
            ValueType::LineText => {
                let lines: Vec<String> = list_items(value)
                    .into_iter()
                    .map(|item| self.plain(item))
                    .collect::<Result<_, _>>()?;
                let mut joined = lines.join("\n");
                if !bound.has(NO_NEWLINE_PARAM) {
                    joined.push('\n');
                }
                text(joined, span)
            }
            ValueType::Int => Expr::Int {
                v: self.int(value)?,
                span: Some(span),
            },
            ValueType::Job => text(format!("j{}", self.int(value)?), span),
            ValueType::Depth => Expr::Int {
                v: self.int(value)?.saturating_add(1),
                span: Some(span),
            },
            ValueType::Upto => Expr::Range {
                lo: None,
                hi: Some(self.int(value)?),
                span: Some(span),
            },
            ValueType::Seconds | ValueType::Milliseconds => {
                let unit = if ty == ValueType::Seconds {
                    SECOND_UNIT
                } else {
                    MILLISECOND_UNIT
                };
                let ms = convert::duration_ms(self.number(value)?, unit).ok_or_else(|| {
                    self.value_error(item, "the duration must be a whole number of milliseconds")
                })?;
                Expr::Dur {
                    v: ms,
                    span: Some(span),
                }
            }
            ValueType::Fields | ValueType::Field => {
                let fields =
                    self.fields(value, chain, param.order_assumption, variant.rule, class)?;
                if ty == ValueType::Field && fields.len() != 1 {
                    return Err(self.value_error(item, "one property is grouped at a time"));
                }
                return Ok(fields);
            }
            ValueType::Enum | ValueType::EnumText | ValueType::TypeCheck => {
                let written = self.plain(value)?;
                let mapped = param
                    .mapped_value(&written)
                    .ok_or_else(|| self.unknown_value(item, &written))?;
                match ty {
                    ValueType::EnumText => text(mapped, span),
                    ValueType::TypeCheck => Expr::Bin {
                        op: BinOp::Eq,
                        l: Box::new(ident(TYPE_FIELD, span)),
                        r: Box::new(text(mapped, span)),
                        span: Some(span),
                    },
                    _ => ident(mapped, span),
                }
            }
            ValueType::Name => {
                let written = self.plain(value)?;
                if convert::has_wildcard(&written) {
                    Expr::Regex {
                        v: convert::wildcard_regex(&written),
                        flags: IGNORE_CASE_FLAG.to_owned(),
                        span: Some(span),
                    }
                } else {
                    text(written, span)
                }
            }
            ValueType::NameGlob => {
                let written = self.plain(value)?;
                if variant.recursive && !written.contains(['/', '\\']) {
                    text(format!("{RECURSIVE_GLOB}{written}"), span)
                } else {
                    text(written, span)
                }
            }
            ValueType::Regex => {
                let literal = param
                    .literal_when
                    .as_deref()
                    .is_some_and(|name| bound.has(name));
                let mut patterns = list_items(value)
                    .into_iter()
                    .map(|item| self.pattern(item, literal))
                    .collect::<Result<Vec<_>, Error>>()?;
                if patterns.len() == 1 {
                    patterns.remove(0)
                } else {
                    Expr::List {
                        items: patterns,
                        span: Some(span),
                    }
                }
            }
            ValueType::Map => self.map(value)?,
            ValueType::Value => match &value.kind {
                ValueKind::Variable(var)
                    if var.scope.is_none()
                        && (var.name.eq_ignore_ascii_case("true") || is_false(value))
                        && renamed_by(variant, param) =>
                {
                    Expr::Bool {
                        v: !is_false(value),
                        span: Some(span),
                    }
                }
                _ if renamed_by(variant, param) => {
                    return Err(self.value_error(item, "write $true or $false"));
                }
                // `write` takes the value of a registry entry as text; the
                // argument `value_type` gives its type.
                ValueKind::Number(number)
                    if number.exponent == 0
                        && number.int.is_some_and(|int| int >= 0)
                        && variant.registry != Some(true) =>
                {
                    Expr::Int {
                        v: number.int.unwrap_or_default(),
                        span: Some(span),
                    }
                }
                ValueKind::Number(_) => text(self.source(value.start, value.end), span),
                _ => text(self.plain(value)?, span),
            },
            ValueType::NewName => return self.new_name(item),
            ValueType::ContentPath => self.content_path(value)?,
            ValueType::Context | ValueType::Program | ValueType::Arguments => return Ok(Vec::new()),
        };
        Ok(vec![expr])
    }

    /// Translates the value as a pattern.
    pub(in super::super) fn pattern(&self, value: &Value, literal: bool) -> Result<Expr, Error> {
        let span = self.span(value.start, value.end);
        let pattern = self.plain(value)?;
        if literal {
            return Ok(text(pattern, span));
        }
        regex::Regex::new(&pattern).map_err(|_| {
            self.uncorrectable(
                "regex",
                "the regular expression uses a construct Nurt does not support; use -SimpleMatch for literal text",
                value.start,
                value.end,
                "help search",
            )
        })?;
        Ok(Expr::Regex {
            v: pattern,
            flags: String::new(),
            span: Some(span),
        })
    }

    /// Builds the error of a value of a parameter.
    pub(in super::super) fn value_error(&self, item: &BoundParam<'_>, message: &str) -> Error {
        self.uncorrectable(
            "invalid_value",
            message.to_owned(),
            item.start,
            item.end,
            HELP_CORRECTIONS,
        )
    }

    /// Returns the plain text of the value.
    pub(in super::super) fn plain(&self, value: &Value) -> Result<String, Error> {
        match &value.kind {
            ValueKind::Number(_) => Ok(self.source(value.start, value.end).to_owned()),
            ValueKind::Variable(var) if var.is_environment() => {
                let syntax = &self.table.syntax;
                Err(self
                    .uncorrectable(
                        "environment_variable",
                        format!(
                            "environment variables are not expanded; read the value with {} {}: \"{}\"",
                            syntax.environment_command, syntax.environment_param, var.name
                        ),
                        value.start,
                        value.end,
                        "help environment",
                    )
                    .with_fix(format!(
                        "{} {}: \"{}\"",
                        syntax.environment_command, syntax.environment_param, var.name
                    )))
            }
            ValueKind::Variable(var) => Err(self.unknown_variable(&var.name, value.start, value.end)),
            _ => value.plain_text().ok_or_else(|| {
                let environment = matches!(&value.kind, ValueKind::Expandable(parts)
                    if parts.iter().any(|part| matches!(part, StrPart::Variable(var) if var.is_environment())));
                let message = if environment {
                    "environment variables are not expanded in text; write the value itself"
                } else {
                    "text with variables or subexpressions is not expanded; write the text itself"
                };
                self.uncorrectable("expanded_text", message, value.start, value.end, HELP_CORRECTIONS)
            }),
        }
    }

    /// Translates the value as a number.
    pub(in super::super) fn number(&self, value: &Value) -> Result<f64, Error> {
        match &value.kind {
            ValueKind::Number(number) if number.exponent == 0 => Ok(number.value),
            _ => self.plain(value)?.parse().map_err(|_| {
                self.uncorrectable(
                    "invalid_value",
                    "a number is required",
                    value.start,
                    value.end,
                    HELP_CORRECTIONS,
                )
            }),
        }
    }

    /// Translates the value as an integer.
    pub(in super::super) fn int(&self, value: &Value) -> Result<i64, Error> {
        let invalid = || {
            self.uncorrectable(
                "invalid_value",
                "a non-negative whole number is required",
                value.start,
                value.end,
                HELP_CORRECTIONS,
            )
        };
        match &value.kind {
            ValueKind::Number(number) => number
                .bytes()
                .and_then(|bytes| i64::try_from(bytes).ok())
                .ok_or_else(invalid),
            _ => self
                .plain(value)?
                .parse::<i64>()
                .ok()
                .filter(|int| *int >= 0)
                .ok_or_else(invalid),
        }
    }

    /// The path that a `let` name holds as a value: `$d = "C:/logs"` names a
    /// text and not records, so a path parameter that reads `$d` takes the
    /// value of the name (`@d.value`) and the name is not the input of the
    /// pipeline. `None` for `$_` and for a name whose records are known.
    pub(in super::super) fn value_let_path(&self, item: &BoundParam<'_>) -> Option<Expr> {
        let Some(Value {
            kind: ValueKind::Variable(var),
            start,
            end,
        }) = &item.value
        else {
            return None;
        };
        if var.is_pipeline_item() {
            return None;
        }
        let name = self.known_let(&var.name)?;
        (self.let_record(&name) == Some(None)).then(|| {
            Expr::Ref(Ref {
                name,
                fields: vec![VALUE_FIELD.to_owned()],
                span: Some(self.span(*start, *end)),
            })
        })
    }

    /// A path argument in Nurt notation; records the path correction.
    pub(in super::super) fn path_expr(&mut self, value: &Value) -> Result<Expr, Error> {
        let span = self.span(value.start, value.end);
        let written = self.plain(value)?;
        let path = convert::path(&written, &self.table.registry, self.context.base)
            .map_err(|problem| self.path_error(&problem, value))?;
        if path.changed {
            let rule = self.table.path_rule;
            let to = expr_text(&text(path.text.clone(), span));
            self.record_correction(rule, (value.start, value.end), to, CorrectionKind::Path);
        }
        Ok(text(path.text, span))
    }

    /// Builds the error of a path that cannot be converted.
    pub(in super::super) fn path_error(&self, problem: &PathProblem, value: &Value) -> Error {
        let (start, end) = (value.start, value.end);
        match problem {
            PathProblem::Relative => self
                .error(
                    ErrorCode::PathRelative,
                    "relative path without the call parameter base; write an absolute path or set base",
                    start,
                    end,
                )
                .with_help(HELP_CORRECTIONS),
            PathProblem::Home => self.uncorrectable(
                "home_directory",
                "~ is not expanded; write the absolute path of the home directory",
                start,
                end,
                "help host",
            ),
            PathProblem::Variable => self.uncorrectable(
                "variable_in_path",
                "variables are not expanded in paths; write the path itself",
                start,
                end,
                HELP_CORRECTIONS,
            ),
            PathProblem::Environment(name) => {
                let syntax = &self.table.syntax;
                let fix = match name {
                    Some(name) => format!("{} {}: \"{name}\"", syntax.environment_command, syntax.environment_param),
                    None => syntax.environment_command.clone(),
                };
                self.uncorrectable(
                    "environment_drive",
                    "environment variables are read with environment",
                    start,
                    end,
                    "help environment",
                )
                .with_fix(fix)
            }
        }
    }

    /// A wildcard path: the pattern becomes a glob argument of the command
    /// or a selecting stage before it.
    pub(in super::super) fn wildcard_path(
        &mut self,
        item: &BoundParam<'_>,
        variant: &Variant,
        bound: &Bound<'_>,
        stages: &mut [StageArgs],
    ) -> Result<Option<NurtStage>, Error> {
        let Some(value) = &item.value else {
            return Ok(None);
        };
        let written = self.plain(value)?;
        let (directory, pattern) = convert::split_wildcard(&written).ok_or_else(|| {
            self.uncorrectable(
                "wildcard_directory",
                "a wildcard is allowed in the last part of the path only",
                value.start,
                value.end,
                HELP_CORRECTIONS,
            )
        })?;
        // The directory starts after the opening quote of a quoted path and
        // ends before the closing one.
        let quote = usize::from(matches!(
            value.kind,
            ValueKind::Literal(_) | ValueKind::Expandable(_)
        ));
        let directory_start = value.start + quote;
        let directory_value = Value {
            kind: ValueKind::Bare(directory.to_owned()),
            start: directory_start,
            end: (directory_start + directory.len()).min(value.end.saturating_sub(quote)),
        };
        let directory_expr = self.path_expr(&directory_value)?;
        let span = self.span(value.start, value.end);
        if let Some(glob_arg) = &variant.wildcard_arg {
            let glob = if variant.recursive {
                format!("{RECURSIVE_GLOB}{pattern}")
            } else {
                pattern.to_owned()
            };
            if let Some(stage) = stages.first_mut() {
                if stage.has_named(glob_arg) {
                    return Err(self.uncorrectable(
                        "two_patterns",
                        "give the pattern in the path or in -Filter, not both",
                        item.start,
                        item.end,
                        HELP_CORRECTIONS,
                    ));
                }
                stage.positional.push(positional(directory_expr));
                stage.named.push(named(glob_arg, text(glob, span)));
            }
            return Ok(None);
        }
        let wildcard = &self.table.wildcard;
        let mut head = StageArgs::new(&wildcard.command);
        head.positional.push(positional(directory_expr));
        head.named
            .push(named(&wildcard.glob_arg, text(pattern, span)));
        for set in &wildcard.set {
            head.place(set.arg.as_deref(), vec![set_value(&set.value, span)]);
        }
        for absent in wildcard
            .absent
            .iter()
            .filter(|absent| !absent.params.iter().any(|name| bound.has(name)))
        {
            if let (Some(arg), Some(value)) = (&absent.arg, &absent.value) {
                head.named.push(named(arg, set_value(value, span)));
            }
        }
        Ok(Some(head.into_stage(span)))
    }

    /// `-Include` and `-Exclude` become `filter name ~ /…/i`.
    pub(in super::super) fn name_filter(
        &self,
        item: &BoundParam<'_>,
        exclude: bool,
    ) -> Result<NurtStage, Error> {
        let span = self.span(item.start, item.end);
        let value = item
            .value
            .as_ref()
            .ok_or_else(|| self.value_error(item, "a pattern is required"))?;
        let patterns: Vec<String> = list_items(value)
            .into_iter()
            .map(|item| {
                self.plain(item)
                    .map(|pattern| convert::wildcard_regex(&pattern))
            })
            .collect::<Result<_, _>>()?;
        let regex = if patterns.len() == 1 {
            patterns.concat()
        } else {
            format!("(?:{})", patterns.join("|"))
        };
        let op = if exclude {
            BinOp::NotMatch
        } else {
            BinOp::Match
        };
        Ok(NurtStage {
            name: FILTER_COMMAND.to_owned(),
            args: vec![positional(Expr::Bin {
                op,
                l: Box::new(ident(NAME_FIELD, span)),
                r: Box::new(Expr::Regex {
                    v: regex,
                    flags: IGNORE_CASE_FLAG.to_owned(),
                    span: Some(span),
                }),
                span: Some(span),
            })],
            span: Some(span),
        })
    }

    /// `-Name` of the registry: the value name is the last part of the path.
    pub(in super::super) fn registry_name(
        &self,
        bound: &Bound<'_>,
        stages: &mut [StageArgs],
    ) -> Result<(), Error> {
        let Some(value) = bound
            .with_role(Role::RegistryName)
            .and_then(|item| item.value.as_ref())
        else {
            return Ok(());
        };
        let name = self.plain(value)?;
        let scheme = &self.table.registry.scheme;
        let path_arg = stages
            .iter_mut()
            .flat_map(|stage| stage.positional.iter_mut())
            .find(
                |arg| matches!(&arg.value, Expr::Text { v, .. } if v.starts_with(scheme.as_str())),
            );
        if let Some(Arg {
            value: Expr::Text { v, .. },
            ..
        }) = path_arg
        {
            v.push('/');
            v.push_str(&name);
        }
        Ok(())
    }

    /// `New-Item -Path D -Name F` names the entry `D/F`.
    pub(in super::super) fn child_name(
        &self,
        bound: &Bound<'_>,
        stages: &mut [StageArgs],
    ) -> Result<(), Error> {
        let Some(item) = bound.with_role(Role::ChildName) else {
            return Ok(());
        };
        let Some(value) = &item.value else {
            return Ok(());
        };
        let name = self.plain(value)?;
        match stages
            .first_mut()
            .and_then(|stage| stage.positional.first_mut())
        {
            Some(Arg {
                value: Expr::Text { v, .. },
                ..
            }) => {
                if !v.ends_with('/') {
                    v.push('/');
                }
                v.push_str(&name.replace('\\', "/"));
                Ok(())
            }
            _ => Err(self.no_current_directory(item.start, item.end)),
        }
    }

    /// `-ArgumentList`: a list is kept; one text with white space is split,
    /// which is probable, and the unsplit text is the alternative.
    pub(in super::super) fn arguments(
        &self,
        item: &BoundParam<'_>,
    ) -> Result<(Vec<Expr>, Option<Vec<Expr>>), Error> {
        let Some(value) = &item.value else {
            return Ok((Vec::new(), None));
        };
        let span = self.span(value.start, value.end);
        if let ValueKind::List(items) = &value.kind {
            let exprs = items
                .iter()
                .map(|item| self.argument_text(item))
                .collect::<Result<_, _>>()?;
            return Ok((exprs, None));
        }
        let whole = self.plain(value)?;
        let parts: Vec<&str> = whole.split_whitespace().collect();
        if parts.len() <= 1 {
            return Ok((vec![text(whole, span)], None));
        }
        let split = parts.iter().map(|part| text(*part, span)).collect();
        Ok((split, Some(vec![text(whole, span)])))
    }

    /// `-Context 2` becomes `context: 2`; `-Context 1,3` becomes
    /// `before: 1 after: 3`.
    pub(in super::super) fn context_args(&self, item: &BoundParam<'_>) -> Result<Vec<Arg>, Error> {
        let invalid = || {
            self.value_error(
                item,
                "-Context takes one number or two numbers separated by a comma",
            )
        };
        let value = item.value.as_ref().ok_or_else(invalid)?;
        let span = self.span(value.start, value.end);
        let numbers = list_items(value)
            .into_iter()
            .map(|item| self.int(item))
            .collect::<Result<Vec<_>, _>>()?;
        let int = |v: i64| Expr::Int {
            v,
            span: Some(span),
        };
        match numbers.as_slice() {
            [both] => Ok(vec![named(CONTEXT_ARG, int(*both))]),
            [before, after] => Ok(vec![
                named(BEFORE_ARG, int(*before)),
                named(AFTER_ARG, int(*after)),
            ]),
            _ => Err(invalid()),
        }
    }

    /// `-NewName N` becomes `to: "N"`; `($_.Name + "S")` becomes `/$/ "S"`.
    pub(in super::super) fn new_name(&self, item: &BoundParam<'_>) -> Result<Vec<Expr>, Error> {
        let Some(value) = &item.value else {
            return Ok(Vec::new());
        };
        let span = self.span(value.start, value.end);
        if let Some(plain) = value.plain_text() {
            return Ok(vec![text(plain, span)]);
        }
        let inner = match &value.kind {
            ValueKind::Paren(script) => single_expression(script),
            ValueKind::Binary { .. } => Some(value),
            _ => None,
        };
        let affix = inner.and_then(|inner| match &inner.kind {
            ValueKind::Binary { op, left, right } if op == "+" => {
                if is_item_name(left) {
                    right
                        .plain_text()
                        .map(|suffix| ("$", suffix.replace('$', "$$")))
                } else if is_item_name(right) {
                    left.plain_text()
                        .map(|prefix| ("^", prefix.replace('$', "$$")))
                } else {
                    None
                }
            }
            _ => None,
        });
        let (anchor, added) = affix.ok_or_else(|| {
            self.uncorrectable(
                "computed_name",
                "a computed name has no Nurt form; rename with a pattern: rename /old/ \"new\"",
                value.start,
                value.end,
                "help rename",
            )
        })?;
        Ok(vec![
            Expr::Regex {
                v: anchor.to_owned(),
                flags: String::new(),
                span: Some(span),
            },
            text(added, span),
        ])
    }

    /// `(Get-Content F)` as an argument of `Compare-Object` is the file `F`.
    pub(in super::super) fn content_path(&mut self, value: &Value) -> Result<Expr, Error> {
        let table = self.table;
        let path = match &value.kind {
            ValueKind::Paren(script) => match single_command_of(script) {
                Some(command)
                    if table.cmdlet(&command.name).is_some_and(|cmdlet| {
                        cmdlet.name().eq_ignore_ascii_case(CONTENT_CMDLET)
                    }) =>
                {
                    command.args.iter().find_map(|arg| match arg {
                        RawArg::Value(value) => Some(value.clone()),
                        RawArg::Param { .. } => None,
                    })
                }
                _ => None,
            },
            _ => None,
        };
        match path {
            Some(path) => self.path_expr(&path),
            None => Err(self.uncorrectable(
                "compare_objects",
                "only files are compared; compare them with diff \"A\" \"B\"",
                value.start,
                value.end,
                "help diff",
            )),
        }
    }

    /// Translates the value as a map.
    pub(in super::super) fn map(&self, value: &Value) -> Result<Expr, Error> {
        let span = self.span(value.start, value.end);
        let ValueKind::Hash(entries) = &value.kind else {
            return Err(self.uncorrectable(
                "invalid_value",
                "a hash table @{ name = value } is required",
                value.start,
                value.end,
                HELP_CORRECTIONS,
            ));
        };
        let entries = entries
            .iter()
            .map(|(key, value)| {
                Ok(MapEntry {
                    k: key.clone(),
                    v: text(self.plain(value)?, span),
                    span: Some(span),
                })
            })
            .collect::<Result<_, Error>>()?;
        Ok(Expr::Map {
            entries,
            span: Some(span),
        })
    }

    /// Property names mapped to the fields of the input record.
    pub(in super::super) fn fields(
        &mut self,
        value: &Value,
        chain: &Chain,
        order: bool,
        rule: RuleId,
        class: &mut Class,
    ) -> Result<Vec<Expr>, Error> {
        let record = self.input_record(chain.record.as_deref(), value.start, value.end)?;
        let mut exprs = Vec::new();
        for item in list_items(value) {
            let span = self.span(item.start, item.end);
            if matches!(item.kind, ValueKind::Hash(_)) {
                return Err(self.uncorrectable(
                    "calculated_property",
                    "calculated properties have no Nurt form; select fields and compute with evaluate",
                    item.start,
                    item.end,
                    "help select",
                ));
            }
            let property = self.plain(item)?;
            let field = record
                .field(&property)
                .ok_or_else(|| self.unknown_property(&property, record, item.start, item.end))?;
            if order && field.is_text() {
                *class = Class::Probable;
                let assumption = self.table.comparison.order_assumption.clone();
                self.assume(rule, &assumption);
            }
            exprs.push(ident(field.field.clone(), span));
        }
        Ok(exprs)
    }

    /// Translates the record of the input.
    pub(in super::super) fn input_record(
        &self,
        record: Option<&str>,
        start: usize,
        end: usize,
    ) -> Result<&'a Record, Error> {
        let table = self.table;
        record.and_then(|name| table.record(name)).ok_or_else(|| {
            self.uncorrectable(
                "unknown_record",
                "the properties of the input objects are not known; write the Nurt fields",
                start,
                end,
                "help describe",
            )
        })
    }

    /// Builds the error of an unknown property.
    pub(crate) fn unknown_property(
        &self,
        property: &str,
        record: &Record,
        start: usize,
        end: usize,
    ) -> Error {
        self.uncorrectable(
            "unknown_property",
            format!(
                "property {property} has no field in {} records; properties: {}",
                record.name,
                record.property_names().join(", ")
            ),
            start,
            end,
            "help describe",
        )
    }

    /// Translates the Where-Object command.
    pub(in super::super) fn where_object(
        &mut self,
        command: &Command,
        cmdlet: &Cmdlet,
        chain: &mut Chain,
    ) -> Result<(), Error> {
        if chain.is_empty() {
            return Err(self.uncorrectable(
                "filter_without_input",
                "Where-Object filters the output of a command; write the command before it",
                command.start,
                command.end,
                "help filter",
            ));
        }
        let record = self.input_record(chain.record.as_deref(), command.start, command.end)?;
        let condition = script_block::where_condition(self, command, record)?;
        let span = self.span(command.start, command.end);
        let stage = NurtStage {
            name: FILTER_COMMAND.to_owned(),
            args: vec![positional(condition.expr)],
            span: Some(span),
        };
        let class = if condition.assumptions.is_empty() {
            cmdlet.class.unwrap_or(Class::Certain)
        } else {
            Class::Probable
        };
        for assumption in &condition.assumptions {
            self.assume(cmdlet.rule, assumption);
        }
        let to = fragment_text(std::slice::from_ref(&stage));
        chain.push(stage);
        self.command_correction(cmdlet.rule, class, (command.start, command.end), to);
        Ok(())
    }

    /// Translates the ForEach-Object command.
    pub(in super::super) fn foreach_object(
        &mut self,
        command: &Command,
        cmdlet: &Cmdlet,
        chain: &mut Chain,
    ) -> Result<(), Error> {
        let range = (command.start, command.end);
        if let Some(properties) = script_block::selected_properties(command) {
            let record = self.input_record(chain.record.as_deref(), command.start, command.end)?;
            let span = self.span(command.start, command.end);
            let args = properties
                .iter()
                .map(|property| {
                    record
                        .field(property)
                        .map(|field| positional(ident(field.field.clone(), span)))
                        .ok_or_else(|| {
                            self.unknown_property(property, record, command.start, command.end)
                        })
                })
                .collect::<Result<Vec<_>, _>>()?;
            let stage = NurtStage {
                name: SELECT_COMMAND.to_owned(),
                args,
                span: Some(span),
            };
            let to = fragment_text(std::slice::from_ref(&stage));
            chain.push(stage);
            self.command_correction(cmdlet.rule, Class::Certain, range, to);
            return Ok(());
        }
        if script_block::has_parallel(command) {
            return Err(self.uncorrectable(
                "parallel_loop",
                "no loops; write each (RECORDS) as item { … } parallel: N, where N is the -ThrottleLimit and the block is the script block",
                range.0,
                range.1,
                "help each",
            ));
        }
        if let Some(replacement) = script_block::line_replacement(command) {
            let on_lines = self
                .input_record(chain.record.as_deref(), command.start, command.end)
                .is_ok_and(|record| record.name == "line");
            if on_lines {
                let span = self.span(command.start, command.end);
                let flags = if replacement.ignore_case { "i" } else { "" };
                let stage = NurtStage {
                    name: "replace".to_owned(),
                    args: vec![
                        positional(Expr::Regex {
                            v: replacement.pattern,
                            flags: flags.to_owned(),
                            span: Some(span),
                        }),
                        positional(text(replacement.with, span)),
                    ],
                    span: Some(span),
                };
                let to = fragment_text(std::slice::from_ref(&stage));
                chain.push(stage);
                self.command_correction(cmdlet.rule, Class::Certain, range, to);
                return Ok(());
            }
        }
        let mut error = self.uncorrectable(
            "no_loops",
            "no loops; one pattern per step",
            range.0,
            range.1,
            HELP_CORRECTIONS,
        );
        if let Some(inner) = script_block::single_command(command) {
            let saved = (
                self.corrections.len(),
                self.assumptions.len(),
                self.notes.len(),
            );
            let mut proposal = Chain {
                head: chain.head.clone(),
                stages: chain.stages.clone(),
                record: chain.record.clone(),
                ..Chain::default()
            };
            if self.command(&inner, false, &mut proposal).is_ok() {
                if let Some(stage) = proposal.all_stages().last() {
                    error = error.with_help(format!("help {}", stage.name));
                }
                if let Some(pipeline) = proposal.pipeline(self.span(range.0, range.1)) {
                    error = error.with_fix(statement_text(&NurtStatement::Pipeline(pipeline)));
                }
            }
            self.corrections.truncate(saved.0);
            self.assumptions.truncate(saved.1);
            self.notes.truncate(saved.2);
        }
        Err(error)
    }

    /// `attrib [+r|-r|+h|-h] F` becomes `attributes "F" readonly: true`;
    /// `attrib F` becomes `info "F"`.
    pub(in super::super) fn attrib(
        &mut self,
        command: &Command,
        cmdlet: &Cmdlet,
        chain: &mut Chain,
    ) -> Result<(), Error> {
        let span = self.span(command.start, command.end);
        let mut path = None;
        let mut flags = Vec::new();
        for arg in &command.args {
            let (written, start, end, value) = match arg {
                RawArg::Param {
                    name, start, end, ..
                } => (format!("-{name}"), *start, *end, None),
                RawArg::Value(value) => (
                    value.plain_text().unwrap_or_default(),
                    value.start,
                    value.end,
                    Some(value),
                ),
            };
            let flag = ATTRIB_FLAGS
                .iter()
                .find(|(name, _, _)| name.eq_ignore_ascii_case(&written));
            match (flag, value) {
                (Some((_, name, set)), _) => flags.push(named(
                    name,
                    Expr::Bool {
                        v: *set,
                        span: Some(span),
                    },
                )),
                (None, Some(value)) if path.is_none() && !is_cmd_switch(&written) => {
                    path = Some(self.path_expr(value)?)
                }
                _ => {
                    return Err(self.uncorrectable(
                        "attrib_flag",
                        "only +r, -r, +h and -h have a Nurt form; set other attributes with attributes",
                        start,
                        end,
                        "help attributes",
                    ));
                }
            }
        }
        let path = path.ok_or_else(|| self.no_current_directory(command.start, command.end))?;
        let name = if flags.is_empty() {
            INFO_COMMAND
        } else {
            ATTRIBUTES_COMMAND
        };
        let mut args = vec![positional(path)];
        args.extend(flags);
        let stage = NurtStage {
            name: name.to_owned(),
            args,
            span: Some(span),
        };
        let to = fragment_text(std::slice::from_ref(&stage));
        chain.push(stage);
        self.command_correction(
            cmdlet.rule,
            Class::Certain,
            (command.start, command.end),
            to,
        );
        Ok(())
    }

    /// `Tee-Object F` after a program becomes `tee: ["F"]` of its `run`;
    /// `-Append` is `mode: append`. The copy of records has no Nurt form.
    pub(in super::super) fn tee_object(
        &mut self,
        command: &Command,
        cmdlet: &Cmdlet,
        continued: bool,
        chain: &mut Chain,
    ) -> Result<(), Error> {
        let span = self.span(command.start, command.end);
        let mut path: Option<Value> = None;
        let mut append = false;
        let mut args = command.args.iter();
        while let Some(arg) = args.next() {
            match arg {
                RawArg::Param {
                    name,
                    value,
                    start,
                    end,
                } => {
                    let lower = name.to_ascii_lowercase();
                    if lower == "append" {
                        append = true;
                    } else if matches!(lower.as_str(), "filepath" | "path" | "literalpath") {
                        let given = match value {
                            Some(value) => Some(value.clone()),
                            None => match args.next() {
                                Some(RawArg::Value(value)) => Some(value.clone()),
                                _ => None,
                            },
                        };
                        path = given;
                    } else {
                        return Err(self.uncorrectable(
                            "tee_parameter",
                            format!(
                                "`-{name}` has no Nurt form; Tee-Object takes a file and -Append"
                            ),
                            *start,
                            *end,
                            "help run",
                        ));
                    }
                }
                RawArg::Value(value) if path.is_none() => path = Some(value.clone()),
                RawArg::Value(value) => {
                    return Err(self.uncorrectable(
                        "tee_parameter",
                        "Tee-Object takes one file",
                        value.start,
                        value.end,
                        "help run",
                    ));
                }
            }
        }
        let Some(path) = path else {
            return Err(self.uncorrectable(
                "tee_parameter",
                "Tee-Object needs a file",
                command.start,
                command.end,
                "help run",
            ));
        };
        // At the end of a pipeline the copy is the only output that remains:
        // `write` the records to the file.
        if !continued
            && chain
                .last_mut()
                .is_some_and(|stage| stage.name != RUN_COMMAND)
        {
            let file = self.path_expr(&path)?;
            let mode = if append { "append" } else { "overwrite" };
            let write = NurtStage {
                name: "write".to_owned(),
                args: vec![
                    Arg {
                        name: None,
                        value: file,
                        span: Some(span),
                    },
                    named(
                        "mode",
                        Expr::Ident {
                            v: mode.to_owned(),
                            span: Some(span),
                        },
                    ),
                ],
                span: Some(span),
            };
            let to = fragment_text(std::slice::from_ref(&write));
            chain.push(write);
            self.command_correction(
                cmdlet.rule,
                Class::Certain,
                (command.start, command.end),
                to,
            );
            return Ok(());
        }
        if chain
            .last_mut()
            .is_none_or(|stage| stage.name != RUN_COMMAND)
        {
            return Err(self.uncorrectable(
                "tee_without_program",
                "Tee-Object is translated after a program, as tee: of its run; write the records with write and read them again with lines",
                command.start,
                command.end,
                "help run",
            ));
        }
        let file = self.path_expr(&path)?;
        if let Some(stage) = chain.last_mut() {
            stage.args.push(named(
                "tee",
                Expr::List {
                    items: vec![file],
                    span: Some(span),
                },
            ));
            if append {
                stage.args.push(named(
                    "mode",
                    Expr::Ident {
                        v: "append".to_owned(),
                        span: Some(span),
                    },
                ));
            }
            let to = fragment_text(std::slice::from_ref(stage));
            self.command_correction(
                cmdlet.rule,
                Class::Certain,
                (command.start, command.end),
                to,
            );
        }
        Ok(())
    }

    /// `New-Object System.Net.Sockets.TcpClient("host", 80)` and the same with
    /// `-ArgumentList` become the connection `net.tcp "host" 80 receive: none`;
    /// `UdpClient` becomes `net.udp`. The object is not kept: the connection is
    /// opened and closed by the one command, and the stream of the client has
    /// no Nurt form, so the text to send is given with `send:`.
    pub(in super::super) fn new_object(
        &mut self,
        command: &Command,
        cmdlet: &Cmdlet,
        chain: &mut Chain,
    ) -> Result<(), Error> {
        let span = self.span(command.start, command.end);
        let mut type_name: Option<String> = None;
        let mut arguments: Vec<Value> = Vec::new();
        let mut args = command.args.iter();
        while let Some(arg) = args.next() {
            match arg {
                RawArg::Param {
                    name,
                    value,
                    start,
                    end,
                } => {
                    let lower = name.to_ascii_lowercase();
                    let given = match value {
                        Some(value) => Some(value.clone()),
                        None => match args.next() {
                            Some(RawArg::Value(value)) => Some(value.clone()),
                            _ => None,
                        },
                    };
                    match (lower.as_str(), given) {
                        ("typename", Some(value)) => type_name = value.plain_text(),
                        ("argumentlist" | "args", Some(value)) => {
                            arguments.extend(value_items(&value));
                        }
                        _ => {
                            return Err(self.uncorrectable(
                                "new_object_parameter",
                                format!("`-{name}` has no Nurt form; New-Object takes a type and its arguments"),
                                *start,
                                *end,
                                "help net.tcp",
                            ));
                        }
                    }
                }
                RawArg::Value(value) if type_name.is_none() => type_name = value.plain_text(),
                RawArg::Value(value) => arguments.extend(value_items(value)),
            }
        }
        let kind = type_name
            .as_deref()
            .map(|name| name.rsplit('.').next().unwrap_or(name).to_ascii_lowercase());
        let command_name = match kind.as_deref() {
            Some("tcpclient") => "net.tcp",
            Some("udpclient") => "net.udp",
            _ => {
                return Err(self.uncorrectable(
                    "new_object_type",
                    "only TcpClient and UdpClient have a Nurt form; objects of other types have none",
                    command.start,
                    command.end,
                    "help net.tcp",
                ));
            }
        };
        let [host, port] = arguments.as_slice() else {
            return Err(self.uncorrectable(
                "new_object_arguments",
                "the client needs a host and a port, written as New-Object System.Net.Sockets.TcpClient(\"host\", 80)",
                command.start,
                command.end,
                "help net.tcp",
            ));
        };
        let host_text = self.plain(host)?;
        let port_text = self.plain(port)?;
        let Ok(port_number) = port_text.parse::<i64>() else {
            return Err(self.uncorrectable(
                "new_object_arguments",
                "the port must be a number",
                port.start,
                port.end,
                "help net.tcp",
            ));
        };
        let stage = NurtStage {
            name: command_name.to_owned(),
            args: vec![
                positional(text(host_text, span)),
                positional(Expr::Int {
                    v: port_number,
                    span: Some(span),
                }),
                named(
                    "receive",
                    Expr::Ident {
                        v: "none".to_owned(),
                        span: Some(span),
                    },
                ),
            ],
            span: Some(span),
        };
        let to = fragment_text(std::slice::from_ref(&stage));
        chain.push(stage);
        self.command_correction(
            cmdlet.rule,
            Class::Certain,
            (command.start, command.end),
            to,
        );
        self.note(
            cmdlet.rule,
            "the client is not kept: the connection is opened and closed by the one command; give the text to send with send:",
        );
        Ok(())
    }

    /// `icacls P` becomes `info "P"`; changes of permissions have no
    /// translation.
    pub(in super::super) fn icacls(
        &mut self,
        command: &Command,
        cmdlet: &Cmdlet,
        chain: &mut Chain,
    ) -> Result<(), Error> {
        let span = self.span(command.start, command.end);
        let [RawArg::Value(value)] = command.args.as_slice() else {
            return Err(self.uncorrectable(
                "permission_change",
                "permissions are changed with attributes acl:",
                command.start,
                command.end,
                "help attributes",
            ));
        };
        let path = self.path_expr(value)?;
        let stage = NurtStage {
            name: INFO_COMMAND.to_owned(),
            args: vec![positional(path)],
            span: Some(span),
        };
        let to = fragment_text(std::slice::from_ref(&stage));
        chain.push(stage);
        self.command_correction(
            cmdlet.rule,
            Class::Certain,
            (command.start, command.end),
            to,
        );
        Ok(())
    }

    /// `schtasks /delete`, `/run`, `/change`, `/query` and `/create` become
    /// the commands of `schedule`: a task of the scheduler is a schedule.
    pub(in super::super) fn schtasks(
        &mut self,
        command: &Command,
        cmdlet: &Cmdlet,
        chain: &mut Chain,
    ) -> Result<(), Error> {
        let range = (command.start, command.end);
        let span = self.span(range.0, range.1);
        let mut words = Vec::with_capacity(command.args.len());
        for arg in &command.args {
            let word = match arg {
                // A count such as `/mo 15` is read as a number.
                RawArg::Value(Value {
                    kind: ValueKind::Number(number),
                    ..
                }) if number.exponent == 0 => number.int.map(|int| int.to_string()),
                RawArg::Value(value) => value.plain_text(),
                RawArg::Param { .. } => None,
            };
            let Some(word) = word else {
                return Err(self.schtasks_form(range));
            };
            words.push(word);
        }
        let task = option_of(&words, "/tn");
        let verb = words.first().map(|word| word.to_ascii_lowercase());
        let has = |name: &str| words.iter().any(|word| word.eq_ignore_ascii_case(name));
        let stage = match (verb.as_deref(), task) {
            (Some("/delete"), Some(task)) => schedule_stage("schedule.remove", Some(task), span),
            (Some("/run"), Some(task)) => schedule_stage("schedule.run", Some(task), span),
            (Some("/change"), Some(task)) if has("/disable") => {
                schedule_stage("schedule.pause", Some(task), span)
            }
            (Some("/change"), Some(task)) if has("/enable") => {
                schedule_stage("schedule.resume", Some(task), span)
            }
            (Some("/query"), task) => schedule_stage("schedule.list", task, span),
            (Some("/create"), Some(task)) => match schtasks_create(&words, task, span) {
                Some(stage) => stage,
                None => return Err(self.schtasks_form(range)),
            },
            _ => return Err(self.schtasks_form(range)),
        };
        let to = fragment_text(std::slice::from_ref(&stage));
        chain.push(stage);
        self.command_correction(cmdlet.rule, Class::Certain, range, to);
        Ok(())
    }

    /// Translates the form of the schtasks command.
    pub(in super::super) fn schtasks_form(&mut self, range: (usize, usize)) -> Error {
        self.uncorrectable(
            "system_task",
            "only /create with /sc daily, hourly or minute, and /delete, /run, /change with /enable or /disable, and /query have a Nurt form; use the commands of schedule",
            range.0,
            range.1,
            "help schedule.create",
        )
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
