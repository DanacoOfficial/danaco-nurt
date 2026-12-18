// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-docgen::check
// Responsibility:   Static check of example programs against the command catalog.
// Dependencies:     ScalarType, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Static check of example programs against the command catalog.
//!
//! The check stands in for `nurt check` until the executor is available to the
//! documentation build. It splits a program into pipelines and stages, binds
//! the arguments of every stage to the parameters of the catalog and verifies
//! command names, parameter names, enumeration values, literal kinds, required
//! parameters and the compatibility of the record kinds between stages. The
//! check does not evaluate expressions and does not know record fields.

use std::collections::HashSet;

use nurt_contracts::bound::STAGE_CALL_PARAMETERS;
use nurt_contracts::spec::{ParamSpec, ParamType, ScalarType, StageSpec};

use crate::catalog::Catalog;
use crate::lexer::{Kind, Token, tokenize};

/// Problem found in a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckIssue {
    /// Stable code of the problem, in the style of the language error codes.
    pub code: &'static str,
    /// Description of the problem.
    pub message: String,
}

impl CheckIssue {
    /// Creates the issue with the code and the message.
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for CheckIssue {
    /// Writes the code and the message of the issue.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

/// Checker of programs: the interface used by the documentation checks.
pub trait ProgramChecker {
    /// Checks a program and returns the problems found; an empty list means
    /// the program is valid.
    fn check(&self, program: &str) -> Vec<CheckIssue>;
}

/// Checker that binds programs against a catalog without running them.
#[derive(Debug, Clone, Copy)]
pub struct CatalogChecker<'a> {
    catalog: &'a Catalog,
}

impl<'a> CatalogChecker<'a> {
    /// Creates a checker for a catalog.
    #[must_use]
    pub fn new(catalog: &'a Catalog) -> Self {
        Self { catalog }
    }
}

/// Class of an argument value, as far as it is known without evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Class {
    Text,
    Bytes,
    Regex,
    Int,
    Number,
    Bool,
    Size,
    Duration,
    Range,
    Word(String),
    Null,
    List,
    Map,
    Group,
    Other,
}

struct Arg {
    name: Option<String>,
    tokens: Vec<Token>,
}

struct Stage {
    head: Option<Token>,
    args: Vec<Arg>,
}

/// Reports whether the token opens a bracket.
fn is_open(kind: &Kind) -> bool {
    matches!(kind, Kind::Punct('(' | '[' | '{'))
}

/// Reports whether the token closes a bracket.
fn is_close(kind: &Kind) -> bool {
    matches!(kind, Kind::Punct(')' | ']' | '}'))
}

/// Returns the closing bracket of the opening one.
fn matching(open: char) -> char {
    match open {
        '(' => ')',
        '[' => ']',
        _ => '}',
    }
}

/// Removes line breaks that continue a pipeline or sit inside brackets and
/// verifies that brackets are balanced.
fn normalize(tokens: Vec<Token>, issues: &mut Vec<CheckIssue>) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    let mut stack: Vec<char> = Vec::new();
    let mut iter = tokens.into_iter().peekable();
    while let Some(token) = iter.next() {
        match &token.kind {
            Kind::Punct(c @ ('(' | '[' | '{')) => stack.push(matching(*c)),
            Kind::Punct(c @ (')' | ']' | '}')) => {
                if stack.pop() != Some(*c) {
                    issues.push(CheckIssue::new("E_SYNTAX", format!("unbalanced {c}")));
                }
            }
            Kind::Newline => {
                let next_is_pipe = iter.peek().is_some_and(|t| t.kind == Kind::Pipe);
                let prev_is_pipe = out.last().is_some_and(|t| t.kind == Kind::Pipe);
                let blank = out.last().is_none_or(|t| t.kind == Kind::Newline);
                if !stack.is_empty() || next_is_pipe || prev_is_pipe || blank {
                    continue;
                }
            }
            _ => {}
        }
        out.push(token);
    }
    if !stack.is_empty() {
        issues.push(CheckIssue::new("E_SYNTAX", "unclosed bracket"));
    }
    out
}

/// Splits the tokens at the separator outside any brackets.
fn split_top_level(tokens: &[Token], separator: &Kind) -> Vec<Vec<Token>> {
    let mut parts: Vec<Vec<Token>> = vec![Vec::new()];
    let mut depth = 0usize;
    for token in tokens {
        if is_open(&token.kind) {
            depth += 1;
        } else if is_close(&token.kind) {
            depth = depth.saturating_sub(1);
        }
        if depth == 0 && token.kind == *separator {
            parts.push(Vec::new());
        } else if let Some(last) = parts.last_mut() {
            last.push(token.clone());
        }
    }
    parts
}

