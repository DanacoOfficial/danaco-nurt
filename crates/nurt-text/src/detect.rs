// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-text::detect
// Responsibility:   Detection of the character encoding of text and of binary content.
// Dependencies:     encoding_rs, nurt_contracts, oem_cp
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Detection of the character encoding of text and of binary content.
//!
//! Detection examines a sample from the start of the content, 64 KiB by
//! default, and applies the following rules in order:
//!
//! 1. A byte order mark selects UTF-8, `utf-16le` or `utf-16be`.
//! 2. Content that is valid UTF-8 and contains no NUL character is UTF-8.
//! 3. Content in which every second byte is zero for one character in ten
//!    or more is UTF-16 without a byte order mark.
//! 4. Content with a NUL byte is binary.
//! 5. The statistical detector `chardetng` proposes a legacy encoding. The
//!    configured legacy encodings, `windows-1250`, `ibm852`, `iso-8859-2` and
//!    `windows-1252` by default, override the proposal when one of them
//!    decodes the sample to Polish text and the proposal is either Polish
//!    text itself or implausible. Polish text has Polish letters, few other
//!    characters outside ASCII and no symbol between two letters; an
//!    implausible reading has control characters or symbols inside words.
//!    Among the Polish readings the one with the largest number of Polish
//!    letters wins, and earlier entries of the list win ties. This separates
//!    `ibm852` from `windows-1250`, which place the Polish letters at
//!    different byte values, and keeps a plausible proposal such as German
//!    text in `windows-1252`, whose letter U+00E4 reads as U+0144 in `ibm852`.
//! 6. Content whose decoded sample consists of more than one control
//!    character in twenty is binary.
//!
//! Before the statistical detector runs, content that has valid multi-byte
//! UTF-8 sequences and also invalid bytes is UTF-8 with invalid bytes, unless
//! the invalid sequences outnumber the valid multi-byte characters. It is
//! reported as `utf-8`, and decoding it fails with `E_ENCODING` at the first
//! invalid byte, so a legacy reading never mixes with the valid UTF-8
//! sequences. A legacy encoding is chosen for content without any valid
//! multi-byte UTF-8 sequence and for content in which most of the bytes above
//! ASCII are invalid in UTF-8: two letters of a single-byte encoding can form
//! a valid UTF-8 sequence by chance (`\xca\x8c`, the letters ĘŚ of
//! `windows-1250`), and such a pair does not make legacy text UTF-8.
//!
//! The chosen legacy encoding is always one that [`codec`](crate::codec)
//! decodes: `windows-1250`, `ibm852`, `iso-8859-2` or `windows-1252`.
//! Configured encodings outside this set are ignored. A proposal of
//! `chardetng` outside it, which short samples often receive, is replaced by
//! the Polish reading when one exists, and otherwise by the reading with the
//! fewest control characters and symbols inside words among the configured
//! encodings, or among all four when none of them is configured.
//!
//! UTF-16 without a byte order mark is recognised only for text in which at
//! least one character in ten lies in the range U+0000 to U+00FF, such as
//! text in Latin script. Samples shorter than 200 bytes contain few letters
//! outside ASCII, so the choice between legacy encodings is less certain
//! for them.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::num::NonZeroUsize;

use encoding_rs::{Encoding, ISO_8859_2, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1250, WINDOWS_1252};
use nurt_contracts::services::TextEncoding;
use oem_cp::code_table::DECODING_TABLE_CP852;

use crate::codec::Codec;

/// Number of bytes examined when the options do not set another size.
pub const DEFAULT_SAMPLE_SIZE: usize = 64 * 1024;

/// Legacy encodings preferred when no other list is configured, in order of
/// preference.
pub const DEFAULT_LEGACY_ENCODINGS: [&str; 4] =
    ["windows-1250", "ibm852", "iso-8859-2", "windows-1252"];

const IBM852_LABEL: &str = "ibm852";
const IBM852_ALIASES: [&str; 3] = ["ibm852", "cp852", "852"];

/// Content with more than one disallowed control character per this many
/// characters is binary.
const CONTROL_CHARACTER_RATIO: usize = 20;

/// UTF-16 without a byte order mark requires that at least one code unit in
/// this many has a zero high byte.
const UTF16_MIN_ZERO_RATIO: usize = 10;

/// UTF-16 without a byte order mark allows no more than one code unit in
/// this many with a zero low byte.
const UTF16_MAX_OPPOSITE_ZERO_RATIO: usize = 50;

/// A candidate decodes to Polish text when Polish letters outnumber other
/// letters and symbols outside ASCII at least this many times.
const POLISH_DOMINANCE: usize = 4;

const UTF8_MAX_SEQUENCE_TAIL: usize = 3;
const HIGH_SURROGATES: std::ops::RangeInclusive<u16> = 0xD800..=0xDBFF;

const POLISH_LOWERCASE: [char; 9] = [
    '\u{105}', '\u{107}', '\u{119}', '\u{142}', '\u{144}', '\u{f3}', '\u{15b}', '\u{17a}',
    '\u{17c}',
];
const POLISH_UPPERCASE: [char; 9] = [
    '\u{104}', '\u{106}', '\u{118}', '\u{141}', '\u{143}', '\u{d3}', '\u{15a}', '\u{179}',
    '\u{17b}',
];

