// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::numfmt
// Responsibility:   .NET compatible text of numbers, dates and time spans.
// Dependencies:     rust_decimal
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! .NET compatible text of numbers, dates and time spans.
//!
//! `double.ToString()` prints the shortest text that reads back as the same
//! number and switches to the exponent form from `1E+15` and below `1E-05`;
//! the standard and custom format strings of `-f`, `ToString(format)` and
//! `Get-Date -Format` follow the rules of the `en-US` culture.

use rust_decimal::Decimal;

use crate::value::{DateTimeKind, TICKS_PER_SECOND};

/// Number of ticks in one day.
pub(crate) const TICKS_PER_DAY: i64 = 864_000_000_000;

/// Days between 0001-01-01 and 1970-01-01.
const DAYS_TO_UNIX_EPOCH: i64 = 719_162;

const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

const DAY_NAMES: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// Splits the text produced by `{:e}` into sign, digits and exponent.
fn split_scientific(text: &str) -> (bool, String, i32) {
    let (mantissa, exponent) = text.split_once('e').unwrap_or((text, "0"));
    let negative = mantissa.starts_with('-');
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let exponent = exponent.parse::<i32>().unwrap_or(0);
    (negative, digits, exponent)
}

/// Lays out `digits` (d.ddd times ten to the `exponent`) the way .NET does:
/// fixed notation while `-5 < exponent < high`, exponent notation otherwise.
fn layout_digits(negative: bool, digits: &str, exponent: i32, high: i32) -> String {
    let mut text = String::new();
    if negative {
        text.push('-');
    }
    if exponent <= -5 || exponent >= high {
        text.push_str(&digits[..1]);
        if digits.len() > 1 {
            text.push('.');
            text.push_str(&digits[1..]);
        }
        text.push('E');
        text.push(if exponent < 0 { '-' } else { '+' });
        text.push_str(&format!("{:02}", exponent.abs()));
    } else if exponent >= 0 {
        let integer_length = num_traits::AsPrimitive::<usize>::as_(exponent) + 1;
        if digits.len() <= integer_length {
            text.push_str(digits);
            for _ in digits.len()..integer_length {
                text.push('0');
            }
        } else {
            text.push_str(&digits[..integer_length]);
            text.push('.');
            text.push_str(&digits[integer_length..]);
        }
    } else {
        text.push_str("0.");
        for _ in 0..(-exponent - 1) {
            text.push('0');
        }
        text.push_str(digits);
    }
    text
}

/// `double.ToString()` in the invariant culture.
pub(crate) fn double_to_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_owned();
    }
    let (negative, digits, exponent) = split_scientific(&format!("{value:e}"));
    layout_digits(negative, &digits, exponent, 15)
}

/// `float.ToString()` in the invariant culture.
pub(crate) fn single_to_string(value: f32) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_owned();
    }
    let (negative, digits, exponent) = split_scientific(&format!("{value:e}"));
    layout_digits(negative, &digits, exponent, 15)
}

/// A decimal number as digit text, used to round half away from zero.
#[derive(Clone, Debug)]
pub(crate) struct Dec {
    /// Sign; kept for a zero that came from a negative number.
    pub(crate) negative: bool,
    /// Integer digits without leading zeros (`0` for none).
    pub(crate) int: String,
    /// Fraction digits.
    pub(crate) frac: String,
}

impl Dec {
    /// Parses `-123.456` style text.
    pub(crate) fn from_text(text: &str) -> Dec {
        let (negative, rest) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let (int, frac) = match rest.split_once('.') {
            Some((int, frac)) => (int.to_owned(), frac.to_owned()),
            None => (rest.to_owned(), String::new()),
        };
        let trimmed = int.trim_start_matches('0');
        let int = if trimmed.is_empty() {
            "0".to_owned()
        } else {
            trimmed.to_owned()
        };
        Dec {
            negative,
            int,
            frac,
        }
    }

    /// The exact value of a finite double, with forty fraction digits.
    pub(crate) fn from_f64(value: f64) -> Dec {
        Dec::from_text(&format!("{value:.40}"))
    }

    /// An integer.
    pub(crate) fn from_i128(value: i128) -> Dec {
        Dec::from_text(&value.to_string())
    }

    /// A .NET decimal.
    pub(crate) fn from_decimal(value: Decimal) -> Dec {
        Dec::from_text(&value.to_string())
    }

    /// Whether every digit is zero.
    pub(crate) fn is_zero(&self) -> bool {
        self.int.bytes().all(|b| b == b'0') && self.frac.bytes().all(|b| b == b'0')
    }

