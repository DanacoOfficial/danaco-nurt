// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::complete
// Responsibility:   Vocabulary of the interactive session: completion and highlighting of a program line.
// Dependencies:     nurt_core, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Vocabulary of the interactive session: completion and highlighting of a
//! program line.
//!
//! The vocabulary is read from the command catalog of the engine: the names
//! of the commands and the names of their parameters. The functions of this
//! module work on plain text; [`crate::repl`] adapts them to the line editor.

use nurt_core::Engine;
use serde_json::Value as Json;

/// Separator of the stages of a pipeline.
const PIPE: &str = "|>";

/// Words that the interactive session itself understands.
pub const BUILTINS: &[&str] = &[
    "exit",
    "quit",
    "help",
    "jobs",
    "bg",
    "fg",
    "kill",
    "alias",
    "unalias",
    "prompt",
    "edit_mode",
    "bind",
    "source",
    "shell_history",
    "fc",
    "complete",
];

/// A command and the names of its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandInfo {
    /// Name of the command.
    pub name: String,
    /// Names of its parameters, in the order of the catalog.
    pub params: Vec<String>,
}

/// Role of a part of a program line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    /// Name of a known command at the start of a stage.
    Command,
    /// Text in double quotes.
    Text,
    /// The stage separator.
    Pipe,
    /// White space.
    Space,
    /// Any other word.
    Word,
}

/// The stage of a program line that the cursor is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageContext {
    /// Byte offset at which the word under the cursor starts.
    pub start: usize,
    /// The words of the stage before the word under the cursor, the first
    /// word being the command or the program.
    pub words: Vec<String>,
    /// The part of the word under the cursor before the cursor.
    pub prefix: String,
}

/// Reads the stage of `line` that the cursor at byte `pos` is in.
#[must_use]
pub fn stage_context(line: &str, pos: usize) -> StageContext {
    let pos = floor_boundary(line, pos);
    let head = &line[..pos];
    let after_space = head
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(index, c)| index + c.len_utf8());
    let stage_start = head.rfind(PIPE).map_or(0, |index| index + PIPE.len());
    let start = after_space.max(stage_start);
    StageContext {
        start,
        words: head[stage_start..start]
            .split_whitespace()
            .map(str::to_owned)
            .collect(),
        prefix: head[start..].to_owned(),
    }
}

/// Names that complete a program line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Vocabulary {
    commands: Vec<CommandInfo>,
}

/// Collects the names of the parameters of the value.
fn param_names(value: &Json, names: &mut Vec<String>) {
    match value {
        Json::Object(map) => {
            if let Some(Json::Array(params)) = map.get("params") {
                names.extend(
                    params
                        .iter()
                        .filter_map(|param| param.get("name").and_then(Json::as_str))
                        .map(str::to_owned),
                );
            }
            map.iter()
                .filter(|(key, _)| key.as_str() != "params")
                .for_each(|(_, child)| param_names(child, names));
        }
        Json::Array(items) => items.iter().for_each(|item| param_names(item, names)),
        _ => {}
    }
}

/// Collects the commands of the value.
fn collect(value: &Json, commands: &mut Vec<CommandInfo>) {
    match value {
        Json::Object(map) => {
            let described = map.contains_key("params")
                || map.contains_key("forms")
                || map.contains_key("summary");
            match map.get("name").and_then(Json::as_str) {
                Some(name) if described && !commands.iter().any(|known| known.name == name) => {
                    let mut params = Vec::new();
                    param_names(value, &mut params);
                    params.dedup();
                    commands.push(CommandInfo {
                        name: name.to_owned(),
                        params,
                    });
                }
                _ => map.values().for_each(|child| collect(child, commands)),
            }
        }
        Json::Array(items) => items.iter().for_each(|item| collect(item, commands)),
        _ => {}
    }
}

