// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/tests/textedit.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (textedit).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

const SCRIPT: &str = "C:\\Users\\user\\AppData\\Local\\Programs\\Nurt\\completions\\_nurt.ps1";

/// Checks that path_add appends a missing entry and returns None when the entry is already present.
#[test]
fn path_add_appends_once() {
    assert_eq!(
        path_add("C:\\a;C:\\b", "C:\\n\\bin").as_deref(),
        Some("C:\\a;C:\\b;C:\\n\\bin")
    );
    assert_eq!(path_add("C:\\a;C:\\N\\BIN\\", "c:\\n\\bin"), None);
    assert_eq!(path_add("", "C:\\n").as_deref(), Some("C:\\n"));
    assert_eq!(path_add("C:\\a;", "C:\\n").as_deref(), Some("C:\\a;C:\\n"));
}

/// Checks that path_add_front puts the entry first, moves an existing copy and keeps one copy.
#[test]
fn path_add_front_puts_the_entry_first_once() {
    assert_eq!(
        path_add_front("C:\\a;C:\\b", "C:\\n\\bin").as_deref(),
        Some("C:\\n\\bin;C:\\a;C:\\b")
    );
    assert_eq!(path_add_front("C:\\N\\BIN\\;C:\\a", "c:\\n\\bin"), None);
    assert_eq!(
        path_add_front("C:\\a;C:\\n\\bin;C:\\b", "C:\\n\\bin").as_deref(),
        Some("C:\\n\\bin;C:\\a;C:\\b")
    );
    assert_eq!(path_add_front("", "C:\\n").as_deref(), Some("C:\\n"));
    assert_eq!(
        path_add_front("C:\\a;", "C:\\n").as_deref(),
        Some("C:\\n;C:\\a")
    );
    assert_eq!(
        path_add_front("%SystemRoot%\\system32;C:\\a", "C:\\n").as_deref(),
        Some("C:\\n;%SystemRoot%\\system32;C:\\a")
    );
}

/// Checks that path_remove drops only the given entry and returns None when it is absent.
#[test]
fn path_remove_drops_the_entry_only() {
    assert_eq!(
        path_remove("C:\\a;C:\\n\\bin;C:\\b", "C:\\n\\bin").as_deref(),
        Some("C:\\a;C:\\b")
    );
    assert_eq!(
        path_remove("%USERPROFILE%\\x;C:\\n", "C:\\n").as_deref(),
        Some("%USERPROFILE%\\x")
    );
    assert_eq!(path_remove("C:\\a", "C:\\n"), None);
}

/// Checks that an existing defaultProfile value is replaced and the commented keys stay.
#[test]
fn default_profile_is_replaced_and_comments_stay() {
    let with = "{\n    // \"defaultProfile\": \"{x}\",\n    /* \"defaultProfile\": \"{y}\" */\n    \"defaultProfile\": \"{old}\",\n    \"profiles\": {}\n}";
    let replaced = set_default_profile(with, PROFILE_GUID).unwrap_or_default();
    assert_eq!(replaced, with.replace("{old}", PROFILE_GUID));
    assert_eq!(default_profile(with).as_deref(), Some("{old}"));
    assert_eq!(default_profile(&replaced).as_deref(), Some(PROFILE_GUID));
}

/// Checks that defaultProfile is inserted when absent, removed back, and refused for text that is not an object.
#[test]
fn default_profile_is_inserted_when_the_key_is_absent() {
    let without = "{\n    \"profiles\": {}\n}";
    let inserted = set_default_profile(without, PROFILE_GUID).unwrap_or_default();
    assert_eq!(
        inserted,
        format!("{{\n    \"defaultProfile\": \"{PROFILE_GUID}\",\n    \"profiles\": {{}}\n}}")
    );
    assert_eq!(
        remove_default_profile(&inserted, PROFILE_GUID).as_deref(),
        Some(without)
    );
    assert!(set_default_profile("not json", PROFILE_GUID).is_none());
    assert!(set_default_profile("[1, 2]", PROFILE_GUID).is_none());
    assert!(set_default_profile("", PROFILE_GUID).is_none());
}

/// Checks that defaultProfile keys inside comments, strings and nested objects are ignored.
#[test]
fn default_profile_ignores_keys_in_comments_strings_and_nested_objects() {
    let text = "{\n    // \"defaultProfile\": \"{c}\"\n    \"note\": \"\\\"defaultProfile\\\": \\\"{s}\\\"\",\n    \"profiles\": { \"defaultProfile\": \"{nested}\" }\n}";
    assert_eq!(default_profile(text), None);
    let inserted = set_default_profile(text, PROFILE_GUID).unwrap_or_default();
    assert_eq!(default_profile(&inserted).as_deref(), Some(PROFILE_GUID));
    assert!(inserted.contains("\"defaultProfile\": \"{nested}\""));
    assert!(inserted.contains("// \"defaultProfile\": \"{c}\""));
    assert_eq!(
        remove_default_profile(&inserted, PROFILE_GUID).as_deref(),
        Some(text)
    );
}