/// Returns the index after the bracket group that starts at `start`.
fn group_end(tokens: &[Token], start: usize) -> usize {
    let mut depth = 0usize;
    for (offset, token) in tokens.get(start..).unwrap_or_default().iter().enumerate() {
        if is_open(&token.kind) {
            depth += 1;
        } else if is_close(&token.kind) {
            depth -= 1;
            if depth == 0 {
                return start + offset + 1;
            }
        }
    }
    tokens.len()
}

/// Reports whether the word is a binary operator word.
fn is_binary_word(word: &str) -> bool {
    matches!(word, "and" | "or" | "in")
}

/// Name assigned by a compound assignment such as `total += 1`, where the
/// operator and the equals sign are written together.
fn compound_target(tokens: &[Token]) -> Option<&str> {
    let [name, operator, equals, ..] = tokens else {
        return None;
    };
    let (Kind::Word(name), Kind::Operator(operator)) = (&name.kind, &operator.kind) else {
        return None;
    };
    let assigns = matches!(operator.as_str(), "+" | "-" | "*" | "/" | "%")
        && equals.kind == Kind::Operator("=".to_string())
        && !equals.space_before;
    assigns.then_some(name.as_str())
}

/// Whether the tokens after `let name =` are an expression and not a
/// pipeline: a literal, `-`, `not`, a bracket, or a reference that an
/// operator follows.
fn starts_value_expression(tokens: &[Token]) -> bool {
    let Some(first) = tokens.first() else {
        return false;
    };
    match &first.kind {
        Kind::Int(_)
        | Kind::Number(_)
        | Kind::Text(_)
        | Kind::Bytes(_)
        | Kind::Regex(_)
        | Kind::Size(_)
        | Kind::Duration(_)
        | Kind::Range(_)
        | Kind::Punct('(' | '[' | '{') => true,
        Kind::Operator(operator) => operator == "-",
        Kind::Word(word) => matches!(word.as_str(), "true" | "false" | "null" | "not"),
        Kind::Reference(_) => tokens.get(1).is_some_and(|next| match &next.kind {
            Kind::Operator(_) => true,
            Kind::Word(word) => is_binary_word(word),
            _ => false,
        }),
        _ => false,
    }
}

/// Returns the index after the atom (with its prefix operators) at `start`.
fn atom_end(tokens: &[Token], start: usize) -> usize {
    let mut i = start;
    while let Some(token) = tokens.get(i) {
        match &token.kind {
            Kind::Operator(op) if op == "-" => i += 1,
            Kind::Word(word) if word == "not" => i += 1,
            _ => break,
        }
    }
    let Some(token) = tokens.get(i) else {
        return tokens.len();
    };
    if is_open(&token.kind) {
        return group_end(tokens, i);
    }
    if matches!(token.kind, Kind::Word(_))
        && tokens
            .get(i + 1)
            .is_some_and(|next| next.kind == Kind::Punct('(') && !next.space_before)
    {
        return group_end(tokens, i + 1);
    }
    i + 1
}

/// Returns the index after the expression that starts at `start`.
fn expression_end(tokens: &[Token], start: usize) -> usize {
    let mut i = atom_end(tokens, start);
    while let Some(token) = tokens.get(i) {
        let names_argument = tokens
            .get(i + 1)
            .is_some_and(|next| next.kind == Kind::Punct(':') && !next.space_before);
        let binary = match &token.kind {
            Kind::Operator(_) => true,
            Kind::Word(word) => is_binary_word(word) && !names_argument,
            _ => false,
        };
        if !binary {
            break;
        }
        i = atom_end(tokens, i + 1);
    }
    i.min(tokens.len())
}

/// Splits the tokens of a stage into arguments.
fn split_args(tokens: &[Token]) -> Vec<Arg> {
    let mut args = Vec::new();
    let mut i = 0;
    while let Some(current) = tokens.get(i) {
        let named = matches!(current.kind, Kind::Word(_))
            && tokens
                .get(i + 1)
                .is_some_and(|t| t.kind == Kind::Punct(':') && !t.space_before);
        let (name, start) = match (&current.kind, named) {
            (Kind::Word(word), true) => (Some(word.clone()), i + 2),
            _ => (None, i),
        };
        let end = expression_end(tokens, start)
            .max(start + 1)
            .min(tokens.len());
        args.push(Arg {
            name,
            tokens: tokens.get(start..end).unwrap_or_default().to_vec(),
        });
        i = end;
    }
    args
}

