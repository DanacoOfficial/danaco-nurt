// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::shell::keys
// Responsibility:   Edit modes and key bindings of the line editor.
// Dependencies:     reedline
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Edit modes and key bindings of the line editor.
//!
//! The session edits a line in the `emacs` mode (the default) or in the `vi`
//! mode. `bind "ctrl-x" clear-line` assigns an action to a key; the keys are
//! written as `ctrl-x`, `alt-f`, `shift-tab`, `f5`, `up`, `ctrl-right`
//! (`+` may replace `-`, case does not matter) and the actions are the names
//! of [`ACTIONS`] or `insert "text"`. In the vi mode a binding applies to the
//! insert state; `bind normal "key" action` applies it to the normal state.

use reedline::{
    EditCommand, KeyCode, KeyModifiers, Keybindings, ReedlineEvent, default_emacs_keybindings,
    default_vi_insert_keybindings, default_vi_normal_keybindings, default_vi_visual_keybindings,
};

use crate::repl::MENU_NAME;

/// Names of the actions that a key can be bound to, with their meaning.
pub const ACTIONS: &[(&str, &str)] = &[
    ("accept", "run the line"),
    ("newline", "insert a line break and go on editing"),
    ("clear-line", "empty the line"),
    ("clear-screen", "clear the screen"),
    (
        "complete",
        "open the menu of completions or choose the next one",
    ),
    ("history-search", "search the history backwards"),
    ("history-previous", "previous line of the history"),
    ("history-next", "next line of the history"),
    ("hint-accept", "accept the suggestion from the history"),
    ("left", "one character left"),
    ("right", "one character right"),
    ("line-start", "start of the line"),
    ("line-end", "end of the line"),
    ("word-left", "one word left"),
    ("word-right", "one word right"),
    ("delete-word-left", "delete the word before the cursor"),
    ("delete-word-right", "delete the word after the cursor"),
    ("kill-line", "cut from the cursor to the end of the line"),
    (
        "kill-line-start",
        "cut from the start of the line to the cursor",
    ),
    ("kill-word-left", "cut the word before the cursor"),
    ("kill-word-right", "cut the word after the cursor"),
    ("yank", "paste the last cut text"),
    ("undo", "undo the last edit"),
    ("redo", "redo the last undone edit"),
    (
        "edit-in-editor",
        "edit the line in the editor of the account",
    ),
    ("cancel", "discard the line"),
    ("eof", "end the session on an empty line"),
    ("none", "remove the binding of the key"),
];

/// The mode in which the line editor edits a line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EditMode {
    /// Emacs key bindings.
    #[default]
    Emacs,
    /// Vi key bindings with the insert and the normal state.
    Vi,
}

impl EditMode {
    /// Reads the name of a mode: `emacs` or `vi` (`vim` is accepted).
    ///
    /// # Errors
    ///
    /// Returns the reason for any other name.
    pub fn parse(name: &str) -> Result<Self, String> {
        match name.to_ascii_lowercase().as_str() {
            "emacs" => Ok(Self::Emacs),
            "vi" | "vim" => Ok(Self::Vi),
            other => Err(format!(
                "`{other}` is not an edit mode; use `emacs` or `vi`"
            )),
        }
    }

    /// The name of the mode.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Emacs => "emacs",
            Self::Vi => "vi",
        }
    }
}

/// A key bound to an action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    /// The key as written, in lower case.
    pub key: String,
    /// The action as written.
    pub action: String,
    /// Whether the binding is for the normal state of the vi mode.
    pub normal: bool,
    modifiers: KeyModifiers,
    code: KeyCode,
    event: ReedlineEvent,
}

/// The key bindings of a session, in the order they were given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bindings {
    list: Vec<Binding>,
}

impl Bindings {
    /// Creates an empty set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Binds `key` to the action written as `action` (a name, or `insert`
    /// and the text). A later binding of the same key and state replaces the
    /// earlier one.
    ///
    /// # Errors
    ///
    /// Returns the reason when the key or the action is not known.
    pub fn bind(&mut self, key: &str, action: &[String], normal: bool) -> Result<(), String> {
        let (modifiers, code) = parse_key(key)?;
        let (event, written) = parse_action(action)?;
        self.list.retain(|binding| {
            !(binding.normal == normal && binding.modifiers == modifiers && binding.code == code)
        });
        self.list.push(Binding {
            key: key.to_ascii_lowercase(),
            action: written,
            normal,
            modifiers,
            code,
            event,
        });
        Ok(())
    }

    /// The bindings, in the order they were given.
    #[must_use]
    pub fn list(&self) -> &[Binding] {
        &self.list
    }

