// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt/src/request_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (request_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use serde_json::json;

use super::*;

#[test]
fn minimal_program_has_only_version_and_text() {
    let request = Request::program("find \"/srv/app\"");
    assert_eq!(
        request.to_value(),
        json!({"nurt": "1.0", "program": "find \"/srv/app\""})
    );
}

#[test]
fn every_option_is_written_with_its_wire_name() {
    let request = Request::program("find \"/srv/app\"")
        .variant(Variant::B)
        .preview(true)
        .approve(true)
        .base("/srv/app")
        .limit(10)
        .fields(["path", "size"])
        .format(Format::Markdown)
        .verbosity(Verbosity::Detailed)
        .diff(DiffMode::Stat)
        .diff_context(5)
        .max_chars(400)
        .budget_chars(1200)
        .save_to("/home/user/out.txt")
        .timeout(Duration::from_millis(1500))
        .session("s-1")
        .language(Language::Pl)
        .script(true);
    assert_eq!(
        request.to_value(),
        json!({
            "nurt": "1.0",
            "program": "find \"/srv/app\"",
            "variant": "b",
            "options": {
                "preview": true,
                "approve": true,
                "base": "/srv/app",
                "limit": 10,
                "fields": ["path", "size"],
                "format": "markdown",
                "verbosity": "detailed",
                "diff": "stat",
                "diff_context": 5,
                "max_chars": 400,
                "budget_chars": 1200,
                "save_to": "/home/user/out.txt",
                "timeout": "1500ms",
                "session": "s-1",
                "language": "pl",
                "script": true
            }
        })
    );
}

#[test]
fn later_option_replaces_earlier_value() {
    let request = Request::program("x").limit(5).limit(7);
    assert_eq!(request.to_value()["options"]["limit"], 7);
}

#[test]
fn each_input_uses_its_own_field() {
    assert_eq!(Request::cursor("c_1").to_value()["cursor"], "c_1");
    assert_eq!(Request::accept("c2").to_value()["accept"], "c2");
    let tree = json!({"nurt_ast": "1.0", "pipeline": []});
    assert_eq!(Request::ast(tree.clone()).to_value()["ast"], tree);
}

#[test]
fn whole_seconds_are_written_in_seconds() {
    assert_eq!(duration_text(Duration::from_secs(120)), "120s");
    assert_eq!(duration_text(Duration::from_millis(250)), "250ms");
    assert_eq!(duration_text(Duration::ZERO), "0s");
}

#[test]
fn fractions_of_a_millisecond_round_up() {
    assert_eq!(duration_text(Duration::from_nanos(1)), "1ms");
    assert_eq!(duration_text(Duration::from_micros(100)), "1ms");
    assert_eq!(duration_text(Duration::from_nanos(1_000_001)), "2ms");
    assert_eq!(duration_text(Duration::from_nanos(1_000_000)), "1ms");
    assert_eq!(duration_text(Duration::new(1, 1)), "1001ms");
    assert!(duration_text(Duration::MAX).ends_with("ms"));
    let request = Request::program("x").timeout(Duration::from_micros(10));
    assert_eq!(request.to_value()["options"]["timeout"], "1ms");
}

#[test]
fn inputs_are_exclusive_and_the_variant_belongs_to_the_program() {
    let value = Request::cursor("c_1").variant(Variant::B).to_value();
    assert_eq!(value["variant"], "b");
    assert!(value.get("program").is_none());
    let value = Request::accept("c1").to_value();
    assert!(value.get("variant").is_none() && value.get("options").is_none());
}

#[test]
fn text_values_keep_multi_byte_characters_and_quotes() {
    let request = Request::program("find \"/home/user/\u{17c}\u{f3}\u{142}w\"")
        .session("sesja-\u{105}")
        .fields(["\u{15b}cie\u{17c}ka"]);
    let parsed: Value = serde_json::from_str(&request.to_json()).unwrap();
    assert_eq!(
        parsed["program"],
        "find \"/home/user/\u{17c}\u{f3}\u{142}w\""
    );
    assert_eq!(parsed["options"]["session"], "sesja-\u{105}");
    assert_eq!(parsed["options"]["fields"][0], "\u{15b}cie\u{17c}ka");
}

#[test]
fn enumerations_use_lowercase_wire_names() {
    assert_eq!(Variant::default().as_str(), "a");
    assert_eq!(Variant::C.as_str(), "c");
    assert_eq!(Format::Text.as_str(), "text");
    assert_eq!(Format::Json.as_str(), "json");
    assert_eq!(Format::Compact.as_str(), "compact");
    assert_eq!(Verbosity::Quiet.as_str(), "quiet");
    assert_eq!(Verbosity::Normal.as_str(), "normal");
    assert_eq!(DiffMode::None.as_str(), "none");
    assert_eq!(DiffMode::Unified.as_str(), "unified");
    assert_eq!(Language::En.as_str(), "en");
}

#[test]
fn json_text_matches_the_value() {
    let request = Request::program("x").limit(3);
    let parsed: Value = serde_json::from_str(&request.to_json()).unwrap();
    assert_eq!(parsed, request.to_value());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
