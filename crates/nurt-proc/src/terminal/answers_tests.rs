// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-proc/src/terminal/answers_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (answers_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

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
    String::from_utf8_lossy(&typed.0.lock().unwrap_or_else(PoisonError::into_inner)).into_owned()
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

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
