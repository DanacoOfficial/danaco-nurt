// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::shell
// Responsibility:   State of the interactive shell: aliases, functions, history, prompt, edit mode and key bindings.
// Dependencies:     alias, command, compat, completion, fish, functions, history, keys, posix, prompt, scan, startup, trust
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! State of the interactive shell.
//!
//! [`ShellState`] holds what a person configures in an interactive session and
//! in the startup files: aliases, functions, the history of the lines, the
//! format of the prompt, the edit mode and the key bindings. It does not run
//! programs: [`ShellState::execute`] applies a word of the shell
//! ([`command::Command`]) and tells the session what is left to do.

pub mod alias;
pub mod command;
pub mod compat;
pub mod completion;
pub mod fish;
pub mod functions;
pub mod history;
pub mod keys;
pub mod persist;
pub mod posix;
pub mod prompt;
pub mod scan;
pub mod startup;
pub mod trust;

use std::collections::BTreeMap;

use alias::Aliases;
use command::{BindCommand, Command, CompleteCommand, FcArgs, PromptCommand};
use functions::Functions;
use history::History;
use keys::{Bindings, EditMode};

/// Where the left prompt comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptSource {
    /// The default prompt: the name of the program and the base directory.
    Default,
    /// A format of [`prompt`].
    Format(String),
    /// The function `prompt` of the session.
    Function,
}

/// The settings of the line editor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditorSettings {
    /// The edit mode.
    pub mode: EditMode,
    /// The key bindings.
    pub bindings: Bindings,
}

/// What a word of the shell leaves to the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// Nothing more.
    Done,
    /// Text to write to the output.
    Text(String),
    /// A message for the error output; the word failed.
    Failed(String),
    /// Run the lines of the file.
    Source(String),
    /// Edit, list or run lines of the history.
    Fc(FcArgs),
    /// Declare, import, list or remove rules of the completion.
    Complete(CompleteCommand),
}

/// The configurable state of an interactive session.
#[derive(Debug, Clone, Default)]
pub struct ShellState {
    /// The aliases.
    pub aliases: Aliases,
    /// The functions of the startup files.
    pub functions: Functions,
    /// The lines of the session.
    pub history: History,
    /// The rules of the completion of the arguments of other programs,
    /// shared with the line editor.
    pub completion: completion::Shared,
    /// The variables set by `export`, which the programs that the session
    /// starts without the engine receive.
    pub env: BTreeMap<String, String>,
    bindings: Bindings,
    mode: EditMode,
    left: Option<String>,
    right: Option<String>,
    configured_prompt: Option<String>,
    function_disabled: bool,
    editor_changed: bool,
}

impl ShellState {
    /// Creates a state without aliases, functions and history.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the format of the left prompt that the configuration gives
    /// (`session.prompt`); `prompt "…"` and the function `prompt` replace it,
    /// `prompt default` returns to it. A format that is not valid is left out.
    pub fn set_configured_prompt(&mut self, format: Option<&str>) {
        self.configured_prompt = format
            .filter(|format| prompt::validate(format).is_ok())
            .map(str::to_owned);
    }

    /// The settings of the line editor.
    #[must_use]
    pub fn editor_settings(&self) -> EditorSettings {
        EditorSettings {
            mode: self.mode,
            bindings: self.bindings.clone(),
        }
    }

    /// Whether the settings of the line editor changed since the last call;
    /// the call clears the mark.
    pub fn take_editor_change(&mut self) -> bool {
        std::mem::take(&mut self.editor_changed)
    }

    /// Where the left prompt comes from.
    #[must_use]
    pub fn prompt_source(&self) -> PromptSource {
        match &self.left {
            Some(format) => PromptSource::Format(format.clone()),
            None if self.functions.contains("prompt") && !self.function_disabled => {
                PromptSource::Function
            }
            None => match &self.configured_prompt {
                Some(format) => PromptSource::Format(format.clone()),
                None => PromptSource::Default,
            },
        }
    }

    /// The format of the right prompt.
    #[must_use]
    pub fn right_format(&self) -> Option<&str> {
        self.right.as_deref()
    }

