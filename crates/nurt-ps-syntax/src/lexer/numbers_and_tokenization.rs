// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::lexer::numbers_and_tokenization
// Responsibility:   Lexing of numbers and escape sequences, and the driver that tokenizes the source text.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Resolves the escape sequences of the text of a double-quoted string:
/// `` `n ``, `` `t ``, `` `0 ``, `` `u{1F600} `` and the other sequences of
/// PowerShell, and, unless `here` is set, a doubled quote character. Text
/// between embedded variables of an expandable string is converted with
/// this function.
#[must_use]
pub fn unescape_expandable(text: &str, here: bool) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '`' {
            let Some(e) = chars.next() else {
                continue;
            };
            if e == 'u' && chars.peek() == Some(&'{') {
                let mut look = chars.clone();
                look.next();
                let mut digits = 0u32;
                let mut code = 0u32;
                while let Some(h) = look.peek().copied() {
                    match h.to_digit(16) {
                        Some(d) if digits < 6 => {
                            code = code * 16 + d;
                            digits += 1;
                            look.next();
                        }
                        _ => break,
                    }
                }
                if digits > 0 && look.peek() == Some(&'}') {
                    look.next();
                    if let Some(ch) = char::from_u32(code) {
                        out.push(ch);
                    }
                    chars = look;
                    continue;
                }
            }
            out.push(simple_escape(e));
        } else if !here && is_double_quote(c) && chars.peek().copied().is_some_and(is_double_quote)
        {
            if let Some(n) = chars.next() {
                out.push(n);
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Suffix {
    None,
    Y,
    Uy,
    S,
    Us,
    U,
    L,
    Ul,
    D,
    N,
}

/// Result of reading a number literal from the start of a text.
#[derive(Clone, Debug, PartialEq)]
pub struct LexedNumber {
    /// Length of the literal in bytes, type suffix and multiplier included.
    pub len: usize,
    /// Typed value; `None` when the literal is out of range for its type or
    /// combines a fraction or an exponent with an integer suffix.
    pub value: Option<Constant>,
    /// Whether an identifier character follows the literal directly
    /// (`12abc`), which makes the text a word instead of a number.
    pub glued: bool,
}

/// Reads the type suffix of a number.
pub(super) fn take_suffix(b: &[u8]) -> (Suffix, usize) {
    let first = b.first().map(u8::to_ascii_lowercase);
    let second = b.get(1).map(u8::to_ascii_lowercase);
    match (first, second) {
        (Some(b'u'), Some(b'y')) => (Suffix::Uy, 2),
        (Some(b'u'), Some(b's')) => (Suffix::Us, 2),
        (Some(b'u'), Some(b'l')) => (Suffix::Ul, 2),
        (Some(b'u'), _) => (Suffix::U, 1),
        (Some(b'y'), _) => (Suffix::Y, 1),
        (Some(b's'), _) => (Suffix::S, 1),
        (Some(b'l'), _) => (Suffix::L, 1),
        (Some(b'd'), _) => (Suffix::D, 1),
        (Some(b'n'), _) => (Suffix::N, 1),
        _ => (Suffix::None, 0),
    }
}

/// Reads the multiplier suffix of a number.
pub(super) fn take_multiplier(b: &[u8]) -> (u128, usize) {
    let (Some(&unit), Some(&tail)) = (b.first(), b.get(1)) else {
        return (1, 0);
    };
    if tail | 0x20 != b'b' {
        return (1, 0);
    }
    let factor: u128 = match unit | 0x20 {
        b'k' => 1 << 10,
        b'm' => 1 << 20,
        b'g' => 1 << 30,
        b't' => 1 << 40,
        b'p' => 1 << 50,
        _ => return (1, 0),
    };
    (factor, 2)
}

/// Parses the decimal digits into an integer.
pub(super) fn parse_digits(digits: &str) -> Option<u128> {
    if digits.is_empty() {
        Some(0)
    } else {
        digits.parse::<u128>().ok()
    }
}

/// Creates the integer constant of the value and the suffix.
pub(super) fn integer_constant(value: u128, suffix: Suffix) -> Option<Constant> {
    match suffix {
        Suffix::Y => i8::try_from(value).ok().map(Constant::SByte),
        Suffix::Uy => u8::try_from(value).ok().map(Constant::Byte),
        Suffix::S => i16::try_from(value).ok().map(Constant::Int16),
        Suffix::Us => u16::try_from(value).ok().map(Constant::UInt16),
        Suffix::U => u32::try_from(value)
            .ok()
            .map(Constant::UInt32)
            .or_else(|| u64::try_from(value).ok().map(Constant::UInt64)),
        Suffix::L => i64::try_from(value).ok().map(Constant::Int64),
        Suffix::Ul => u64::try_from(value).ok().map(Constant::UInt64),
        _ => None,
    }
}

/// Creates the integer constant of a radix literal.
pub(super) fn radix_constant(value: u128, suffix: Suffix, mult: u128) -> Option<Constant> {
    let value = value.checked_mul(mult)?;
    match suffix {
        Suffix::None => {
            if value <= u128::from(u32::MAX) {
                Some(Constant::Int32(num_traits::AsPrimitive::<i32>::as_(
                    num_traits::AsPrimitive::<u32>::as_(value),
                )))
            } else if value <= u128::from(u64::MAX) {
                Some(Constant::Int64(num_traits::AsPrimitive::<i64>::as_(
                    num_traits::AsPrimitive::<u64>::as_(value),
                )))
            } else {
                None
            }
        }
        Suffix::D | Suffix::N => None,
        other => integer_constant(value, other),
    }
}

/// Lexes the number of the radix.
pub(super) fn lex_radix(text: &str, radix: u32) -> LexedNumber {
    let b = text.as_bytes();
    let mut i = 2usize;
    let mut value = 0u128;
    let mut overflow = false;
    while let Some(&digit) = b.get(i) {
        let Some(d) = char::from(digit).to_digit(radix) else {
            break;
        };
        match value
            .checked_mul(u128::from(radix))
            .and_then(|v| v.checked_add(u128::from(d)))
        {
            Some(v) => value = v,
            None => overflow = true,
        }
        i += 1;
    }
    let (suffix, used) = take_suffix(b.get(i..).unwrap_or(&[]));
    i += used;
    let (mult, used) = take_multiplier(b.get(i..).unwrap_or(&[]));
    i += used;
    let glued = b
        .get(i)
        .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_');
    let result = if overflow {
        None
    } else {
        radix_constant(value, suffix, mult)
    };
    LexedNumber {
        len: i,
        value: result,
        glued,
    }
}

/// Formats the mantissa and the scale as a decimal.
pub(super) fn format_decimal(mantissa: u128, scale: i64) -> Option<Constant> {
    if scale > 28 {
        return None;
    }
    let mut digits = mantissa.to_string();
    let text = if scale <= 0 {
        let zeros = usize::try_from(-scale).ok()?;
        if digits.len() + zeros > 29 {
            return None;
        }
        digits.push_str(&"0".repeat(zeros));
        digits
    } else {
        let scale = usize::try_from(scale).ok()?;
        while digits.len() <= scale {
            digits.insert(0, '0');
        }
        let point = digits.len() - scale;
        digits.insert(point, '.');
        digits
    };
    let count = text.chars().filter(char::is_ascii_digit).count();
    if count > 29 {
        return None;
    }
    Some(Constant::Decimal(text))
}

/// Creates the real constant of the digits and the exponent.
pub(super) fn real_constant(
    int_digits: &str,
    frac: &str,
    exponent: Option<i64>,
    mult: u128,
) -> Option<Constant> {
    let mut text = String::new();
    text.push_str(if int_digits.is_empty() {
        "0"
    } else {
        int_digits
    });
    if !frac.is_empty() {
        text.push('.');
        text.push_str(frac);
    }
    if let Some(e) = exponent {
        text.push('e');
        text.push_str(&e.to_string());
    }
    let value: f64 = text.parse().ok()?;
    Some(Constant::Double(value * (mult as f64)))
}

/// Creates the default integer constant of the digits.
pub(super) fn default_integer(int_digits: &str, mult: u128) -> Option<Constant> {
    let digits = int_digits.trim_start_matches('0');
    match parse_digits(digits).and_then(|v| v.checked_mul(mult)) {
        Some(v) => {
            if let Ok(x) = i32::try_from(v) {
                Some(Constant::Int32(x))
            } else if let Ok(x) = i64::try_from(v) {
                Some(Constant::Int64(x))
            } else if v <= DECIMAL_MAX {
                Some(Constant::Decimal(v.to_string()))
            } else {
                Some(Constant::Double(v as f64))
            }
        }
        None => {
            let approx: f64 = digits.parse().ok()?;
            Some(Constant::Double(approx * (mult as f64)))
        }
    }
}

/// Creates the decimal constant of the digits and the exponent.
pub(super) fn decimal_constant(
    int_digits: &str,
    frac: &str,
    exponent: Option<i64>,
    suffix: Suffix,
    mult: u128,
) -> Option<Constant> {
    let is_real = !frac.is_empty() || exponent.is_some();
    match suffix {
        Suffix::D => {
            let digits = format!("{int_digits}{frac}");
            let mantissa = parse_digits(digits.trim_start_matches('0'))?;
            let mantissa = mantissa.checked_mul(mult)?;
            let scale = i64::try_from(frac.len()).ok()? - exponent.unwrap_or(0);
            format_decimal(mantissa, scale)
        }
        Suffix::N => {
            if is_real {
                return None;
            }
            let digits = int_digits.trim_start_matches('0');
            if mult == 1 {
                let text = if digits.is_empty() { "0" } else { digits };
                Some(Constant::BigInt(text.to_owned()))
            } else {
                parse_digits(digits)?
                    .checked_mul(mult)
                    .map(|v| Constant::BigInt(v.to_string()))
            }
        }
        Suffix::None => {
            if is_real {
                real_constant(int_digits, frac, exponent, mult)
            } else {
                default_integer(int_digits, mult)
            }
        }
        other => {
            if is_real {
                return None;
            }
            let value = parse_digits(int_digits.trim_start_matches('0'))?.checked_mul(mult)?;
            integer_constant(value, other)
        }
    }
}

/// Reads a number literal from the start of `text`: decimal (`42`, `1.5`,
/// `.5`, `1e3`), hexadecimal (`0x1F`) or binary (`0b101`), with an optional
/// type suffix (`y uy s us u l ul d n`) and multiplier (`kb mb gb tb pb`).
/// Returns `None` when `text` does not start with a number. The type is
/// chosen as PowerShell chooses it: an integer is `[int]`, then `[long]`,
/// then `[decimal]`, then `[double]`; a literal with a fraction or an
/// exponent is `[double]`; a hexadecimal or binary literal that fills 32 or
/// 64 bits is read as a negative number.
#[must_use]
#[allow(
    clippy::cognitive_complexity,
    reason = "the function handles the cases of the syntax or of the command one after another"
)]
/// Lexes the text as a number.
pub fn lex_number(text: &str) -> Option<LexedNumber> {
    let b = text.as_bytes();
    let first = *b.first()?;
    let dot_start = first == b'.' && b.get(1).is_some_and(u8::is_ascii_digit);
    if !first.is_ascii_digit() && !dot_start {
        return None;
    }
    if first == b'0' {
        let radix = match b.get(1) {
            Some(b'x' | b'X') => 16,
            Some(b'b' | b'B') => 2,
            _ => 0,
        };
        if radix != 0 && b.get(2).is_some_and(|d| char::from(*d).is_digit(radix)) {
            return Some(lex_radix(text, radix));
        }
    }
    let mut i = 0usize;
    while b.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    let int_end = i;
    let mut frac = "";
    if b.get(i) == Some(&b'.') && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
        let frac_start = i + 1;
        i = frac_start;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        frac = text.get(frac_start..i).unwrap_or("");
    }
    let int_digits = text.get(..int_end).unwrap_or("");
    let mut exponent: Option<i64> = None;
    let mut bad_exponent = false;
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        let negative = b.get(j) == Some(&b'-');
        if matches!(b.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        if b.get(j).is_some_and(u8::is_ascii_digit) {
            let digits_start = j;
            while b.get(j).is_some_and(u8::is_ascii_digit) {
                j += 1;
            }
            match text.get(digits_start..j).unwrap_or("").parse::<i64>() {
                Ok(v) if v <= 10_000 => exponent = Some(if negative { -v } else { v }),
                _ => bad_exponent = true,
            }
            i = j;
        }
    }
    let (suffix, used) = take_suffix(b.get(i..).unwrap_or(&[]));
    i += used;
    let (mult, used) = take_multiplier(b.get(i..).unwrap_or(&[]));
    i += used;
    let glued = b
        .get(i)
        .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_');
    let value = if bad_exponent {
        None
    } else {
        decimal_constant(int_digits, frac, exponent, suffix, mult)
    };
    Some(LexedNumber {
        len: i,
        value,
        glued,
    })
}