    /// The declarations of the bindings, one `bind` per line.
    #[must_use]
    pub fn listing(&self) -> String {
        self.list
            .iter()
            .map(|binding| {
                let normal = if binding.normal { "normal " } else { "" };
                format!("bind {normal}{:?} {}", binding.key, binding.action)
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Applies the bindings to the key table.
    fn apply(&self, table: &mut Keybindings, normal: bool) {
        for binding in self.list.iter().filter(|binding| binding.normal == normal) {
            table.add_binding(binding.modifiers, binding.code, binding.event.clone());
        }
    }
}

/// Returns the event of the tab completion.
fn tab_completion() -> ReedlineEvent {
    ReedlineEvent::UntilFound(vec![
        ReedlineEvent::Menu(MENU_NAME.to_owned()),
        ReedlineEvent::MenuNext,
    ])
}

/// The key bindings of the `emacs` mode: the defaults of the line editor, the
/// Tab key for completions, Alt-e for the editor of the account and the
/// bindings of the session.
#[must_use]
pub fn emacs_keybindings(bindings: &Bindings) -> Keybindings {
    let mut table = default_emacs_keybindings();
    table.add_binding(KeyModifiers::NONE, KeyCode::Tab, tab_completion());
    table.add_binding(
        KeyModifiers::ALT,
        KeyCode::Char('e'),
        ReedlineEvent::OpenEditor,
    );
    bindings.apply(&mut table, false);
    table
}

/// The tables of the `vi` mode, for the insert, the normal and the visual
/// state.
#[must_use]
pub fn vi_keybindings(bindings: &Bindings) -> (Keybindings, Keybindings, Keybindings) {
    let mut insert = default_vi_insert_keybindings();
    insert.add_binding(KeyModifiers::NONE, KeyCode::Tab, tab_completion());
    insert.add_binding(
        KeyModifiers::CONTROL,
        KeyCode::Char('r'),
        ReedlineEvent::SearchHistory,
    );
    let mut normal = default_vi_normal_keybindings();
    normal.add_binding(KeyModifiers::NONE, KeyCode::Tab, tab_completion());
    bindings.apply(&mut insert, false);
    bindings.apply(&mut normal, true);
    (insert, normal, default_vi_visual_keybindings())
}

/// Reads a key written as `ctrl-x`, `alt-f`, `shift-tab`, `f5`.
///
/// # Errors
///
/// Returns the reason when a modifier or the key is not known.
pub fn parse_key(spec: &str) -> Result<(KeyModifiers, KeyCode), String> {
    let lowered = spec.trim().to_ascii_lowercase();
    let mut parts: Vec<&str> = lowered.split(['-', '+']).collect();
    if lowered.ends_with("--") || lowered.ends_with("++") {
        parts.retain(|part| !part.is_empty());
        parts.push(if lowered.ends_with('-') {
            "minus"
        } else {
            "plus"
        });
    }
    let Some(key) = parts.pop().filter(|key| !key.is_empty()) else {
        return Err(format!("`{spec}` is not a key; write for example `ctrl-x`"));
    };
    let mut modifiers = KeyModifiers::NONE;
    for part in parts {
        modifiers |= match part {
            "ctrl" | "control" | "c" => KeyModifiers::CONTROL,
            "alt" | "meta" | "m" | "opt" | "option" => KeyModifiers::ALT,
            "shift" | "s" => KeyModifiers::SHIFT,
            other => {
                return Err(format!(
                    "`{other}` is not a modifier; use `ctrl`, `alt` or `shift`"
                ));
            }
        };
    }
    let code = key_code(key).ok_or_else(|| format!("`{key}` is not a key name; use a character, `enter`, `tab`, `esc`, `space`, `backspace`, `delete`, `home`, `end`, `up`, `down`, `left`, `right`, `pageup`, `pagedown` or `f1` to `f12`"))?;
    if code == KeyCode::Tab && modifiers == KeyModifiers::SHIFT {
        return Ok((modifiers, KeyCode::BackTab));
    }
    Ok((modifiers, code))
}

/// The names of the keys and the keys that they name.
const NAMED_KEYS: &[(&str, KeyCode)] = &[
    ("enter", KeyCode::Enter),
    ("return", KeyCode::Enter),
    ("tab", KeyCode::Tab),
    ("backtab", KeyCode::BackTab),
    ("esc", KeyCode::Esc),
    ("escape", KeyCode::Esc),
    ("space", KeyCode::Char(' ')),
    ("minus", KeyCode::Char('-')),
    ("plus", KeyCode::Char('+')),
    ("backspace", KeyCode::Backspace),
    ("delete", KeyCode::Delete),
    ("del", KeyCode::Delete),
    ("insert", KeyCode::Insert),
    ("ins", KeyCode::Insert),
    ("home", KeyCode::Home),
    ("end", KeyCode::End),
    ("up", KeyCode::Up),
    ("uparrow", KeyCode::Up),
    ("down", KeyCode::Down),
    ("downarrow", KeyCode::Down),
    ("left", KeyCode::Left),
    ("leftarrow", KeyCode::Left),
    ("right", KeyCode::Right),
    ("rightarrow", KeyCode::Right),
    ("pageup", KeyCode::PageUp),
    ("pgup", KeyCode::PageUp),
    ("pagedown", KeyCode::PageDown),
    ("pgdn", KeyCode::PageDown),
];

/// Returns the key code of the key name.
fn key_code(key: &str) -> Option<KeyCode> {
    let mut chars = key.chars();
    if let (Some(only), None) = (chars.next(), chars.next()) {
        return Some(KeyCode::Char(only));
    }
    NAMED_KEYS
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, code)| *code)
        .or_else(|| function_key(key))
}

/// Returns the key code of the function key.
fn function_key(key: &str) -> Option<KeyCode> {
    let number: u8 = key.strip_prefix('f')?.parse().ok()?;
    (1..=12).contains(&number).then_some(KeyCode::F(number))
}

/// Reads an action: a name of [`ACTIONS`], or `insert` and the text to insert.
/// Returns the event and the action as it is written back.
///
/// # Errors
///
/// Returns the reason when the action is not known.
pub fn parse_action(words: &[String]) -> Result<(ReedlineEvent, String), String> {
    let Some((name, rest)) = words.split_first() else {
        return Err("`bind` needs an action after the key".to_owned());
    };
    if name == "insert" {
        let text = rest.join(" ");
        if text.is_empty() {
            return Err("`insert` needs the text to insert".to_owned());
        }
        let written = format!("insert {}", crate::shell::scan::quote(&text));
        return Ok((
            ReedlineEvent::Edit(vec![EditCommand::InsertString(text)]),
            written,
        ));
    }
    if !rest.is_empty() {
        return Err(format!("the action `{name}` takes no argument"));
    }
    action_event(name)
        .map(|event| (event, name.clone()))
        .ok_or_else(|| {
            let names: Vec<&str> = ACTIONS.iter().map(|(known, _)| *known).collect();
            format!(
                "`{name}` is not an action; use `insert \"text\"` or one of {}",
                names.join(", ")
            )
        })
}

/// Builds the event of the edit command.
fn edit(command: EditCommand) -> ReedlineEvent {
    ReedlineEvent::Edit(vec![command])
}

/// The event of the line editor for an action: a move of the cursor or of
/// the history, an edit of the text, or an event of the session.
fn action_event(name: &str) -> Option<ReedlineEvent> {
    movement_event(name)
        .or_else(|| editing_event(name))
        .or_else(|| session_event(name))
}

/// Returns the movement event of the name.
fn movement_event(name: &str) -> Option<ReedlineEvent> {
    Some(match name {
        "history-search" => ReedlineEvent::SearchHistory,
        "history-previous" => ReedlineEvent::Up,
        "history-next" => ReedlineEvent::Down,
        "left" => ReedlineEvent::Left,
        "right" => ReedlineEvent::Right,
        "line-start" => edit(EditCommand::MoveToLineStart { select: false }),
        "line-end" => edit(EditCommand::MoveToLineEnd { select: false }),
        "word-left" => edit(EditCommand::MoveWordLeft { select: false }),
        "word-right" => edit(EditCommand::MoveWordRight { select: false }),
        _ => return None,
    })
}

/// Returns the editing event of the name.
fn editing_event(name: &str) -> Option<ReedlineEvent> {
    Some(match name {
        "newline" => edit(EditCommand::InsertNewline),
        "clear-line" => edit(EditCommand::Clear),
        "delete-word-left" => edit(EditCommand::BackspaceWord),
        "delete-word-right" => edit(EditCommand::DeleteWord),
        "kill-line" => edit(EditCommand::CutToLineEnd),
        "kill-line-start" => edit(EditCommand::CutFromLineStart),
        "kill-word-left" => edit(EditCommand::CutWordLeft),
        "kill-word-right" => edit(EditCommand::CutWordRight),
        "yank" => edit(EditCommand::PasteCutBufferBefore),
        "undo" => edit(EditCommand::Undo),
        "redo" => edit(EditCommand::Redo),
        _ => return None,
    })
}

/// Returns the session event of the name.
fn session_event(name: &str) -> Option<ReedlineEvent> {
    Some(match name {
        "accept" => ReedlineEvent::Enter,
        "clear-screen" => ReedlineEvent::ClearScreen,
        "complete" => tab_completion(),
        "hint-accept" => ReedlineEvent::HistoryHintComplete,
        "edit-in-editor" => ReedlineEvent::OpenEditor,
        "cancel" => ReedlineEvent::CtrlC,
        "eof" => ReedlineEvent::CtrlD,
        "none" => ReedlineEvent::None,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Splits the text into words.
    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    /// Covers the case: keys are read with modifiers.
    #[test]
    fn keys_are_read_with_modifiers() {
        assert_eq!(
            parse_key("Ctrl-X").unwrap(),
            (KeyModifiers::CONTROL, KeyCode::Char('x'))
        );
        assert_eq!(
            parse_key("alt+f").unwrap(),
            (KeyModifiers::ALT, KeyCode::Char('f'))
        );
        assert_eq!(
            parse_key("ctrl-shift-up").unwrap(),
            (KeyModifiers::CONTROL | KeyModifiers::SHIFT, KeyCode::Up)
        );
        assert_eq!(
            parse_key("F5").unwrap(),
            (KeyModifiers::NONE, KeyCode::F(5))
        );
        assert_eq!(
            parse_key("ctrl--").unwrap(),
            (KeyModifiers::CONTROL, KeyCode::Char('-'))
        );
        assert_eq!(parse_key("shift-tab").unwrap().1, KeyCode::BackTab);
    }

    /// Covers the case: unknown keys are refused.
    #[test]
    fn unknown_keys_are_refused() {
        assert!(parse_key("").unwrap_err().contains("not a key"));
        assert!(parse_key("hyper-x").unwrap_err().contains("not a modifier"));
        assert!(
            parse_key("ctrl-f13")
                .unwrap_err()
                .contains("not a key name")
        );
    }

    /// Covers the case: actions are read by name and as text.
    #[test]
    fn actions_are_read_by_name_and_as_text() {
        assert_eq!(
            parse_action(&words("clear-line")).unwrap().0,
            ReedlineEvent::Edit(vec![EditCommand::Clear])
        );
        let (event, written) = parse_action(&words("insert git status")).unwrap();
        assert_eq!(
            event,
            ReedlineEvent::Edit(vec![EditCommand::InsertString("git status".to_owned())])
        );
        assert_eq!(written, "insert \"git status\"");
        assert!(
            parse_action(&words("fly"))
                .unwrap_err()
                .contains("not an action")
        );
        assert!(parse_action(&[]).is_err());
        assert!(parse_action(&words("undo now")).is_err());
        assert!(parse_action(&words("insert")).is_err());
    }

    /// Covers the case: every listed action has an event.
    #[test]
    fn every_listed_action_has_an_event() {
        for (name, _) in ACTIONS {
            assert!(action_event(name).is_some(), "{name}");
        }
    }

    /// Covers the case: a later binding replaces the earlier one.
    #[test]
    fn a_later_binding_replaces_the_earlier_one() {
        let mut bindings = Bindings::new();
        bindings
            .bind("ctrl-x", &words("clear-line"), false)
            .unwrap();
        bindings.bind("CTRL+X", &words("undo"), false).unwrap();
        bindings.bind("ctrl-x", &words("redo"), true).unwrap();
        assert_eq!(bindings.list().len(), 2);
        assert_eq!(
            bindings.listing(),
            "bind \"ctrl+x\" undo\nbind normal \"ctrl-x\" redo"
        );
    }

    /// Covers the case: bindings reach the tables.
    #[test]
    fn bindings_reach_the_tables() {
        let mut bindings = Bindings::new();
        bindings.bind("ctrl-x", &words("undo"), false).unwrap();
        let emacs = emacs_keybindings(&bindings);
        assert_eq!(
            emacs.find_binding(KeyModifiers::CONTROL, KeyCode::Char('x')),
            Some(ReedlineEvent::Edit(vec![EditCommand::Undo]))
        );
        let (insert, normal, _) = vi_keybindings(&bindings);
        assert!(
            insert
                .find_binding(KeyModifiers::CONTROL, KeyCode::Char('x'))
                .is_some()
        );
        assert!(
            normal
                .find_binding(KeyModifiers::CONTROL, KeyCode::Char('x'))
                .is_none()
        );
    }

    /// Covers the case: edit modes are read by name.
    #[test]
    fn edit_modes_are_read_by_name() {
        assert_eq!(EditMode::parse("VI").unwrap(), EditMode::Vi);
        assert_eq!(EditMode::parse("emacs").unwrap().name(), "emacs");
        assert!(EditMode::parse("nano").is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
