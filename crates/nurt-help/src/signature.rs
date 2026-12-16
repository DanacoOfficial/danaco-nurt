// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-help::signature
// Responsibility:   Text forms of command signatures, written in variant A of the syntax.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Text forms of command signatures, written in variant A of the syntax.
//!
//! Every signature shown by `help`, in the description layers and in the
//! reference is produced here from the catalog, so that names, positions,
//! defaults and enumeration values cannot drift from the catalog.

use nurt_contracts::envelope::Language;
use nurt_contracts::kinds::{Category, EffectKind, Reversibility};
use nurt_contracts::spec::{IoSpec, ParamSpec, ParamType, StageSpec};

/// Separator of the alternatives of a value hint.
const ALTERNATIVE_SEPARATOR: &str = "|";

/// Marker of a required parameter.
const REQUIRED_MARK: char = '*';

/// Marker of a repeated positional parameter.
const REPEATED_MARK: char = '…';

/// Longest signature that an error gives with the defaults and the values of
/// the named parameters. A longer one is given with their names alone, so
/// that the error stays within the first part of a response.
pub const USAGE_CHARS: usize = 300;

/// Label of a positional parameter: the name in capitals, followed by `*`
/// when required and by `…` when the parameter collects a list.
#[must_use]
pub fn positional_label(param: &ParamSpec, required: bool) -> String {
    let mut label = param.name.to_ascii_uppercase();
    if param.repeated {
        label.push(REPEATED_MARK);
    }
    if required {
        label.push(REQUIRED_MARK);
    }
    label
}

/// The values a named parameter accepts: the default first, then the other
/// enumeration values, or the literal default when the type is not an
/// enumeration. An enumeration without a default is written in parentheses,
/// `(list|add|unstage)`, so that its first value is not read as a default.
#[must_use]
pub fn value_hint(param: &ParamSpec) -> String {
    let default = param.default.as_ref().map(|value| value.as_str().trim());
    if param.values.is_empty() {
        return default.map(compact_literal).unwrap_or_default();
    }
    if matches!(param.ty, ParamType::List(_)) {
        return format!("[{}]", param.values.join(ALTERNATIVE_SEPARATOR));
    }
    let mut items: Vec<&str> = Vec::with_capacity(param.values.len() + 1);
    if let Some(default) = default {
        items.push(default);
    }
    items.extend(
        param
            .values
            .iter()
            .map(String::as_str)
            .filter(|value| Some(*value) != default),
    );
    let joined = items.join(ALTERNATIVE_SEPARATOR);
    if default.is_some() {
        joined
    } else {
        format!("({joined})")
    }
}

/// A list or map literal without the spaces after its separators, so that
/// it stays one word of a signature.
fn compact_literal(literal: &str) -> String {
    if literal.starts_with(['[', '{']) {
        literal.split_whitespace().collect()
    } else {
        literal.to_owned()
    }
}

/// Label of a named parameter: `name:value-hint`, followed by `*` when
/// required.
#[must_use]
pub fn named_label(param: &ParamSpec) -> String {
    let mut label = format!("{}:{}", param.name, value_hint(param));
    if param.required {
        label.push(REQUIRED_MARK);
    }
    label
}

/// Named parameters of a command in catalog order.
pub fn named_params(spec: &StageSpec) -> impl Iterator<Item = &ParamSpec> {
    spec.params.iter().filter(|param| !param.is_positional())
}

/// Compact signature: the command name, the positional parameters and at
/// most `named_limit` named parameters.
#[must_use]
pub fn compact(spec: &StageSpec, named_limit: usize) -> String {
    let mut parts = vec![spec.name.clone()];
    parts.extend(
        spec.positional()
            .into_iter()
            .map(|param| positional_label(param, param.required)),
    );
    parts.extend(named_params(spec).take(named_limit).map(named_label));
    parts.join(" ")
}

/// Marker at the end of a short signature that leaves out named parameters.
pub const MORE_MARK: &str = "…";

/// Named parameters of a command that a short signature always shows,
/// because a call that leaves them out is not what the command is for.
const KEY_PARAMS: &[(&str, &[&str])] = &[
    ("run", &["background", "show", "tail", "watch"]),
    ("git.commit", &["message", "paths", "all", "staged"]),
];

