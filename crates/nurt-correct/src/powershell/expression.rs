// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::powershell::expression
// Responsibility:   PowerShell expressions as Nurt expressions: arithmetic, comparisons, `-f`, `-replace`, `-split`, `-join`, string methods and `[math]::` functions.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! PowerShell expressions as Nurt expressions: arithmetic, comparisons,
//! `-f`, `-replace`, `-split`, `-join`, string methods and `[math]::`
//! functions.
//!
//! The statement parser reads a chain of binary operators without
//! precedence; the chain is flattened here and read again by the precedence
//! of PowerShell. A value that is a text with variables becomes the call of
//! `format`, which the printer writes as a text with places for values.

use nurt_contracts::ast::{BinOp, Expr, Ref, UnOp};
use nurt_contracts::error::Error;

use super::lex::{NumberLit, StrPart};
use super::rules::{HELP_CORRECTIONS, Session};
use super::syntax::{Element, StatementKind, Value, ValueKind};

/// Characters that make a pattern a regular expression and not a text.
const PATTERN_CHARACTERS: &str = "\\^$.|?*+()[]{}";

/// Flags of a regular expression of PowerShell, which ignores case.
const IGNORE_CASE: &str = "i";

/// The operands and operators of a flattened chain, read from the left.
struct Run<'v> {
    operands: Vec<&'v Value>,
    operators: Vec<&'v str>,
    position: usize,
    start: usize,
    end: usize,
}