    /// Rounds half away from zero to `places` fraction digits and pads with
    /// zeros.
    pub(crate) fn rounded(&self, places: usize) -> Dec {
        if self.frac.len() <= places {
            let mut frac = self.frac.clone();
            while frac.len() < places {
                frac.push('0');
            }
            return Dec {
                negative: self.negative,
                int: self.int.clone(),
                frac,
            };
        }
        let mut digits: Vec<u8> = self.int.bytes().collect();
        digits.extend(self.frac.bytes().take(places));
        let round_up = self
            .frac
            .as_bytes()
            .get(places)
            .is_some_and(|digit| *digit >= b'5');
        let mut carry = round_up;
        let mut index = digits.len();
        while carry && index > 0 {
            index -= 1;
            if let Some(digit) = digits.get_mut(index) {
                if *digit == b'9' {
                    *digit = b'0';
                } else {
                    *digit += 1;
                    carry = false;
                }
            }
        }
        if carry {
            digits.insert(0, b'1');
        }
        let split = digits.len() - places;
        Dec {
            negative: self.negative,
            int: String::from_utf8_lossy(digits.get(..split).unwrap_or_default()).into_owned(),
            frac: String::from_utf8_lossy(digits.get(split..).unwrap_or_default()).into_owned(),
        }
    }

    /// Multiplies by ten to the `places`.
    pub(crate) fn shifted(&self, places: i32) -> Dec {
        let mut all = format!("{}{}", self.int, self.frac);
        let mut point = num_traits::AsPrimitive::<i32>::as_(self.int.len()) + places;
        while point < 0 {
            all.insert(0, '0');
            point += 1;
        }
        while num_traits::AsPrimitive::<usize>::as_(point) > all.len() {
            all.push('0');
        }
        let (int, frac) = all.split_at(num_traits::AsPrimitive::<usize>::as_(point));
        let trimmed = int.trim_start_matches('0');
        Dec {
            negative: self.negative,
            int: if trimmed.is_empty() {
                "0".to_owned()
            } else {
                trimmed.to_owned()
            },
            frac: frac.to_owned(),
        }
    }
}

