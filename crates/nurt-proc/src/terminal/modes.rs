// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::terminal::modes
// Responsibility:   The screen modes a program sets on the terminal of the user.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The screen modes a program sets on the terminal of the user.
//!
//! A full-screen program (an editor, a pager, a process monitor) switches to
//! the alternate screen, hides the cursor, asks for mouse reports and so on.
//! When it suspends itself it first undoes this, as a shell expects. A
//! program that the console stops from outside cannot, so the console does it
//! for the program: [`ModeTracker`] watches the output for the sequences
//! `CSI ? n h` and `CSI ? n l`, [`ModeTracker::release`] gives the sequences
//! that return the terminal to the shell, and [`ModeTracker::reclaim`] those
//! that put the screen back the way the program had it when it continues.

/// Modes the console puts back: application cursor keys, the cursor, the three
/// forms of the alternate screen, the mouse reports, focus reports and
/// bracketed paste.
const TRACKED: [u32; 14] = [
    1, 25, 47, 1000, 1002, 1003, 1004, 1005, 1006, 1015, 1047, 1048, 1049, 2004,
];
/// The mode of the cursor: the program hides it, the shell shows it.
const CURSOR: u32 = 25;

/// Longest unfinished sequence kept between two chunks of output.
const PENDING_LIMIT: usize = 32;

/// Follows the private modes a program sets.
#[derive(Debug, Default, Clone)]
pub(crate) struct ModeTracker {
    /// State of the modes the program set, in the order it set them: `true`
    /// is `h` (set), `false` is `l` (reset).
    modes: Vec<(u32, bool)>,
    /// Beginning of a sequence that the previous chunk ended in the middle of.
    pending: Vec<u8>,
}

impl ModeTracker {
    /// Reads `bytes`, which the program wrote to its terminal.
    pub(crate) fn feed(&mut self, bytes: &[u8]) {
        let mut text = std::mem::take(&mut self.pending);
        text.extend_from_slice(bytes);
        let mut index = 0;
        while let Some(offset) = text
            .get(index..)
            .and_then(|rest| rest.iter().position(|byte| *byte == 0x1b))
        {
            let start = index + offset;
            let rest = text.get(start..).unwrap_or_default();
            match parse(rest) {
                Parsed::Mode {
                    set,
                    numbers,
                    length,
                } => {
                    for number in numbers {
                        self.note(number, set);
                    }
                    index = start + length;
                }
                Parsed::Incomplete => {
                    if rest.len() <= PENDING_LIMIT {
                        self.pending = rest.to_vec();
                    }
                    return;
                }
                Parsed::Other => index = start + 1,
            }
        }
    }

    /// Records the change of the terminal mode.
    fn note(&mut self, number: u32, set: bool) {
        if !TRACKED.contains(&number) {
            return;
        }
        self.modes.retain(|(mode, _)| *mode != number);
        self.modes.push((number, set));
    }

    /// The sequences that return the terminal to the shell: the alternate
    /// screen and the reports are left and the cursor is shown. Empty when the
    /// program left nothing to undo.
    pub(crate) fn release(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for (number, set) in self.modes.iter().rev() {
            if *number == CURSOR {
                if !*set {
                    out.extend_from_slice(b"\x1b[?25h");
                }
            } else if *set {
                out.extend_from_slice(format!("\x1b[?{number}l").as_bytes());
            }
        }
        out
    }

    /// The sequences that put the modes of the program back.
    pub(crate) fn reclaim(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for (number, set) in &self.modes {
            let letter = if *set { 'h' } else { 'l' };
            out.extend_from_slice(format!("\x1b[?{number}{letter}").as_bytes());
        }
        out
    }
}

enum Parsed {
    /// `CSI ? numbers h` or `CSI ? numbers l`.
    Mode {
        set: bool,
        numbers: Vec<u32>,
        length: usize,
    },
    /// The text ends inside a sequence.
    Incomplete,
    /// Another escape sequence, or none.
    Other,
}

/// Reads a private mode sequence at the start of `text`, which starts with
/// the escape character.
fn parse(text: &[u8]) -> Parsed {
    match text.get(1) {
        None => return Parsed::Incomplete,
        Some(b'[') => {}
        Some(_) => return Parsed::Other,
    }
    match text.get(2) {
        None => return Parsed::Incomplete,
        Some(b'?') => {}
        Some(_) => return Parsed::Other,
    }
    let mut numbers = Vec::new();
    let mut number: Option<u32> = None;
    for (offset, byte) in text.iter().enumerate().skip(3) {
        match byte {
            b'0'..=b'9' => {
                let digit = u32::from(byte - b'0');
                number = Some(number.unwrap_or(0).saturating_mul(10).saturating_add(digit));
            }
            b';' => {
                numbers.extend(number.take());
            }
            b'h' | b'l' => {
                numbers.extend(number.take());
                return Parsed::Mode {
                    set: *byte == b'h',
                    numbers,
                    length: offset + 1,
                };
            }
            _ => return Parsed::Other,
        }
    }
    Parsed::Incomplete
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: the alternate screen and the cursor are followed.
    #[test]
    fn the_alternate_screen_and_the_cursor_are_followed() {
        let mut tracker = ModeTracker::default();
        assert!(tracker.reclaim().is_empty());
        tracker.feed(b"text\x1b[?1049h\x1b[?25l more");
        assert_eq!(tracker.reclaim(), b"\x1b[?1049h\x1b[?25l");
        let release = String::from_utf8(tracker.release()).unwrap();
        assert!(release.starts_with("\x1b[?25h"), "{release:?}");
        assert!(release.contains("\x1b[?1049l"), "{release:?}");
    }

    /// Covers the case: a program that left its modes leaves nothing to undo.
    #[test]
    fn a_program_that_left_its_modes_leaves_nothing_to_undo() {
        let mut tracker = ModeTracker::default();
        tracker.feed(b"\x1b[?1049h\x1b[?25l\x1b[?25h\x1b[?1049l");
        assert!(tracker.release().is_empty());
    }

    /// Covers the case: a reset removes the mode from what is put back.
    #[test]
    fn a_reset_removes_the_mode_from_what_is_put_back() {
        let mut tracker = ModeTracker::default();
        tracker.feed(b"\x1b[?1049h\x1b[?1000;1006h");
        tracker.feed(b"\x1b[?1000l");
        let reclaim = String::from_utf8(tracker.reclaim()).unwrap();
        assert!(reclaim.contains("\x1b[?1049h"));
        assert!(reclaim.contains("\x1b[?1006h"));
        assert!(reclaim.contains("\x1b[?1000l"));
        let release = String::from_utf8(tracker.release()).unwrap();
        assert!(!release.contains("1000"));
    }

    /// Covers the case: a sequence split between two chunks is read.
    #[test]
    fn a_sequence_split_between_two_chunks_is_read() {
        let mut tracker = ModeTracker::default();
        tracker.feed(b"abc\x1b[?10");
        tracker.feed(b"49h");
        assert_eq!(tracker.reclaim(), b"\x1b[?1049h");
    }

    /// Covers the case: other sequences and modes are ignored.
    #[test]
    fn other_sequences_and_modes_are_ignored() {
        let mut tracker = ModeTracker::default();
        tracker.feed(b"\x1b[31m\x1b[2J\x1b[?7h\x1b]0;title\x07");
        assert!(tracker.reclaim().is_empty());
        assert!(tracker.release().is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
