// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::bash::session::conversion
// Responsibility:   Implementation of Convert for the session and the helpers of the conversion: durations, paths, descriptors and pipeline pieces.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

impl Convert for Session<'_> {
    type Error = Error;

    /// Converts the bound value to an expression.
    fn convert(&self, bound: &Bound, conversion: Conversion) -> Result<Expr, Error> {
        let (text, span, bare) = match bound {
            Bound::Node(expr) => return Ok(expr.clone()),
            Bound::Word { text, span, bare } => (text, *span, *bare),
        };
        match conversion {
            Conversion::Path => self.path(text, span, bare),
            Conversion::Text => Ok(Expr::Text {
                v: text.clone(),
                span: Some(span),
            }),
            // Digits only: `str::parse` also takes a plus sign, and the `+5` of
            // `tail -n +5` means "from line 5", not the last 5 lines.
            Conversion::Int => Some(text)
                .filter(|text| text.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|text| text.parse::<i64>().ok())
                .filter(|v| *v >= 0)
                .map(|v| Expr::Int {
                    v,
                    span: Some(span),
                })
                .ok_or_else(|| {
                    self.error(
                        ErrorCode::Uncorrectable,
                        "invalid_number",
                        span,
                        &[("value", text)],
                    )
                }),
            Conversion::Ident => {
                let lower = text.to_ascii_lowercase();
                if super::super::tree::is_identifier(&lower) {
                    Ok(Expr::Ident {
                        v: lower,
                        span: Some(span),
                    })
                } else {
                    Err(self.error(
                        ErrorCode::Uncorrectable,
                        "invalid_value",
                        span,
                        &[("value", text)],
                    ))
                }
            }
            Conversion::Duration => parse_duration(text)
                .map(|v| Expr::Dur {
                    v,
                    span: Some(span),
                })
                .ok_or_else(|| {
                    self.error(
                        ErrorCode::Uncorrectable,
                        "invalid_duration",
                        span,
                        &[("value", text)],
                    )
                }),
        }
    }

    /// Builds the error of a missing slot.
    fn missing(&self, slot: &str) -> Error {
        self.error(
            ErrorCode::Uncorrectable,
            "missing_operand",
            first_span(&self.lines),
            &[("slot", slot)],
        )
    }
}

/// Returns the span of the first line of the lines.
pub(super) fn first_span(lines: &[Vec<char>]) -> Span {
    let width = lines.first().map_or(0, Vec::len);
    Span {
        line: 1,
        column: 1,
        end_line: 1,
        end_column: u32::try_from(width + 1).unwrap_or(u32::MAX),
    }
}

/// Milliseconds of a shell duration: a number of seconds with an optional
/// fraction and an optional suffix `s`, `m`, `h` or `d`.
pub(crate) fn parse_duration(text: &str) -> Option<u64> {
    const UNITS: &[(char, f64)] = &[
        ('s', 1_000.0),
        ('m', 60_000.0),
        ('h', 3_600_000.0),
        ('d', 86_400_000.0),
    ];
    let (number, factor) = match text.chars().last() {
        Some(c) if c.is_ascii_alphabetic() => {
            let factor = UNITS.iter().find(|(unit, _)| *unit == c)?.1;
            (&text[..text.len() - 1], factor)
        }
        _ => (text, 1_000.0),
    };
    if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let value: f64 = number.parse().ok()?;
    let millis = (value * factor).round();
    if !(millis.is_finite() && (0.0..MAX_DURATION_MILLIS).contains(&millis)) {
        return None;
    }
    format!("{millis:.0}").parse().ok()
}

/// Upper bound of a translated duration, far above any practical value.
pub(super) const MAX_DURATION_MILLIS: f64 = 1e15;

/// The programs as the steps of one `steps` block.
pub(super) fn steps_text(programs: &[String]) -> String {
    let mut text = String::from("steps {\n");
    for program in programs {
        for line in program.split('\n') {
            text.push_str("    ");
            text.push_str(line);
            text.push('\n');
        }
    }
    text.push('}');
    text
}

