// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-syntax::print::literal
// Responsibility:   Canonical spelling of literals, identifiers and names.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Canonical spelling of literals, identifiers and names.

use std::fmt::Write as _;

use nurt_contracts::ast::Ref;
use nurt_contracts::keypath::{KeyPath, KeySegment};

/// Largest integer that canonical JSON represents exactly, `2^53 - 1`.
pub(crate) const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

/// Longest identifier accepted by the lexer, in bytes.
pub(crate) const MAX_IDENTIFIER_LEN: usize = 64;

/// Longest command name: two identifiers joined by `.`.
pub(crate) const MAX_COMMAND_NAME_LEN: usize = 2 * MAX_IDENTIFIER_LEN + 1;

/// Reserved words; never valid as identifiers, command segments or `let` names.
pub(crate) const KEYWORDS: [&str; 8] = ["let", "true", "false", "null", "and", "or", "not", "in"];

/// Largest number of fraction digits in a size such as `1.125kb`.
const MAX_SIZE_FRACTION_DIGITS: u32 = 3;

/// Size units in tie-break order: decimal before binary, larger before smaller.
const SIZE_UNITS: [(&str, u64); 9] = [
    ("tb", 1_000_000_000_000),
    ("gb", 1_000_000_000),
    ("mb", 1_000_000),
    ("kb", 1_000),
    ("b", 1),
    ("tib", 1 << 40),
    ("gib", 1 << 30),
    ("mib", 1 << 20),
    ("kib", 1 << 10),
];

/// Duration units from the largest, in milliseconds.
const DURATION_UNITS: [(&str, u64); 5] = [
    ("d", 86_400_000),
    ("h", 3_600_000),
    ("m", 60_000),
    ("s", 1_000),
    ("ms", 1),
];

/// Regular expression flags in canonical order.
const REGEX_FLAGS: &str = "imsx";

/// Returns `true` for `[a-z][a-z0-9_]*` of at most [`MAX_IDENTIFIER_LEN`]
/// bytes; reserved words match.
pub(crate) fn is_identifier_shape(text: &str) -> bool {
    let mut chars = text.chars();
    let first = chars.next().is_some_and(|c| c.is_ascii_lowercase());
    first
        && text.len() <= MAX_IDENTIFIER_LEN
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Returns `true` for a reserved word.
pub(crate) fn is_keyword(text: &str) -> bool {
    KEYWORDS.contains(&text)
}

/// Returns `true` for an identifier that is not a reserved word.
pub(crate) fn is_identifier(text: &str) -> bool {
    is_identifier_shape(text) && !is_keyword(text)
}

/// Returns `true` for a command name: identifiers joined by `.`.
pub(crate) fn is_command_name(text: &str) -> bool {
    text.len() <= MAX_COMMAND_NAME_LEN && text.split('.').all(is_identifier)
}

/// Returns `true` when an integer lies within `0..=2^53 - 1`.
pub(crate) fn is_safe_integer(value: i64) -> bool {
    u64::try_from(value).is_ok_and(|v| v <= MAX_SAFE_INTEGER)
}

/// Spells a text literal.
///
/// The raw form `r#"…"#` is chosen when the text contains `"` or `\` and no
/// control character (Unicode category Cc) other than tab and line feed; the
/// number of `#` is the smallest one for which `"` followed by that many `#`
/// does not occur in the text. Otherwise the quoted form escapes `\ " LF CR
/// TAB NUL` with their short escapes and every other control character as
/// `\u{hex}`.
pub(crate) fn text(value: &str) -> String {
    let needs_escape = value.contains(['"', '\\']);
    let raw_safe = !value
        .chars()
        .any(|c| c.is_control() && c != '\t' && c != '\n');
    if needs_escape && raw_safe {
        raw_text(value)
    } else {
        quoted_text(value)
    }
}

/// Spells a text literal on one line: as [`text`], except that a text with a
/// tab or a line feed is quoted with escapes, so that a message that shows a
/// program on one line shows it as it reads back.
pub(crate) fn text_on_one_line(value: &str) -> String {
    if value.contains(['\t', '\n']) {
        quoted_text(value)
    } else {
        text(value)
    }
}

/// Spells the text literal of an expression. In the quoted form the
/// characters `{@` are written `{{@`, because `{@` starts a place for a value
/// there; the raw form holds no places. `one_line` spells it as
/// [`text_on_one_line`].
pub(crate) fn text_value(value: &str, one_line: bool) -> String {
    let spelled = if one_line {
        text_on_one_line(value)
    } else {
        text(value)
    };
    if spelled.starts_with('"') {
        spelled.replace("{@", "{{@")
    } else {
        spelled
    }
}

/// Spells the bytes literal `b"…"` of `value`: printable ASCII characters as
/// they are, `\\`, `\"`, `\n`, `\r` and `\t` as escapes and every other byte
/// as `\xNN`.
pub(crate) fn bytes_value(value: &[u8]) -> String {
    let mut spelled = String::with_capacity(value.len() + 3);
    spelled.push_str("b\"");
    for &byte in value {
        match byte {
            b'\\' => spelled.push_str("\\\\"),
            b'"' => spelled.push_str("\\\""),
            b'\n' => spelled.push_str("\\n"),
            b'\r' => spelled.push_str("\\r"),
            b'\t' => spelled.push_str("\\t"),
            0x20..=0x7e => spelled.push(char::from(byte)),
            other => spelled.push_str(&format!("\\x{other:02x}")),
        }
    }
    spelled.push('"');
    spelled
}

/// Spells the call `format(template, @a, @b…)` as a text with places for
/// values, `"{@a}-{@b}"`, when the template has only plain `{}` placeholders
/// and one reference for each. `None` when the call has another form or when
/// the text could not be read back as the same call: a literal `{` directly
/// before a place would read as the start of `{{@`.
pub(crate) fn interpolated(template: &str, references: &[&Ref]) -> Option<String> {
    let mut items: Vec<(String, Option<&Ref>)> = vec![(String::new(), None)];
    let mut places = references.iter();
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek().copied()) {
            ('{', Some('{')) => {
                chars.next();
                push_literal(&mut items, '{');
            }
            ('}', Some('}')) => {
                chars.next();
                push_literal(&mut items, '}');
            }
            ('{', Some('}')) => {
                chars.next();
                let reference: &Ref = places.next()?;
                if items.last().is_some_and(|(chunk, _)| chunk.ends_with('{')) {
                    return None;
                }
                items.push((String::new(), Some(reference)));
                items.push((String::new(), None));
            }
            ('{' | '}', _) => return None,
            (other, _) => push_literal(&mut items, other),
        }
    }
    if places.next().is_some() {
        return None;
    }
    let mut spelled = String::from("\"");
    for (chunk, reference) in &items {
        match reference {
            None => {
                let quoted = quoted_text(chunk);
                let inner = quoted.get(1..quoted.len() - 1)?;
                spelled.push_str(&inner.replace("{@", "{{@"));
            }
            Some(reference) => {
                if !is_identifier(&reference.name)
                    || !reference.fields.iter().all(|f| is_identifier(f))
                {
                    return None;
                }
                spelled.push_str("{@");
                spelled.push_str(&reference.name);
                for field in &reference.fields {
                    spelled.push('.');
                    spelled.push_str(field);
                }
                spelled.push('}');
            }
        }
    }
    spelled.push('"');
    Some(spelled)
}

