// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::numfmt
// Responsibility:   Standard and custom .NET number formats and number parsing.
// Dependencies:     rust_decimal
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Number formatting and parsing with the rules of .NET.
//!
//! Formatting works on the exact decimal expansion of the value and rounds
//! half away from zero at the requested digit, as .NET Core 3.0 and later
//! do.

use std::str::FromStr;

use nurt_ps_runtime::error::RuntimeError;
use rust_decimal::Decimal;

use crate::culture::Culture;
use crate::util::format_error;

/// A number to format.
#[derive(Clone, Debug)]
pub(crate) enum Num {
    /// An integer with the width in bits of its type.
    Int { value: i128, bits: u32 },
    /// `float` or `double`.
    Float { value: f64, single: bool },
    /// `decimal`.
    Dec(Decimal),
}

struct Exact {
    neg: bool,
    int: Vec<u8>,
    frac: Vec<u8>,
}

/// Returns the decimal digits of the text.
fn digits_of(text: &str) -> Vec<u8> {
    text.bytes()
        .filter(u8::is_ascii_digit)
        .map(|b| b - b'0')
        .collect()
}

impl Exact {
    /// Parses the text into an exact decimal number with the sign.
    fn parse(neg: bool, text: &str) -> Exact {
        let (int, frac) = match text.split_once('.') {
            Some((i, f)) => (digits_of(i), digits_of(f)),
            None => (digits_of(text), Vec::new()),
        };
        let int = if int.is_empty() { vec![0] } else { int };
        Exact { neg, int, frac }
    }

    /// Builds the exact decimal number of the number with the precision.
    fn of(num: &Num, precision: usize) -> Exact {
        match num {
            Num::Int { value, .. } => Exact::parse(*value < 0, &value.unsigned_abs().to_string()),
            Num::Float { value, .. } => {
                let text = format!("{:.*}", precision.min(1100), value.abs());
                Exact::parse(value.is_sign_negative(), &text)
            }
            Num::Dec(d) => Exact::parse(d.is_sign_negative() && !d.is_zero(), &d.abs().to_string()),
        }
    }

    /// Returns whether the number is zero.
    fn is_zero(&self) -> bool {
        self.int.iter().all(|d| *d == 0) && self.frac.iter().all(|d| *d == 0)
    }

    /// Rounds the fraction to the number of places.
    fn round_frac(mut self, places: usize) -> Exact {
        if self.frac.len() <= places {
            self.frac.resize(places, 0);
            return self;
        }
        let up = self.frac.get(places).is_some_and(|d| *d >= 5);
        self.frac.truncate(places);
        if up {
            let mut carry = true;
            for digit in self.frac.iter_mut().rev() {
                if *digit == 9 {
                    *digit = 0;
                } else {
                    *digit += 1;
                    carry = false;
                    break;
                }
            }
            if carry {
                for digit in self.int.iter_mut().rev() {
                    if *digit == 9 {
                        *digit = 0;
                    } else {
                        *digit += 1;
                        carry = false;
                        break;
                    }
                }
                if carry {
                    self.int.insert(0, 1);
                }
            }
        }
        self
    }

    /// Shifts the decimal point by the number of places.
    fn shift(&mut self, places: i32) {
        if places > 0 {
            for _ in 0..places {
                let moved = if self.frac.is_empty() {
                    0
                } else {
                    self.frac.remove(0)
                };
                self.int.push(moved);
            }
        } else if places < 0 {
            for _ in 0..(-places) {
                let moved = self.int.pop().unwrap_or(0);
                if self.int.is_empty() {
                    self.int.push(0);
                }
                self.frac.insert(0, moved);
            }
        }
    }

    /// Returns the integer digits as text.
    fn int_text(&self) -> String {
        let text: String = self.int.iter().map(|d| char::from(b'0' + d)).collect();
        let trimmed = text.trim_start_matches('0');
        if trimmed.is_empty() {
            "0".to_owned()
        } else {
            trimmed.to_owned()
        }
    }

    /// Returns the fraction digits as text.
    fn frac_text(&self) -> String {
        self.frac.iter().map(|d| char::from(b'0' + d)).collect()
    }

