// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-doc/src/formats/ini/format_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (format_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::error::ErrorCode;

use super::*;
use crate::model::SetOptions;

const CREATE: SetOptions = SetOptions { create: true };

fn open(text: &str) -> Box<dyn DocHandle> {
    IniFormat::new()
        .open(text.as_bytes().to_vec(), &DocOptions::default())
        .unwrap()
}

fn key(text: &str) -> KeyPath {
    KeyPath::parse(text).unwrap()
}

#[test]
fn detects_profiles_from_content() {
    assert_eq!(
        detect_profile("[Desktop Entry]\nName=a\n"),
        IniProfile::Desktop
    );
    assert_eq!(
        detect_profile("[Unit]\nDescription=x\n"),
        IniProfile::Systemd
    );
    assert_eq!(
        detect_profile("[remote \"origin\"]\nurl = x\n"),
        IniProfile::Gitconfig
    );
    assert_eq!(detect_profile("[PHP]\nengine = On\n"), IniProfile::Php);
    assert_eq!(
        detect_profile("root = true\n[x]\n"),
        IniProfile::Editorconfig
    );
    assert_eq!(
        detect_profile("[*.md]\nindent_size = 2\n"),
        IniProfile::Editorconfig
    );
    assert_eq!(detect_profile("[db]\nhost = x\n"), IniProfile::Generic);
}

#[test]
fn sets_numbers_as_text_and_creates_keys_in_their_section() {
    let mut handle = open("; db\n[db]\nport = 80\n\n[web]\nhost = a\n");
    handle
        .set(&key("db.port"), &Value::Int(8080), &CREATE)
        .unwrap();
    let report = handle
        .set(&key("db.user"), &Value::Text("me".into()), &CREATE)
        .unwrap();
    assert_eq!(report.flags, ["keys_created"]);
    let value = handle.to_value().unwrap();
    assert_eq!(
        value.get("db").and_then(|db| db.get("port")),
        Some(&Value::Text("8080".into()))
    );
    assert!(String::from_utf8_lossy(handle.text()).contains("port = 8080\n"));
    let db = handle.get(&key("db")).unwrap();
    assert_eq!(handle.tree()[db[0].node].comment.as_deref(), Some("db"));
}

#[test]
fn repeated_keys_are_selected_by_index() {
    let mut handle = open("[s]\nk = 1\nk = 2\n");
    let error = handle.get(&key("s.k")).unwrap_err();
    assert_eq!(error.code, ErrorCode::KeyConflict);
    handle
        .set(&key("s.k[1]"), &Value::Text("3".into()), &CREATE)
        .unwrap();
    assert_eq!(handle.text(), b"[s]\nk = 1\nk = 3\n");
}

#[test]
fn folded_profiles_match_names_without_case() {
    let mut handle = open("[Core]\n\tBare = false\n");
    let found = handle.get(&key("core.bare")).unwrap();
    assert_eq!(found.len(), 1);
    handle.remove(&key("core.bare")).unwrap();
    assert_eq!(handle.text(), b"[Core]\n");
}

#[test]
fn section_maps_match_key_names_without_case_in_folded_profiles() {
    let mut document =
        IniDocument::parse("[core]\n\tbare = false\n", IniProfile::Gitconfig).unwrap();
    let fields = [("BARE".to_owned(), Value::Text("true".into()))]
        .into_iter()
        .collect();
    document
        .set(&key("core"), &Value::Map(fields), false)
        .unwrap();
    assert_eq!(document.text(), "[core]\n\tbare = true\n");
}

#[test]
fn sniffs_sections_and_key_lines() {
    let format = IniFormat::new();
    assert_eq!(format.sniff(b"; c\n[a]\nb = 1\n"), Confidence::Medium);
    assert_eq!(format.sniff(b"b: 1\n"), Confidence::Low);
    assert_eq!(format.sniff(b"plain words\n"), Confidence::None);
    assert_eq!(format.sniff(&[0xFF]), Confidence::None);
    assert!(format.open(vec![0xFF], &DocOptions::default()).is_err());
    let fixed = IniFormat::with_profile(IniProfile::Generic);
    assert!(
        fixed
            .open(b"[Unit]\na=1\n".to_vec(), &DocOptions::default())
            .is_ok()
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
