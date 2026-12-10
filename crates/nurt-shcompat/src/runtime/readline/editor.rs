// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::readline::editor
// Responsibility:   Carries the key maps of `bind` and of the init file over to the line editor of the interactive shell.
// Dependencies:     readline, reedline
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Carries the key maps of `bind` and of the init file over to the line editor
//! of the interactive shell. The editor starts from its own default bindings,
//! which follow those of readline; every difference between the key map and
//! the default map of bash is applied on top of them: a binding that was added
//! or changed, and a binding that was removed.

use reedline::{
    EditCommand, KeyCode, KeyModifiers, Keybindings, ReedlineEvent, default_emacs_keybindings,
    default_vi_insert_keybindings, default_vi_normal_keybindings,
};

use super::{Action, KeyMap, MapId, Readline};

/// The text that starts the host command of a key bound with `bind -x`; the
/// rest is the key sequence in hexadecimal.
pub(crate) const COMMAND_PREFIX: &str = "\u{1}bind-x:";

/// Returns the hexadecimal form of a key sequence.
fn hex(keys: &[u8]) -> String {
    keys.iter().map(|key| format!("{key:02x}")).collect()
}

/// Reads the key sequence of a host command back.
pub(crate) fn keys_of_command(text: &str) -> Option<Vec<u8>> {
    let digits = text.strip_prefix(COMMAND_PREFIX)?;
    (0..digits.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(digits.get(index..index + 2)?, 16).ok())
        .collect()
}

/// Returns the modifiers and the key of the terminal for a key sequence of
/// readline, or `None` for a sequence that the editor cannot bind.
pub(crate) fn key_of(keys: &[u8]) -> Option<(KeyModifiers, KeyCode)> {
    use KeyCode as KC;
    use KeyModifiers as KM;
    Some(match keys {
        [13 | 10] => (KM::NONE, KC::Enter),
        [9] => (KM::NONE, KC::Tab),
        [27] => (KM::NONE, KC::Esc),
        [127] => (KM::NONE, KC::Backspace),
        [8] => (KM::CONTROL, KC::Char('h')),
        [c @ 1..=26] => (KM::CONTROL, KC::Char(char::from(c + 96))),
        [c @ 32..=126] => (KM::NONE, KC::Char(char::from(*c))),
        [27, 127] => (KM::ALT, KC::Backspace),
        [27, c @ 32..=126] => (KM::ALT, KC::Char(char::from(*c))),
        [27, c @ 1..=26] => (KM::CONTROL | KM::ALT, KC::Char(char::from(c + 96))),
        [27, b'[' | b'O', b'A'] => (KM::NONE, KC::Up),
        [27, b'[' | b'O', b'B'] => (KM::NONE, KC::Down),
        [27, b'[' | b'O', b'C'] => (KM::NONE, KC::Right),
        [27, b'[' | b'O', b'D'] => (KM::NONE, KC::Left),
        [27, b'[' | b'O', b'H'] => (KM::NONE, KC::Home),
        [27, b'[' | b'O', b'F'] => (KM::NONE, KC::End),
        [27, b'[', b'3', b'~'] => (KM::NONE, KC::Delete),
        [27, b'[', b'1', b';', b'5', b'C'] => (KM::CONTROL, KC::Right),
        [27, b'[', b'1', b';', b'5', b'D'] => (KM::CONTROL, KC::Left),
        [27, b'[', b'1', b';', b'3', b'C'] => (KM::ALT, KC::Right),
        [27, b'[', b'1', b';', b'3', b'D'] => (KM::ALT, KC::Left),
        _ => return None,
    })
}

/// Returns the event of the editor for a function of readline, or `None` for a
/// function that the editor has no counterpart of.
fn function_event(name: &str, menu: &str) -> Option<ReedlineEvent> {
    use EditCommand as EC;
    let edit = |command: EC| Some(ReedlineEvent::Edit(vec![command]));
    match name {
        "accept-line" => Some(ReedlineEvent::Enter),
        "abort" => Some(ReedlineEvent::CtrlC),
        "backward-char" => Some(ReedlineEvent::Left),
        "forward-char" => Some(ReedlineEvent::Right),
        "beginning-of-line" => edit(EC::MoveToLineStart { select: false }),
        "end-of-line" => edit(EC::MoveToLineEnd { select: false }),
        "backward-word" => edit(EC::MoveWordLeft { select: false }),
        "forward-word" => edit(EC::MoveWordRight { select: false }),
        "previous-history" => Some(ReedlineEvent::Up),
        "next-history" => Some(ReedlineEvent::Down),
        "delete-char" => edit(EC::Delete),
        "backward-delete-char" => edit(EC::Backspace),
        "kill-line" => edit(EC::CutToLineEnd),
        "unix-line-discard" | "backward-kill-line" => edit(EC::CutFromLineStart),
        "kill-whole-line" => edit(EC::CutCurrentLine),
        "kill-word" => edit(EC::CutWordRight),
        "backward-kill-word" => edit(EC::CutWordLeft),
        "unix-word-rubout" => edit(EC::CutBigWordLeft),
        "yank" => edit(EC::PasteCutBufferBefore),
        "transpose-chars" => edit(EC::SwapGraphemes),
        "transpose-words" => edit(EC::SwapWords),
        "upcase-word" => edit(EC::UppercaseWord),
        "downcase-word" => edit(EC::LowercaseWord),
        "undo" => edit(EC::Undo),
        "clear-screen" => Some(ReedlineEvent::ClearScreen),
        "reverse-search-history" => Some(ReedlineEvent::SearchHistory),
        "complete" | "menu-complete" | "possible-completions" | "insert-completions" => {
            Some(ReedlineEvent::UntilFound(vec![
                ReedlineEvent::Menu(menu.to_owned()),
                ReedlineEvent::MenuNext,
            ]))
        }
        "menu-complete-backward" => Some(ReedlineEvent::MenuPrevious),
        "self-insert" | "tab-insert" => edit(EC::InsertString("\t".to_owned())),
        _ => None,
    }
}