/// The number that `word` spells in full, with an optional leading sign,
/// or `None` when the word is not a number. Used for the arguments of a
/// command, where `-5` and `1kb` are numbers and `5x` is not.
#[must_use]
pub fn number_from_word(word: &str) -> Option<Constant> {
    let mut chars = word.chars();
    let first = chars.next()?;
    let (negative, body) = if is_dash(first) {
        (true, chars.as_str())
    } else if first == '+' {
        (false, chars.as_str())
    } else {
        (false, word)
    };
    let lexed = lex_number(body)?;
    if lexed.len != body.len() || lexed.glued {
        return None;
    }
    let value = lexed.value?;
    if negative {
        negate_constant(&value)
    } else {
        Some(value)
    }
}

/// The negation of a number literal, typed as PowerShell types `-literal`:
/// `-2147483648` is an `[int]` although `2147483648` is a `[long]`. Returns
/// `None` when the value cannot be negated in its type.
#[must_use]
pub fn negate_constant(value: &Constant) -> Option<Constant> {
    match value {
        Constant::SByte(v) => v.checked_neg().map(Constant::SByte),
        Constant::Byte(v) => Some(Constant::Int32(-i32::from(*v))),
        Constant::Int16(v) => v.checked_neg().map(Constant::Int16),
        Constant::UInt16(v) => Some(Constant::Int32(-i32::from(*v))),
        Constant::Int32(v) => v.checked_neg().map(Constant::Int32),
        Constant::UInt32(v) => Some(Constant::Int64(-i64::from(*v))),
        Constant::Int64(v) => {
            if *v == 2_147_483_648 {
                Some(Constant::Int32(i32::MIN))
            } else {
                v.checked_neg().map(Constant::Int64)
            }
        }
        Constant::UInt64(v) => i64::try_from(*v)
            .ok()
            .and_then(i64::checked_neg)
            .map(Constant::Int64),
        Constant::Double(v) => Some(Constant::Double(-v)),
        Constant::Decimal(text) => Some(Constant::Decimal(format!("-{text}"))),
        Constant::BigInt(text) => Some(Constant::BigInt(format!("-{text}"))),
    }
}