    /// Returns the given number of significant digits and the exponent.
    fn significant(&self, count: usize) -> (Vec<u8>, i32) {
        let mut all: Vec<u8> = self.int.clone();
        all.extend(self.frac.iter());
        let first = match all.iter().position(|d| *d != 0) {
            Some(i) => i,
            None => return (vec![0; count], 0),
        };
        let mut exponent = (num_traits::AsPrimitive::<i32>::as_(self.int.len()) - 1)
            - num_traits::AsPrimitive::<i32>::as_(first);
        let mut digits: Vec<u8> = all.get(first..).unwrap_or_default().to_vec();
        if digits.len() > count {
            let up = digits.get(count).is_some_and(|d| *d >= 5);
            digits.truncate(count);
            if up {
                let mut carry = true;
                for digit in digits.iter_mut().rev() {
                    if *digit == 9 {
                        *digit = 0;
                    } else {
                        *digit += 1;
                        carry = false;
                        break;
                    }
                }
                if carry {
                    digits.insert(0, 1);
                    digits.truncate(count);
                    exponent += 1;
                }
            }
        } else {
            digits.resize(count, 0);
        }
        (digits, exponent)
    }
}

/// Inserts `separator` between groups of three digits of `digits`.
pub(crate) fn group_digits(digits: &str, separator: &str) -> String {
    let chars: Vec<char> = digits.chars().collect();
    let mut out = String::new();
    for (i, c) in chars.iter().enumerate() {
        if i > 0 && (chars.len() - i).is_multiple_of(3) {
            out.push_str(separator);
        }
        out.push(*c);
    }
    out
}

/// Returns the shortest digits that represent the value and the exponent.
fn shortest(value: f64, single: bool) -> (Vec<u8>, i32) {
    let text = if single {
        format!("{:e}", num_traits::AsPrimitive::<f32>::as_(value.abs()))
    } else {
        format!("{:e}", value.abs())
    };
    let (mantissa, exponent) = text.split_once('e').unwrap_or((text.as_str(), "0"));
    let mut digits = digits_of(mantissa);
    while digits.len() > 1 && digits.last() == Some(&0) {
        digits.pop();
    }
    (digits, exponent.parse::<i32>().unwrap_or(0))
}

/// Formats the digits in scientific notation.
fn scientific_text(
    digits: &[u8],
    exponent: i32,
    c: &Culture,
    letter: char,
    min_exp_digits: usize,
) -> String {
    let mut out = String::new();
    out.push(char::from(b'0' + digits.first().copied().unwrap_or(0)));
    if digits.len() > 1 {
        out.push_str(c.decimal);
        out.extend(
            digits
                .get(1..)
                .unwrap_or_default()
                .iter()
                .map(|d| char::from(b'0' + d)),
        );
    }
    out.push(letter);
    out.push(if exponent < 0 { '-' } else { '+' });
    out.push_str(&format!(
        "{:0width$}",
        exponent.unsigned_abs(),
        width = min_exp_digits
    ));
    out
}

/// Formats the digits in the general notation.
fn general_text(
    digits: &[u8],
    exponent: i32,
    max_digits: i32,
    c: &Culture,
    letter: char,
) -> String {
    if exponent >= max_digits || exponent < -4 {
        return scientific_text(digits, exponent, c, letter, 2);
    }
    let mut out = String::new();
    if exponent >= 0 {
        let int_len = num_traits::AsPrimitive::<usize>::as_(exponent + 1);
        for i in 0..int_len {
            out.push(char::from(b'0' + digits.get(i).copied().unwrap_or(0)));
        }
        if digits.len() > int_len {
            out.push_str(c.decimal);
            out.extend(
                digits
                    .get(int_len..)
                    .unwrap_or_default()
                    .iter()
                    .map(|d| char::from(b'0' + d)),
            );
        }
    } else {
        out.push('0');
        out.push_str(c.decimal);
        for _ in 0..(-exponent - 1) {
            out.push('0');
        }
        out.extend(digits.iter().map(|d| char::from(b'0' + d)));
    }
    out
}

/// Prepends the minus sign to the text when the number is negative.
fn with_sign(neg: bool, text: String) -> String {
    if neg { format!("-{text}") } else { text }
}