/// Returns the event of the editor for what a key sequence does.
fn action_event(keys: &[u8], action: &Action, menu: &str) -> Option<ReedlineEvent> {
    match action {
        Action::Function(name) if name == "delete-char" && keys == [4] => {
            Some(ReedlineEvent::CtrlD)
        }
        Action::Function(name) => function_event(name, menu),
        Action::Macro(text) => {
            let mut events = Vec::new();
            let mut pending = String::new();
            for &byte in text {
                match byte {
                    b'\n' | b'\r' => {
                        if !pending.is_empty() {
                            events.push(ReedlineEvent::Edit(vec![EditCommand::InsertString(
                                std::mem::take(&mut pending),
                            )]));
                        }
                        events.push(ReedlineEvent::Enter);
                    }
                    32..=126 => pending.push(char::from(byte)),
                    _ => {}
                }
            }
            if !pending.is_empty() {
                events.push(ReedlineEvent::Edit(vec![EditCommand::InsertString(
                    pending,
                )]));
            }
            (!events.is_empty()).then_some(ReedlineEvent::Multiple(events))
        }
        Action::Command(_) => Some(ReedlineEvent::ExecuteHostCommand(format!(
            "{COMMAND_PREFIX}{}",
            hex(keys)
        ))),
    }
}

/// Applies the difference between `current` and `default` to `bindings`.
fn apply_difference(bindings: &mut Keybindings, current: &KeyMap, default: &KeyMap, menu: &str) {
    for (keys, action) in current.entries() {
        if default.action_of(keys) == Some(action) {
            continue;
        }
        if let (Some((modifiers, code)), Some(event)) =
            (key_of(keys), action_event(keys, action, menu))
        {
            bindings.add_binding(modifiers, code, event);
        }
    }
    for (keys, _) in default.entries() {
        if current.action_of(keys).is_none()
            && let Some((modifiers, code)) = key_of(keys)
        {
            bindings.remove_binding(modifiers, code);
        }
    }
}

/// Returns the bindings of the emacs mode.
pub(crate) fn emacs_bindings(readline: &Readline, menu: &str) -> Keybindings {
    let mut bindings = default_emacs_keybindings();
    bindings.add_binding(
        KeyModifiers::NONE,
        KeyCode::Tab,
        ReedlineEvent::UntilFound(vec![
            ReedlineEvent::Menu(menu.to_owned()),
            ReedlineEvent::MenuNext,
        ]),
    );
    let default = Readline::default();
    apply_difference(
        &mut bindings,
        &readline.map(MapId::Emacs),
        &default.map(MapId::Emacs),
        menu,
    );
    bindings
}

/// Returns the bindings of the vi insertion mode and of the vi command mode.
pub(crate) fn vi_bindings(readline: &Readline, menu: &str) -> (Keybindings, Keybindings) {
    let mut insert = default_vi_insert_keybindings();
    let mut normal = default_vi_normal_keybindings();
    insert.add_binding(
        KeyModifiers::NONE,
        KeyCode::Tab,
        ReedlineEvent::UntilFound(vec![
            ReedlineEvent::Menu(menu.to_owned()),
            ReedlineEvent::MenuNext,
        ]),
    );
    let default = Readline::default();
    apply_difference(
        &mut insert,
        &readline.map(MapId::ViInsert),
        &default.map(MapId::ViInsert),
        menu,
    );
    apply_difference(
        &mut normal,
        &readline.map(MapId::ViCommand),
        &default.map(MapId::ViCommand),
        menu,
    );
    (insert, normal)
}

#[cfg(test)]
mod tests {
    use super::{COMMAND_PREFIX, key_of, keys_of_command};
    use reedline::{KeyCode, KeyModifiers};

    /// Covers the case: maps keys of the terminal.
    #[test]
    fn maps_keys_of_the_terminal() {
        assert_eq!(
            key_of(&[1]),
            Some((KeyModifiers::CONTROL, KeyCode::Char('a')))
        );
        assert_eq!(
            key_of(&[27, b'b']),
            Some((KeyModifiers::ALT, KeyCode::Char('b')))
        );
        assert_eq!(
            key_of(&[27, b'[', b'A']),
            Some((KeyModifiers::NONE, KeyCode::Up))
        );
        assert_eq!(key_of(&[24, 18]), None);
    }

    /// Covers the case: reads the keys of a host command.
    #[test]
    fn reads_the_keys_of_a_host_command() {
        let text = format!("{COMMAND_PREFIX}1812");
        assert_eq!(keys_of_command(&text), Some(vec![24, 18]));
        assert_eq!(keys_of_command("echo"), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
