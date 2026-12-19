// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-help::help
// Responsibility:   The `help` topics: overview, command, group, error code, guide, syntax, corrections and search.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `help` topics: overview, command, group, error code, guide, syntax,
//! corrections and search.
//!
//! Help is generated from the catalog and the documentation. No command
//! requires it to be read before it runs.

use nurt_contracts::envelope::Language;
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::spec::{CORE_GROUP, StageSpec};
use serde_json::{Value, json};

use crate::catalog::Catalog;
use crate::describe::{self, Layer, Length};
use crate::docs::{CommandPage, Guide};
pub use crate::errors::help_reference;
use crate::errors::{error_note_in, notes_in};
use crate::lookup;
use crate::signature::{self, named_label, named_params, positional_label, value_hint};
use crate::summaries;
use crate::text::{self, Labels};
use crate::variant::{self, Variant};

/// Number of examples shown when the call gives none.
pub const DEFAULT_EXAMPLES: usize = 3;

/// Width at which lists of parameters are wrapped.
const WRAP_WIDTH: usize = 96;

/// Largest number of results of one kind in a search.
const MAX_SEARCH_RESULTS: usize = 8;

/// Score of a search word equal to a name.
const SCORE_NAME_EQUAL: u32 = 6;
/// Score of a search word contained in a name.
const SCORE_NAME_PART: u32 = 3;
/// Score of a search word contained in a summary or a description.
const SCORE_TEXT_PART: u32 = 2;
/// Score of a search word contained in a parameter name.
const SCORE_PARAM_PART: u32 = 1;

/// Shortest search word that is looked up.
const MIN_SEARCH_WORD: usize = 2;

/// Names of the `help` parameters that select a subject.
const SUBJECT_PARAMS: [&str; 4] = ["topic", "group", "skill", "search"];

/// Format of the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum HelpFormat {
    /// Plain UTF-8 text.
    #[default]
    Text,
    /// A JSON document for tools.
    Json,
}

/// Kind of a help topic, the value of the parameter `kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TopicKind {
    /// A command.
    Command,
    /// A group of commands.
    Group,
    /// An error code.
    Error,
    /// A guide.
    Skill,
    /// The grammar and the literals.
    Syntax,
    /// The correction rules.
    Corrections,
}

impl TopicKind {
    /// Every kind, in the order of the catalog enumeration.
    pub const ALL: [TopicKind; 6] = [
        Self::Command,
        Self::Group,
        Self::Error,
        Self::Skill,
        Self::Syntax,
        Self::Corrections,
    ];

    /// The name of the kind as written in a program.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Group => "group",
            Self::Error => "error",
            Self::Skill => "skill",
            Self::Syntax => "syntax",
            Self::Corrections => "corrections",
        }
    }

    /// The kind with the given name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

/// Question put to `help`.
///
/// One of `topic`, `group`, `skill` and `search` is given at the latest; none
/// asks for the overview. `kind` is `None` when the call did not give it:
/// the topic is then looked up among commands, error codes, the topics
/// `syntax` and `corrections`, groups and guides, in this order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpQuery {
    /// Command, group, error code, guide, `syntax` or `corrections`.
    pub topic: Option<String>,
    /// Kind of the topic, when stated.
    pub kind: Option<TopicKind>,
    /// Group to describe.
    pub group: Option<String>,
    /// Guide to show.
    pub skill: Option<String>,
    /// Words to look up.
    pub search: Option<String>,
    /// Number of examples of a command.
    pub examples: usize,
    /// Format of the answer.
    pub format: HelpFormat,
    /// Language of the fixed texts.
    pub language: Language,
    /// Syntax variant of the programs in examples.
    pub variant: Variant,
}

impl Default for HelpQuery {
    /// Creates the query without any subject.
    fn default() -> Self {
        Self {
            topic: None,
            kind: None,
            group: None,
            skill: None,
            search: None,
            examples: DEFAULT_EXAMPLES,
            format: HelpFormat::Text,
            language: Language::En,
            variant: Variant::A,
        }
    }
}