/// Returns the span and the text of a compound command, if the steps are one.
pub(super) fn compound<'s>(steps: &[Step<'s>]) -> Option<(Span, &'s str)> {
    steps.iter().find_map(|step| {
        step.pipe.commands.iter().find_map(|command| match command {
            Command::Compound { span, keyword } => Some((*span, keyword.as_str())),
            Command::Simple(_) => None,
        })
    })
}

/// Returns the simple command of the pipe, if it has only one.
pub(super) fn single_simple(pipe: &Pipe) -> Option<&Simple> {
    match pipe.commands.as_slice() {
        [Command::Simple(simple)] if !pipe.negated => Some(simple),
        _ => None,
    }
}

/// Reports whether the words are a lookup of a command.
pub(super) fn is_lookup(words: &[Located<Word>]) -> bool {
    words
        .first()
        .is_some_and(|word| word.value.raw == "command")
        && words.get(1).is_some_and(|word| word.value.raw == "-v")
}

/// Returns the span that covers both steps.
pub(super) fn join_steps(a: Step<'_>, b: Step<'_>) -> Span {
    syntax::join(a.pipe.span, b.pipe.span)
}

/// Whether the word is an unquoted shell pattern without expansions.
pub(crate) fn is_glob(word: &Word) -> bool {
    word.has_unquoted_glob() && !word.has_expansion()
}

/// Reports whether the text is an absolute path.
pub(crate) fn is_absolute(text: &str) -> bool {
    let bytes = text.as_bytes();
    text.starts_with('/')
        || matches!(bytes, [letter, b':', b'/' | b'\\', ..] if letter.is_ascii_alphabetic())
}