/// Inserts a comma every three digits of `digits`.
pub(crate) fn group_thousands(digits: &str) -> String {
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    let length = digits.len();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (length - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// A number given to the format functions.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Num {
    /// An integer with its width in bits and signedness.
    Int(i128, u32, bool),
    /// A double or single.
    Float(f64, bool),
    /// A decimal.
    Dec(Decimal),
}

impl Num {
    /// Converts the number to a decimal.
    fn to_dec(self) -> Dec {
        match self {
            Num::Int(value, _, _) => Dec::from_i128(value),
            Num::Float(value, _) => Dec::from_f64(value),
            Num::Dec(value) => Dec::from_decimal(value),
        }
    }

    /// Converts the number to a floating point number.
    fn to_f64(self) -> f64 {
        match self {
            Num::Int(value, _, _) => value as f64,
            Num::Float(value, _) => value,
            Num::Dec(value) => value.to_string().parse::<f64>().unwrap_or(0.0),
        }
    }

    /// Returns whether the number is an integer.
    fn is_integer(self) -> bool {
        matches!(self, Num::Int(..))
    }

    /// Returns the default text of the number.
    fn default_text(self) -> String {
        match self {
            Num::Int(value, _, _) => value.to_string(),
            Num::Float(value, true) => single_to_string(num_traits::AsPrimitive::<f32>::as_(value)),
            Num::Float(value, false) => double_to_string(value),
            Num::Dec(value) => value.to_string(),
        }
    }
}

/// Returns the message for the invalid format specifier.
fn format_exception() -> String {
    "Format specifier was invalid.".to_owned()
}

/// Formats the decimal with the fixed number of places.
fn fixed(dec: &Dec, places: usize, group: bool) -> String {
    let rounded = dec.rounded(places);
    let mut text = String::new();
    if rounded.negative && (!rounded.is_zero() || dec.negative) {
        text.push('-');
    }
    if group {
        text.push_str(&group_thousands(&rounded.int));
    } else {
        text.push_str(&rounded.int);
    }
    if places > 0 {
        text.push('.');
        text.push_str(&rounded.frac);
    }
    text
}

/// Formats the value in the exponent form.
fn exponent_text(value: f64, places: usize, upper: bool) -> String {
    let (negative, digits, exponent) = split_scientific(&format!("{value:.places$e}"));
    let mut text = String::new();
    if negative {
        text.push('-');
    }
    text.push_str(&digits[..1]);
    if digits.len() > 1 {
        text.push('.');
        text.push_str(&digits[1..]);
    }
    text.push(if upper { 'E' } else { 'e' });
    text.push(if exponent < 0 { '-' } else { '+' });
    text.push_str(&format!("{:03}", exponent.abs()));
    text
}

/// Formats the number in the general form.
fn general_text(number: Num, precision: usize, upper: bool) -> String {
    let value = number.to_f64();
    if value == 0.0 {
        return "0".to_owned();
    }
    let precision = precision.max(1);
    let (negative, mut digits, exponent) = split_scientific(&format!("{value:.*e}", precision - 1));
    while digits.len() > 1 && digits.ends_with('0') {
        digits.pop();
    }
    let text = layout_digits(
        negative,
        &digits,
        exponent,
        num_traits::AsPrimitive::<i32>::as_(precision),
    );
    if upper { text } else { text.replace('E', "e") }
}

/// Formats a number with a .NET standard or custom format string.
///
/// # Errors
///
/// The message of the `FormatException`.
pub(crate) fn format_number(spec: &str, number: Num) -> Result<String, String> {
    if spec.is_empty() {
        return Ok(number.default_text());
    }
    let mut chars = spec.chars();
    let letter = chars.next().unwrap_or('G');
    let rest: String = chars.collect();
    let standard =
        letter.is_ascii_alphabetic() && rest.chars().all(|c| c.is_ascii_digit()) && rest.len() <= 2;
    if !standard {
        return format_custom_number(spec, number);
    }
    let precision = if rest.is_empty() {
        None
    } else {
        rest.parse::<usize>().ok()
    };
    match letter {
        'D' | 'd' => {
            let Num::Int(value, _, _) = number else {
                return Err(format_exception());
            };
            let mut digits = value.unsigned_abs().to_string();
            if let Some(width) = precision {
                while digits.len() < width {
                    digits.insert(0, '0');
                }
            }
            Ok(if value < 0 {
                format!("-{digits}")
            } else {
                digits
            })
        }
        'X' | 'x' => {
            let Num::Int(value, bits, _) = number else {
                return Err(format_exception());
            };
            let mask: u128 = if bits >= 128 {
                u128::MAX
            } else {
                (1u128 << bits) - 1
            };
            let masked = num_traits::AsPrimitive::<u128>::as_(value) & mask;
            let mut text = if letter == 'X' {
                format!("{masked:X}")
            } else {
                format!("{masked:x}")
            };
            if let Some(width) = precision {
                while text.len() < width {
                    text.insert(0, '0');
                }
            }
            Ok(text)
        }
        'F' | 'f' => Ok(fixed(&number.to_dec(), precision.unwrap_or(2), false)),
        'N' | 'n' => Ok(fixed(&number.to_dec(), precision.unwrap_or(2), true)),
        'P' | 'p' => {
            let scaled = number.to_dec().shifted(2);
            Ok(format!("{}%", fixed(&scaled, precision.unwrap_or(2), true)))
        }
        'C' | 'c' => {
            let dec = number.to_dec();
            let text = fixed(&dec, precision.unwrap_or(2), true);
            Ok(match text.strip_prefix('-') {
                Some(positive) => format!("-${positive}"),
                None => format!("${text}"),
            })
        }
        'E' | 'e' => Ok(exponent_text(
            number.to_f64(),
            precision.unwrap_or(6),
            letter == 'E',
        )),
        'G' | 'g' => match precision {
            Some(0) | None => Ok(number.default_text()),
            Some(places) => {
                if number.is_integer() {
                    Ok(number.default_text())
                } else {
                    Ok(general_text(number, places, letter == 'G'))
                }
            }
        },
        'R' | 'r' => Ok(number.default_text()),
        _ => Err(format_exception()),
    }
}

enum Piece {
    Digit(char),
    Literal(String),
}

struct CustomSection {
    integer: Vec<char>,
    fraction: Vec<char>,
    has_point: bool,
    group: bool,
    scale_thousands: i32,
    percent: i32,
}

/// Parses the section of the custom format.
fn parse_custom_section(section: &str) -> CustomSection {
    let mut parsed = CustomSection {
        integer: Vec::new(),
        fraction: Vec::new(),
        has_point: false,
        group: false,
        scale_thousands: 0,
        percent: 0,
    };
    let chars: Vec<char> = section.chars().collect();
    let mut index = 0;
    // Tokens are stored as characters; a literal is kept as `\u{1}` followed
    // by the literal character so that digit placeholders stay unambiguous.
    while index < chars.len() {
        let c = char_at(&chars, index);
        let target_is_fraction = parsed.has_point;
        match c {
            '\'' | '"' => {
                index += 1;
                while index < chars.len() && char_at(&chars, index) != c {
                    let literal = char_at(&chars, index);
                    if target_is_fraction {
                        parsed.fraction.push('\u{1}');
                        parsed.fraction.push(literal);
                    } else {
                        parsed.integer.push('\u{1}');
                        parsed.integer.push(literal);
                    }
                    index += 1;
                }
            }
            '\\' => {
                index += 1;
                if index < chars.len() {
                    let literal = char_at(&chars, index);
                    if target_is_fraction {
                        parsed.fraction.push('\u{1}');
                        parsed.fraction.push(literal);
                    } else {
                        parsed.integer.push('\u{1}');
                        parsed.integer.push(literal);
                    }
                }
            }
            '.' if !parsed.has_point => parsed.has_point = true,
            ',' if !parsed.has_point => {
                let digits_before = parsed.integer.iter().any(|t| *t == '0' || *t == '#');
                let next_is_digit = chars
                    .get(index + 1..)
                    .unwrap_or_default()
                    .iter()
                    .find(|n| **n != ',')
                    .is_some_and(|n| *n == '0' || *n == '#');
                if digits_before && next_is_digit {
                    parsed.group = true;
                } else if digits_before {
                    parsed.scale_thousands += 1;
                }
            }
            '%' => {
                parsed.percent += 1;
                if target_is_fraction {
                    parsed.fraction.push('\u{1}');
                    parsed.fraction.push('%');
                } else {
                    parsed.integer.push('\u{1}');
                    parsed.integer.push('%');
                }
            }
            '0' | '#' => {
                if target_is_fraction {
                    parsed.fraction.push(c);
                } else {
                    parsed.integer.push(c);
                }
            }
            other => {
                if target_is_fraction {
                    parsed.fraction.push('\u{1}');
                    parsed.fraction.push(other);
                } else {
                    parsed.integer.push('\u{1}');
                    parsed.integer.push(other);
                }
            }
        }
        index += 1;
    }
    parsed
}

/// Splits the custom format into sections.
fn split_sections(spec: &str) -> Vec<String> {
    let mut sections = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in spec.chars() {
        if escaped {
            current.push(c);
            escaped = false;
            continue;
        }
        match (c, quote) {
            ('\\', None) => {
                current.push(c);
                escaped = true;
            }
            ('\'' | '"', None) => {
                quote = Some(c);
                current.push(c);
            }
            (q, Some(open)) if q == open => {
                quote = None;
                current.push(c);
            }
            (';', None) => sections.push(std::mem::take(&mut current)),
            _ => current.push(c),
        }
    }
    sections.push(current);
    sections
}

/// Formats the number with the custom format.
fn format_custom_number(spec: &str, number: Num) -> Result<String, String> {
    let sections = split_sections(spec);
    let dec = number.to_dec();
    let zero = dec.is_zero();
    let negative = dec.negative && !zero;
    let (section_index, add_sign) = if zero && sections.len() >= 3 {
        (2, false)
    } else if negative && sections.len() >= 2 {
        (1, false)
    } else {
        (0, negative)
    };
    let section =
        parse_custom_section(sections.get(section_index).map_or("", |text| text.as_ref()));
    let mut value = dec.clone();
    value.negative = false;
    value = value.shifted(section.percent * 2 - section.scale_thousands * 3);
    let max_fraction = section
        .fraction
        .iter()
        .filter(|c| **c == '0' || **c == '#')
        .count();
    let rounded = value.rounded(max_fraction);
    let digits = if rounded.int == "0" {
        String::new()
    } else {
        rounded.int.clone()
    };
    let mut pieces: Vec<Piece> = Vec::new();
    let mut remaining: Vec<char> = digits.chars().collect();
    let mut tokens: Vec<(bool, char)> = Vec::new();
    let mut index = 0;
    while index < section.integer.len() {
        if char_at(&section.integer, index) == '\u{1}' && index + 1 < section.integer.len() {
            tokens.push((true, char_at(&section.integer, index + 1)));
            index += 2;
        } else {
            tokens.push((false, char_at(&section.integer, index)));
            index += 1;
        }
    }
    for (literal, c) in tokens.iter().rev() {
        if *literal {
            pieces.push(Piece::Literal(c.to_string()));
        } else if *c == '0' {
            pieces.push(Piece::Digit(remaining.pop().unwrap_or('0')));
        } else if let Some(digit) = remaining.pop() {
            pieces.push(Piece::Digit(digit));
        }
    }
    while let Some(digit) = remaining.pop() {
        pieces.push(Piece::Digit(digit));
    }
    pieces.reverse();
    let digit_total = pieces
        .iter()
        .filter(|piece| matches!(piece, Piece::Digit(_)))
        .count();
    let mut text = String::new();
    if add_sign {
        text.push('-');
    }
    let mut seen = 0;
    for piece in &pieces {
        match piece {
            Piece::Digit(digit) => {
                text.push(*digit);
                seen += 1;
                let left = digit_total - seen;
                if section.group && left > 0 && left % 3 == 0 {
                    text.push(',');
                }
            }
            Piece::Literal(literal) => text.push_str(literal),
        }
    }
    if section.has_point {
        // Pieces of the fraction: a digit, and whether it must be shown, or
        // a literal, which is always shown (`0.0%` keeps its `%`).
        let mut pieces: Vec<(char, Option<bool>)> = Vec::new();
        let mut fraction_digits = rounded.frac.chars();
        let mut index = 0;
        while index < section.fraction.len() {
            let c = char_at(&section.fraction, index);
            if c == '\u{1}' && index + 1 < section.fraction.len() {
                pieces.push((char_at(&section.fraction, index + 1), None));
                index += 2;
                continue;
            }
            let digit = fraction_digits.next().unwrap_or('0');
            pieces.push((digit, Some(c == '0' || digit != '0')));
            index += 1;
        }
        let last_kept = pieces.iter().rposition(|(_, kept)| *kept == Some(true));
        if last_kept.is_some() {
            text.push('.');
        }
        for (position, (c, kept)) in pieces.iter().enumerate() {
            let shown = match kept {
                None => true,
                Some(_) => last_kept.is_some_and(|last| position <= last),
            };
            if shown {
                text.push(*c);
            }
        }
    }
    Ok(text)
}

/// The calendar fields of a tick count.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Civil {
    /// Year.
    pub(crate) year: i32,
    /// Month 1-12.
    pub(crate) month: u32,
    /// Day 1-31.
    pub(crate) day: u32,
    /// Hour 0-23.
    pub(crate) hour: u32,
    /// Minute.
    pub(crate) minute: u32,
    /// Second.
    pub(crate) second: u32,
    /// Ticks inside the second.
    pub(crate) sub_ticks: u32,
    /// Day of the week, 0 is Sunday.
    pub(crate) weekday: u32,
    /// Day of the year, 1-366.
    pub(crate) day_of_year: u32,
}