/// Appends the character to the literal items.
fn push_literal(items: &mut [(String, Option<&Ref>)], c: char) {
    if let Some((chunk, _)) = items.last_mut() {
        chunk.push(c);
    }
}

/// Returns the value as a raw text literal.
fn raw_text(value: &str) -> String {
    let mut hashes = String::new();
    while value.contains(&format!("\"{hashes}")) {
        hashes.push('#');
    }
    format!("r{hashes}\"{value}\"{hashes}")
}

/// Returns the value as a quoted text literal.
fn quoted_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            c if c.is_control() => {
                write!(out, "\\u{{{:x}}}", u32::from(c)).ok();
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Spells a map key: the identifier when it has the identifier shape,
/// reserved words included, otherwise a text literal.
pub(crate) fn map_key(key: &str) -> String {
    if is_identifier_shape(key) {
        key.to_owned()
    } else {
        text(key)
    }
}

/// Problem that makes a regular expression pattern unprintable, if any.
pub(crate) fn regex_problem(pattern: &str, flags: &str) -> Option<&'static str> {
    if pattern.is_empty() {
        return Some("has an empty pattern; `//` is not a regular expression");
    }
    if pattern.contains(['\n', '\r']) {
        return Some("contains a line break; a regular expression is written on one line");
    }
    if !canonical_flags(flags).eq(flags.chars()) {
        return Some("has flags outside `imsx` or out of order; write them in the order `imsx`");
    }
    let mut backslashes = 0_usize;
    for c in pattern.chars() {
        if c == '/' && backslashes % 2 == 1 {
            return Some("has an odd number of `\\` before `/`; double the backslash");
        }
        backslashes = if c == '\\' { backslashes + 1 } else { 0 };
    }
    if backslashes % 2 == 1 {
        return Some("ends with an odd number of `\\`; double the last backslash");
    }
    None
}

/// Returns the flags in their canonical order.
fn canonical_flags(flags: &str) -> impl Iterator<Item = char> + '_ {
    REGEX_FLAGS.chars().filter(|flag| flags.contains(*flag))
}

