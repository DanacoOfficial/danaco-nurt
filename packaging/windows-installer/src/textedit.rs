// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/textedit.rs
// Responsibility:   Pure text operations of the installation: PATH lists, Windows Terminal settings, PowerShell profile blocks, configuration file, versions.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Text operations of the installation.
//!
//! Nothing here touches the system: the functions take the text of a file or of a
//! registry value and return the new text, so that they are tested without Windows.

/// Name of the profile of Windows Terminal.
pub(crate) const PROFILE_NAME: &str = "Danaco Nurt";

/// GUID of the profile of Windows Terminal.
pub(crate) const PROFILE_GUID: &str = "{b7e0c4a2-5d1f-4c6e-9a38-2f6d0a71c5e4}";

/// GUID of the profile "Windows PowerShell" of Windows Terminal.
pub(crate) const POWERSHELL_GUID: &str = "{61c54bbd-c2c6-5271-96e7-009a87ff44bf}";

/// Name of the colour scheme of the profile.
pub(crate) const SCHEME_NAME: &str = "Danaco Nurt";

const BLOCK_BEGIN: &str = "# >>> Danaco Nurt completion >>>";
const BLOCK_END: &str = "# <<< Danaco Nurt completion <<<";

pub(crate) use crate::terminal_settings::{
    default_profile, remove_default_profile, set_default_profile,
};

/// Normal form of a `PATH` entry for comparison.
fn normal(entry: &str) -> String {
    entry
        .trim()
        .trim_end_matches(['\\', '/'])
        .to_ascii_lowercase()
}

/// Returns the list with the entry appended, or `None` when it is present.
pub(crate) fn path_add(current: &str, entry: &str) -> Option<String> {
    let wanted = normal(entry);
    if current.split(';').any(|item| normal(item) == wanted) {
        return None;
    }
    let trimmed = current.trim_end_matches(';');
    Some(if trimmed.is_empty() {
        entry.to_string()
    } else {
        format!("{trimmed};{entry}")
    })
}

/// Returns the list with the entry at the start, or `None` when it is the first entry already.
/// An earlier occurrence of the entry is removed, so that the entry is in the list once.
pub(crate) fn path_add_front(current: &str, entry: &str) -> Option<String> {
    let wanted = normal(entry);
    let items: Vec<&str> = current.split(';').filter(|item| !item.is_empty()).collect();
    if items.first().is_some_and(|item| normal(item) == wanted) {
        return None;
    }
    let rest: Vec<&str> = items
        .into_iter()
        .filter(|item| normal(item) != wanted)
        .collect();
    Some(if rest.is_empty() {
        entry.to_string()
    } else {
        format!("{entry};{}", rest.join(";"))
    })
}

/// Returns the list without the entry, or `None` when it is absent.
pub(crate) fn path_remove(current: &str, entry: &str) -> Option<String> {
    let wanted = normal(entry);
    let items: Vec<&str> = current.split(';').collect();
    if !items.iter().any(|item| normal(item) == wanted) {
        return None;
    }
    let kept: Vec<&str> = items
        .into_iter()
        .filter(|item| normal(item) != wanted && !item.is_empty())
        .collect();
    Some(kept.join(";"))
}