/// Punctuation outside ASCII that occurs in Polish text and is neutral for
/// the choice of an encoding.
const NEUTRAL_PUNCTUATION: [char; 16] = [
    '\u{a0}', '\u{a7}', '\u{ab}', '\u{b0}', '\u{bb}', '\u{2013}', '\u{2014}', '\u{2018}',
    '\u{2019}', '\u{201a}', '\u{201c}', '\u{201d}', '\u{201e}', '\u{2022}', '\u{2026}', '\u{20ac}',
];

/// Punctuation outside ASCII that occurs inside words, such as the right
/// single quotation mark U+2019 used as an apostrophe.
const WORD_PUNCTUATION: [char; 2] = ['\u{2018}', '\u{2019}'];

/// Legacy encoding that detection may choose.
///
/// The encoding is either `ibm852` or a single-byte or multi-byte encoding
/// of the WHATWG Encoding Standard other than UTF-8 and UTF-16.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegacyEncoding(LegacyKind);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LegacyKind {
    Ibm852,
    Whatwg(&'static Encoding),
}

impl LegacyEncoding {
    /// Parses an encoding label, compared without regard to case.
    ///
    /// Accepts `ibm852` and its aliases `cp852` and `852`, and every label of
    /// the WHATWG Encoding Standard except those of UTF-8, UTF-16 and the
    /// replacement encoding.
    ///
    /// # Examples
    ///
    /// ```
    /// use nurt_text::detect::LegacyEncoding;
    ///
    /// assert_eq!(LegacyEncoding::from_label("CP852").map(LegacyEncoding::label).as_deref(), Some("ibm852"));
    /// assert_eq!(LegacyEncoding::from_label("latin2").map(LegacyEncoding::label).as_deref(), Some("iso-8859-2"));
    /// assert!(LegacyEncoding::from_label("utf-8").is_none());
    /// ```
    ///
    /// The example resolves the aliases `cp852` and `latin2` and rejects the label of UTF-8.
    pub fn from_label(label: &str) -> Option<Self> {
        let label = label.trim();
        if IBM852_ALIASES
            .iter()
            .any(|alias| label.eq_ignore_ascii_case(alias))
        {
            return Some(Self(LegacyKind::Ibm852));
        }
        let encoding = Encoding::for_label_no_replacement(label.as_bytes())?;
        if encoding == UTF_8 || encoding == UTF_16LE || encoding == UTF_16BE {
            return None;
        }
        Some(Self(LegacyKind::Whatwg(encoding)))
    }

    /// Canonical label in lower case, for example `ibm852` or `windows-1250`.
    pub fn label(self) -> String {
        match self.0 {
            LegacyKind::Ibm852 => IBM852_LABEL.to_owned(),
            LegacyKind::Whatwg(encoding) => whatwg_label(encoding),
        }
    }

    /// Returns `true` when [`codec`](crate::codec) decodes and encodes the
    /// encoding.
    fn is_supported(self) -> bool {
        Codec::from_label(&self.label()).is_ok()
    }

    /// Returns the text of the bytes decoded with this legacy encoding.
    fn decode(self, bytes: &[u8]) -> Cow<'_, str> {
        match self.0 {
            LegacyKind::Ibm852 => Cow::Owned(oem_cp::decode_string_complete_table(
                bytes,
                &DECODING_TABLE_CP852,
            )),
            LegacyKind::Whatwg(encoding) => encoding.decode_without_bom_handling(bytes).0,
        }
    }
}

/// Settings of [`detect`] and [`detect_prefix`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectOptions {
    legacy_encodings: Vec<LegacyEncoding>,
    sample_size: Option<NonZeroUsize>,
}

impl Default for DetectOptions {
    /// Prefers [`DEFAULT_LEGACY_ENCODINGS`] and examines
    /// [`DEFAULT_SAMPLE_SIZE`] bytes.
    fn default() -> Self {
        Self {
            legacy_encodings: DEFAULT_LEGACY_ENCODINGS
                .iter()
                .filter_map(|label| LegacyEncoding::from_label(label))
                .collect(),
            sample_size: NonZeroUsize::new(DEFAULT_SAMPLE_SIZE),
        }
    }
}

impl DetectOptions {
    /// Replaces the preferred legacy encodings, in order of preference.
    ///
    /// An empty list leaves the choice of a legacy encoding to `chardetng`
    /// alone, within the encodings that [`codec`](crate::codec) decodes.
    /// Encodings that it does not decode are never chosen.
    #[must_use]
    pub fn with_legacy_encodings(
        mut self,
        encodings: impl IntoIterator<Item = LegacyEncoding>,
    ) -> Self {
        self.legacy_encodings = encodings.into_iter().collect();
        self
    }

    /// Examines no more than `bytes` bytes from the start of the content.
    #[must_use]
    pub fn with_sample_size(mut self, bytes: NonZeroUsize) -> Self {
        self.sample_size = Some(bytes);
        self
    }

    /// Examines the whole content instead of a sample.
    #[must_use]
    pub fn with_full_scan(mut self) -> Self {
        self.sample_size = None;
        self
    }

    /// Preferred legacy encodings, in order of preference.
    pub fn legacy_encodings(&self) -> &[LegacyEncoding] {
        &self.legacy_encodings
    }

    /// Size of the examined sample; `None` when the whole content is
    /// examined.
    pub fn sample_size(&self) -> Option<NonZeroUsize> {
        self.sample_size
    }
}