/// Spells a regular expression: `/pattern/flags` with every `/` of the
/// pattern written `\/` and the known flags in the order `imsx`.
pub(crate) fn regex(pattern: &str, flags: &str) -> String {
    let mut out = String::with_capacity(pattern.len() + flags.len() + 2);
    out.push('/');
    for c in pattern.chars() {
        if c == '/' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('/');
    out.extend(canonical_flags(flags));
    out
}

/// Spells a number with a fraction: the shortest decimal that reads back to
/// the same value, always with a fractional part and never with an exponent.
///
/// Non-finite values have no spelling and print as `null`.
pub(crate) fn number(value: f64) -> String {
    if !value.is_finite() {
        return "null".to_owned();
    }
    if value == 0.0 {
        return "0.0".to_owned();
    }
    let mut out = value.to_string();
    if !out.contains('.') {
        out.push_str(".0");
    }
    out
}

/// Spells a size in bytes: the shortest of `n<unit>` and `n.f<unit>` whose
/// value is exactly `bytes`; ties prefer decimal units, then larger units.
pub(crate) fn size(bytes: u64) -> String {
    let mut best: Option<String> = None;
    for (unit, factor) in SIZE_UNITS {
        let Some(candidate) = size_in_unit(bytes, unit, factor) else {
            continue;
        };
        if best.as_ref().is_none_or(|b| candidate.len() < b.len()) {
            best = Some(candidate);
        }
    }
    best.unwrap_or_else(|| format!("{bytes}b"))
}

/// Returns the size in the unit, if it is exact.
fn size_in_unit(bytes: u64, unit: &str, factor: u64) -> Option<String> {
    let factor = u128::from(factor);
    (0..=MAX_SIZE_FRACTION_DIGITS).find_map(|digits| {
        let scale = 10_u128.pow(digits);
        let scaled = u128::from(bytes) * scale;
        if scaled % factor != 0 {
            return None;
        }
        let units = scaled / factor;
        Some(if digits == 0 {
            format!("{units}{unit}")
        } else {
            let width = usize::try_from(digits).unwrap_or_default();
            format!(
                "{}.{:0width$}{unit}",
                units / scale,
                units % scale,
                width = width
            )
        })
    })
}

/// Spells a duration in milliseconds: units `d h m s ms`, each at most once,
/// greedy from the largest; `0s` for zero.
pub(crate) fn duration(millis: u64) -> String {
    if millis == 0 {
        return "0s".to_owned();
    }
    let mut out = String::new();
    let mut rest = millis;
    for (unit, factor) in DURATION_UNITS {
        let count = rest / factor;
        if count > 0 {
            write!(out, "{count}{unit}").ok();
            rest %= factor;
        }
    }
    out
}

/// Spells one member name of a key path, quoted as `["…"]` when the bare
/// form would be read differently.
pub(crate) fn key_name(name: &str) -> String {
    KeyPath::new(None, vec![KeySegment::Key(name.to_owned())]).map_or_else(
        |_| format!("[{}]", quoted_text(name)),
        |key| key.to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that spelling each case gives the expected text.
    fn check<T: Copy + std::fmt::Debug>(cases: &[(T, &str)], spell: impl Fn(T) -> String) -> bool {
        for (input, expected) in cases {
            assert_eq!(spell(*input), *expected, "{input:?}");
        }
        true
    }

    /// Covers the case: text uses short escapes and minimal unicode escapes.
    #[test]
    fn text_uses_short_escapes_and_minimal_unicode_escapes() {
        assert!(check(
            &[
                ("a\nb\tc", r#""a\nb\tc""#),
                ("\r\0", r#""\r\0""#),
                ("\u{7}\u{1b}\u{85}", r#""\u{7}\u{1b}\u{85}""#),
                ("Zürich", "\"Zürich\""),
                ("a\"\r", r#""a\"\r""#),
                ("\\\u{0}", r#""\\\0""#),
            ],
            text,
        ));
    }

    #[test]
    fn text_prefers_raw_form_with_the_fewest_hashes() {
        assert!(check(
            &[
                (r"C:\proj", r#"r"C:\proj""#),
                (r#"import "fmt""#, r##"r#"import "fmt""#"##),
                ("a\"#b", "r##\"a\"#b\"##"),
            ],
            text,
        ));
    }

    /// Covers the case: a text with a line break keeps the raw form, and the
    /// form on one line quotes it with escapes.
    #[test]
    fn text_with_a_line_break_and_a_quote_is_quoted_on_one_line() {
        assert!(check(
            &[("one \"1\"\ntwo\t", "r#\"one \"1\"\ntwo\t\"#")],
            text,
        ));
        assert!(check(
            &[("one \"1\"\ntwo\t", r#""one \"1\"\ntwo\t""#)],
            text_on_one_line,
        ));
    }

    #[test]
    fn text_value_doubles_the_open_brace_of_a_place_in_the_quoted_form() {
        check(
            &[
                ("a{@b", r#""a{{@b""#),
                ("a{b}", r#""a{b}""#),
                (r#"{@"x""#, r##"r#"{@"x""#"##),
            ],
            |value| text_value(value, false),
        );
    }

    /// Covers the case: map key is identifier or text.
    #[test]
    fn map_key_is_identifier_or_text() {
        let long = "a".repeat(MAX_IDENTIFIER_LEN + 1);
        let long_text = text(&long);
        assert!(check(
            &[
                ("replace", "replace"),
                ("in", "in"),
                ("key with space", "\"key with space\""),
                ("Upper", "\"Upper\""),
                (long.as_str(), long_text.as_str()),
            ],
            map_key,
        ));
    }

    /// Covers the case: regex escapes slashes and orders flags.
    #[test]
    fn regex_escapes_slashes_and_orders_flags() {
        assert_eq!(regex("oldName\\(", ""), "/oldName\\(/");
        assert_eq!(regex("a/b", "xi"), "/a\\/b/ix");
        let printable = [("a/b", "ix"), ("a\\\\/b\\\\", "")];
        for (pattern, flags) in printable {
            assert_eq!(regex_problem(pattern, flags), None, "{pattern:?}");
        }
        let unprintable = [
            ("a", "xi"),
            ("a", "u"),
            ("", ""),
            ("a\nb", ""),
            ("a\\/b", ""),
            ("a\\", ""),
        ];
        for (pattern, flags) in unprintable {
            assert!(
                regex_problem(pattern, flags).is_some(),
                "{pattern:?} {flags:?}"
            );
        }
    }

    /// Covers the case: number is shortest without exponent.
    #[test]
    fn number_is_shortest_without_exponent() {
        check(
            &[
                (3.0, "3.0"),
                (0.25, "0.25"),
                (0.1, "0.1"),
                (1e21, "1000000000000000000000.0"),
                (-0.0, "0.0"),
                (f64::NAN, "null"),
            ],
            number,
        );
        let tiny = number(5e-324);
        assert!(tiny.starts_with("0.000") && tiny.ends_with('5'));
        assert_eq!(tiny.parse::<f64>().ok(), Some(5e-324));
    }

    /// Covers the case: size picks shortest spelling with decimal and larger unit ties.
    #[test]
    fn size_picks_shortest_spelling_with_decimal_and_larger_unit_ties() {
        check(
            &[
                (0, "0b"),
                (1, "1b"),
                (512, "512b"),
                (1000, "1kb"),
                (1024, "1kib"),
                (1500, "1.5kb"),
                (1536, "1536b"),
                (2_000, "2kb"),
                (1_088, "1088b"),
                (1_125, "1125b"),
                (1_000_000, "1mb"),
                (1_572_864, "1.5mib"),
                (10 * 1024 * 1024, "10mib"),
                (1_234_500, "1234.5kb"),
                (1_000_100, "1000.1kb"),
                (1_000_001, "1000001b"),
                (1_000_000_000_000, "1tb"),
            ],
            size,
        );
        assert_eq!(size(u64::MAX), format!("{}b", u64::MAX));
    }

    /// Covers the case: duration is greedy without weeks.
    #[test]
    fn duration_is_greedy_without_weeks() {
        assert!(check(
            &[
                (0, "0s"),
                (250, "250ms"),
                (90_000, "1m30s"),
                (86_400_000, "1d"),
                (7 * 86_400_000, "7d"),
                (5_400_000, "1h30m"),
                (90_061_001, "1d1h1m1s1ms"),
            ],
            duration,
        ));
    }

    /// Covers the case: identifiers and command names.
    #[test]
    fn identifiers_and_command_names() {
        let identifiers = [
            ("exit_code", true),
            ("in", false),
            ("Name", false),
            ("1a", false),
            ("", false),
        ];
        for (name, valid) in identifiers {
            assert_eq!(is_identifier(name), valid, "{name:?}");
        }
        assert!(is_identifier_shape("in"));
        let commands = [
            ("git.status", true),
            ("git..status", false),
            ("not.status", false),
        ];
        for (name, valid) in commands {
            assert_eq!(is_command_name(name), valid, "{name:?}");
        }
        assert!(is_safe_integer(9_007_199_254_740_991));
        assert!(!is_safe_integer(9_007_199_254_740_992));
        assert!(!is_safe_integer(-1));
    }

    /// Covers the case: key name quotes names with separators.
    #[test]
    fn key_name_quotes_names_with_separators() {
        assert_eq!(key_name("scripts"), "scripts");
        assert!(key_name("a.b").starts_with('['));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