/// Line ending that a text uses: CRLF when it holds one, otherwise LF.
pub(crate) fn line_ending(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// PowerShell expression that yields `text`. Text of ASCII characters is one single-quoted
/// literal; any other character is written as `[char]` code units, so that the profile, which
/// Windows PowerShell 5.1 reads as ANSI when it has no byte order mark, never depends on its encoding.
fn powershell_string(text: &str) -> String {
    if text.is_ascii() {
        return format!("'{}'", text.replace('\'', "''"));
    }
    let mut parts = vec!["''".to_string()];
    let mut run = String::new();
    for character in text.chars() {
        if character.is_ascii() {
            run.push(character);
            continue;
        }
        if !run.is_empty() {
            parts.push(format!("'{}'", run.replace('\'', "''")));
            run.clear();
        }
        let mut units = [0_u16; 2];
        for unit in character.encode_utf16(&mut units) {
            parts.push(format!("[char]0x{unit:04X}"));
        }
    }
    if !run.is_empty() {
        parts.push(format!("'{}'", run.replace('\'', "''")));
    }
    format!("({})", parts.join(" + "))
}

/// Returns the text of a PowerShell profile with the block that loads the completion.
///
/// The block goes to the end of the profile, after one empty line. `profile_without_block`
/// undoes the addition exactly, including the byte order mark and the line endings.
pub(crate) fn profile_with_block(profile: &str, script: &str) -> String {
    let without = profile_without_block(profile);
    let eol = line_ending(&without);
    let path = powershell_string(script);
    let block = format!(
        "{BLOCK_BEGIN}{eol}if (Test-Path -LiteralPath {path}) {{ . {path} }}{eol}{BLOCK_END}"
    );
    if without.trim_start_matches('\u{feff}').is_empty() {
        format!("{without}{block}{eol}")
    } else if without.ends_with('\n') {
        format!("{without}{eol}{block}{eol}")
    } else {
        format!("{without}{eol}{eol}{block}")
    }
}

/// Offset of `at` moved back over the line ending that precedes it; `at` when none precedes.
fn before_line_ending(text: &str, at: usize) -> usize {
    if text[..at].ends_with("\r\n") {
        at - 2
    } else if text[..at].ends_with('\n') {
        at - 1
    } else {
        at
    }
}

/// Returns the text of a PowerShell profile without the block of the completion.
pub(crate) fn profile_without_block(profile: &str) -> String {
    let mut text = profile.to_string();
    while let Some(next) = remove_one_block(&text) {
        text = next;
    }
    text
}

/// Removes the first block of the completion; `None` when there is none.
fn remove_one_block(profile: &str) -> Option<String> {
    let begin = profile.find(BLOCK_BEGIN)?;
    if !profile[..begin]
        .rsplit('\n')
        .next()
        .is_some_and(|before| before.trim().is_empty() || before == "\u{feff}")
    {
        return None;
    }
    let mut end = begin + profile[begin..].find(BLOCK_END)? + BLOCK_END.len();
    let mut start = begin;
    if profile[end..].starts_with("\r\n") {
        end += 2;
        start = before_line_ending(profile, start);
    } else if profile[end..].starts_with('\n') {
        end += 1;
        start = before_line_ending(profile, start);
    } else if end == profile.len() {
        start = before_line_ending(profile, before_line_ending(profile, start));
    }
    Some(format!("{}{}", &profile[..start], &profile[end..]))
}

/// Text of the fragment of Windows Terminal with the profile of the program.
///
/// `exe` is the path of `nurt.exe` and `icon` the path of `nurt.ico`. The profile starts
/// `nurt.exe` without arguments, which opens the interactive session with its start banner.
pub(crate) fn terminal_fragment(exe: &str, icon: &str) -> String {
    let command = json_string(&format!("\"{exe}\""));
    let icon = json_string(icon);
    format!(
        "{{\n  \"profiles\": [\n    {{\n      \"name\": \"{PROFILE_NAME}\",\n      \"guid\": \"{PROFILE_GUID}\",\n      \"commandline\": {command},\n      \"icon\": {icon},\n      \"startingDirectory\": \"%USERPROFILE%\",\n      \"colorScheme\": \"{SCHEME_NAME}\",\n      \"cursorShape\": \"underscore\",\n      \"tabTitle\": \"{PROFILE_NAME}\",\n      \"suppressApplicationTitle\": true\n    }}\n  ],\n  \"schemes\": [\n{SCHEME}\n  ]\n}}\n"
    )
}

/// The colour scheme of the profile, drawn from the tones of the identity 1.0.0: the ground is
/// graphite, the text is silver, the cursor and the yellow are gold, cyan is the blue of the pipe,
/// red is the colour of alert of the setup, and the hues that the identity does not have are
/// tones of silver and gold (success is silver, as in the log of the setup).
const SCHEME: &str = concat!(
    "    {\n",
    "      \"name\": \"Danaco Nurt\",\n",
    "      \"background\": \"#0B0C0E\",\n",
    "      \"foreground\": \"#DDE1E6\",\n",
    "      \"cursorColor\": \"#C9A15A\",\n",
    "      \"selectionBackground\": \"#3A3F47\",\n",
    "      \"black\": \"#0B0C0E\",\n",
    "      \"red\": \"#E2897D\",\n",
    "      \"green\": \"#C9CED5\",\n",
    "      \"yellow\": \"#C9A15A\",\n",
    "      \"blue\": \"#9AA1AA\",\n",
    "      \"purple\": \"#A3722A\",\n",
    "      \"cyan\": \"#4FD1F5\",\n",
    "      \"white\": \"#C9CED5\",\n",
    "      \"brightBlack\": \"#7C8390\",\n",
    "      \"brightRed\": \"#E2897D\",\n",
    "      \"brightGreen\": \"#F6F7F8\",\n",
    "      \"brightYellow\": \"#D9BC85\",\n",
    "      \"brightBlue\": \"#DDE1E6\",\n",
    "      \"brightPurple\": \"#D6AE66\",\n",
    "      \"brightCyan\": \"#4FD1F5\",\n",
    "      \"brightWhite\": \"#F6F7F8\"\n",
    "    }"
);

/// JSON string literal of a text.
fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if (control as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", control as u32))
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Text of the first configuration file `nurt.toml`.
pub(crate) fn config_toml(config: &crate::model::ConfigChoices, version: &str) -> String {
    let language = if config.language == "pl" { "pl" } else { "en" };
    let color = match config.color.as_str() {
        "always" | "never" => config.color.as_str(),
        _ => "auto",
    };
    let syntax = match config.syntax.as_str() {
        "b" | "c" => config.syntax.as_str(),
        _ => "a",
    };
    format!(
        "# Configuration of Danaco Nurt, written by the setup of version {version}.\n# Every key is optional; the complete list is in docs/site/configuration.md.\n\n[syntax]\nvariant = \"{syntax}\"\n\n[output]\nlanguage = \"{language}\"\ncolor = \"{color}\"\n"
    )
}

#[cfg(test)]
#[path = "tests/textedit.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