impl HelpQuery {
    /// Question for the overview.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Question about a topic.
    #[must_use]
    pub fn topic(topic: impl Into<String>) -> Self {
        Self {
            topic: Some(topic.into()),
            ..Self::default()
        }
    }

    /// States the kind of the topic.
    #[must_use]
    pub fn with_kind(mut self, kind: TopicKind) -> Self {
        self.kind = Some(kind);
        self
    }

    /// Sets the number of examples.
    #[must_use]
    pub fn with_examples(mut self, examples: usize) -> Self {
        self.examples = examples;
        self
    }

    /// Sets the format of the answer.
    #[must_use]
    pub fn with_format(mut self, format: HelpFormat) -> Self {
        self.format = format;
        self
    }

    /// Sets the language of the fixed texts.
    #[must_use]
    pub fn with_language(mut self, language: Language) -> Self {
        self.language = language;
        self
    }

    /// Sets the syntax variant of the programs in examples.
    #[must_use]
    pub fn with_variant(mut self, variant: Variant) -> Self {
        self.variant = variant;
        self
    }

    /// Returns the names of the subjects given in the query.
    fn subjects(&self) -> Vec<&'static str> {
        let given = [
            self.topic.is_some(),
            self.group.is_some(),
            self.skill.is_some(),
            self.search.is_some(),
        ];
        SUBJECT_PARAMS
            .into_iter()
            .zip(given)
            .filter(|(_, given)| *given)
            .map(|(name, _)| name)
            .collect()
    }
}

/// Answer of `help`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpText {
    /// Format of the body.
    pub format: HelpFormat,
    /// Text or the serialized JSON document.
    pub body: String,
}

