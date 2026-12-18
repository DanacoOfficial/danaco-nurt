// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::powershell::rules::translation::windows_programs
// Responsibility:   Helpers of the translation of Windows programs, schtasks, command lines, variable names and the choice of a variant.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// The value after the option `name` of a Windows program.
pub(crate) fn option_of<'w>(words: &'w [String], name: &str) -> Option<&'w str> {
    let at = words
        .iter()
        .position(|word| word.eq_ignore_ascii_case(name))?;
    words.get(at + 1).map(String::as_str)
}

/// A command of `schedule` with the name of the schedule.
pub(crate) fn schedule_stage(name: &str, task: Option<&str>, span: Span) -> NurtStage {
    NurtStage {
        name: name.to_owned(),
        args: task
            .map(|task| positional(text(task, span)))
            .into_iter()
            .collect(),
        span: Some(span),
    }
}

/// Largest interval of `/sc minute /mo N` in minutes: one day.
pub(crate) const MAX_MINUTE_INTERVAL: u64 = 1440;

/// `schedule.create` for `schtasks /create /tn T /tr PROGRAM /sc daily`
/// (also `hourly` and `minute`, with `/st` and `/mo`); `None` for any other
/// form.
pub(crate) fn schtasks_create(words: &[String], task: &str, span: Span) -> Option<NurtStage> {
    let program = option_of(words, "/tr")?;
    let schedule = option_of(words, "/sc")?.to_ascii_lowercase();
    let (hour, minute) = clock_time(option_of(words, "/st").unwrap_or("00:00"))?;
    let every = match option_of(words, "/mo") {
        None => 1,
        Some(text) => text
            .parse::<u64>()
            .ok()
            .filter(|count| (1..=MAX_MINUTE_INTERVAL).contains(count))?,
    };
    let trigger = match schedule.as_str() {
        "daily" if every == 1 => named("cron", text(format!("{minute} {hour} * * *"), span)),
        "hourly" if every == 1 => named("cron", text(format!("{minute} * * * *"), span)),
        "hourly" => named("cron", text(format!("{minute} */{every} * * *"), span)),
        "minute" => named(
            "every",
            Expr::Dur {
                v: every * 60_000,
                span: Some(span),
            },
        ),
        _ => return None,
    };
    let argv = split_command_line(program);
    let (first, rest) = argv.split_first()?;
    let mut items = vec![text(windows_program(first), span)];
    items.extend(rest.iter().map(|word| text(word.as_str(), span)));
    let run = NurtStage {
        name: "run".to_owned(),
        args: vec![positional(Expr::List {
            items,
            span: Some(span),
        })],
        span: Some(span),
    };
    let action = Expr::Sub {
        p: NurtPipeline {
            head: Head::Stage(run),
            stages: Vec::new(),
            span: Some(span),
        },
        span: Some(span),
    };
    Some(NurtStage {
        name: "schedule.create".to_owned(),
        args: vec![
            positional(text(task, span)),
            trigger,
            named("action", action),
        ],
        span: Some(span),
    })
}

/// Hour and minute of `HH:MM`.
pub(crate) fn clock_time(written: &str) -> Option<(u32, u32)> {
    let (hour, minute) = written.split_once(':')?;
    let (hour, minute) = (hour.parse::<u32>().ok()?, minute.parse::<u32>().ok()?);
    (hour < 24 && minute < 60).then_some((hour, minute))
}