impl Session<'_> {
    /// The Nurt expression of a PowerShell value.
    ///
    /// # Errors
    ///
    /// `E_UNCORRECTABLE` for a value that has no Nurt form, with the reason.
    pub(crate) fn value_expr(&self, value: &Value) -> Result<Expr, Error> {
        match &value.kind {
            ValueKind::Number(number) => self.number_expr(number, value),
            ValueKind::Literal(text) | ValueKind::Bare(text) => Ok(text_expr(text.clone())),
            ValueKind::Expandable(parts) => self.expandable_expr(parts, value),
            ValueKind::Variable(var) => self.variable_expr(var, value),
            ValueKind::Paren(script) => match script.statements.as_slice() {
                [statement] => match &statement.kind {
                    StatementKind::Pipeline(pipeline) => match pipeline.elements.as_slice() {
                        [Element::Expression(inner)] => self.value_expr(inner),
                        _ => Err(self.expression_error(value)),
                    },
                    StatementKind::Assign { .. } | StatementKind::AssignMember { .. } => {
                        Err(self.expression_error(value))
                    }
                },
                _ => Err(self.expression_error(value)),
            },
            ValueKind::List(items) => Ok(Expr::List {
                items: items
                    .iter()
                    .map(|item| self.value_expr(item))
                    .collect::<Result<_, _>>()?,
                span: None,
            }),
            ValueKind::Binary { .. } => self.binary_expr(value),
            ValueKind::Member { base, name, args } => {
                self.member_expr(base, name, args.as_deref(), value)
            }
            _ => Err(self.expression_error(value)),
        }
    }

    /// Builds the error of an unsupported value.
    fn unsupported_value(&self, value: &Value, reason: &str) -> Error {
        self.uncorrectable(
            "expression",
            format!("a PowerShell expression has no Nurt form: {reason}"),
            value.start,
            value.end,
            HELP_CORRECTIONS,
        )
    }

    /// Translates a number literal.
    fn number_expr(&self, number: &NumberLit, value: &Value) -> Result<Expr, Error> {
        if number.exponent > 0 {
            return number
                .bytes()
                .map(|v| Expr::Size { v, span: None })
                .ok_or_else(|| self.unsupported_value(value, "a size that is not whole bytes"));
        }
        Ok(match number.int {
            Some(v) if v >= 0 => Expr::Int { v, span: None },
            Some(v) => negated(Expr::Int {
                v: v.saturating_abs(),
                span: None,
            }),
            None if number.value < 0.0 => negated(Expr::Num {
                v: -number.value,
                span: None,
            }),
            None => Expr::Num {
                v: number.value,
                span: None,
            },
        })
    }

    /// Translates a variable reference.
    fn variable_expr(&self, var: &super::lex::VarRef, value: &Value) -> Result<Expr, Error> {
        if var.scope.is_none() {
            match var.name.to_ascii_lowercase().as_str() {
                "true" => {
                    return Ok(Expr::Bool {
                        v: true,
                        span: None,
                    });
                }
                "false" => {
                    return Ok(Expr::Bool {
                        v: false,
                        span: None,
                    });
                }
                "null" => return Ok(Expr::Null { span: None }),
                "pid" => return Ok(call("pid", Vec::new())),
                _ => {}
            }
        }
        if var.is_environment() {
            return Ok(environment_value(&var.name));
        }
        if var.is_pipeline_item() || var.scope.is_some() {
            return Err(self.unsupported_value(value, "this variable is not a named result"));
        }
        match self.known_let(&var.name) {
            Some(name) => Ok(Expr::Ref(Ref {
                name,
                fields: Vec::new(),
                span: None,
            })),
            None => Err(self.unknown_variable(&var.name, value.start, value.end)),
        }
    }

    /// A double-quoted text: the text, or the call of `format` that inserts
    /// the variables.
    fn expandable_expr(&self, parts: &[StrPart], value: &Value) -> Result<Expr, Error> {
        let mut template = String::new();
        let mut args = Vec::new();
        for part in parts {
            match part {
                StrPart::Text(text) => template.push_str(&escape_braces(text)),
                StrPart::Variable(var) => {
                    template.push_str("{}");
                    let inner = Value {
                        kind: ValueKind::Variable(var.clone()),
                        start: value.start,
                        end: value.end,
                    };
                    args.push(self.value_expr(&inner)?);
                }
                _ => return Err(self.unsupported_value(value, "a subexpression in a text")),
            }
        }
        if args.is_empty() {
            let plain: String = parts
                .iter()
                .filter_map(|part| match part {
                    StrPart::Text(text) => Some(text.as_str()),
                    _ => None,
                })
                .collect();
            return Ok(text_expr(plain));
        }
        if template == "{}"
            && let [only] = args.as_slice()
        {
            return Ok(only.clone());
        }
        args.insert(0, text_expr(template));
        Ok(call("format", args))
    }

    /// A chain of binary operators, read by the precedence of PowerShell.
    fn binary_expr(&self, value: &Value) -> Result<Expr, Error> {
        let mut run = Run {
            operands: Vec::new(),
            operators: Vec::new(),
            position: 0,
            start: value.start,
            end: value.end,
        };
        flatten(value, &mut run.operands, &mut run.operators);
        let expr = self.climb(&mut run, 0)?;
        Ok(expr)
    }

    /// Parses the operators of the run by precedence climbing.
    fn climb(&self, run: &mut Run<'_>, minimum: u8) -> Result<Expr, Error> {
        let operand = run
            .operands
            .get(run.position)
            .copied()
            .ok_or_else(|| self.expression_range(run))?;
        let mut left = self.value_expr(operand)?;
        while let Some(operator) = run.operators.get(run.position).copied() {
            let level = level_of(operator).ok_or_else(|| {
                self.uncorrectable(
                    "expression",
                    format!("the operator `{operator}` has no Nurt form"),
                    run.start,
                    run.end,
                    HELP_CORRECTIONS,
                )
            })?;
            if level < minimum {
                break;
            }
            run.position += 1;
            let right = self.climb(run, level + 1)?;
            left = self.apply(operator, left, right, run)?;
        }
        Ok(left)
    }

    /// Builds the error of an expression range that cannot be translated.
    fn expression_range(&self, run: &Run<'_>) -> Error {
        self.uncorrectable(
            "expression",
            "a PowerShell expression has no Nurt form",
            run.start,
            run.end,
            HELP_CORRECTIONS,
        )
    }

    /// Applies the operator to the operands.
    fn apply(&self, operator: &str, left: Expr, right: Expr, run: &Run<'_>) -> Result<Expr, Error> {
        let fail = |reason: &str| {
            self.uncorrectable(
                "expression",
                format!("a PowerShell expression has no Nurt form: {reason}"),
                run.start,
                run.end,
                HELP_CORRECTIONS,
            )
        };
        let node = |op: BinOp, l: Expr, r: Expr| Expr::Bin {
            op,
            l: Box::new(l),
            r: Box::new(r),
            span: None,
        };
        let expr = match operator.to_ascii_lowercase().as_str() {
            "+" => node(BinOp::Add, left, right),
            "-" => node(BinOp::Sub, left, right),
            "*" => node(BinOp::Mul, left, right),
            "/" => node(BinOp::Div, left, right),
            "%" => call("mod", vec![left, right]),
            "-eq" => node(BinOp::Eq, left, right),
            "-ne" => node(BinOp::Ne, left, right),
            "-lt" => node(BinOp::Lt, left, right),
            "-le" => node(BinOp::Le, left, right),
            "-gt" => node(BinOp::Gt, left, right),
            "-ge" => node(BinOp::Ge, left, right),
            "-and" => node(BinOp::And, left, right),
            "-or" => node(BinOp::Or, left, right),
            "-band" => call("bit_and", vec![left, right]),
            "-bor" => call("bit_or", vec![left, right]),
            "-bxor" => call("bit_xor", vec![left, right]),
            "-shl" => call("shift_left", vec![left, right]),
            "-shr" => call("shift_right", vec![left, right]),
            "-match" => node(
                BinOp::Match,
                left,
                regex_of(right).ok_or_else(|| fail("a pattern that is not a text"))?,
            ),
            "-notmatch" => node(
                BinOp::NotMatch,
                left,
                regex_of(right).ok_or_else(|| fail("a pattern that is not a text"))?,
            ),
            "-contains" => node(BinOp::In, right, left),
            "-notcontains" => negated_not(node(BinOp::In, right, left)),
            "-in" => node(BinOp::In, left, right),
            "-notin" => negated_not(node(BinOp::In, left, right)),
            "-like" => node(
                BinOp::Match,
                left,
                wildcard_regex(right)
                    .ok_or_else(|| fail("a wildcard pattern that is not a text"))?,
            ),
            "-notlike" => node(
                BinOp::NotMatch,
                left,
                wildcard_regex(right)
                    .ok_or_else(|| fail("a wildcard pattern that is not a text"))?,
            ),
            super::syntax::UNARY_SPLIT => call(
                "split",
                vec![
                    call("trim", vec![left]),
                    Expr::Regex {
                        v: "\\s+".to_owned(),
                        flags: String::new(),
                        span: None,
                    },
                ],
            ),
            "-join" => call("join", vec![left, right]),
            "-replace" => {
                let (pattern, replacement) = pair_of(right);
                let pattern =
                    regex_of(pattern).ok_or_else(|| fail("a pattern that is not a text"))?;
                call(
                    "regex_replace",
                    vec![
                        left,
                        pattern,
                        replacement.unwrap_or_else(|| text_expr(String::new())),
                    ],
                )
            }
            "-split" => {
                let (pattern, limit) = pair_of(right);
                let separator = split_separator(pattern)
                    .ok_or_else(|| fail("a separator that is not a text"))?;
                let mut args = vec![left, separator];
                args.extend(limit);
                call("split", args)
            }
            "-f" => self.format_expr(left, right).ok_or_else(|| {
                fail("a layout of a placeholder; Nurt writes `{:05}`, `{:.2}`, `{:x}` in `format`")
            })?,
            ".." => match (as_integer(&left), as_integer(&right)) {
                (Some(lo), Some(hi)) => Expr::Range {
                    lo: Some(lo),
                    hi: Some(hi),
                    span: None,
                },
                _ => return Err(fail("a range with bounds that are not integers")),
            },
            other => return Err(fail(&format!("the operator `{other}`"))),
        };
        Ok(expr)
    }

    /// `'{0}-{1}' -f $a, $b`: the placeholders in order become `{}`.
    fn format_expr(&self, template: Expr, values: Expr) -> Option<Expr> {
        let Expr::Text { v: text, .. } = template else {
            return None;
        };
        let args = match values {
            Expr::List { items, .. } => items,
            single => vec![single],
        };
        let mut out = String::new();
        let mut next = 0_usize;
        let mut sequential = true;
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            match (c, chars.peek().copied()) {
                ('{', Some('{')) | ('}', Some('}')) => {
                    chars.next();
                    out.push(c);
                    out.push(c);
                }
                ('{', _) => {
                    let mut digits = String::new();
                    for d in chars.by_ref() {
                        if d == '}' {
                            break;
                        }
                        if !d.is_ascii_digit() {
                            return None;
                        }
                        digits.push(d);
                    }
                    let index: usize = digits.parse().ok()?;
                    sequential &= index == next;
                    next += 1;
                    out.push_str(&format!("{{{index}}}"));
                }
                ('}', _) => return None,
                (other, _) => out.push(other),
            }
        }
        if sequential {
            out = renumber(&out);
        }
        let mut all = vec![text_expr(out)];
        all.extend(args);
        Some(call("format", all))
    }

    /// Translates a member access of the base.
    fn member_expr(
        &self,
        base: &Value,
        name: &str,
        args: Option<&[Value]>,
        whole: &Value,
    ) -> Result<Expr, Error> {
        if let ValueKind::Type(type_name) = &base.kind {
            return self.static_member(type_name, name, args.unwrap_or_default(), whole);
        }
        let subject = self.value_expr(base)?;
        let given: Vec<Expr> = args
            .unwrap_or_default()
            .iter()
            .map(|arg| self.value_expr(arg))
            .collect::<Result<_, _>>()?;
        let mut all = vec![subject];
        let count = given.len();
        all.extend(given);
        let function = match (name.to_ascii_lowercase().as_str(), args.is_some(), count) {
            ("length" | "count", false, 0) => "len",
            ("substring", true, 1 | 2) => "substring",
            ("replace", true, 2) => "replace_text",
            ("toupper" | "toupperinvariant", true, 0) => "upper",
            ("tolower" | "tolowerinvariant", true, 0) => "lower",
            ("trim", true, 0) => "trim",
            ("startswith", true, 1) => "starts_with",
            ("endswith", true, 1) => "ends_with",
            ("contains", true, 1) => "contains",
            ("indexof", true, 1) => "index_of",
            ("padleft", true, 1 | 2) => "pad_left",
            ("padright", true, 1 | 2) => "pad_right",
            ("split", true, 1) => "split",
            ("tostring", true, 0) => "to_text",
            _ => {
                return Err(self.unsupported_value(whole, &format!("the member `{name}`")));
            }
        };
        Ok(call(function, all))
    }

    /// Translates a static member of the type.
    fn static_member(
        &self,
        type_name: &str,
        name: &str,
        args: &[Value],
        whole: &Value,
    ) -> Result<Expr, Error> {
        let given: Vec<Expr> = args
            .iter()
            .map(|arg| self.value_expr(arg))
            .collect::<Result<_, _>>()?;
        let kind = type_name.to_ascii_lowercase();
        let kind = kind.strip_prefix("system.").unwrap_or(&kind);
        let function = match (kind, name.to_ascii_lowercase().as_str(), given.len()) {
            ("math", "pow", 2) => "pow",
            ("math", "abs", 1) => "abs",
            ("math", "min", 2) => "min",
            ("math", "max", 2) => "max",
            ("math", "round", 1 | 2) => "round",
            ("int" | "int32" | "int64", "parse", 1) => "to_int",
            ("double" | "decimal", "parse", 1) => "to_number",
            ("environment", "getenvironmentvariable", 1) => "env",
            ("environment", "machinename", 0) | ("net.dns", "gethostname", 0) => "hostname",
            ("environment", "processid", 0) => "pid",
            ("regex", "escape", 1) => "regex_escape",
            ("regex", "replace", 3) => "regex_replace",
            ("string", "join", 2) => {
                let mut reversed = given;
                reversed.reverse();
                return Ok(call("join", reversed));
            }
            ("string", "isnullorempty", 1) => {
                let mut args = given;
                let value = args.remove(0);
                return Ok(Expr::Bin {
                    op: BinOp::Eq,
                    l: Box::new(call("default", vec![value, text_expr(String::new())])),
                    r: Box::new(text_expr(String::new())),
                    span: None,
                });
            }
            _ => {
                return Err(self.unsupported_value(
                    whole,
                    &format!("`[{type_name}]::{name}`; `[math]::Pow`, `Abs`, `Min`, `Max` and `Round` are translated"),
                ));
            }
        };
        Ok(call(function, given))
    }
}

