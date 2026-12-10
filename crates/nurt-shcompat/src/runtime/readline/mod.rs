// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::readline
// Responsibility:   The configuration of the line editor: key maps, variables and the init file.
// Dependencies:     completion, inputrc, keys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The configuration of the line editor as `bind` and the init file
//! (`~/.inputrc`) see it: the key maps, the variables, the macros and the
//! shell commands bound to keys.

pub(crate) mod editor;
pub(crate) mod inputrc;
pub(crate) mod keys;

use super::completion::names::readline_functions;
use super::shell::Shell;

/// The default bindings of the emacs map: lines `"keys": function`.
const EMACS_DATA: &str = include_str!("data/emacs.txt");
/// The default bindings of the vi insertion map.
const VI_INSERT_DATA: &str = include_str!("data/vi-insert.txt");
/// The default bindings of the vi command map.
const VI_COMMAND_DATA: &str = include_str!("data/vi-command.txt");
/// The default variables: lines `set name value`.
const VARIABLE_DATA: &str = include_str!("data/variables.txt");

/// What a key sequence does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action {
    /// A function of the line editor.
    Function(String),
    /// A macro: the keys that the sequence types.
    Macro(Vec<u8>),
    /// A shell command that `bind -x` bound.
    Command(String),
}

/// A key map: the sequences in the order of their key codes.
#[derive(Debug, Clone, Default)]
pub(crate) struct KeyMap {
    entries: Vec<(Vec<u8>, Action)>,
}

impl KeyMap {
    /// Binds a key sequence, in place of an earlier binding.
    pub(crate) fn bind(&mut self, keys: Vec<u8>, action: Action) {
        match self
            .entries
            .binary_search_by(|(existing, _)| existing.cmp(&keys))
        {
            Ok(index) => {
                if let Some(entry) = self.entries.get_mut(index) {
                    entry.1 = action;
                }
            }
            Err(index) => self.entries.insert(index, (keys, action)),
        }
    }

    /// Removes the binding of a key sequence; returns whether there was one.
    pub(crate) fn unbind(&mut self, keys: &[u8]) -> bool {
        match self
            .entries
            .binary_search_by(|(existing, _)| existing.as_slice().cmp(keys))
        {
            Ok(index) => {
                self.entries.remove(index);
                true
            }
            Err(_) => false,
        }
    }

    /// Returns the sequences bound to a function; the two names of the function
    /// that inserts the last argument count as the same function, as they do in
    /// the function table of the readline library.
    pub(crate) fn keys_of(&self, function: &str) -> Vec<&[u8]> {
        /// Returns the canonical name of the command of the line editor.
        fn alias(name: &str) -> &str {
            match name {
                "insert-last-argument" => "yank-last-arg",
                other => other,
            }
        }
        self.entries
            .iter()
            .filter(|(_, action)| matches!(action, Action::Function(name) if alias(name) == alias(function)))
            .map(|(keys, _)| keys.as_slice())
            .collect()
    }

    /// Returns the action of a key sequence.
    pub(crate) fn action_of(&self, keys: &[u8]) -> Option<&Action> {
        self.entries
            .binary_search_by(|(existing, _)| existing.as_slice().cmp(keys))
            .ok()
            .and_then(|index| self.entries.get(index))
            .map(|entry| &entry.1)
    }

    /// Returns all entries.
    pub(crate) fn entries(&self) -> &[(Vec<u8>, Action)] {
        &self.entries
    }

    /// Reads the lines `"keys": function` of a data file.
    fn from_data(text: &str) -> Self {
        let mut map = Self::default();
        for line in text.lines() {
            let Some(rest) = line.strip_prefix('"') else {
                continue;
            };
            let Some((keys, function)) = rest.split_once("\": ") else {
                continue;
            };
            map.bind(keys::translate(keys), Action::Function(function.to_owned()));
        }
        map
    }
}

/// The names of the key maps and what they stand for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MapId {
    /// The whole emacs map.
    Emacs,
    /// The part of the emacs map that follows the escape character.
    EmacsMeta,
    /// The part of the emacs map that follows `\C-x`.
    EmacsCtlx,
    /// The vi insertion map.
    ViInsert,
    /// The vi command map.
    ViCommand,
}