enum Subject<'a> {
    Overview,
    Command(&'a StageSpec),
    Group(&'a str),
    Error(ErrorCode),
    Skill(&'a Guide),
    Syntax,
    Corrections,
    Commands,
    Part(&'static str),
    Search(&'a str),
}

/// Name of the topic that lists every command of every group.
pub const COMMANDS_TOPIC: &str = "commands";

/// Answers a help question.
///
/// One answer is written in one language. With [`Language::Pl`] every topic
/// is answered in Polish throughout: the overview, the syntax, the
/// corrections, the parts of the syntax, a command, a group, the list of
/// commands, a guide (its Polish translation), an error code (its Polish
/// meaning and fix) and the search results (Polish summaries and
/// descriptions). The names of commands, parameters and values, the codes and
/// the example programs stay English.
///
/// # Errors
///
/// Fails with `E_UNKNOWN_NAME` and the nearest names in `expected` when the
/// topic does not exist, and with `E_PARAM_CONFLICT` when more than one of
/// `topic`, `group`, `skill` and `search` is given.
///
/// # Examples
///
/// ```no_run
/// use nurt_help::catalog::Catalog;
/// use nurt_help::help::{render, HelpQuery};
///
/// fn show(catalog: &Catalog) -> Result<(), nurt_contracts::error::Error> {
///     let answer = render(&HelpQuery::topic("replace"), catalog)?;
///     assert!(answer.body.starts_with("replace"));
///     Ok(())
/// }
/// ```
/// The example shows the use of `render`.
pub fn render(query: &HelpQuery, catalog: &Catalog) -> Result<HelpText, Error> {
    let subject = subject(query, catalog)?;
    let language = query.language;
    let labels = text::labels(language);
    let (text, document) = match subject {
        Subject::Overview => overview(catalog, language, query.variant, labels)?,
        Subject::Command(spec) => command(
            catalog,
            spec,
            Rendering {
                examples: query.examples,
                variant: query.variant,
                language,
            },
            labels,
        )?,
        Subject::Group(name) => group(catalog, name, language, query.variant)?,
        Subject::Error(code) => error_topic(code, labels, language),
        Subject::Skill(guide) => skill(catalog, guide, query.variant, language)?,
        Subject::Syntax => plain("syntax", "syntax", text::syntax(language).join("\n")),
        Subject::Corrections => plain(
            "corrections",
            "corrections",
            text::corrections(language).join("\n"),
        ),
        Subject::Commands => command_list(catalog, labels, language),
        Subject::Part(name) => plain(
            "topic",
            name,
            text::part_topic(name, language)
                .unwrap_or_default()
                .join("\n"),
        ),
        Subject::Search(words) => search(catalog, words, labels, language),
    };
    let body = match query.format {
        HelpFormat::Text => text,
        HelpFormat::Json => serde_json::to_string(&document).unwrap_or_default(),
    };
    Ok(HelpText {
        format: query.format,
        body,
    })
}

/// Resolves the subject of the query.
fn subject<'a>(query: &'a HelpQuery, catalog: &'a Catalog) -> Result<Subject<'a>, Error> {
    let given = query.subjects();
    if given.len() > 1 {
        return Err(Error::new(
            ErrorCode::ParamConflict,
            format!("give only one of {}", SUBJECT_PARAMS.join(", ")),
        )
        .with_expected(json!(SUBJECT_PARAMS)));
    }
    if let Some(words) = &query.search {
        return Ok(Subject::Search(words));
    }
    if let Some(name) = &query.group {
        return named_group(catalog, name);
    }
    if let Some(name) = &query.skill {
        return named_guide(catalog, name);
    }
    let Some(topic) = &query.topic else {
        return Ok(Subject::Overview);
    };
    match query.kind {
        Some(TopicKind::Command) => named_command(catalog, topic),
        Some(TopicKind::Group) => named_group(catalog, topic),
        Some(TopicKind::Error) => named_error(topic),
        Some(TopicKind::Skill) => named_guide(catalog, topic),
        Some(TopicKind::Syntax) => named_syntax(topic),
        Some(TopicKind::Corrections) => named_corrections(topic),
        None => detect(catalog, topic),
    }
}

/// Answer for `kind: syntax`: the whole syntax for an empty topic or the
/// topic `syntax`, or the part that a part topic names. Any other name is an
/// unknown topic instead of being ignored.
fn named_syntax<'a>(topic: &str) -> Result<Subject<'a>, Error> {
    if topic.is_empty() || topic == "syntax" {
        return Ok(Subject::Syntax);
    }
    if let Some(name) = text::PART_TOPICS.into_iter().find(|name| *name == topic) {
        return Ok(Subject::Part(name));
    }
    let names: Vec<String> = ["syntax"]
        .into_iter()
        .chain(text::PART_TOPICS)
        .map(str::to_owned)
        .collect();
    Err(lookup::unknown("syntax topic", topic, &names))
}

/// Answer for `kind: corrections`: the corrections topic for an empty topic
/// or the topic `corrections`; any other name is an unknown topic.
fn named_corrections<'a>(topic: &str) -> Result<Subject<'a>, Error> {
    if topic.is_empty() || topic == "corrections" {
        return Ok(Subject::Corrections);
    }
    Err(lookup::unknown(
        "corrections topic",
        topic,
        &["corrections".to_owned()],
    ))
}

/// Returns the command with the name as the subject.
fn named_command<'a>(catalog: &'a Catalog, name: &str) -> Result<Subject<'a>, Error> {
    catalog.command(name).map(Subject::Command).ok_or_else(|| {
        let names: Vec<String> = catalog.commands().map(|c| c.name.clone()).collect();
        lookup::unknown("command", name, &names)
    })
}

/// Returns the group with the name as the subject.
fn named_group<'a>(catalog: &'a Catalog, name: &str) -> Result<Subject<'a>, Error> {
    catalog
        .group(name)
        .map(|file| Subject::Group(file.group.as_str()))
        .ok_or_else(|| lookup::unknown("group", name, &group_names(catalog)))
}

/// Returns the guide with the name as the subject.
fn named_guide<'a>(catalog: &'a Catalog, name: &str) -> Result<Subject<'a>, Error> {
    catalog
        .docs()
        .guide(name)
        .map(Subject::Skill)
        .ok_or_else(|| {
            let names: Vec<String> = catalog.docs().guides().map(|g| g.name.clone()).collect();
            lookup::unknown("guide", name, &names)
        })
}

