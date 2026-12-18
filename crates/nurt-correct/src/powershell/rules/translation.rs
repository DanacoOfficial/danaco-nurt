// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::powershell::rules::translation
// Responsibility:   Methods of the session that translate PowerShell statements: corrections, variables, environment, pipelines, redirections and commands.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

impl<'a> Session<'a> {
    /// Creates the translation of the input.
    pub(crate) fn new(
        table: &'a PowerShellTable,
        context: &'a TranslateContext<'a>,
        input: &'a str,
    ) -> Self {
        Self {
            table,
            context,
            input,
            positions: Positions::new(input),
            corrections: Vec::new(),
            assumptions: Vec::new(),
            notes: Vec::new(),
            options: RequestOptions::default(),
            alternatives: Vec::new(),
            lets: context
                .lets
                .iter()
                .map(|name| (name.clone(), None))
                .collect(),
            location: None,
            statement: 0,
        }
    }

    /// Returns the span of the range.
    pub(crate) fn span(&self, start: usize, end: usize) -> Span {
        self.positions.span(self.input, start, end)
    }

    /// Returns the source text of the range.
    pub(crate) fn source(&self, start: usize, end: usize) -> &'a str {
        self.input.get(start..end).unwrap_or_default()
    }

    /// Returns the location of the range.
    pub(super) fn at(&self, start: usize, end: usize) -> At {
        let (line, column) = self.positions.at(self.input, start);
        let length = self.source(start, end).chars().count();
        At::new(line, column, u32::try_from(length).unwrap_or(u32::MAX))
    }

    /// Returns the position of the range.
    pub(super) fn position(&self, start: usize, end: usize) -> TextPosition {
        let (line, column) = self.positions.at(self.input, start);
        let length = self.source(start, end).chars().count();
        TextPosition {
            line,
            column,
            length: Some(u32::try_from(length).unwrap_or(u32::MAX)),
        }
    }

    /// An error of the parse stage at a range of the input.
    pub(crate) fn error(
        &self,
        code: ErrorCode,
        message: impl Into<String>,
        start: usize,
        end: usize,
    ) -> Error {
        let stage = code.stages().first().copied().unwrap_or(ErrorStage::Parse);
        Error::new(code, message)
            .with_stage(stage)
            .with_at(self.at(start, end))
            .with_found(self.source(start, end))
    }

    /// An `E_UNCORRECTABLE` error with its problem and help topic.
    pub(crate) fn uncorrectable(
        &self,
        problem: &str,
        message: impl Into<String>,
        start: usize,
        end: usize,
        help: &str,
    ) -> Error {
        self.error(ErrorCode::Uncorrectable, message, start, end)
            .with_problem(problem)
            .with_help(help)
    }

    /// Records a correction of the rule.
    pub(super) fn record_correction(
        &mut self,
        rule: RuleId,
        range: (usize, usize),
        to: String,
        kind: CorrectionKind,
    ) {
        let from = self.source(range.0, range.1).to_owned();
        let correction = Correction::new(rule, Class::Certain, from, to, kind)
            .with_at(self.position(range.0, range.1));
        self.corrections.push(correction);
    }

    /// Inserts the correction of a command before the path corrections
    /// recorded while its arguments were converted.
    pub(super) fn command_correction(
        &mut self,
        rule: RuleId,
        class: Class,
        range: (usize, usize),
        to: String,
    ) {
        let index = self
            .corrections
            .iter()
            .rposition(|correction| {
                correction
                    .at
                    .is_some_and(|at| self.byte_before(at, range.0))
            })
            .map_or(0, |index| index + 1);
        let from = self.source(range.0, range.1).to_owned();
        let correction = Correction::new(rule, class, from, to, CorrectionKind::Habit)
            .with_at(self.position(range.0, range.1));
        self.corrections.insert(index, correction);
    }

    /// Returns the byte before the position at the offset.
    pub(super) fn byte_before(&self, at: TextPosition, offset: usize) -> bool {
        let (line, column) = self.positions.at(self.input, offset);
        (at.line, at.column) < (line, column)
    }

    /// Records an assumption of the rule.
    pub(crate) fn assume(&mut self, rule: RuleId, text: &str) {
        let assumption = Assumption {
            rule: rule.to_string(),
            text: text.to_owned(),
        };
        if !self.assumptions.contains(&assumption) {
            self.assumptions.push(assumption);
        }
    }

    /// Adds a note of the rule.
    pub(super) fn note(&mut self, rule: RuleId, text: &str) {
        if !text.is_empty() {
            self.notes.push(Assumption {
                rule: rule.to_string(),
                text: text.to_owned(),
            });
        }
    }

    /// Returns the record of the variable with the name.
    pub(super) fn let_record(&self, name: &str) -> Option<Option<String>> {
        self.lets
            .iter()
            .rev()
            .find(|(known, _)| known == name)
            .map(|(_, record)| record.clone())
    }

    /// Adds `let` names whose record type is known from earlier calls; a
    /// later binding of a name replaces an earlier one.
    pub(crate) fn know_lets(&mut self, known: &[LetBinding]) {
        self.lets.extend(
            known
                .iter()
                .map(|binding| (binding.name.clone(), binding.record.clone())),
        );
    }

    /// Number of `let` names known so far.
    pub(crate) fn let_count(&self) -> usize {
        self.lets.len()
    }

    /// The `let` names bound after the first `start` known names.
    pub(crate) fn lets_since(&self, start: usize) -> Vec<LetBinding> {
        self.lets
            .get(start..)
            .unwrap_or_default()
            .iter()
            .map(|(name, record)| LetBinding {
                name: name.clone(),
                record: record.clone(),
            })
            .collect()
    }

    /// Returns the value of the variable that the written text names.
    pub(crate) fn known_let(&self, written: &str) -> Option<String> {
        let_name(written).filter(|name| self.let_record(name).is_some())
    }

    /// Translates one statement of the script.
    pub(crate) fn statement(
        &mut self,
        statement: &Statement,
        index: usize,
    ) -> Result<TranslatedStatement, Error> {
        self.statement = index;
        match &statement.kind {
            StatementKind::Pipeline(pipeline) => {
                if let Some(exit) = self.environment_exit(pipeline, statement.start, statement.end)
                {
                    return exit;
                }
                if let Some(removal) = self.environment_removal(pipeline, statement) {
                    return Ok(removal);
                }
                if let Some(setting) = self.environment_setting(pipeline, statement) {
                    return setting;
                }
                let (pipeline, _) = self.pipeline(pipeline)?;
                self.require_working_directory(&pipeline, statement.start, statement.end)?;
                let effect = self.pipeline_effect(&pipeline);
                Ok(TranslatedStatement {
                    statement: NurtStatement::Pipeline(pipeline),
                    effect,
                })
            }
            StatementKind::AssignMember { target, value } => {
                self.priority_assignment(target, value, statement.start, statement.end)
            }
            StatementKind::Assign {
                var,
                var_start,
                var_end,
                value,
            } => {
                if var.is_environment() {
                    return self.environment_assignment(statement, var, value);
                }
                if var.scope.is_some() {
                    return Err(self.uncorrectable(
                        "variable_scope",
                        "scoped variables are not set; name a result with let",
                        statement.start,
                        statement.end,
                        "help run",
                    ));
                }
                if is_preference_variable(&var.name) {
                    return Err(self.uncorrectable(
                        "preference_variable",
                        format!(
                            "`${}` has no Nurt form: a program stops at its first error and shows every result; remove the assignment, and use `on_missing: skip` of the command instead of -ErrorAction SilentlyContinue",
                            var.name
                        ),
                        statement.start,
                        statement.end,
                        HELP_CORRECTIONS,
                    ));
                }
                let name = let_name(&var.name).ok_or_else(|| {
                    self.uncorrectable(
                        "variable_name",
                        format!(
                            "`${}` is not a valid let name; use lower-case letters, digits and `_`, and not a word of the language",
                            var.name
                        ),
                        *var_start,
                        *var_end,
                        HELP_CORRECTIONS,
                    )
                })?;
                let (pipeline, record) = self.pipeline(value)?;
                if self.pipeline_effect(&pipeline) {
                    return Err(self.uncorrectable(
                        "effect_in_let",
                        "let names the result of reading; run the changing command as its own program",
                        statement.start,
                        statement.end,
                        "help let",
                    ));
                }
                let rule = self.table.syntax.assignment;
                self.record_correction(
                    rule,
                    (*var_start, value.start),
                    format!("let {name} ="),
                    CorrectionKind::Habit,
                );
                self.lets.push((name.clone(), record));
                let span = self.span(statement.start, statement.end);
                Ok(TranslatedStatement {
                    statement: NurtStatement::Let(Let {
                        name,
                        value: pipeline,
                        span: Some(span),
                    }),
                    effect: false,
                })
            }
        }
    }

    /// The rule of the process commands, `P22`.
    pub(super) fn process_rule(&self) -> RuleId {
        RuleId::new(RuleFamily::PowerShell, PROCESS_RULE_NUMBER).unwrap_or(self.table.syntax.call)
    }

    /// `[Environment]::Exit(3)` becomes `exit 3`; any other statement gives
    /// `None`.
    pub(super) fn environment_exit(
        &mut self,
        pipeline: &Pipeline,
        start: usize,
        end: usize,
    ) -> Option<Result<TranslatedStatement, Error>> {
        let [
            Element::Expression(Value {
                kind:
                    ValueKind::Member {
                        base,
                        name,
                        args: Some(args),
                    },
                ..
            }),
        ] = pipeline.elements.as_slice()
        else {
            return None;
        };
        let ValueKind::Type(type_name) = &base.kind else {
            return None;
        };
        if !type_name.eq_ignore_ascii_case("Environment") || !name.eq_ignore_ascii_case("Exit") {
            return None;
        }
        let span = self.span(start, end);
        let code = match args.as_slice() {
            [
                Value {
                    kind: ValueKind::Number(number),
                    ..
                },
            ] if number.exponent == 0 && number.int.is_some_and(|int| (0..=255).contains(&int)) => {
                number.int
            }
            _ => None,
        };
        let Some(code) = code else {
            return Some(Err(self.uncorrectable(
                "exit_code",
                "the exit code is an integer from 0 to 255 written out; `exit` ends the program with it",
                start,
                end,
                "help exit",
            )));
        };
        let statement = NurtStatement::Exit(Exit {
            code: Some(Expr::Int {
                v: code,
                span: Some(span),
            }),
            span: Some(span),
        });
        let rule = self.process_rule();
        let to = statement_text(&statement);
        self.command_correction(rule, Class::Certain, (start, end), to);
        Some(Ok(TranslatedStatement {
            statement,
            effect: false,
        }))
    }

    /// `$p.PriorityClass = 'High'` becomes `@p |> renice high`: the priority
    /// of the processes of the result `p`.
    pub(super) fn priority_assignment(
        &mut self,
        target: &Value,
        value: &Pipeline,
        start: usize,
        end: usize,
    ) -> Result<TranslatedStatement, Error> {
        let ValueKind::Member {
            base,
            name,
            args: None,
        } = &target.kind
        else {
            return Err(self.expression_error(target));
        };
        let ValueKind::Variable(var) = &base.kind else {
            return Err(self.expression_error(target));
        };
        if !name.eq_ignore_ascii_case("PriorityClass") {
            return Err(self.uncorrectable(
                "member_assignment",
                "only the property PriorityClass of a process can be set; other properties have no Nurt form",
                start,
                end,
                HELP_CORRECTIONS,
            ));
        }
        let let_name = self
            .known_let(&var.name)
            .ok_or_else(|| self.unknown_variable(&var.name, base.start, base.end))?;
        let written = match value.elements.as_slice() {
            [Element::Expression(written)] => priority_class_name(written),
            _ => None,
        };
        let mapped = match written.as_deref().map(str::to_ascii_lowercase).as_deref() {
            Some("idle" | "belownormal") => "low",
            Some("normal") => "normal",
            Some("abovenormal" | "high" | "realtime") => "high",
            _ => {
                return Err(self.uncorrectable(
                    "priority_class",
                    "the priority class is Idle, BelowNormal, Normal, AboveNormal, High or RealTime written out",
                    start,
                    end,
                    "help renice",
                ));
            }
        };
        let span = self.span(start, end);
        let stage = NurtStage {
            name: RENICE_COMMAND.to_owned(),
            args: vec![positional(Expr::Ident {
                v: mapped.to_owned(),
                span: Some(span),
            })],
            span: Some(span),
        };
        let pipeline = NurtPipeline {
            head: Head::Ref(Ref {
                name: let_name,
                fields: Vec::new(),
                span: Some(span),
            }),
            stages: vec![stage],
            span: Some(span),
        };
        let rule = self.process_rule();
        let to =
            statement_text(&NurtStatement::Pipeline(pipeline.clone())).replace("\n|> ", " |> ");
        self.command_correction(rule, Class::Certain, (start, end), to);
        Ok(TranslatedStatement {
            statement: NurtStatement::Pipeline(pipeline),
            effect: true,
        })
    }

    /// `$env:NAME = value`: the variable of the session, which the programs
    /// of the later calls get. `$null` removes the variable.
    pub(super) fn environment_assignment(
        &mut self,
        statement: &Statement,
        var: &super::super::lex::VarRef,
        value: &Pipeline,
    ) -> Result<TranslatedStatement, Error> {
        let [Element::Expression(inner)] = value.elements.as_slice() else {
            return Err(self.uncorrectable(
                "variable_scope",
                "an environment variable is set to one value: a text, a number or a named result",
                statement.start,
                statement.end,
                HELP_CORRECTIONS,
            ));
        };
        let removes = matches!(
            &inner.kind,
            ValueKind::Variable(null) if null.scope.is_none() && null.name.eq_ignore_ascii_case("null")
        );
        let expr = if removes {
            Expr::Null { span: None }
        } else {
            match self.output_value(inner)? {
                Expr::Int { v, .. } => Expr::Text {
                    v: v.to_string(),
                    span: None,
                },
                other => other,
            }
        };
        Ok(self.session_environment(statement, vec![(var.name.clone(), expr)]))
    }

    /// `[Environment]::SetEnvironmentVariable('NAME', 'value')` with the
    /// process scope or none: the variable of the session. `None` for any
    /// other statement.
    pub(super) fn environment_setting(
        &mut self,
        pipeline: &Pipeline,
        statement: &Statement,
    ) -> Option<Result<TranslatedStatement, Error>> {
        let [Element::Expression(value)] = pipeline.elements.as_slice() else {
            return None;
        };
        let ValueKind::Member {
            base,
            name,
            args: Some(args),
        } = &value.kind
        else {
            return None;
        };
        let ValueKind::Type(type_name) = &base.kind else {
            return None;
        };
        let kind = type_name.to_ascii_lowercase();
        let is_setter = kind.strip_prefix("system.").unwrap_or(&kind) == "environment"
            && name.eq_ignore_ascii_case("setenvironmentvariable");
        is_setter.then(|| self.set_environment_variable(statement, args))
    }

    /// Translates the setting of an environment variable.
    pub(super) fn set_environment_variable(
        &mut self,
        statement: &Statement,
        args: &[Value],
    ) -> Result<TranslatedStatement, Error> {
        let refuse = |this: &Self, problem: &str, message: &str| {
            this.uncorrectable(
                problem,
                message,
                statement.start,
                statement.end,
                "help environment",
            )
        };
        let ([name_arg, value_arg] | [name_arg, value_arg, _]) = args else {
            return Err(refuse(
                self,
                "environment_call",
                "SetEnvironmentVariable takes a name, a value and optionally a scope",
            ));
        };
        if let Some(scope) = args.get(2) {
            let process = matches!(
                &scope.kind,
                ValueKind::Literal(text) | ValueKind::Bare(text) if text.eq_ignore_ascii_case("process")
            );
            if !process {
                return Err(refuse(
                    self,
                    "environment_scope",
                    "only the variables of the session are set; persistent variables of the account or of the machine are written to the registry",
                ));
            }
        }
        let name = match self.value_expr(name_arg)? {
            Expr::Text { v, .. } if !v.is_empty() && !v.contains(['=', '\0']) => v,
            _ => {
                return Err(refuse(
                    self,
                    "environment_call",
                    "the name of the variable is a text",
                ));
            }
        };
        let value = match self.value_expr(value_arg)? {
            Expr::Int { v, .. } => Expr::Text {
                v: v.to_string(),
                span: None,
            },
            other => other,
        };
        Ok(self.session_environment(statement, vec![(name, value)]))
    }

    /// `Remove-Item Env:NAME`: the variable is removed from the session.
    /// `None` for any other statement.
    pub(super) fn environment_removal(
        &mut self,
        pipeline: &Pipeline,
        statement: &Statement,
    ) -> Option<TranslatedStatement> {
        let [Element::Command(command)] = pipeline.elements.as_slice() else {
            return None;
        };
        let removal = ["remove-item", "ri", "del", "erase", "rm"]
            .iter()
            .any(|alias| command.name.eq_ignore_ascii_case(alias));
        let target = match command.args.as_slice() {
            [RawArg::Value(value)] => value,
            [
                RawArg::Param {
                    name,
                    value: Some(value),
                    ..
                },
            ] if name.eq_ignore_ascii_case("path") || name.eq_ignore_ascii_case("literalpath") => {
                value
            }
            // `-Path env:NAME`: the value follows the parameter name.
            [
                RawArg::Param {
                    name, value: None, ..
                },
                RawArg::Value(value),
            ] if name.eq_ignore_ascii_case("path") || name.eq_ignore_ascii_case("literalpath") => {
                value
            }
            _ => return None,
        };
        let (ValueKind::Bare(word) | ValueKind::Literal(word)) = &target.kind else {
            return None;
        };
        let name = word
            .get(..4)
            .filter(|drive| drive.eq_ignore_ascii_case("env:"))
            .and_then(|_| word.get(4..))
            .filter(|name| !name.is_empty() && !name.contains(['*', '?', '[', '=', '\0']))?;
        if !removal {
            return None;
        }
        let entries = vec![(name.to_owned(), Expr::Null { span: None })];
        Some(self.session_environment(statement, entries))
    }

    /// The call `session env: {NAME: value, ...}` with its correction.
    pub(super) fn session_environment(
        &mut self,
        statement: &Statement,
        entries: Vec<(String, Expr)>,
    ) -> TranslatedStatement {
        let span = self.span(statement.start, statement.end);
        let entries = entries
            .into_iter()
            .map(|(k, v)| MapEntry { k, v, span: None })
            .collect();
        let stage = NurtStage {
            name: "session".to_owned(),
            args: vec![Arg {
                name: Some("env".to_owned()),
                value: Expr::Map {
                    entries,
                    span: None,
                },
                span: None,
            }],
            span: Some(span),
        };
        let pipeline = NurtPipeline {
            head: Head::Stage(stage),
            stages: Vec::new(),
            span: Some(span),
        };
        let statement_node = NurtStatement::Pipeline(pipeline);
        let rule = self.table.syntax.environment;
        self.record_correction(
            rule,
            (statement.start, statement.end),
            statement_text(&statement_node),
            CorrectionKind::Habit,
        );
        TranslatedStatement {
            statement: statement_node,
            effect: false,
        }
    }

    /// Returns the effect of the pipeline.
    pub(crate) fn pipeline_effect(&self, pipeline: &NurtPipeline) -> bool {
        let head = match &pipeline.head {
            Head::Stage(stage) => Some(stage),
            _ => None,
        };
        head.into_iter()
            .chain(pipeline.stages.iter())
            .any(|stage| self.stage_effect(stage))
    }

    /// Whether a stage changes the world or runs a program. A request is a
    /// change unless its method is a literal `get`, `head` or `options`; a
    /// method that is not a literal, such as a variable, is not known to read.
    pub(super) fn stage_effect(&self, stage: &NurtStage) -> bool {
        if stage.name == HTTP_REQUEST {
            let reads = stage
                .args
                .iter()
                .find(|arg| arg.name.as_deref() == Some("method"))
                .is_none_or(|arg| match &arg.value {
                    Expr::Ident { v, .. } | Expr::Text { v, .. } => {
                        READ_ONLY_METHODS.contains(&v.to_ascii_lowercase().as_str())
                    }
                    _ => false,
                });
            return !reads;
        }
        self.table.is_effect(&stage.name)
    }

    /// Translates a pipeline; returns it with the record kind of its output.
    pub(super) fn pipeline(
        &mut self,
        pipeline: &Pipeline,
    ) -> Result<(NurtPipeline, Option<String>), Error> {
        let mut chain = Chain::default();
        let count = pipeline.elements.len();
        for (index, element) in pipeline.elements.iter().enumerate() {
            let continued = index + 1 < count;
            match element {
                Element::Expression(value) if index == 0 => {
                    self.expression_head(value, continued, &mut chain)?;
                }
                Element::Expression(value) => {
                    return Err(self.uncorrectable(
                        "expression_in_pipeline",
                        "a value inside a pipeline has no Nurt form; write the stage that produces it",
                        value.start,
                        value.end,
                        HELP_CORRECTIONS,
                    ));
                }
                Element::Command(command) => {
                    self.command(command, continued, &mut chain)?;
                    for redirection in &command.redirections {
                        self.redirection(redirection, &mut chain)?;
                    }
                }
            }
        }
        let (start, end) = (pipeline.start, pipeline.end);
        if chain.merge_next.is_some() {
            return Err(self.uncorrectable(
                "conversion_without_write",
                "ConvertTo-Json only shows text unless a file is written; write the records with write format: json",
                start,
                end,
                "help write",
            ));
        }
        if chain.literal.is_some() {
            return Err(self.uncorrectable(
                "value_without_target",
                "the value is not written anywhere; show it with evaluate or store it with write",
                start,
                end,
                "help write",
            ));
        }
        let hypothetical = chain.hypothetical;
        let record = chain.record.clone();
        let span = self.span(start, end);
        let pipeline = chain.pipeline(span).ok_or_else(|| {
            self.uncorrectable(
                "empty_pipeline",
                "the pipeline produces nothing",
                start,
                end,
                HELP_CORRECTIONS,
            )
        })?;
        if hypothetical {
            let fix = statement_text(&NurtStatement::Pipeline(pipeline));
            return Err(self.no_current_directory(start, end).with_fix(fix));
        }
        Ok((pipeline, record))
    }

    /// A script has no current directory, so a program of a script needs its
    /// working directory: `run` takes `cwd` (or the call parameter `base`).
    pub(super) fn require_working_directory(
        &self,
        pipeline: &NurtPipeline,
        start: usize,
        end: usize,
    ) -> Result<(), Error> {
        if self.context.mode != Mode::Script || self.context.base.is_some() {
            return Ok(());
        }
        let head = match &pipeline.head {
            Head::Stage(stage) => Some(stage),
            _ => None,
        };
        let missing = head.into_iter().chain(&pipeline.stages).any(|stage| {
            stage.name == RUN_COMMAND
                && !stage
                    .args
                    .iter()
                    .any(|arg| arg.name.as_deref() == Some(CWD_PARAMETER))
        });
        if missing {
            return Err(self.uncorrectable(
                "working_directory",
                "the working directory of the program is not given; write `Start-Process -WorkingDirectory <absolute path>` or give the call parameter base",
                start,
                end,
                "help run",
            ));
        }
        Ok(())
    }

    /// Builds the error of a command that needs a current directory.
    pub(super) fn no_current_directory(&self, start: usize, end: usize) -> Error {
        let mut error = self.uncorrectable(
            "no_current_directory",
            "no current directory; paths are absolute or relative to the call parameter base",
            start,
            end,
            HELP_CORRECTIONS,
        );
        if let Some(location) = &self.location {
            error = error.with_detail("base", serde_json::Value::from(location.clone()));
        }
        error
    }

    /// Translates the head of an expression.
    pub(super) fn expression_head(
        &mut self,
        value: &Value,
        continued: bool,
        chain: &mut Chain,
    ) -> Result<(), Error> {
        let span = self.span(value.start, value.end);
        let range = (value.start, value.end);
        match &value.kind {
            ValueKind::Variable(var) if var.is_environment() => {
                let syntax = &self.table.syntax;
                let stage = NurtStage {
                    name: syntax.environment_command.clone(),
                    args: vec![named(
                        &syntax.environment_param,
                        text(var.name.clone(), span),
                    )],
                    span: Some(span),
                };
                let rule = syntax.environment;
                self.command_correction(
                    rule,
                    Class::Certain,
                    range,
                    fragment_text(std::slice::from_ref(&stage)),
                );
                chain.push(stage);
                Ok(())
            }
            ValueKind::Variable(var) => {
                let name = self
                    .known_let(&var.name)
                    .ok_or_else(|| self.unknown_variable(&var.name, value.start, value.end))?;
                chain.record = self.let_record(&name).flatten();
                chain.head = Some(Head::Ref(Ref {
                    name: name.clone(),
                    fields: Vec::new(),
                    span: Some(span),
                }));
                let rule = self.table.syntax.assignment;
                self.record_correction(rule, range, format!("@{name}"), CorrectionKind::Ref);
                Ok(())
            }
            ValueKind::Paren(script) => match script.statements.as_slice() {
                [
                    Statement {
                        kind: StatementKind::Pipeline(inner),
                        ..
                    },
                ] => {
                    let (pipeline, record) = self.pipeline(inner)?;
                    chain.head = Some(pipeline.head);
                    chain.stages = pipeline.stages;
                    chain.record = record;
                    Ok(())
                }
                _ => Err(self.expression_error(value)),
            },
            ValueKind::Literal(_)
            | ValueKind::Expandable(_)
            | ValueKind::Bare(_)
            | ValueKind::Number(_)
            | ValueKind::Binary { .. }
            | ValueKind::Member { .. } => {
                let computed = matches!(
                    value.kind,
                    ValueKind::Binary { .. } | ValueKind::Member { .. }
                );
                if continued && computed {
                    return Err(self.expression_error(value));
                }
                if continued {
                    chain.literal = Some(value.clone());
                    return Ok(());
                }
                let expr = self.output_value(value)?;
                let syntax = &self.table.syntax;
                let stage = NurtStage {
                    name: syntax.output_command.clone(),
                    args: vec![positional(expr)],
                    span: Some(span),
                };
                let rule = syntax.output;
                self.command_correction(
                    rule,
                    Class::Certain,
                    range,
                    fragment_text(std::slice::from_ref(&stage)),
                );
                chain.push(stage);
                Ok(())
            }
            _ => Err(self.expression_error(value)),
        }
    }

    /// Builds the error of an expression that cannot be translated.
    pub(crate) fn expression_error(&self, value: &Value) -> Error {
        self.uncorrectable(
            "expression",
            "a PowerShell expression has no Nurt form; write the commands that compute the value",
            value.start,
            value.end,
            HELP_CORRECTIONS,
        )
    }

    /// Builds the error of an unknown variable.
    pub(crate) fn unknown_variable(&self, name: &str, start: usize, end: usize) -> Error {
        self.uncorrectable(
            "unknown_variable",
            format!("`${name}` is not a result named with let in this program"),
            start,
            end,
            "help let",
        )
    }

    /// Value of `Write-Output` or of a string statement.
    pub(super) fn output_value(&self, value: &Value) -> Result<Expr, Error> {
        let span = self.span(value.start, value.end);
        match &value.kind {
            ValueKind::Number(number) => Ok(match number.int {
                Some(int) if number.exponent == 0 && int >= 0 => Expr::Int {
                    v: int,
                    span: Some(span),
                },
                _ => text(self.source(value.start, value.end), span),
            }),
            ValueKind::Variable(var) if !var.is_environment() => match self.known_let(&var.name) {
                Some(name) => Ok(Expr::Ref(Ref {
                    name,
                    fields: Vec::new(),
                    span: Some(span),
                })),
                None => Err(self.unknown_variable(&var.name, value.start, value.end)),
            },
            ValueKind::List(items) => Ok(Expr::List {
                items: items
                    .iter()
                    .map(|item| self.output_value(item))
                    .collect::<Result<_, _>>()?,
                span: Some(span),
            }),
            ValueKind::Binary { .. } | ValueKind::Member { .. } => self.value_expr(value),
            ValueKind::Expandable(parts)
                if parts.iter().any(|part| !matches!(part, StrPart::Text(_))) =>
            {
                self.value_expr(value)
            }
            _ => Ok(text(self.plain(value)?, span)),
        }
    }

    /// Redirections of a program: `2>&1` and `*>&1` join the errors to the
    /// output, `> F` and `>> F` write the output to a file, `2> F` writes the
    /// errors and `*> F` writes both. Returns `false` when the last stage is
    /// not a program or the redirection is another one.
    pub(super) fn program_redirection(
        &mut self,
        redirection: &Redirection,
        chain: &mut Chain,
    ) -> Result<bool, Error> {
        let redirect = redirection.redirect;
        let span = self.span(redirection.start, redirection.end);
        let ident = |name: &str| Expr::Ident {
            v: name.to_owned(),
            span: Some(span),
        };
        if chain
            .last_mut()
            .is_none_or(|stage| stage.name != RUN_COMMAND)
        {
            return Ok(false);
        }
        if redirect.merge {
            if !matches!(redirect.stream, Some('2' | '*')) {
                return Ok(false);
            }
            if let Some(stage) = chain.last_mut() {
                stage.args.push(named(
                    "merge_stderr",
                    Expr::Bool {
                        v: true,
                        span: Some(span),
                    },
                ));
            }
            return Ok(true);
        }
        let Some(target) = redirection.target.clone() else {
            return Ok(false);
        };
        if !matches!(redirect.stream, None | Some('1' | '2' | '*')) {
            return Ok(false);
        }
        let path = self.path_expr(&target)?;
        let mut args = Vec::new();
        match redirect.stream {
            Some('2') => args.push(named("stderr", path)),
            Some('*') => {
                args.push(named("stdout", path));
                args.push(named("stderr", ident("stdout")));
            }
            _ => args.push(named("stdout", path)),
        }
        if redirect.append {
            args.push(named("mode", ident("append")));
        }
        let table = self.table;
        let rule = table.cmdlet(REDIRECTION_CMDLET).map(|cmdlet| cmdlet.rule);
        if let Some(stage) = chain.last_mut() {
            stage.args.extend(args);
            let to = fragment_text(std::slice::from_ref(stage));
            if let Some(rule) = rule {
                self.command_correction(
                    rule,
                    Class::Certain,
                    (redirection.start, redirection.end),
                    to,
                );
            }
        }
        Ok(true)
    }

    /// Translates a redirection.
    pub(super) fn redirection(
        &mut self,
        redirection: &Redirection,
        chain: &mut Chain,
    ) -> Result<(), Error> {
        if self.program_redirection(redirection, chain)? {
            return Ok(());
        }
        let redirect = redirection.redirect;
        let target = redirection
            .target
            .clone()
            .filter(|_| redirect.stream.is_none() && !redirect.merge)
            .ok_or_else(|| {
                self.uncorrectable(
                    "stream_redirection",
                    "only the output is redirected; errors are part of the result",
                    redirection.start,
                    redirection.end,
                    HELP_CORRECTIONS,
                )
            })?;
        let table = self.table;
        let cmdlet = table.cmdlet(REDIRECTION_CMDLET).ok_or_else(|| {
            self.error(
                ErrorCode::InternalCorrection,
                "the translation table has no Out-File entry",
                redirection.start,
                redirection.end,
            )
        })?;
        let mut args = vec![RawArg::Value(target)];
        if redirect.append {
            args.push(RawArg::Param {
                name: APPEND_PARAM.to_owned(),
                value: None,
                start: redirection.start,
                end: redirection.start,
            });
        }
        let command = Command {
            name: REDIRECTION_CMDLET.to_owned(),
            name_start: redirection.start,
            name_end: redirection.end,
            call: None,
            args,
            redirections: Vec::new(),
            start: redirection.start,
            end: redirection.end,
        };
        self.cmdlet_command(&command, cmdlet, false, chain)
    }

    /// Translates a command.
    pub(super) fn command(
        &mut self,
        command: &Command,
        continued: bool,
        chain: &mut Chain,
    ) -> Result<(), Error> {
        if command.call.is_some() {
            return self.call(command, chain);
        }
        let table = self.table;
        let Some(cmdlet) = table.cmdlet(&command.name) else {
            let message = if table.is_cmdlet_form(&command.name) {
                format!("{} has no Nurt translation", command.name)
            } else {
                format!("`{}` is not a cmdlet; run a program with run", command.name)
            };
            return Err(self.uncorrectable(
                "unknown_cmdlet",
                message,
                command.name_start,
                command.name_end,
                HELP_CORRECTIONS,
            ));
        };
        match cmdlet.handler {
            Some(Handler::Where) => self.where_object(command, cmdlet, chain),
            Some(Handler::ForEach) => self.foreach_object(command, cmdlet, chain),
            Some(Handler::Attrib) => self.attrib(command, cmdlet, chain),
            Some(Handler::Icacls) => self.icacls(command, cmdlet, chain),
            Some(Handler::Tee) => self.tee_object(command, cmdlet, continued, chain),
            Some(Handler::NewObject) => self.new_object(command, cmdlet, chain),
            Some(Handler::Schtasks) => self.schtasks(command, cmdlet, chain),
            None => self.cmdlet_command(command, cmdlet, continued, chain),
        }
    }

    /// `& program args` becomes `run ["program", "args"…]`.
    pub(super) fn call(&mut self, command: &Command, chain: &mut Chain) -> Result<(), Error> {
        let span = self.span(command.start, command.end);
        if !chain.is_empty() {
            return Err(self.uncorrectable(
                "program_in_pipeline",
                "a program does not read records from a pipeline; run it as its own program",
                command.start,
                command.end,
                "help run",
            ));
        }
        let program = command.call.as_deref().ok_or_else(|| {
            self.uncorrectable(
                "program_value",
                "the program is missing",
                command.start,
                command.end,
                "help run",
            )
        })?;
        let mut items = vec![self.program_expr(program)?];
        for arg in &command.args {
            match arg {
                RawArg::Param { start, end, .. } => {
                    items.push(text(self.source(*start, *end), self.span(*start, *end)));
                }
                RawArg::Value(value) => items.push(self.argument_text(value)?),
            }
        }
        let stage = NurtStage {
            name: RUN_COMMAND.to_owned(),
            args: vec![positional(Expr::List {
                items,
                span: Some(span),
            })],
            span: Some(span),
        };
        let rule = self.table.syntax.call;
        self.command_correction(
            rule,
            Class::Certain,
            (command.start, command.end),
            fragment_text(std::slice::from_ref(&stage)),
        );
        chain.push(stage);
        Ok(())
    }

    /// Text of one argument passed to a program.
    pub(super) fn argument_text(&self, value: &Value) -> Result<Expr, Error> {
        let span = self.span(value.start, value.end);
        match &value.kind {
            ValueKind::Number(_) => Ok(text(self.source(value.start, value.end), span)),
            _ => value
                .plain_text()
                .map(|plain| text(plain, span))
                .ok_or_else(|| {
                    self.uncorrectable(
                        "argument_value",
                        "only literal arguments are passed to a program; write the value itself",
                        value.start,
                        value.end,
                        "help run",
                    )
                }),
        }
    }

    /// The program of `& program` or `Start-Process`: a Windows path is
    /// written in Nurt notation, a name as written.
    pub(super) fn program_expr(&mut self, value: &Value) -> Result<Expr, Error> {
        let span = self.span(value.start, value.end);
        let plain = value.plain_text().ok_or_else(|| {
            self.uncorrectable(
                "program_value",
                "the program must be a literal name or path",
                value.start,
                value.end,
                "help run",
            )
        })?;
        if plain.contains(['\\', '/'])
            && !plain.starts_with('.')
            && let Ok(path) = convert::path(&plain, &self.table.registry, self.context.base)
        {
            if path.changed {
                let rule = self.table.path_rule;
                let to = expr_text(&text(path.text.clone(), span));
                self.record_correction(rule, (value.start, value.end), to, CorrectionKind::Path);
            }
            return Ok(text(path.text, span));
        }
        Ok(text(plain, span))
    }

    /// Binds the arguments of a command to the parameters of its entry.
    pub(super) fn bind(
        &self,
        command: &Command,
        cmdlet: &'a Cmdlet,
        chain: &mut Chain,
    ) -> Result<Bound<'a>, Error> {
        let mut items: Vec<BoundParam<'a>> = Vec::new();
        for (name, value) in cmdlet.preset(&command.name) {
            if let Some(param) = cmdlet.params.iter().find(|param| param.is_named(name)) {
                items.push(BoundParam {
                    param,
                    value: Some(Value {
                        kind: ValueKind::Bare(value.clone()),
                        start: command.name_start,
                        end: command.name_end,
                    }),
                    start: command.name_start,
                    end: command.name_end,
                });
            }
        }
        let mut args = command.args.iter().peekable();
        while let Some(arg) = args.next() {
            match arg {
                RawArg::Param {
                    name,
                    value,
                    start,
                    end,
                } => {
                    let param = self.resolve_param(cmdlet, name, *start, *end)?;
                    if items.iter().any(|item| std::ptr::eq(item.param, param)) {
                        return Err(self.uncorrectable(
                            "repeated_parameter",
                            format!("-{} is given twice", param.name),
                            *start,
                            *end,
                            HELP_CORRECTIONS,
                        ));
                    }
                    if param.switch {
                        let off = value.as_ref().is_some_and(is_false);
                        if !off {
                            items.push(BoundParam {
                                param,
                                value: None,
                                start: *start,
                                end: *end,
                            });
                        } else if self.is_common(param) {
                            items.push(BoundParam {
                                param,
                                value: value.clone(),
                                start: *start,
                                end: *end,
                            });
                        }
                        continue;
                    }
                    let value = match value {
                        Some(value) => value.clone(),
                        None => match args.next_if(|next| matches!(next, RawArg::Value(_))) {
                            Some(RawArg::Value(value)) => value.clone(),
                            _ => {
                                return Err(self.uncorrectable(
                                    "missing_value",
                                    format!("-{} needs a value", param.name),
                                    *start,
                                    *end,
                                    HELP_CORRECTIONS,
                                ));
                            }
                        },
                    };
                    let end = value.end;
                    items.push(BoundParam {
                        param,
                        value: Some(value),
                        start: *start,
                        end,
                    });
                }
                RawArg::Value(value) => {
                    let mut candidates: Vec<&'a Param> = cmdlet
                        .params
                        .iter()
                        .filter(|param| param.position.is_some())
                        .collect();
                    candidates.sort_by_key(|param| param.position);
                    let next = candidates
                        .into_iter()
                        .find(|param| !items.iter().any(|item| std::ptr::eq(item.param, *param)));
                    let param = next.ok_or_else(|| {
                        self.uncorrectable(
                            "extra_argument",
                            format!(
                                "{} takes no further argument here; name the parameter",
                                cmdlet.name()
                            ),
                            value.start,
                            value.end,
                            HELP_CORRECTIONS,
                        )
                    })?;
                    items.push(BoundParam {
                        param,
                        value: Some(value.clone()),
                        start: value.start,
                        end: value.end,
                    });
                }
            }
        }
        if let Some(literal) = chain.literal.take() {
            let param = cmdlet
                .params
                .iter()
                .find(|param| param.from_pipeline)
                .filter(|param| !items.iter().any(|item| std::ptr::eq(item.param, *param)))
                .ok_or_else(|| {
                    self.uncorrectable(
                        "value_input",
                        format!("{} does not take a value from the pipeline", cmdlet.name()),
                        literal.start,
                        literal.end,
                        HELP_CORRECTIONS,
                    )
                })?;
            items.push(BoundParam {
                param,
                start: literal.start,
                end: literal.end,
                value: Some(literal),
            });
        }
        Ok(Bound { items })
    }

    /// Resolves the written parameter of the cmdlet.
    pub(super) fn resolve_param(
        &self,
        cmdlet: &'a Cmdlet,
        written: &str,
        start: usize,
        end: usize,
    ) -> Result<&'a Param, Error> {
        let all: Vec<&'a Param> = cmdlet
            .params
            .iter()
            .chain(self.table.common.iter())
            .collect();
        if let Some(param) = all.iter().copied().find(|param| param.is_named(written)) {
            return Ok(param);
        }
        let matches: Vec<&'a Param> = all
            .into_iter()
            .filter(|param| param.has_prefix(written))
            .collect();
        match matches.as_slice() {
            [param] => Ok(*param),
            [] => {
                let known: Vec<String> = cmdlet
                    .params
                    .iter()
                    .map(|param| format!("-{}", param.name))
                    .collect();
                let list = if known.is_empty() {
                    "none".to_owned()
                } else {
                    known.join(", ")
                };
                Err(self.uncorrectable(
                    "unknown_parameter",
                    format!(
                        "-{written} of {} has no Nurt translation; translated parameters: {list}",
                        cmdlet.name()
                    ),
                    start,
                    end,
                    HELP_CORRECTIONS,
                ))
            }
            several => {
                let names: Vec<String> = several
                    .iter()
                    .map(|param| format!("-{}", param.name))
                    .collect();
                Err(self.uncorrectable(
                    "ambiguous_parameter",
                    format!(
                        "-{written} matches {}; write the full name",
                        names.join(", ")
                    ),
                    start,
                    end,
                    HELP_CORRECTIONS,
                ))
            }
        }
    }

    /// Translates a cmdlet by its parameters and variants.
    pub(super) fn cmdlet_command(
        &mut self,
        command: &Command,
        cmdlet: &'a Cmdlet,
        continued: bool,
        chain: &mut Chain,
    ) -> Result<(), Error> {
        let range = (command.start, command.end);
        if cmdlet.raw_args {
            let variant = cmdlet
                .variants
                .first()
                .ok_or_else(|| self.internal(range))?;
            return Err(self.variant_error(variant, &Bound { items: Vec::new() }, range));
        }
        let bound = self.bind(command, cmdlet, chain)?;
        let piped_input = self.path_input(&bound, chain)?;
        let main_path = bound
            .with_role(Role::Path)
            .filter(|_| !piped_input)
            .cloned();
        let main_text = main_path
            .as_ref()
            .and_then(|item| item.value.as_ref()?.plain_text());
        let wildcard = main_path.as_ref().is_some_and(|item| item.param.wildcards)
            && main_text.as_deref().is_some_and(convert::has_wildcard);
        let registry = main_text
            .as_deref()
            .and_then(|text| convert::path(text, &self.table.registry, self.context.base).ok())
            .is_some_and(|path| path.registry);
        let selecting_head = wildcard
            && cmdlet
                .variants
                .iter()
                .all(|variant| variant.wildcard_arg.is_none());
        let piped = !chain.is_empty() || piped_input || selecting_head;
        if let Some(location) = bound.with_role(Role::Location) {
            self.remember_location(location);
        }
        let place = Place {
            piped,
            continued,
            wildcard,
            registry,
        };
        let variant = select_variant(cmdlet, &bound, place).ok_or_else(|| {
            self.uncorrectable(
                "no_translation",
                format!(
                    "{} has no Nurt translation with these parameters",
                    cmdlet.name()
                ),
                command.start,
                command.end,
                HELP_CORRECTIONS,
            )
        })?;
        if variant.error.is_some() {
            return Err(self.variant_error(variant, &bound, range));
        }
        let missing_path = cmdlet
            .params
            .iter()
            .any(|param| param.role == Some(Role::Path))
            && main_path.is_none()
            && !piped
            && variant.merge.is_none();
        let start_len = chain.len();
        let class = self.build(command, cmdlet, variant, &bound, place, missing_path, chain)?;
        let produced: Vec<NurtStage> = chain.all_stages().into_iter().skip(start_len).collect();
        if let Some(output) = variant.output.as_ref().or(cmdlet.output.as_ref()) {
            chain.record = Some(output.clone());
        }
        let to = if produced.is_empty() {
            chain
                .last_mut()
                .map(|stage| fragment_text(std::slice::from_ref(stage)))
                .unwrap_or_default()
        } else {
            fragment_text(&produced)
        };
        self.command_correction(variant.rule, class, range, to);
        Ok(())
    }

    /// Builds the internal error of the range.
    pub(super) fn internal(&self, range: (usize, usize)) -> Error {
        self.error(
            ErrorCode::InternalCorrection,
            "the translation table entry has no variant",
            range.0,
            range.1,
        )
    }

    /// Whether the path argument is the pipeline input: `$_` or a name bound
    /// with let. A let name becomes the head of the pipeline.
    pub(super) fn path_input(
        &mut self,
        bound: &Bound<'_>,
        chain: &mut Chain,
    ) -> Result<bool, Error> {
        let Some(item) = bound.with_role(Role::Path) else {
            return Ok(false);
        };
        let Some(Value {
            kind: ValueKind::Variable(var),
            start,
            end,
        }) = &item.value
        else {
            return Ok(false);
        };
        if var.is_pipeline_item() {
            return Ok(true);
        }
        let name = self
            .known_let(&var.name)
            .ok_or_else(|| self.unknown_variable(&var.name, *start, *end))?;
        if self.let_record(&name) == Some(None) {
            // The name holds a value, such as the text of a path, and not
            // records: it is an argument of the command and not its input.
            let rule = self.table.syntax.assignment;
            self.record_correction(
                rule,
                (*start, *end),
                format!("@{name}.value"),
                CorrectionKind::Ref,
            );
            return Ok(false);
        }
        if !chain.is_empty() {
            return Err(self.uncorrectable(
                "two_inputs",
                "the command has a pipeline input and a let input; use one",
                *start,
                *end,
                HELP_CORRECTIONS,
            ));
        }
        chain.record = self.let_record(&name).flatten();
        chain.head = Some(Head::Ref(Ref {
            name: name.clone(),
            fields: Vec::new(),
            span: Some(self.span(*start, *end)),
        }));
        let rule = self.table.syntax.assignment;
        self.record_correction(
            rule,
            (*start, *end),
            format!("@{name}"),
            CorrectionKind::Ref,
        );
        Ok(true)
    }

    /// Remembers the location of the bound parameter.
    pub(super) fn remember_location(&mut self, item: &BoundParam<'_>) {
        let path = item
            .value
            .as_ref()
            .and_then(Value::plain_text)
            .and_then(|text| convert::path(&text, &self.table.registry, None).ok());
        if let Some(path) = path {
            self.location = Some(path.text);
        }
    }

    /// Builds the error of a variant of the parameter.
    pub(super) fn variant_error(
        &self,
        variant: &Variant,
        bound: &Bound<'_>,
        range: (usize, usize),
    ) -> Error {
        let code = match variant.error.as_deref() {
            Some("E_ONE_EFFECT") => ErrorCode::OneEffect,
            Some("E_AMBIGUOUS") => ErrorCode::Ambiguous,
            _ => ErrorCode::Uncorrectable,
        };
        let mut error = self.error(
            code,
            variant.message.clone().unwrap_or_default(),
            range.0,
            range.1,
        );
        if let Some(problem) = &variant.problem {
            error = error.with_problem(problem);
        }
        error = error.with_help(variant.help.as_deref().unwrap_or(HELP_CORRECTIONS));
        for fix in variant
            .fix
            .iter()
            .filter_map(|template| self.fill_template(template, bound))
        {
            error = error.with_fix(fix);
        }
        if let (Some("no_current_directory"), Some(location)) =
            (variant.problem.as_deref(), &self.location)
        {
            error = error.with_detail("base", serde_json::Value::from(location.clone()));
        }
        error
    }

    /// Fills `{Param}` placeholders with the Nurt path of bound values and
    /// `{Param:text}` placeholders with the value as written; `None` when a
    /// placeholder has no usable value.
    pub(super) fn fill_template(&self, template: &str, bound: &Bound<'_>) -> Option<String> {
        let mut out = String::new();
        let mut rest = template;
        while let Some(open) = rest.find('{') {
            out.push_str(rest.get(..open)?);
            let after = rest.get(open + 1..)?;
            let close = after.find('}')?;
            let (name, verbatim) = match after.get(..close)?.strip_suffix(":text") {
                Some(name) => (name, true),
                None => (after.get(..close)?, false),
            };
            // Braces that hold no parameter name belong to the program: the
            // block of `while ... { sleep 1s }`.
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric()) {
                out.push('{');
                rest = after;
                continue;
            }
            let value = bound.text_of(name)?;
            let text = if verbatim {
                value
            } else {
                convert::path(&value, &self.table.registry, self.context.base)
                    .ok()?
                    .text
            };
            out.push_str(&expr_text(&Expr::Text {
                v: text,
                span: None,
            }));
            rest = after.get(close + 1..)?;
        }
        out.push_str(rest);
        Some(out)
    }

    /// Builds the stages of a variant and pushes them to the chain; returns
    /// the class of the translation.
    #[expect(
        clippy::too_many_arguments,
        reason = "a variant is built from the command, its entry, the bound arguments and the place in the pipeline"
    )]
    /// Builds the stage of the command from the bound parameters.
    pub(super) fn build(
        &mut self,
        command: &Command,
        cmdlet: &'a Cmdlet,
        variant: &'a Variant,
        bound: &Bound<'a>,
        place: Place,
        missing_path: bool,
        chain: &mut Chain,
    ) -> Result<Class, Error> {
        let span = self.span(command.start, command.end);
        let range = (command.start, command.end);
        let mut built = Built {
            stages: variant
                .stages
                .iter()
                .map(|name| StageArgs::new(name))
                .collect(),
            emitted: Vec::new(),
            extra: Vec::new(),
            run_list: Vec::new(),
            alternative: None,
            wildcard_head: None,
            class: variant.class.unwrap_or(Class::Certain),
        };
        if missing_path {
            let location = self
                .location
                .clone()
                .ok_or_else(|| self.no_current_directory(command.start, command.end))?;
            chain.hypothetical = true;
            if let Some(stage) = built.stages.first_mut() {
                stage.positional.push(positional(text(location, span)));
            }
        }
        if let Some(param) = cmdlet
            .params
            .iter()
            .find(|param| param.required.is_some() && !bound.has(&param.name))
        {
            return Err(self.uncorrectable(
                "missing_parameter",
                param.required.clone().unwrap_or_default(),
                command.start,
                command.end,
                HELP_CORRECTIONS,
            ));
        }
        let table = self.table;
        for param in cmdlet.params.iter().chain(table.common.iter()) {
            if let Some(item) = bound.of(param) {
                self.bound_param(item, cmdlet, variant, bound, place, chain, &mut built)?;
            }
        }
        self.registry_name(bound, &mut built.stages)?;
        self.child_name(bound, &mut built.stages)?;
        self.finish_run(&mut built, chain.len(), span);
        for set in &variant.set {
            let value = set_value(&set.value, span);
            let target = match (&set.stage, &variant.merge) {
                (Some(name), _) => built.stages.iter_mut().find(|stage| &stage.name == name),
                (None, Some(_)) => continue,
                (None, None) => built.stages.first_mut(),
            };
            target
                .ok_or_else(|| self.internal(range))?
                .place(set.arg.as_deref(), vec![value]);
        }
        for absent in variant
            .absent
            .iter()
            .filter(|absent| !absent.params.iter().any(|name| bound.has(name)))
        {
            self.absent(absent, chain, &mut built.stages, span, range)?;
        }
        if let (Class::Probable, Some(assumption)) =
            (variant.class.unwrap_or(Class::Certain), &variant.assumption)
        {
            self.assume(variant.rule, assumption);
        }
        if let Some(merge) = &variant.merge {
            self.merge(variant, merge, span, chain, range)?;
            return Ok(built.class);
        }
        if let Some(head) = built.wildcard_head.take() {
            if !chain.is_empty() {
                return Err(self.uncorrectable(
                    "wildcard_in_pipeline",
                    "a path with a wildcard selects its own input; start a new program with it",
                    command.start,
                    command.end,
                    HELP_CORRECTIONS,
                ));
            }
            chain.push(head);
        }
        for stage in built.stages {
            push_stage(chain, stage.into_stage(span));
        }
        for stage in built.extra {
            chain.push(stage);
        }
        built.emitted.sort_by_key(|(order, _)| *order);
        for (_, stage) in built.emitted {
            chain.push(stage.into_stage(span));
        }
        Ok(built.class)
    }
}
mod parameters;

mod windows_programs;
pub(crate) use self::windows_programs::*;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