/// Returns the text without the trailing slash.
pub(crate) fn trim_trailing_slash(text: &str) -> String {
    let trimmed = text.trim_end_matches('/');
    if trimmed.is_empty() && text.starts_with('/') {
        "/".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Joins a relative path to an absolute directory without normalising
/// `..`; `./` prefixes are dropped.
pub(crate) fn join_path(directory: &str, relative: &str) -> String {
    let mut rest = relative;
    while let Some(stripped) = rest.strip_prefix("./") {
        rest = stripped;
    }
    let rest = trim_trailing_slash(rest);
    if rest.is_empty() || rest == "." {
        return directory.to_owned();
    }
    if directory.ends_with('/') {
        format!("{directory}{rest}")
    } else {
        format!("{directory}/{rest}")
    }
}

/// The descriptor that a redirection of `>&` or `<&` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Descriptor {
    /// A number, `3`.
    Number(u32),
    /// An end of a coprocess, `"${COPROC[1]}"`: the name and `0` (reads
    /// its output) or `1` (writes its input).
    Coproc(String, u32),
}

/// Returns the descriptor that the word names, if it names one.
pub(super) fn descriptor_target(word: &Word) -> Option<Descriptor> {
    if let Some(text) = word.literal() {
        return text.parse::<u32>().ok().map(Descriptor::Number);
    }
    let parts: Vec<&WordPart> = word
        .parts
        .iter()
        .filter(|part| !matches!(part, WordPart::Literal { text, .. } if text.is_empty()))
        .collect();
    let [WordPart::Variable { name, .. }] = parts.as_slice() else {
        return None;
    };
    let (base, index) = name.strip_suffix(']')?.split_once('[')?;
    let index = index.parse::<u32>().ok().filter(|index| *index <= 1)?;
    Some(Descriptor::Coproc(base.to_owned(), index))
}

/// The connection that `/dev/tcp/HOST/PORT` or `/dev/udp/HOST/PORT` names.
pub(super) fn socket_of(number: u32, target: &str) -> Option<Socket> {
    let (udp, rest) = if let Some(rest) = target.strip_prefix("/dev/tcp/") {
        (false, rest)
    } else {
        (true, target.strip_prefix("/dev/udp/")?)
    };
    let (host, port) = rest.split_once('/')?;
    if host.is_empty() {
        return None;
    }
    Some(Socket {
        number,
        udp,
        host: host.to_owned(),
        port: port.parse().ok()?,
        sent: String::new(),
    })
}

/// The escapes `\n`, `\r`, `\t` and `\\` of `echo -e` and `printf`.
pub(super) fn unescape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// Builds a text expression.
pub(super) fn plain_text(text: &str) -> Expr {
    Expr::Text {
        v: text.to_owned(),
        span: None,
    }
}

/// Kind of the piece of a program that was started with `run`.
pub(super) const EXEC_KIND: &str = "exec";
/// Kind of the pieces that produce lines of text.
pub(super) const LINE_KIND: &str = "line";
/// Kind of the pieces that produce the text of a file.
pub(super) const CONTENT_KIND: &str = "content";

/// The `run` at the start of a piece reads the standard input from the
/// records or the program before it.
pub(super) fn read_stdin(mut piece: Piece) -> Piece {
    if let Some(stage) = piece.stages.first_mut().filter(|stage| stage.name == "run") {
        append_args(
            stage,
            vec![named(
                "input",
                Expr::Ident {
                    v: "stdin".to_owned(),
                    span: None,
                },
            )],
        );
    }
    piece
}

/// A piece after a program: a program reads the standard input, a command
/// of Nurt reads the lines of the output.
pub(super) fn read_lines(mut piece: Piece) -> Piece {
    if piece
        .stages
        .first()
        .is_some_and(|stage| stage.name == "run")
    {
        return read_stdin(piece);
    }
    piece.stages.insert(
        0,
        Stage {
            name: "lines".to_owned(),
            args: Vec::new(),
            span: None,
        },
    );
    piece
}

/// The words of the program that a `run` stage starts, when its command is a
/// list of texts.
pub(super) fn program_words(stage: &Stage) -> Option<Vec<String>> {
    let command = stage.args.first().filter(|arg| arg.name.is_none())?;
    let Expr::List { items, .. } = &command.value else {
        return None;
    };
    items
        .iter()
        .map(|item| match item {
            Expr::Text { v, .. } => Some(v.clone()),
            _ => None,
        })
        .collect()
}

/// The word as the line form of `run` writes it: bare when it holds only
/// characters that need no quote, otherwise in `'…'` or `"…"`; `None` for a
/// word that has no such form.
pub(super) fn line_word(word: &str) -> Option<String> {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_./:=+,@%^-".contains(c));
    if plain {
        return Some(word.to_owned());
    }
    if !word.contains('\'') {
        return Some(format!("'{word}'"));
    }
    if !word.chars().any(|c| matches!(c, '"' | '\\' | '$' | '`')) {
        return Some(format!("\"{word}\""));
    }
    None
}

/// A pipe of programs written as a chain, `run [A] |> run [B] input: stdin`,
/// is one stage: `run line: "A | B"` when every word has a form in the line
/// and that is the shorter text, otherwise `run [[A], [B]]`. Both bind to the
/// same pipe; a chain whose programs have options of their own (`merge_stderr`,
/// another `cwd`, an `env`) stays a chain, because the list form gives every
/// program the options of the call.
pub(super) fn fold_programs(mut piece: Piece) -> Piece {
    if piece.stages.len() < 2 || piece.stages.iter().any(|stage| stage.name != "run") {
        return piece;
    }
    let mut programs = Vec::with_capacity(piece.stages.len());
    for stage in &piece.stages {
        match program_words(stage) {
            Some(words) if !words.is_empty() => programs.push(words),
            _ => return piece,
        }
    }
    let Some(first_stage) = piece.stages.first() else {
        return piece;
    };
    let first_span = first_stage.span;
    let first_cwd = first_stage
        .args
        .iter()
        .find(|arg| arg.name.as_deref() == Some("cwd"))
        .map(|arg| arg.value.clone());
    let mut shared: Vec<Arg> = Vec::new();
    for (position, stage) in piece.stages.iter().enumerate() {
        for arg in stage.args.iter().skip(1) {
            let Some(name) = arg.name.as_deref() else {
                return piece;
            };
            match name {
                "input" if position > 0 => {}
                "cwd" if position > 0 => {
                    if first_cwd.as_ref() != Some(&arg.value) {
                        return piece;
                    }
                }
                "cwd" | "timeout" | "stdin_file" | "stdin" if position == 0 => {
                    shared.push(arg.clone());
                }
                "stdout" | "stderr" | "mode" | "tee" | "pipefail" | "show" | "head" | "tail" => {
                    if shared
                        .iter()
                        .any(|known| known.name.as_deref() == Some(name))
                    {
                        return piece;
                    }
                    shared.push(arg.clone());
                }
                _ => return piece,
            }
        }
    }
    let lists = Expr::List {
        items: programs
            .iter()
            .map(|words| Expr::List {
                items: words.iter().map(|word| plain_text(word)).collect(),
                span: None,
            })
            .collect(),
        span: None,
    };
    let span = first_span;
    let listed = Stage {
        name: "run".to_owned(),
        args: std::iter::once(positional(lists))
            .chain(shared.iter().cloned())
            .collect(),
        span,
    };
    let line = programs
        .iter()
        .map(|words| {
            words
                .iter()
                .map(|word| line_word(word))
                .collect::<Option<Vec<_>>>()
                .map(|words| words.join(" "))
        })
        .collect::<Option<Vec<_>>>()
        .map(|programs| programs.join(" | "));
    let best = match line {
        Some(text) => {
            let written = Stage {
                name: "run".to_owned(),
                args: std::iter::once(named("line", plain_text(&text)))
                    .chain(shared.iter().cloned())
                    .collect(),
                span,
            };
            if super::super::tree::print_stage(&written).len()
                < super::super::tree::print_stage(&listed).len()
            {
                written
            } else {
                listed
            }
        }
        None => listed,
    };
    piece.stages = vec![best];
    piece
}

/// Builds the pipeline of the stages.
pub(crate) fn pipeline(stages: &[Stage]) -> Pipeline {
    let mut stages = stages.to_vec();
    let head = if stages.is_empty() {
        Stage {
            name: String::new(),
            args: Vec::new(),
            span: None,
        }
    } else {
        stages.remove(0)
    };
    let span = head.span;
    Pipeline {
        head: Head::Stage(head),
        stages,
        span,
    }
}

/// Returns the text of the piece.
pub(crate) fn piece_text(piece: &Piece) -> String {
    print_pipeline(&pipeline(&piece.stages))
}

/// Whether a word is a job specification of the shell, such as `%1`.
pub(super) fn names_job(word: &Located<Word>) -> bool {
    word.value
        .literal()
        .is_some_and(|text| text.starts_with('%'))
}

/// A stage without a position in the text.
pub(super) fn plain_stage(name: &str, args: Vec<Arg>) -> Stage {
    Stage {
        name: name.to_owned(),
        args,
        span: None,
    }
}

/// Builds the stage that lists the jobs.
pub(super) fn jobs_stage(args: Vec<Arg>) -> Stage {
    plain_stage("jobs", args)
}

/// Builds an identifier expression.
pub(super) fn ident(word: &str) -> Expr {
    Expr::Ident {
        v: word.to_owned(),
        span: None,
    }
}

/// The longest time `jobs` waits in one call, as one hour.
pub(super) fn hour() -> Expr {
    Expr::Dur {
        v: 3_600_000,
        span: None,
    }
}

/// Builds a named argument.
pub(crate) fn named(name: &str, value: Expr) -> Arg {
    Arg {
        name: Some(name.to_owned()),
        value,
        span: None,
    }
}

/// Builds a positional argument.
pub(crate) fn positional(value: Expr) -> Arg {
    let span = super::super::template::expr_span(&value);
    Arg {
        name: None,
        value,
        span,
    }
}

/// Appends arguments to a stage; a named argument already present is kept.
pub(crate) fn append_args(stage: &mut Stage, args: Vec<Arg>) {
    for arg in args {
        let duplicate =
            arg.name.is_some() && stage.args.iter().any(|existing| existing.name == arg.name);
        if !duplicate {
            stage.args.push(arg);
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