pub(super) struct Driver {
    pub(super) mode: Mode,
    pub(super) in_hash: bool,
    pub(super) invoked: bool,
    pub(super) member_next: bool,
    pub(super) stack: Vec<(Mode, bool)>,
}

impl Driver {
    /// Advances the tokenizer after the token scanned in the mode.
    pub(super) fn advance(&mut self, token: &Token, scanned: Mode) {
        use TokenKind as K;
        let kind = token.kind;
        if matches!(kind, K::Comment | K::LineContinuation) {
            return;
        }
        self.member_next = false;
        match kind {
            K::NewLine | K::Semi => {
                self.mode = if self.in_hash {
                    Mode::Expression
                } else {
                    Mode::Statement
                };
                self.invoked = false;
            }
            K::Pipe | K::AndAnd | K::OrOr => {
                self.mode = Mode::Statement;
                self.invoked = false;
            }
            K::LCurly | K::LParen | K::AtParen | K::DollarParen | K::AtCurly => {
                let saved = if self.invoked {
                    Mode::Command
                } else if self.mode == Mode::Statement {
                    Mode::Expression
                } else {
                    self.mode
                };
                self.stack.push((saved, self.in_hash));
                self.invoked = false;
                if kind == K::AtCurly {
                    self.mode = Mode::Expression;
                    self.in_hash = true;
                } else {
                    self.mode = Mode::Statement;
                    self.in_hash = false;
                }
            }
            K::RParen | K::RCurly => {
                if let Some((mode, hash)) = self.stack.pop() {
                    self.mode = mode;
                    self.in_hash = hash;
                } else {
                    self.mode = Mode::Statement;
                    self.in_hash = false;
                }
            }
            K::Equals
            | K::PlusEquals
            | K::MinusEquals
            | K::MultiplyEquals
            | K::DivideEquals
            | K::RemainderEquals
            | K::QuestionQuestionEquals => {
                if scanned != Mode::Command {
                    self.mode = Mode::Statement;
                }
            }
            K::Dot | K::ColonColon | K::QuestionDot if scanned != Mode::Statement => {
                self.member_next = true;
            }
            _ => {
                if scanned == Mode::Statement {
                    self.after_first(token);
                }
            }
        }
    }