/// Named parameters of a command in the order a short signature shows them,
/// with the number of those it always shows.
///
/// The order is: the key parameters of the command (the first `forced`),
/// the required parameters, the members of each exclusive group, one group
/// after the other, and the rest in catalog order.
#[must_use]
pub fn priority_params(spec: &StageSpec) -> (Vec<&ParamSpec>, usize) {
    fn is_used(used: &[bool], index: usize) -> bool {
        used.get(index).copied().unwrap_or(false)
    }
    /// Marks the slot at the index as used.
    fn mark_used(used: &mut [bool], index: usize) {
        if let Some(slot) = used.get_mut(index) {
            *slot = true;
        }
    }
    let named: Vec<&ParamSpec> = named_params(spec).collect();
    let mut order: Vec<usize> = Vec::with_capacity(named.len());
    let mut used = vec![false; named.len()];
    let keys = KEY_PARAMS
        .iter()
        .find(|(command, _)| *command == spec.name)
        .map_or(&[][..], |(_, keys)| *keys);
    for key in keys {
        if let Some(index) = named.iter().position(|param| param.name == *key) {
            order.push(index);
            mark_used(&mut used, index);
        }
    }
    let forced = order.len();
    for (index, param) in named.iter().enumerate() {
        if !is_used(&used, index) && param.required && param.exclusive_group.is_none() {
            order.push(index);
            mark_used(&mut used, index);
        }
    }
    for (index, param) in named.iter().enumerate() {
        let Some(group) = param.exclusive_group.as_deref() else {
            continue;
        };
        if is_used(&used, index) {
            continue;
        }
        for (member, other) in named.iter().enumerate() {
            if !is_used(&used, member) && other.exclusive_group.as_deref() == Some(group) {
                order.push(member);
                mark_used(&mut used, member);
            }
        }
    }
    for (index, taken) in used.iter().enumerate() {
        if !taken {
            order.push(index);
        }
    }
    (
        order
            .into_iter()
            .filter_map(|index| named.get(index).copied())
            .collect(),
        forced,
    )
}

/// Short signature: the command name, the positional parameters and the
/// named parameters in the order of [`priority_params`]. It shows at least
/// `named_limit` of them and every key parameter, never cuts an exclusive
/// group, and ends with [`MORE_MARK`] when it leaves a parameter out.
#[must_use]
pub fn short(spec: &StageSpec, named_limit: usize) -> String {
    let (ordered, forced) = priority_params(spec);
    let mut shown = named_limit.max(forced).min(ordered.len());
    while shown > 0 && shown < ordered.len() {
        match (
            ordered
                .get(shown - 1)
                .and_then(|param| param.exclusive_group.as_deref()),
            ordered
                .get(shown)
                .and_then(|param| param.exclusive_group.as_deref()),
        ) {
            (Some(last), Some(next)) if last == next => shown += 1,
            _ => break,
        }
    }
    let mut parts = vec![spec.name.clone()];
    parts.extend(
        spec.positional()
            .into_iter()
            .map(|param| positional_label(param, param.required)),
    );
    parts.extend(ordered.iter().take(shown).map(|param| named_label(param)));
    if shown < ordered.len() {
        parts.push(MORE_MARK.to_owned());
    }
    parts.join(" ")
}

/// Signature of a command for an error about the form of its call: the
/// compact signature with every named parameter and its default or values
/// when that has at most [`USAGE_CHARS`] characters, else the command name,
/// the positional parameters and the names of the named parameters.
#[must_use]
pub fn usage(spec: &StageSpec) -> String {
    let whole = compact(spec, usize::MAX);
    if whole.chars().count() <= USAGE_CHARS {
        return whole;
    }
    let mut parts = vec![spec.name.clone()];
    parts.extend(
        spec.positional()
            .into_iter()
            .map(|param| positional_label(param, param.required)),
    );
    parts.extend(named_params(spec).map(|param| {
        let mut label = format!("{}:", param.name);
        if param.required {
            label.push(REQUIRED_MARK);
        }
        label
    }));
    parts.join(" ")
}

/// Usage line of one form of a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Usage {
    /// Name of the form, empty for a command without forms.
    pub form: String,
    /// Usage text: the stage prefix `… |> ` for a form that needs input, the
    /// command name and the positional parameters.
    pub text: String,
    /// One-sentence description of the form.
    pub summary: String,
}