/// Returns the default text of the number for the culture.
fn default_text(num: &Num, c: &Culture) -> String {
    match num {
        Num::Int { value, .. } => value.to_string(),
        Num::Float { value, single } => {
            if value.is_nan() {
                return "NaN".to_owned();
            }
            if value.is_infinite() {
                let text = if *value < 0.0 {
                    "-Infinity"
                } else {
                    "Infinity"
                };
                return text.to_owned();
            }
            let (digits, exponent) = shortest(*value, *single);
            let limit = if *single { 7 } else { 15 };
            let zero = *value == 0.0;
            let body = if zero {
                "0".to_owned()
            } else {
                general_text(&digits, exponent, limit, c, 'E')
            };
            with_sign(value.is_sign_negative(), body)
        }
        Num::Dec(d) => d.to_string().replace('.', c.decimal),
    }
}

/// Formats `num` with the .NET format string `fmt` in culture `c`.
///
/// # Errors
///
/// `System.FormatException` for a standard format the type does not
/// support.
pub(crate) fn format_num(num: &Num, fmt: &str, c: &Culture) -> Result<String, RuntimeError> {
    if let Num::Float { value, .. } = num
        && (value.is_nan() || value.is_infinite())
    {
        return Ok(default_text(num, c));
    }
    if fmt.is_empty() {
        return Ok(default_text(num, c));
    }
    if is_standard(fmt) {
        return format_standard(num, fmt, c);
    }
    Ok(format_custom(num, fmt, c))
}

/// Returns whether the format is a standard format specifier.
fn is_standard(fmt: &str) -> bool {
    let mut chars = fmt.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() => {
            let rest: String = chars.collect();
            rest.len() <= 2
                && rest.bytes().all(|b| b.is_ascii_digit())
                && "CDEFGNPRXBcdefgnprxb".contains(first)
        }
        _ => false,
    }
}

/// Formats the number with the standard format specifier.
fn format_standard(num: &Num, fmt: &str, c: &Culture) -> Result<String, RuntimeError> {
    let spec = fmt.chars().next().unwrap_or('G');
    let digits_text = &fmt[1..];
    let precision: Option<usize> = if digits_text.is_empty() {
        None
    } else {
        digits_text.parse::<usize>().ok()
    };
    let invalid = || format_error("Format specifier was invalid.");
    match spec.to_ascii_uppercase() {
        'D' => {
            let Num::Int { value, .. } = num else {
                return Err(invalid());
            };
            let mut text = value.unsigned_abs().to_string();
            if let Some(p) = precision {
                while text.len() < p {
                    text.insert(0, '0');
                }
            }
            Ok(with_sign(*value < 0, text))
        }
        'X' | 'B' => {
            let Num::Int { value, bits } = num else {
                return Err(invalid());
            };
            let mask: u128 = if *bits >= 128 {
                u128::MAX
            } else {
                (1u128 << *bits) - 1
            };
            let raw = num_traits::AsPrimitive::<u128>::as_(*value) & mask;
            let mut text = if spec.eq_ignore_ascii_case(&'x') {
                format!("{raw:x}")
            } else {
                format!("{raw:b}")
            };
            if spec == 'X' {
                text = text.to_uppercase();
            }
            if let Some(p) = precision {
                while text.len() < p {
                    text.insert(0, '0');
                }
            }
            Ok(text)
        }
        'F' | 'N' | 'C' | 'P' => {
            let places = precision.unwrap_or(2);
            let mut exact = Exact::of(num, places + 30);
            if spec.eq_ignore_ascii_case(&'p') {
                exact.shift(2);
            }
            let neg = exact.neg;
            let rounded = exact.round_frac(places);
            let int_text = rounded.int_text();
            let frac_text = rounded.frac_text();
            let grouped = if spec.eq_ignore_ascii_case(&'f') {
                int_text
            } else {
                group_digits(&int_text, c.group)
            };
            let mut body = grouped;
            if !frac_text.is_empty() {
                body.push_str(c.decimal);
                body.push_str(&frac_text);
            }
            let result = match spec.to_ascii_uppercase() {
                'C' => {
                    let pattern = if neg { c.cur_neg } else { c.cur_pos };
                    pattern.replacen('n', &body, 1)
                }
                'P' => {
                    let pattern = if neg { c.pct_neg } else { c.pct_pos };
                    pattern.replacen('n', &body, 1)
                }
                _ => with_sign(neg, body),
            };
            Ok(result)
        }
        'E' => {
            let places = precision.unwrap_or(6);
            let exact = Exact::of(num, places + 40);
            let neg = exact.neg;
            let (digits, exponent) = exact.significant(places + 1);
            let letter = if spec == 'e' { 'e' } else { 'E' };
            let mut text = scientific_text(&digits, exponent, c, letter, 3);
            if places == 0 {
                text = text.replacen(c.decimal, "", 1);
            }
            Ok(with_sign(neg, text))
        }
        'G' | 'R' => {
            if spec.eq_ignore_ascii_case(&'r') || precision.is_none() || precision == Some(0) {
                return Ok(default_text(num, c));
            }
            let places = precision.unwrap_or(15);
            let exact = Exact::of(num, places + 40);
            let neg = exact.neg;
            let (mut digits, exponent) = exact.significant(places);
            while digits.len() > 1 && digits.last() == Some(&0) {
                digits.pop();
            }
            let letter = if spec == 'g' { 'e' } else { 'E' };
            let max = i32::try_from(places).unwrap_or(15);
            Ok(with_sign(
                neg,
                general_text(&digits, exponent, max, c, letter),
            ))
        }
        _ => Err(invalid()),
    }
}

