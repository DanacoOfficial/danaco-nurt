// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::readline::keys
// Responsibility:   Key sequences of the line editor: reading the notation of `bind` and printing it back.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Key sequences of the line editor: reading the notation of `bind` and of the
//! init file (`"\C-x\C-r"`, `Control-a`, `\M-x`) and printing it back.

/// The escape character.
const ESCAPE: u8 = 27;

/// Reads the text of a key sequence or of a macro, with the escapes of the
/// init file: `\C-x`, `\M-x`, `\e`, `\\`, `\"`, `\'`, `\a`, `\b`, `\d`, `\f`,
/// `\n`, `\r`, `\t`, `\v`, `\nnn` and `\xHH`. A meta key becomes the escape
/// character followed by the key.
pub(crate) fn translate(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(&c) = bytes.get(i) {
        i += 1;
        if c != b'\\' {
            out.push(c);
            continue;
        }
        let Some(&escaped) = bytes.get(i) else {
            out.push(c);
            continue;
        };
        i += 1;
        match escaped {
            b'C' if bytes.get(i) == Some(&b'-') => {
                i += 1;
                let (key, used) = translate_one(bytes.get(i..).unwrap_or_default());
                i += used;
                out.extend(control(&key));
            }
            b'M' if bytes.get(i) == Some(&b'-') => {
                i += 1;
                let (key, used) = translate_one(bytes.get(i..).unwrap_or_default());
                i += used;
                out.push(ESCAPE);
                out.extend(key);
            }
            b'e' | b'E' => out.push(ESCAPE),
            b'a' => out.push(7),
            b'b' => out.push(8),
            b'd' => out.push(127),
            b'f' => out.push(12),
            b'n' => out.push(10),
            b'r' => out.push(13),
            b't' => out.push(9),
            b'v' => out.push(11),
            b'0'..=b'7' => {
                let mut value = u32::from(escaped - b'0');
                let mut digits = 1;
                while digits < 3
                    && let Some(&digit) = bytes.get(i)
                    && (b'0'..=b'7').contains(&digit)
                {
                    value = value * 8 + u32::from(digit - b'0');
                    i += 1;
                    digits += 1;
                }
                out.push(u8::try_from(value & 0xff).unwrap_or(0));
            }
            b'x' => {
                let mut value = 0u32;
                let mut digits = 0;
                while digits < 2
                    && let Some(&digit) = bytes.get(i)
                    && digit.is_ascii_hexdigit()
                {
                    value = value * 16 + char::from(digit).to_digit(16).unwrap_or(0);
                    i += 1;
                    digits += 1;
                }
                if digits == 0 {
                    out.extend(b"\\x");
                } else {
                    out.push(u8::try_from(value & 0xff).unwrap_or(0));
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// Reads one key at the start of `bytes`, which may itself be escaped; returns
/// the bytes it stands for and the number of bytes it used.
fn translate_one(bytes: &[u8]) -> (Vec<u8>, usize) {
    if bytes.first() == Some(&b'\\') && bytes.len() > 1 {
        let second = bytes.get(1).copied().unwrap_or_default();
        let length = match second {
            b'C' | b'M' if bytes.get(2) == Some(&b'-') => {
                let (_, used) = translate_one(bytes.get(3.min(bytes.len())..).unwrap_or_default());
                3 + used
            }
            b'0'..=b'7' => {
                1 + bytes
                    .get(1..)
                    .unwrap_or_default()
                    .iter()
                    .take(3)
                    .take_while(|b| (b'0'..=b'7').contains(*b))
                    .count()
            }
            b'x' => {
                2 + bytes
                    .get(2..)
                    .unwrap_or_default()
                    .iter()
                    .take(2)
                    .take_while(|b| b.is_ascii_hexdigit())
                    .count()
            }
            _ => 2,
        };
        let length = length.min(bytes.len());
        let text = String::from_utf8_lossy(bytes.get(..length).unwrap_or_default()).into_owned();
        return (translate(&text), length);
    }
    match bytes.first() {
        Some(&c) => (vec![c], 1),
        None => (Vec::new(), 0),
    }
}

/// Applies the control modifier to a key.
fn control(key: &[u8]) -> Vec<u8> {
    match key {
        [b'?'] => vec![127],
        [c] => vec![c.to_ascii_uppercase() & 0x1f],
        [ESCAPE, rest @ ..] => {
            let mut out = vec![ESCAPE];
            out.extend(control(rest));
            out
        }
        other => other.to_vec(),
    }
}

/// Reads a key name of the init file such as `Control-a`, `M-x`, `RET` or
/// `Rubout`; returns `None` for a name that is not a key.
pub(crate) fn key_name(name: &str) -> Option<Vec<u8>> {
    let lower = name.to_ascii_lowercase();
    let mut rest = name;
    let mut lower_rest = lower.as_str();
    let (mut ctrl, mut meta) = (false, false);
    loop {
        if let Some(stripped) = lower_rest
            .strip_prefix("control-")
            .or_else(|| lower_rest.strip_prefix("c-"))
        {
            ctrl = true;
            rest = &rest[rest.len() - stripped.len()..];
            lower_rest = stripped;
        } else if let Some(stripped) = lower_rest
            .strip_prefix("meta-")
            .or_else(|| lower_rest.strip_prefix("m-"))
        {
            meta = true;
            rest = &rest[rest.len() - stripped.len()..];
            lower_rest = stripped;
        } else {
            break;
        }
    }
    let base: Vec<u8> = match lower_rest {
        "del" | "rubout" => vec![127],
        "esc" | "escape" => vec![ESCAPE],
        "lfd" | "newline" => vec![10],
        "ret" | "return" => vec![13],
        "spc" | "space" => vec![b' '],
        "tab" => vec![9],
        _ if rest.chars().count() == 1 => rest.as_bytes().to_vec(),
        _ => return None,
    };
    let mut key = if ctrl { control(&base) } else { base };
    if meta {
        key.insert(0, ESCAPE);
    }
    Some(key)
}

/// Prints a key sequence in the notation of `bind -p`.
pub(crate) fn untranslate(keys: &[u8]) -> String {
    let mut out = String::new();
    for &key in keys {
        untranslate_key(key, &mut out);
    }
    out
}

/// Converts the key code to the text of the key sequence.
fn untranslate_key(key: u8, out: &mut String) {
    let mut key = key;
    if key >= 128 {
        out.push_str("\\M-");
        key -= 128;
    }
    match key {
        ESCAPE => out.push_str("\\e"),
        127 => out.push_str("\\C-?"),
        0..=31 => {
            out.push_str("\\C-");
            out.push(char::from((key | 0x40).to_ascii_lowercase()));
        }
        b'\\' => out.push_str("\\\\"),
        b'"' => out.push_str("\\\""),
        other => out.push(char::from(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::{key_name, translate, untranslate};

    /// Covers the case: translates escapes.
    #[test]
    fn translates_escapes() {
        assert_eq!(translate("\\C-x\\C-r"), [24, 18]);
        assert_eq!(translate("\\M-z"), [27, b'z']);
        assert_eq!(translate("\\e[A"), [27, b'[', b'A']);
        assert_eq!(translate("\\C-?"), [127]);
        assert_eq!(translate("\\101\\x41"), [b'A', b'A']);
    }

    /// Covers the case: prints keys back.
    #[test]
    fn prints_keys_back() {
        assert_eq!(untranslate(&[24, 18, 27, b'z']), "\\C-x\\C-r\\ez");
        assert_eq!(untranslate(&[127, b'"', b'\\']), "\\C-?\\\"\\\\");
    }

    /// Covers the case: reads key names.
    #[test]
    fn reads_key_names() {
        assert_eq!(key_name("Control-a"), Some(vec![1]));
        assert_eq!(key_name("M-b"), Some(vec![27, b'b']));
        assert_eq!(key_name("RET"), Some(vec![13]));
        assert_eq!(key_name("nosuchkey"), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