/// Converts the days since the epoch to the year, month and day.
fn civil_from_days(days_since_unix: i64) -> (i32, u32, u32) {
    let z = days_since_unix + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = num_traits::AsPrimitive::<u32>::as_(doy - (153 * mp + 2) / 5 + 1);
    let month = num_traits::AsPrimitive::<u32>::as_(if mp < 10 { mp + 3 } else { mp - 9 });
    let year = if month <= 2 { year + 1 } else { year };
    (num_traits::AsPrimitive::<i32>::as_(year), month, day)
}

/// Converts the year, month and day to days since the epoch.
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let year = i64::from(year) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let month = i64::from(month);
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Whether `year` is a leap year.
pub(crate) fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Number of days of a month.
pub(crate) fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
    }
}

/// The calendar fields of `ticks`.
pub(crate) fn civil_from_ticks(ticks: i64) -> Civil {
    let days = ticks.div_euclid(TICKS_PER_DAY);
    let in_day = ticks.rem_euclid(TICKS_PER_DAY);
    let (year, month, day) = civil_from_days(days - DAYS_TO_UNIX_EPOCH);
    let seconds = in_day / TICKS_PER_SECOND;
    let jan_first = days_from_civil(year, 1, 1) + DAYS_TO_UNIX_EPOCH;
    Civil {
        year,
        month,
        day,
        hour: num_traits::AsPrimitive::<u32>::as_(seconds / 3600),
        minute: num_traits::AsPrimitive::<u32>::as_((seconds / 60) % 60),
        second: num_traits::AsPrimitive::<u32>::as_(seconds % 60),
        sub_ticks: num_traits::AsPrimitive::<u32>::as_(in_day % TICKS_PER_SECOND),
        weekday: num_traits::AsPrimitive::<u32>::as_((days + 1).rem_euclid(7)),
        day_of_year: num_traits::AsPrimitive::<u32>::as_(days - jan_first + 1),
    }
}