    /// Applies a word of the shell.
    pub fn execute(&mut self, command: Command) -> Reply {
        match command {
            Command::AliasList => text_or_done(self.aliases.listing()),
            Command::AliasShow(name) => match self.aliases.get(&name) {
                Some(text) => Reply::Text(format!("alias {name} = {}", scan::quote(text))),
                None => Reply::Failed(format!("alias: `{name}` is not defined")),
            },
            Command::AliasSet { name, text } => self.set_alias(&name, &text),
            Command::Unalias(names) => self.remove_aliases(&names),
            Command::UnaliasAll => {
                self.aliases.clear();
                Reply::Done
            }
            Command::Prompt(prompt) => self.apply_prompt(prompt),
            Command::EditMode(None) => Reply::Text(self.mode.name().to_owned()),
            Command::EditMode(Some(name)) => self.set_mode(&name),
            Command::Bind(bind) => self.apply_bind(bind),
            Command::Source(path) => Reply::Source(path),
            Command::History(count) => text_or_done(self.history.listing(count)),
            Command::Fc(args) => Reply::Fc(args),
            Command::Complete(command) => Reply::Complete(command),
            Command::Export(pairs) => {
                self.env.extend(pairs);
                Reply::Done
            }
            Command::ExportList => text_or_done(
                self.env
                    .iter()
                    .map(|(name, value)| format!("export {name}={}", scan::quote(value)))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            Command::Unset(names) => {
                for name in &names {
                    self.env.remove(name);
                }
                Reply::Done
            }
        }
    }

    /// The state that outlives one call, with `base` as the base directory.
    #[must_use]
    pub fn snapshot(&self, base: Option<String>) -> persist::Saved {
        persist::Saved {
            base,
            env: self.env.clone(),
            aliases: self
                .aliases
                .names()
                .filter_map(|name| {
                    self.aliases
                        .get(name)
                        .map(|text| (name.to_owned(), text.to_owned()))
                })
                .collect(),
            functions: self.functions.texts().map(str::to_owned).collect(),
        }
    }

    /// Takes the aliases, the functions and the variables of a saved state;
    /// a definition that is no longer valid is left out.
    pub fn restore(&mut self, saved: &persist::Saved) {
        self.env.clone_from(&saved.env);
        for (name, text) in &saved.aliases {
            self.aliases.define(name, text).ok();
        }
        for text in &saved.functions {
            self.functions.define(text).ok();
        }
    }

    /// Defines the alias and returns the reply.
    fn set_alias(&mut self, name: &str, text: &str) -> Reply {
        match self.aliases.define(name, text) {
            Ok(()) => Reply::Done,
            Err(problem) => Reply::Failed(format!("alias: {problem}")),
        }
    }

    /// Removes the aliases and returns the reply.
    fn remove_aliases(&mut self, names: &[String]) -> Reply {
        let missing: Vec<&str> = names
            .iter()
            .filter(|name| !self.aliases.remove(name))
            .map(String::as_str)
            .collect();
        if missing.is_empty() {
            Reply::Done
        } else {
            Reply::Failed(format!("unalias: not defined: {}", missing.join(", ")))
        }
    }

    /// Applies the prompt command and returns the reply.
    fn apply_prompt(&mut self, command: PromptCommand) -> Reply {
        match command {
            PromptCommand::Show => Reply::Text(self.prompt_listing()),
            PromptCommand::Left(format) => self.checked(&format, |state| {
                state.left = Some(format.clone());
            }),
            PromptCommand::Right(format) => self.checked(&format, |state| {
                state.right = Some(format.clone());
            }),
            PromptCommand::RightOff => {
                self.right = None;
                Reply::Done
            }
            PromptCommand::Function => {
                if !self.functions.contains("prompt") {
                    return Reply::Failed(
                        "prompt: the function `prompt` is not defined; write `define prompt() { … }`"
                            .to_owned(),
                    );
                }
                self.left = None;
                self.function_disabled = false;
                Reply::Done
            }
            PromptCommand::Reset => {
                self.left = None;
                self.function_disabled = true;
                Reply::Done
            }
        }
    }

    /// Checks the prompt format and stores it.
    fn checked(&mut self, format: &str, store: impl FnOnce(&mut Self)) -> Reply {
        match prompt::validate(format) {
            Ok(()) => {
                store(self);
                Reply::Done
            }
            Err(problem) => Reply::Failed(format!("prompt: {problem}")),
        }
    }

    /// Returns the text that lists the prompts.
    fn prompt_listing(&self) -> String {
        let left = match self.prompt_source() {
            PromptSource::Default => "prompt default".to_owned(),
            PromptSource::Function => "prompt function".to_owned(),
            PromptSource::Format(format) => format!("prompt {}", scan::quote(&format)),
        };
        match &self.right {
            Some(format) => format!("{left}\nprompt right {}", scan::quote(format)),
            None => left,
        }
    }

    /// Sets the edit mode with the name.
    fn set_mode(&mut self, name: &str) -> Reply {
        match EditMode::parse(name) {
            Ok(mode) => {
                self.mode = mode;
                self.editor_changed = true;
                Reply::Done
            }
            Err(problem) => Reply::Failed(format!("edit_mode: {problem}")),
        }
    }

    /// Applies the bind command and returns the reply.
    fn apply_bind(&mut self, command: BindCommand) -> Reply {
        match command {
            BindCommand::List => {
                let listing = self.bindings.listing();
                if listing.is_empty() {
                    let names: Vec<&str> = keys::ACTIONS.iter().map(|(name, _)| *name).collect();
                    Reply::Text(format!("no bindings; actions: {}", names.join(", ")))
                } else {
                    Reply::Text(listing)
                }
            }
            BindCommand::Set {
                key,
                action,
                normal,
            } => {
                if normal && self.mode != EditMode::Vi {
                    return Reply::Failed(
                        "bind: `normal` is the state of the vi mode; run `edit_mode vi` first"
                            .to_owned(),
                    );
                }
                match self.bindings.bind(&key, &action, normal) {
                    Ok(()) => {
                        self.editor_changed = true;
                        Reply::Done
                    }
                    Err(problem) => Reply::Failed(format!("bind: {problem}")),
                }
            }
        }
    }
}

/// Returns the done reply for an empty text or the text reply.
fn text_or_done(text: String) -> Reply {
    if text.is_empty() {
        Reply::Done
    } else {
        Reply::Text(text)
    }
}

#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