enum Tok {
    Lit(String),
    Digit(char),
    Point,
    Group,
    Percent,
    Permille,
    Exp {
        plus: bool,
        min_digits: usize,
        letter: char,
    },
}

/// Splits the section of a custom format into tokens.
fn tokenize(section: &str) -> Vec<Tok> {
    let chars: Vec<char> = section.chars().collect();
    let mut toks: Vec<Tok> = Vec::new();
    let mut seen_point = false;
    let mut i = 0;
    let push_lit = |toks: &mut Vec<Tok>, text: &str| {
        if let Some(Tok::Lit(last)) = toks.last_mut() {
            last.push_str(text);
        } else {
            toks.push(Tok::Lit(text.to_owned()));
        }
    };
    let peek = |k: usize| chars.get(k).copied();
    while let Some(ch) = peek(i) {
        match ch {
            '\'' | '"' => {
                let mut j = i + 1;
                let mut text = String::new();
                while let Some(inner) = peek(j)
                    && inner != ch
                {
                    text.push(inner);
                    j += 1;
                }
                push_lit(&mut toks, &text);
                i = j + 1;
                continue;
            }
            '\\' => {
                if let Some(next) = peek(i + 1) {
                    push_lit(&mut toks, &next.to_string());
                }
                i += 2;
                continue;
            }
            '0' | '#' => toks.push(Tok::Digit(ch)),
            '.' => {
                if seen_point {
                    push_lit(&mut toks, ".");
                } else {
                    seen_point = true;
                    toks.push(Tok::Point);
                }
            }
            ',' => toks.push(Tok::Group),
            '%' => toks.push(Tok::Percent),
            '\u{2030}' => toks.push(Tok::Permille),
            'E' | 'e' => {
                let mut j = i + 1;
                let mut plus = false;
                let mut ok = false;
                if matches!(peek(j), Some('+' | '-')) {
                    plus = peek(j) == Some('+');
                    j += 1;
                    ok = peek(j) == Some('0');
                } else if peek(j) == Some('0') {
                    ok = true;
                }
                if ok {
                    let mut zeros = 0;
                    while peek(j) == Some('0') {
                        zeros += 1;
                        j += 1;
                    }
                    toks.push(Tok::Exp {
                        plus,
                        min_digits: zeros,
                        letter: ch,
                    });
                    i = j;
                    continue;
                }
                push_lit(&mut toks, &ch.to_string());
            }
            other => push_lit(&mut toks, &other.to_string()),
        }
        i += 1;
    }
    toks
}

/// Splits the custom format into its sections.
fn split_sections(fmt: &str) -> Vec<String> {
    let mut sections = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in fmt.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        match (quote, ch) {
            (_, '\\') => {
                current.push(ch);
                escaped = true;
            }
            (Some(q), c) if c == q => {
                current.push(c);
                quote = None;
            }
            (Some(_), c) => current.push(c),
            (None, '\'' | '"') => {
                current.push(ch);
                quote = Some(ch);
            }
            (None, ';') => {
                sections.push(std::mem::take(&mut current));
            }
            (None, c) => current.push(c),
        }
    }
    sections.push(current);
    sections
}