/// Ticks of a calendar date and time; `None` for a field out of range.
pub(crate) fn ticks_from_civil(
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    sub_ticks: u32,
) -> Option<i64> {
    if !(1..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || day < 1
        || day > days_in_month(year, month)
        || hour > 23
        || minute > 59
        || second > 59
        || sub_ticks >= num_traits::AsPrimitive::<u32>::as_(TICKS_PER_SECOND)
    {
        return None;
    }
    let days = days_from_civil(year, month, day) + DAYS_TO_UNIX_EPOCH;
    let seconds = i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second);
    Some(days * TICKS_PER_DAY + seconds * TICKS_PER_SECOND + i64::from(sub_ticks))
}

/// Character of `chars` at `index`, or NUL when `index` is out of range.
fn char_at(chars: &[char], index: usize) -> char {
    chars.get(index).copied().unwrap_or_default()
}

/// Name of month `month` (1-12).
pub(crate) fn month_name(month: u32) -> &'static str {
    MONTH_NAMES
        .get((month.clamp(1, 12) - 1) as usize)
        .copied()
        .unwrap_or_default()
}

/// Name of weekday `weekday` (0 is Sunday).
pub(crate) fn day_name(weekday: u32) -> &'static str {
    DAY_NAMES
        .get((weekday % 7) as usize)
        .copied()
        .unwrap_or_default()
}

/// Returns the pattern of the standard date format letter.
fn standard_date_pattern(letter: char) -> Option<&'static str> {
    Some(match letter {
        'd' => "M/d/yyyy",
        'D' => "dddd, MMMM d, yyyy",
        'f' => "dddd, MMMM d, yyyy h:mm tt",
        'F' => "dddd, MMMM d, yyyy h:mm:ss tt",
        'g' => "M/d/yyyy h:mm tt",
        'G' => "M/d/yyyy h:mm:ss tt",
        'm' | 'M' => "MMMM d",
        'o' | 'O' => "yyyy'-'MM'-'dd'T'HH':'mm':'ss'.'fffffffK",
        'r' | 'R' => "ddd, dd MMM yyyy HH':'mm':'ss 'GMT'",
        's' => "yyyy'-'MM'-'dd'T'HH':'mm':'ss",
        't' => "h:mm tt",
        'T' => "h:mm:ss tt",
        'u' => "yyyy'-'MM'-'dd HH':'mm':'ss'Z'",
        'U' => "dddd, MMMM d, yyyy h:mm:ss tt",
        'y' | 'Y' => "MMMM yyyy",
        _ => return None,
    })
}

