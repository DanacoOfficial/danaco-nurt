// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::terminal::answers
// Responsibility:   Answers to the prompts of a program on a captured terminal.
// Dependencies:     nurt_contracts, regex
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-04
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

    fn finish(&self, stream: OutputStream) -> Result<()> {
        self.inner.finish(stream)
    }

    fn last_activity(&self) -> Option<Duration> {
        self.inner.last_activity()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Memory(Mutex<Vec<u8>>);

    impl OutputSink for Memory {
        fn write(&self, _stream: OutputStream, bytes: &[u8]) -> Result<()> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend_from_slice(bytes);
            Ok(())
        }

        fn finish(&self, _stream: OutputStream) -> Result<()> {
            Ok(())
        }

        fn last_activity(&self) -> Option<Duration> {
            None
        }
    }

    #[derive(Clone, Default)]
    struct Typed(Arc<Mutex<Vec<u8>>>);

    impl Write for Typed {
        fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend_from_slice(buffer);
            Ok(buffer.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn prompter(answers: &[(&str, &str)]) -> (Prompter, Typed, Arc<Memory>) {
        let answers: Vec<Answer> = answers
            .iter()
            .map(|(prompt, text)| Answer {
                prompt: (*prompt).to_owned(),
                text: (*text).to_owned(),
            })
            .collect();
        let typed = Typed::default();
        let memory = Arc::new(Memory::default());
        let prompter = Prompter::new(
            memory.clone(),
            compile(&answers).expect("valid expressions"),
            Box::new(typed.clone()),
        );
        (prompter, typed, memory)
    }

    fn typed(typed: &Typed) -> String {
        String::from_utf8_lossy(&typed.0.lock().unwrap_or_else(PoisonError::into_inner))
            .into_owned()
    }

    #[test]
    fn a_matching_prompt_is_answered_once() {
        let (prompter, input, memory) = prompter(&[("Password: ?$", "secret")]);
        prompter
            .write(OutputStream::Stdout, b"[sudo] ")
            .expect("written");
        assert_eq!(typed(&input), "");
        prompter
            .write(OutputStream::Stdout, b"Password: ")
            .expect("written");
        assert_eq!(typed(&input), "secret\n");
        prompter
            .write(OutputStream::Stdout, b"\r\nok\n")
            .expect("written");
        assert_eq!(typed(&input), "secret\n");
        let seen = memory
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        assert_eq!(seen, b"[sudo] Password: \r\nok\n");
    }

    #[test]
    fn prompts_are_answered_in_the_order_they_appear() {
        let (prompter, input, _memory) = prompter(&[("Name:", "ada"), ("Proceed\\?", "y")]);
        prompter
            .write(OutputStream::Stdout, b"Proceed? Name: ")
            .expect("written");
        assert_eq!(typed(&input), "y\nada\n");
    }

    #[test]
    fn control_sequences_do_not_hide_a_prompt() {
        let (prompter, input, _memory) = prompter(&[("Continue", "y")]);
        prompter
            .write(OutputStream::Stdout, b"\x1b[1mCont\x1b[0minue? ")
            .expect("written");
        assert_eq!(typed(&input), "y\n");
    }

    #[test]
    fn a_question_without_an_answer_is_reported_after_a_quiet_second() {
        let (prompter, _input, _memory) = prompter(&[("Name:", "ada")]);
        prompter
            .write(OutputStream::Stdout, b"Overwrite file? [y/N] ")
            .expect("written");
        let start = Instant::now();
        let cpu = Some(Duration::from_millis(5));
        assert_eq!(prompter.unanswered(start, || cpu), None);
        let later = start + QUIET + Duration::from_millis(10);
        assert_eq!(prompter.unanswered(later, || cpu), None);
        let after = later + Duration::from_millis(1100);
        assert_eq!(
            prompter.unanswered(after, || cpu).as_deref(),
            Some("Overwrite file? [y/N]")
        );
    }

    #[test]
    fn a_program_that_still_computes_is_not_waiting() {
        let (prompter, _input, _memory) = prompter(&[]);
        prompter
            .write(OutputStream::Stdout, b"Building: ")
            .expect("written");
        let later = Instant::now() + QUIET + Duration::from_millis(10);
        assert_eq!(
            prompter.unanswered(later, || Some(Duration::from_millis(1))),
            None
        );
        let after = later + Duration::from_millis(1100);
        assert_eq!(
            prompter.unanswered(after, || Some(Duration::from_millis(900))),
            None
        );
    }

    #[test]
    fn complete_lines_are_not_questions() {
        let (prompter, _input, _memory) = prompter(&[]);
        prompter
            .write(OutputStream::Stdout, b"Done:\n")
            .expect("written");
        let later = Instant::now() + QUIET + Duration::from_secs(3);
        assert_eq!(prompter.unanswered(later, || Some(Duration::ZERO)), None);
    }

    #[test]
    fn an_invalid_expression_is_refused() {
        let error = compile(&[Answer {
            prompt: "(".to_owned(),
            text: String::new(),
        }])
        .expect_err("invalid");
        assert_eq!(error.code, ErrorCode::InvalidValue);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