/// Result of [`detect`] and [`detect_prefix`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Detection {
    /// Text in the given encoding.
    Text(TextEncoding),
    /// Content that is not text in any supported encoding.
    Binary,
}

impl Detection {
    /// Returns `true` for binary content.
    pub fn is_binary(&self) -> bool {
        matches!(self, Self::Binary)
    }

    /// Encoding of text; `None` for binary content.
    pub fn encoding(&self) -> Option<&TextEncoding> {
        match self {
            Self::Text(encoding) => Some(encoding),
            Self::Binary => None,
        }
    }

    /// Converts into the encoding of text; `None` for binary content.
    pub fn into_encoding(self) -> Option<TextEncoding> {
        match self {
            Self::Text(encoding) => Some(encoding),
            Self::Binary => None,
        }
    }
}

/// Detects whether complete content is text and in which encoding.
///
/// Only the sample selected by [`DetectOptions`] is examined; a multi-byte
/// sequence cut by the end of the sample is not an error.
///
/// # Examples
///
/// ```
/// use nurt_text::detect::{DetectOptions, detect};
///
/// let options = DetectOptions::default();
/// // Polish pangram with all nine Polish lowercase letters.
/// let text = detect("Za\u{17c}\u{f3}\u{142}\u{107} g\u{119}\u{15b}l\u{105} ja\u{17a}\u{144}\n".as_bytes(), &options);
/// assert_eq!(text.encoding().map(|encoding| encoding.label.as_str()), Some("utf-8"));
///
/// let cp1250 = detect(b"Zielona \xb3\xb9ka i \xbf\xf3\xb3ty \x9cwierszcz\n", &options);
/// assert_eq!(cp1250.encoding().map(|encoding| encoding.label.as_str()), Some("windows-1250"));
///
/// assert!(detect(b"\x7fELF\x02\x01\x01\x00\x00\x00", &options).is_binary());
/// ```
///
/// The example detects UTF-8 and windows-1250 text of a Polish pangram and a binary file.
pub fn detect(bytes: &[u8], options: &DetectOptions) -> Detection {
    detect_sample(bytes, false, options)
}

/// Detects the encoding from the first bytes of longer content.
///
/// Behaves as [`detect`], but a multi-byte sequence cut at the end of
/// `prefix` is never an error, because the content continues.
///
/// # Examples
///
/// ```
/// use nurt_text::detect::{DetectOptions, detect_prefix};
///
/// // Polish word of four characters, three of them outside ASCII.
/// let text = "\u{142}\u{f3}d\u{17a}".as_bytes();
/// let cut = &text[..text.len() - 1];
/// let detection = detect_prefix(cut, &DetectOptions::default());
/// assert_eq!(detection.encoding().map(|encoding| encoding.label.as_str()), Some("utf-8"));
/// ```
///
/// The example detects UTF-8 in a Polish word whose last character is cut.
pub fn detect_prefix(prefix: &[u8], options: &DetectOptions) -> Detection {
    detect_sample(prefix, true, options)
}

#[derive(Clone, Copy)]
struct Sample<'a> {
    bytes: &'a [u8],
    truncated: bool,
}

/// Detects the encoding of the first bytes: by a byte order mark, as UTF-8, as UTF-16 and, when none fits, as binary content for a sample with a null byte, otherwise as damaged UTF-8 or as a legacy encoding.
///
/// The sample is limited by the options, and a cut at its end is tolerated for a prefix.
fn detect_sample(bytes: &[u8], is_prefix: bool, options: &DetectOptions) -> Detection {
    let size = options
        .sample_size
        .map_or(bytes.len(), |size| size.get().min(bytes.len()));
    let sample = Sample {
        bytes: bytes.get(..size).unwrap_or(bytes),
        truncated: is_prefix || size < bytes.len(),
    };
    detect_bom(sample)
        .or_else(|| detect_utf8(sample))
        .or_else(|| detect_utf16(sample))
        .unwrap_or_else(|| {
            if memchr::memchr(0, sample.bytes).is_some() {
                Detection::Binary
            } else {
                detect_damaged_utf8(sample)
                    .unwrap_or_else(|| detect_legacy(sample, &options.legacy_encodings))
            }
        })
}

/// Detects the encoding from a byte order mark, or returns `None` when the sample has none.
fn detect_bom(sample: Sample<'_>) -> Option<Detection> {
    let (encoding, bom_length) = Encoding::for_bom(sample.bytes)?;
    let body = Sample {
        bytes: sample.bytes.get(bom_length..)?,
        ..sample
    };
    let textual = decode_strict(encoding, body).is_some_and(|text| is_textual(&text));
    Some(text_or_binary(textual, whatwg_label(encoding), true))
}

/// Detects UTF-8 content, or returns `None` when the sample is not valid UTF-8 or contains a null character.
fn detect_utf8(sample: Sample<'_>) -> Option<Detection> {
    let text = decode_strict(UTF_8, sample)?;
    if text.contains('\0') {
        return None;
    }
    Some(text_or_binary(
        is_textual(&text),
        whatwg_label(UTF_8),
        false,
    ))
}