/// Returns the error code with the name as the subject.
fn named_error<'a>(name: &str) -> Result<Subject<'a>, Error> {
    name.parse::<ErrorCode>().map(Subject::Error).map_err(|_| {
        let names: Vec<String> = ErrorCode::ALL
            .iter()
            .map(|c| c.as_str().to_owned())
            .collect();
        lookup::unknown("error code", name, &names)
    })
}

/// Returns the names of the groups of the catalog.
fn group_names(catalog: &Catalog) -> Vec<String> {
    catalog.groups().map(|file| file.group.clone()).collect()
}

/// Detects what the topic names and returns it as the subject.
fn detect<'a>(catalog: &'a Catalog, topic: &str) -> Result<Subject<'a>, Error> {
    if let Some(spec) = catalog.command(topic) {
        return Ok(Subject::Command(spec));
    }
    if let Ok(code) = topic.parse::<ErrorCode>() {
        return Ok(Subject::Error(code));
    }
    match topic {
        "syntax" => return Ok(Subject::Syntax),
        "corrections" => return Ok(Subject::Corrections),
        COMMANDS_TOPIC => return Ok(Subject::Commands),
        _ => {}
    }
    if let Some(name) = text::PART_TOPICS.into_iter().find(|name| *name == topic) {
        return Ok(Subject::Part(name));
    }
    if let Some(file) = catalog.group(topic) {
        return Ok(Subject::Group(file.group.as_str()));
    }
    if let Some(guide) = catalog.docs().guide(topic) {
        return Ok(Subject::Skill(guide));
    }
    let names: Vec<String> = if topic.starts_with("E_") {
        ErrorCode::ALL
            .iter()
            .map(|c| c.as_str().to_owned())
            .collect()
    } else {
        let mut names: Vec<String> = catalog.commands().map(|c| c.name.clone()).collect();
        names.extend(group_names(catalog));
        names.extend(catalog.docs().guides().map(|g| g.name.clone()));
        names.extend(
            ["syntax", "corrections", COMMANDS_TOPIC]
                .into_iter()
                .chain(text::PART_TOPICS)
                .map(str::to_owned),
        );
        names
    };
    Err(lookup::unknown("help topic", topic, &names))
}

/// Builds the plain text answer and its document.
fn plain(kind: &str, name: &str, text: String) -> (String, Value) {
    let document = json!({ "kind": kind, "name": name, "text": text });
    (text, document)
}

/// The topic `commands`: every command of the catalog under its group, with
/// its summary.
fn command_list(catalog: &Catalog, labels: &Labels, language: Language) -> (String, Value) {
    let mut lines = vec![labels.command_list.to_owned()];
    let mut groups = Vec::new();
    for file in catalog.groups() {
        lines.push(format!("{} ({})", file.group, file.commands.len()));
        lines.extend(file.commands.iter().map(|command| {
            format!(
                "  {} — {}",
                command.name,
                catalog.summary(command, language)
            )
        }));
        let commands: Vec<Value> = file
            .commands
            .iter()
            .map(|command| {
                json!({ "name": command.name, "summary": catalog.summary(command, language) })
            })
            .collect();
        groups.push(json!({ "name": file.group, "commands": commands }));
    }
    let document = json!({
        "kind": COMMANDS_TOPIC,
        "name": COMMANDS_TOPIC,
        "count": catalog.command_count(),
        "groups": groups,
    });
    (lines.join("\n"), document)
}

/// Returns the names of the core commands.
fn core_names(catalog: &Catalog) -> Vec<&str> {
    catalog
        .core_commands()
        .iter()
        .map(|command| command.name.as_str())
        .collect()
}

/// Indentation of a program in the introduction of the overview.
const INTRO_PROGRAM_INDENT: &str = "  ";