/// Collects the operands and operators of the left spine of a chain.
fn flatten<'v>(value: &'v Value, operands: &mut Vec<&'v Value>, operators: &mut Vec<&'v str>) {
    match &value.kind {
        ValueKind::Binary { op, left, right } => {
            flatten(left, operands, operators);
            operators.push(op);
            operands.push(right);
        }
        _ => operands.push(value),
    }
}

/// Binding strength of an operator of PowerShell; higher binds tighter.
fn level_of(operator: &str) -> Option<u8> {
    let lower = operator.to_ascii_lowercase();
    match lower.as_str() {
        "-and" | "-or" | "-xor" => Some(1),
        "+" | "-" => Some(3),
        "*" | "/" | "%" => Some(4),
        "-f" => Some(5),
        ".." => Some(6),
        dash if dash.starts_with('-') && dash.len() > 1 => Some(2),
        _ => None,
    }
}

/// The value of the environment variable `$env:NAME`; the name of the
/// computer that Windows keeps in `COMPUTERNAME` is the host name.
fn environment_value(name: &str) -> Expr {
    if name.eq_ignore_ascii_case("computername") {
        return call("hostname", Vec::new());
    }
    call("env", vec![text_expr(name.to_owned())])
}

/// Builds a call of the function.
fn call(function: &str, args: Vec<Expr>) -> Expr {
    Expr::Call {
        function: function.to_owned(),
        args,
        names: Vec::new(),
        span: None,
    }
}

