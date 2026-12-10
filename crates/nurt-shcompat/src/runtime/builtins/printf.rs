// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::builtins::printf
// Responsibility:   The formatting engine of `printf` and the backslash escapes of `echo`.
// Dependencies:     expand, prompt
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The formatting engine of `printf` and the backslash escapes of `echo`.

/// The result of formatting.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Formatted {
    /// The bytes to write.
    pub(crate) bytes: Vec<u8>,
    /// The exit status: 1 after an invalid number or directive.
    pub(crate) status: i32,
    /// The error messages, without the name of the command.
    pub(crate) errors: Vec<String>,
}

/// Appends the character to the output as UTF-8 bytes.
fn push_char(out: &mut Vec<u8>, c: char) {
    let mut buffer = [0_u8; 4];
    out.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
}

/// Reads the hexadecimal digits of the escape.
fn hex_digits(chars: &[char], pos: &mut usize, max: usize) -> Option<u32> {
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

/// Reads the octal digits of the escape.
fn octal_digits(chars: &[char], pos: &mut usize, max: usize, first: Option<u32>) -> u32 {
    let mut value = first.unwrap_or(0);
    let mut count = usize::from(first.is_some());
    while count < max {
        let Some(digit) = chars.get(*pos).and_then(|c| c.to_digit(8)) else {
            break;
        };
        value = value * 8 + digit;
        *pos += 1;
        count += 1;
    }
    value
}

/// Decodes the backslash escapes of `echo -e` and of `printf %b`.
///
/// Returns the bytes and whether `\c` ended the output. With `format` the
/// rules of a `printf` format apply: `\nnn` is an octal escape and `\c` is
/// not special.
pub(crate) fn decode_backslashes(text: &str, format: bool) -> (Vec<u8>, bool) {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(&c) = chars.get(pos) {
        pos += 1;
        if c != '\\' {
            push_char(&mut out, c);
            continue;
        }
        let Some(&escape) = chars.get(pos) else {
            out.push(b'\\');
            break;
        };
        pos += 1;
        match escape {
            'a' => out.push(7),
            'b' => out.push(8),
            'e' | 'E' => out.push(0x1b),
            'f' => out.push(12),
            'n' => out.push(b'\n'),
            'r' => out.push(b'\r'),
            't' => out.push(b'\t'),
            'v' => out.push(11),
            '\\' => out.push(b'\\'),
            '\'' if format => out.push(b'\''),
            '"' if format => out.push(b'"'),
            '?' if format => out.push(b'?'),
            'c' if !format => return (out, true),
            '0' => {
                // In a format the escape has three digits at most; `%b` and
                // `echo -e` read up to three digits after the zero.
                let value = octal_digits(&chars, &mut pos, if format { 2 } else { 3 }, None);
                out.push(u8::try_from(value & 0xff).unwrap_or(0));
            }
            '1'..='7' => {
                let first = escape.to_digit(8);
                let value = octal_digits(&chars, &mut pos, 3, first);
                out.push(u8::try_from(value & 0xff).unwrap_or(0));
            }
            'x' => match hex_digits(&chars, &mut pos, 2) {
                Some(value) => out.push(u8::try_from(value & 0xff).unwrap_or(0)),
                None => out.extend_from_slice(b"\\x"),
            },
            'u' | 'U' => {
                let max = if escape == 'u' { 4 } else { 8 };
                match hex_digits(&chars, &mut pos, max).and_then(char::from_u32) {
                    Some(ch) => push_char(&mut out, ch),
                    None => {
                        out.push(b'\\');
                        push_char(&mut out, escape);
                    }
                }
            }
            other => {
                out.push(b'\\');
                push_char(&mut out, other);
            }
        }
    }
    (out, false)
}

/// The flags, width and precision of one conversion.
#[derive(Debug, Default, Clone)]
struct Spec {
    left: bool,
    plus: bool,
    space: bool,
    alternate: bool,
    zero: bool,
    width: usize,
    precision: Option<usize>,
    /// Whether the locale counts characters; otherwise bytes are counted.
    utf8: bool,
}

/// Pads the text to the width of the specification.
fn pad(text: &[u8], spec: &Spec, numeric: bool) -> Vec<u8> {
    let length = if spec.utf8 {
        String::from_utf8_lossy(text).chars().count()
    } else {
        text.len()
    };
    if length >= spec.width {
        return text.to_vec();
    }
    let fill = spec.width - length;
    let mut out = Vec::with_capacity(spec.width);
    if spec.left {
        out.extend_from_slice(text);
        out.extend(std::iter::repeat_n(b' ', fill));
    } else if spec.zero && numeric {
        let sign_length = text
            .iter()
            .take_while(|b| matches!(b, b'+' | b'-' | b' '))
            .count();
        let unsigned = text.get(sign_length..).unwrap_or_default();
        let prefix_length = if unsigned.starts_with(b"0x") || unsigned.starts_with(b"0X") {
            2
        } else {
            0
        };
        let split = sign_length + prefix_length;
        out.extend_from_slice(text.get(..split).unwrap_or_default());
        out.extend(std::iter::repeat_n(b'0', fill));
        out.extend_from_slice(text.get(split..).unwrap_or_default());
    } else {
        out.extend(std::iter::repeat_n(b' ', fill));
        out.extend_from_slice(text);
    }
    out
}

/// Parses an integer argument as `printf` does: C-style constants and the
/// character code of `'c`. The text of the number that is not valid is
/// reported with the value that was read.
fn parse_integer(argument: &str) -> (i128, Option<String>) {
    let trimmed = argument.trim();
    if let Some(rest) = trimmed
        .strip_prefix('\'')
        .or_else(|| trimmed.strip_prefix('"'))
    {
        return (
            rest.chars().next().map_or(0, |c| i128::from(u32::from(c))),
            None,
        );
    }
    if trimmed.is_empty() {
        return (0, None);
    }
    let (negative, body) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let (radix, digits) =
        if let Some(hex) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
            (16, hex)
        } else if body.len() > 1 && body.starts_with('0') {
            (8, &body[1..])
        } else {
            (10, body)
        };
    let valid: String = digits.chars().take_while(|c| c.is_digit(radix)).collect();
    let value = i128::from_str_radix(&valid, radix).unwrap_or(0);
    let value = if negative { -value } else { value };
    if valid.len() == digits.len() && !digits.is_empty() {
        (value, None)
    } else if digits.is_empty() && radix != 10 {
        (0, None)
    } else {
        (value, Some(format!("{argument}: invalid number")))
    }
}

