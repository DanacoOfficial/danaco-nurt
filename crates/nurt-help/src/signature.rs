// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-help::signature
// Responsibility:   Text forms of command signatures, written in variant A of the syntax.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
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
/// enumeration.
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
    items.join(ALTERNATIVE_SEPARATOR)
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
mod tests {
    use super::*;
    use nurt_contracts::spec::CatalogFile;

    const FILE: &str = r#"
format = "nurt-catalog/1"
group = "core"
summary = "Core commands."

[[command]]
name = "list"
category = "source"
reversibility = "read"
effect = "read"
implementation = "builtin"
input = ["none"]
output = ["entry"]
summary = "List the entries of a directory."

[[command.param]]
name = "path"
type = "path"
position = 1
required = true
summary = "Directory."

[[command.param]]
name = "type"
type = "enum(file|directory|any)"
default = "any"
values = ["file", "directory", "any"]
summary = "Kind of entry."

[[command.param]]
name = "hidden"
type = "bool"
default = "true"
summary = "Include hidden entries."

[[command.param]]
name = "depth"
type = "int"
summary = "Depth."
"#;

    const FORMS: &str = r#"
format = "nurt-catalog/1"
group = "core"
summary = "Core commands."

[[command]]
name = "read"
category = "source"
reversibility = "read"
effect = "read"
implementation = "builtin"
input = ["none", "entry"]
output = ["entry"]
summary = "Read file content."

[[command.param]]
name = "path"
type = "path"
position = 1
summary = "File."

[[command.param]]
name = "ranges"
type = "list<path>"
position = 2
repeated = true
required = true
summary = "Line ranges."

[[command.form]]
name = "source"
input = ["none"]
positional = ["path", "ranges"]
required = ["path"]
summary = "Read a file."

[[command.form]]
name = "stage"
input = ["entry"]
positional = ["ranges"]
summary = "Read the input files."

[[command]]
name = "push"
category = "change"
reversibility = "irreversible"
effect = "external"
implementation = "builtin"
input = ["none"]
output = ["entry"]
summary = "Push."
"#;

    const SELECTION: &str = r#"
format = "nurt-catalog/1"
group = "git"
summary = "Git."

[[command]]
name = "commit"
category = "change"
reversibility = "reversible"
effect = "local"
implementation = "builtin"
input = ["none"]
output = ["effect"]
summary = "Commit."

[[command.param]]
name = "repo"
type = "path"
position = 1
required = true
summary = "Repository."

[[command.param]]
name = "sign"
type = "bool"
default = "false"
summary = "Sign."

[[command.param]]
name = "message"
type = "text"
required = true
summary = "Message."

[[command.param]]
name = "paths"
type = "list<path>"
exclusive_group = "selection"
summary = "Files."

[[command.param]]
name = "all"
type = "bool"
default = "false"
exclusive_group = "selection"
summary = "Everything."

[[command.param]]
name = "staged"
type = "bool"
default = "false"
exclusive_group = "selection"
summary = "Index."

[[command.param]]
name = "amend"
type = "bool"
default = "false"
summary = "Amend."

[[command]]
name = "run"
category = "run"
reversibility = "irreversible"
effect = "external"
implementation = "builtin"
input = ["none"]
output = ["job"]
summary = "Run."

[[command.param]]
name = "command"
type = "list<text>"
position = 1
summary = "Command."

[[command.param]]
name = "line"
type = "text"
summary = "Line."

[[command.param]]
name = "cwd"
type = "path"
summary = "Directory."

[[command.param]]
name = "stdin"
type = "text"
summary = "Input."

[[command.param]]
name = "background"
type = "bool"
default = "false"
summary = "Background."

[[command.param]]
name = "show"
type = "text"
default = "auto"
summary = "Show."

[[command.param]]
name = "tail"
type = "int"
summary = "Tail."

[[command.param]]
name = "watch"
type = "path"
summary = "Watch."
"#;

    fn selection() -> Vec<StageSpec> {
        let file: CatalogFile = toml::from_str(SELECTION).unwrap();
        file.commands
    }

    fn list() -> StageSpec {
        let file: CatalogFile = toml::from_str(FILE).unwrap();
        file.commands.into_iter().next().unwrap()
    }

    fn with_forms() -> Vec<StageSpec> {
        let file: CatalogFile = toml::from_str(FORMS).unwrap();
        file.commands
    }

    #[test]
    fn required_positional_parameter_is_capitalised_and_marked() {
        let spec = list();
        assert_eq!(positional_label(&spec.params[0], true), "PATH*");
        assert_eq!(positional_label(&spec.params[0], false), "PATH");
    }

    #[test]
    fn enumeration_hint_lists_the_default_first() {
        let spec = list();
        assert_eq!(value_hint(&spec.params[1]), "any|file|directory");
    }

    #[test]
    fn literal_default_and_missing_default_are_shown() {
        let spec = list();
        assert_eq!(named_label(&spec.params[2]), "hidden:true");
        assert_eq!(named_label(&spec.params[3]), "depth:");
    }

