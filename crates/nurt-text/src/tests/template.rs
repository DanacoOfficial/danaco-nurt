// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-text/src/tests/template.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (template).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn groups(pattern: &str) -> Groups {
    Groups::from_names(regex::Regex::new(pattern).unwrap().capture_names())
}

fn expand(template: &str, pattern: &str, haystack: &str) -> String {
    let regex = regex::Regex::new(pattern).unwrap();
    let template = Template::parse(template, &groups(pattern)).unwrap();
    let mut out = String::new();
    template.expand_into(&regex.captures(haystack).unwrap(), &mut out);
    out
}

fn kind(template: &str, pattern: &str) -> TemplateErrorKind {
    Template::parse(template, &groups(pattern))
        .unwrap_err()
        .kind()
        .clone()
}

#[test]
fn expands_numbered_groups() {
    assert_eq!(expand("$2-$1", r"(\w+) (\w+)", "ab cd"), "cd-ab");
}

#[test]
fn expands_braced_number_before_digits() {
    assert_eq!(expand("${1}0", r"(\d)", "7"), "70");
}

#[test]
fn takes_all_digits_after_dollar_as_number() {
    let pattern = r"(a)(b)(c)(d)(e)(f)(g)(h)(i)(j)(k)(l)";
    assert_eq!(expand("$12", pattern, "abcdefghijkl"), "l");
}

#[test]
fn expands_named_groups() {
    assert_eq!(expand("${year}", r"(?<year>\d{4})", "2026"), "2026");
}

#[test]
fn expands_python_style_named_groups() {
    assert_eq!(expand("<${y}>", r"(?P<y>\d+)", "12"), "<12>");
}

#[test]
fn expands_whole_match_as_group_zero() {
    assert_eq!(expand("[$0]", r"\d+", "x42"), "[42]");
    assert_eq!(expand("[${0}]", r"\d+", "x42"), "[42]");
}

#[test]
fn expands_double_dollar_to_literal_dollar() {
    assert_eq!(expand("$$1 $$$1", r"(\d)", "5"), "$1 $5");
}

#[test]
fn expands_non_participating_group_to_nothing() {
    assert_eq!(expand("<$2>", r"(a)|(b)", "a"), "<>");
}

#[test]
fn expands_fancy_regex_captures() {
    let regex = fancy_regex::Regex::new(r"(\w)\1").unwrap();
    let groups = Groups::from_names(regex.capture_names());
    assert_eq!(groups.count(), 1);
    let template = Template::parse("<$1>", &groups).unwrap();
    let captures = regex.captures("xaay").unwrap().unwrap();
    let mut out = String::new();
    template.expand_into(&captures, &mut out);
    assert_eq!(out, "<a>");
}

#[test]
fn keeps_non_ascii_text_around_references() {
    assert_eq!(expand("café $1 ü", r"(\d)", "3"), "café 3 ü");
}

#[test]
fn rejects_lone_dollar_with_column() {
    let error = Template::parse("ab $x", &groups(r"(a)")).unwrap_err();
    assert_eq!(error.kind(), &TemplateErrorKind::LoneDollar);
    assert_eq!(error.column(), 4);
    assert_eq!(error.offset(), 3);
    assert_eq!(error.code(), ErrorCode::Regex);
}

#[test]
fn rejects_trailing_dollar() {
    assert_eq!(kind("cost $", r"(a)"), TemplateErrorKind::LoneDollar);
}

#[test]
fn counts_column_in_characters() {
    let error = Template::parse("éü$x", &groups(r"(a)")).unwrap_err();
    assert_eq!(error.column(), 3);
    assert_eq!(error.offset(), 4);
}

#[test]
fn rejects_unclosed_brace() {
    assert_eq!(kind("${1", r"(a)"), TemplateErrorKind::Unclosed);
}

#[test]
fn rejects_empty_braces() {
    assert_eq!(kind("${}", r"(a)"), TemplateErrorKind::EmptyReference);
}

#[test]
fn rejects_group_number_above_count() {
    assert_eq!(
        kind("$3", r"(a)(b)"),
        TemplateErrorKind::MissingGroup {
            reference: "3".to_owned(),
            count: 2
        }
    );
}

#[test]
fn rejects_number_too_large_for_usize() {
    let reference = "9".repeat(40);
    assert_eq!(
        kind(&format!("${reference}"), r"(a)"),
        TemplateErrorKind::MissingGroup {
            reference,
            count: 1
        }
    );
}

#[test]
fn rejects_unknown_name_listing_known_names() {
    assert_eq!(
        kind("${b}", r"(?<a>x)(?<c>y)"),
        TemplateErrorKind::UnknownName {
            name: "b".to_owned(),
            names: vec!["a".to_owned(), "c".to_owned()]
        }
    );
}

#[test]
fn rejects_group_reference_for_pattern_without_groups() {
    let error = Template::parse("$1", &Groups::default()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "group 1 at column 1 does not exist; the pattern has no groups"
    );
}

#[test]
fn keeps_dollar_literal_for_pattern_without_groups() {
    let template = Template::parse(
        "${CARGO_TARGET_DIR:-x} $HOME ${} $$ $0 $",
        &Groups::default(),
    )
    .unwrap();
    let regex = regex::Regex::new("a").unwrap();
    let mut out = String::new();
    template.expand_into(&regex.captures("a").unwrap(), &mut out);
    assert_eq!(out, "${CARGO_TARGET_DIR:-x} $HOME ${} $ a $");
}

#[test]
fn describes_every_error_kind() {
    let messages = [
        Template::parse("$", &groups("(a)")).unwrap_err(),
        Template::parse("${", &groups("(a)")).unwrap_err(),
        Template::parse("${}", &groups("(a)")).unwrap_err(),
        Template::parse("$2", &groups("(a)")).unwrap_err(),
        Template::parse("$3", &groups("(a)(b)")).unwrap_err(),
        Template::parse("${x}", &groups("(a)")).unwrap_err(),
        Template::parse("${x}", &groups("(?<y>a)")).unwrap_err(),
    ]
    .map(|error| error.to_string());
    assert_eq!(
        messages,
        [
            "`$` at column 1 starts no group reference; write `$$` for a literal dollar sign",
            "`${` at column 1 is not closed; add `}`",
            "`${}` at column 1 names no group; give a group number or name",
            "group 2 at column 1 does not exist; the pattern has 1 group",
            "group 3 at column 1 does not exist; the pattern has groups 1 to 2",
            "group `x` at column 1 does not exist; the pattern has no named groups",
            "group `x` at column 1 does not exist; known names: y",
        ]
    );
}

#[test]
fn literal_template_keeps_dollar_signs() {
    let template = Template::literal("$1 ${x} $$");
    assert!(template.is_literal());
    let mut out = String::new();
    template.expand_into(
        &regex::Regex::new("a").unwrap().captures("a").unwrap(),
        &mut out,
    );
    assert_eq!(out, "$1 ${x} $$");
}

#[test]
fn empty_literal_template_expands_to_nothing() {
    let template = Template::literal("");
    assert!(template.is_literal());
    let mut out = String::new();
    template.expand_into(
        &regex::Regex::new("a").unwrap().captures("a").unwrap(),
        &mut out,
    );
    assert!(out.is_empty());
}

#[test]
fn template_without_references_is_literal() {
    assert!(
        Template::parse("plain $$", &Groups::default())
            .unwrap()
            .is_literal()
    );
    assert!(
        !Template::parse("$0", &Groups::default())
            .unwrap()
            .is_literal()
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
