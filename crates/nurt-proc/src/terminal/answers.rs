// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::terminal::answers
// Responsibility:   Answers to the prompts of a program on a captured terminal.
// Dependencies:     nurt_contracts, regex
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Answers to the prompts of a program on a captured terminal.
//!
//! A [`Prompter`] stands between the output of the program and the output
//! store. It passes the output on unchanged, keeps a cleaned copy of the text
//! the program wrote since the last answer, and writes the text of the first
//! answer whose expression matches that text to the input of the program,
//! followed by a line end. A program that stops writing in the middle of a
//! line that reads like a question, and uses no processor time, waits for an
//! input nobody gave: [`Prompter::unanswered`] reports the question.

use std::io::Write;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::stage::OutputStream;
use regex::Regex;

use crate::iface::{Answer, OutputSink};

/// Longest text kept for matching, in bytes.
const KEPT_BYTES: usize = 64 * 1024;
/// Time without output after which a line that reads like a question is
/// examined.
pub(crate) const QUIET: Duration = Duration::from_millis(1500);
/// Characters a question ends with.
const QUESTION_ENDINGS: [char; 7] = [':', '?', '>', ']', ')', '$', '#'];

/// Compiled answers.
///
/// # Errors
///
/// Fails with `E_INVALID_VALUE` when an expression is not valid.
pub(crate) fn compile(answers: &[Answer]) -> Result<Vec<(Regex, String)>> {
    answers
        .iter()
        .map(|answer| {
            Regex::new(&answer.prompt)
                .map(|regex| (regex, answer.text.clone()))
                .map_err(|error| {
                    Error::new(
                        ErrorCode::InvalidValue,
                        format!("the `prompt` of an answer is not a valid expression: {error}"),
                    )
                    .with_found(answer.prompt.clone())
                })
        })
        .collect()
}

#[derive(Default)]
struct State {
    /// Cleaned output since the start, trimmed from the front when it grows.
    text: String,
    /// Offset in `text` after the last answered prompt.
    answered_to: usize,
    /// Time of the last output.
    last_output: Option<Instant>,
    /// Processor time of the program and the time it was read, taken once the
    /// output was quiet.
    cpu_mark: Option<(Duration, Instant)>,
}

/// Output store that answers the prompts of the program.
pub(crate) struct Prompter {
    inner: Arc<dyn OutputSink>,
    answers: Vec<(Regex, String)>,
    input: Mutex<Option<Box<dyn Write + Send>>>,
    state: Mutex<State>,
}

impl Prompter {
    /// Answers the prompts of the output that goes to `inner` through `input`.
    pub(crate) fn new(
        inner: Arc<dyn OutputSink>,
        answers: Vec<(Regex, String)>,
        input: Box<dyn Write + Send>,
    ) -> Self {
        Self {
            inner,
            answers,
            input: Mutex::new(Some(input)),
            state: Mutex::new(State::default()),
        }
    }

    /// Locks the state and recovers from poisoning.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes `text` to the program, once and without waiting for its answer.
    pub(crate) fn send(&self, text: &[u8]) {
        let mut input = self.input.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(writer) = input.as_mut() {
            // A program that has gone no longer reads.
            writer.write_all(text).ok();
            writer.flush().ok();
        }
    }

    /// Ends the input of the program.
    pub(crate) fn close_input(&self) {
        self.input
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }

    /// The question the program waits at without an answer, if it does.
    ///
    /// The program waits when its last line is not complete and reads like a
    /// question, nothing was written for [`QUIET`] and `cpu` (the processor
    /// time of the program, read only when the other conditions hold) did not
    /// move during the following second.
    pub(crate) fn unanswered(
        &self,
        now: Instant,
        cpu: impl FnOnce() -> Option<Duration>,
    ) -> Option<String> {
        let mut state = self.state();
        let tail = state.text.get(state.answered_to..)?;
        let line = tail.rsplit('\n').next().unwrap_or_default().trim();
        let quiet = state
            .last_output
            .is_some_and(|last| now.saturating_duration_since(last) >= QUIET);
        if !quiet || !reads_like_a_question(line) {
            state.cpu_mark = None;
            return None;
        }
        let line = line.to_owned();
        let cpu = cpu()?;
        match state.cpu_mark {
            Some((marked, since)) if marked == cpu => {
                (now.saturating_duration_since(since) >= Duration::from_secs(1)).then_some(line)
            }
            _ => {
                state.cpu_mark = Some((cpu, now));
                None
            }
        }
    }

    /// Writes the answers the output so far asks for.
    fn answer(&self) {
        loop {
            let (text, end) = {
                let state = self.state();
                let Some(unanswered) = state.text.get(state.answered_to..) else {
                    return;
                };
                let found = self
                    .answers
                    .iter()
                    .filter_map(|(regex, text)| {
                        regex
                            .find(unanswered)
                            .filter(|found| found.end() > 0)
                            .map(|found| (found.start(), found.end(), text))
                    })
                    .min_by_key(|(start, _, _)| *start);
                let Some((_, end, text)) = found else {
                    return;
                };
                (text.clone(), state.answered_to + end)
            };
            let mut line = text.into_bytes();
            line.push(b'\n');
            self.send(&line);
            self.state().answered_to = end;
        }
    }
}

/// Whether `line` (trimmed) ends the way a question does.
fn reads_like_a_question(line: &str) -> bool {
    line.chars()
        .next_back()
        .is_some_and(|last| QUESTION_ENDINGS.contains(&last))
}

/// Text of `bytes` without control sequences, carriage returns and other
/// control characters; the line end stays.
fn cleaned(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '\u{1b}' => match chars.peek() {
                Some('[') => {
                    chars.next();
                    for next in chars.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&next) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(next) = chars.next() {
                        if next == '\u{7}' {
                            break;
                        }
                        if next == '\u{1b}' {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            },
            '\n' => out.push('\n'),
            '\r' => {}
            other if other.is_control() => {}
            other => out.push(other),
        }
    }
    out
}

impl OutputSink for Prompter {
    /// Writes the bytes of the stream to the inner sink.
    fn write(&self, stream: OutputStream, bytes: &[u8]) -> Result<()> {
        self.inner.write(stream, bytes)?;
        let added = cleaned(bytes);
        {
            let mut state = self.state();
            state.text.push_str(&added);
            state.last_output = Some(Instant::now());
            state.cpu_mark = None;
            if state.text.len() > KEPT_BYTES {
                let mut cut = state.text.len() - KEPT_BYTES / 2;
                while !state.text.is_char_boundary(cut) {
                    cut += 1;
                }
                state.text.drain(..cut);
                state.answered_to = state.answered_to.saturating_sub(cut);
            }
        }
        self.answer();
        Ok(())
    }

    /// Closes the stream of the inner sink.
    fn finish(&self, stream: OutputStream) -> Result<()> {
        self.inner.finish(stream)
    }

    /// Returns the time of the last activity of the inner sink.
    fn last_activity(&self) -> Option<Duration> {
        self.inner.last_activity()
    }
}

#[cfg(test)]
#[path = "tests/answers.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