/// Formats a date with a .NET standard or custom format string.
///
/// # Errors
///
/// The message of the `FormatException`.
pub(crate) fn format_datetime(
    spec: &str,
    ticks: i64,
    kind: DateTimeKind,
) -> Result<String, String> {
    let pattern: String = if spec.is_empty() {
        "M/d/yyyy h:mm:ss tt".to_owned()
    } else if spec.chars().count() == 1 {
        let letter = spec.chars().next().unwrap_or('G');
        match standard_date_pattern(letter) {
            Some(pattern) => pattern.to_owned(),
            None => {
                if letter == '%' {
                    return Err(format_exception());
                }
                spec.to_owned()
            }
        }
    } else {
        spec.to_owned()
    };
    let civil = civil_from_ticks(ticks);
    let chars: Vec<char> = pattern.chars().collect();
    let mut text = String::new();
    let mut index = 0;
    while index < chars.len() {
        let c = char_at(&chars, index);
        let mut run = 1;
        while index + run < chars.len() && char_at(&chars, index + run) == c {
            run += 1;
        }
        match c {
            'd' => {
                match run {
                    1 => text.push_str(&civil.day.to_string()),
                    2 => text.push_str(&format!("{:02}", civil.day)),
                    3 => text.push_str(&day_name(civil.weekday)[..3]),
                    _ => text.push_str(day_name(civil.weekday)),
                }
                index += run;
            }
            'f' | 'F' => {
                let width = run.min(7);
                let digits = format!("{:07}", civil.sub_ticks);
                let part = &digits[..width];
                if c == 'f' {
                    text.push_str(part);
                } else {
                    let trimmed = part.trim_end_matches('0');
                    if !trimmed.is_empty() {
                        text.push_str(trimmed);
                    } else if text.ends_with('.') {
                        text.pop();
                    }
                }
                index += run;
            }
            'g' => {
                text.push_str("A.D.");
                index += run;
            }
            'h' => {
                let hour = if civil.hour.is_multiple_of(12) {
                    12
                } else {
                    civil.hour % 12
                };
                if run == 1 {
                    text.push_str(&hour.to_string());
                } else {
                    text.push_str(&format!("{hour:02}"));
                }
                index += run;
            }
            'H' => {
                if run == 1 {
                    text.push_str(&civil.hour.to_string());
                } else {
                    text.push_str(&format!("{:02}", civil.hour));
                }
                index += run;
            }
            'K' => {
                match kind {
                    DateTimeKind::Utc => text.push('Z'),
                    DateTimeKind::Local => text.push_str("+00:00"),
                    DateTimeKind::Unspecified => {}
                }
                index += run;
            }
            'm' => {
                if run == 1 {
                    text.push_str(&civil.minute.to_string());
                } else {
                    text.push_str(&format!("{:02}", civil.minute));
                }
                index += run;
            }
            'M' => {
                match run {
                    1 => text.push_str(&civil.month.to_string()),
                    2 => text.push_str(&format!("{:02}", civil.month)),
                    3 => text.push_str(&month_name(civil.month)[..3]),
                    _ => text.push_str(month_name(civil.month)),
                }
                index += run;
            }
            's' => {
                if run == 1 {
                    text.push_str(&civil.second.to_string());
                } else {
                    text.push_str(&format!("{:02}", civil.second));
                }
                index += run;
            }
            't' => {
                let designator = if civil.hour < 12 { "AM" } else { "PM" };
                if run == 1 {
                    text.push_str(&designator[..1]);
                } else {
                    text.push_str(designator);
                }
                index += run;
            }
            'y' => {
                match run {
                    1 => text.push_str(&(civil.year % 100).to_string()),
                    2 => text.push_str(&format!("{:02}", civil.year % 100)),
                    3 => text.push_str(&format!("{:03}", civil.year)),
                    _ => text.push_str(&format!("{:0width$}", civil.year, width = run.min(5))),
                }
                index += run;
            }
            'z' => {
                match run {
                    1 => text.push_str("+0"),
                    2 => text.push_str("+00"),
                    _ => text.push_str("+00:00"),
                }
                index += run;
            }
            ':' => {
                text.push(':');
                index += run;
            }
            '/' => {
                text.push('/');
                index += run;
            }
            '\'' | '"' => {
                index += 1;
                while index < chars.len() && char_at(&chars, index) != c {
                    text.push(char_at(&chars, index));
                    index += 1;
                }
                index += 1;
            }
            '\\' => {
                index += 1;
                if index < chars.len() {
                    text.push(char_at(&chars, index));
                    index += 1;
                }
            }
            '%' => {
                index += 1;
            }
            other => {
                for _ in 0..run {
                    text.push(other);
                }
                index += run;
            }
        }
    }
    Ok(text)
}