/// Formats the number with the custom format.
fn format_custom(num: &Num, fmt: &str, c: &Culture) -> String {
    let sections = split_sections(fmt);
    let exact_all = Exact::of(num, 80);
    let zero = exact_all.is_zero();
    let neg = exact_all.neg && !zero;
    let index = if zero && sections.len() >= 3 {
        2
    } else if neg && sections.len() >= 2 {
        1
    } else {
        0
    };
    let toks = sections
        .get(index)
        .or_else(|| sections.last())
        .map(|section| tokenize(section))
        .unwrap_or_default();
    let sign_prefix = neg && index == 0;

    let point = toks.iter().position(|t| matches!(t, Tok::Point));
    let int_end = point.unwrap_or(toks.len());
    let int_slots: Vec<(usize, char)> = toks
        .get(..int_end)
        .unwrap_or_default()
        .iter()
        .enumerate()
        .filter_map(|(i, t)| match t {
            Tok::Digit(d) => Some((i, *d)),
            _ => None,
        })
        .collect();
    let frac_slots: Vec<(usize, char)> = match point {
        Some(p) => toks
            .get(p + 1..)
            .unwrap_or_default()
            .iter()
            .enumerate()
            .filter_map(|(i, t)| match t {
                Tok::Digit(d) => Some((p + 1 + i, *d)),
                _ => None,
            })
            .collect(),
        None => Vec::new(),
    };
    let last_int_digit = int_slots.last().map(|s| s.0);
    let first_int_digit = int_slots.first().map(|s| s.0);
    let mut has_group = false;
    let mut scale = 0i32;
    for (i, t) in toks.get(..int_end).unwrap_or_default().iter().enumerate() {
        if matches!(t, Tok::Group) {
            match (first_int_digit, last_int_digit) {
                (Some(f), Some(l)) if i > f && i < l => has_group = true,
                (Some(_), Some(l)) if i > l => scale += 1,
                _ => {}
            }
        }
    }
    let mut factor = 0i32;
    for t in &toks {
        match t {
            Tok::Percent => factor += 2,
            Tok::Permille => factor += 3,
            _ => {}
        }
    }
    let exp_tok = toks.iter().find_map(|t| match t {
        Tok::Exp {
            plus,
            min_digits,
            letter,
        } => Some((*plus, *min_digits, *letter)),
        _ => None,
    });

    let mut exact = Exact::of(num, 120);
    exact.shift(factor - 3 * scale);
    let n_int = int_slots.len();
    let n_frac = frac_slots.len();
    let mut exp_text = String::new();
    let (int_digits, frac_digits): (String, String) = match exp_tok {
        Some((plus, min_digits, letter)) => {
            let nint = n_int.max(1);
            let (digits, e10) = exact.significant(nint + n_frac);
            let shown = if exact.is_zero() {
                0
            } else {
                e10 - (num_traits::AsPrimitive::<i32>::as_(nint) - 1)
            };
            exp_text.push(letter);
            if shown < 0 {
                exp_text.push('-');
            } else if plus {
                exp_text.push('+');
            }
            exp_text.push_str(&format!(
                "{:0width$}",
                shown.unsigned_abs(),
                width = min_digits
            ));
            let ds: String = digits.iter().map(|d| char::from(b'0' + d)).collect();
            (ds[..nint].to_owned(), ds[nint..].to_owned())
        }
        None => {
            let rounded = exact.round_frac(n_frac);
            let int_text = rounded.int_text();
            let int_text = if int_text == "0" {
                String::new()
            } else {
                int_text
            };
            (int_text, rounded.frac_text())
        }
    };

    let int_chars: Vec<char> = int_digits.chars().collect();
    let mut slot_texts: Vec<String> = Vec::new();
    for (k, (_, placeholder)) in int_slots.iter().enumerate() {
        let offset = num_traits::AsPrimitive::<isize>::as_(int_chars.len())
            - num_traits::AsPrimitive::<isize>::as_(n_int);
        if k == 0 && offset > 0 {
            slot_texts.push(
                int_chars
                    .get(..=num_traits::AsPrimitive::<usize>::as_(offset))
                    .unwrap_or_default()
                    .iter()
                    .collect(),
            );
            continue;
        }
        let idx = num_traits::AsPrimitive::<isize>::as_(k) + offset;
        if let Some(digit) = int_chars.get(num_traits::AsPrimitive::<usize>::as_(idx)) {
            slot_texts.push(digit.to_string());
        } else if *placeholder == '0' {
            slot_texts.push("0".to_owned());
        } else {
            slot_texts.push(String::new());
        }
    }
    let literal_inside = match (first_int_digit, last_int_digit) {
        (Some(f), Some(l)) => toks
            .get(f..=l)
            .unwrap_or_default()
            .iter()
            .any(|t| matches!(t, Tok::Lit(_))),
        _ => false,
    };
    if has_group && !literal_inside {
        let joined = group_digits(&slot_texts.concat(), c.group);
        for (k, slot) in slot_texts.iter_mut().enumerate() {
            *slot = if k == 0 {
                joined.clone()
            } else {
                String::new()
            };
        }
    }

    let frac_chars: Vec<char> = frac_digits.chars().collect();
    let mut last_keep: isize = -1;
    for (k, (_, placeholder)) in frac_slots.iter().enumerate() {
        let digit = frac_chars.get(k).copied().unwrap_or('0');
        if digit != '0' || *placeholder == '0' {
            last_keep = num_traits::AsPrimitive::<isize>::as_(k);
        }
    }

    let mut out = String::new();
    let mut int_seen = 0usize;
    let mut frac_seen = 0usize;
    for (i, tok) in toks.iter().enumerate() {
        match tok {
            Tok::Lit(text) => out.push_str(text),
            Tok::Digit(_) => {
                if i < int_end {
                    if let Some(text) = slot_texts.get(int_seen) {
                        out.push_str(text);
                    }
                    int_seen += 1;
                } else {
                    if num_traits::AsPrimitive::<isize>::as_(frac_seen) <= last_keep {
                        out.push(frac_chars.get(frac_seen).copied().unwrap_or('0'));
                    }
                    frac_seen += 1;
                }
            }
            Tok::Point => {
                if last_keep >= 0 {
                    out.push_str(c.decimal);
                }
            }
            Tok::Group => {}
            Tok::Percent => out.push('%'),
            Tok::Permille => out.push('\u{2030}'),
            Tok::Exp { .. } => out.push_str(&exp_text),
        }
    }
    if sign_prefix { format!("-{out}") } else { out }
}