/// Builds a text expression.
fn text_expr(text: String) -> Expr {
    Expr::Text {
        v: text,
        span: None,
    }
}

/// Builds the arithmetic negation of the expression.
fn negated(expr: Expr) -> Expr {
    Expr::Un {
        op: UnOp::Neg,
        x: Box::new(expr),
        span: None,
    }
}

/// Builds the logical negation of the expression.
fn negated_not(expr: Expr) -> Expr {
    Expr::Un {
        op: UnOp::Not,
        x: Box::new(expr),
        span: None,
    }
}

/// Escapes the braces of the text.
fn escape_braces(text: &str) -> String {
    text.replace('{', "{{").replace('}', "}}")
}

/// The integer of a literal expression, with its sign.
fn as_integer(expr: &Expr) -> Option<i64> {
    match expr {
        Expr::Int { v, .. } => Some(*v),
        Expr::Un {
            op: UnOp::Neg, x, ..
        } => match x.as_ref() {
            Expr::Int { v, .. } => Some(-*v),
            _ => None,
        },
        _ => None,
    }
}

/// The first item of a list and the second, or the value itself.
fn pair_of(expr: Expr) -> (Expr, Option<Expr>) {
    match expr {
        Expr::List { mut items, .. } if !items.is_empty() => {
            let first = items.remove(0);
            (first, (!items.is_empty()).then(|| items.remove(0)))
        }
        single => (single, None),
    }
}