/// `DateTime.ToString()` as PowerShell converts a date to a string: the
/// invariant culture, `MM/dd/yyyy HH:mm:ss`.
pub(crate) fn datetime_invariant_text(ticks: i64) -> String {
    let civil = civil_from_ticks(ticks);
    format!(
        "{:02}/{:02}/{:04} {:02}:{:02}:{:02}",
        civil.month, civil.day, civil.year, civil.hour, civil.minute, civil.second
    )
}

/// Default text of a `TimeSpan`: `[-][d.]hh:mm:ss[.fffffff]`.
pub(crate) fn timespan_text(ticks: i64) -> String {
    let negative = ticks < 0;
    let magnitude = i128::from(ticks).unsigned_abs();
    let per_day = TICKS_PER_DAY as u128;
    let days = magnitude / per_day;
    let rest = magnitude % per_day;
    let seconds = rest / TICKS_PER_SECOND as u128;
    let sub = rest % TICKS_PER_SECOND as u128;
    let mut text = String::new();
    if negative {
        text.push('-');
    }
    if days > 0 {
        text.push_str(&format!("{days}."));
    }
    text.push_str(&format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        (seconds / 60) % 60,
        seconds % 60
    ));
    if sub > 0 {
        text.push_str(&format!(".{sub:07}"));
    }
    text
}