/// Builds the overview of the catalog.
fn overview(
    catalog: &Catalog,
    language: Language,
    variant: Variant,
    labels: &Labels,
) -> Result<(String, Value), Error> {
    let first = text::first_line_in(language);
    let commands = core_names(catalog);
    let groups: Vec<&str> = catalog
        .groups()
        .map(|file| file.group.as_str())
        .filter(|name| *name != CORE_GROUP)
        .collect();
    let guides: Vec<&str> = catalog
        .docs()
        .guides()
        .map(|guide| guide.name.as_str())
        .collect();
    let mut lines = vec![first.clone(), String::new()];
    for line in labels.intro {
        match line.strip_prefix(INTRO_PROGRAM_INDENT) {
            Some(program) => {
                let shown = variant::convert_program(catalog, program, variant)?;
                let breaks = format!("\n{INTRO_PROGRAM_INDENT}");
                lines.push(format!(
                    "{INTRO_PROGRAM_INDENT}{}",
                    shown.replace('\n', &breaks)
                ));
            }
            None => lines.push((*line).to_owned()),
        }
    }
    lines.push(String::new());
    lines.push(format!("{} {}", labels.commands, commands.join(" ")));
    lines.push(format!("{} {}", labels.groups, groups.join(" ")));
    if !guides.is_empty() {
        lines.push(format!("{} {}", labels.guides, guides.join(" ")));
    }
    lines.push(format!("{} {}", labels.topics, labels.topic_names));
    lines.push(String::new());
    lines.extend(labels.closing.iter().map(|line| (*line).to_owned()));
    let document = json!({
        "title": first,
        "language": language.as_str(),
        "commands": commands,
        "groups": groups,
        "guides": guides,
        "topics": ["syntax", "corrections", COMMANDS_TOPIC],
    });
    Ok((lines.join("\n"), document))
}

/// Returns the items that describe the parameters of the command.
fn parameter_items(spec: &StageSpec) -> Vec<String> {
    let positional = spec.positional().into_iter().filter_map(|param| {
        let hint = value_hint(param);
        (!hint.is_empty()).then(|| format!("{}:{hint}", positional_label(param, false)))
    });
    positional
        .chain(named_params(spec).map(named_label))
        .collect()
}

/// How the page of a command is written: how many examples it shows, in which
/// syntax variant and in which language.
#[derive(Debug, Clone, Copy)]
struct Rendering {
    examples: usize,
    variant: Variant,
    language: Language,
}

/// Usage lines of a command with the summaries of the command and of its
/// forms in a language.
fn usages_in(catalog: &Catalog, spec: &StageSpec, language: Language) -> Vec<signature::Usage> {
    let mut usages = signature::usages(spec);
    for usage in &mut usages {
        let summary = if usage.form.is_empty() {
            catalog.summary(spec, language)
        } else {
            summaries::form(&spec.name, &usage.form, &usage.summary, language)
        };
        usage.summary = summary.to_owned();
    }
    usages
}

/// Codes of the errors that a command page lists, with their meanings: those
/// of the Polish translation of the page for Polish, when it lists any, and
/// those of the page otherwise.
fn page_errors<'a>(
    catalog: &'a Catalog,
    command: &str,
    language: Language,
) -> Vec<(&'a str, &'a str)> {
    let polish = catalog
        .docs()
        .polish_page(command)
        .filter(|page| language == Language::Pl && !page.errors.is_empty());
    polish
        .or_else(|| catalog.docs().page(command))
        .map(|page| {
            page.errors
                .iter()
                .map(|note| (note.code.as_str(), note.meaning.as_str()))
                .collect()
        })
        .unwrap_or_default()
}

/// Usage lines of a command: the usage text alone for a command without forms, otherwise with the summary of the form.
fn usage_lines(usages: &[signature::Usage]) -> Vec<String> {
    usages
        .iter()
        .map(|usage| {
            if usage.form.is_empty() {
                format!("  {}", usage.text)
            } else {
                format!("  {}  — {}", usage.text, usage.summary)
            }
        })
        .collect()
}

/// The line of the parameters of a command, wrapped to the width of the page; `None` for a command without parameters.
fn parameters_line(spec: &StageSpec, labels: &Labels) -> Option<String> {
    let items = parameter_items(spec);
    if items.is_empty() {
        return None;
    }
    let prefix = format!("  {} ", labels.params);
    let indent = " ".repeat(prefix.chars().count());
    let wrapped = signature::wrap(&items, &indent, WRAP_WIDTH);
    Some(format!("{prefix}{}", wrapped.trim_start()))
}