/// Parses the tokens into a stage.
fn parse_stage(tokens: &[Token]) -> Stage {
    let (head, rest) = match tokens.split_first() {
        Some((head, rest)) => (Some(head.clone()), rest),
        None => (None, &[][..]),
    };
    Stage {
        head,
        args: split_args(rest),
    }
}

/// Classifies the tokens of an argument.
fn classify(tokens: &[Token]) -> Class {
    let [token] = tokens else {
        return match tokens.first().map(|t| &t.kind) {
            Some(Kind::Punct('[')) if group_end(tokens, 0) == tokens.len() => Class::List,
            Some(Kind::Punct('{')) if group_end(tokens, 0) == tokens.len() => Class::Map,
            Some(Kind::Punct('(')) if group_end(tokens, 0) == tokens.len() => Class::Group,
            _ => Class::Other,
        };
    };
    match &token.kind {
        Kind::Text(_) => Class::Text,
        Kind::Bytes(_) => Class::Bytes,
        Kind::Regex(_) => Class::Regex,
        Kind::Int(_) => Class::Int,
        Kind::Number(_) => Class::Number,
        Kind::Size(_) => Class::Size,
        Kind::Duration(_) => Class::Duration,
        Kind::Range(_) => Class::Range,
        Kind::Word(word) => match word.as_str() {
            "true" | "false" => Class::Bool,
            "null" => Class::Null,
            _ => Class::Word(word.clone()),
        },
        _ => Class::Other,
    }
}

/// Returns the tag of the class.
fn tag(class: &Class) -> &'static str {
    match class {
        Class::Text => "text",
        Class::Bytes => "bytes",
        Class::Regex => "regex",
        Class::Int => "int",
        Class::Number => "number",
        Class::Bool => "bool",
        Class::Size => "size",
        Class::Duration => "duration",
        Class::Range => "range",
        Class::Word(word) if word == "all" => "all",
        Class::Word(_) => "word",
        Class::Null => "null",
        Class::List => "list",
        Class::Map => "map",
        Class::Group => "group",
        Class::Other => "other",
    }
}

/// Reports whether the scalar type accepts the class.
fn scalar_accepts(scalar: ScalarType, class: &Class) -> bool {
    use ScalarType as S;
    let accepted: &[&str] = match scalar {
        S::Text | S::Path | S::Glob | S::Key | S::Percent | S::Instant => &["text"],
        S::Bytes => &["bytes"],
        S::Regex => &["regex"],
        S::Int => &["int"],
        S::Number => &["int", "number"],
        S::Bool => &["bool"],
        S::Size => &["size", "text"],
        S::Duration => &["duration", "text"],
        S::Range => &["range", "int", "all"],
        S::Pipeline => &["group"],
        S::Field => &["word", "all"],
        _ => return true,
    };
    accepted.contains(&tag(class))
}

/// Reports whether the parameter type accepts the class.
fn accepts(ty: &ParamType, class: &Class) -> bool {
    if matches!(class, Class::Other) {
        return true;
    }
    ty.alternatives()
        .iter()
        .any(|alternative| match alternative {
            ParamType::Scalar(scalar) => scalar_accepts(*scalar, class),
            ParamType::Enum(values) => {
                matches!(class, Class::Word(word) if values.iter().any(|v| v == word))
            }
            ParamType::List(inner) => matches!(class, Class::List) || accepts(inner, class),
            ParamType::Map(_) => matches!(class, Class::Map),
            ParamType::Stream(_) => matches!(class, Class::Other),
            _ => true,
        })
}

/// Describes the class as text.
fn describe(class: &Class) -> String {
    match class {
        Class::Word(word) => format!("the word {word}"),
        other => format!("{other:?}").to_lowercase(),
    }
}

/// Assigns positional arguments to positional parameters.
///
/// A repeated parameter takes the arguments that the parameters before and
/// after it do not take; with fewer arguments than parameters, the repeated
/// parameter takes the first one.
fn assign_positional<'s>(positional: &[&'s ParamSpec], count: usize) -> Vec<Option<&'s ParamSpec>> {
    let Some(repeated) = positional.iter().position(|param| param.repeated) else {
        return (0..count).map(|i| positional.get(i).copied()).collect();
    };
    let after = positional.len() - repeated - 1;
    let trailing = count > repeated + after;
    (0..count)
        .map(|i| {
            if i < repeated {
                positional.get(i).copied()
            } else if trailing && i >= count - after {
                positional.get(repeated + 1 + i - (count - after)).copied()
            } else {
                positional.get(repeated).copied()
            }
        })
        .collect()
}