/// The anchored regular expression, without regard to case, of a wildcard
/// pattern of `-like`: `*` is any run, `?` one character, `[...]` a class,
/// and every other character stands for itself.
fn wildcard_regex(pattern: Expr) -> Option<Expr> {
    let Expr::Text { v, .. } = pattern else {
        return None;
    };
    let mut regex = String::from("^");
    let mut chars = v.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' => regex.push_str(".*"),
            '?' => regex.push('.'),
            '[' => {
                let mut class = String::new();
                let mut closed = false;
                for inner in chars.by_ref() {
                    if inner == ']' {
                        closed = true;
                        break;
                    }
                    if inner == '\\' {
                        class.push('\\');
                    }
                    class.push(inner);
                }
                if closed && !class.is_empty() {
                    regex.push('[');
                    regex.push_str(&class);
                    regex.push(']');
                } else {
                    regex.push_str("\\[");
                    regex.push_str(&regex_escape_text(&class));
                }
            }
            '`' => {
                if let Some(escaped) = chars.next() {
                    regex.push_str(&regex_escape_text(&escaped.to_string()));
                }
            }
            other => regex.push_str(&regex_escape_text(&other.to_string())),
        }
    }
    regex.push('$');
    Some(Expr::Regex {
        v: regex,
        flags: IGNORE_CASE.to_owned(),
        span: None,
    })
}

/// `text` with the characters that a regular expression reads as syntax
/// escaped.
fn regex_escape_text(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if PATTERN_CHARACTERS.contains(c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

/// Returns the regular expression of the pattern, if it is one.
fn regex_of(pattern: Expr) -> Option<Expr> {
    match pattern {
        Expr::Text { v, .. } => Some(Expr::Regex {
            v,
            flags: IGNORE_CASE.to_owned(),
            span: None,
        }),
        _ => None,
    }
}

/// The separator of `-split`: a text when it holds no letter and no pattern
/// character, a regular expression that ignores case otherwise.
fn split_separator(pattern: Expr) -> Option<Expr> {
    match pattern {
        Expr::Text { v, .. }
            if !v.is_empty()
                && !v
                    .chars()
                    .any(|c| c.is_ascii_alphabetic() || PATTERN_CHARACTERS.contains(c)) =>
        {
            Some(text_expr(v))
        }
        other => regex_of(other),
    }
}

/// The template with `{0}`, `{1}`… written `{}`.
fn renumber(template: &str) -> String {
    let mut out = String::new();
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek().copied()) {
            ('{', Some('{')) | ('}', Some('}')) => {
                chars.next();
                out.push(c);
                out.push(c);
            }
            ('{', _) => {
                for d in chars.by_ref() {
                    if d == '}' {
                        break;
                    }
                }
                out.push_str("{}");
            }
            (other, _) => out.push(other),
        }
    }
    out
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