/// The programs of the first `examples` examples of a page, converted to the syntax `variant`.
///
/// # Errors
///
/// Returns an error when an example cannot be converted.
fn shown_examples(
    catalog: &Catalog,
    page: Option<&CommandPage>,
    examples: usize,
    variant: Variant,
) -> Result<Vec<String>, Error> {
    let shown = page
        .map(|page| {
            page.examples
                .iter()
                .take(examples)
                .map(|example| variant::convert_program(catalog, &example.program, variant))
                .collect::<Result<Vec<String>, _>>()
        })
        .transpose()?;
    Ok(shown.unwrap_or_default())
}

/// Builds the text answer for a command.
fn command(
    catalog: &Catalog,
    spec: &StageSpec,
    rendering: Rendering,
    labels: &Labels,
) -> Result<(String, Value), Error> {
    let Rendering {
        examples,
        variant,
        language,
    } = rendering;
    let page = catalog.docs().page(&spec.name);
    let usages = usages_in(catalog, spec, language);
    let mut lines = vec![format!(
        "{} — {}",
        spec.name,
        catalog.summary(spec, language)
    )];
    lines.extend(usage_lines(&usages));
    lines.extend(parameters_line(spec, labels));
    lines.push(format!(
        "  {} {}   {} {}",
        labels.input,
        signature::io_text(&spec.input),
        labels.output,
        signature::io_text(&spec.output)
    ));
    lines.push(format!(
        "  {} {}",
        labels.effect,
        signature::effect_text_in(spec, language)
    ));
    let shown = shown_examples(catalog, page, examples, variant)?;
    if !shown.is_empty() {
        lines.push(labels.examples.to_owned());
        for program in &shown {
            lines.push(format!("  {}", program.replace('\n', "\n  ")));
        }
    }
    let errors = page_errors(catalog, &spec.name, language);
    if !errors.is_empty() {
        let items: Vec<String> = errors
            .iter()
            .map(|(code, meaning)| format!("{code} ({meaning})"))
            .collect();
        lines.push(format!("{} {}", labels.errors, items.join(" · ")));
    }
    let related: Vec<&str> = page
        .map(|page| page.related.iter().map(String::as_str).collect())
        .unwrap_or_default();
    if !related.is_empty() {
        lines.push(format!("{} {}", labels.related, related.join(", ")));
    }
    let document = command_document(catalog, spec, rendering, &usages, &shown, &errors, &related);
    Ok((lines.join("\n"), document))
}

/// Description of a parameter in a language: the description of the Polish
/// translation of the page for Polish when the page has a row for the
/// parameter, and the summary of the catalog otherwise.
fn param_summary<'a>(
    catalog: &'a Catalog,
    command: &str,
    param: &'a nurt_contracts::spec::ParamSpec,
    language: Language,
) -> &'a str {
    if language != Language::Pl {
        return &param.summary;
    }
    catalog
        .docs()
        .polish_page(command)
        .and_then(|page| page.parameters.iter().find(|row| row.name == param.name))
        .map_or(param.summary.as_str(), |row| row.description.as_str())
}

/// Builds the document answer for a command.
fn command_document(
    catalog: &Catalog,
    spec: &StageSpec,
    rendering: Rendering,
    usages: &[signature::Usage],
    examples: &[String],
    errors: &[(&str, &str)],
    related: &[&str],
) -> Value {
    let language = rendering.language;
    let params: Vec<Value> = spec
        .params
        .iter()
        .map(|param| {
            json!({
                "name": param.name,
                "type": param.ty.to_string(),
                "position": param.position,
                "required": param.required,
                "default": param.default.as_ref().map(|value| value.as_str().to_owned()),
                "values": param.values,
                "summary": param_summary(catalog, &spec.name, param, language),
            })
        })
        .collect();
    json!({
        "command": spec.name,
        "group": spec.group,
        "summary": catalog.summary(spec, language),
        "usage": usages.iter().map(|usage| usage.text.clone()).collect::<Vec<_>>(),
        "params": params,
        "input": spec.input.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "output": spec.output.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "effect": signature::effect_text_in(spec, language),
        "examples": examples,
        "errors": errors
            .iter()
            .map(|(code, meaning)| json!({ "code": code, "meaning": meaning }))
            .collect::<Vec<_>>(),
        "related": related,
    })
}