/// Parses the floating point argument.
fn parse_float(argument: &str) -> (f64, Option<String>) {
    let trimmed = argument.trim();
    if let Some(rest) = trimmed
        .strip_prefix('\'')
        .or_else(|| trimmed.strip_prefix('"'))
    {
        return (
            rest.chars().next().map_or(0.0, |c| f64::from(u32::from(c))),
            None,
        );
    }
    if trimmed.is_empty() {
        return (0.0, None);
    }
    match trimmed.parse::<f64>() {
        Ok(value) => (value, None),
        Err(_) => {
            let (integer, error) = parse_integer(trimmed);
            if error.is_none() {
                (integer as f64, None)
            } else {
                (0.0, Some(format!("{argument}: invalid number")))
            }
        }
    }
}

/// Formats the value in the exponent notation.
fn format_exponent(value: f64, precision: usize, upper: bool) -> String {
    if !value.is_finite() {
        return format_special(value, upper);
    }
    let mut text = format!("{value:.precision$e}");
    // Rust writes `1.5e0`; C writes `1.5e+00`.
    if let Some(index) = text.find('e') {
        let mantissa = text[..index].to_owned();
        let exponent: i32 = text[index + 1..].parse().unwrap_or(0);
        text = format!(
            "{mantissa}e{}{:02}",
            if exponent < 0 { '-' } else { '+' },
            exponent.abs()
        );
    }
    if upper { text.to_uppercase() } else { text }
}

/// Formats the infinite or the undefined value.
fn format_special(value: f64, upper: bool) -> String {
    let text = if value.is_nan() {
        "nan"
    } else if value < 0.0 {
        "-inf"
    } else {
        "inf"
    };
    if upper {
        text.to_uppercase()
    } else {
        text.to_owned()
    }
}