/// Recognises UTF-8 text that contains invalid bytes.
///
/// Content with valid multi-byte UTF-8 sequences next to invalid bytes is
/// UTF-8 when the valid multi-byte characters are at least as many as the
/// invalid sequences, so that a change never mixes two encodings in one file.
/// Decoding the content fails with `E_ENCODING` at the first invalid byte.
///
/// Content in which the invalid sequences outnumber the valid multi-byte
/// characters is left to the detector of legacy encodings: in text of a
/// single-byte encoding two letters can form a valid UTF-8 sequence by chance
/// (`\xca\x8c` is ĘŚ in `windows-1250`, `\xd3\xaf` is ÓŻ), while its other
/// letters are invalid in UTF-8.
fn detect_damaged_utf8(sample: Sample<'_>) -> Option<Detection> {
    let mut multibyte = 0_usize;
    let mut invalid = 0_usize;
    let mut readable = String::new();
    let mut chunks = sample.bytes.utf8_chunks().peekable();
    while let Some(chunk) = chunks.next() {
        let text = chunk.valid();
        multibyte += text.chars().filter(|ch| !ch.is_ascii()).count();
        readable.push_str(text);
        let broken = chunk.invalid();
        let cut_by_sample = sample.truncated
            && chunks.peek().is_none()
            && broken.len() <= UTF8_MAX_SEQUENCE_TAIL
            && broken.first().is_some_and(|byte| *byte >= 0xc2);
        if !broken.is_empty() && !cut_by_sample {
            invalid += 1;
        }
    }
    if multibyte == 0 || invalid == 0 || invalid > multibyte {
        return None;
    }
    Some(text_or_binary(
        is_textual(&readable),
        whatwg_label(UTF_8),
        false,
    ))
}

/// Detects UTF-16 content without a byte order mark, or returns `None` when the byte order is not recognized or the text is not plausible.
fn detect_utf16(sample: Sample<'_>) -> Option<Detection> {
    let encoding = utf16_byte_order(sample.bytes)?;
    let text = decode_strict(encoding, sample)?;
    is_textual(&text).then(|| {
        Detection::Text(TextEncoding {
            label: whatwg_label(encoding),
            bom: false,
        })
    })
}

/// Guesses a legacy encoding of the sample and returns it as text, or as binary content
/// when the decoded text is not textual.
///
/// When the guess is not plausible Polish text, the supported encodings of `preferred`
/// are tried to read the sample as Polish.
fn detect_legacy(sample: Sample<'_>, preferred: &[LegacyEncoding]) -> Detection {
    let mut detector = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    detector.feed(sample.bytes, !sample.truncated);
    let guess = LegacyEncoding(LegacyKind::Whatwg(
        detector.guess(None, chardetng::Utf8Detection::Deny),
    ));
    let supported: Vec<LegacyEncoding> = preferred
        .iter()
        .copied()
        .filter(|encoding| encoding.is_supported())
        .collect();
    let guess_stats = guess
        .is_supported()
        .then(|| LetterStats::of(&guess.decode(sample.bytes)));
    let chosen = match guess_stats {
        Some(stats) if stats.is_plausible() && !stats.is_polish() => guess,
        Some(stats) => {
            let minimum = if stats.is_polish() { stats.polish } else { 1 };
            polish_reading(sample, &supported, minimum).unwrap_or(guess)
        }
        None => polish_reading(sample, &supported, 1)
            .unwrap_or_else(|| most_plausible_reading(sample, &supported)),
    };
    let textual = is_textual(&chosen.decode(sample.bytes));
    text_or_binary(textual, chosen.label(), false)
}

/// Candidate that decodes the sample to Polish text with at least `minimum`
/// Polish letters; the most Polish letters win, then the earlier candidate.
fn polish_reading(
    sample: Sample<'_>,
    candidates: &[LegacyEncoding],
    minimum: usize,
) -> Option<LegacyEncoding> {
    candidates
        .iter()
        .enumerate()
        .filter_map(|(index, &candidate)| {
            let stats = LetterStats::of(&candidate.decode(sample.bytes));
            (stats.is_polish() && stats.polish >= minimum).then_some((
                Reverse(stats.polish),
                index,
                candidate,
            ))
        })
        .min_by_key(|&(polish, index, _)| (polish, index))
        .map(|(_, _, candidate)| candidate)
}

/// Candidate whose reading of the sample has the fewest control characters
/// and symbols inside words, then the most Polish letters, then the earliest
/// position; without candidates, the supported encodings in the order of
/// [`DEFAULT_LEGACY_ENCODINGS`] are compared.
fn most_plausible_reading(sample: Sample<'_>, candidates: &[LegacyEncoding]) -> LegacyEncoding {
    let defaults = [
        LegacyEncoding(LegacyKind::Whatwg(WINDOWS_1250)),
        LegacyEncoding(LegacyKind::Ibm852),
        LegacyEncoding(LegacyKind::Whatwg(ISO_8859_2)),
        LegacyEncoding(LegacyKind::Whatwg(WINDOWS_1252)),
    ];
    let candidates = if candidates.is_empty() {
        &defaults[..]
    } else {
        candidates
    };
    candidates
        .iter()
        .enumerate()
        .map(|(index, &candidate)| {
            let stats = LetterStats::of(&candidate.decode(sample.bytes));
            (
                stats.disallowed + stats.symbols_in_words,
                Reverse(stats.polish),
                index,
                candidate,
            )
        })
        .min_by_key(|&(defects, polish, index, _)| (defects, polish, index))
        .map_or(defaults[0], |(_, _, _, candidate)| candidate)
}

/// Returns the text encoding when the content is textual, otherwise the binary result.
fn text_or_binary(textual: bool, label: String, bom: bool) -> Detection {
    if textual {
        Detection::Text(TextEncoding { label, bom })
    } else {
        Detection::Binary
    }
}