/// Builds the answer for a group.
fn group(
    catalog: &Catalog,
    name: &str,
    language: Language,
    variant: Variant,
) -> Result<(String, Value), Error> {
    let description = describe::layer_in_variant(
        catalog,
        Layer::Group,
        name,
        language,
        Length::Default,
        variant,
    )?;
    let commands: Vec<Value> = catalog
        .group(name)
        .map(|file| {
            file.commands
                .iter()
                .map(|command| {
                    json!({ "name": command.name, "summary": catalog.summary(command, language) })
                })
                .collect()
        })
        .unwrap_or_default();
    let document = json!({
        "kind": "group",
        "name": name,
        "commands": commands,
        "text": description.text,
    });
    Ok((description.text, document))
}

/// Builds the answer for a guide.
fn skill(
    catalog: &Catalog,
    guide: &Guide,
    variant: Variant,
    language: Language,
) -> Result<(String, Value), Error> {
    let guide = catalog
        .docs()
        .guide_in(&guide.name, language)
        .unwrap_or(guide);
    let text = variant::convert_fenced(catalog, &guide.render(), variant)?;
    let document = json!({
        "kind": "skill",
        "language": language.as_str(),
        "name": guide.name,
        "description": guide.description,
        "commands": guide.commands,
        "text": text,
    });
    Ok((text, document))
}

/// Builds the answer for an error code.
fn error_topic(code: ErrorCode, labels: &Labels, language: Language) -> (String, Value) {
    let note = error_note_in(code, language);
    let meaning = note.map_or("", |note| note.meaning);
    let fix = note.map_or("", |note| note.fix);
    let stages: Vec<String> = code
        .stages()
        .iter()
        .map(|stage| format!("{} {}", stage.as_str(), stage.name()))
        .collect();
    let text = format!(
        "{code} — {meaning}\n{} {}\n{} {fix}",
        labels.stage,
        stages.join(" · "),
        labels.fix
    );
    let document = json!({
        "kind": "error",
        "language": language.as_str(),
        "code": code.as_str(),
        "meaning": meaning,
        "stages": code
            .stages()
            .iter()
            .map(|stage| json!({ "number": stage.as_str(), "name": stage.name() }))
            .collect::<Vec<_>>(),
        "fix": fix,
    });
    (text, document)
}

/// Splits the text into the words used in a search.
fn search_words(text: &str) -> Vec<String> {
    text.split(|ch: char| !ch.is_alphanumeric() && ch != '_')
        .filter(|word| word.chars().count() >= MIN_SEARCH_WORD)
        .map(str::to_lowercase)
        .collect()
}

/// The stem of a word of the search: a word of at least six letters without
/// its last three letters, but never shorter than five, so that the forms of
/// an inflected word (`uprawnień`, `uprawnienia`, `zmiana`, `zmiany`) match
/// one another; a shorter word is its own stem.
fn search_stem(word: &str) -> &str {
    let letters = word.chars().count();
    if letters < 6 {
        return word;
    }
    let keep = (letters - 3).max(5);
    word.char_indices()
        .nth(keep)
        .map_or(word, |(end, _)| &word[..end])
}

/// Scores the text against the words of the search; a word matches the text
/// also by its stem ([`search_stem`]).
fn score_text(words: &[String], name: &str, text: &str) -> u32 {
    let name = name.to_lowercase();
    let text = text.to_lowercase();
    words
        .iter()
        .map(|word| {
            let on_name = if name == *word {
                SCORE_NAME_EQUAL
            } else if name.contains(word.as_str()) {
                SCORE_NAME_PART
            } else {
                0
            };
            on_name
                + if text.contains(word.as_str()) || text.contains(search_stem(word)) {
                    SCORE_TEXT_PART
                } else {
                    0
                }
        })
        .sum()
}