/// Formats the value in the general notation.
fn format_general(value: f64, precision: usize, upper: bool, alternate: bool) -> String {
    if !value.is_finite() {
        return format_special(value, upper);
    }
    let precision = precision.max(1);
    if value == 0.0 {
        return if alternate {
            format!("{:.*}", precision - 1, 0.0)
        } else {
            "0".to_owned()
        };
    }
    let exponent = {
        let text = format!("{:.*e}", precision - 1, value);
        text.split('e')
            .nth(1)
            .and_then(|e| e.parse::<i32>().ok())
            .unwrap_or(0)
    };
    let mut text = if exponent < -4 || exponent >= i32::try_from(precision).unwrap_or(6) {
        format_exponent(value, precision - 1, upper)
    } else {
        let decimals =
            usize::try_from(i32::try_from(precision).unwrap_or(6) - 1 - exponent).unwrap_or(0);
        format!("{value:.decimals$}")
    };
    if !alternate {
        let (mantissa, suffix) = match text.find(['e', 'E']) {
            Some(index) => (text[..index].to_owned(), text[index..].to_owned()),
            None => (text.clone(), String::new()),
        };
        let trimmed = if mantissa.contains('.') {
            mantissa
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
        } else {
            mantissa
        };
        text = format!("{trimmed}{suffix}");
    }
    text
}

/// Quotes the argument for the shell.
fn quote_argument(argument: &str, utf8: bool) -> String {
    if argument.is_empty() {
        return "''".to_owned();
    }
    if argument.chars().any(char::is_control) || (!utf8 && !argument.is_ascii()) {
        return ansi_quote(argument, utf8);
    }
    let mut out = String::new();
    let mut previous = None;
    for (index, c) in argument.chars().enumerate() {
        let plain = c.is_ascii_alphanumeric()
            || matches!(c, '_' | '-' | '.' | '/' | ':' | '@' | '%' | '+' | '=')
            || !c.is_ascii()
            // A tilde is quoted where tilde expansion could apply, and a `#`
            // where it would start a comment.
            || (c == '~' && index > 0 && !matches!(previous, Some(':' | '=')))
            || (c == '#' && index > 0);
        if !plain {
            out.push('\\');
        }
        out.push(c);
        previous = Some(c);
    }
    out
}

/// Quotes text with control characters in the form `$'...'`; outside a UTF-8
/// locale the bytes of other characters are written as octal escapes.
fn ansi_quote(argument: &str, utf8: bool) -> String {
    let mut out = String::from("$'");
    for c in argument.chars() {
        match c {
            '\'' => out.push_str("\\'"),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\u{1b}' => out.push_str("\\E"),
            '\u{7}' => out.push_str("\\a"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\u{b}' => out.push_str("\\v"),
            c if c.is_control() => out.push_str(&format!("\\{:03o}", u32::from(c))),
            c if !utf8 && !c.is_ascii() => {
                for byte in c.to_string().bytes() {
                    out.push_str(&format!("\\{byte:03o}"));
                }
            }
            other => out.push(other),
        }
    }
    out.push('\'');
    out
}

/// Formats `args` with the `printf` format `format`.
///
/// The format is used again while arguments remain. `time` returns the text
/// for the conversion `%(...)T` from the format and the time argument.
pub(crate) fn format(
    format: &str,
    args: &[String],
    time: &dyn Fn(&str, Option<i64>) -> String,
    utf8: bool,
) -> Formatted {
    let mut result = Formatted::default();
    let mut index = 0;
    loop {
        let before = index;
        let stop = format_once(format, args, &mut index, time, utf8, &mut result);
        if stop || index >= args.len() || index == before {
            break;
        }
    }
    result
}

/// Returns the next argument of the format.
fn next_argument<'a>(args: &'a [String], index: &mut usize) -> Option<&'a str> {
    let argument = args.get(*index).map(String::as_str);
    if argument.is_some() {
        *index += 1;
    }
    argument
}