impl MapId {
    /// Returns the map of a name that `bind -m` takes.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "emacs" | "emacs-standard" => Self::Emacs,
            "emacs-meta" => Self::EmacsMeta,
            "emacs-ctlx" => Self::EmacsCtlx,
            "vi" | "vi-move" | "vi-command" => Self::ViCommand,
            "vi-insert" => Self::ViInsert,
            _ => return None,
        })
    }

    /// Returns the keys that lead into the map from its parent map.
    pub(crate) fn prefix(self) -> &'static [u8] {
        match self {
            Self::EmacsMeta => &[27],
            Self::EmacsCtlx => &[24],
            _ => &[],
        }
    }
}

/// The configuration of the line editor.
#[derive(Debug, Clone)]
pub(crate) struct Readline {
    emacs: KeyMap,
    vi_insert: KeyMap,
    vi_command: KeyMap,
    /// The variables in the order in which `bind -v` lists them.
    variables: Vec<(String, String)>,
}

impl Default for Readline {
    /// Returns the default variables of the line editor.
    fn default() -> Self {
        let variables = VARIABLE_DATA
            .lines()
            .filter_map(|line| line.strip_prefix("set "))
            .filter_map(|rest| rest.split_once(' '))
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect();
        Self {
            emacs: KeyMap::from_data(EMACS_DATA),
            vi_insert: KeyMap::from_data(VI_INSERT_DATA),
            vi_command: KeyMap::from_data(VI_COMMAND_DATA),
            variables,
        }
    }
}

/// The variables whose value is on or off.
const BOOLEAN_VARIABLES: &[&str] = &[
    "bind-tty-special-chars",
    "blink-matching-paren",
    "byte-oriented",
    "colored-completion-prefix",
    "colored-stats",
    "completion-ignore-case",
    "completion-map-case",
    "convert-meta",
    "disable-completion",
    "echo-control-characters",
    "enable-active-region",
    "enable-bracketed-paste",
    "enable-keypad",
    "enable-meta-key",
    "expand-tilde",
    "force-meta-prefix",
    "history-preserve-point",
    "horizontal-scroll-mode",
    "input-meta",
    "mark-directories",
    "mark-modified-lines",
    "mark-symlinked-directories",
    "match-hidden-files",
    "menu-complete-display-prefix",
    "meta-flag",
    "output-meta",
    "page-completions",
    "prefer-visible-bell",
    "print-completions-horizontally",
    "revert-all-at-newline",
    "search-ignore-case",
    "show-all-if-ambiguous",
    "show-all-if-unmodified",
    "show-mode-in-prompt",
    "skip-completed-text",
    "visible-stats",
];

impl Readline {
    /// Returns the map for reading.
    pub(crate) fn map(&self, id: MapId) -> KeyMap {
        match id {
            MapId::Emacs => self.emacs.clone(),
            MapId::ViInsert => self.vi_insert.clone(),
            MapId::ViCommand => self.vi_command.clone(),
            MapId::EmacsMeta | MapId::EmacsCtlx => {
                let prefix = id.prefix();
                let mut map = KeyMap::default();
                for (keys, action) in self.emacs.entries() {
                    if let Some(rest) = keys.strip_prefix(prefix)
                        && !rest.is_empty()
                    {
                        map.bind(rest.to_vec(), action.clone());
                    }
                }
                map
            }
        }
    }

    /// Binds a sequence in a map.
    pub(crate) fn bind(&mut self, id: MapId, keys: &[u8], action: Action) {
        let mut full = id.prefix().to_vec();
        full.extend_from_slice(keys);
        match id {
            MapId::Emacs | MapId::EmacsMeta | MapId::EmacsCtlx => self.emacs.bind(full, action),
            MapId::ViInsert => self.vi_insert.bind(full, action),
            MapId::ViCommand => self.vi_command.bind(full, action),
        }
    }

    /// Removes a binding; returns whether there was one.
    pub(crate) fn unbind(&mut self, id: MapId, keys: &[u8]) -> bool {
        let mut full = id.prefix().to_vec();
        full.extend_from_slice(keys);
        match id {
            MapId::Emacs | MapId::EmacsMeta | MapId::EmacsCtlx => self.emacs.unbind(&full),
            MapId::ViInsert => self.vi_insert.unbind(&full),
            MapId::ViCommand => self.vi_command.unbind(&full),
        }
    }

    /// Removes all bindings of a function in a map; returns whether there were any.
    pub(crate) fn unbind_function(&mut self, id: MapId, function: &str) -> bool {
        let keys: Vec<Vec<u8>> = self
            .map(id)
            .keys_of(function)
            .into_iter()
            .map(<[u8]>::to_vec)
            .collect();
        let found = !keys.is_empty();
        for sequence in keys {
            self.unbind(id, &sequence);
        }
        found
    }