/// Flags of `System.Globalization.NumberStyles`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Style {
    pub(crate) leading_white: bool,
    pub(crate) trailing_white: bool,
    pub(crate) leading_sign: bool,
    pub(crate) trailing_sign: bool,
    pub(crate) parentheses: bool,
    pub(crate) decimal_point: bool,
    pub(crate) thousands: bool,
    pub(crate) exponent: bool,
    pub(crate) currency: bool,
    pub(crate) hex: bool,
}

impl Style {
    /// The styles for the flag bits of `NumberStyles`.
    pub(crate) fn from_flags(flags: i128) -> Style {
        Style {
            leading_white: flags & 1 != 0,
            trailing_white: flags & 2 != 0,
            leading_sign: flags & 4 != 0,
            trailing_sign: flags & 8 != 0,
            parentheses: flags & 16 != 0,
            decimal_point: flags & 32 != 0,
            thousands: flags & 64 != 0,
            exponent: flags & 128 != 0,
            currency: flags & 256 != 0,
            hex: flags & 512 != 0,
        }
    }

    /// `NumberStyles.Integer`.
    pub(crate) fn integer() -> Style {
        Style::from_flags(7)
    }

    /// The default of `double.Parse`: `Float | AllowThousands`.
    pub(crate) fn float_default() -> Style {
        Style::from_flags(167 | 64)
    }

    /// The default of `decimal.Parse`: `Number`.
    pub(crate) fn number() -> Style {
        Style::from_flags(111)
    }
}

/// A parsed decimal number.
#[derive(Clone, Debug)]
pub(crate) struct Parsed {
    pub(crate) neg: bool,
    pub(crate) int: String,
    pub(crate) frac: String,
    pub(crate) exp: i32,
}