#[allow(
    clippy::cognitive_complexity,
    reason = "the function handles the cases of the syntax or of the command one after another"
)]
/// Formats the arguments once with the format.
fn format_once(
    format: &str,
    args: &[String],
    index: &mut usize,
    time: &dyn Fn(&str, Option<i64>) -> String,
    utf8: bool,
    result: &mut Formatted,
) -> bool {
    let chars: Vec<char> = format.chars().collect();
    let mut pos = 0;
    let mut literal = String::new();
    macro_rules! flush_literal {
        () => {
            if !literal.is_empty() {
                let (bytes, _) = decode_backslashes(&literal, true);
                result.bytes.extend_from_slice(&bytes);
                literal.clear();
            }
        };
    }
    while let Some(&c) = chars.get(pos) {
        if c != '%' {
            literal.push(c);
            if c == '\\'
                && let Some(&next) = chars.get(pos + 1)
            {
                literal.push(next);
                pos += 1;
            }
            pos += 1;
            continue;
        }
        flush_literal!();
        pos += 1;
        let spec_begin = pos;
        let mut spec = Spec {
            utf8,
            ..Spec::default()
        };
        while let Some(&flag) = chars.get(pos) {
            match flag {
                '-' => spec.left = true,
                '+' => spec.plus = true,
                ' ' => spec.space = true,
                '#' => spec.alternate = true,
                '0' => spec.zero = true,
                '\'' => {}
                _ => break,
            }
            pos += 1;
        }
        if chars.get(pos) == Some(&'*') {
            pos += 1;
            let (value, error) = parse_integer(next_argument(args, index).unwrap_or(""));
            if let Some(message) = error {
                result.errors.push(message);
                result.status = 1;
            }
            if value < 0 {
                spec.left = true;
            }
            spec.width = usize::try_from(value.unsigned_abs()).unwrap_or(0);
        } else {
            let mut width = 0_usize;
            while let Some(digit) = chars.get(pos).and_then(|d| d.to_digit(10)) {
                width = width.saturating_mul(10).saturating_add(digit as usize);
                pos += 1;
            }
            spec.width = width;
        }
        if chars.get(pos) == Some(&'.') {
            pos += 1;
            if chars.get(pos) == Some(&'*') {
                pos += 1;
                let (value, _) = parse_integer(next_argument(args, index).unwrap_or(""));
                spec.precision = usize::try_from(value).ok();
            } else {
                let mut precision = 0_usize;
                while let Some(digit) = chars.get(pos).and_then(|d| d.to_digit(10)) {
                    precision = precision.saturating_mul(10).saturating_add(digit as usize);
                    pos += 1;
                }
                spec.precision = Some(precision);
            }
        }
        while matches!(chars.get(pos), Some('h' | 'l' | 'L' | 'j' | 'z' | 't')) {
            pos += 1;
        }
        let Some(&conversion) = chars.get(pos) else {
            result
                .errors
                .push("`%': missing format character".to_owned());
            result.status = 1;
            return true;
        };
        pos += 1;
        match conversion {
            // `%%` is a conversion of its own; with flags or a width it is invalid.
            '%' if pos == spec_begin + 1 => result.bytes.push(b'%'),
            's' => {
                let argument = next_argument(args, index).unwrap_or("");
                let text: Vec<u8> = match spec.precision {
                    Some(limit) if utf8 => argument
                        .chars()
                        .take(limit)
                        .collect::<String>()
                        .into_bytes(),
                    // Outside a UTF-8 locale the precision counts bytes.
                    Some(limit) => argument.bytes().take(limit).collect(),
                    None => argument.as_bytes().to_vec(),
                };
                result.bytes.extend(pad(&text, &spec, false));
            }
            'c' => {
                let argument = next_argument(args, index).unwrap_or("");
                let first: Vec<u8> = match argument.chars().next() {
                    // Without an argument bash writes a NUL byte.
                    None => vec![0],
                    Some(c) if utf8 || c.is_ascii() => c.to_string().into_bytes(),
                    // Outside a UTF-8 locale a character is a byte.
                    Some(c) => c.to_string().into_bytes().into_iter().take(1).collect(),
                };
                result.bytes.extend(pad(&first, &spec, false));
            }
            'b' => {
                let argument = next_argument(args, index).unwrap_or("");
                let (bytes, stopped) = decode_backslashes(argument, false);
                result.bytes.extend(pad(&bytes, &spec, false));
                if stopped {
                    return true;
                }
            }
            'q' => {
                let argument = next_argument(args, index).unwrap_or("");
                result
                    .bytes
                    .extend(pad(quote_argument(argument, utf8).as_bytes(), &spec, false));
            }
            'd' | 'i' | 'u' | 'o' | 'x' | 'X' => {
                let argument = next_argument(args, index).unwrap_or("");
                let (mut value, error) = parse_integer(argument);
                if let Some(message) = error {
                    result.errors.push(message);
                    result.status = 1;
                }
                let signed = matches!(conversion, 'd' | 'i');
                let (low, high) = if signed {
                    (i128::from(i64::MIN), i128::from(i64::MAX))
                } else {
                    (i128::from(i64::MIN), i128::from(u64::MAX))
                };
                if value > high || value < low {
                    result
                        .errors
                        .push(format!("{argument}: Numerical result out of range"));
                    result.status = 1;
                    value = value.clamp(low, high);
                }
                result
                    .bytes
                    .extend(format_integer(value, conversion, &spec));
            }
            'f' | 'F' | 'e' | 'E' | 'g' | 'G' | 'a' | 'A' => {
                let argument = next_argument(args, index).unwrap_or("");
                let (value, error) = parse_float(argument);
                if let Some(message) = error {
                    result.errors.push(message);
                    result.status = 1;
                }
                result.bytes.extend(format_float(value, conversion, &spec));
            }
            '(' => {
                let Some(close) = chars
                    .get(pos..)
                    .unwrap_or_default()
                    .iter()
                    .position(|&ch| ch == ')')
                else {
                    result.errors.push("`%(': missing `)'".to_owned());
                    result.status = 1;
                    return true;
                };
                let pattern: String = chars
                    .get(pos..pos + close)
                    .unwrap_or_default()
                    .iter()
                    .collect();
                pos += close + 1;
                if chars.get(pos) == Some(&'T') {
                    pos += 1;
                }
                let argument = next_argument(args, index);
                // The times -1 and -2 mean the present and the start of the shell.
                let seconds = argument
                    .and_then(|text| text.trim().parse::<i64>().ok())
                    .filter(|value| *value != -1 && *value != -2);
                let text = time(&pattern, seconds);
                result.bytes.extend(pad(text.as_bytes(), &spec, false));
            }
            other => {
                result
                    .errors
                    .push(format!("`{other}': invalid format character"));
                result.status = 1;
                return true;
            }
        }
    }
    flush_literal!();
    false
}