    #[test]
    fn compact_signature_limits_the_named_parameters() {
        let spec = list();
        assert_eq!(compact(&spec, 0), "list PATH*");
        assert_eq!(
            compact(&spec, 2),
            "list PATH* type:any|file|directory hidden:true"
        );
    }

    #[test]
    fn short_signature_puts_required_parameters_and_exclusive_groups_first() {
        let specs = selection();
        let names = |count: usize| -> Vec<&str> {
            priority_params(&specs[0]).0[..count]
                .iter()
                .map(|param| param.name.as_str())
                .collect()
        };
        assert_eq!(
            names(5),
            ["message", "paths", "all", "staged", "sign"],
            "required first, then the group, then the rest in catalog order"
        );
        assert_eq!(priority_params(&specs[0]).1, 0);
        assert_eq!(short(&specs[0], 1), "commit REPO* message:* …");
        assert_eq!(
            short(&specs[0], 2),
            "commit REPO* message:* paths: all:false staged:false …",
            "a limit that falls inside a group takes the whole group"
        );
    }

    #[test]
    fn short_signature_never_cuts_an_exclusive_group() {
        let specs = selection();
        for limit in 0..=5 {
            let text = short(&specs[0], limit);
            let shown = ["paths:", "all:", "staged:"]
                .iter()
                .filter(|label| text.contains(**label))
                .count();
            assert!(shown == 0 || shown == 3, "{limit}: {text}");
        }
        assert_eq!(short(&specs[0], 0), "commit REPO* …");
        assert_eq!(
            short(&specs[0], 5),
            "commit REPO* message:* paths: all:false staged:false sign:false …"
        );
        assert_eq!(
            short(&specs[0], usize::MAX),
            "commit REPO* message:* paths: all:false staged:false sign:false amend:false"
        );
    }

    #[test]
    fn short_signature_always_shows_the_key_parameters_of_run() {
        let specs = selection();
        let (ordered, forced) = priority_params(&specs[1]);
        assert_eq!(forced, 4);
        let names: Vec<&str> = ordered.iter().map(|param| param.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "background",
                "show",
                "tail",
                "watch",
                "line",
                "cwd",
                "stdin"
            ]
        );
        assert_eq!(
            short(&specs[1], 0),
            "run COMMAND background:false show:auto tail: watch: …"
        );
        assert!(!short(&specs[1], usize::MAX).ends_with(MORE_MARK));
    }

    #[test]
    fn command_without_forms_has_one_usage() {
        let usages = usages(&list());
        assert_eq!(usages.len(), 1);
        assert_eq!(usages[0].text, "list PATH*");
    }

    #[test]
    fn wrap_breaks_lines_at_the_width() {
        let items: Vec<String> = ["aaaa", "bbbb", "cccc"].map(str::to_owned).to_vec();
        assert_eq!(wrap(&items, "  ", 11), "  aaaa bbbb\n  cccc");
    }

    #[test]
    fn effect_text_states_reversibility() {
        assert_eq!(effect_text(&list()), "reads only");
    }

    #[test]
    fn effect_text_of_a_reading_command_with_a_note_does_not_claim_reads_only() {
        let mut command = list();
        command.reversibility_note = Some("With parameters it changes the settings.".to_owned());
        assert_eq!(
            effect_text(&command),
            "reads by default; With parameters it changes the settings."
        );
        assert!(effect_text_in(&command, Language::Pl).starts_with("domy\u{15b}lnie tylko odczyt"));
    }

    #[test]
    fn effect_text_states_an_external_irreversible_effect() {
        assert_eq!(
            effect_text(&with_forms()[1]),
            "acts outside the local file system; irreversible"
        );
    }

    #[test]
    fn usages_of_a_command_with_forms_name_the_forms_and_the_input_prefix() {
        let specs = with_forms();
        let usages = usages(&specs[0]);
        assert_eq!(usages.len(), 2);
        assert_eq!(usages[0].form, "source");
        assert_eq!(usages[0].text, "read PATH* RANGES…");
        assert_eq!(usages[1].form, "stage");
        assert_eq!(usages[1].text, "… |> read RANGES…");
        assert_eq!(usages[1].summary, "Read the input files.");
    }

    #[test]
    fn repeated_required_positional_parameter_has_both_marks() {
        let specs = with_forms();
        assert_eq!(positional_label(&specs[0].params[1], true), "RANGES…*");
        assert_eq!(compact(&specs[0], 0), "read PATH RANGES…*");
    }

    #[test]
    fn category_names_are_the_names_of_the_catalog() {
        assert_eq!(category_name(Category::Source), "source");
        assert_eq!(category_name(Category::Log), "log");
        assert_eq!(category_name(Category::Help), "help");
    }

    #[test]
    fn wrap_keeps_an_item_longer_than_the_width_on_one_line() {
        let items = vec!["abcdefghijkl".to_owned(), "x".to_owned()];
        assert_eq!(wrap(&items, "", 5), "abcdefghijkl\nx");
        assert_eq!(wrap(&[], "  ", 10), "");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
