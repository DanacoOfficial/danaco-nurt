// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::ansic
// Responsibility:   Decoding of the backslash escapes of `$'...'` strings.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Decoding of the backslash escapes of `$'...'` strings.

/// Reads the hexadecimal digits of the escape and returns their value.
fn hex_value(chars: &[char], pos: &mut usize, max: usize) -> Option<u32> {
    let mut value = 0_u32;
    let mut count = 0;
    while count < max {
        let Some(digit) = chars.get(*pos).and_then(|c| c.to_digit(16)) else {
            break;
        };
        value = value.wrapping_mul(16).wrapping_add(digit);
        *pos += 1;
        count += 1;
    }
    (count > 0).then_some(value)
}

/// Decodes `chars` from `start`.
///
/// With `quoted` the text ends at the first unescaped single quote, and the
/// result holds the index after it; the result is `None` when the quote is
/// missing. Without it the text ends at the end of `chars`.
pub(crate) fn decode(chars: &[char], start: usize, quoted: bool) -> Option<(String, usize)> {
    decode_all(chars, start, quoted).map(|(mut text, end)| {
        // A NUL ends the string, as it does in bash.
        if let Some(nul) = text.find('\0') {
            text.truncate(nul);
        }
        (text, end)
    })
}

/// Decodes all escape sequences of the text from the start position.
fn decode_all(chars: &[char], start: usize, quoted: bool) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut pos = start;
    loop {
        let Some(&c) = chars.get(pos) else {
            return if quoted { None } else { Some((out, pos)) };
        };
        pos += 1;
        match c {
            '\'' if quoted => return Some((out, pos)),
            '\\' => {
                let Some(&escape) = chars.get(pos) else {
                    if quoted {
                        return None;
                    }
                    out.push('\\');
                    return Some((out, pos));
                };
                pos += 1;
                match escape {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    'a' => out.push('\u{7}'),
                    'b' => out.push('\u{8}'),
                    'e' | 'E' => out.push('\u{1b}'),
                    'f' => out.push('\u{c}'),
                    'v' => out.push('\u{b}'),
                    '\\' | '\'' | '"' | '?' => out.push(escape),
                    'x' => match hex_value(chars, &mut pos, 2).and_then(char::from_u32) {
                        Some(ch) => out.push(ch),
                        None => out.push_str("\\x"),
                    },
                    'u' => match hex_value(chars, &mut pos, 4).and_then(char::from_u32) {
                        Some(ch) => out.push(ch),
                        None => out.push_str("\\u"),
                    },
                    'U' => match hex_value(chars, &mut pos, 8).and_then(char::from_u32) {
                        Some(ch) => out.push(ch),
                        None => out.push_str("\\U"),
                    },
                    'c' => match chars.get(pos) {
                        Some(&ch) => {
                            pos += 1;
                            let code = u32::from(ch) & 0x1f;
                            out.push(char::from_u32(code).unwrap_or('\0'));
                        }
                        None => out.push_str("\\c"),
                    },
                    '0'..='7' => {
                        let mut value = escape.to_digit(8).unwrap_or(0);
                        for _ in 0..2 {
                            match chars.get(pos).and_then(|d| d.to_digit(8)) {
                                Some(digit) => {
                                    value = value * 8 + digit;
                                    pos += 1;
                                }
                                None => break,
                            }
                        }
                        out.push(char::from_u32(value & 0xff).unwrap_or('\0'));
                    }
                    other => {
                        out.push('\\');
                        out.push(other);
                    }
                }
            }
            other => out.push(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::decode;

    /// Converts the text to the vector of characters.
    fn chars(text: &str) -> Vec<char> {
        text.chars().collect()
    }

    /// Covers the case: decodes simple escapes.
    #[test]
    fn decodes_simple_escapes() {
        let input = chars("a\\tb\\n\\\\\\'c'rest");
        assert_eq!(decode(&input, 0, true), Some(("a\tb\n\\'c".to_owned(), 12)));
    }

    /// Covers the case: decodes numeric escapes.
    #[test]
    fn decodes_numeric_escapes() {
        let input = chars("\\x41\\101\\u00e9\\cA\\e");
        let (text, _) = decode(&input, 0, false).unwrap();
        assert_eq!(text, "AA\u{e9}\u{1}\u{1b}");
    }

    /// Covers the case: keeps unknown escapes and reports missing quote.
    #[test]
    fn keeps_unknown_escapes_and_reports_missing_quote() {
        assert_eq!(
            decode(&chars("\\q"), 0, false).map(|r| r.0).as_deref(),
            Some("\\q")
        );
        assert_eq!(decode(&chars("abc"), 0, true), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