/// Formats the integer for the conversion.
fn format_integer(value: i128, conversion: char, spec: &Spec) -> Vec<u8> {
    let (negative, magnitude) = match conversion {
        'd' | 'i' => (value < 0, value.unsigned_abs()),
        _ => (
            false,
            u128::from(num_traits::AsPrimitive::<u64>::as_(value)),
        ),
    };
    let mut digits = match conversion {
        'o' => format!("{magnitude:o}"),
        'x' => format!("{magnitude:x}"),
        'X' => format!("{magnitude:X}"),
        _ => magnitude.to_string(),
    };
    if let Some(precision) = spec.precision {
        if precision == 0 && magnitude == 0 {
            digits.clear();
        }
        while digits.len() < precision {
            digits.insert(0, '0');
        }
    }
    let mut prefix = String::new();
    if matches!(conversion, 'd' | 'i') {
        if negative {
            prefix.push('-');
        } else if spec.plus {
            prefix.push('+');
        } else if spec.space {
            prefix.push(' ');
        }
    } else if spec.alternate && magnitude != 0 {
        match conversion {
            'x' => prefix.push_str("0x"),
            'X' => prefix.push_str("0X"),
            'o' => prefix.push('0'),
            _ => {}
        }
    }
    let mut local = spec.clone();
    if spec.precision.is_some() {
        local.zero = false;
    }
    pad(format!("{prefix}{digits}").as_bytes(), &local, true)
}

/// Formats the floating point number for the conversion.
fn format_float(value: f64, conversion: char, spec: &Spec) -> Vec<u8> {
    let precision = spec.precision.unwrap_or(6);
    let upper = conversion.is_ascii_uppercase();
    let body = match conversion {
        'f' | 'F' => {
            if value.is_finite() {
                format!("{value:.precision$}")
            } else {
                format_special(value, upper)
            }
        }
        'e' | 'E' => format_exponent(value, precision, upper),
        'g' | 'G' => format_general(value, precision, upper, spec.alternate),
        _ => format!("{value:e}"),
    };
    let mut text = String::new();
    if !body.starts_with('-') {
        if spec.plus {
            text.push('+');
        } else if spec.space {
            text.push(' ');
        }
    }
    text.push_str(&body);
    let mut local = spec.clone();
    if !value.is_finite() {
        local.zero = false;
    }
    pad(text.as_bytes(), &local, true)
}

#[cfg(test)]
mod tests {
    use super::{decode_backslashes, format};

    /// Runs the template with the arguments for the tests.
    fn run(template: &str, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        let formatted = format(template, &args, &|_, _| "TIME".to_owned(), true);
        String::from_utf8_lossy(&formatted.bytes).into_owned()
    }