    /// Returns the value of a variable.
    pub(crate) fn variable(&self, name: &str) -> Option<&str> {
        self.variables
            .iter()
            .find(|(existing, _)| existing == name)
            .map(|(_, value)| value.as_str())
    }

    /// Returns the variables in order.
    pub(crate) fn variables(&self) -> &[(String, String)] {
        &self.variables
    }

    /// Sets a variable the way the init file does. Returns the message of the
    /// failure, as readline words it.
    pub(crate) fn set_variable(&mut self, name: &str, value: &str) -> Result<(), String> {
        if !self.variables.iter().any(|(existing, _)| existing == name) {
            return Err(format!("{name}: unknown variable name"));
        }
        let stored = if BOOLEAN_VARIABLES.contains(&name) {
            if value.is_empty() || value.eq_ignore_ascii_case("on") || value == "1" {
                "on".to_owned()
            } else {
                "off".to_owned()
            }
        } else {
            match name {
                "bell-style" => match value.to_ascii_lowercase().as_str() {
                    style @ ("none" | "visible" | "audible") => style.to_owned(),
                    _ => return Err(format!("{name}: could not set value to `{value}'")),
                },
                "editing-mode" => match value.to_ascii_lowercase().as_str() {
                    "vi" => {
                        self.store("keymap", "vi-insert");
                        "vi".to_owned()
                    }
                    "emacs" => {
                        self.store("keymap", "emacs");
                        "emacs".to_owned()
                    }
                    _ => return Err(format!("{name}: could not set value to `{value}'")),
                },
                "keymap" => {
                    if MapId::from_name(value).is_none() {
                        return Err(format!("{name}: could not set value to `{value}'"));
                    }
                    // The name of a map is the first name that the table has for it.
                    match value {
                        "emacs-standard" => "emacs",
                        "vi-move" | "vi-command" => "vi",
                        other => other,
                    }
                    .to_owned()
                }
                "completion-display-width"
                | "completion-prefix-display-length"
                | "completion-query-items"
                | "history-size"
                | "keyseq-timeout" => leading_integer(value).to_string(),
                _ => value.to_owned(),
            }
        };
        self.store(name, &stored);
        Ok(())
    }

    /// Stores a value without a check.
    fn store(&mut self, name: &str, value: &str) {
        if let Some(entry) = self
            .variables
            .iter_mut()
            .find(|(existing, _)| existing == name)
        {
            entry.1 = value.to_owned();
        }
    }

    /// Returns the map that the editing mode and the variable `keymap` select.
    pub(crate) fn current_map(&self) -> MapId {
        MapId::from_name(self.variable("keymap").unwrap_or("emacs")).unwrap_or(MapId::Emacs)
    }

    /// Returns whether the editing mode is vi.
    pub(crate) fn vi_mode(&self) -> bool {
        self.variable("editing-mode") == Some("vi")
    }

    /// Prints what `bind -p` prints for a map.
    pub(crate) fn print_functions(&self, id: MapId) -> String {
        let map = self.map(id);
        let mut out = String::from("\n");
        for name in readline_functions() {
            let keys = map.keys_of(name);
            if keys.is_empty() {
                out.push_str(&format!("# {name} (not bound)\n"));
            }
            for sequence in keys {
                out.push_str(&format!("\"{}\": {name}\n", keys::untranslate(sequence)));
            }
        }
        out
    }

    /// Prints what `bind -P` prints for a map.
    pub(crate) fn print_function_summary(&self, id: MapId) -> String {
        let map = self.map(id);
        let mut out = String::from("\n");
        for name in readline_functions() {
            out.push_str(&describe_function(&map, name, "can be found on"));
            out.push('\n');
        }
        out
    }

    /// Prints what `bind -s` prints for a map.
    pub(crate) fn print_macros(&self, id: MapId) -> String {
        let mut out = String::new();
        for (sequence, action) in self.map(id).entries() {
            if let Action::Macro(text) = action {
                out.push_str(&format!(
                    "\"{}\": \"{}\"\n",
                    keys::untranslate(sequence),
                    keys::untranslate(text)
                ));
            }
        }
        out
    }