/// Scores the command against the words of the search.
fn score_command(words: &[String], spec: &StageSpec, summary: &str) -> u32 {
    let params: u32 = spec
        .params
        .iter()
        .map(|param| {
            words
                .iter()
                .filter(|word| param.name.contains(word.as_str()))
                .map(|_| SCORE_PARAM_PART)
                .sum::<u32>()
        })
        .sum();
    score_text(words, &spec.name, summary) + params
}

/// Items with a positive score, best first, ties in alphabetical order.
fn ranked(mut scored: Vec<(u32, String, String)>) -> Vec<(String, String)> {
    scored.retain(|(score, _, _)| *score > 0);
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored
        .into_iter()
        .take(MAX_SEARCH_RESULTS)
        .map(|(_, name, text)| (name, text))
        .collect()
}

/// The commands that match the search `words`, best first, with their summaries.
fn ranked_commands(
    catalog: &Catalog,
    words: &[String],
    language: Language,
) -> Vec<(String, String)> {
    ranked(
        catalog
            .commands()
            .map(|spec| {
                (
                    score_command(words, spec, catalog.summary(spec, language)),
                    spec.name.clone(),
                    catalog.summary(spec, language).to_owned(),
                )
            })
            .collect(),
    )
}

/// The error codes whose notes match the search `words`, best first, with their meanings.
fn ranked_errors(words: &[String], language: Language) -> Vec<(String, String)> {
    ranked(
        notes_in(language)
            .iter()
            .map(|note| {
                let code = note.code.as_str();
                (
                    score_text(words, code, note.meaning),
                    code.to_owned(),
                    note.meaning.to_owned(),
                )
            })
            .collect(),
    )
}

/// The guides that match the search `words`, best first, with their descriptions.
fn ranked_guides(catalog: &Catalog, words: &[String], language: Language) -> Vec<(String, String)> {
    ranked(
        catalog
            .docs()
            .guides()
            .filter_map(|guide| catalog.docs().guide_in(&guide.name, language))
            .map(|guide| {
                let text = format!("{} {}", guide.description, guide.commands.join(" "));
                (
                    score_text(words, &guide.name, &text),
                    guide.name.clone(),
                    guide.description.clone(),
                )
            })
            .collect(),
    )
}

/// Answers `help search: TEXT`: the commands, the error codes and the guides that match the words of the query, as the text lines and as the document of the result.
fn search(catalog: &Catalog, query: &str, labels: &Labels, language: Language) -> (String, Value) {
    let words = search_words(query);
    let commands = ranked_commands(catalog, &words, language);
    let errors = ranked_errors(&words, language);
    let guides = ranked_guides(catalog, &words, language);
    let mut lines = vec![format!("{} {query}", labels.search_for)];
    let sections = [
        (labels.commands, &commands),
        (labels.errors, &errors),
        (labels.guides, &guides),
    ];
    for (label, items) in sections {
        if items.is_empty() {
            continue;
        }
        lines.push(label.to_owned());
        lines.extend(
            items
                .iter()
                .map(|(name, text)| format!("  {name} — {text}")),
        );
    }
    if commands.is_empty() && errors.is_empty() && guides.is_empty() {
        lines.push(labels.no_matches.to_owned());
    }
    let listing = |items: &[(String, String)]| -> Vec<Value> {
        items
            .iter()
            .map(|(name, text)| json!({ "name": name, "summary": text }))
            .collect()
    };
    let document = json!({
        "language": language.as_str(),
        "search": query,
        "commands": listing(&commands),
        "errors": listing(&errors),
        "guides": listing(&guides),
    });
    (lines.join("\n"), document)
}

/// Note shown after the result of a command whose group is not loaded:
/// `note: group documents is described by: help group: documents`.
///
/// Returns `None` for a command of the core group, of a loaded group or
/// unknown to the catalog.
#[must_use]
pub fn group_note(catalog: &Catalog, command: &str, loaded_groups: &[&str]) -> Option<String> {
    let spec = catalog.command(command)?;
    let group = spec.group.as_str();
    if group == CORE_GROUP || loaded_groups.contains(&group) {
        return None;
    }
    Some(format!(
        "note: group {group} is described by: help group: {group}"
    ))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