struct Binder<'a> {
    checker: &'a CatalogChecker<'a>,
    defined: HashSet<String>,
    issues: Vec<CheckIssue>,
}

/// Returns the kinds of output of the stage.
fn output_kinds(
    spec: &StageSpec,
    form_output: Option<&[String]>,
    previous: &[String],
) -> Vec<String> {
    let declared: Vec<String> = match form_output {
        Some(output) if !output.is_empty() => output.to_vec(),
        _ => spec.output.iter().map(ToString::to_string).collect(),
    };
    let mut out = Vec::new();
    for kind in declared {
        if kind == "same" {
            out.extend(previous.iter().cloned());
        } else {
            out.push(kind);
        }
    }
    out
}

/// Reports whether the input kinds are compatible with the previous output.
fn input_compatible(accepted: &[String], previous: &[String]) -> bool {
    accepted.iter().any(|kind| kind == "any")
        || previous.iter().any(|kind| kind == "any")
        || accepted.iter().any(|kind| previous.contains(kind))
}

impl Binder<'_> {
    /// Records an issue with the code and the message.
    fn issue(&mut self, code: &'static str, message: impl Into<String>) {
        self.issues.push(CheckIssue::new(code, message));
    }

    /// Whether a program may read `@name`: the name is a result defined
    /// earlier in the example or one of the facts of the session.
    fn is_defined(&self, name: &str) -> bool {
        self.defined.contains(name) || nurt_contracts::bound::SESSION_REFS.contains(&name)
    }

    /// Checks one statement of an example: a compound assignment needs a
    /// result that exists, and any other statement is checked as a pipeline.
    fn statement(&mut self, tokens: &[Token]) {
        if let Some(name) = compound_target(tokens) {
            if !self.is_defined(name) {
                self.issue("E_UNKNOWN_NAME", format!("unknown name @{name}"));
            }
            return;
        }
        let mut tokens = tokens;
        let mut binding: Option<String> = None;
        if let [first, name, eq, rest @ ..] = tokens
            && first.kind == Kind::Word("let".to_string())
            && let Kind::Word(name) = &name.kind
            && eq.kind == Kind::Operator("=".to_string())
        {
            binding = Some(name.clone());
            tokens = rest;
        }
        if binding.is_none() || !starts_value_expression(tokens) {
            self.pipeline(tokens, false);
        }
        if let Some(name) = binding {
            self.defined.insert(name);
        }
    }

    /// Checks a pipeline.
    fn pipeline(&mut self, tokens: &[Token], nested: bool) {
        let stages: Vec<Stage> = split_top_level(tokens, &Kind::Pipe)
            .iter()
            .map(|part| parse_stage(part))
            .collect();
        let mut previous: Vec<String> = Vec::new();
        for (position, stage) in stages.iter().enumerate() {
            let head_position = position == 0 && !nested;
            previous = self.stage(stage, position == 0, head_position, &previous);
        }
    }

    /// Checks one stage of a pipeline against the catalog and returns the
    /// kinds of records it outputs; a reference at the head of the pipeline
    /// must name a known result or one of the facts of the session.
    fn stage(
        &mut self,
        stage: &Stage,
        first: bool,
        source_position: bool,
        previous: &[String],
    ) -> Vec<String> {
        let Some(head) = &stage.head else {
            self.issue("E_SYNTAX", "empty pipeline stage");
            return Vec::new();
        };
        match &head.kind {
            Kind::Reference(name) if first => {
                let base = name.split('.').next().unwrap_or(name);
                if !self.is_defined(base) {
                    self.issue("E_UNKNOWN_NAME", format!("unknown name @{base}"));
                }
                vec!["any".to_string()]
            }
            Kind::Word(name) => self.command_stage(name, stage, source_position, previous),
            _ => {
                self.issue("E_SYNTAX", "a stage must start with a command name");
                Vec::new()
            }
        }
    }

    /// Checks a command stage.
    fn command_stage(
        &mut self,
        name: &str,
        stage: &Stage,
        source_position: bool,
        previous: &[String],
    ) -> Vec<String> {
        let Some(spec) = self.checker.catalog.command(name) else {
            self.issue("E_UNKNOWN_COMMAND", format!("unknown command {name}"));
            return vec!["any".to_string()];
        };
        let input: Vec<String> = spec.input.iter().map(ToString::to_string).collect();
        if source_position {
            if !input.iter().any(|kind| kind == "none") {
                self.issue(
                    "E_STAGE_INPUT",
                    format!("{name} needs input and cannot start a program"),
                );
            }
        } else if !previous.is_empty() && !input_compatible(&input, previous) {
            self.issue(
                "E_STAGE_INPUT",
                format!(
                    "{name} does not accept the records {} of the previous stage",
                    previous.join("|")
                ),
            );
        }
        let form = self.select_form(spec, source_position, previous);
        let (positional, form_output) = match form {
            Some(form) => {
                let names: Vec<&ParamSpec> = form
                    .positional
                    .iter()
                    .filter_map(|n| spec.param(n))
                    .collect();
                let output: Vec<String> = form.output.iter().map(ToString::to_string).collect();
                (names, Some(output))
            }
            None => (spec.positional(), None),
        };
        let required: Vec<String> = match form {
            Some(form) if source_position => form.required.clone(),
            Some(_) => Vec::new(),
            None if source_position => spec
                .params
                .iter()
                .filter(|p| p.required)
                .map(|p| p.name.clone())
                .chain(spec.required_groups.iter().cloned())
                .collect(),
            None => Vec::new(),
        };
        self.bind_args(spec, stage, &positional, &required);
        output_kinds(spec, form_output.as_deref(), previous)
    }

    /// Selects the form of the command.
    fn select_form<'s>(
        &self,
        spec: &'s StageSpec,
        source_position: bool,
        previous: &[String],
    ) -> Option<&'s nurt_contracts::spec::FormSpec> {
        if spec.forms.is_empty() {
            return None;
        }
        if source_position {
            return spec.forms.first();
        }
        spec.forms.iter().find(|form| {
            let accepted: Vec<String> = form.input.iter().map(ToString::to_string).collect();
            input_compatible(&accepted, previous)
        })
    }

    /// Binds the arguments of the stage to the parameters.
    fn bind_args(
        &mut self,
        spec: &StageSpec,
        stage: &Stage,
        positional: &[&ParamSpec],
        required: &[String],
    ) {
        let mut given: Vec<String> = Vec::new();
        let unnamed = stage.args.iter().filter(|arg| arg.name.is_none()).count();
        let mut assigned = assign_positional(positional, unnamed).into_iter();
        for (index, arg) in stage.args.iter().enumerate() {
            let class = classify(&arg.tokens);
            let param = match &arg.name {
                Some(name) => match spec.param(name) {
                    Some(param) => Some(param),
                    None if STAGE_CALL_PARAMETERS.contains(&name.as_str()) || name == "preview" => {
                        continue;
                    }
                    None => {
                        self.unknown_named(spec, name);
                        continue;
                    }
                },
                None => assigned.next().flatten(),
            };
            let Some(param) = param else {
                self.issue(
                    "E_ARGUMENT_COUNT",
                    format!("{} has no parameter for argument {}", spec.name, index + 1),
                );
                continue;
            };
            if given.contains(&param.name) && !param.repeated {
                self.issue(
                    "E_DUPLICATE_PARAM",
                    format!("{}: parameter {} is given twice", spec.name, param.name),
                );
            }
            given.push(param.name.clone());
            self.check_value(spec, param, &class, &arg.tokens);
        }
        self.check_required(spec, &given, required);
        self.check_exclusive(spec, &given);
    }

    /// Records an unknown named parameter.
    fn unknown_named(&mut self, spec: &StageSpec, name: &str) {
        let expression_param = spec
            .params
            .iter()
            .any(|p| p.ty.contains_scalar(ScalarType::NamedExpression));
        if !expression_param && name != "preview" {
            self.issue(
                "E_UNKNOWN_PARAM",
                format!("{} has no parameter {name}", spec.name),
            );
        }
    }

    /// Checks the value of the parameter.
    fn check_value(
        &mut self,
        spec: &StageSpec,
        param: &ParamSpec,
        class: &Class,
        tokens: &[Token],
    ) {
        if !accepts(&param.ty, class) {
            let allowed = param.ty.enum_values();
            let hint = if allowed.is_empty() {
                String::new()
            } else {
                format!(" (values: {})", allowed.join(", "))
            };
            self.issue(
                "E_TYPE",
                format!(
                    "{}: parameter {} of type {} does not accept {}{hint}",
                    spec.name,
                    param.name,
                    param.ty,
                    describe(class)
                ),
            );
        }
        if matches!(class, Class::Group) && param.ty.contains_scalar(ScalarType::Pipeline) {
            let inner = tokens
                .get(1..tokens.len().saturating_sub(1))
                .unwrap_or_default();
            let mut parts: Vec<Token> = inner.to_vec();
            parts.retain(|t| t.kind != Kind::Newline);
            self.pipeline(&parts, true);
        }
    }

    /// Checks that the required parameters are given.
    fn check_required(&mut self, spec: &StageSpec, given: &[String], required: &[String]) {
        for name in required {
            let satisfied = if let Some(param) = spec.param(name) {
                given.contains(name) || param.default_from.is_some()
            } else {
                spec.params
                    .iter()
                    .filter(|p| p.exclusive_group.as_deref() == Some(name))
                    .any(|p| given.contains(&p.name))
            };
            if !satisfied {
                self.issue(
                    "E_MISSING_PARAM",
                    format!("{}: missing required parameter {name}", spec.name),
                );
            }
        }
    }

    /// Checks that exclusive parameters are not given together.
    fn check_exclusive(&mut self, spec: &StageSpec, given: &[String]) {
        for (group, members) in spec.exclusive_groups() {
            let used: Vec<&&str> = members
                .iter()
                .filter(|m| given.iter().any(|g| g.as_str() == **m))
                .collect();
            if used.len() > 1 {
                self.issue(
                    "E_EXCLUSIVE_PARAMS",
                    format!(
                        "{}: parameters of group {group} exclude each other",
                        spec.name
                    ),
                );
            }
        }
    }
}

