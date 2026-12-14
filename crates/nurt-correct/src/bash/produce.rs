// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::bash::produce
// Responsibility:   Commands that produce or consume text and records around the table entries.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Commands that produce or consume text and records around the table
//! entries: redirections into files, `echo`, `printf`, here-documents,
//! `test`, command substitution, `xargs`, `tee` and `at`.

use nurt_contracts::ast::{Expr, Ref, Span, Stage};
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::report::CorrectionClass;

use super::lex::{HereDoc, RedirectOp, Word, WordPart, lex};
use super::session::{
    Piece, RunOptions, Session, Variants, append_args, named, piece_text, pipeline, positional,
};
use super::syntax::{self, Assignment, Command, Located, Redirection, Simple};
use super::table::CommandEntry;
use super::template::{Bindings, Bound, Conversion, Convert, fill_pipeline, parse_pipeline};
use super::tree::{is_identifier, print_stage};
use super::value;

/// Target of an output redirection.
pub(crate) struct Output {
    pub(crate) mode: &'static str,
    pub(crate) target: Located<Word>,
    pub(crate) span: Span,
    /// The redirection (`&>`) takes the standard error as well.
    pub(crate) both: bool,
}

/// How the entries of the previous command reach a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Delivery {
    /// `xargs` without `-0`: the input is split at whitespace.
    SplitWords,
    /// `find -exec … ;`: one run for every entry.
    OnePerRun,
    /// `xargs -0` and `find -exec … +`: every entry in one run.
    AllAtOnce,
}

/// Translates a simple command with its redirections.
pub(crate) fn redirected(
    session: &Session<'_>,
    simple: &Simple,
    input: Option<&str>,
    options: &mut RunOptions,
) -> Result<Variants, Error> {
    let mut stdin = None;
    let mut here_doc = None;
    for redirection in &simple.redirects {
        match classify(redirection) {
            Redirect::Quiet => options.quiet = true,
            Redirect::Merge => options.merge_stderr = true,
            Redirect::Ignore | Redirect::Output => {}
            Redirect::ErrorFile(target, mode) => {
                options.stderr_file = Some((session.operand(&target)?, mode));
            }
            Redirect::Input(target) => stdin = Some(target),
            Redirect::Descriptor(number, operator, target) => {
                let path = session.convert(&session.operand(&target)?, Conversion::Path)?;
                let Expr::Text { v, .. } = path else {
                    return Err(session.error(
                        ErrorCode::Uncorrectable,
                        "unsupported_redirection",
                        redirection.span,
                        &[("operator", operator)],
                    ));
                };
                options.descriptors.push((number, operator, v));
            }
            Redirect::HereDoc(doc) => here_doc = Some(doc),
            Redirect::Unsupported => {
                let op = redirection.redirect.op.as_str();
                return Err(session.error(
                    ErrorCode::Uncorrectable,
                    "unsupported_redirection",
                    redirection.span,
                    &[("operator", op)],
                ));
            }
        }
    }
    if let Some(doc) = here_doc {
        return here_document(session, simple, doc, input, options);
    }
    if is_content(simple) {
        return content(session, simple);
    }
    match stdin {
        Some(_) if input.is_some() => Err(session.error(
            ErrorCode::Uncorrectable,
            "unsupported_redirection",
            simple.span,
            &[("operator", "<")],
        )),
        Some(target) => {
            let path = session.convert(&session.operand(&target)?, Conversion::Path)?;
            let stage = session.words(simple, &simple.words, Some("line"), options)?;
            let program = stage
                .primary()
                .stages
                .first()
                .is_some_and(|first| first.name == "run");
            if program {
                return Ok(stage.map(|mut piece| {
                    if let Some(first) = piece.stages.first_mut() {
                        append_args(first, vec![named("stdin_file", path.clone())]);
                    }
                    piece
                }));
            }
            let head = Variants::one(
                vec![Stage {
                    name: "lines".to_owned(),
                    args: vec![positional(path)],
                    span: Some(target.span),
                }],
                "line",
            );
            Ok(head.then(stage))
        }
        None => session.words(simple, &simple.words, input, options),
    }
}