/// Formats a time span with a .NET standard (`c`, `g`, `G`) or custom
/// format string.
///
/// # Errors
///
/// The message of the `FormatException`.
pub(crate) fn format_timespan(spec: &str, ticks: i64) -> Result<String, String> {
    let negative = ticks < 0;
    let magnitude = i128::from(ticks).unsigned_abs();
    let per_day = TICKS_PER_DAY as u128;
    let days = magnitude / per_day;
    let rest = magnitude % per_day;
    let seconds_total = rest / TICKS_PER_SECOND as u128;
    let hours = seconds_total / 3600;
    let minutes = (seconds_total / 60) % 60;
    let seconds = seconds_total % 60;
    let sub = rest % TICKS_PER_SECOND as u128;
    let sign = if negative { "-" } else { "" };
    match spec {
        "" | "c" | "t" | "T" => Ok(timespan_text(ticks)),
        "g" => {
            let mut text = sign.to_string();
            if days > 0 {
                text.push_str(&format!("{days}:"));
            }
            text.push_str(&format!("{hours}:{minutes:02}:{seconds:02}"));
            if sub > 0 {
                let digits = format!("{sub:07}");
                text.push('.');
                text.push_str(digits.trim_end_matches('0'));
            }
            Ok(text)
        }
        "G" => Ok(format!(
            "{sign}{days}:{hours:02}:{minutes:02}:{seconds:02}.{sub:07}"
        )),
        _ => {
            let chars: Vec<char> = spec.chars().collect();
            let mut text = String::new();
            if negative {
                text.push('-');
            }
            let mut index = 0;
            while index < chars.len() {
                let c = char_at(&chars, index);
                let mut run = 1;
                while index + run < chars.len() && char_at(&chars, index + run) == c {
                    run += 1;
                }
                match c {
                    'd' => text.push_str(&format!("{days:0width$}", width = run)),
                    'h' => text.push_str(&format!("{hours:0width$}", width = run)),
                    'm' => text.push_str(&format!("{minutes:0width$}", width = run)),
                    's' => text.push_str(&format!("{seconds:0width$}", width = run)),
                    'f' | 'F' => {
                        let width = run.min(7);
                        let digits = format!("{sub:07}");
                        let part = &digits[..width];
                        if c == 'f' {
                            text.push_str(part);
                        } else {
                            text.push_str(part.trim_end_matches('0'));
                        }
                    }
                    '\\' => {
                        index += 1;
                        if index < chars.len() {
                            text.push(char_at(&chars, index));
                        }
                        index += 1;
                        continue;
                    }
                    '\'' | '"' => {
                        index += 1;
                        while index < chars.len() && char_at(&chars, index) != c {
                            text.push(char_at(&chars, index));
                            index += 1;
                        }
                        index += 1;
                        continue;
                    }
                    _ => return Err(format_exception()),
                }
                index += run;
            }
            Ok(text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Num, civil_from_ticks, double_to_string, format_datetime, format_number, format_timespan,
        ticks_from_civil, timespan_text,
    };
    use crate::value::DateTimeKind;

    /// Covers the case: double text follows dotnet.
    #[test]
    fn double_text_follows_dotnet() {
        assert_eq!(double_to_string(1.5), "1.5");
        assert_eq!(double_to_string(100.0), "100");
        assert_eq!(double_to_string(0.0001), "0.0001");
        assert_eq!(double_to_string(0.00001), "1E-05");
        assert_eq!(double_to_string(1e15), "1E+15");
        assert_eq!(double_to_string(123_456_789_012_345.0), "123456789012345");
        assert_eq!(double_to_string(-2.5e20), "-2.5E+20");
        assert_eq!(double_to_string(f64::NAN), "NaN");
        assert_eq!(double_to_string(f64::NEG_INFINITY), "-Infinity");
        assert_eq!(double_to_string(0.1 + 0.2), "0.30000000000000004");
    }

    /// Covers the case: standard number formats.
    #[test]
    fn standard_number_formats() {
        let int = |v: i128| Num::Int(v, 32, true);
        assert_eq!(
            format_number("N2", Num::Float(1234.5678, false)).as_deref(),
            Ok("1,234.57")
        );
        assert_eq!(
            format_number("N0", Num::Float(2.5, false)).as_deref(),
            Ok("3")
        );
        assert_eq!(
            format_number("F1", Num::Float(2.25, false)).as_deref(),
            Ok("2.3")
        );
        assert_eq!(format_number("D5", int(42)).as_deref(), Ok("00042"));
        assert_eq!(format_number("X", int(255)).as_deref(), Ok("FF"));
        assert_eq!(format_number("x4", int(255)).as_deref(), Ok("00ff"));
        assert_eq!(format_number("X", int(-1)).as_deref(), Ok("FFFFFFFF"));
        assert_eq!(
            format_number("P1", Num::Float(0.256, false)).as_deref(),
            Ok("25.6%")
        );
        assert_eq!(
            format_number("C2", Num::Float(1234.5, false)).as_deref(),
            Ok("$1,234.50")
        );
        assert_eq!(
            format_number("E2", Num::Float(1234.5, false)).as_deref(),
            Ok("1.23E+003")
        );
        assert_eq!(
            format_number("G3", Num::Float(1234.5, false)).as_deref(),
            Ok("1.23E+03")
        );
        assert_eq!(
            format_number("N2", int(-1234567)).as_deref(),
            Ok("-1,234,567.00")
        );
    }

    /// Covers the case: custom number formats.
    #[test]
    fn custom_number_formats() {
        let f = |spec: &str, v: f64| format_number(spec, Num::Float(v, false)).unwrap_or_default();
        assert_eq!(f("0.00", 2.34567), "2.35");
        assert_eq!(f("#,##0", 1234567.0), "1,234,567");
        assert_eq!(f("00000", 42.0), "00042");
        assert_eq!(f("#.##", 2.5), "2.5");
        assert_eq!(f("#.##", 2.0), "2");
        assert_eq!(f("0.0%", 0.256), "25.6%");
        assert_eq!(f("0.00;(0.00)", -3.5), "(3.50)");
        assert_eq!(f("0.0", -3.25), "-3.3");
    }

    /// Covers the case: dates round trip through ticks.
    #[test]
    fn dates_round_trip_through_ticks() {
        let ticks = ticks_from_civil(2026, 12, 3, 17, 4, 5, 1_234_567).unwrap_or(0);
        let civil = civil_from_ticks(ticks);
        assert_eq!((civil.year, civil.month, civil.day), (2026, 12, 3));
        assert_eq!((civil.hour, civil.minute, civil.second), (17, 4, 5));
        assert_eq!(civil.weekday, 4);
        assert_eq!(
            format_datetime("yyyy-MM-dd HH:mm:ss", ticks, DateTimeKind::Unspecified).as_deref(),
            Ok("2026-12-03 17:04:05")
        );
        assert_eq!(
            format_datetime(
                "dddd, MMMM d, yyyy h:mm tt",
                ticks,
                DateTimeKind::Unspecified
            )
            .as_deref(),
            Ok("Thursday, December 3, 2026 5:04 PM")
        );
        assert_eq!(
            format_datetime("s", ticks, DateTimeKind::Unspecified).as_deref(),
            Ok("2026-12-03T17:04:05")
        );
        assert_eq!(
            format_datetime("o", ticks, DateTimeKind::Utc).as_deref(),
            Ok("2026-12-03T17:04:05.1234567Z")
        );
    }

    /// Covers the case: time span text.
    #[test]
    fn time_span_text() {
        assert_eq!(timespan_text(36_000_000_000), "01:00:00");
        assert_eq!(timespan_text(-10_000_000), "-00:00:01");
        assert_eq!(
            timespan_text(864_000_000_000 + 5_000_000),
            "1.00:00:00.5000000"
        );
        assert_eq!(
            format_timespan("g", 36_000_000_000).as_deref(),
            Ok("1:00:00")
        );
        assert_eq!(
            format_timespan("hh\\:mm", 36_000_000_000).as_deref(),
            Ok("01:00")
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