/// Words that open a control construct at the start of a statement.
const CONSTRUCT_WORDS: [&str; 11] = [
    "when",
    "each",
    "repeat",
    "while",
    "steps",
    "define",
    "params",
    "try",
    "on_exit",
    "on_signal",
    "with",
];

/// Whether a statement only ends the program or a function (`exit 2`,
/// `return @x`); the checker has no pipeline to bind in it.
fn is_exit(line: &str) -> bool {
    ["exit", "return"].iter().any(|word| {
        line == *word
            || line
                .strip_prefix(word)
                .is_some_and(|rest| rest.starts_with(' '))
    })
}

/// Lowers the control constructs to the pipelines they contain.
///
/// The checker binds pipelines against the catalog. Headers of constructs,
/// the declarations of `params`, closing braces, `break`, `continue`, `exit`,
/// `return` and calls
/// of functions defined in the program are removed, and every name that the
/// constructs introduce (parameters, loop variables) becomes a `let` so that
/// the pipelines inside the blocks are checked as they are. Conditions and the
/// types of constructs are checked by the engine, not here.
fn flatten_constructs(program: &str) -> String {
    let mut scope = Scope::default();
    let mut body: Vec<&str> = Vec::new();
    let mut in_params = false;
    for line in program.lines() {
        let text = line.trim();
        if in_params {
            in_params = !text.starts_with('}');
            scope.declare_parameter(text);
        } else if closes_block(text) || matches!(text, "break" | "continue") || is_exit(text) {
        } else if let Some(word) = construct_word(text) {
            in_params = word == "params";
            scope.open(word, text);
        } else {
            body.push(line);
        }
    }
    let mut out = String::new();
    for name in scope.names.iter().filter(|n| !n.is_empty()) {
        out.push_str(&format!("let {name} = find \"/\"\n"));
    }
    for line in body {
        let call = line.trim().split('(').next().unwrap_or("");
        if line.trim().contains('(') && scope.functions.iter().any(|f| f == call) {
            continue;
        }
        if starts_with_verify(line) {
            // A `verify` that ends a block or a script checks the effect of the
            // steps before it; the checker gives it an effect to read.
            out.push_str("find \"/\" |> remove |> ");
            out.push_str(&as_references(line.trim(), &scope.loop_vars));
        } else {
            out.push_str(&as_references(line, &scope.loop_vars));
        }
        out.push('\n');
    }
    out
}