/// The words of a command line; a double quotation mark groups words.
pub(crate) fn split_command_line(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut started = false;
    for character in line.chars() {
        match character {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            space if space.is_whitespace() && !quoted => {
                if started {
                    words.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            other => {
                current.push(other);
                started = true;
            }
        }
    }
    if started {
        words.push(current);
    }
    words
}

/// A program path of Windows in the notation of Nurt: `C:\Tools\a.exe` is
/// `C:/Tools/a.exe`; any other word stays as written.
pub(crate) fn windows_program(program: &str) -> String {
    if program.as_bytes().get(1) == Some(&b':') || program.starts_with("\\\\") {
        program.replace('\\', "/")
    } else {
        program.to_owned()
    }
}

/// The values of an argument list: the items of `a, b` or the one value;
/// the items of `(a, b)` written in parentheses.
pub(crate) fn value_items(value: &Value) -> Vec<Value> {
    match &value.kind {
        ValueKind::List(items) => items.clone(),
        ValueKind::Paren(script) => match script.statements.as_slice() {
            [statement] => match &statement.kind {
                StatementKind::Pipeline(pipeline) => match pipeline.elements.as_slice() {
                    [Element::Expression(inner)] => value_items(inner),
                    _ => vec![value.clone()],
                },
                StatementKind::Assign { .. } | StatementKind::AssignMember { .. } => {
                    vec![value.clone()]
                }
            },
            _ => vec![value.clone()],
        },
        _ => vec![value.clone()],
    }
}

/// Translates the value that is set.
pub(crate) fn set_value(value: &SetValue, span: Span) -> Expr {
    match value {
        SetValue::Bool(flag) => Expr::Bool {
            v: *flag,
            span: Some(span),
        },
        SetValue::Int(int) => Expr::Int {
            v: *int,
            span: Some(span),
        },
        SetValue::Duration(millis) => Expr::Dur {
            v: *millis,
            span: Some(span),
        },
        SetValue::Ident(name) => ident(name.clone(), span),
        SetValue::Text(value) => text(value.clone(), span),
        SetValue::Call(function) => Expr::Call {
            function: function.clone(),
            args: Vec::new(),
            names: Vec::new(),
            span: Some(span),
        },
    }
}

/// Pushes a stage; the arguments of a pending `ConvertTo-Json` join it.
pub(crate) fn push_stage(chain: &mut Chain, mut stage: NurtStage) {
    if let Some(args) = chain.merge_next.take() {
        for arg in args {
            let present =
                arg.name.is_some() && stage.args.iter().any(|known| known.name == arg.name);
            if !present {
                stage.args.push(arg);
            }
        }
    }
    chain.push(stage);
}

/// Name of a priority class written as a string, `'High'`, or as a member of
/// the enumeration, `[Diagnostics.ProcessPriorityClass]::High`.
pub(crate) fn priority_class_name(value: &Value) -> Option<String> {
    match &value.kind {
        ValueKind::Member {
            base,
            name,
            args: None,
        } if matches!(base.kind, ValueKind::Type(_)) => Some(name.clone()),
        _ => value.plain_text(),
    }
}

/// Elements of a comma list, or the value itself.
pub(crate) fn list_items(value: &Value) -> Vec<&Value> {
    match &value.kind {
        ValueKind::List(items) => items.iter().collect(),
        _ => vec![value],
    }
}

/// Returns the single expression of the script, if it has one.
pub(crate) fn single_expression(script: &super::super::super::syntax::Script) -> Option<&Value> {
    match script.statements.as_slice() {
        [
            Statement {
                kind: StatementKind::Pipeline(Pipeline { elements, .. }),
                ..
            },
        ] => match elements.as_slice() {
            [Element::Expression(value)] => Some(value),
            _ => None,
        },
        _ => None,
    }
}

/// Returns the single command of the script, if it has one.
pub(crate) fn single_command_of(script: &super::super::super::syntax::Script) -> Option<&Command> {
    match script.statements.as_slice() {
        [
            Statement {
                kind: StatementKind::Pipeline(Pipeline { elements, .. }),
                ..
            },
        ] => match elements.as_slice() {
            [Element::Command(command)] => Some(command),
            _ => None,
        },
        _ => None,
    }
}

/// Whether the variant gives its own Nurt argument to the parameter.
pub(crate) fn renamed_by(variant: &Variant, param: &Param) -> bool {
    variant
        .args
        .iter()
        .any(|(name, _)| param.name.eq_ignore_ascii_case(name))
}

/// Reports whether the value is false.
pub(crate) fn is_false(value: &Value) -> bool {
    matches!(&value.kind, ValueKind::Variable(var) if var.scope.is_none() && var.name.eq_ignore_ascii_case("false"))
}

/// Reports whether the value is a variable.
pub(crate) fn is_variable(value: &Value) -> bool {
    matches!(value.kind, ValueKind::Variable(_))
}

/// A switch of a Windows program, `/s`.
pub(crate) fn is_cmd_switch(written: &str) -> bool {
    written.len() == 2 && written.starts_with('/')
}

/// `$_.Name`.
pub(crate) fn is_item_name(value: &Value) -> bool {
    matches!(
        &value.kind,
        ValueKind::Member { base, name, args: None }
            if matches!(&base.kind, ValueKind::Variable(var) if var.is_pipeline_item()) && name.eq_ignore_ascii_case("Name")
    )
}

/// Whether the variable is a preference variable of PowerShell, which changes
/// the behaviour of every later command and has no counterpart in Nurt.
pub(crate) fn is_preference_variable(name: &str) -> bool {
    PREFERENCE_VARIABLES
        .iter()
        .any(|known| known.eq_ignore_ascii_case(name))
}

/// The let name of a PowerShell variable: lower case, `[a-z][a-z0-9_]*`, and
/// not a word of the language.
pub(crate) fn let_name(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    let mut chars = lower.chars();
    let valid = chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    (valid && !RESERVED_NAMES.contains(&lower.as_str())).then_some(lower)
}

/// The first variant whose conditions hold.
pub(crate) fn select_variant<'t>(
    cmdlet: &'t Cmdlet,
    bound: &Bound<'_>,
    place: Place,
) -> Option<&'t Variant> {
    cmdlet.variants.iter().find(|variant| {
        variant.when.iter().all(|name| bound.has(name))
            && (variant.when_any.is_empty() || variant.when_any.iter().any(|name| bound.has(name)))
            && !variant.unless.iter().any(|name| bound.has(name))
            && variant.when_value.iter().all(|(name, value)| {
                bound
                    .text_of(name)
                    .is_some_and(|written| written.eq_ignore_ascii_case(value))
            })
            && variant.piped.is_none_or(|piped| piped == place.piped)
            && variant
                .continued
                .is_none_or(|continued| continued == place.continued)
            && variant
                .wildcard
                .is_none_or(|wildcard| wildcard == place.wildcard)
            && variant
                .registry
                .is_none_or(|registry| registry == place.registry)
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