/// Returns the lowercase name of the encoding.
fn whatwg_label(encoding: &'static Encoding) -> String {
    encoding.name().to_ascii_lowercase()
}

/// Decodes UTF-8 or UTF-16 without replacing malformed sequences.
///
/// A sequence cut by the end of a truncated sample is dropped.
fn decode_strict<'a>(encoding: &'static Encoding, sample: Sample<'a>) -> Option<Cow<'a, str>> {
    if encoding == UTF_8 {
        return decode_utf8(sample).map(Cow::Borrowed);
    }
    let mut bytes = sample.bytes;
    if sample.truncated {
        bytes = bytes.get(..bytes.len() & !1).unwrap_or(bytes);
        if let Some(&last) = bytes.last_chunk::<2>() {
            let unit = if encoding == UTF_16LE {
                u16::from_le_bytes(last)
            } else {
                u16::from_be_bytes(last)
            };
            if HIGH_SURROGATES.contains(&unit) {
                bytes = bytes.get(..bytes.len() - 2).unwrap_or(bytes);
            }
        }
    }
    encoding.decode_without_bom_handling_and_without_replacement(bytes)
}

/// Returns the sample as UTF-8 text, dropping a sequence cut by the end of a truncated sample, or `None` when it is malformed.
fn decode_utf8(sample: Sample<'_>) -> Option<&str> {
    match std::str::from_utf8(sample.bytes) {
        Ok(text) => Some(text),
        Err(error)
            if sample.truncated
                && error.error_len().is_none()
                && sample.bytes.len() - error.valid_up_to() <= UTF8_MAX_SEQUENCE_TAIL =>
        {
            std::str::from_utf8(sample.bytes.get(..error.valid_up_to())?).ok()
        }
        Err(_) => None,
    }
}

/// Recognises UTF-16 without a byte order mark by the zero bytes that the
/// characters U+0000 to U+00FF have in their high byte.
fn utf16_byte_order(bytes: &[u8]) -> Option<&'static Encoding> {
    let units = bytes.len() / 2;
    if units == 0 {
        return None;
    }
    let (mut zero_even, mut zero_odd) = (0, 0);
    for pair in bytes.as_chunks::<2>().0 {
        zero_even += usize::from(pair[0] == 0);
        zero_odd += usize::from(pair[1] == 0);
    }
    let matches = |high: usize, low: usize| {
        high * UTF16_MIN_ZERO_RATIO >= units && low * UTF16_MAX_OPPOSITE_ZERO_RATIO <= units
    };
    if matches(zero_odd, zero_even) {
        Some(UTF_16LE)
    } else if matches(zero_even, zero_odd) {
        Some(UTF_16BE)
    } else {
        None
    }
}

/// Returns `false` for text with a NUL character or with more than one
/// disallowed control character in [`CONTROL_CHARACTER_RATIO`] characters.
fn is_textual(text: &str) -> bool {
    let mut total = 0;
    let mut disallowed = 0;
    for ch in text.chars() {
        if ch == '\0' {
            return false;
        }
        total += 1;
        disallowed += usize::from(is_disallowed(ch));
    }
    disallowed * CONTROL_CHARACTER_RATIO <= total
}

/// Control characters that do not occur in text, and the replacement
/// character produced for malformed input.
///
/// Tab, line feed, vertical tab, form feed, carriage return, backspace and
/// escape occur in text files and terminal output.
fn is_disallowed(ch: char) -> bool {
    (ch.is_control()
        && !matches!(
            ch,
            '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | '\u{8}' | '\u{1b}'
        ))
        || ch == char::REPLACEMENT_CHARACTER
}

/// Counts of characters that indicate whether a decoded sample is Polish.
#[derive(Debug, Default, PartialEq, Eq)]
struct LetterStats {
    polish: usize,
    other: usize,
    symbols_in_words: usize,
    disallowed: usize,
}

impl LetterStats {
    /// An uppercase Polish letter directly after a lowercase letter counts as
    /// another letter, because Polish words do not change case inside. One
    /// or more symbols outside ASCII between two letters are a sign of a
    /// wrong encoding, because no language writes such symbols inside words.
    fn of(text: &str) -> Self {
        let mut stats = Self::default();
        let mut after_lowercase = false;
        let mut after_letter = false;
        let mut symbol_after_letter = false;
        for ch in text.chars() {
            let is_letter = ch.is_alphabetic();
            let is_other = !ch.is_ascii() && !NEUTRAL_PUNCTUATION.contains(&ch);
            if is_letter && symbol_after_letter {
                stats.symbols_in_words += 1;
            }
            let is_symbol = !ch.is_ascii() && !is_letter && !WORD_PUNCTUATION.contains(&ch);
            symbol_after_letter = (after_letter || symbol_after_letter) && is_symbol;
            if is_disallowed(ch) {
                stats.disallowed += 1;
            } else if POLISH_LOWERCASE.contains(&ch)
                || (POLISH_UPPERCASE.contains(&ch) && !after_lowercase)
            {
                stats.polish += 1;
            } else if is_other {
                stats.other += 1;
            }
            after_lowercase = ch.is_lowercase();
            after_letter = is_letter;
        }
        stats
    }

    /// Whether the text has no disallowed characters and no symbols inside words.
    fn is_plausible(&self) -> bool {
        self.disallowed == 0 && self.symbols_in_words == 0
    }