    /// Covers the case: formats strings and numbers.
    #[test]
    fn formats_strings_and_numbers() {
        assert_eq!(run("%s-%s\n", &["a", "b"]), "a-b\n");
        assert_eq!(
            run("%5d|%-5d|%05d", &["42", "42", "42"]),
            "   42|42   |00042"
        );
        assert_eq!(run("%x %X %o %u", &["255", "255", "8", "7"]), "ff FF 10 7");
        assert_eq!(run("%+d % d", &["5", "5"]), "+5  5");
        assert_eq!(run("%.3s|%10.2s|", &["abcdef", "xyz"]), "abc|        xy|");
        assert_eq!(run("%c%c", &["hello", "world"]), "hw");
        assert_eq!(run("%d %d", &["0x10", "010"]), "16 8");
        assert_eq!(run("%d", &["'A"]), "65");
        assert_eq!(run("%#x %#o", &["255", "8"]), "0xff 010");
    }

    /// Covers the case: formats floating point numbers.
    #[test]
    fn formats_floating_point_numbers() {
        assert_eq!(run("%f", &["3.14159"]), "3.141590");
        assert_eq!(
            run("%.2f|%8.3f|%-8.1f|", &["2.5", "2.5", "2.5"]),
            "2.50|   2.500|2.5     |"
        );
        assert_eq!(run("%e", &["1234.5"]), "1.234500e+03");
        assert_eq!(
            run("%g %g %g", &["100000", "1000000", "0.0001"]),
            "100000 1e+06 0.0001"
        );
        assert_eq!(run("%G", &["0.00001234"]), "1.234E-05");
    }

    /// Covers the case: reuses the format while arguments remain.
    #[test]
    fn reuses_the_format_while_arguments_remain() {
        assert_eq!(run("%s,", &["a", "b", "c"]), "a,b,c,");
        assert_eq!(run("%s %s\n", &["a", "b", "c"]), "a b\nc \n");
        assert_eq!(run("none\n", &[]), "none\n");
        assert_eq!(run("%s|%d", &[]), "|0");
    }

    /// Covers the case: processes escapes in formats and arguments.
    #[test]
    fn processes_escapes_in_formats_and_arguments() {
        assert_eq!(run("a\\tb\\n", &[]), "a\tb\n");
        assert_eq!(run("%b", &["x\\ty\\n"]), "x\ty\n");
        assert_eq!(run("%b|", &["a\\cb"]), "a");
        assert_eq!(run("\\101\\x42\\u00e9", &[]), "AB\u{e9}");
        assert_eq!(run("100%%", &[]), "100%");
    }

    /// Covers the case: supports star width quoting and time.
    #[test]
    fn supports_star_width_quoting_and_time() {
        assert_eq!(run("%*d|%-*d|", &["4", "7", "4", "7"]), "   7|7   |");
        assert_eq!(run("%q %q %q", &["a b", "", "plain"]), "a\\ b '' plain");
        assert_eq!(run("%(%Y)T", &["0"]), "TIME");
    }

    /// Covers the case: reports invalid numbers and directives.
    #[test]
    fn reports_invalid_numbers_and_directives() {
        let args = vec!["abc".to_owned(), "12x".to_owned()];
        let formatted = format("%d %d", &args, &|_, _| String::new(), true);
        assert_eq!(formatted.status, 1);
        assert_eq!(
            formatted.errors,
            ["abc: invalid number", "12x: invalid number"]
        );
        assert_eq!(String::from_utf8_lossy(&formatted.bytes), "0 12");
        let bad = format("%y", &[], &|_, _| String::new(), true);
        assert_eq!(bad.status, 1);
        assert_eq!(bad.errors, ["`y': invalid format character"]);
    }

    /// Covers the case: decodes echo escapes.
    #[test]
    fn decodes_echo_escapes() {
        assert_eq!(
            decode_backslashes("a\\nb", false),
            (b"a\nb".to_vec(), false)
        );
        assert_eq!(decode_backslashes("a\\c b", false), (b"a".to_vec(), true));
        assert_eq!(
            decode_backslashes("\\0101\\x41\\e", false),
            (vec![b'A', b'A', 0x1b], false)
        );
        assert_eq!(decode_backslashes("\\q", false), (b"\\q".to_vec(), false));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