/// Names introduced by the constructs of a program.
#[derive(Default)]
struct Scope {
    names: Vec<String>,
    loop_vars: Vec<String>,
    functions: Vec<String>,
}

impl Scope {
    /// Declares the parameter named in the line.
    fn declare_parameter(&mut self, line: &str) {
        if let Some((name, _)) = line.split_once(':') {
            self.names.push(name.trim().to_owned());
        }
    }

    /// Opens the construct that the word starts.
    fn open(&mut self, word: &str, line: &str) {
        match word {
            "each" => {
                let var = line
                    .split_once(" as ")
                    .and_then(|(_, rest)| rest.split_whitespace().next());
                if let Some(var) = var {
                    self.loop_vars.push(var.to_owned());
                    self.names.push(var.to_owned());
                }
            }
            "define" => {
                let head = line.trim_start_matches("define").trim();
                if let Some((name, rest)) = head.split_once('(') {
                    self.functions.push(name.trim().to_owned());
                    let list = rest.split(')').next().unwrap_or("");
                    self.names.extend(
                        list.split(',')
                            .filter_map(|p| p.split(':').next())
                            .map(|n| n.trim().to_owned()),
                    );
                }
            }
            _ => {}
        }
    }
}

/// Whether a statement starts with the command `verify`, so that it stands
/// alone and is not the stage of a pipeline.
fn starts_with_verify(line: &str) -> bool {
    let text = line.trim();
    text.strip_prefix("verify")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '(']))
}