    /// Whether the text is plausible and its Polish letters dominate the other letters.
    fn is_polish(&self) -> bool {
        self.is_plausible() && self.polish > 0 && self.polish >= self.other * POLISH_DOMINANCE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the detected encoding label of the bytes, if any.
    fn label(bytes: &[u8]) -> Option<String> {
        detect(bytes, &DetectOptions::default())
            .into_encoding()
            .map(|e| e.label)
    }

    /// Covers the case: empty content is utf8.
    #[test]
    fn empty_content_is_utf8() {
        assert_eq!(label(b""), Some("utf-8".to_owned()));
    }

    /// Covers the case: ascii is utf8 without bom.
    #[test]
    fn ascii_is_utf8_without_bom() {
        let detection = detect(b"fn main() {}\n", &DetectOptions::default());
        assert_eq!(detection, Detection::Text(TextEncoding::utf8()));
    }

    /// Covers the case: utf8 bom is reported.
    #[test]
    fn utf8_bom_is_reported() {
        let detection = detect(
            b"\xef\xbb\xbfza\xc5\xbc\xc3\xb3\xc5\x82\xc4\x87",
            &DetectOptions::default(),
        );
        let encoding = detection.into_encoding().unwrap();
        assert_eq!(encoding.label, "utf-8");
        assert!(encoding.bom);
    }

    /// Covers the case: utf16 boms select byte order.
    #[test]
    fn utf16_boms_select_byte_order() {
        let le: Vec<u8> = [0xff, 0xfe]
            .into_iter()
            .chain("\u{107}ma".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        let be: Vec<u8> = [0xfe, 0xff]
            .into_iter()
            .chain("\u{107}ma".encode_utf16().flat_map(u16::to_be_bytes))
            .collect();
        assert_eq!(label(&le), Some("utf-16le".to_owned()));
        assert_eq!(label(&be), Some("utf-16be".to_owned()));
    }

    /// Covers the case: bom followed by binary is binary.
    #[test]
    fn bom_followed_by_binary_is_binary() {
        let mut bytes = vec![0xef, 0xbb, 0xbf];
        bytes.extend_from_slice(&[0, 1, 2, 3, 0, 0]);
        assert!(detect(&bytes, &DetectOptions::default()).is_binary());
    }

    /// Covers the case: utf16 without bom is recognised.
    #[test]
    fn utf16_without_bom_is_recognised() {
        // Polish pangram with all nine Polish lowercase letters.
        let text = "Pchn\u{105}\u{107} w t\u{119} \u{142}\u{f3}d\u{17a} je\u{17c}a lub o\u{15b}m skrzy\u{144} fig.";
        let le: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let be: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        assert_eq!(label(&le), Some("utf-16le".to_owned()));
        assert_eq!(label(&be), Some("utf-16be".to_owned()));
    }

    /// Covers the case: odd length utf16 is not utf16 unless truncated.
    #[test]
    fn odd_length_utf16_is_not_utf16_unless_truncated() {
        let mut bytes: Vec<u8> = "abc".encode_utf16().flat_map(u16::to_le_bytes).collect();
        bytes.push(b'd');
        assert!(detect(&bytes, &DetectOptions::default()).is_binary());
        let prefix = detect_prefix(&bytes, &DetectOptions::default());
        assert_eq!(prefix.encoding().unwrap().label, "utf-16le");
    }

    /// Covers the case: truncated utf16 drops cut surrogate pair.
    #[test]
    fn truncated_utf16_drops_cut_surrogate_pair() {
        let text = "ab\u{1f600}";
        let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let cut = &bytes[..bytes.len() - 2];
        assert!(detect(cut, &DetectOptions::default()).is_binary());
        assert_eq!(
            detect_prefix(cut, &DetectOptions::default())
                .encoding()
                .unwrap()
                .label,
            "utf-16le"
        );
    }

    /// Covers the case: nul byte makes content binary.
    #[test]
    fn nul_byte_makes_content_binary() {
        assert!(detect(b"name=value\0\x01\x02more", &DetectOptions::default()).is_binary());
    }

    /// Covers the case: control characters make valid utf8 binary.
    #[test]
    fn control_characters_make_valid_utf8_binary() {
        let bytes: Vec<u8> = (1u8..=26).cycle().take(400).collect();
        assert!(detect(&bytes, &DetectOptions::default()).is_binary());
    }

    /// Covers the case: terminal escapes and form feeds stay text.
    #[test]
    fn terminal_escapes_and_form_feeds_stay_text() {
        assert_eq!(
            label(b"\x1b[1mbold\x1b[0m\x0cnext page\n"),
            Some("utf-8".to_owned())
        );
    }

    /// Covers the case: sample size limits examined bytes.
    #[test]
    fn sample_size_limits_examined_bytes() {
        let mut bytes = "a".repeat(100).into_bytes();
        bytes.extend_from_slice(&[0, 0, 0, 0xff]);
        let options = DetectOptions::default().with_sample_size(NonZeroUsize::new(100).unwrap());
        assert_eq!(detect(&bytes, &options).encoding().unwrap().label, "utf-8");
        let full = DetectOptions::default().with_full_scan();
        assert!(detect(&bytes, &full).is_binary());
        assert_eq!(full.sample_size(), None);
    }

    /// Covers the case: sample cut inside utf8 sequence is utf8.
    #[test]
    fn sample_cut_inside_utf8_sequence_is_utf8() {
        let bytes = "\u{17c}\u{17c}\u{17c}\u{17c}".as_bytes();
        let options = DetectOptions::default().with_sample_size(NonZeroUsize::new(3).unwrap());
        assert_eq!(detect(bytes, &options).encoding().unwrap().label, "utf-8");
    }

    /// Covers the case: invalid utf8 inside sample is not utf8.
    #[test]
    fn invalid_utf8_inside_sample_is_not_utf8() {
        assert_eq!(label(b"pi\xb3ka no\xbfna"), Some("windows-1250".to_owned()));
    }

    /// Polish text in UTF-8 with the invalid bytes `ff fe` in the middle.
    const DAMAGED_UTF8: &[u8] = b"Za\xc5\xbc\xc3\xb3\xc5\x82\xc4\x87 g\xc4\x99\xc5\x9bl\xc4\x85 \xff\xfe \xc5\xbc\xc3\xb3\xc5\x82w koniec\n";

    /// Covers the case: utf8 with invalid bytes is not a legacy encoding.
    #[test]
    fn utf8_with_invalid_bytes_is_not_a_legacy_encoding() {
        assert_eq!(label(DAMAGED_UTF8), Some("utf-8".to_owned()));
        let mut text = DAMAGED_UTF8.to_vec();
        text.extend_from_slice(b"pi\xc5\x82ka \xb3\xb9ka\n");
        assert_eq!(label(&text), Some("utf-8".to_owned()));
    }

    /// Covers the case: invalid bytes cut by the end of a prefix do not count.
    #[test]
    fn invalid_bytes_cut_by_the_end_of_a_prefix_do_not_count() {
        let cut = &"\u{142}\u{f3}d\u{17a}".as_bytes()[..5];
        assert_eq!(
            detect_prefix(cut, &DetectOptions::default())
                .encoding()
                .map(|encoding| encoding.label.as_str()),
            Some("utf-8")
        );
    }

    /// Covers the case: content without valid multibyte utf8 stays a legacy encoding.
    #[test]
    fn content_without_valid_multibyte_utf8_stays_a_legacy_encoding() {
        assert_eq!(
            label(b"Zielona \xb3\xb9ka i \xbf\xf3\xb3ty \x9cwierszcz\nkoniec\n"),
            Some("windows-1250".to_owned())
        );
    }

    /// Covers the case: letters of a legacy encoding that form a utf8 sequence by chance do not make the text utf8.
    #[test]
    fn a_chance_utf8_sequence_in_legacy_text_stays_a_legacy_encoding() {
        // "Zażółć GĘŚLĄ jaźń" in windows-1250: `ca 8c` (ĘŚ) is valid UTF-8.
        let pangram = b"Za\xbf\xf3\xb3\xe6 G\xca\x8cL\xa5 ja\x9f\xf1\n";
        assert!(std::str::from_utf8(b"\xca\x8c").is_ok());
        assert_eq!(label(pangram), Some("windows-1250".to_owned()));
        // "RÓŻNE CZĘŚCI: żółć, łąka, źdźbło": `d3 af` (ÓŻ) and `ca 8c` (ĘŚ)
        // are valid UTF-8, the eight other sequences are not.
        let words = b"R\xd3\xafNE CZ\xca\x8cCI: \xbf\xf3\xb3\xe6, \xb3\xb9ka, \x9fd\x9fb\xb3o\n";
        assert_eq!(label(words), Some("windows-1250".to_owned()));
        // As many valid characters as invalid sequences: still damaged UTF-8.
        assert_eq!(label(b"na\xc3\xafve \xff\n"), Some("utf-8".to_owned()));
    }

    /// Covers the case: cp852 is preferred for polish letters at cp852 positions.
    #[test]
    fn cp852_is_preferred_for_polish_letters_at_cp852_positions() {
        let bytes = oem_cp::encode_string_checked(
            "\u{179}r\u{f3}d\u{142}o: \u{17c}\u{f3}\u{142}w, g\u{119}\u{15b} i \u{142}\u{105}ka.",
            &oem_cp::code_table::ENCODING_TABLE_CP852,
        )
        .unwrap();
        assert_eq!(label(&bytes), Some("ibm852".to_owned()));
    }

    /// Covers the case: iso 8859 2 is chosen for its own letters.
    #[test]
    fn iso_8859_2_is_chosen_for_its_own_letters() {
        let (bytes, _, _) = encoding_rs::ISO_8859_2
            .encode("\u{15a}l\u{105} si\u{119} \u{17a}rebi\u{119}ta, \u{105}\u{119}.");
        assert_eq!(label(&bytes), Some("iso-8859-2".to_owned()));
    }

    /// Covers the case: empty preference list keeps statistical guess.
    #[test]
    fn empty_preference_list_keeps_statistical_guess() {
        let (bytes, _, _) =
            encoding_rs::WINDOWS_1252.encode("Gr\u{f6}\u{df}e und Wei\u{df}, sch\u{f6}n");
        let options = DetectOptions::default().with_legacy_encodings([]);
        assert_eq!(
            detect(&bytes, &options).encoding().unwrap().label,
            "windows-1252"
        );
    }

    /// Covers the case: german with a umlaut only is not cp852.
    #[test]
    fn german_with_a_umlaut_only_is_not_cp852() {
        let (bytes, _, _) = encoding_rs::WINDOWS_1252
            .encode("Das M\u{e4}dchen hatte einen B\u{e4}ren gesehen, aber die V\u{e4}ter nicht.");
        assert_ne!(label(&bytes), Some("ibm852".to_owned()));
    }

    /// Covers the case: legacy labels are parsed and canonical.
    #[test]
    fn legacy_labels_are_parsed_and_canonical() {
        assert_eq!(
            LegacyEncoding::from_label(" 852 ").unwrap().label(),
            "ibm852"
        );
        assert_eq!(
            LegacyEncoding::from_label("WINDOWS-1250").unwrap().label(),
            "windows-1250"
        );
        assert!(LegacyEncoding::from_label("utf-16le").is_none());
        assert!(LegacyEncoding::from_label("no-such-encoding").is_none());
        assert_eq!(
            DetectOptions::default()
                .legacy_encodings()
                .iter()
                .map(|encoding| encoding.label())
                .collect::<Vec<_>>(),
            DEFAULT_LEGACY_ENCODINGS
        );
    }

    /// Covers the case: letter stats penalise uppercase inside word.
    #[test]
    fn letter_stats_penalise_uppercase_inside_word() {
        let stats = LetterStats::of("m\u{104}ka \u{141}\u{f3}d\u{17a}");
        assert_eq!(
            stats,
            LetterStats {
                polish: 3,
                other: 1,
                symbols_in_words: 0,
                disallowed: 0
            }
        );
    }

    /// Covers the case: letter stats count symbols inside words.
    #[test]
    fn letter_stats_count_symbols_inside_words() {
        let stats = LetterStats::of("g\u{b6}sto \u{b1} 2, ma\u{bf}e");
        assert_eq!(stats.symbols_in_words, 2);
        assert!(!stats.is_plausible());
    }

    /// Short samples: single bytes from 0x80 on, alone, between ASCII letters
    /// and next to frequent Latin letters outside ASCII, and short words in
    /// Baltic, Cyrillic and Greek code pages that the codec does not decode.
    fn short_samples() -> Vec<Vec<u8>> {
        let mut samples = Vec::new();
        for high in 0x80u8..=0xff {
            samples.push(vec![high]);
            samples.push(vec![b'a', high, b'b']);
            for other in [0xa0u8, 0xb9, 0xe6, 0xf3, 0xfc] {
                samples.push(vec![high, other]);
                samples.push(vec![b'x', high, other, b' ', b'y']);
            }
        }
        let words = [
            (
                encoding_rs::WINDOWS_1257,
                "\u{161}\u{10d}i\u{173} \u{17e}\u{101}",
            ),
            (
                encoding_rs::ISO_8859_4,
                "\u{101}\u{113}\u{12b}\u{14d} k\u{16b}",
            ),
            (
                encoding_rs::WINDOWS_1251,
                "\u{43f}\u{440}\u{438}\u{432}\u{435}\u{442}",
            ),
            (encoding_rs::WINDOWS_1253, "\u{3b3}\u{3b5}\u{3b9}\u{3ac}"),
        ];
        for (encoding, word) in words {
            samples.push(encoding.encode(word).0.into_owned());
        }
        samples
    }

    /// Covers the case: short samples get only encodings of the codec.
    #[test]
    fn short_samples_get_only_encodings_of_the_codec() {
        let options = DetectOptions::default();
        let mut unsupported_guesses = 0;
        for sample in short_samples() {
            let mut detector =
                chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
            detector.feed(&sample, true);
            let guess = detector.guess(None, chardetng::Utf8Detection::Deny);
            if Codec::from_label(guess.name()).is_err() {
                unsupported_guesses += 1;
            }
            if let Detection::Text(encoding) = detect(&sample, &options) {
                assert!(
                    Codec::from_label(&encoding.label).is_ok(),
                    "{sample:x?}: {}",
                    encoding.label
                );
                assert!(
                    crate::codec::decode(&sample, &encoding).is_ok(),
                    "{sample:x?}: {}",
                    encoding.label
                );
            }
        }
        assert!(unsupported_guesses > 0);
    }

    /// Covers the case: configured encodings outside the codec are never chosen.
    #[test]
    fn configured_encodings_outside_the_codec_are_never_chosen() {
        let options = DetectOptions::default().with_legacy_encodings(
            ["koi8-r", "iso-8859-4"]
                .into_iter()
                .filter_map(LegacyEncoding::from_label),
        );
        for sample in short_samples() {
            if let Some(encoding) = detect(&sample, &options).into_encoding() {
                assert!(Codec::from_label(&encoding.label).is_ok(), "{sample:x?}");
            }
        }
        let (cyrillic, _, _) = encoding_rs::WINDOWS_1251.encode(
            "\u{43f}\u{440}\u{438}\u{432}\u{435}\u{442}, \u{43c}\u{438}\u{440} \u{438} \u{434}\u{440}\u{443}\u{437}\u{44c}\u{44f}",
        );
        let label = detect(&cyrillic, &DetectOptions::default())
            .into_encoding()
            .map(|encoding| encoding.label);
        assert!(label.is_none_or(|label| Codec::from_label(&label).is_ok()));
    }

    /// Covers the case: detection accessors report binary.
    #[test]
    fn detection_accessors_report_binary() {
        assert!(Detection::Binary.encoding().is_none());
        assert!(Detection::Binary.into_encoding().is_none());
        assert!(!Detection::Text(TextEncoding::utf8()).is_binary());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