/// Checks that trailing commas, the byte order mark and CRLF line endings are kept.
#[test]
fn default_profile_keeps_trailing_commas_bom_and_crlf() {
    let text = "\u{feff}// header\r\n{\r\n    \"$schema\": \"x\", // note\r\n    \"profiles\": { \"list\": [ { \"name\": \"a\", }, ], },\r\n}\r\n";
    let inserted = set_default_profile(text, PROFILE_GUID).unwrap_or_default();
    assert!(inserted.starts_with("\u{feff}// header\r\n{\r\n    \"defaultProfile\": "));
    assert!(!inserted.replace("\r\n", "").contains('\n'));
    assert_eq!(default_profile(&inserted).as_deref(), Some(PROFILE_GUID));
    assert_eq!(
        remove_default_profile(&inserted, PROFILE_GUID).as_deref(),
        Some(text)
    );
    let replaced = set_default_profile(&inserted, POWERSHELL_GUID).unwrap_or_default();
    assert_eq!(replaced, inserted.replace(PROFILE_GUID, POWERSHELL_GUID));
}

/// Checks defaultProfile in an empty object, with a null value, and removal of a foreign value.
#[test]
fn default_profile_handles_empty_objects_and_other_value_kinds() {
    let inserted = set_default_profile("{}", PROFILE_GUID).unwrap_or_default();
    assert_eq!(
        inserted,
        format!("{{\n    \"defaultProfile\": \"{PROFILE_GUID}\"\n}}")
    );
    assert_eq!(default_profile(&inserted).as_deref(), Some(PROFILE_GUID));
    let null = "{ \"defaultProfile\": null, \"x\": 1 }";
    assert_eq!(default_profile(null), None);
    let expected = format!("{{ \"defaultProfile\": \"{PROFILE_GUID}\", \"x\": 1 }}");
    assert_eq!(
        set_default_profile(null, PROFILE_GUID).as_deref(),
        Some(expected.as_str())
    );
    assert_eq!(
        remove_default_profile("{ \"defaultProfile\": \"{other}\" }", PROFILE_GUID),
        None
    );
}

/// Checks that removing an added profile block restores the original bytes and adding it twice changes nothing.
#[test]
fn profile_block_round_trips_byte_for_byte() {
    let samples = [
        "",
        "\u{feff}",
        "\n",
        "Set-Alias ll ls\n",
        "Set-Alias ll ls",
        "Set-Alias ll ls\r\n",
        "\u{feff}Set-Alias ll ls\r\nfunction f { 1 }\r\n",
        "\u{feff}Set-Alias ll ls\r\nfunction f { 1 }",
        "a\n\n\n",
        "a\r\n\r\n",
        "# comment only",
    ];
    for original in samples {
        let added = profile_with_block(original, SCRIPT);
        assert!(
            added.contains(BLOCK_BEGIN) && added.contains(BLOCK_END),
            "{original:?}"
        );
        assert_eq!(profile_without_block(&added), original, "{original:?}");
        assert_eq!(profile_with_block(&added, SCRIPT), added, "{original:?}");
    }
}

/// Checks that the profile block uses the line endings of the profile file.
#[test]
fn profile_block_follows_the_line_endings_of_the_profile() {
    let added = profile_with_block("\u{feff}Set-Alias ll ls\r\n", SCRIPT);
    assert!(!added.replace("\r\n", "").contains('\n'));
    let added = profile_with_block("Set-Alias ll ls\n", SCRIPT);
    assert!(!added.contains('\r'));
}

/// Checks that the profile block is replaced, not duplicated, when the script path changes.
#[test]
fn profile_block_is_replaced_when_the_script_moves() {
    let first = profile_with_block("x\n", "C:\\one\\_nurt.ps1");
    let second = profile_with_block(&first, "C:\\two\\_nurt.ps1");
    assert!(second.contains("C:\\two") && !second.contains("C:\\one"));
    assert_eq!(profile_without_block(&second), "x\n");
}

/// Checks that text added after the profile block stays when the block is removed.
#[test]
fn profile_block_keeps_text_added_after_it() {
    let added = profile_with_block("x\n", SCRIPT);
    let edited = format!("{added}Set-Alias a b\n");
    assert_eq!(profile_without_block(&edited), "x\nSet-Alias a b\n");
}

/// Checks that a marker inside a longer line is not taken as the start of the block.
#[test]
fn profile_block_leaves_marker_inside_a_line_alone() {
    let text = format!("Write-Host '{BLOCK_BEGIN}'\n{BLOCK_END}\n");
    assert_eq!(profile_without_block(&text), text);
}