    /// Prints what `bind -S` prints for a map.
    pub(crate) fn print_macro_summary(&self, id: MapId) -> String {
        let mut out = String::new();
        for (sequence, action) in self.map(id).entries() {
            if let Action::Macro(text) = action {
                out.push_str(&format!(
                    "{} outputs {}\n",
                    keys::untranslate(sequence),
                    keys::untranslate(text)
                ));
            }
        }
        out
    }

    /// Prints what `bind -X` prints for a map.
    pub(crate) fn print_commands(&self, id: MapId) -> String {
        let mut out = String::new();
        for (sequence, action) in self.map(id).entries() {
            if let Action::Command(command) = action {
                let escaped = command.replace('\\', "\\\\").replace('"', "\\\"");
                out.push_str(&format!(
                    "\"{}\" \"{escaped}\"\n",
                    keys::untranslate(sequence)
                ));
            }
        }
        out
    }
}

/// Reads the init file of the line editor once: the file that `INPUTRC` names,
/// else `~/.inputrc`, else `/etc/inputrc`.
pub(crate) fn initialize(shell: &mut Shell) {
    if shell.readline_ready {
        return;
    }
    shell.readline_ready = true;
    let path = match shell
        .state
        .vars
        .get_scalar("INPUTRC")
        .filter(|value| !value.is_empty())
    {
        Some(path) => path,
        None => {
            let home = shell.state.vars.get_scalar("HOME").unwrap_or_default();
            let personal = format!("{home}/.inputrc");
            if std::path::Path::new(&personal).is_file() {
                personal
            } else if std::path::Path::new("/etc/inputrc").is_file() {
                "/etc/inputrc".to_owned()
            } else {
                return;
            }
        }
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    let context = inputrc::Context {
        term: shell.state.vars.get_scalar("TERM").unwrap_or_default(),
    };
    let errors = inputrc::apply_text(
        &mut shell.readline,
        &text,
        &context,
        &|included| std::fs::read_to_string(included).ok(),
        0,
    );
    for (number, message) in errors {
        shell.err_text(&format!("readline: {path}: line {number}: {message}\n"));
    }
}

/// Reads the digits at the start of a value, as `atoi` does.
fn leading_integer(value: &str) -> i64 {
    let trimmed = value.trim_start();
    let (sign, digits) = match trimmed.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    sign * digits[..end].parse::<i64>().unwrap_or(0)
}

/// Returns the sentence that `bind -P` and `bind -q` print for a function: the
/// first five sequences, then `...`.
pub(crate) fn describe_function(map: &KeyMap, function: &str, verb: &str) -> String {
    let keys = map.keys_of(function);
    if keys.is_empty() {
        let stop = if verb == "can be invoked via" {
            "."
        } else {
            ""
        };
        return format!("{function} is not bound to any keys{stop}");
    }
    let mut text = format!("{function} {verb} ");
    for (index, sequence) in keys.iter().enumerate() {
        if index == 5 {
            text.push_str(", ...");
            break;
        }
        if index > 0 {
            text.push_str(", ");
        }
        text.push_str(&format!("\"{}\"", keys::untranslate(sequence)));
    }
    if keys.len() <= 5 {
        text.push('.');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{Action, MapId, Readline};

    /// Covers the case: loads the default bindings.
    #[test]
    fn loads_the_default_bindings() {
        let readline = Readline::default();
        let map = readline.map(MapId::Emacs);
        assert_eq!(
            map.action_of(&[1]),
            Some(&Action::Function("beginning-of-line".to_owned()))
        );
        assert_eq!(readline.variable("editing-mode"), Some("emacs"));
    }

    /// Covers the case: describes a function.
    #[test]
    fn describes_a_function() {
        let readline = Readline::default();
        let text =
            super::describe_function(&readline.map(MapId::Emacs), "abort", "can be found on");
        assert_eq!(
            text,
            "abort can be found on \"\\C-g\", \"\\C-x\\C-g\", \"\\e\\C-g\"."
        );
    }

    /// Covers the case: sets variables like readline.
    #[test]
    fn sets_variables_like_readline() {
        let mut readline = Readline::default();
        assert!(readline.set_variable("bell-style", "none").is_ok());
        assert!(readline.set_variable("bell-style", "x").is_err());
        assert!(readline.set_variable("nosuch", "on").is_err());
        assert!(readline.set_variable("editing-mode", "vi").is_ok());
        assert_eq!(readline.variable("keymap"), Some("vi-insert"));
        assert_eq!(
            readline.set_variable("completion-query-items", "5x"),
            Ok(())
        );
        assert_eq!(readline.variable("completion-query-items"), Some("5"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