    /// Updates the state of the tokenizer after the first token.
    pub(super) fn after_first(&mut self, token: &Token) {
        use TokenKind as K;
        let kind = token.kind;
        if self.invoked && !matches!(kind, K::Ampersand | K::Dot) {
            self.invoked = false;
            self.mode = Mode::Command;
            return;
        }
        self.mode = match kind {
            K::Generic => Mode::Command,
            K::StringExpandable if !token.text.chars().next().is_some_and(is_double_quote) => {
                Mode::Command
            }
            K::Ampersand | K::Dot => {
                self.invoked = true;
                Mode::Statement
            }
            K::Label => Mode::Statement,
            K::Function
            | K::Filter
            | K::Class
            | K::Enum
            | K::Using
            | K::Switch
            | K::Data
            | K::Workflow
            | K::Configuration => Mode::Command,
            K::Do
            | K::Try
            | K::Else
            | K::Finally
            | K::Begin
            | K::Process
            | K::End
            | K::Clean
            | K::Dynamicparam
            | K::Return
            | K::Throw
            | K::Exit
            | K::Break
            | K::Continue
            | K::Parallel
            | K::Sequence
            | K::InlineScript => Mode::Statement,
            _ => Mode::Expression,
        };
    }
}

/// Splits `source` into tokens without a parser. The mode of every token is
/// chosen by a heuristic that follows the usual shape of a script: the first
/// token of a statement is a keyword, a command name or an expression; the
/// rest of a command is scanned in command mode, the rest of an expression
/// in expression mode; groups restore the mode that was active before
/// them. The result ends with a token of kind [`TokenKind::EndOfInput`] and
/// lists the errors found while scanning.
#[must_use]
pub fn tokenize(source: &str) -> (Vec<Token>, Vec<ParseError>) {
    let mut tokenizer = Tokenizer::new(source);
    let mut tokens: Vec<Token> = Vec::new();
    let mut driver = Driver {
        mode: Mode::Statement,
        in_hash: false,
        invoked: false,
        member_next: false,
        stack: Vec::new(),
    };
    loop {
        let mut mode = if driver.member_next {
            Mode::Member
        } else {
            driver.mode
        };
        if mode == Mode::Command {
            let adjacent = tokens.last().is_some_and(|last| {
                matches!(
                    last.kind,
                    TokenKind::Variable
                        | TokenKind::RParen
                        | TokenKind::RBracket
                        | TokenKind::StringLiteral
                        | TokenKind::StringExpandable
                ) && last.span.end.offset as usize == tokenizer.offset()
            });
            if adjacent && matches!(tokenizer.peek_char(), Some('.' | '[')) {
                mode = Mode::Expression;
            }
        }
        let token = tokenizer.scan(mode);
        driver.advance(&token, mode);
        let done = token.kind == TokenKind::EndOfInput;
        tokens.push(token);
        if done {
            break;
        }
    }
    (tokens, tokenizer.take_errors())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