/// Checks that the script path doubles apostrophes and writes non-ASCII characters as [char] codes.
#[test]
fn profile_block_quotes_the_path_for_powershell() {
    let ascii = profile_with_block("", "C:\\it's\\_nurt.ps1");
    assert!(ascii.contains("-LiteralPath 'C:\\it''s\\_nurt.ps1') { . 'C:\\it''s\\_nurt.ps1' }"));
    let wide = profile_with_block("", "C:\\U\u{17c}ytkownik \u{1F600}\\_nurt.ps1");
    assert!(wide.is_ascii());
    assert!(wide.contains(
        "('' + 'C:\\U' + [char]0x017C + 'ytkownik ' + [char]0xD83D + [char]0xDE00 + '\\_nurt.ps1')"
    ));
}

/// Checks that the terminal fragment is valid JSON with one profile and one colour scheme.
#[test]
fn fragment_is_valid_json_with_the_profile_and_the_scheme() {
    let exe = "C:\\Users\\user b\\Programs\\Nurt\\bin\\nurt.exe";
    let icon = "C:\\Users\\user b\\Programs\\Nurt\\nurt.ico";
    let text = terminal_fragment(exe, icon);
    let value: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let profiles = value["profiles"].as_array().cloned().unwrap_or_default();
    assert_eq!(profiles.len(), 1);
    let profile = &profiles[0];
    assert_eq!(profile["name"], PROFILE_NAME);
    assert_eq!(profile["guid"], PROFILE_GUID);
    assert_eq!(profile["commandline"], format!("\"{exe}\""));
    assert_eq!(profile["icon"], icon);
    assert_eq!(profile["colorScheme"], SCHEME_NAME);
    assert_eq!(profile["cursorShape"], "underscore");
    assert_eq!(profile["tabTitle"], PROFILE_NAME);
    assert_eq!(profile["suppressApplicationTitle"], true);
    let schemes = value["schemes"].as_array().cloned().unwrap_or_default();
    assert_eq!(schemes.len(), 1);
    assert_eq!(schemes[0]["name"], SCHEME_NAME);
}

/// Checks that a program path with quotes and non-ASCII characters survives JSON escaping.
#[test]
fn fragment_escapes_unusual_paths() {
    let exe = "C:\\U\u{17c}ytkownik \"x\"\\nurt.exe";
    let value: serde_json::Value =
        serde_json::from_str(&terminal_fragment(exe, "C:\\i.ico")).unwrap_or_default();
    assert_eq!(value["profiles"][0]["commandline"], format!("\"{exe}\""));
}

/// Checks the identity tones of the colour scheme and the #RRGGBB form of every colour.
#[test]
fn scheme_uses_the_tones_of_the_identity() {
    let value: serde_json::Value =
        serde_json::from_str(&terminal_fragment("C:\\n.exe", "C:\\n.ico")).unwrap_or_default();
    let scheme = &value["schemes"][0];
    assert_eq!(scheme["background"], "#0B0C0E", "graphite");
    assert_eq!(scheme["foreground"], "#DDE1E6", "silver 221;225;230");
    assert_eq!(scheme["cursorColor"], "#C9A15A", "gold");
    assert_eq!(scheme["yellow"], "#C9A15A", "gold");
    assert_eq!(scheme["cyan"], "#4FD1F5", "the pipe");
    assert_eq!(scheme["brightCyan"], "#4FD1F5", "the pipe");
    assert_eq!(scheme["brightBlack"], "#7C8390", "caption");
    let names = [
        "background",
        "foreground",
        "cursorColor",
        "selectionBackground",
        "black",
        "red",
        "green",
        "yellow",
        "blue",
        "purple",
        "cyan",
        "white",
        "brightBlack",
        "brightRed",
        "brightGreen",
        "brightYellow",
        "brightBlue",
        "brightPurple",
        "brightCyan",
        "brightWhite",
    ];
    for name in names {
        let colour = scheme[name].as_str().unwrap_or_default();
        assert!(
            colour.len() == 7
                && colour.starts_with('#')
                && colour[1..].chars().all(|c| c.is_ascii_hexdigit()),
            "{name}: {colour}"
        );
    }
}

/// Checks that the configuration keeps a valid language and replaces an unknown colour mode with auto.
#[test]
fn configuration_is_complete_and_clamped() {
    let config = crate::model::ConfigChoices {
        language: "pl".into(),
        color: "rainbow".into(),
        ..crate::model::ConfigChoices::default()
    };
    let text = config_toml(&config, "0.1.2");
    assert!(
        text.contains("language = \"pl\"")
            && text.contains("color = \"auto\"")
            && text.contains("variant = \"a\"")
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