impl Parsed {
    /// The value as an integer, when it has no fractional part.
    pub(crate) fn to_integer(&self) -> Option<i128> {
        let mut digits = format!("{}{}", self.int, self.frac);
        let point = num_traits::AsPrimitive::<i64>::as_(self.int.len()) + i64::from(self.exp);
        if point < 0 {
            return if digits.bytes().all(|b| b == b'0') {
                Some(0)
            } else {
                None
            };
        }
        let point = num_traits::AsPrimitive::<usize>::as_(point);
        if point < digits.len() {
            if !digits[point..].bytes().all(|b| b == b'0') {
                return None;
            }
            digits.truncate(point);
        } else {
            if point - digits.len() > 40 {
                return None;
            }
            while digits.len() < point {
                digits.push('0');
            }
        }
        let magnitude = if digits.is_empty() {
            0
        } else {
            i128::from_str(&digits).ok()?
        };
        Some(if self.neg { -magnitude } else { magnitude })
    }

    /// The value as `double`.
    pub(crate) fn to_f64(&self) -> Option<f64> {
        let frac = if self.frac.is_empty() {
            "0"
        } else {
            &self.frac
        };
        let text = format!(
            "{}{}.{}e{}",
            if self.neg { "-" } else { "" },
            self.int,
            frac,
            self.exp
        );
        text.parse::<f64>().ok()
    }

    /// The value as `decimal`.
    pub(crate) fn to_decimal(&self) -> Option<Decimal> {
        let frac = if self.frac.is_empty() {
            "0"
        } else {
            &self.frac
        };
        let text = format!(
            "{}{}.{}e{}",
            if self.neg { "-" } else { "" },
            self.int,
            frac,
            self.exp
        );
        Decimal::from_scientific(&text).ok()
    }
}

/// Parses `text` as a decimal number in culture `c`; `None` when the text
/// is not valid under `style`.
pub(crate) fn parse_number(text: &str, c: &Culture, style: &Style) -> Option<Parsed> {
    let mut s: &str = text;
    let is_white = |ch: char| matches!(ch, ' ' | '\t' | '\n' | '\r' | '\u{b}' | '\u{c}');
    if style.leading_white {
        s = s.trim_start_matches(is_white);
    }
    if style.trailing_white {
        s = s.trim_end_matches(is_white);
    }
    let mut neg = false;
    let mut paren = false;
    if style.parentheses && s.starts_with('(') && s.ends_with(')') {
        paren = true;
        neg = true;
        s = &s[1..s.len() - 1];
    }
    if style.currency
        && let Some(rest) = s.strip_prefix(c.currency)
    {
        s = rest;
    }
    if style.leading_sign && !paren {
        if let Some(rest) = s.strip_prefix('-') {
            neg = true;
            s = rest;
        } else if let Some(rest) = s.strip_prefix('+') {
            s = rest;
        }
    }
    if style.currency
        && let Some(rest) = s.strip_prefix(c.currency)
    {
        s = rest;
    }
    if style.trailing_sign && !paren {
        if let Some(rest) = s.strip_suffix('-') {
            neg = true;
            s = rest;
        } else if let Some(rest) = s.strip_suffix('+') {
            s = rest;
        }
    }
    if style.trailing_white {
        s = s.trim_end_matches(is_white);
    }
    let mut int = String::new();
    let mut frac = String::new();
    let mut exp = 0i32;
    let mut rest = s;
    while let Some(ch) = rest.chars().next() {
        if ch.is_ascii_digit() {
            int.push(ch);
            rest = &rest[1..];
        } else if style.thousands
            && !c.group.is_empty()
            && rest.starts_with(c.group)
            && !int.is_empty()
        {
            rest = &rest[c.group.len()..];
        } else {
            break;
        }
    }
    if style.decimal_point && rest.starts_with(c.decimal) {
        rest = &rest[c.decimal.len()..];
        while let Some(ch) = rest.chars().next() {
            if ch.is_ascii_digit() {
                frac.push(ch);
                rest = &rest[1..];
            } else {
                break;
            }
        }
    }
    if int.is_empty() && frac.is_empty() {
        return None;
    }
    if int.is_empty() {
        int.push('0');
    }
    if style.exponent && (rest.starts_with('e') || rest.starts_with('E')) {
        let tail = &rest[1..];
        let (sign, digits) = if let Some(d) = tail.strip_prefix('-') {
            (-1i32, d)
        } else if let Some(d) = tail.strip_prefix('+') {
            (1i32, d)
        } else {
            (1i32, tail)
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        exp = sign * digits.parse::<i32>().ok()?;
        rest = "";
    }
    if !rest.is_empty() {
        return None;
    }
    Some(Parsed {
        neg,
        int,
        frac,
        exp,
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