/// Whether a line only closes a block, possibly opening the next one.
fn closes_block(line: &str) -> bool {
    line.starts_with('}') && (line.ends_with('{') || line.trim_matches('}').is_empty())
}

/// Returns the construct word when a line opens a block of a construct.
fn construct_word(line: &str) -> Option<&'static str> {
    let first = line
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .next()?;
    CONSTRUCT_WORDS
        .iter()
        .copied()
        .find(|word| *word == first && line.ends_with('{'))
}

/// Writes the fields of loop variables (`f.path`) as references (`@f.path`).
fn as_references(line: &str, vars: &[String]) -> String {
    let mut text = line.to_owned();
    for var in vars {
        let pattern = format!("{var}.");
        let mut out = String::new();
        let mut rest = text.as_str();
        while let Some(at) = rest.find(&pattern) {
            let before = rest[..at].chars().next_back();
            let plain =
                before.is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '_' | '@' | '.')));
            out.push_str(&rest[..at]);
            if plain {
                out.push('@');
            }
            out.push_str(&pattern);
            rest = &rest[at + pattern.len()..];
        }
        out.push_str(rest);
        text = out;
    }
    text
}

impl ProgramChecker for CatalogChecker<'_> {
    /// Checks the program and returns the issues.
    fn check(&self, program: &str) -> Vec<CheckIssue> {
        let flat = flatten_constructs(program);
        let (tokens, problems) = tokenize(&flat);
        let mut issues: Vec<CheckIssue> = problems
            .into_iter()
            .map(|message| CheckIssue::new("E_LEXICAL", message))
            .collect();
        if !issues.is_empty() {
            return issues;
        }
        let tokens = normalize(tokens, &mut issues);
        if !issues.is_empty() {
            return issues;
        }
        let mut binder = Binder {
            checker: self,
            defined: HashSet::new(),
            issues,
        };
        for statement in split_top_level(&tokens, &Kind::Newline) {
            if !statement.is_empty() {
                binder.statement(&statement);
            }
        }
        // A program of only `exit 3` has no pipeline after the lowering and
        // is still not empty; a program of only comments is.
        if tokenize(program).0.iter().all(|t| t.kind == Kind::Newline) {
            binder.issue("E_SYNTAX", "the program is empty");
        }
        binder.issues
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::fixtures::catalog;

    /// Returns the codes of the issues of the program for the tests.
    fn codes(program: &str) -> Vec<&'static str> {
        let catalog = catalog();
        CatalogChecker::new(&catalog)
            .check(program)
            .into_iter()
            .map(|issue| issue.code)
            .collect()
    }

    /// Covers the case: accepts pipeline with named arguments.
    #[test]
    fn accepts_pipeline_with_named_arguments() {
        assert!(codes("find \"/home/user\" glob: \"**/*.go\" depth: 2 |> filter size > 1mb and name ~ /x/ |> count").is_empty());
    }

    /// Covers the case: accepts multiline pipeline with leading pipes.
    #[test]
    fn accepts_multiline_pipeline_with_leading_pipes() {
        assert!(codes("find \"/home/user\"\n|> filter size > 1mb\n|> count\n").is_empty());
    }

    /// Covers the case: accepts let binding and reference.
    #[test]
    fn accepts_let_binding_and_reference() {
        assert!(codes("let a = find \"/home/user\"\n@a |> count").is_empty());
    }

    /// Covers the case: accepts a let of an expression and a compound assignment.
    #[test]
    fn accepts_a_let_of_an_expression_and_a_compound_assignment() {
        assert!(codes("let i = 0\ni += 1\nlet j = @i * 2\nlet k = @j % 3\nj -= @k").is_empty());
        assert!(codes("let s = \"a\"\nlet n = (1 + 2) * 3\nlet m = -1").is_empty());
    }

    /// Covers the case: reports a compound assignment of an unknown name.
    #[test]
    fn reports_a_compound_assignment_of_an_unknown_name() {
        assert_eq!(codes("total += 1"), vec!["E_UNKNOWN_NAME"]);
    }

    /// Covers the case: reports unknown command.
    #[test]
    fn reports_unknown_command() {
        assert_eq!(codes("fnid \"/a\""), vec!["E_UNKNOWN_COMMAND"]);
    }

    /// Covers the case: reports unknown parameter.
    #[test]
    fn reports_unknown_parameter() {
        assert_eq!(codes("find \"/a\" depht: 2"), vec!["E_UNKNOWN_PARAM"]);
    }

    /// Covers the case: reports wrong enumeration value.
    #[test]
    fn reports_wrong_enumeration_value() {
        assert_eq!(codes("find \"/a\" type: dir"), vec!["E_TYPE"]);
    }

    /// Covers the case: reports wrong literal kind.
    #[test]
    fn reports_wrong_literal_kind() {
        assert_eq!(codes("find \"/a\" depth: \"2\""), vec!["E_TYPE"]);
    }

    /// Covers the case: reports missing required parameter of source.
    #[test]
    fn reports_missing_required_parameter_of_source() {
        assert_eq!(codes("find"), vec!["E_MISSING_PARAM"]);
    }

    /// Covers the case: reports too many positional arguments.
    #[test]
    fn reports_too_many_positional_arguments() {
        assert_eq!(
            codes("find \"/a\" \"*.go\" \"x\""),
            vec!["E_ARGUMENT_COUNT"]
        );
    }

    /// Covers the case: accepts repeated positional arguments.
    #[test]
    fn accepts_repeated_positional_arguments() {
        assert!(codes("remove \"/a\" \"/b\" \"/c\"").is_empty());
    }

    /// Creates a parameter for the tests.
    fn param(name: &str, repeated: bool) -> ParamSpec {
        serde_json::from_value(serde_json::json!({
            "name": name, "type": "path", "position": 1, "repeated": repeated, "summary": "Text."
        }))
        .expect("parameter fixture parses")
    }

    /// Covers the case: repeated parameter leaves the last arguments to later positions.
    #[test]
    fn repeated_parameter_leaves_the_last_arguments_to_later_positions() {
        let from = param("from", true);
        let to = param("to", false);
        let names = |count: usize| -> Vec<&str> {
            assign_positional(&[&from, &to], count)
                .into_iter()
                .map(|p| p.map_or("-", |p| p.name.as_str()))
                .collect()
        };
        assert_eq!(names(1), vec!["from"]);
        assert_eq!(names(2), vec!["from", "to"]);
        assert_eq!(names(4), vec!["from", "from", "from", "to"]);
    }

    /// Covers the case: reports stage command at program start.
    #[test]
    fn reports_stage_command_at_program_start() {
        assert_eq!(codes("filter size > 1mb"), vec!["E_STAGE_INPUT"]);
    }

    /// Covers the case: reports unknown reference.
    #[test]
    fn reports_unknown_reference() {
        assert_eq!(codes("@x |> count"), vec!["E_UNKNOWN_NAME"]);
    }

    /// Covers the case: reports lexical and bracket problems.
    #[test]
    fn reports_lexical_and_bracket_problems() {
        assert_eq!(codes("find \"/a"), vec!["E_LEXICAL"]);
        assert_eq!(codes("find [\"/a\""), vec!["E_SYNTAX"]);
    }

    /// Covers the case: reports empty program.
    #[test]
    fn reports_empty_program() {
        assert_eq!(codes("# only a comment\n"), vec!["E_SYNTAX"]);
    }

    /// Covers the case: remove accepts entries from find.
    #[test]
    fn remove_accepts_entries_from_find() {
        assert!(codes("find \"/a\" |> remove").is_empty());
    }

    /// Covers the case: remove rejects records of other kinds.
    #[test]
    fn remove_rejects_records_of_other_kinds() {
        assert_eq!(
            codes("git.status \"/a\" |> remove on_missing: error"),
            vec!["E_STAGE_INPUT"]
        );
    }

    /// Covers the case: checks the pipelines inside constructs.
    #[test]
    fn checks_the_pipelines_inside_constructs() {
        let program =
            "params {\n    dir: path\n}\nsteps {\n    find @dir glob: \"*.log\" |> remove\n}\n";
        assert!(codes(program).is_empty());
        let program = "each (find \"/srv\" glob: \"*.log\") as f {\n    find f.path glob: \"*\" |> count\n}\n";
        assert!(codes(program).is_empty());
        let program = "define rotate(dir: path) {\n    find @dir glob: \"*.log\" |> remove\n}\nrotate(\"/x\")\n";
        assert!(codes(program).is_empty());
    }

    /// Covers the case: reports an unknown command inside a construct.
    #[test]
    fn reports_an_unknown_command_inside_a_construct() {
        let program = "when exists \"/x\" {\n    frobnicate \"/x\"\n}\n";
        assert_eq!(codes(program), vec!["E_UNKNOWN_COMMAND"]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