/// Returns the names of the groups of the catalog.
fn group_names(catalog: &Json) -> Vec<String> {
    catalog
        .get("groups")
        .and_then(Json::as_array)
        .map(|groups| {
            groups
                .iter()
                .filter_map(|group| group.get("name").and_then(Json::as_str))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

impl Vocabulary {
    /// Vocabulary from catalog documents: every object with a name and
    /// parameters is a command.
    #[must_use]
    pub fn from_documents(documents: &[Json]) -> Self {
        let mut commands = Vec::new();
        documents
            .iter()
            .for_each(|document| collect(document, &mut commands));
        Self { commands }
    }

    /// Vocabulary of an engine. An engine without a catalog gives an empty
    /// vocabulary.
    #[must_use]
    pub fn from_engine(engine: &Engine) -> Self {
        let Ok(catalog) = engine.catalog() else {
            return Self::default();
        };
        let mut documents = vec![catalog.clone()];
        documents.extend(
            group_names(&catalog)
                .iter()
                .filter_map(|group| engine.describe(group, None).ok()),
        );
        Self::from_documents(&documents)
    }

    /// Whether a stage that starts with `name` is a command of the catalog
    /// or a word of the session, so that its arguments complete from the
    /// catalog and not from the rules of a program.
    #[must_use]
    pub fn owns(&self, name: &str) -> bool {
        self.knows(name) || BUILTINS.contains(&name)
    }

    /// Returns the command with the name.
    fn command(&self, name: &str) -> Option<&CommandInfo> {
        self.commands.iter().find(|command| command.name == name)
    }

    /// Whether `name` is a command of the catalog.
    #[must_use]
    pub fn knows(&self, name: &str) -> bool {
        self.command(name).is_some()
    }

    /// Completions of the word that ends at byte `pos` of `line`.
    ///
    /// Returns the start of that word and the candidates, sorted. The first
    /// word of a stage completes to command names (and, at the start of the
    /// line, to the words of the session); a later word completes to the
    /// parameters of the command, written with a trailing colon.
    #[must_use]
    pub fn complete(&self, line: &str, pos: usize) -> (usize, Vec<String>) {
        let pos = floor_boundary(line, pos);
        let head = &line[..pos];
        let after_space = head
            .char_indices()
            .rev()
            .find(|(_, c)| c.is_whitespace())
            .map_or(0, |(index, c)| index + c.len_utf8());
        let stage_start = head.rfind(PIPE).map_or(0, |index| index + PIPE.len());
        let start = after_space.max(stage_start);
        let prefix = &head[start..];
        let stage = head[stage_start..start]
            .split_whitespace()
            .collect::<Vec<_>>();
        let mut found: Vec<String> = match stage.first() {
            None => {
                let builtins = if stage_start == 0 { BUILTINS } else { &[] };
                self.commands
                    .iter()
                    .map(|command| command.name.as_str())
                    .chain(builtins.iter().copied())
                    .filter(|name| name.starts_with(prefix))
                    .map(str::to_owned)
                    .collect()
            }
            Some(name) => self
                .command(name)
                .map(|command| {
                    command
                        .params
                        .iter()
                        .map(|param| format!("{param}:"))
                        .filter(|param| param.starts_with(prefix))
                        .collect()
                })
                .unwrap_or_default(),
        };
        found.sort();
        found.dedup();
        (start, found)
    }

    /// Splits `line` into parts with their roles; the parts together are the
    /// line.
    #[must_use]
    pub fn tokens(&self, line: &str) -> Vec<(TokenKind, String)> {
        let mut tokens: Vec<(TokenKind, String)> = Vec::new();
        let mut at_stage_start = true;
        let mut rest = line;
        while let Some(first) = rest.chars().next() {
            let length = if first.is_whitespace() {
                run_length(rest, char::is_whitespace)
            } else if first == '"' {
                string_length(rest)
            } else if rest.starts_with(PIPE) {
                PIPE.len()
            } else {
                run_length(rest, |c| !c.is_whitespace() && c != '"')
                    .min(rest.find(PIPE).unwrap_or(rest.len()).max(first.len_utf8()))
            };
            let (part, tail) = rest.split_at(length);
            let kind = if first.is_whitespace() {
                TokenKind::Space
            } else if first == '"' {
                at_stage_start = false;
                TokenKind::Text
            } else if part == PIPE {
                at_stage_start = true;
                TokenKind::Pipe
            } else if at_stage_start && self.knows(part) {
                at_stage_start = false;
                TokenKind::Command
            } else {
                at_stage_start = false;
                TokenKind::Word
            };
            tokens.push((kind, part.to_owned()));
            rest = tail;
        }
        tokens
    }
}

/// Returns the nearest character boundary at or before the position.
fn floor_boundary(text: &str, pos: usize) -> usize {
    let mut pos = pos.min(text.len());
    while !text.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}

/// Returns the length of the leading run of accepted characters.
fn run_length(text: &str, accept: impl Fn(char) -> bool) -> usize {
    text.char_indices()
        .find(|(_, c)| !accept(*c))
        .map_or(text.len(), |(index, _)| index)
}

/// Length of the text literal at the start of `text`, including both quotes;
/// an unterminated literal runs to the end.
fn string_length(text: &str) -> usize {
    let mut escaped = false;
    for (index, c) in text.char_indices().skip(1) {
        match c {
            '\\' if !escaped => escaped = true,
            '"' if !escaped => return index + 1,
            _ => escaped = false,
        }
    }
    text.len()
}

#[cfg(test)]
#[path = "tests/complete.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