enum Redirect {
    Quiet,
    Merge,
    Ignore,
    Output,
    /// `2> F` and `2>> F` with the mode of the file.
    ErrorFile(Located<Word>, &'static str),
    Input(Located<Word>),
    /// `3> F`, `3>> F`, `3< F` and `3<> F`: the number, the operator of
    /// `fds` and the file.
    Descriptor(u32, &'static str, Located<Word>),
    HereDoc(HereDoc),
    Unsupported,
}

/// Classifies the redirection.
fn classify(redirection: &Redirection) -> Redirect {
    let redirect = &redirection.redirect;
    let target = redirection.target.as_ref().and_then(|t| t.value.literal());
    let null = target.as_deref() == Some("/dev/null");
    match (redirect.fd, redirect.op) {
        (None | Some(1), RedirectOp::Out | RedirectOp::Append | RedirectOp::Clobber) if null => {
            Redirect::Quiet
        }
        (None | Some(1), RedirectOp::Out | RedirectOp::Append | RedirectOp::Clobber) => {
            Redirect::Output
        }
        (None, RedirectOp::OutErr | RedirectOp::AppendOutErr) if null => Redirect::Quiet,
        (None, RedirectOp::OutErr | RedirectOp::AppendOutErr) => Redirect::Output,
        (Some(2), RedirectOp::Out | RedirectOp::Append) if null => Redirect::Ignore,
        (Some(2), RedirectOp::Out | RedirectOp::Append) => redirection
            .target
            .clone()
            .zip(Session::redirect_kind(redirect.op))
            .map_or(Redirect::Unsupported, |(target, mode)| {
                Redirect::ErrorFile(target, mode)
            }),
        (Some(2), RedirectOp::DupOut) if target.as_deref() == Some("1") => Redirect::Merge,
        (None | Some(0), RedirectOp::In) => redirection
            .target
            .clone()
            .map_or(Redirect::Unsupported, Redirect::Input),
        (None | Some(0), RedirectOp::HereDoc | RedirectOp::HereDocStrip) => redirect
            .here_doc
            .clone()
            .map_or(Redirect::Unsupported, Redirect::HereDoc),
        (Some(number), RedirectOp::Out | RedirectOp::Append | RedirectOp::Clobber)
            if number >= 3 && null =>
        {
            Redirect::Ignore
        }
        (Some(number), op) if number >= 3 => {
            let operator = match op {
                RedirectOp::Out | RedirectOp::Clobber => ">",
                RedirectOp::Append => ">>",
                RedirectOp::In => "<",
                RedirectOp::ReadWrite => "<>",
                _ => return Redirect::Unsupported,
            };
            redirection
                .target
                .clone()
                .map_or(Redirect::Unsupported, |target| {
                    Redirect::Descriptor(number, operator, target)
                })
        }
        _ => Redirect::Unsupported,
    }
}

/// The file the standard output of a command is written to, unless the
/// command produces its text itself.
pub(crate) fn output_target(simple: &Simple) -> Option<Output> {
    if is_content(simple)
        || simple
            .redirects
            .iter()
            .any(|r| r.redirect.here_doc.is_some())
    {
        return None;
    }
    simple.redirects.iter().rev().find_map(|redirection| {
        if !matches!(classify(redirection), Redirect::Output) {
            return None;
        }
        let mode = Session::redirect_kind(redirection.redirect.op)?;
        Some(Output {
            mode,
            target: redirection.target.clone()?,
            span: redirection.span,
            both: matches!(
                redirection.redirect.op,
                RedirectOp::OutErr | RedirectOp::AppendOutErr
            ),
        })
    })
}

/// Reports whether the command produces content.
fn is_content(simple: &Simple) -> bool {
    simple
        .words
        .first()
        .and_then(|word| word.value.literal())
        .is_some_and(|name| name == "echo" || name == "printf")
}

/// `A > F`: the result of a reading program is written to the file.
pub(crate) fn write_from(
    session: &Session<'_>,
    output: &Output,
    previous: Variants,
) -> Result<Variants, Error> {
    if session.has_effect(previous.primary()) {
        return redirect_run(session, output, previous);
    }
    let path = session.convert(&session.operand(&output.target)?, Conversion::Path)?;
    let mode = output.mode;
    let variants = previous.map(|piece| {
        let source = Expr::Sub {
            p: pipeline(&piece.stages),
            span: None,
        };
        let stage = Stage {
            name: "write".to_owned(),
            args: vec![
                positional(path.clone()),
                named("from", source),
                named(
                    "mode",
                    Expr::Ident {
                        v: mode.to_owned(),
                        span: None,
                    },
                ),
            ],
            span: Some(output.span),
        };
        Piece {
            stages: vec![stage],
            kind: "effect".to_owned(),
            why: piece.why,
        }
    });
    session.record(
        "B19",
        CorrectionClass::Certain,
        output.span,
        piece_text(variants.primary()),
        "habit",
    );
    Ok(variants)
}

/// `A > F` where `A` is a program: the file is the parameter `stdout` of the
/// `run`, and `&>` adds `stderr: stdout`.
fn redirect_run(
    session: &Session<'_>,
    output: &Output,
    previous: Variants,
) -> Result<Variants, Error> {
    let runs = previous
        .primary()
        .stages
        .iter()
        .any(|stage| stage.name == "run");
    if !runs {
        return Err(session.error(
            ErrorCode::Uncorrectable,
            "output_redirection",
            output.span,
            &[],
        ));
    }
    let path = session.convert(&session.operand(&output.target)?, Conversion::Path)?;
    let mut args = vec![
        named("stdout", path),
        named(
            "mode",
            Expr::Ident {
                v: output.mode.to_owned(),
                span: None,
            },
        ),
    ];
    if output.both {
        args.push(named(
            "stderr",
            Expr::Ident {
                v: "stdout".to_owned(),
                span: None,
            },
        ));
    }
    let variants = previous.map(|mut piece| {
        if let Some(stage) = piece.stages.iter_mut().find(|stage| stage.name == "run") {
            append_args(stage, args.clone());
        }
        piece
    });
    session.record(
        "B19",
        CorrectionClass::Certain,
        output.span,
        piece_text(variants.primary()),
        "habit",
    );
    Ok(variants)
}

/// Translates a command that writes text.
fn write_text(
    session: &Session<'_>,
    rule: &str,
    simple: &Simple,
    text: String,
) -> Result<Variants, Error> {
    let Some(output) = file_output(simple) else {
        return Err(no_file(session, simple, &text));
    };
    write_file(session, rule, simple.span, &output, text)
}

/// The file a command writes its text to with `>` or `>>`.
fn file_output(simple: &Simple) -> Option<Output> {
    simple.redirects.iter().rev().find_map(|redirection| {
        Some(Output {
            mode: Session::redirect_kind(redirection.redirect.op)?,
            target: redirection.target.clone()?,
            span: redirection.span,
            both: false,
        })
    })
}

/// Translates a command that writes a file.
fn write_file(
    session: &Session<'_>,
    rule: &str,
    span: Span,
    output: &Output,
    text: String,
) -> Result<Variants, Error> {
    let mode = output.mode;
    let path = session.convert(&session.operand(&output.target)?, Conversion::Path)?;
    let stage = Stage {
        name: "write".to_owned(),
        args: vec![
            positional(path),
            positional(Expr::Text {
                v: text,
                span: None,
            }),
            named(
                "mode",
                Expr::Ident {
                    v: mode.to_owned(),
                    span: None,
                },
            ),
        ],
        span: Some(span),
    };
    session.record(
        rule,
        CorrectionClass::Certain,
        span,
        print_stage(&stage),
        "habit",
    );
    Ok(Variants::one(vec![stage], "effect"))
}

/// Builds the error of a command that has no file.
fn no_file(session: &Session<'_>, simple: &Simple, text: &str) -> Error {
    let stage = Stage {
        name: "evaluate".to_owned(),
        args: vec![positional(Expr::Text {
            v: text.trim_end_matches('\n').to_owned(),
            span: None,
        })],
        span: None,
    };
    session
        .error(
            ErrorCode::Uncorrectable,
            "output_without_file",
            simple.span,
            &[],
        )
        .with_fix(print_stage(&stage))
}

/// `echo` or `printf` without an output file.
pub(crate) fn content_without_file(
    session: &Session<'_>,
    _entry: &CommandEntry,
    simple: &Simple,
    _words: &[Located<Word>],
) -> Error {
    match text_of(session, simple) {
        Ok(text) => no_file(session, simple, &text),
        Err(error) => error,
    }
}

/// Returns the content that the command produces.
fn content(session: &Session<'_>, simple: &Simple) -> Result<Variants, Error> {
    let text = text_of(session, simple)?;
    if file_output(simple).is_none() {
        return Ok(evaluated(session, simple.span, &text));
    }
    write_text(session, "B19", simple, text)
}

/// `echo` or `printf` without a file: the text is the value of `evaluate`.
fn evaluated(session: &Session<'_>, span: Span, text: &str) -> Variants {
    let stage = Stage {
        name: "evaluate".to_owned(),
        args: vec![positional(Expr::Text {
            v: text.strip_suffix('\n').unwrap_or(text).to_owned(),
            span: None,
        })],
        span: Some(span),
    };
    session.record(
        "B19",
        CorrectionClass::Certain,
        span,
        print_stage(&stage),
        "habit",
    );
    Variants::one(vec![stage], "other")
}

/// `echo TEXT | tee [-a] FILE`: the text is written to the file.
pub(crate) fn echo_into_tee(
    session: &Session<'_>,
    pipe: &syntax::Pipe,
) -> Option<Result<Variants, Error>> {
    let [Command::Simple(head), Command::Simple(tail)] = pipe.commands.as_slice() else {
        return None;
    };
    let is_tee = tail
        .words
        .first()
        .and_then(|word| word.value.literal())
        .is_some_and(|name| name == "tee");
    let plain = head.redirects.is_empty() && head.assignments.is_empty();
    if pipe.negated || !is_tee || !plain || !is_content(head) {
        return None;
    }
    Some(
        tee_files(session, tail)
            .and_then(|(mode, files)| tee_output(session, tail, mode, &files))
            .and_then(|mut output| {
                output.span = pipe.span;
                let text = text_of(session, head)?;
                write_file(session, "B19", pipe.span, &output, text)
            }),
    )
}

/// Returns the text that the command produces.
fn text_of(session: &Session<'_>, simple: &Simple) -> Result<String, Error> {
    let name = simple
        .words
        .first()
        .and_then(|word| word.value.literal())
        .unwrap_or_default();
    let arguments = simple.words.get(1..).unwrap_or_default();
    session.reject_glob(arguments)?;
    let mut texts = Vec::new();
    for word in arguments {
        match session.operand(word)? {
            Bound::Word { text, .. } => texts.push((text, word.span)),
            Bound::Node(_) => {
                return Err(session.error(
                    ErrorCode::Uncorrectable,
                    "variable_in_text",
                    word.span,
                    &[("name", &word.value.raw), ("lower", "x")],
                ));
            }
        }
    }
    if name == "printf" {
        printf(session, simple, &texts)
    } else {
        Ok(echo(&texts))
    }
}

/// Returns the output of the echo command.
fn echo(words: &[(String, Span)]) -> String {
    let mut newline = true;
    let mut escapes = false;
    let mut start = 0;
    for (word, _) in words {
        let is_flag = word.len() > 1
            && word.starts_with('-')
            && word[1..].chars().all(|c| matches!(c, 'n' | 'e' | 'E'));
        if !is_flag {
            break;
        }
        for c in word[1..].chars() {
            match c {
                'n' => newline = false,
                'e' => escapes = true,
                _ => escapes = false,
            }
        }
        start += 1;
    }
    let joined = words
        .get(start..)
        .unwrap_or_default()
        .iter()
        .map(|(word, _)| word.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let mut text = if escapes {
        unescape(&joined, false)
    } else {
        joined
    };
    if newline {
        text.push('\n');
    }
    text
}

/// Backslash escapes of `echo -e` and `printf`. The escape `\"` belongs to
/// `printf` only: `echo -e` prints the backslash and the quote.
fn unescape(text: &str, quote_escape: bool) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some('"') if quote_escape => out.push('"'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// Returns the output of the printf command.
fn printf(
    session: &Session<'_>,
    simple: &Simple,
    words: &[(String, Span)],
) -> Result<String, Error> {
    let Some(((format, span), args)) = words.split_first() else {
        return Err(session.error(
            ErrorCode::Uncorrectable,
            "missing_operand",
            simple.span,
            &[("slot", "format"), ("command", "printf")],
        ));
    };
    let unsupported = || {
        session.error(
            ErrorCode::Uncorrectable,
            "unsupported_format",
            *span,
            &[("format", format)],
        )
    };
    let mut out = String::new();
    let mut args = args.iter();
    let mut chars = unescape(format, true)
        .chars()
        .collect::<Vec<_>>()
        .into_iter();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('%') => out.push('%'),
            Some('s') => out.push_str(args.next().map_or("", |(text, _)| text.as_str())),
            _ => return Err(unsupported()),
        }
    }
    if args.next().is_some() {
        return Err(unsupported());
    }
    Ok(out)
}

/// Translates a here document.
fn here_document(
    session: &Session<'_>,
    simple: &Simple,
    doc: HereDoc,
    input: Option<&str>,
    options: &RunOptions,
) -> Result<Variants, Error> {
    let is_cat = matches!(simple.words.as_slice(), [only] if only.value.raw == "cat");
    let body = here_text(session, doc)?;
    if !is_cat {
        return here_input(session, simple, body, input, options);
    }
    write_text(session, "B39", simple, body)
}

/// The text of a here-document: a document that expands variables or
/// commands has no translation, and the escaped backslashes of an unquoted
/// document are one backslash.
fn here_text(session: &Session<'_>, doc: HereDoc) -> Result<String, Error> {
    if !doc.quoted && doc.body.contains(['$', '`']) {
        return Err(session.error(
            ErrorCode::Uncorrectable,
            "here_document_expansion",
            doc.span,
            &[],
        ));
    }
    Ok(if doc.quoted {
        doc.body
    } else {
        doc.body.replace("\\\\", "\\")
    })
}

/// `PROGRAM <<EOF`: the text of the document is the parameter `stdin` of the
/// `run` of the program.
fn here_input(
    session: &Session<'_>,
    simple: &Simple,
    body: String,
    input: Option<&str>,
    options: &RunOptions,
) -> Result<Variants, Error> {
    let stage = session.words(simple, &simple.words, input, options)?;
    let program = stage
        .primary()
        .stages
        .first()
        .is_some_and(|first| first.name == "run");
    if !program {
        return Err(session.error(
            ErrorCode::Uncorrectable,
            "loop",
            simple.span,
            &[("keyword", "<<")],
        ));
    }
    let text = Expr::Text {
        v: body,
        span: None,
    };
    Ok(stage.map(|mut piece| {
        if let Some(first) = piece.stages.first_mut() {
            append_args(first, vec![named("stdin", text.clone())]);
        }
        piece
    }))
}

/// `test EXPR` and `[ EXPR ]`: an assertion on the entry.
pub(crate) fn test(
    session: &Session<'_>,
    entry: &CommandEntry,
    simple: &Simple,
    words: &[Located<Word>],
) -> Result<Variants, Error> {
    let piece = assertion(session, entry, simple, words)?;
    session.record(
        &entry.rule,
        entry.class,
        simple.span,
        piece_text(&piece),
        "habit",
    );
    Ok(Variants(vec![piece]))
}

/// The stages `info PATH |> assert all: CONDITION` of a test of one path.
fn assertion(
    session: &Session<'_>,
    entry: &CommandEntry,
    simple: &Simple,
    words: &[Located<Word>],
) -> Result<Piece, Error> {
    let mut words: Vec<&Located<Word>> = words.iter().collect();
    if entry.words.first().map(String::as_str) == Some("[") {
        if words.last().is_none_or(|word| word.value.raw != "]") {
            return Err(session.error(
                ErrorCode::Uncorrectable,
                "unsupported_test",
                simple.span,
                &[],
            ));
        }
        words.pop();
    }
    let negated = words.first().is_some_and(|word| word.value.raw == "!");
    if negated {
        words.remove(0);
    }
    let [operator, path] = words.as_slice() else {
        return Err(session.error(
            ErrorCode::Uncorrectable,
            "unsupported_test",
            simple.span,
            &[],
        ));
    };
    let Some(condition) = session.table.value_str("test", &operator.value.raw) else {
        return Err(session.error(
            ErrorCode::Uncorrectable,
            "unsupported_test",
            operator.span,
            &[],
        ));
    };
    let condition = if negated {
        format!("not {condition}")
    } else {
        condition.to_owned()
    };
    let template =
        parse_pipeline(&format!("info $1 |> assert all: {condition}")).map_err(|error| {
            session.error(
                ErrorCode::InternalCorrection,
                "invalid_table",
                simple.span,
                &[("reason", &error.0)],
            )
        })?;
    let mut bindings = Bindings::default();
    bindings.set("1", vec![session.operand(path)?]);
    let stages = fill_pipeline(&template, &bindings, session, Some(simple.span))?;
    Ok(Piece {
        stages,
        kind: "entry".to_owned(),
        why: None,
    })
}

/// `test … && CMD`: the assertion guards the command, which receives the
/// tested entry as input.
pub(crate) fn guard(
    session: &Session<'_>,
    test_command: &Simple,
    next: &syntax::Pipe,
) -> Result<Variants, Error> {
    let name = test_command
        .words
        .first()
        .map(|word| word.value.raw.clone())
        .unwrap_or_default();
    let Some(entry) = session.table.command(&[name]) else {
        return Err(session.error(
            ErrorCode::Uncorrectable,
            "unsupported_test",
            test_command.span,
            &[],
        ));
    };
    let checked = assertion(
        session,
        entry,
        test_command,
        test_command.words.get(1..).unwrap_or_default(),
    )?;
    let command = session.pipe(next, &RunOptions::default())?;
    let tested = checked
        .stages
        .first()
        .and_then(|stage| stage.args.first())
        .map(|arg| arg.value.clone());
    let merged = command
        .primary()
        .stages
        .split_first()
        .and_then(|(stage, rest)| {
            if !rest.is_empty() || session.table.value("stage_input", &stage.name).is_none() {
                return None;
            }
            let positional: Vec<usize> = stage
                .args
                .iter()
                .enumerate()
                .filter(|(_, arg)| arg.name.is_none())
                .map(|(i, _)| i)
                .collect();
            let [only] = positional.as_slice() else {
                return None;
            };
            let same = matches!(
                (stage.args.get(*only).map(|arg| &arg.value), &tested),
                (Some(Expr::Text { v: a, .. }), Some(Expr::Text { v: b, .. })) if a == b
            );
            same.then(|| {
                let mut stage = stage.clone();
                stage.args.remove(*only);
                stage
            })
        });
    let span = syntax::join(test_command.span, next.span);
    match merged {
        Some(stage) => {
            let mut stages = checked.stages;
            stages.push(stage);
            let piece = Piece {
                stages,
                kind: command.primary().kind.clone(),
                why: None,
            };
            session.record(&entry.rule, entry.class, span, piece_text(&piece), "habit");
            Ok(Variants(vec![piece]))
        }
        None => Err(session
            .error(ErrorCode::Uncorrectable, "guard_target", span, &[])
            .with_next_step(session.program_text(&Variants(vec![checked])))
            .with_next_step(session.program_text(&command))),
    }
}

/// `$(CMD)` as a whole operand: `let x = CMD'` and a reference to the field
/// that bash would split into words.
pub(crate) fn substitution(
    session: &Session<'_>,
    body: &str,
    word: &Located<Word>,
) -> Result<Bound, Error> {
    let failure = || {
        session.error(
            ErrorCode::Uncorrectable,
            "command_substitution",
            word.span,
            &[],
        )
    };
    let piece = substituted(session, body, word.span)?;
    let field = session
        .table
        .value_str("substitution_field", &piece.kind)
        .ok_or_else(failure)?
        .to_owned();
    let name = session.bind_let(pipeline(&piece.stages));
    let reference = Ref {
        name: name.clone(),
        fields: vec![field.clone()],
        span: Some(word.span),
    };
    session.record(
        "B26",
        CorrectionClass::Probable,
        word.span,
        format!("@{name}.{field}"),
        "ref",
    );
    session.assume("B26", "word_splitting");
    Ok(Bound::Node(Expr::Ref(reference)))
}

/// The assignment of a statement that consists only of `NAME=$(CMD)`.
pub(crate) fn assignment_of(simple: &Simple) -> Option<(&Assignment, &str)> {
    let [assignment] = simple.assignments.as_slice() else {
        return None;
    };
    if !simple.words.is_empty() || !simple.redirects.is_empty() {
        return None;
    }
    let mut parts = assignment
        .value
        .parts
        .iter()
        .filter(|part| !matches!(part, WordPart::Literal { text, .. } if text.is_empty()));
    match (parts.next(), parts.next()) {
        (
            Some(WordPart::Substitution {
                body,
                arithmetic: false,
                ..
            }),
            None,
        ) => Some((assignment, body)),
        _ => None,
    }
}

/// `NAME=$(CMD)`: a named result `let name = CMD'`.
pub(crate) fn assignment(
    session: &Session<'_>,
    simple: &Simple,
    found: (&Assignment, &str),
) -> Result<(), Error> {
    let (assignment, body) = found;
    let name = assignment.name.to_ascii_lowercase();
    if !is_identifier(&name) || session.is_named(&name) {
        return Err(session.error(
            ErrorCode::Uncorrectable,
            "invalid_value",
            assignment.span,
            &[("value", &assignment.name)],
        ));
    }
    let piece = substituted(session, body, assignment.span)?;
    let text = session.bind_named_let(&name, pipeline(&piece.stages));
    session.record("B26", CorrectionClass::Certain, simple.span, text, "ref");
    Ok(())
}

/// The assignment of a statement that consists only of `NAME=VALUE`.
pub(crate) fn value_assignment_of(simple: &Simple) -> Option<&Assignment> {
    let [assignment] = simple.assignments.as_slice() else {
        return None;
    };
    (simple.words.is_empty() && simple.redirects.is_empty()).then_some(assignment)
}

/// Longest run of digits that is written as an integer and not as text.
const MAX_INTEGER_DIGITS: usize = 15;

/// `NAME=VALUE`: a named value `let name = VALUE`. A bare integer is an
/// integer, any other value is text, and `$OTHER` in it is a place for the
/// value of `@other`.
pub(crate) fn value_assignment(
    session: &Session<'_>,
    simple: &Simple,
    assignment: &Assignment,
) -> Result<(), Error> {
    let name = assignment.name.to_ascii_lowercase();
    if !is_identifier(&name) {
        return Err(session.error(
            ErrorCode::Uncorrectable,
            "invalid_value",
            assignment.span,
            &[("value", &assignment.name)],
        ));
    }
    let word = Located {
        value: assignment.value.clone(),
        span: assignment.span,
    };
    let expr = match bare_integer(&assignment.value) {
        Some(value) => Expr::Int {
            v: value,
            span: Some(assignment.span),
        },
        None => session.convert(&session.operand(&word)?, Conversion::Text)?,
    };
    let text = session.bind_named_let(&name, value::evaluate(expr));
    session.record("B26", CorrectionClass::Certain, simple.span, text, "ref");
    Ok(())
}

/// The value of a word that is a bare run of digits without a leading zero.
fn bare_integer(word: &Word) -> Option<i64> {
    let text = word.literal()?;
    let digits = text.bytes().all(|byte| byte.is_ascii_digit());
    let plain = text.len() == 1 || !text.starts_with('0');
    (word.is_bare() && digits && plain && text.len() <= MAX_INTEGER_DIGITS)
        .then(|| text.parse().ok())
        .flatten()
}

/// Translates the command of a substitution; the command must not change
/// anything.
fn substituted(session: &Session<'_>, body: &str, span: Span) -> Result<Piece, Error> {
    let failure = || session.error(ErrorCode::Uncorrectable, "command_substitution", span, &[]);
    let tokens = lex(body).map_err(|_| failure())?;
    let script = syntax::parse(&tokens).map_err(|_| failure())?;
    let [item] = script.items.as_slice() else {
        return Err(failure());
    };
    if !item.rest.is_empty() {
        return Err(failure());
    }
    let inner = Session::new(session.table, session.context, body);
    inner.nested_in(session, span)?;
    let variants = inner.with_directory(session.directory(), || {
        inner.pipe(&item.first, &RunOptions::default())
    })?;
    let piece = variants.primary();
    if session.has_effect(piece) {
        return Err(failure());
    }
    Ok(piece.clone())
}

/// The refusal of a form of `xargs` that has no translation; it names the
/// program that does the same.
fn xargs_form(session: &Session<'_>, span: Span, reason: &str) -> Error {
    session.error(
        ErrorCode::Uncorrectable,
        "xargs_form",
        span,
        &[("reason", reason)],
    )
}

/// `curl URL | grep PATTERN`: the parameter `find` of `http.request` returns
/// the paragraphs of the page that match the pattern.
pub(crate) fn grep_response(
    session: &Session<'_>,
    simple: &Simple,
    previous: Variants,
) -> Result<Variants, Error> {
    let unsupported = |span| {
        session.error(
            ErrorCode::Uncorrectable,
            "unsupported_syntax",
            span,
            &[(
                "reason",
                "`grep` of a response takes `-i`, `-E`, `-F`, `-e` and one pattern; write `http.request \"URL\" find: /PATTERN/`",
            )],
        )
    };
    let mut ignore_case = false;
    let mut fixed = false;
    let mut pattern: Option<String> = None;
    let mut words = simple.words.iter().skip(1);
    while let Some(word) = words.next() {
        let text = word.value.literal().ok_or_else(|| unsupported(word.span))?;
        match text.as_str() {
            "-i" | "--ignore-case" => ignore_case = true,
            "-E" | "-P" | "-G" | "--extended-regexp" | "--perl-regexp" => {}
            "-F" | "--fixed-strings" => fixed = true,
            "-e" | "--regexp" if pattern.is_none() => {
                let next = words.next().ok_or_else(|| unsupported(word.span))?;
                pattern = Some(next.value.literal().ok_or_else(|| unsupported(next.span))?);
            }
            flag if flag.starts_with('-') && flag.len() > 1 => return Err(unsupported(word.span)),
            _ if pattern.is_none() => pattern = Some(text),
            _ => return Err(unsupported(word.span)),
        }
    }
    let Some(pattern) = pattern else {
        return Err(unsupported(simple.span));
    };
    let pattern = if fixed {
        regex::escape(&pattern)
    } else {
        pattern
    };
    if regex::Regex::new(&pattern).is_err() {
        return Err(unsupported(simple.span));
    }
    let mut piece = previous.primary().clone();
    let Some(stage) = piece
        .stages
        .last_mut()
        .filter(|stage| stage.name == "http.request")
    else {
        return Err(unsupported(simple.span));
    };
    super::session::append_args(
        stage,
        vec![
            named(
                "find",
                Expr::Regex {
                    v: pattern,
                    flags: if ignore_case {
                        "i".to_owned()
                    } else {
                        String::new()
                    },
                    span: None,
                },
            ),
            named("find_context", Expr::Int { v: 0, span: None }),
        ],
    );
    session.record(
        "B24",
        CorrectionClass::Certain,
        simple.span,
        piece_text(&piece),
        "pipe",
    );
    session.assume("B15", "grep_of_a_response");
    Ok(Variants(vec![piece]))
}

/// `A | xargs CMD`: the entries of `A` become the input of `CMD`.
pub(crate) fn xargs(
    session: &Session<'_>,
    simple: &Simple,
    previous: Variants,
) -> Result<Variants, Error> {
    let mut words = simple.words.get(1..).unwrap_or_default();
    let mut null = false;
    let mut batching = Batching::default();
    while let Some(first) = words.first() {
        let (option, inline) = split_count_flag(first.value.raw.as_str());
        match option {
            "-0" | "--null" => null = true,
            "-r" | "--no-run-if-empty" => {}
            "-P" | "--max-procs" | "-n" | "--max-args" => {
                let (text, used) = match inline {
                    Some(text) => (text, 1),
                    None => (words.get(1).map_or("", |word| word.value.raw.as_str()), 2),
                };
                let count = text
                    .parse::<i64>()
                    .ok()
                    .filter(|count| *count > 0)
                    .ok_or_else(|| {
                        session.error(
                            ErrorCode::Uncorrectable,
                            "invalid_number",
                            first.span,
                            &[("value", text)],
                        )
                    })?;
                if matches!(option, "-P" | "--max-procs") {
                    batching.parallel = Some(count);
                } else {
                    batching.batch = Some(count);
                }
                words = words.get(used.min(words.len())..).unwrap_or_default();
                continue;
            }
            flag if flag.starts_with('-') => {
                return Err(xargs_form(session, first.span, &format!("flag `{flag}`")));
            }
            _ => break,
        }
        words = words.get(1..).unwrap_or_default();
    }
    let appends_to_target = matches!(
        words.first().map(|word| word.value.raw.as_str()),
        Some("mv" | "cp")
    );
    let has_target = words
        .iter()
        .any(|word| word.value.raw == "-t" || word.value.raw.starts_with("--target-directory"));
    if appends_to_target && !has_target {
        return Err(xargs_form(
            session,
            simple.span,
            "of `mv` or `cp` without a target directory",
        ));
    }
    let delivery = if null {
        Delivery::AllAtOnce
    } else {
        Delivery::SplitWords
    };
    if batching.is_set()
        && let Some(batched) = batched_run(session, simple, words, &previous, batching, delivery)?
    {
        return Ok(batched);
    }
    apply_to_entries(session, simple, words, previous, delivery, simple.span)
}

/// `-n` and `-P` of `xargs`: the size of a batch and the number of batches
/// that run at the same time.
#[derive(Debug, Clone, Copy, Default)]
struct Batching {
    batch: Option<i64>,
    parallel: Option<i64>,
}

impl Batching {
    /// Reports whether a batch or a parallel option is set.
    fn is_set(self) -> bool {
        self.batch.is_some() || self.parallel.is_some()
    }
}

/// Splits a flag of `xargs` that carries a count into its name and the value
/// written with it (`-P4`, `--max-procs=4`).
fn split_count_flag(flag: &str) -> (&str, Option<&str>) {
    if let Some((name, value)) = flag.split_once('=')
        && name.starts_with("--")
    {
        return (name, Some(value));
    }
    for short in ["-P", "-n"] {
        if let Some(value) = flag.strip_prefix(short)
            && !value.is_empty()
        {
            return (short, Some(value));
        }
    }
    (flag, None)
}

/// `A | xargs -n N -P M CMD`: the entries of `A` are the arguments of the
/// program in batches of `N`, with `M` batches at a time. A command that has
/// a stage form (`rm`, `chmod`) takes the entries as its targets and needs
/// no batches; for it the function gives no result.
fn batched_run(
    session: &Session<'_>,
    simple: &Simple,
    words: &[Located<Word>],
    previous: &Variants,
    batching: Batching,
    delivery: Delivery,
) -> Result<Option<Variants>, Error> {
    let kind = previous.primary().kind.clone();
    if kind != "path_entry" || words.is_empty() || has_stage_form(session, &kind, words) {
        return Ok(None);
    }
    let mut run = session.run_program(simple, words, None)?;
    let Some(stage) = run.primary_mut().and_then(|piece| piece.stages.first_mut()) else {
        return Ok(None);
    };
    for (name, count) in [("batch", batching.batch), ("parallel", batching.parallel)] {
        if let Some(v) = count {
            stage.args.push(named(name, Expr::Int { v, span: None }));
        }
    }
    let mut probable = false;
    if delivery == Delivery::SplitWords {
        session.assume("B33", "file_names_without_spaces");
        probable = true;
    }
    if batching.batch.is_none() {
        session.assume("B33", "xargs_one_process_per_entry");
        probable = true;
    }
    let class = if probable {
        CorrectionClass::Probable
    } else {
        CorrectionClass::Certain
    };
    let result = previous.clone().then(run);
    session.record(
        "B33",
        class,
        simple.span,
        piece_text(result.primary()),
        "habit",
    );
    Ok(Some(result))
}

/// Whether the command has a stage form that takes the entries of `kind` as
/// its targets; `wc -l` or `head` as a stage would read the entry list
/// itself.
fn has_stage_form(session: &Session<'_>, kind: &str, words: &[Located<Word>]) -> bool {
    let names: Vec<String> = words
        .iter()
        .map(|word| word.value.literal().unwrap_or_default())
        .collect();
    session.table.command(&names).is_some_and(|entry| {
        entry.stages.iter().any(|stage| {
            stage.input.iter().any(|input| input == kind)
                && stage
                    .template
                    .first()
                    .is_some_and(|first| session.table.value("stage_input", &first.name).is_some())
        })
    })
}

/// Applies a command to the entries produced by `previous`: a table entry
/// with a stage form becomes that stage, any other program is run with the
/// paths of the entries.
pub(crate) fn apply_to_entries(
    session: &Session<'_>,
    simple: &Simple,
    words: &[Located<Word>],
    previous: Variants,
    delivery: Delivery,
    span: Span,
) -> Result<Variants, Error> {
    let kind = previous.primary().kind.clone();
    if kind != "path_entry" {
        return Err(xargs_form(
            session,
            span,
            "after a command whose result is not a list of paths",
        ));
    }
    if words.is_empty() {
        return Err(session.error(
            ErrorCode::Uncorrectable,
            "missing_operand",
            span,
            &[("slot", "command"), ("command", "xargs")],
        ));
    }
    // Only a stage that takes the entries as its targets receives them as
    // operands; `wc -l` or `head` as a stage would read the entry list itself.
    if has_stage_form(session, &kind, words) {
        let stage = session.words(simple, words, Some(&kind), &RunOptions::default())?;
        let result = previous.then(stage);
        let split = delivery == Delivery::SplitWords;
        if split {
            session.assume("B33", "file_names_without_spaces");
        }
        let class = if split {
            CorrectionClass::Probable
        } else {
            CorrectionClass::Certain
        };
        session.record("B33", class, span, piece_text(result.primary()), "habit");
        return Ok(result);
    }
    let name = session.bind_let(pipeline(&previous.primary().stages));
    let mut run = session.run_program_in_place(simple, words)?;
    let reference = Expr::Spread {
        x: Box::new(Expr::Ref(Ref {
            name,
            fields: vec!["path".to_owned()],
            span: None,
        })),
        span: None,
    };
    if let Some(Expr::List { items, .. }) = run
        .primary_mut()
        .and_then(|piece| piece.stages.first_mut())
        .and_then(|stage| stage.args.first_mut())
        .map(|arg| &mut arg.value)
    {
        items.push(reference);
    }
    let assumption = match delivery {
        Delivery::SplitWords => Some("file_names_without_spaces"),
        Delivery::OnePerRun => Some("one_run"),
        Delivery::AllAtOnce => None,
    };
    let class = match assumption {
        Some(key) => {
            session.assume("B33", key);
            CorrectionClass::Probable
        }
        None => CorrectionClass::Certain,
    };
    session.record("B33", class, span, piece_text(run.primary()), "habit");
    Ok(run)
}

/// `A | tee [-a] F`: the result of `A` is written to the file.
pub(crate) fn tee(
    session: &Session<'_>,
    simple: &Simple,
    previous: Variants,
) -> Result<Variants, Error> {
    let (mode, files) = tee_files(session, simple)?;
    if session.has_effect(previous.primary()) {
        return tee_run(session, simple, mode, &files, previous);
    }
    let output = tee_output(session, simple, mode, &files)?;
    write_from(session, &output, previous)
}

/// `A | tee [-a] F1 F2` where `A` is a program: the files are the parameter
/// `tee` of the `run`, so that the output still flows on.
fn tee_run(
    session: &Session<'_>,
    simple: &Simple,
    mode: &'static str,
    files: &[Located<Word>],
    previous: Variants,
) -> Result<Variants, Error> {
    let runs = previous
        .primary()
        .stages
        .iter()
        .any(|stage| stage.name == "run");
    if !runs {
        return Err(session.error(
            ErrorCode::Uncorrectable,
            "output_redirection",
            simple.span,
            &[],
        ));
    }
    let mut paths = Vec::with_capacity(files.len());
    for file in files {
        paths.push(session.convert(&session.operand(file)?, Conversion::Path)?);
    }
    let args = vec![
        named(
            "tee",
            Expr::List {
                items: paths,
                span: None,
            },
        ),
        named(
            "mode",
            Expr::Ident {
                v: mode.to_owned(),
                span: None,
            },
        ),
    ];
    let variants = previous.map(|mut piece| {
        if let Some(stage) = piece.stages.iter_mut().find(|stage| stage.name == "run") {
            append_args(stage, args.clone());
        }
        piece
    });
    session.record(
        "B19",
        CorrectionClass::Certain,
        simple.span,
        piece_text(variants.primary()),
        "habit",
    );
    Ok(variants)
}

/// The mode and the files of the words of a `tee`.
fn tee_files(
    session: &Session<'_>,
    simple: &Simple,
) -> Result<(&'static str, Vec<Located<Word>>), Error> {
    let mut mode = "overwrite";
    let mut files = Vec::new();
    for word in simple.words.iter().skip(1) {
        match word.value.raw.as_str() {
            "-a" | "--append" => mode = "append",
            flag if flag.starts_with('-') => {
                return Err(session.error(
                    ErrorCode::Uncorrectable,
                    "flag_without_equivalent",
                    word.span,
                    &[
                        ("flag", flag),
                        ("command", "tee"),
                        ("target", "write"),
                        ("params", "mode"),
                    ],
                ));
            }
            _ => files.push(word.clone()),
        }
    }
    if files.is_empty() {
        return Err(session.error(
            ErrorCode::Uncorrectable,
            "missing_operand",
            simple.span,
            &[("slot", "file"), ("command", "tee")],
        ));
    }
    Ok((mode, files))
}

/// Translates the output of the tee command.
fn tee_output(
    session: &Session<'_>,
    simple: &Simple,
    mode: &'static str,
    files: &[Located<Word>],
) -> Result<Output, Error> {
    let [target] = files else {
        return Err(session.error(
            ErrorCode::Uncorrectable,
            "missing_operand",
            simple.span,
            &[("slot", "single file"), ("command", "tee")],
        ));
    };
    Ok(Output {
        mode,
        target: target.clone(),
        span: simple.span,
        both: false,
    })
}

/// `at TIME CMD`: a scheduled program at an absolute time.
pub(crate) fn at(
    session: &Session<'_>,
    entry: &CommandEntry,
    simple: &Simple,
    words: &[Located<Word>],
) -> Result<Variants, Error> {
    let Some((time, command)) = words.split_first().filter(|(_, rest)| !rest.is_empty()) else {
        return Err(session.error(
            ErrorCode::Uncorrectable,
            "missing_operand",
            simple.span,
            &[("slot", "command"), ("command", "at")],
        ));
    };
    let time_text = time.value.literal().unwrap_or_default();
    if !is_absolute_time(&time_text) {
        return Err(session.error(
            ErrorCode::Uncorrectable,
            "time_not_absolute",
            time.span,
            &[("time", &time_text)],
        ));
    }
    let action = session.nested_words(simple, command, None, &RunOptions::default())?;
    let head = command.first();
    let label = head
        .and_then(|word| word.value.literal())
        .unwrap_or_default();
    let stage = Stage {
        name: "schedule.create".to_owned(),
        args: vec![
            positional(Expr::Text {
                v: label,
                span: head.map(|word| word.span),
            }),
            named(
                "at",
                Expr::Text {
                    v: time_text,
                    span: Some(time.span),
                },
            ),
            named(
                "action",
                Expr::Sub {
                    p: pipeline(&action.primary().stages),
                    span: None,
                },
            ),
        ],
        span: Some(simple.span),
    };
    session.record(
        &entry.rule,
        entry.class,
        simple.span,
        print_stage(&stage),
        "habit",
    );
    Ok(Variants::one(vec![stage], "effect"))
}

/// `YYYY-MM-DDTHH:MM` with optional seconds.
fn is_absolute_time(text: &str) -> bool {
    let shape: String = text
        .chars()
        .map(|c| if c.is_ascii_digit() { 'd' } else { c })
        .collect();
    shape == "dddd-dd-ddTdd:dd" || shape == "dddd-dd-ddTdd:dd:dd"
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns a span for the tests.
    fn span() -> Span {
        Span {
            line: 1,
            column: 1,
            end_line: 1,
            end_column: 2,
        }
    }

    /// Builds the words with spans for the tests.
    fn words(list: &[&str]) -> Vec<(String, Span)> {
        list.iter().map(|w| ((*w).to_owned(), span())).collect()
    }

    /// Covers the case: echo flags and escapes.
    #[test]
    fn echo_flags_and_escapes() {
        assert_eq!(echo(&words(&["a", "b"])), "a b\n");
        assert_eq!(echo(&words(&["-n", "a"])), "a");
        assert_eq!(echo(&words(&["-e", "a\\tb"])), "a\tb\n");
        assert_eq!(echo(&words(&["-ne", "x\\n"])), "x\n");
        assert_eq!(echo(&words(&["a\\n"])), "a\\n\n");
        assert_eq!(echo(&words(&["-x"])), "-x\n");
    }

    /// Covers the case: echo with only flags or no words.
    #[test]
    fn echo_with_only_flags_or_no_words() {
        assert_eq!(echo(&words(&["-n"])), "");
        assert_eq!(echo(&words(&["-e"])), "\n");
        assert_eq!(echo(&words(&[])), "\n");
        assert_eq!(echo(&words(&["-E", "a\\tb"])), "a\\tb\n");
        assert_eq!(echo(&words(&["-neE", "a\\tb"])), "a\\tb");
        assert_eq!(echo(&words(&["-", "a"])), "- a\n");
        assert_eq!(echo(&words(&["zażółć", "gęślą"])), "zażółć gęślą\n");
    }

    /// Covers the case: unescape keeps unknown escapes.
    #[test]
    fn unescape_keeps_unknown_escapes() {
        assert_eq!(unescape("a\\qb\\", true), "a\\qb\\");
        assert_eq!(unescape("\\r\\\\\\\"", true), "\r\\\"");
    }

    /// Covers the case: echo keeps a backslash before a quote and printf does not.
    #[test]
    fn echo_keeps_a_backslash_before_a_quote_and_printf_does_not() {
        assert_eq!(unescape("a\\\"b", false), "a\\\"b");
        assert_eq!(unescape("a\\\"b", true), "a\"b");
        assert_eq!(echo(&words(&["-e", "a\\\"b\\n"])), "a\\\"b\n\n");
    }

    /// Covers the case: absolute time shape.
    #[test]
    fn absolute_time_shape() {
        assert!(is_absolute_time("2026-11-22T10:00"));
        assert!(is_absolute_time("2026-11-22T10:00:30"));
        assert!(!is_absolute_time("10:00"));
        assert!(!is_absolute_time("now"));
        assert!(!is_absolute_time("2026-11-22T10:00:"));
        assert!(!is_absolute_time("٢٠٢٦-11-22T10:00"));
        assert!(!is_absolute_time(""));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