/// Usage lines of a command, one per form.
#[must_use]
pub fn usages(spec: &StageSpec) -> Vec<Usage> {
    if spec.forms.is_empty() {
        let mut parts = vec![spec.name.clone()];
        parts.extend(
            spec.positional()
                .into_iter()
                .map(|param| positional_label(param, param.required)),
        );
        return vec![Usage {
            form: String::new(),
            text: parts.join(" "),
            summary: spec.summary.clone(),
        }];
    }
    spec.forms
        .iter()
        .map(|form| {
            let prefix = if form.input.iter().all(IoSpec::is_none) {
                ""
            } else {
                "… |> "
            };
            let mut parts = vec![spec.name.clone()];
            for name in &form.positional {
                if let Some(param) = spec.param(name) {
                    let required = form.required.contains(name);
                    parts.push(positional_label(param, required));
                }
            }
            Usage {
                form: form.name.clone(),
                text: format!("{prefix}{}", parts.join(" ")),
                summary: form.summary.clone(),
            }
        })
        .collect()
}

/// Record kinds of an input or output list, separated by ` | `.
#[must_use]
pub fn io_text(kinds: &[IoSpec]) -> String {
    kinds
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Name of a category as written in the catalog.
#[must_use]
pub const fn category_name(category: Category) -> &'static str {
    match category {
        Category::Source => "source",
        Category::Transform => "transform",
        Category::Check => "check",
        Category::Change => "change",
        Category::Run => "run",
        Category::System => "system",
        Category::Log => "log",
        Category::Help => "help",
    }
}

/// One-sentence statement of the effect and the reversibility of a command.
#[must_use]
pub fn effect_text(spec: &StageSpec) -> String {
    effect_text_in(spec, Language::En)
}

/// One-sentence statement of the effect and the reversibility of a command
/// in a language.
#[must_use]
pub fn effect_text_in(spec: &StageSpec, language: Language) -> String {
    let polish = language == Language::Pl;
    let noted = spec.effect == EffectKind::Read && spec.reversibility_note.is_some();
    let effect = match (spec.effect, polish) {
        (EffectKind::Read, false) if noted => "reads by default",
        (EffectKind::Read, true) if noted => "domyślnie tylko odczyt",
        (EffectKind::Read, false) => "reads only",
        (EffectKind::Read, true) => "tylko odczyt",
        (EffectKind::Local, false) => "changes local files",
        (EffectKind::Local, true) => "zmienia pliki lokalne",
        (EffectKind::External, false) => "acts outside the local file system",
        (EffectKind::External, true) => "działa poza lokalnym systemem plików",
        (EffectKind::Process, false) => "runs a program",
        (EffectKind::Process, true) => "uruchamia program",
    };
    let reversibility = match (spec.reversibility, polish) {
        (Reversibility::Read, _) => "",
        (Reversibility::Reversible, false) => "; reversible",
        (Reversibility::Reversible, true) => "; odwracalne",
        (Reversibility::ReversibleIfPreserved, false) => {
            "; reversible when the content is preserved"
        }
        (Reversibility::ReversibleIfPreserved, true) => "; odwracalne, gdy zawartość zachowano",
        (Reversibility::Irreversible, false) => "; irreversible",
        (Reversibility::Irreversible, true) => "; nieodwracalne",
    };
    match spec.reversibility_note.as_deref().filter(|_| noted) {
        Some(note) => format!("{effect}{reversibility}; {}", note.trim()),
        None => format!("{effect}{reversibility}"),
    }
}

/// Joins items into lines of at most `width` characters, each line starting
/// with `indent`.
#[must_use]
pub fn wrap(items: &[String], indent: &str, width: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::from(indent);
    let mut empty = true;
    for item in items {
        if !empty && line.chars().count() + 1 + item.chars().count() > width {
            lines.push(std::mem::replace(&mut line, String::from(indent)));
            empty = true;
        }
        if !empty {
            line.push(' ');
        }
        line.push_str(item);
        empty = false;
    }
    if !empty {
        lines.push(line);
    }
    lines.join("\n")
}

#[cfg(test)]
#[path = "tests/signature.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
