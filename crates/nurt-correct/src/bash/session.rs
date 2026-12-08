// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::bash::session
// Responsibility:   Translation of shell structure.
// Dependencies:     nurt_contracts, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of shell structure: lists, `&&`, `||`, `;`, pipes, `cd`,
//! assignments, prefixes (`sudo`, `time`, `timeout`, `nohup`, `env`),
//! redirections, parameter expansions and command substitutions.

use std::cell::{Cell, RefCell};

use nurt_contracts::ast::{
    Arg, AstDocument, Expr, Head, Let, MapEntry, Pipeline, Ref, Span, Stage, Statement,
};
use nurt_contracts::error::{At, Candidate, Error, ErrorCode, Stage as ErrorStage};
use nurt_contracts::report::{self, CorrectionClass, TextPosition};

use crate::record::Correction;

use super::lex::{RedirectOp, Word, WordPart, lex};
use super::syntax::{self, Command, Connector, Item, Located, Pipe, Script, Separator, Simple};
use super::table::{BashTable, CommandEntry};
use super::template::{Bound, Conversion, Convert};
use super::tree::{document, print_document, print_pipeline, print_program};
use super::value::{is_plain_name, is_value_word};
use super::{
    Assumption, Mode, ProgramFinder, TranslateContext, Translation, detect, engine, produce,
};

/// Largest number of alternatives kept for one translation.
pub(crate) const MAX_ALTERNATIVES: usize = 3;

/// Flags of the programs that elevate (`sudo`, `doas`, `run0`) that change
/// nothing Nurt needs to know: they only keep the program from asking, from
/// keeping the environment of the account or from refreshing a timestamp.
const ELEVATION_PLAIN_FLAGS: &[&str] = &[
    "-n",
    "--non-interactive",
    "-H",
    "--set-home",
    "-k",
    "--no-ask-password",
];

/// Flags of the programs that elevate that open a shell or an interactive
/// session instead of running one command.
const ELEVATION_SESSION_FLAGS: &[&str] = &["-i", "--login", "-s", "--shell"];

/// Flags that name the account to run as.
const ELEVATION_USER_FLAGS: &[&str] = &["-u", "--user"];

/// Rule of a line that starts with a program of the system and is run as
/// written (`make test -j4`, `^find /a -name x`).
pub(crate) const PROGRAM_LINE_RULE: &str = "B60";
/// Adjustment of the niceness of `nice` without a flag.
const DEFAULT_ADJUSTMENT: i64 = 10;

/// Bytes in one kibibyte, the unit of the sizes of `ulimit`.
const KIBIBYTE: u64 = 1024;

/// Name of the `io_priority` that `ionice` gives with a class and a level;
/// `None` for a class that does not exist. The class 0 is the default, the
/// class 1 (real time) has no equivalent and gives the highest priority, the
/// class 3 is idle; the levels 0 to 3 of the best-effort class are high, 4 is
/// normal and 5 to 7 are low.
fn io_priority_name(class: i64, level: Option<i64>) -> Option<&'static str> {
    match class {
        0 => Some("normal"),
        1 => Some("high"),
        2 => Some(match level.unwrap_or(4) {
            0..=3 => "high",
            4 => "normal",
            _ => "low",
        }),
        3 => Some("idle"),
        _ => None,
    }
}

/// Rule of a command of the table that runs as the program because a flag
/// of it has no equivalent in Nurt.
pub(crate) const FALLBACK_RULE: &str = "B61";

/// Problems of the translation of a command of the table that the program
/// itself can answer: a flag or a form that Nurt has no counterpart of.
const FALLBACK_PROBLEMS: &[&str] = &[
    "flag_without_equivalent",
    "too_many_operands",
    "missing_operand",
    "no_translation",
    "unsupported_find_predicate",
    "several_patterns",
    "unsupported_sed_script",
    "unsupported_awk_program",
];

/// Interpreter of a table entry for a program that Nurt has no command for.
const PROGRAM_INTERPRETER: &str = "program";

/// Deepest nesting of command prefixes and command substitutions; a deeper
/// one is an error, so that crafted text cannot exhaust the stack.
const MAX_NESTING: usize = 32;

/// A translated pipeline fragment.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Piece {
    pub(crate) stages: Vec<Stage>,
    pub(crate) kind: String,
    pub(crate) why: Option<String>,
}

/// Interpretations of a fragment, the likeliest first.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Variants(pub(crate) Vec<Piece>);

/// The piece that stands for a fragment without interpretations.
static NO_PIECE: Piece = Piece {
    stages: Vec::new(),
    kind: String::new(),
    why: None,
};

impl Variants {
    pub(crate) fn one(stages: Vec<Stage>, kind: &str) -> Self {
        Self(vec![Piece {
            stages,
            kind: kind.to_owned(),
            why: None,
        }])
    }

    pub(crate) fn primary(&self) -> &Piece {
        self.0.first().unwrap_or(&NO_PIECE)
    }

    pub(crate) fn primary_mut(&mut self) -> Option<&mut Piece> {
        self.0.first_mut()
    }

    /// Joins two fragments: each alternative of one side is combined with
    /// the primary interpretation of the other.
    pub(crate) fn then(self, next: Variants) -> Variants {
        let join = |a: &Piece, b: &Piece| Piece {
            stages: a.stages.iter().chain(&b.stages).cloned().collect(),
            kind: b.kind.clone(),
            why: b.why.clone().or_else(|| a.why.clone()),
        };
        let first = self.primary();
        let second = next.primary();
        let mut pieces = vec![join(first, second)];
        pieces.extend(self.0.iter().skip(1).map(|a| join(a, second)));
        pieces.extend(next.0.iter().skip(1).map(|b| join(first, b)));
        pieces.truncate(MAX_ALTERNATIVES + 1);
        Variants(pieces)
    }

    pub(crate) fn map(self, f: impl Fn(Piece) -> Piece) -> Variants {
        Variants(self.0.into_iter().map(f).collect())
    }
}

#[derive(Debug, Clone)]
struct Pending {
    rule: String,
    class: CorrectionClass,
    span: Span,
    to: String,
    kind: &'static str,
}

#[derive(Debug, Default)]
struct Log {
    corrections: Vec<Pending>,
    assumptions: Vec<Assumption>,
    lets: Vec<Let>,
    named: Vec<String>,
}

/// Options of a program run collected from prefixes and redirections.
#[derive(Debug, Clone, Default)]
pub(crate) struct RunOptions {
    pub(crate) env: Vec<(String, Bound)>,
    pub(crate) timeout: Option<Bound>,
    pub(crate) background: bool,
    pub(crate) merge_stderr: bool,
    pub(crate) quiet: bool,
    /// File of `2> F` and `2>> F` with the mode it is opened in.
    pub(crate) stderr_file: Option<(Bound, &'static str)>,
    /// Files of `3> F`, `3>> F`, `3< F` and `3<> F`: the number, the operator
    /// of `fds` and the file.
    pub(crate) descriptors: Vec<(u32, &'static str, String)>,
    pub(crate) span: Option<Span>,
}

impl RunOptions {
    fn is_empty(&self) -> bool {
        self.env.is_empty()
            && self.timeout.is_none()
            && !self.background
            && !self.merge_stderr
            && !self.quiet
            && self.stderr_file.is_none()
            && self.descriptors.is_empty()
    }
}

pub(crate) struct Session<'a> {
    pub(crate) table: &'a BashTable,
    pub(crate) context: &'a TranslateContext<'a>,
    lines: Vec<Vec<char>>,
    cwd: RefCell<Option<String>>,
    log: RefCell<Log>,
    followed: Cell<bool>,
    /// A `set` of the strict mode was the whole statement of a script line.
    strict_only: Cell<bool>,
    depth: Cell<usize>,
    /// Connections opened with `exec 3<>/dev/tcp/HOST/PORT` and the text
    /// written to them since.
    sockets: RefCell<Vec<Socket>>,
    /// Programs started with `coproc` and their commands.
    coprocs: RefCell<Vec<(String, Expr)>>,
    /// The group of `coproc NAME { cmd; }` is open: the next statement must
    /// be its closing `}`.
    group_open: Cell<bool>,
    /// The text is a Nurt line that starts with a program of the system, not
    /// a shell command: a program without a directory runs where the call
    /// runs, because Nurt has no current directory to be wrong about.
    bare_programs: Cell<bool>,
    /// Position (line, column) of the first word written with the prefix
    /// `^`, which runs the program of that name even when Nurt has a command
    /// or a translation of the same name.
    forced_program: Cell<Option<(u32, u32)>>,
    /// The programs of the system, when the caller can look them up: a
    /// command of the table with a flag that has no equivalent then runs as
    /// the program, where the program exists.
    programs: Option<&'a dyn ProgramFinder>,
}

/// A connection opened as a descriptor of the shell.
#[derive(Debug, Clone)]
struct Socket {
    number: u32,
    udp: bool,
    host: String,
    port: u16,
    sent: String,
}

pub(crate) fn translate(
    input: &str,
    context: &TranslateContext<'_>,
    table: &BashTable,
    programs: Option<&dyn ProgramFinder>,
) -> Option<Result<Translation, Error>> {
    let tokens = lex(input).ok()?;
    let has_word = tokens
        .iter()
        .any(|token| matches!(token.kind, super::lex::PosixTokenKind::Word(_)));
    if !has_word {
        return None;
    }
    if context.mode == Mode::Live && !detect::is_habit(table, &tokens) {
        return None;
    }
    Some(translate_tokens(
        input, &tokens, context, table, true, programs,
    ))
}

/// Translates simple commands only: the text holds no construct of the
/// language, so that the translation of the constructs does not recurse.
pub(crate) fn translate_plain(
    input: &str,
    context: &TranslateContext<'_>,
    table: &BashTable,
) -> Option<Result<Translation, Error>> {
    let tokens = lex(input).ok()?;
    let has_word = tokens
        .iter()
        .any(|token| matches!(token.kind, super::lex::PosixTokenKind::Word(_)));
    has_word.then(|| translate_tokens(input, &tokens, context, table, false, None))
}

/// Translates a statement that starts with a habit word and shows no Nurt
/// notation, whether or not it shows a feature of the shell.
pub(crate) fn translate_by_word(
    input: &str,
    context: &TranslateContext<'_>,
    table: &BashTable,
    programs: Option<&dyn ProgramFinder>,
) -> Option<Result<Translation, Error>> {
    let tokens = lex(input).ok()?;
    detect::is_habit_by_word(table, &tokens)
        .then(|| translate_tokens(input, &tokens, context, table, true, programs))
}

/// Translates a Nurt line that starts with a program of the system, written
/// like a shell command: `make test -j4`, or `^find /a -name x` where the
/// prefix `^` runs the program although Nurt has a command of that name.
///
/// The text is read with the quoting of the shell and translated by the
/// table; a program without an entry runs as `run` in the directory of the
/// call, without `cwd`. Constructs of the language are not translated here.
pub(crate) fn translate_program(
    input: &str,
    context: &TranslateContext<'_>,
    table: &BashTable,
) -> Option<Result<Translation, Error>> {
    let (text, forced) = without_force_prefix(input);
    let tokens = lex(&text).ok()?;
    let first = tokens.iter().find_map(|token| match token.kind {
        super::lex::PosixTokenKind::Word(_) => Some((token.span.line, token.span.column)),
        _ => None,
    })?;
    let session = Session::new(table, context, &text).for_programs(forced.then_some(first));
    Some(match syntax::parse(&tokens) {
        Ok(script) => session.script(&script),
        Err(error) => Err(session.error(
            ErrorCode::Uncorrectable,
            "unsupported_syntax",
            error.span,
            &[("reason", error.message)],
        )),
    })
}

/// Replaces the prefix `^` of the first word with a space, so that every
/// position of the text stays where it was written; the flag tells that the
/// prefix was there.
fn without_force_prefix(input: &str) -> (String, bool) {
    let lead = input.len() - input.trim_start().len();
    match input[lead..].strip_prefix('^') {
        Some(rest) if !rest.is_empty() && !rest.starts_with(char::is_whitespace) => {
            let mut text = String::with_capacity(input.len());
            text.push_str(&input[..lead]);
            text.push(' ');
            text.push_str(rest);
            (text, true)
        }
        _ => (input.to_owned(), false),
    }
}

fn translate_tokens(
    input: &str,
    tokens: &[super::lex::PosixToken],
    context: &TranslateContext<'_>,
    table: &BashTable,
    constructs: bool,
    programs: Option<&dyn ProgramFinder>,
) -> Result<Translation, Error> {
    if constructs {
        match construct_need(tokens, context) {
            ConstructNeed::Hard => return super::construct::translate(input, context, table),
            ConstructNeed::Soft => {
                if let Ok(translation) = super::construct::translate(input, context, table) {
                    return Ok(translation);
                }
            }
            ConstructNeed::None => {}
        }
    }
    let session = Session::new(table, context, input).with_programs(programs);
    match syntax::parse(tokens) {
        Ok(script) => session.script(&script),
        Err(error) => Err(session.error(
            ErrorCode::Uncorrectable,
            "unsupported_syntax",
            error.span,
            &[("reason", error.message)],
        )),
    }
}

/// How much a text needs the constructs of the language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConstructNeed {
    /// Simple commands only.
    None,
    /// An alternative or a list: the constructs are tried and, when they
    /// have no translation, the simple translation reports its own error.
    Soft,
    /// A compound command or positional parameters of a script: only the
    /// constructs can translate it.
    Hard,
}

/// Whether the text holds positional parameters (`$1`, `$@`).
fn has_positional(tokens: &[super::lex::PosixToken]) -> bool {
    use super::lex::{PosixTokenKind, WordPart};
    tokens.iter().any(|token| match &token.kind {
        PosixTokenKind::Word(word) => word.parts.iter().any(|part| match part {
            WordPart::Variable { name, .. } => {
                name == "@"
                    || name == "*"
                    || name == "#"
                    || name
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_digit() && c != '0')
            }
            _ => false,
        }),
        _ => false,
    })
}

/// Whether a command of the text is a call of a function defined before.
fn calls_function(tokens: &[super::lex::PosixToken], context: &TranslateContext<'_>) -> bool {
    use super::lex::{Operator, PosixTokenKind};
    if context.functions.is_empty() {
        return false;
    }
    let mut at_start = true;
    for token in tokens {
        match &token.kind {
            PosixTokenKind::Word(word) if at_start => {
                if context.functions.iter().any(|f| f.name == word.raw) {
                    return true;
                }
                at_start = false;
            }
            PosixTokenKind::Operator(
                Operator::Semicolon | Operator::And | Operator::Or | Operator::Pipe,
            )
            | PosixTokenKind::Newline => at_start = true,
            _ => at_start = false,
        }
    }
    false
}

fn construct_need(
    tokens: &[super::lex::PosixToken],
    context: &TranslateContext<'_>,
) -> ConstructNeed {
    use super::lex::{Operator, PosixTokenKind};
    if super::compound::has_compound(tokens) {
        return ConstructNeed::Hard;
    }
    let operator = |wanted: Operator| {
        tokens
            .iter()
            .any(|token| token.kind == PosixTokenKind::Operator(wanted))
    };
    if context.mode == Mode::Script && (has_positional(tokens) || calls_function(tokens, context)) {
        return ConstructNeed::Hard;
    }
    if operator(Operator::Or) || (context.mode == Mode::Script && operator(Operator::And)) {
        return ConstructNeed::Soft;
    }
    // `read -p "Name: " name` asks the user: the construct `ask`.
    let first_word = tokens.iter().find_map(|token| match &token.kind {
        PosixTokenKind::Word(word) => Some(word.raw.as_str()),
        _ => None,
    });
    if first_word == Some("read") {
        return ConstructNeed::Soft;
    }
    ConstructNeed::None
}

/// A step of a list: a pipeline with the connector before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Link {
    First,
    And,
    Or,
    Sequence,
}

#[derive(Debug, Clone, Copy)]
struct Step<'s> {
    pipe: &'s Pipe,
    link: Link,
    background: bool,
}

fn steps(script: &Script) -> Vec<Step<'_>> {
    let mut steps = Vec::new();
    for item in &script.items {
        let link = if steps.is_empty() {
            Link::First
        } else {
            Link::Sequence
        };
        push_item(&mut steps, item, link);
    }
    steps
}

fn push_item<'s>(steps: &mut Vec<Step<'s>>, item: &'s Item, link: Link) {
    let background = item.separator == Some(Separator::Background);
    let count = item.rest.len() + 1;
    let pipes =
        std::iter::once((link, &item.first)).chain(item.rest.iter().map(|(connector, pipe)| {
            let link = match connector {
                Connector::And => Link::And,
                Connector::Or => Link::Or,
            };
            (link, pipe)
        }));
    for (index, (link, pipe)) in pipes.enumerate() {
        steps.push(Step {
            pipe,
            link,
            background: background && index + 1 == count,
        });
    }
}

impl<'a> Session<'a> {
    pub(crate) fn new(
        table: &'a BashTable,
        context: &'a TranslateContext<'a>,
        input: &str,
    ) -> Self {
        Self {
            table,
            context,
            lines: input
                .strip_prefix('\u{feff}')
                .unwrap_or(input)
                .split('\n')
                .map(|line| line.chars().collect())
                .collect(),
            cwd: RefCell::new(None),
            log: RefCell::new(Log::default()),
            followed: Cell::new(false),
            strict_only: Cell::new(false),
            depth: Cell::new(0),
            sockets: RefCell::new(Vec::new()),
            coprocs: RefCell::new(Vec::new()),
            group_open: Cell::new(false),
            bare_programs: Cell::new(false),
            forced_program: Cell::new(None),
            programs: None,
        }
    }

    /// Lets the translation look up the programs of the system.
    pub(crate) fn with_programs(mut self, programs: Option<&'a dyn ProgramFinder>) -> Self {
        self.programs = programs;
        self
    }

    /// Whether the system has a program of that name.
    fn has_program(&self, name: &str) -> bool {
        self.programs
            .is_some_and(|programs| programs.is_program(name))
    }

    /// Marks the text as a Nurt line that starts with a program of the
    /// system; `forced` is the position of a first word written with `^`.
    pub(crate) fn for_programs(self, forced: Option<(u32, u32)>) -> Self {
        self.bare_programs.set(true);
        self.forced_program.set(forced);
        self
    }

    /// Enters one level of nesting: a command prefix or a command
    /// substitution.
    fn enter(&self, span: Span) -> Result<(), Error> {
        let depth = self.depth.get();
        if depth >= MAX_NESTING {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                span,
                &[("reason", "too many nested commands")],
            ));
        }
        self.depth.set(depth + 1);
        Ok(())
    }

    /// Starts the translation of a command substitution of `outer` in this
    /// session, one level deeper.
    pub(crate) fn nested_in(&self, outer: &Session<'_>, span: Span) -> Result<(), Error> {
        self.depth.set(outer.depth.get());
        self.enter(span)
    }

    /// Translates the words that follow a command prefix.
    pub(crate) fn nested_words(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        input: Option<&str>,
        options: &RunOptions,
    ) -> Result<Variants, Error> {
        self.enter(simple.span)?;
        let result = self.words(simple, words, input, options);
        self.depth.set(self.depth.get().saturating_sub(1));
        result
    }

    fn script(&self, script: &Script) -> Result<Translation, Error> {
        let steps = steps(script);
        if let Some((span, keyword)) = compound(&steps) {
            return Err(self.loop_error(span, keyword));
        }
        if let Some(index) = steps.iter().position(|step| step.link == Link::Or) {
            return Err(self.alternative_branch(&steps, index));
        }
        let statements = self.statements(&steps)?;
        match self.context.mode {
            Mode::Live => self.finish_live(statements),
            Mode::Script => self.finish_script(statements),
        }
    }

    /// Translates every step after `cd`, `export` and `test … &&` prefixes
    /// were applied; each result is one pipeline with its interpretations.
    #[allow(
        clippy::cognitive_complexity,
        reason = "the function handles the cases of the syntax or of the command one after another"
    )]
    fn statements(&self, steps: &[Step<'_>]) -> Result<Vec<(Variants, Span)>, Error> {
        let mut env: Vec<(String, Bound)> = Vec::new();
        let mut results = Vec::new();
        let mut index = 0;
        while let Some(&step) = steps.get(index) {
            let next_step = steps.get(index + 1).copied();
            let last = index + 1 == steps.len();
            if self.group_open.get() {
                let closes = single_simple(step.pipe).is_some_and(|simple| {
                    simple.words.len() == 1
                        && simple.redirects.is_empty()
                        && self.word(simple, 0).as_deref() == Some("}")
                });
                if !closes {
                    return Err(self.error(
                        ErrorCode::Uncorrectable,
                        "unsupported_syntax",
                        step.pipe.span,
                        &[("reason", "a coprocess group of several commands")],
                    ));
                }
                self.group_open.set(false);
                index += 1;
                continue;
            }
            if let Some(simple) = single_simple(step.pipe) {
                if let Some(found) = produce::assignment_of(simple) {
                    produce::assignment(self, simple, found)?;
                    index += 1;
                    continue;
                }
                if let Some(found) = produce::value_assignment_of(simple) {
                    produce::value_assignment(self, simple, found)?;
                    index += 1;
                    continue;
                }
                if let Some(done) = self.stream_statement(simple)? {
                    if let Some(variants) = done {
                        results.push((variants, simple.span));
                    }
                    index += 1;
                    continue;
                }
                match self.word(simple, 0).as_deref() {
                    Some(":") if simple.assignments.is_empty() && simple.redirects.is_empty() => {
                        // `: ${V:=x}` and `: $((i += 1))` are written for what
                        // the words set; the words bind their named values and
                        // the statement itself has no effect.
                        for word in simple.words.iter().skip(1) {
                            self.operand(word)?;
                        }
                        index += 1;
                        continue;
                    }
                    Some("cd") => {
                        self.change_directory(simple, last)?;
                        index += 1;
                        continue;
                    }
                    Some("export" | "unset") => {
                        if let Some(tail) =
                            self.environment_tail(steps.get(index..).unwrap_or_default())
                        {
                            let mut entries = std::mem::take(&mut env);
                            for command in &tail {
                                entries.extend(self.environment_entries(command)?);
                            }
                            let span = tail
                                .iter()
                                .map(|command| command.span)
                                .reduce(syntax::join)
                                .unwrap_or(simple.span);
                            results.push((self.session_environment(entries, span), span));
                            break;
                        }
                        env.extend(self.environment_entries(simple)?);
                        index += 1;
                        continue;
                    }
                    Some("set")
                        if self.is_strict_mode(simple)
                            && (!last || self.context.mode == Mode::Script) =>
                    {
                        // Nurt stops a program at the first error, which is
                        // what `set -e` and `pipefail` ask a shell for. In a
                        // script the line may hold nothing else.
                        self.assume("B22", "script_stops");
                        self.strict_only.set(last);
                        index += 1;
                        continue;
                    }
                    Some("test" | "[") if next_step.is_some_and(|next| next.link == Link::And) => {
                        if let Some(next) = next_step {
                            let guarded = produce::guard(self, simple, next.pipe)?;
                            results.push((guarded, join_steps(step, next)));
                            index += 2;
                            continue;
                        }
                        index += 1;
                        continue;
                    }
                    _ => {}
                }
            }
            if step.link == Link::Sequence && self.context.mode == Mode::Script {
                self.assume("B22", "script_stops");
            }
            let options = RunOptions {
                env: env.clone(),
                background: step.background,
                span: Some(step.pipe.span),
                ..RunOptions::default()
            };
            results.push((self.pipe(step.pipe, &options)?, step.pipe.span));
            index += 1;
        }
        // A connection that was opened and never read from sends what was
        // written to it and does not wait for an answer.
        let span = steps.last().map(|step| step.pipe.span);
        for socket in self.sockets.borrow().iter() {
            if let Some(span) = span {
                results.push((self.socket_exchange(span, socket, false), span));
            }
        }
        Ok(results)
    }

    fn word(&self, simple: &Simple, index: usize) -> Option<String> {
        simple
            .words
            .get(index)
            .and_then(|word| word.value.literal())
    }

    /// Whether the command is `set` with the options `-e`, `-u` and
    /// `-o pipefail` only, written as `-e -u -o pipefail` or joined as in
    /// `-euo pipefail`.
    fn is_strict_mode(&self, simple: &Simple) -> bool {
        let mut seen = false;
        let mut expecting_name = false;
        for index in 1..simple.words.len() {
            let Some(arg) = self.word(simple, index) else {
                return false;
            };
            if expecting_name {
                if arg != "pipefail" {
                    return false;
                }
                expecting_name = false;
                continue;
            }
            let Some(flags) = arg.strip_prefix('-') else {
                return false;
            };
            let valid = !flags.is_empty()
                && flags.chars().all(|flag| matches!(flag, 'e' | 'u' | 'o'))
                && flags.matches('o').count() == usize::from(flags.ends_with('o'));
            if !valid {
                return false;
            }
            seen = true;
            expecting_name = flags.ends_with('o');
        }
        seen && !expecting_name
    }

    fn change_directory(&self, simple: &Simple, last: bool) -> Result<(), Error> {
        let target = simple.words.get(1).and_then(|word| word.value.literal());
        let absolute = target.as_deref().is_some_and(is_absolute) && simple.words.len() == 2;
        if last || !absolute {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "current_directory",
                simple.span,
                &[],
            ));
        }
        let directory = trim_trailing_slash(target.as_deref().unwrap_or_default());
        *self.cwd.borrow_mut() = Some(directory.clone());
        self.record(
            "B20",
            CorrectionClass::Certain,
            simple.span,
            format!("cwd: {}", super::tree::print_text(&directory)),
            "habit",
        );
        Ok(())
    }

    /// The statements from the first of `steps` to the end when each of them
    /// is an `export` or `unset` and no program follows; the variables then
    /// belong to the session and not to a program.
    fn environment_tail<'s>(&self, steps: &[Step<'s>]) -> Option<Vec<&'s Simple>> {
        steps
            .iter()
            .map(|step| {
                single_simple(step.pipe).filter(|simple| {
                    !step.background
                        && matches!(self.word(simple, 0).as_deref(), Some("export" | "unset"))
                })
            })
            .collect()
    }

    /// Variables named by an `export` or an `unset`: `null` marks a variable
    /// that the programs no longer get.
    fn environment_entries(&self, simple: &Simple) -> Result<Vec<(String, Bound)>, Error> {
        if self.word(simple, 0).as_deref() == Some("unset") {
            return self.unset(simple);
        }
        self.export(simple)
    }

    fn unset(&self, simple: &Simple) -> Result<Vec<(String, Bound)>, Error> {
        let mut entries = Vec::new();
        for (index, word) in simple.words.iter().enumerate().skip(1) {
            let text = word.value.literal().unwrap_or_default();
            if index == 1 && text == "-v" {
                continue;
            }
            if !is_plain_name(&text) {
                return Err(self.error(
                    ErrorCode::Uncorrectable,
                    "invalid_value",
                    word.span,
                    &[("value", &word.value.raw)],
                ));
            }
            entries.push((text, Bound::Node(Expr::Null { span: None })));
        }
        if entries.is_empty() {
            return Err(self.missing("name"));
        }
        Ok(entries)
    }

    /// The call `session env: {…}` that sets or removes the variables for the
    /// programs of the later calls of the session.
    fn session_environment(&self, entries: Vec<(String, Bound)>, span: Span) -> Variants {
        let stage = Stage {
            name: "session".to_owned(),
            args: vec![named("env", self.env_map(&entries))],
            span: Some(span),
        };
        let variants = Variants::one(vec![stage], "habit");
        self.record(
            "B31",
            CorrectionClass::Certain,
            span,
            piece_text(variants.primary()),
            "habit",
        );
        variants
    }

    fn export(&self, simple: &Simple) -> Result<Vec<(String, Bound)>, Error> {
        let mut env = Vec::new();
        for word in simple.words.get(1..).unwrap_or_default() {
            let Some((name, value)) = word.value.raw.split_once('=') else {
                return Err(self.error(
                    ErrorCode::Uncorrectable,
                    "environment_without_program",
                    simple.span,
                    &[],
                ));
            };
            let invalid = || {
                self.error(
                    ErrorCode::Uncorrectable,
                    "environment_without_program",
                    simple.span,
                    &[],
                )
            };
            let bound = match lex(value).map_err(|_| invalid())?.into_iter().next() {
                None => self.text_bound(String::new(), word.span),
                Some(super::lex::PosixToken {
                    kind: super::lex::PosixTokenKind::Word(inner),
                    ..
                }) => self.operand(&Located {
                    value: inner,
                    span: word.span,
                })?,
                Some(_) => return Err(invalid()),
            };
            env.push((name.to_owned(), bound));
        }
        Ok(env)
    }

    pub(crate) fn text_bound(&self, text: String, span: Span) -> Bound {
        Bound::Word {
            text,
            span,
            bare: false,
        }
    }

    /// Translates a pipeline `A | B | C` into `A' |> B' |> C'`.
    pub(crate) fn pipe(&self, pipe: &Pipe, options: &RunOptions) -> Result<Variants, Error> {
        if pipe.negated {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                pipe.span,
                &[("reason", "negated pipeline")],
            ));
        }
        if pipe.merges_stderr {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                pipe.span,
                &[("reason", "standard error in a pipe (`|&`)")],
            ));
        }
        if let Some(result) = produce::echo_into_tee(self, pipe) {
            return result;
        }
        let last = pipe.commands.len() - 1;
        let mut result: Option<Variants> = None;
        for (index, command) in pipe.commands.iter().enumerate() {
            let simple = match command {
                Command::Simple(simple) => simple,
                Command::Compound { keyword, span } => return Err(self.loop_error(*span, keyword)),
            };
            let own = if index == last {
                options.clone()
            } else {
                RunOptions::default()
            };
            let name = simple.words.first().and_then(|word| word.value.literal());
            // The parameters of `run` shorten the text of its output, not the
            // input of a later program, so only the filters at the end of the
            // pipe are folded into it.
            let ends_the_pipe =
                pipe.commands
                    .get(index..)
                    .unwrap_or_default()
                    .iter()
                    .all(|later| match later {
                        Command::Simple(later) => later
                            .words
                            .first()
                            .and_then(|word| word.value.literal())
                            .is_some_and(|word| matches!(word.as_str(), "head" | "tail" | "grep")),
                        Command::Compound { .. } => false,
                    });
            let folded = match (result.as_mut(), name.as_deref()) {
                (Some(previous), Some(word @ ("head" | "tail" | "grep"))) if ends_the_pipe => {
                    super::runfilter::fold(self, simple, word, previous)
                }
                _ => false,
            };
            if folded {
                continue;
            }
            result = Some(match (result, name.as_deref()) {
                (None, _) => {
                    self.followed.set(pipe.commands.len() > 1);
                    let head = self.simple(simple, None, &own);
                    self.followed.set(false);
                    head?
                }
                (Some(previous), Some("xargs")) => produce::xargs(self, simple, previous)?,
                (Some(previous), Some("tee")) if index == last => {
                    produce::tee(self, simple, previous)?
                }
                (Some(previous), Some("grep")) if previous.primary().kind == "response" => {
                    produce::grep_response(self, simple, previous)?
                }
                (Some(previous), _) => {
                    let kind = previous.primary().kind.clone();
                    let stage = self.after_output(simple, &kind, &own)?;
                    self.record(
                        "B24",
                        CorrectionClass::Certain,
                        simple.span,
                        piece_text(stage.primary()),
                        "pipe",
                    );
                    previous.then(stage)
                }
            });
        }
        let result = result.ok_or_else(|| {
            self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                pipe.span,
                &[("reason", "empty pipeline")],
            )
        })?;
        let result = result.map(fold_programs);
        match pipe.commands.last() {
            Some(Command::Simple(simple)) => match produce::output_target(simple) {
                Some(output) => produce::write_from(self, &output, result),
                None => Ok(result),
            },
            _ => Ok(result),
        }
    }

    /// Translates a command that reads what the previous command of a pipe
    /// produced. The standard output of a program reaches a program on its
    /// standard input (`input: stdin`) and a command of Nurt as lines
    /// (`lines`); lines and content reach a program as lines of its standard
    /// input as well, while entries and matches stay arguments.
    fn after_output(
        &self,
        simple: &Simple,
        kind: &str,
        options: &RunOptions,
    ) -> Result<Variants, Error> {
        match kind {
            EXEC_KIND => Ok(self
                .simple(simple, Some(LINE_KIND), options)?
                .map(read_lines)),
            LINE_KIND | CONTENT_KIND => {
                Ok(self.simple(simple, Some(kind), options)?.map(read_stdin))
            }
            _ => self.simple(simple, Some(kind), options),
        }
    }

    /// Translates a simple command at the head of a pipeline (`input` is
    /// `None`) or as a stage receiving records of the given kind.
    pub(crate) fn simple(
        &self,
        simple: &Simple,
        input: Option<&str>,
        options: &RunOptions,
    ) -> Result<Variants, Error> {
        let mut options = options.clone();
        for assignment in &simple.assignments {
            let word = Located {
                value: assignment.value.clone(),
                span: assignment.span,
            };
            options
                .env
                .push((assignment.name.clone(), self.operand(&word)?));
        }
        produce::redirected(self, simple, input, &mut options)
    }

    /// The words of a command after the brace expansion of the shell; a word
    /// without braces stays as it is. More than
    /// [`brace::MAX_WORDS`](super::brace::MAX_WORDS) words are an error.
    pub(crate) fn expand_braces(
        &self,
        words: &[Located<Word>],
    ) -> Result<Vec<Located<Word>>, Error> {
        let mut expanded = Vec::with_capacity(words.len());
        for word in words {
            if !word.value.has_brace_expansion() {
                expanded.push(word.clone());
                continue;
            }
            let Some(each) = super::brace::expand(&word.value) else {
                return Err(self.error(
                    ErrorCode::Uncorrectable,
                    "unsupported_syntax",
                    word.span,
                    &[("reason", "a brace expansion of too many words")],
                ));
            };
            expanded.extend(each.into_iter().map(|value| Located {
                value,
                span: word.span,
            }));
            if expanded.len() > super::brace::MAX_WORDS {
                return Err(self.error(
                    ErrorCode::Uncorrectable,
                    "unsupported_syntax",
                    word.span,
                    &[("reason", "a brace expansion of too many words")],
                ));
            }
        }
        Ok(expanded)
    }

    /// Translates the words of a simple command after redirections were
    /// handled.
    pub(crate) fn words(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        input: Option<&str>,
        options: &RunOptions,
    ) -> Result<Variants, Error> {
        // The shell expands a brace expansion into several words before the
        // command runs; read as one word it would name a path that does not
        // exist, and a change would silently select nothing.
        let expanded;
        let words = if words.iter().any(|word| word.value.has_brace_expansion()) {
            expanded = self.expand_braces(words)?;
            expanded.as_slice()
        } else {
            words
        };
        let Some(first) = words.first() else {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                simple.span,
                &[("reason", "no command")],
            ));
        };
        if self.forced_program.get() == Some((first.span.line, first.span.column)) {
            let translated = self.run_program_with(simple, words, None, options, false)?;
            return self.apply_run_options(translated, options, simple.span);
        }
        if words
            .iter()
            .any(|word| word.value.process_substitution().is_some())
        {
            return self.process_substitutions(simple, words, input, options);
        }
        let name = first
            .value
            .literal()
            .unwrap_or_else(|| first.value.raw.clone());
        match name.as_str() {
            "sudo" | "doas" | "run0" => {
                return self.elevated(
                    &name,
                    first.span,
                    simple,
                    words.get(1..).unwrap_or_default(),
                    input,
                    options,
                );
            }
            "su" => return Err(self.elevated_session(simple.span, &name)),
            "fg" | "bg" | "wait" => return self.job_control(&name, first.span, words),
            // `kill %1` and `kill -9 %2`: the first operand after the flags.
            "kill"
                if words
                    .get(1..)
                    .unwrap_or_default()
                    .iter()
                    .find(|word| !word.value.raw.starts_with('-'))
                    .is_some_and(names_job) =>
            {
                return self.job_control(&name, first.span, words);
            }
            "time" | "nohup" if words.len() > 1 => {
                let detach = name == "nohup" && !options.background;
                let inner = if detach {
                    // `nohup` keeps the program running after the terminal
                    // closes: the program runs as a job of a supervisor
                    // process that outlives the console. A command that is
                    // not a program has no such form and is translated as
                    // without the prefix.
                    let mut detached = options.clone();
                    detached.background = true;
                    detached.span.get_or_insert(first.span);
                    self.nested_words(simple, words.get(1..).unwrap_or_default(), input, &detached)
                        .or_else(|_| {
                            self.nested_words(
                                simple,
                                words.get(1..).unwrap_or_default(),
                                input,
                                options,
                            )
                        })?
                } else {
                    self.nested_words(simple, words.get(1..).unwrap_or_default(), input, options)?
                };
                if name == "time" {
                    self.record(
                        "B30",
                        CorrectionClass::Certain,
                        first.span,
                        piece_text(inner.primary()),
                        "habit",
                    );
                }
                return Ok(inner);
            }
            "command" if words.len() > 1 && !is_lookup(words) => {
                return self.nested_words(
                    simple,
                    words.get(1..).unwrap_or_default(),
                    input,
                    options,
                );
            }
            "timeout" if words.len() > 2 => {
                let mut options = options.clone();
                let limit = words.get(1).ok_or_else(|| {
                    self.error(
                        ErrorCode::Uncorrectable,
                        "unsupported_syntax",
                        simple.span,
                        &[("reason", "`timeout` without a limit")],
                    )
                })?;
                let timeout = self.operand(limit)?;
                // A limit that is not a duration is refused, not dropped.
                self.convert(&timeout, Conversion::Duration)?;
                options.timeout = Some(timeout);
                let inner =
                    self.nested_words(simple, words.get(2..).unwrap_or_default(), input, &options)?;
                self.record(
                    "B30",
                    CorrectionClass::Certain,
                    first.span,
                    piece_text(inner.primary()),
                    "habit",
                );
                return Ok(inner);
            }
            "env" if words.len() > 1 => {
                return self.env_prefix(simple, words.get(1..).unwrap_or_default(), input, options);
            }
            "nice" if words.len() > 1 => {
                return self.nice_prefix(
                    simple,
                    words.get(1..).unwrap_or_default(),
                    input,
                    options,
                    first.span,
                );
            }
            "ionice" if words.len() > 1 => {
                return self.ionice_command(
                    simple,
                    words.get(1..).unwrap_or_default(),
                    input,
                    options,
                    first.span,
                );
            }
            "exec" if words.len() > 1 => {
                return self.exec_command(
                    simple,
                    words.get(1..).unwrap_or_default(),
                    input,
                    options,
                    first.span,
                );
            }
            "ulimit" => return self.ulimit(simple, words.get(1..).unwrap_or_default(), first.span),
            "cd" | "export" => {
                return Err(self.error(
                    ErrorCode::Uncorrectable,
                    "current_directory",
                    simple.span,
                    &[],
                ));
            }
            _ => {}
        }
        let names: Vec<String> = words
            .iter()
            .map(|word| word.value.literal().unwrap_or_default())
            .collect();
        let attempt = match self.table.command(&names) {
            _ if name == "git" => Some(engine::git(self, simple, words, input)),
            Some(entry) if entry.interpreter.as_deref() == Some(PROGRAM_INTERPRETER) => {
                Some(self.table_program(entry, simple, words, input, options))
            }
            Some(entry) => Some(engine::command(
                self,
                entry,
                simple,
                words.get(entry.words.len()..).unwrap_or_default(),
                input,
            )),
            None => None,
        };
        let translated = match attempt {
            Some(Ok(variants)) => variants,
            Some(Err(error)) => {
                self.external_program(error, &name, simple, words, input, options)?
            }
            None if self.table.is_habit(&name) => {
                return Err(self.error(
                    ErrorCode::Uncorrectable,
                    "no_translation",
                    simple.span,
                    &[("command", &name)],
                ));
            }
            None if input.is_some() => {
                return Err(self.error(
                    ErrorCode::Uncorrectable,
                    "unsupported_stage",
                    simple.span,
                    &[("command", &name)],
                ));
            }
            None => self.run_program_with(simple, words, None, options, false)?,
        };
        self.apply_run_options(translated, options, simple.span)
    }

    /// A statement that opens, writes to, reads from or closes a connection
    /// or a coprocess kept as a descriptor of the shell. `Ok(None)` when the
    /// statement is not one of them; `Ok(Some(None))` when it translates to
    /// nothing because it only opens or closes.
    ///
    /// * `exec 3<>/dev/tcp/HOST/PORT` opens (`/dev/udp/` for a datagram),
    ///   `exec 3>&-` closes.
    /// * `echo TEXT >&3` and `printf TEXT >&3` collect the text to send.
    /// * `cat <&3` is the exchange: `net.tcp "HOST" PORT send: "TEXT" |> select
    ///   data`.
    /// * `coproc cmd args` starts the program as `run [...] coproc: "COPROC"`;
    ///   `echo TEXT >&"${COPROC[1]}"` sends a line to it.
    fn stream_statement(&self, simple: &Simple) -> Result<Option<Option<Variants>>, Error> {
        let first = self.word(simple, 0);
        if first.as_deref() == Some("coproc") {
            return self
                .coproc_start(simple)
                .map(|variants| Some(Some(variants)));
        }
        if first.as_deref() == Some("exec") && simple.words.len() == 1 {
            let closed = self.exec_descriptors(simple)?;
            return match closed.as_slice() {
                [] => Ok(Some(None)),
                [socket] => Ok(Some(Some(self.socket_exchange(simple.span, socket, false)))),
                _ => Err(self.error(
                    ErrorCode::Uncorrectable,
                    "unsupported_syntax",
                    simple.span,
                    &[("reason", "several connections closed by one exec")],
                )),
            };
        }
        if self.sockets.borrow().is_empty() && self.coprocs.borrow().is_empty() {
            return Ok(None);
        }
        let [redirection] = simple.redirects.as_slice() else {
            return Ok(None);
        };
        let target = redirection
            .target
            .as_ref()
            .and_then(|target| descriptor_target(&target.value));
        let Some(target) = target else {
            return Ok(None);
        };
        match (first.as_deref(), redirection.redirect.fd, redirection.redirect.op) {
            (Some("echo" | "printf"), None | Some(1), RedirectOp::DupOut) => {
                let text = self.written_text(simple)?;
                if let Descriptor::Number(number) = target
                    && let Some(socket) = self
                        .sockets
                        .borrow_mut()
                        .iter_mut()
                        .find(|socket| socket.number == number)
                {
                    socket.sent.push_str(&text);
                    return Ok(Some(None));
                }
                if let Descriptor::Coproc(name, 1) = &target
                    && let Some(command) = self.coproc_command(name)
                {
                    let line = text.strip_suffix('\n').unwrap_or(&text).to_owned();
                    return Ok(Some(Some(self.coproc_call(
                        simple,
                        name,
                        command,
                        vec![named("send", plain_text(&line))],
                    ))));
                }
                Ok(None)
            }
            (Some("cat"), None | Some(0), RedirectOp::DupIn) if simple.words.len() == 1 => {
                match target {
                    Descriptor::Number(number) => {
                        let found = self
                            .sockets
                            .borrow()
                            .iter()
                            .position(|socket| socket.number == number);
                        let Some(position) = found else {
                            return Ok(None);
                        };
                        let socket = self.sockets.borrow_mut().remove(position);
                        Ok(Some(Some(self.socket_exchange(simple.span, &socket, true))))
                    }
                    Descriptor::Coproc(name, 0) if self.coproc_command(&name).is_some() => {
                        Err(self.error(
                            ErrorCode::Uncorrectable,
                            "unsupported_syntax",
                            simple.span,
                            &[(
                                "reason",
                                "reading a coprocess to its end; read a number of lines with `receive: N` or up to a line with `until: /pattern/` on the run of the coprocess",
                            )],
                        ))
                    }
                    Descriptor::Coproc(..) => Ok(None),
                }
            }
            (Some("read"), None | Some(0), RedirectOp::DupIn) => {
                if let Descriptor::Coproc(name, 0) = &target
                    && let Some(command) = self.coproc_command(name)
                {
                    let call = self.coproc_call(
                        simple,
                        name,
                        command,
                        vec![named(
                            "receive",
                            Expr::Int {
                                v: 1,
                                span: None,
                            },
                        )],
                    );
                    return Err(self.error(
                        ErrorCode::Uncorrectable,
                        "unsupported_syntax",
                        simple.span,
                        &[(
                            "reason",
                            "read of a variable from a connection or a coprocess; the line is the field `lines` of the result of the call",
                        )],
                    )
                    .with_fix(piece_text(call.primary())));
                }
                Ok(None)
            }
            _ => Ok(None),
        }
    }

    /// `exec 3<>/dev/tcp/HOST/PORT`, `exec 3<>/dev/udp/HOST/PORT` and
    /// `exec 3>&-`; returns the connections that the statement closed.
    fn exec_descriptors(&self, simple: &Simple) -> Result<Vec<Socket>, Error> {
        let unsupported = |redirection: &syntax::Redirection| {
            self.error(
                ErrorCode::Uncorrectable,
                "unsupported_redirection",
                redirection.span,
                &[("operator", redirection.redirect.op.as_str())],
            )
        };
        if simple.redirects.is_empty() {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                simple.span,
                &[("reason", "exec without a redirection")],
            ));
        }
        let mut closed = Vec::new();
        for redirection in &simple.redirects {
            let Some(number) = redirection.redirect.fd.filter(|number| *number >= 3) else {
                return Err(unsupported(redirection));
            };
            let target = redirection
                .target
                .as_ref()
                .and_then(|target| target.value.literal())
                .ok_or_else(|| unsupported(redirection))?;
            match redirection.redirect.op {
                RedirectOp::DupOut | RedirectOp::DupIn if target == "-" => {
                    let mut sockets = self.sockets.borrow_mut();
                    if let Some(position) =
                        sockets.iter().position(|socket| socket.number == number)
                    {
                        closed.push(sockets.remove(position));
                    }
                }
                RedirectOp::ReadWrite => {
                    let socket =
                        socket_of(number, &target).ok_or_else(|| unsupported(redirection))?;
                    let mut sockets = self.sockets.borrow_mut();
                    sockets.retain(|known| known.number != number);
                    sockets.push(socket);
                }
                _ => return Err(unsupported(redirection)),
            }
        }
        Ok(closed)
    }

    /// The text that `echo` or `printf` writes: the words joined by spaces and
    /// a line break, or the formatted text; `-n` and `-e` are understood.
    fn written_text(&self, simple: &Simple) -> Result<String, Error> {
        let unsupported = |reason: &str| {
            self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                simple.span,
                &[("reason", reason)],
            )
        };
        let mut texts = Vec::new();
        for word in simple.words.get(1..).unwrap_or_default() {
            texts.push(
                word.value
                    .literal()
                    .ok_or_else(|| unsupported("a value in the text written to a descriptor"))?,
            );
        }
        if self.word(simple, 0).as_deref() == Some("printf") {
            let Some((format, rest)) = texts.split_first() else {
                return Err(unsupported("printf without a format"));
            };
            if format.contains('%') || !rest.is_empty() {
                return Err(unsupported("printf with conversions"));
            }
            return Ok(unescape_text(format));
        }
        let mut newline = true;
        let mut escapes = false;
        let mut start = 0;
        for text in &texts {
            let flags = text.strip_prefix('-').filter(|flags| {
                !flags.is_empty() && flags.chars().all(|flag| matches!(flag, 'n' | 'e' | 'E'))
            });
            let Some(flags) = flags else { break };
            newline &= !flags.contains('n');
            escapes |= flags.contains('e');
            start += 1;
        }
        let joined = texts.get(start..).unwrap_or_default().join(" ");
        let mut text = if escapes {
            unescape_text(&joined)
        } else {
            joined
        };
        if newline {
            text.push('\n');
        }
        Ok(text)
    }

    /// `net.tcp "HOST" PORT send: "TEXT" |> select data`, the exchange of the
    /// text written to a descriptor and the answer read from it; without an
    /// answer, `net.tcp "HOST" PORT send: "TEXT" receive: none`.
    fn socket_exchange(&self, span: Span, socket: &Socket, answer: bool) -> Variants {
        let mut args = vec![
            positional(plain_text(&socket.host)),
            positional(Expr::Int {
                v: i64::from(socket.port),
                span: None,
            }),
        ];
        if !socket.sent.is_empty() {
            args.push(named("send", plain_text(&socket.sent)));
        }
        if !answer {
            args.push(named(
                "receive",
                Expr::Ident {
                    v: "none".to_owned(),
                    span: None,
                },
            ));
        }
        let connect = Stage {
            name: if socket.udp { "net.udp" } else { "net.tcp" }.to_owned(),
            args,
            span: Some(span),
        };
        self.record(
            "B33",
            CorrectionClass::Certain,
            span,
            super::tree::print_stage(&connect),
            "habit",
        );
        if !answer {
            return Variants::one(vec![connect], "map");
        }
        let select = Stage {
            name: "select".to_owned(),
            args: vec![positional(Expr::Ident {
                v: "data".to_owned(),
                span: None,
            })],
            span: Some(span),
        };
        Variants::one(vec![connect, select], "map")
    }

    /// `coproc cmd args`: starts the program under the name `COPROC`.
    fn coproc_start(&self, simple: &Simple) -> Result<Variants, Error> {
        let unsupported = |reason: &str| {
            self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                simple.span,
                &[("reason", reason)],
            )
        };
        let words = simple.words.get(1..).unwrap_or_default();
        if words.is_empty() {
            return Err(unsupported("coproc without a command"));
        }
        // `coproc NAME { cmd args; }` names the program; `coproc cmd args` is
        // named COPROC.
        let (name, words) = match words {
            [name, open, rest @ ..] if open.value.raw == "{" => {
                let name = name
                    .value
                    .literal()
                    .filter(|name| {
                        name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                            && !name.is_empty()
                    })
                    .ok_or_else(|| unsupported("a coprocess with a name that is not a word"))?;
                if rest.is_empty() {
                    return Err(unsupported("a coprocess group without a command"));
                }
                self.group_open.set(true);
                (name, rest)
            }
            _ => ("COPROC".to_owned(), words),
        };
        if words.iter().any(|word| word.value.raw == "{") {
            return Err(unsupported("a group inside a coprocess"));
        }
        let started = self.run_program_with(simple, words, None, &RunOptions::default(), false)?;
        let command = started
            .primary()
            .stages
            .first()
            .and_then(|stage| stage.args.first())
            .map(|arg| arg.value.clone())
            .ok_or_else(|| unsupported("coproc"))?;
        self.coprocs
            .borrow_mut()
            .retain(|(known, _)| *known != name);
        self.coprocs
            .borrow_mut()
            .push((name.clone(), command.clone()));
        Ok(self.coproc_call(simple, &name, command, Vec::new()))
    }

    fn coproc_command(&self, name: &str) -> Option<Expr> {
        self.coprocs
            .borrow()
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, command)| command.clone())
    }

    /// `run [...] coproc: "NAME" ...` with the working directory of the run.
    fn coproc_call(&self, simple: &Simple, name: &str, command: Expr, extra: Vec<Arg>) -> Variants {
        let mut args = vec![positional(command)];
        if let Some(directory) = self.cwd.borrow().clone() {
            args.push(named("cwd", plain_text(&directory)));
        }
        args.push(named("coproc", plain_text(name)));
        args.extend(extra);
        let stage = Stage {
            name: "run".to_owned(),
            args,
            span: Some(simple.span),
        };
        Variants::one(vec![stage], "map")
    }

    /// Translates a command whose words hold process substitutions:
    /// `P <(A) >(B)` is `run ["P", "<p1>", "<p2>"] as_file: {p1: ["A"]} as_sink:
    /// {p2: ["B"]}`. The program runs as a program of `run`, whatever the table
    /// says about it, because the files stand where it takes its arguments.
    fn process_substitutions(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        input: Option<&str>,
        options: &RunOptions,
    ) -> Result<Variants, Error> {
        let unsupported = |reason: &str, span: Span| {
            self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                span,
                &[("reason", reason)],
            )
        };
        if input.is_some() {
            return Err(unsupported(
                "a process substitution after a pipe",
                simple.span,
            ));
        }
        if let Some(first) = words.first()
            && first.value.process_substitution().is_some()
        {
            return Err(unsupported(
                "a process substitution as the program",
                first.span,
            ));
        }
        let mut main = Vec::with_capacity(words.len());
        let mut files = Vec::new();
        let mut sinks = Vec::new();
        for word in words {
            let Some((output, body)) = word.value.process_substitution() else {
                main.push(word.clone());
                continue;
            };
            let command = self.substituted_command(body, word.span)?;
            let name = format!("p{}", files.len() + sinks.len() + 1);
            main.push(engine::located(&format!("<{name}>"), word.span));
            let entry = MapEntry {
                k: name,
                v: command,
                span: None,
            };
            if output {
                sinks.push(entry);
            } else {
                files.push(entry);
            }
        }
        let translated = self.run_program_with(simple, &main, None, options, false)?;
        let translated = translated.map(|mut piece| {
            if let Some(first) = piece.stages.first_mut()
                && first.name == "run"
            {
                let mut extra = Vec::new();
                if !files.is_empty() {
                    extra.push(named(
                        "as_file",
                        Expr::Map {
                            entries: files.clone(),
                            span: None,
                        },
                    ));
                }
                if !sinks.is_empty() {
                    extra.push(named(
                        "as_sink",
                        Expr::Map {
                            entries: sinks.clone(),
                            span: None,
                        },
                    ));
                }
                append_args(first, extra);
            }
            piece
        });
        self.apply_run_options(translated, options, simple.span)
    }

    /// The command of a process substitution as the list of a `run`; the body
    /// is one simple command.
    fn substituted_command(&self, body: &str, span: Span) -> Result<Expr, Error> {
        let unsupported = |reason: &str| {
            self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                span,
                &[("reason", reason)],
            )
        };
        let tokens = lex(body).map_err(|_| unsupported("a process substitution"))?;
        let script = syntax::parse(&tokens).map_err(|_| unsupported("a process substitution"))?;
        let [item] = script.items.as_slice() else {
            return Err(unsupported("a process substitution of several commands"));
        };
        let [Command::Simple(inner)] = item.first.commands.as_slice() else {
            return Err(unsupported(
                "a process substitution that is not one command",
            ));
        };
        if !item.rest.is_empty()
            || item.first.negated
            || inner.words.is_empty()
            || !inner.redirects.is_empty()
            || !inner.assignments.is_empty()
            || item.first.commands.len() != 1
        {
            return Err(unsupported(
                "a process substitution with a pipe, a list or a redirection; run it as a program of its own",
            ));
        }
        let words: Vec<Located<Word>> = inner
            .words
            .iter()
            .map(|word| Located {
                value: word.value.clone(),
                span,
            })
            .collect();
        let simple = Simple {
            assignments: Vec::new(),
            words: words.clone(),
            redirects: Vec::new(),
            span,
        };
        let variants =
            self.run_program_with(&simple, &words, None, &RunOptions::default(), false)?;
        variants
            .primary()
            .stages
            .first()
            .and_then(|stage| stage.args.first())
            .map(|arg| arg.value.clone())
            .ok_or_else(|| unsupported("a process substitution"))
    }

    /// A command of the table that cannot be translated with the flags it was
    /// given runs as the program, as written and without a shell, when the
    /// system has the program. The report marks the correction `B61` and the
    /// assumption `fallback: run`; otherwise the error of the translation
    /// stays.
    fn external_program(
        &self,
        error: Error,
        name: &str,
        simple: &Simple,
        words: &[Located<Word>],
        input: Option<&str>,
        options: &RunOptions,
    ) -> Result<Variants, Error> {
        let untranslated = error
            .data()
            .problem
            .as_deref()
            .is_some_and(|problem| FALLBACK_PROBLEMS.contains(&problem));
        if input.is_some() || !untranslated || !self.has_program(name) {
            return Err(error);
        }
        let variants = self.run_program_as(simple, words, None, options, true, FALLBACK_RULE)?;
        self.assume(FALLBACK_RULE, "external_untranslated");
        Ok(variants)
    }

    /// A program that the table knows and Nurt has no command for: it runs
    /// as written, without a shell and without a working directory of its
    /// own (it runs where the call runs). After a pipe it has no
    /// translation, because the records of the previous stage are not its
    /// input.
    fn table_program(
        &self,
        entry: &CommandEntry,
        simple: &Simple,
        words: &[Located<Word>],
        input: Option<&str>,
        options: &RunOptions,
    ) -> Result<Variants, Error> {
        if input.is_some() {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "unsupported_stage",
                simple.span,
                &[("command", &entry.words.join(" "))],
            ));
        }
        self.run_program_as(simple, words, None, options, true, &entry.rule)
    }

    fn env_prefix(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        input: Option<&str>,
        options: &RunOptions,
    ) -> Result<Variants, Error> {
        let mut options = options.clone();
        let mut rest = words;
        while let Some((first, tail)) = rest.split_first() {
            let Some(text) = first.value.literal() else {
                break;
            };
            let Some((name, value)) = text.split_once('=') else {
                break;
            };
            options.env.push((
                name.to_owned(),
                self.text_bound(value.to_owned(), first.span),
            ));
            rest = tail;
        }
        if rest.is_empty() {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "environment_without_program",
                simple.span,
                &[],
            ));
        }
        self.nested_words(simple, rest, input, &options)
    }

    /// `sudo CMD`, `doas CMD`, `run0 CMD`: the translation of `CMD` with the
    /// call parameter `privilege: elevated` written on its last stage, and
    /// `as_user: "NAME"` for `-u NAME`. An elevated session (`sudo -i`, `sudo -s`) is not a command
    /// and ends with `E_AMBIGUOUS`.
    fn elevated(
        &self,
        program: &str,
        span: Span,
        simple: &Simple,
        words: &[Located<Word>],
        input: Option<&str>,
        options: &RunOptions,
    ) -> Result<Variants, Error> {
        let mut inner = words;
        let mut user: Option<String> = None;
        while let Some((first, tail)) = inner.split_first() {
            let flag = first.value.raw.as_str();
            if flag == "--" {
                inner = tail;
                break;
            }
            if !flag.starts_with('-') || flag == "-" {
                break;
            }
            if ELEVATION_SESSION_FLAGS.contains(&flag) {
                return Err(self.elevated_session(simple.span, program));
            }
            if let Some(name) = flag.strip_prefix("--user=") {
                user = Some(name.to_owned());
                inner = tail;
            } else if ELEVATION_USER_FLAGS.contains(&flag) {
                let Some((name, rest)) = tail.split_first() else {
                    return Err(self.elevated_option(first.span, flag));
                };
                let Some(literal) = name.value.literal() else {
                    return Err(self.elevated_option(name.span, flag));
                };
                user = Some(literal);
                inner = rest;
            } else if ELEVATION_PLAIN_FLAGS.contains(&flag) {
                inner = tail;
            } else {
                return Err(self.elevated_option(first.span, flag));
            }
        }
        if inner.is_empty() {
            return Err(self.elevated_session(simple.span, program));
        }
        let variants = self.nested_words(simple, inner, input, options)?;
        let call = match &user {
            Some(name) => named(
                "as_user",
                Expr::Text {
                    v: name.clone(),
                    span: None,
                },
            ),
            None => named(
                "privilege",
                Expr::Ident {
                    v: "elevated".to_owned(),
                    span: None,
                },
            ),
        };
        let variants = variants.map(|mut piece| {
            if let Some(stage) = piece.stages.last_mut() {
                append_args(stage, vec![call.clone()]);
            }
            piece
        });
        self.record(
            "B28",
            CorrectionClass::Certain,
            span,
            piece_text(variants.primary()),
            "habit",
        );
        Ok(variants)
    }

    /// `fg`, `bg`, `wait` and `kill` on jobs of the shell (`%1`): the jobs of
    /// Nurt are `j1`, `j2` and so on, so `fg %1` waits for the job (`jobs "j1"
    /// wait: 1h`), `bg %1` continues it (`jobs "j1" |> resume`) and `kill %1`
    /// stops it (`jobs "j1" |> stop`). Without a job the forms act on every job
    /// that fits: `wait` waits for all, `bg` continues the suspended ones.
    fn job_control(
        &self,
        name: &str,
        span: Span,
        words: &[Located<Word>],
    ) -> Result<Variants, Error> {
        let mut operands = words.get(1..).unwrap_or_default();
        let mut signal: Option<&'static str> = None;
        if name == "kill" {
            while let Some((flag, tail)) = operands.split_first() {
                let text = flag.value.raw.as_str();
                if !text.starts_with('-') {
                    break;
                }
                signal = match text {
                    "-9" | "-KILL" | "-SIGKILL" => Some("kill"),
                    "-15" | "-TERM" | "-SIGTERM" => None,
                    _ => {
                        return Err(self.error(
                            ErrorCode::Uncorrectable,
                            "unsupported_syntax",
                            flag.span,
                            &[("reason", "signal of kill")],
                        ));
                    }
                };
                operands = tail;
            }
        }
        let [job] = operands else {
            return self.job_control_of_all(name, span, operands);
        };
        let id = self.job_id(job, name == "fg" || name == "bg")?;
        let stages = match name {
            "fg" | "wait" => vec![jobs_stage(vec![positional(id), named("wait", hour())])],
            "bg" => vec![
                jobs_stage(vec![positional(id)]),
                plain_stage("resume", Vec::new()),
            ],
            _ => {
                let args = signal
                    .map(|word| named("signal", ident(word)))
                    .into_iter()
                    .collect();
                vec![jobs_stage(vec![positional(id)]), plain_stage("stop", args)]
            }
        };
        self.job_control_result(span, stages, name)
    }

    /// `fg`, `bg` and `wait` without a job, and the refusal of other
    /// operands.
    fn job_control_of_all(
        &self,
        name: &str,
        span: Span,
        operands: &[Located<Word>],
    ) -> Result<Variants, Error> {
        if let Some(extra) = operands.first() {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                extra.span,
                &[("reason", "several jobs in one command")],
            ));
        }
        let stages = match name {
            "bg" => vec![
                jobs_stage(vec![named("state", ident("suspended"))]),
                plain_stage("resume", Vec::new()),
            ],
            "fg" | "wait" => vec![jobs_stage(vec![
                named("wait", hour()),
                named("until", ident("all_finished")),
            ])],
            _ => {
                return Err(self.error(
                    ErrorCode::Uncorrectable,
                    "unsupported_syntax",
                    span,
                    &[("reason", "kill without a job")],
                ));
            }
        };
        self.job_control_result(span, stages, name)
    }

    fn job_control_result(
        &self,
        span: Span,
        stages: Vec<Stage>,
        name: &str,
    ) -> Result<Variants, Error> {
        let kind = if name == "fg" || name == "wait" {
            "job"
        } else {
            "effect"
        };
        let variants = Variants::one(stages, kind);
        self.record(
            "B36",
            CorrectionClass::Certain,
            span,
            piece_text(variants.primary()),
            "habit",
        );
        Ok(variants)
    }

    /// The identifier of the job of Nurt that a job specification of the
    /// shell names: `%1` is `j1`. A bare number is a job only for `fg` and
    /// `bg`; for `wait` and `kill` it is a process identifier.
    fn job_id(&self, word: &Located<Word>, bare_number: bool) -> Result<Expr, Error> {
        let text = word.value.literal().unwrap_or_default();
        let digits = match text.strip_prefix('%') {
            Some(digits) => digits,
            None if bare_number => text.as_str(),
            None => "",
        };
        if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "invalid_value",
                word.span,
                &[("value", &text)],
            ));
        }
        Ok(Expr::Text {
            v: format!("j{digits}"),
            span: Some(word.span),
        })
    }

    /// `E_AMBIGUOUS`: an elevated session is not a command.
    fn elevated_session(&self, span: Span, program: &str) -> Error {
        self.error(
            ErrorCode::Ambiguous,
            "elevated_session",
            span,
            &[("program", program)],
        )
        .with_next_step("give the command itself with the call parameter `privilege: elevated`")
        .with_next_step(
            "give the account with the call parameter `as_user: \"NAME\"` to run as another account",
        )
    }

    /// `nice [-n N] CMD`, `nice -N CMD`, `nice --adjustment=N CMD`: the
    /// translation of `CMD` with the parameter `priority: N` of `run`; the
    /// adjustment is 10 without a flag.
    fn nice_prefix(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        input: Option<&str>,
        options: &RunOptions,
        span: Span,
    ) -> Result<Variants, Error> {
        let mut niceness: i64 = DEFAULT_ADJUSTMENT;
        let mut inner = words;
        while let Some((first, tail)) = inner.split_first() {
            let flag = first.value.raw.as_str();
            if flag == "--" {
                inner = tail;
                break;
            }
            if !flag.starts_with('-') || flag == "-" {
                break;
            }
            if flag == "-n" || flag == "--adjustment" {
                let Some((value, rest)) = tail.split_first() else {
                    return Err(self.flag_without_value(first.span, flag));
                };
                niceness = self.niceness_word(value)?;
                inner = rest;
            } else if let Some(text) = flag.strip_prefix("--adjustment=") {
                niceness = self.niceness_text(text, first.span)?;
                inner = tail;
            } else if let Some(text) = flag.strip_prefix("-n") {
                niceness = self.niceness_text(text, first.span)?;
                inner = tail;
            } else if flag[1..].bytes().all(|byte| byte.is_ascii_digit()) {
                niceness = self.niceness_text(&flag[1..], first.span)?;
                inner = tail;
            } else {
                return Err(self.unsupported_flag(first.span, flag, "nice", "run", "priority"));
            }
        }
        if inner.is_empty() {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "no_translation",
                simple.span,
                &[("command", "nice")],
            ));
        }
        let variants = self.nested_words(simple, inner, input, options)?;
        let priority = named(
            "priority",
            Expr::Int {
                v: niceness,
                span: None,
            },
        );
        self.with_run_argument(variants, priority, span)
    }

    /// `ionice [-c CLASS] [-n LEVEL] CMD`: the translation of `CMD` with the
    /// parameter `io_priority` of `run`. `ionice -c CLASS [-n LEVEL] -p PID`
    /// changes a running process: `renice io_priority: ...` on the process.
    fn ionice_command(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        input: Option<&str>,
        options: &RunOptions,
        span: Span,
    ) -> Result<Variants, Error> {
        let mut class: Option<i64> = None;
        let mut level: Option<i64> = None;
        let mut pid: Option<Bound> = None;
        let mut inner = words;
        while let Some((first, tail)) = inner.split_first() {
            let flag = first.value.raw.as_str();
            if flag == "--" {
                inner = tail;
                break;
            }
            if !flag.starts_with('-') || flag == "-" {
                break;
            }
            let (name, value, rest) = match flag {
                "-c" | "--class" | "-n" | "--classdata" | "-p" | "--pid" => {
                    let Some((value, rest)) = tail.split_first() else {
                        return Err(self.flag_without_value(first.span, flag));
                    };
                    (flag, value, rest)
                }
                "-t" | "--ignore" => {
                    inner = tail;
                    continue;
                }
                other => {
                    return Err(self.unsupported_flag(
                        first.span,
                        other,
                        "ionice",
                        "run",
                        "io_priority",
                    ));
                }
            };
            match name {
                "-c" | "--class" => class = Some(self.small_number(value)?),
                "-n" | "--classdata" => level = Some(self.small_number(value)?),
                _ => pid = Some(self.operand(value)?),
            }
            inner = rest;
        }
        let Some(name) = io_priority_name(class.unwrap_or(2), level) else {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "invalid_value",
                span,
                &[("value", "ionice class")],
            ));
        };
        let priority = named(
            "io_priority",
            Expr::Ident {
                v: name.to_owned(),
                span: None,
            },
        );
        if let Some(pid) = pid {
            let target = self.convert(&pid, Conversion::Int).map_err(|_| {
                self.error(
                    ErrorCode::Uncorrectable,
                    "invalid_number",
                    span,
                    &[("value", "pid")],
                )
            })?;
            let processes = Stage {
                name: "processes".to_owned(),
                args: vec![named("pid", target)],
                span: Some(simple.span),
            };
            let renice = Stage {
                name: "renice".to_owned(),
                args: vec![priority],
                span: Some(simple.span),
            };
            let stages = vec![processes, renice];
            self.record(
                "B36",
                CorrectionClass::Certain,
                span,
                print_pipeline(&pipeline(&stages)),
                "habit",
            );
            return Ok(Variants::one(stages, "effect"));
        }
        if inner.is_empty() {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "no_translation",
                simple.span,
                &[("command", "ionice")],
            ));
        }
        let variants = self.nested_words(simple, inner, input, options)?;
        self.with_run_argument(variants, priority, span)
    }

    /// `exec CMD ARGS`: the program `CMD` replaces the console process, the
    /// command `exec`. The options of the line (`VAR=x exec CMD`) are kept
    /// as `env`.
    fn exec_command(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        _input: Option<&str>,
        options: &RunOptions,
        span: Span,
    ) -> Result<Variants, Error> {
        let Some(head) = words.first() else {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "unsupported_syntax",
                simple.span,
                &[("reason", "`exec` without a command")],
            ));
        };
        if head.value.raw.starts_with('-') {
            return Err(self.unsupported_flag(
                head.span,
                head.value.raw.as_str(),
                "exec",
                "exec",
                "command, cwd, env, inherit_env",
            ));
        }
        if options.timeout.is_some() || options.background {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "options_without_program",
                options.span.unwrap_or(span),
                &[],
            ));
        }
        let translated = self.run_program_with(simple, words, None, options, false)?;
        let translated = self.apply_run_options(translated, options, simple.span)?;
        Ok(translated.map(|mut piece| {
            if let Some(stage) = piece.stages.last_mut()
                && stage.name == "run"
            {
                "exec".clone_into(&mut stage.name);
            }
            piece
        }))
    }

    /// `ulimit` with flags that set a limit: the call `session` with the
    /// parameters of the limits, which apply to every program of the session.
    /// Without a value, or with `-a`, the limits are read: `limits`.
    fn ulimit(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        span: Span,
    ) -> Result<Variants, Error> {
        let mut args: Vec<Arg> = Vec::new();
        let mut index = 0;
        while let Some(flag_word) = words.get(index) {
            let flag = flag_word.value.raw.as_str();
            index += 1;
            match flag {
                "-a" | "--all" | "-S" | "-H" => {}
                "-n" | "-u" | "-c" | "-t" | "-v" | "-s" | "-f" => {
                    let Some(value) = words
                        .get(index)
                        .filter(|next| !next.value.raw.starts_with('-'))
                    else {
                        continue;
                    };
                    index += 1;
                    args.push(self.limit_argument(flag, value)?);
                }
                other => {
                    return Err(self.unsupported_flag(
                        flag_word.span,
                        other,
                        "ulimit",
                        "session",
                        "max_open_files, max_processes, max_file_size, max_stack, max_cpu, max_memory, core_dump",
                    ));
                }
            }
        }
        let stage = Stage {
            name: (if args.is_empty() { "limits" } else { "session" }).to_owned(),
            args,
            span: Some(simple.span),
        };
        self.record(
            "B36",
            CorrectionClass::Certain,
            span,
            super::tree::print_stage(&stage),
            "habit",
        );
        Ok(Variants::one(vec![stage], "other"))
    }

    /// Argument of `session` for the limit `flag` of `ulimit` with the value
    /// in `word`: the units of `ulimit` are seconds for `-t`, kibibytes for
    /// `-v`, `-s` and `-f`, and a count for `-n` and `-u`; `-c` has a
    /// translation only for 0.
    fn limit_argument(&self, flag: &str, word: &Located<Word>) -> Result<Arg, Error> {
        let invalid = |value: &str| {
            self.error(
                ErrorCode::Uncorrectable,
                "invalid_number",
                word.span,
                &[("value", value)],
            )
        };
        let text = word.value.literal().unwrap_or_default();
        let number: u64 = text.parse().map_err(|_| invalid(&text))?;
        let kibibytes = |number: u64| {
            number
                .checked_mul(KIBIBYTE)
                .map(|v| Expr::Size { v, span: None })
                .ok_or_else(|| invalid(&text))
        };
        let count = |number: u64| {
            i64::try_from(number)
                .map(|v| Expr::Int { v, span: None })
                .map_err(|_| invalid(&text))
        };
        Ok(match flag {
            "-n" => named("max_open_files", count(number)?),
            "-u" => named("max_processes", count(number)?),
            "-t" => named(
                "max_cpu",
                Expr::Dur {
                    v: number.checked_mul(1000).ok_or_else(|| invalid(&text))?,
                    span: None,
                },
            ),
            "-v" => named("max_memory", kibibytes(number)?),
            "-s" => named("max_stack", kibibytes(number)?),
            "-f" => named("max_file_size", kibibytes(number)?),
            _ if number == 0 => named(
                "core_dump",
                Expr::Bool {
                    v: false,
                    span: None,
                },
            ),
            _ => return Err(invalid(&text)),
        })
    }

    /// Adds `argument` to the `run` of the translation of a prefix command
    /// such as `nice`; any other translation cannot take it.
    fn with_run_argument(
        &self,
        variants: Variants,
        argument: Arg,
        span: Span,
    ) -> Result<Variants, Error> {
        let is_run = variants
            .primary()
            .stages
            .last()
            .is_some_and(|stage| stage.name == "run");
        if !is_run {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "options_without_program",
                span,
                &[],
            ));
        }
        let variants = variants.map(|mut piece| {
            if let Some(stage) = piece.stages.last_mut() {
                append_args(stage, vec![argument.clone()]);
            }
            piece
        });
        self.record(
            "B30",
            CorrectionClass::Certain,
            span,
            piece_text(variants.primary()),
            "habit",
        );
        Ok(variants)
    }

    /// Niceness written in `word`.
    fn niceness_word(&self, word: &Located<Word>) -> Result<i64, Error> {
        let text = word.value.literal().unwrap_or_default();
        self.niceness_text(&text, word.span)
    }

    /// Niceness from -20 to 19 written in `text`.
    fn niceness_text(&self, text: &str, span: Span) -> Result<i64, Error> {
        text.parse::<i64>()
            .ok()
            .filter(|niceness| (-20..=19).contains(niceness))
            .ok_or_else(|| {
                self.error(
                    ErrorCode::Uncorrectable,
                    "invalid_value",
                    span,
                    &[("value", text)],
                )
            })
    }

    /// Small non-negative number written in `word`.
    fn small_number(&self, word: &Located<Word>) -> Result<i64, Error> {
        let text = word.value.literal().unwrap_or_default();
        text.parse::<i64>()
            .ok()
            .filter(|number| (0..=7).contains(number))
            .ok_or_else(|| {
                self.error(
                    ErrorCode::Uncorrectable,
                    "invalid_number",
                    word.span,
                    &[("value", text.as_str())],
                )
            })
    }

    /// `E_UNCORRECTABLE`: a flag of `command` that its translation into
    /// `target` does not have; `params` lists the parameters of the target.
    fn unsupported_flag(
        &self,
        span: Span,
        flag: &str,
        command: &str,
        target: &str,
        params: &str,
    ) -> Error {
        self.error(
            ErrorCode::Uncorrectable,
            "flag_without_equivalent",
            span,
            &[
                ("flag", flag),
                ("command", command),
                ("target", target),
                ("params", params),
            ],
        )
    }

    /// `E_UNCORRECTABLE`: a flag that needs a value has none.
    fn flag_without_value(&self, span: Span, flag: &str) -> Error {
        self.error(
            ErrorCode::Uncorrectable,
            "flag_without_value",
            span,
            &[("flag", flag)],
        )
    }

    /// `E_UNCORRECTABLE`: a flag of an elevating program that Nurt cannot
    /// keep.
    fn elevated_option(&self, span: Span, flag: &str) -> Error {
        self.error(
            ErrorCode::Uncorrectable,
            "elevated_option",
            span,
            &[("flag", flag)],
        )
    }

    /// Adds run options to the translated program; they apply only to
    /// `run`.
    fn apply_run_options(
        &self,
        variants: Variants,
        options: &RunOptions,
        span: Span,
    ) -> Result<Variants, Error> {
        if options.is_empty() {
            return Ok(variants);
        }
        let last_stage = variants.primary().stages.last();
        let is_run = last_stage.is_some_and(|stage| stage.name == "run");
        let only_timeout = options.timeout.is_some()
            && options.env.is_empty()
            && !options.background
            && !options.merge_stderr
            && !options.quiet
            && options.stderr_file.is_none()
            && options.descriptors.is_empty();
        let accepts_timeout = last_stage.is_some_and(|stage| {
            self.table
                .params
                .get(&stage.name)
                .is_some_and(|params| params.iter().any(|param| param == "timeout"))
        });
        if !is_run && !(only_timeout && accepts_timeout) {
            let problem = if options.background {
                "background_change"
            } else {
                "options_without_program"
            };
            return Err(self.error(
                ErrorCode::Uncorrectable,
                problem,
                options.span.unwrap_or(span),
                &[],
            ));
        }
        let args = self.run_args(options);
        let variants = variants.map(|mut piece| {
            if let Some(stage) = piece.stages.last_mut() {
                append_args(stage, args.clone());
            }
            piece
        });
        let text = piece_text(variants.primary());
        if !options.env.is_empty() {
            self.record(
                "B31",
                CorrectionClass::Certain,
                options.span.unwrap_or(span),
                text.clone(),
                "habit",
            );
        }
        if options.background {
            self.record(
                "B29",
                CorrectionClass::Certain,
                options.span.unwrap_or(span),
                text,
                "habit",
            );
        }
        Ok(variants)
    }

    /// The map `{NAME: value, …}` of the variables of a call.
    fn env_map(&self, variables: &[(String, Bound)]) -> Expr {
        let entries = variables
            .iter()
            .filter_map(|(name, value)| {
                self.convert(value, Conversion::Text)
                    .ok()
                    .map(|v| MapEntry {
                        k: name.clone(),
                        v,
                        span: None,
                    })
            })
            .collect();
        Expr::Map {
            entries,
            span: None,
        }
    }

    fn run_args(&self, options: &RunOptions) -> Vec<Arg> {
        let mut args = Vec::new();
        if !options.env.is_empty() {
            args.push(named("env", self.env_map(&options.env)));
        }
        if let Some(timeout) = &options.timeout
            && let Ok(value) = self.convert(timeout, Conversion::Duration)
        {
            args.push(named("timeout", value));
        }
        if options.background {
            args.push(named(
                "background",
                Expr::Bool {
                    v: true,
                    span: None,
                },
            ));
        }
        if options.merge_stderr {
            args.push(named(
                "merge_stderr",
                Expr::Bool {
                    v: true,
                    span: None,
                },
            ));
        }
        if let Some((target, mode)) = &options.stderr_file
            && let Ok(path) = self.convert(target, Conversion::Path)
        {
            args.push(named("stderr", path));
            args.push(named(
                "mode",
                Expr::Ident {
                    v: (*mode).to_owned(),
                    span: None,
                },
            ));
        }
        if !options.descriptors.is_empty() {
            let entries = options
                .descriptors
                .iter()
                .map(|(number, operator, path)| MapEntry {
                    k: number.to_string(),
                    v: Expr::Text {
                        v: format!("{operator}{path}"),
                        span: None,
                    },
                    span: None,
                })
                .collect();
            args.push(named(
                "fds",
                Expr::Map {
                    entries,
                    span: None,
                },
            ));
        }
        if options.quiet {
            args.push(named(
                "show",
                Expr::Ident {
                    v: "none".to_owned(),
                    span: None,
                },
            ));
        }
        args
    }

    /// Translates a program that is not in the table into `run`; the
    /// working directory comes only from `cd` in the same line.
    pub(crate) fn run_program(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        cwd: Option<String>,
    ) -> Result<Variants, Error> {
        self.run_program_with(simple, words, cwd, &RunOptions::default(), false)
    }

    /// The program of a command that receives the paths of entries, which
    /// are given in full: without a `cd` in the line it runs where the call
    /// runs, and the paths do not depend on that directory.
    pub(crate) fn run_program_in_place(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
    ) -> Result<Variants, Error> {
        self.run_program_with(simple, words, None, &RunOptions::default(), true)
    }

    /// Like [`Session::run_program`]; the options of the program (`env`,
    /// `timeout`, …) are part of the fixes of the missing directory, as they
    /// are part of the translation that has one.
    fn run_program_with(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        cwd: Option<String>,
        options: &RunOptions,
        in_place: bool,
    ) -> Result<Variants, Error> {
        let program_line = self.bare_programs.get();
        let rule = if program_line {
            PROGRAM_LINE_RULE
        } else {
            "B38"
        };
        self.run_program_as(simple, words, cwd, options, program_line || in_place, rule)
    }

    /// Builds the `run` of the words as written. `bare` allows a program
    /// without a directory (it runs where the call runs); `rule` is the rule
    /// that is reported for the translation.
    fn run_program_as(
        &self,
        simple: &Simple,
        words: &[Located<Word>],
        cwd: Option<String>,
        options: &RunOptions,
        bare: bool,
        rule: &str,
    ) -> Result<Variants, Error> {
        self.reject_glob(words)?;
        let mut items = Vec::new();
        for word in words {
            items.push(match self.operand(word)? {
                Bound::Node(Expr::Ref(reference)) => Expr::Spread {
                    x: Box::new(Expr::Ref(reference)),
                    span: Some(word.span),
                },
                bound => self.convert(&bound, Conversion::Text)?,
            });
        }
        let command = Expr::List { items, span: None };
        let cwd = cwd.or_else(|| self.cwd.borrow().clone());
        let mut args = vec![positional(command.clone())];
        match cwd {
            Some(directory) => args.push(named(
                "cwd",
                Expr::Text {
                    v: directory,
                    span: None,
                },
            )),
            None if bare => {}
            None => return Err(self.missing_directory(simple, command, words, options)),
        }
        let stage = Stage {
            name: "run".to_owned(),
            args,
            span: Some(simple.span),
        };
        self.record(
            rule,
            CorrectionClass::Certain,
            simple.span,
            super::tree::print_stage(&stage),
            "habit",
        );
        Ok(Variants::one(vec![stage], "exec"))
    }

    fn missing_directory(
        &self,
        simple: &Simple,
        command: Expr,
        words: &[Located<Word>],
        options: &RunOptions,
    ) -> Error {
        let mut error = self.error(
            ErrorCode::Uncorrectable,
            "working_directory",
            simple.span,
            &[],
        );
        for candidate in self.directory_candidates(words) {
            let mut args = vec![
                positional(command.clone()),
                named(
                    "cwd",
                    Expr::Text {
                        v: candidate,
                        span: None,
                    },
                ),
            ];
            args.extend(self.run_args(options));
            let stage = Stage {
                name: "run".to_owned(),
                args,
                span: None,
            };
            error = error.with_fix(super::tree::print_stage(&stage));
        }
        error
    }

    /// Candidates of a working directory taken only from explicit data:
    /// the call parameter `base` and the directories of absolute paths in
    /// the command.
    pub(crate) fn directory_candidates(&self, words: &[Located<Word>]) -> Vec<String> {
        let mut candidates: Vec<String> = self
            .context
            .base
            .map(trim_trailing_slash)
            .into_iter()
            .collect();
        for word in words {
            let Some(text) = word.value.literal() else {
                continue;
            };
            if !is_absolute(&text) {
                continue;
            }
            let trimmed = trim_trailing_slash(&text);
            let parent = match trimmed.rfind('/') {
                Some(0) => "/".to_owned(),
                Some(index) => trimmed[..index].to_owned(),
                None => continue,
            };
            if !candidates.contains(&parent) {
                candidates.push(parent);
            }
        }
        candidates.truncate(MAX_ALTERNATIVES);
        candidates
    }

    /// Rejects unquoted shell patterns, which the shell expands before the
    /// command runs.
    pub(crate) fn reject_glob(&self, words: &[Located<Word>]) -> Result<(), Error> {
        match words.iter().find(|word| is_glob(&word.value)) {
            Some(word) => Err(self.pattern_error(word)),
            None => Ok(()),
        }
    }

    pub(crate) fn pattern_error(&self, word: &Located<Word>) -> Error {
        self.error(
            ErrorCode::Uncorrectable,
            "unsupported_pattern",
            word.span,
            &[("pattern", &word.value.raw)],
        )
    }

    /// Binds an operand word: literal text, a `let` reference for `$NAME`,
    /// or a named result for `$(…)`. Empty quotes around a single expansion
    /// (`"$NAME"`) do not change it.
    pub(crate) fn operand(&self, word: &Located<Word>) -> Result<Bound, Error> {
        if let Some(text) = word.value.literal() {
            return Ok(Bound::Word {
                text,
                span: word.span,
                bare: word.value.is_bare(),
            });
        }
        let parts: Vec<&WordPart> = word
            .value
            .parts
            .iter()
            .filter(|part| !matches!(part, WordPart::Literal { text, .. } if text.is_empty()))
            .collect();
        match parts.as_slice() {
            [WordPart::Variable { name, .. }] if is_plain_name(name) => self.variable(name, word),
            [
                WordPart::Substitution {
                    body,
                    arithmetic: false,
                    ..
                },
            ] => produce::substitution(self, body, word),
            _ if is_value_word(&word.value) && self.names_known(&word.value) => {
                self.value_word(word).map(Bound::Node)
            }
            _ => Err(self.expansion_error(word)),
        }
    }

    pub(crate) fn variable(&self, name: &str, word: &Located<Word>) -> Result<Bound, Error> {
        let lower = name.to_ascii_lowercase();
        if self.is_named(&lower) {
            let reference = Ref {
                name: lower.clone(),
                fields: Vec::new(),
                span: Some(word.span),
            };
            self.record(
                "B25",
                CorrectionClass::Certain,
                word.span,
                format!("@{lower}"),
                "ref",
            );
            return Ok(Bound::Node(Expr::Ref(reference)));
        }
        if let Some(expr) = self.special_variable(name, word.span) {
            return Ok(Bound::Node(expr));
        }
        Err(self.unknown_variable(name, word.span, "unknown_variable"))
    }

    /// Error for a variable that is not substituted; a variable of the host
    /// (`$HOME`, `$PWD`) points to `host` or `base`.
    pub(crate) fn unknown_variable(&self, name: &str, span: Span, problem: &str) -> Error {
        let base_name = name.split('[').next().unwrap_or(name);
        match self.table.value_str("host_variables", base_name) {
            Some(hint) => self.error(
                ErrorCode::Uncorrectable,
                "host_variable",
                span,
                &[("name", name), ("hint", hint)],
            ),
            None => {
                let lower = name.to_ascii_lowercase();
                self.error(
                    ErrorCode::Uncorrectable,
                    problem,
                    span,
                    &[("name", name), ("lower", &lower)],
                )
            }
        }
    }

    fn expansion_error(&self, word: &Located<Word>) -> Error {
        let variable = word.value.parts.iter().find_map(|part| match part {
            WordPart::Variable { name, .. } => Some(name.clone()),
            _ => None,
        });
        let in_text = word.value.parts.len() > 1
            && word.value.parts.iter().any(|part| {
                matches!(
                    part,
                    WordPart::Substitution {
                        arithmetic: false,
                        ..
                    }
                )
            });
        match variable {
            Some(name) => self.unknown_variable(&name, word.span, "variable_in_text"),
            None if in_text => self.error(
                ErrorCode::Uncorrectable,
                "command_substitution_in_text",
                word.span,
                &[],
            ),
            None => self.error(
                ErrorCode::Uncorrectable,
                "command_substitution",
                word.span,
                &[],
            ),
        }
    }

    /// Resolves a path word: absolute paths are kept, relative paths are
    /// joined to the directory of `cd` in the same line or to the call
    /// parameter `base`; without either they are an error.
    fn path(&self, text: &str, span: Span, bare: bool) -> Result<Expr, Error> {
        if is_absolute(text) {
            let value = trim_trailing_slash(text);
            if bare {
                self.record(
                    "L21",
                    CorrectionClass::Certain,
                    span,
                    super::tree::print_text(&value),
                    "path",
                );
            }
            return Ok(Expr::Text {
                v: value,
                span: Some(span),
            });
        }
        if bare && (text == "~" || text.starts_with("~/")) {
            return Ok(Expr::Text {
                v: trim_trailing_slash(text),
                span: Some(span),
            });
        }
        if let Some(directory) = self.cwd.borrow().as_deref() {
            return Ok(Expr::Text {
                v: join_path(directory, text),
                span: Some(span),
            });
        }
        if let Some(base) = self.context.base {
            let value = join_path(&trim_trailing_slash(base), text);
            self.record(
                "L23",
                CorrectionClass::Certain,
                span,
                super::tree::print_text(&value),
                "path",
            );
            return Ok(Expr::Text {
                v: value,
                span: Some(span),
            });
        }
        Err(self.error(
            ErrorCode::PathRelative,
            "relative_path",
            span,
            &[("path", text)],
        ))
    }

    /// Runs `f` with a working directory set for the resolution of
    /// relative operands, restoring the previous one afterwards.
    pub(crate) fn with_directory<T>(&self, directory: Option<String>, f: impl FnOnce() -> T) -> T {
        let previous = self.cwd.replace(directory);
        let result = f();
        *self.cwd.borrow_mut() = previous;
        result
    }

    /// Whether the command being translated is the head of a pipeline with
    /// further commands.
    pub(crate) fn followed(&self) -> bool {
        self.followed.get()
    }

    pub(crate) fn directory(&self) -> Option<String> {
        self.cwd.borrow().clone()
    }

    /// Records a named result for a command substitution and returns its
    /// name.
    pub(crate) fn bind_let(&self, pipeline: Pipeline) -> String {
        let mut log = self.log.borrow_mut();
        let mut name = "x".to_owned();
        let mut suffix = 1;
        while self.context.lets.contains(&name) || log.lets.iter().any(|known| known.name == name) {
            suffix += 1;
            name = format!("x{suffix}");
        }
        log.lets.push(Let {
            name: name.clone(),
            value: pipeline,
            span: None,
        });
        name
    }

    /// Records the named result of `NAME=$(CMD)` and returns its text.
    pub(crate) fn bind_named_let(&self, name: &str, pipeline: Pipeline) -> String {
        let value = Let {
            name: name.to_owned(),
            value: pipeline,
            span: None,
        };
        let text = print_program(vec![Statement::Let(value.clone())]);
        let mut log = self.log.borrow_mut();
        log.lets.push(value);
        log.named.push(name.to_owned());
        text
    }

    /// Whether `name` is a result of the call or of an assignment before.
    pub(crate) fn is_named(&self, name: &str) -> bool {
        self.context.lets.iter().any(|known| known == name)
            || self.log.borrow().named.iter().any(|known| known == name)
    }

    pub(crate) fn record(
        &self,
        rule: &str,
        class: CorrectionClass,
        span: Span,
        to: String,
        kind: &'static str,
    ) {
        let mut log = self.log.borrow_mut();
        if log
            .corrections
            .iter()
            .any(|known| known.rule == rule && known.span == span)
        {
            return;
        }
        log.corrections.push(Pending {
            rule: rule.to_owned(),
            class,
            span,
            to,
            kind,
        });
    }

    pub(crate) fn assume(&self, rule: &str, key: &str) {
        let Some(text) = self.table.assumption(key) else {
            return;
        };
        let mut log = self.log.borrow_mut();
        if !log
            .assumptions
            .iter()
            .any(|known| known.rule == rule && known.text == text)
        {
            log.assumptions.push(Assumption {
                rule: rule.to_owned(),
                text: text.to_owned(),
            });
        }
    }

    /// Text of the source between the positions of a span.
    pub(crate) fn source(&self, span: Span) -> String {
        let mut text = String::new();
        for line in span.line..=span.end_line {
            let Some(chars) = self.lines.get(line as usize - 1) else {
                break;
            };
            let start = if line == span.line {
                span.column as usize - 1
            } else {
                0
            };
            let end = if line == span.end_line {
                span.end_column as usize - 1
            } else {
                chars.len()
            };
            text.extend(chars.iter().take(end.min(chars.len())).skip(start));
            if line != span.end_line {
                text.push('\n');
            }
        }
        text
    }

    /// Builds an error from the message table.
    pub(crate) fn error(
        &self,
        code: ErrorCode,
        problem: &str,
        span: Span,
        vars: &[(&str, &str)],
    ) -> Error {
        let message = self.table.message(problem);
        let mut text = message.map_or_else(|| problem.replace('_', " "), |m| m.message.clone());
        for (name, value) in vars {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        let length = if span.line == span.end_line {
            span.end_column.saturating_sub(span.column)
        } else {
            0
        };
        let error = Error::new(code, text)
            .with_stage(ErrorStage::Parse)
            .with_at(At::new(span.line, span.column, length))
            .with_found(self.source(span))
            .with_problem(problem);
        match message.and_then(|m| m.help.as_deref()) {
            Some(help) => error.with_help(help),
            None => error,
        }
    }

    /// The error of a construct that has no translation. The error names the
    /// construct and the forms of Nurt that replace it; it never offers a
    /// shell as the way to run the text unchanged.
    pub(crate) fn loop_error(&self, span: Span, keyword: &str) -> Error {
        self.error(
            ErrorCode::Uncorrectable,
            "loop",
            span,
            &[("keyword", keyword)],
        )
    }

    fn alternative_branch(&self, steps: &[Step<'_>], index: usize) -> Error {
        let span = steps.get(index).map_or(
            Span {
                line: 1,
                column: 1,
                end_line: 1,
                end_column: 1,
            },
            |step| step.pipe.span,
        );
        let mut error = self.error(ErrorCode::Uncorrectable, "alternative_branch", span, &[]);
        let quiet = Session::new(self.table, self.context, "");
        let left = Session {
            lines: self.lines.clone(),
            ..quiet
        };
        if let Ok(statements) = left.statements(steps.get(..index).unwrap_or_default()) {
            for (variants, _) in statements {
                error = error.with_fix(left.program_text(&variants));
            }
        }
        let right = Session {
            lines: self.lines.clone(),
            ..Session::new(self.table, self.context, "")
        };
        let mut tail: Vec<Step<'_>> = steps.get(index..).unwrap_or_default().to_vec();
        if let Some(head) = tail.first_mut() {
            head.link = Link::First;
        }
        if let Ok(statements) = right.statements(&tail) {
            for (variants, _) in statements {
                error = error.with_next_step(right.program_text(&variants));
            }
        }
        error
    }

    /// Program text of the primary interpretation with the named results it
    /// uses.
    pub(crate) fn program_text(&self, variants: &Variants) -> String {
        let mut statements: Vec<Statement> = self
            .log
            .borrow()
            .lets
            .iter()
            .cloned()
            .map(Statement::Let)
            .collect();
        statements.push(Statement::Pipeline(pipeline(&variants.primary().stages)));
        print_program(statements)
    }

    fn finish_live(&self, statements: Vec<(Variants, Span)>) -> Result<Translation, Error> {
        if statements.len() > 1 {
            return Err(self.several_programs(&statements));
        }
        let Some((variants, _)) = statements.into_iter().next() else {
            return self.results_only();
        };
        let effect = self.has_effect(variants.primary());
        let probable = self
            .log
            .borrow()
            .corrections
            .iter()
            .any(|c| c.class == CorrectionClass::Probable);
        if probable && effect {
            return Err(self.ambiguous(&variants));
        }
        Ok(self.translation(vec![variants]))
    }

    fn finish_script(&self, statements: Vec<(Variants, Span)>) -> Result<Translation, Error> {
        if statements.is_empty() {
            return self.results_only();
        }
        Ok(self.translation(
            statements
                .into_iter()
                .map(|(variants, _)| variants)
                .collect(),
        ))
    }

    /// Translation of a line that only names results; without them the line
    /// has no program.
    fn results_only(&self) -> Result<Translation, Error> {
        if self.log.borrow().lets.is_empty() && !self.strict_only.get() {
            return Err(self.error(
                ErrorCode::Uncorrectable,
                "current_directory",
                first_span(&self.lines),
                &[],
            ));
        }
        Ok(self.translation(Vec::new()))
    }

    fn several_programs(&self, statements: &[(Variants, Span)]) -> Error {
        let effects: Vec<String> = statements
            .iter()
            .flat_map(|(variants, _)| variants.primary().stages.iter())
            .filter(|stage| self.table.has_effect(&stage.name))
            .map(|stage| stage.name.clone())
            .collect();
        let span = statements
            .iter()
            .map(|(_, span)| *span)
            .reduce(syntax::join)
            .unwrap_or_else(|| first_span(&self.lines));
        let (code, problem) = if effects.is_empty() {
            (ErrorCode::Uncorrectable, "several_programs")
        } else {
            (ErrorCode::OneEffect, "one_effect")
        };
        let names = effects.join(", ");
        let mut error = self.error(code, problem, span, &[("stages", &names)]);
        let programs: Vec<String> = statements
            .iter()
            .map(|(variants, _)| self.program_text(variants))
            .collect();
        if code == ErrorCode::OneEffect {
            error = error.with_candidate(Candidate {
                rank: 1,
                reference: None,
                program: steps_text(&programs),
                why: None,
            });
        }
        for program in programs {
            error = error.with_next_step(program);
        }
        error
    }

    fn ambiguous(&self, variants: &Variants) -> Error {
        let span = self
            .log
            .borrow()
            .corrections
            .iter()
            .find(|c| c.class == CorrectionClass::Probable)
            .map_or_else(|| first_span(&self.lines), |c| c.span);
        let mut error = self.error(ErrorCode::Ambiguous, "probable_change", span, &[]);
        for (rank, piece) in variants.0.iter().take(MAX_ALTERNATIVES).enumerate() {
            let text = self.program_text(&Variants(vec![piece.clone()]));
            error = error.with_candidate(Candidate {
                rank: u32::try_from(rank + 1).unwrap_or(u32::MAX),
                reference: None,
                program: text,
                why: piece
                    .why
                    .as_deref()
                    .and_then(|key| self.table.assumption(key))
                    .map(str::to_owned),
            });
        }
        error
    }

    /// Builds the translation: the primary program, at most three distinct
    /// alternatives and the corrections ordered by their position.
    fn translation(&self, statements: Vec<Variants>) -> Translation {
        let log = self.log.borrow();
        let lets: Vec<Statement> = log.lets.iter().cloned().map(Statement::Let).collect();
        let build = |index: usize| -> AstDocument {
            let mut all = lets.clone();
            for variants in &statements {
                let piece = variants.0.get(index).unwrap_or_else(|| variants.primary());
                all.push(Statement::Pipeline(pipeline(&piece.stages)));
            }
            document(all)
        };
        let tree = build(0);
        let mut texts = vec![print_document(&tree)];
        let mut alternatives = Vec::new();
        for index in 1..=MAX_ALTERNATIVES {
            if statements.iter().all(|variants| variants.0.len() <= index) {
                break;
            }
            let alternative = build(index);
            let text = print_document(&alternative);
            if !texts.contains(&text) {
                texts.push(text);
                alternatives.push(alternative);
            }
        }
        let alternative_texts = texts.split_off(1);
        let mut pending: Vec<&Pending> = log.corrections.iter().collect();
        pending.sort_by_key(|item| (item.span.line, item.span.column));
        let rules = pending
            .into_iter()
            .enumerate()
            .filter_map(|(index, item)| self.correction(index, item, &alternative_texts))
            .collect();
        Translation {
            tree,
            rules,
            assumptions: log.assumptions.clone(),
            alternatives,
        }
    }

    fn correction(
        &self,
        index: usize,
        pending: &Pending,
        alternatives: &[String],
    ) -> Option<Correction> {
        let span = pending.span;
        let length =
            (span.line == span.end_line).then(|| span.end_column.saturating_sub(span.column));
        let written = report::Correction {
            id: format!("C{}", index + 1),
            rule: pending.rule.clone(),
            class: pending.class,
            at: Some(TextPosition {
                line: span.line,
                column: span.column,
                length,
            }),
            from: self.source(span),
            to: pending.to.clone(),
            kind: Some(pending.kind.to_owned()),
            alternatives: if pending.class == CorrectionClass::Probable {
                alternatives.to_vec()
            } else {
                Vec::new()
            },
        };
        Correction::try_from(written).ok()
    }

    /// Builds the translation of a program of constructs written as text:
    /// the corrections of the session and of the translated parts, and the
    /// tree read back from the text, so that the result always parses.
    pub(crate) fn construct_translation(
        &self,
        text: String,
        parts: Vec<Correction>,
        assumptions: Vec<Assumption>,
    ) -> Result<Translation, Error> {
        let tree = nurt_syntax::parse::parse(
            &text,
            nurt_syntax::parse::Variant::A,
            &nurt_syntax::parse::ParseOptions::default(),
        )
        .map_err(|error| {
            Error::new(
                ErrorCode::InternalCorrection,
                format!("the translated program does not parse: {error}\n{text}"),
            )
        })?;
        let log = self.log.borrow();
        let mut pending: Vec<&Pending> = log.corrections.iter().collect();
        pending.sort_by_key(|item| (item.span.line, item.span.column));
        let mut rules: Vec<Correction> = pending
            .into_iter()
            .enumerate()
            .filter_map(|(index, item)| self.correction(index, item, &[]))
            .collect();
        rules.extend(parts);
        for (index, rule) in rules.iter_mut().enumerate() {
            rule.id = format!("C{}", index + 1);
        }
        let mut all = log.assumptions.clone();
        all.extend(assumptions);
        Ok(Translation {
            tree,
            rules,
            assumptions: all,
            alternatives: Vec::new(),
        })
    }

    pub(crate) fn has_effect(&self, piece: &Piece) -> bool {
        piece
            .stages
            .iter()
            .any(|stage| self.table.has_effect(&stage.name))
    }

    pub(crate) fn redirect_kind(op: RedirectOp) -> Option<&'static str> {
        match op {
            RedirectOp::Out | RedirectOp::Clobber | RedirectOp::OutErr => Some("overwrite"),
            RedirectOp::Append | RedirectOp::AppendOutErr => Some("append"),
            _ => None,
        }
    }
}

impl Convert for Session<'_> {
    type Error = Error;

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
                if super::tree::is_identifier(&lower) {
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

    fn missing(&self, slot: &str) -> Error {
        self.error(
            ErrorCode::Uncorrectable,
            "missing_operand",
            first_span(&self.lines),
            &[("slot", slot)],
        )
    }
}

fn first_span(lines: &[Vec<char>]) -> Span {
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
const MAX_DURATION_MILLIS: f64 = 1e15;

/// The programs as the steps of one `steps` block.
fn steps_text(programs: &[String]) -> String {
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

fn compound<'s>(steps: &[Step<'s>]) -> Option<(Span, &'s str)> {
    steps.iter().find_map(|step| {
        step.pipe.commands.iter().find_map(|command| match command {
            Command::Compound { span, keyword } => Some((*span, keyword.as_str())),
            Command::Simple(_) => None,
        })
    })
}

fn single_simple(pipe: &Pipe) -> Option<&Simple> {
    match pipe.commands.as_slice() {
        [Command::Simple(simple)] if !pipe.negated => Some(simple),
        _ => None,
    }
}

fn is_lookup(words: &[Located<Word>]) -> bool {
    words
        .first()
        .is_some_and(|word| word.value.raw == "command")
        && words.get(1).is_some_and(|word| word.value.raw == "-v")
}

fn join_steps(a: Step<'_>, b: Step<'_>) -> Span {
    syntax::join(a.pipe.span, b.pipe.span)
}

/// Whether the word is an unquoted shell pattern without expansions.
pub(crate) fn is_glob(word: &Word) -> bool {
    word.has_unquoted_glob() && !word.has_expansion()
}

pub(crate) fn is_absolute(text: &str) -> bool {
    let bytes = text.as_bytes();
    text.starts_with('/')
        || matches!(bytes, [letter, b':', b'/' | b'\\', ..] if letter.is_ascii_alphabetic())
}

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
enum Descriptor {
    /// A number, `3`.
    Number(u32),
    /// An end of a coprocess, `"${COPROC[1]}"`: the name and `0` (reads
    /// its output) or `1` (writes its input).
    Coproc(String, u32),
}

fn descriptor_target(word: &Word) -> Option<Descriptor> {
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
fn socket_of(number: u32, target: &str) -> Option<Socket> {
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
fn unescape_text(text: &str) -> String {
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

fn plain_text(text: &str) -> Expr {
    Expr::Text {
        v: text.to_owned(),
        span: None,
    }
}

/// Kind of the piece of a program that was started with `run`.
const EXEC_KIND: &str = "exec";
/// Kind of the pieces that produce lines of text.
const LINE_KIND: &str = "line";
/// Kind of the pieces that produce the text of a file.
const CONTENT_KIND: &str = "content";

/// The `run` at the start of a piece reads the standard input from the
/// records or the program before it.
fn read_stdin(mut piece: Piece) -> Piece {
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
fn read_lines(mut piece: Piece) -> Piece {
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
fn program_words(stage: &Stage) -> Option<Vec<String>> {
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
fn line_word(word: &str) -> Option<String> {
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
fn fold_programs(mut piece: Piece) -> Piece {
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
            if super::tree::print_stage(&written).len() < super::tree::print_stage(&listed).len() {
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

pub(crate) fn piece_text(piece: &Piece) -> String {
    print_pipeline(&pipeline(&piece.stages))
}

/// Whether a word is a job specification of the shell, such as `%1`.
fn names_job(word: &Located<Word>) -> bool {
    word.value
        .literal()
        .is_some_and(|text| text.starts_with('%'))
}

/// A stage without a position in the text.
fn plain_stage(name: &str, args: Vec<Arg>) -> Stage {
    Stage {
        name: name.to_owned(),
        args,
        span: None,
    }
}

fn jobs_stage(args: Vec<Arg>) -> Stage {
    plain_stage("jobs", args)
}

fn ident(word: &str) -> Expr {
    Expr::Ident {
        v: word.to_owned(),
        span: None,
    }
}

/// The longest time `jobs` waits in one call, as one hour.
fn hour() -> Expr {
    Expr::Dur {
        v: 3_600_000,
        span: None,
    }
}

pub(crate) fn named(name: &str, value: Expr) -> Arg {
    Arg {
        name: Some(name.to_owned()),
        value,
        span: None,
    }
}

pub(crate) fn positional(value: Expr) -> Arg {
    let span = super::template::expr_span(&value);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_accept_fractions_and_units() {
        assert_eq!(parse_duration("300"), Some(300_000));
        assert_eq!(parse_duration("1.5m"), Some(90_000));
        assert_eq!(parse_duration("2h"), Some(7_200_000));
        assert_eq!(parse_duration("1d"), Some(86_400_000));
        assert_eq!(parse_duration("5x"), None);
        assert_eq!(parse_duration("s"), None);
        assert_eq!(parse_duration("-1"), None);
    }

    #[test]
    fn durations_reject_malformed_and_huge_values() {
        assert_eq!(parse_duration("0"), Some(0));
        assert_eq!(parse_duration("0.0004"), Some(0));
        assert_eq!(parse_duration(""), None);
        assert_eq!(parse_duration("5ą"), None);
        assert_eq!(parse_duration("1e3"), None);
        assert_eq!(parse_duration("1.5.2"), None);
        assert_eq!(parse_duration("99999999999999999999"), None);
    }

    fn text(v: &str) -> Expr {
        Expr::Text {
            v: v.to_owned(),
            span: None,
        }
    }

    fn piece(name: &str) -> Piece {
        Piece {
            stages: vec![Stage {
                name: name.to_owned(),
                args: vec![positional(text("x"))],
                span: None,
            }],
            kind: EXEC_KIND.to_owned(),
            why: None,
        }
    }

    #[test]
    fn a_program_after_a_program_reads_standard_input() {
        let read = read_lines(piece("run"));
        assert_eq!(read.stages.len(), 1);
        assert!(
            read.stages[0]
                .args
                .iter()
                .any(|arg| arg.name.as_deref() == Some("input"))
        );
    }

    #[test]
    fn a_command_of_nurt_after_a_program_reads_its_lines() {
        let read = read_lines(piece("filter"));
        let names: Vec<&str> = read
            .stages
            .iter()
            .map(|stage| stage.name.as_str())
            .collect();
        assert_eq!(names, ["lines", "filter"]);
    }

    #[test]
    fn a_command_of_nurt_after_lines_is_left_as_it_is() {
        let read = read_stdin(piece("filter"));
        assert_eq!(read.stages.len(), 1);
        assert_eq!(read.stages[0].args.len(), 1);
    }

    #[test]
    fn named_arguments_are_not_duplicated() {
        let mut stage = Stage {
            name: "run".to_owned(),
            args: vec![named("cwd", text("/a"))],
            span: None,
        };
        append_args(
            &mut stage,
            vec![
                named("cwd", text("/b")),
                named("env", text("x")),
                positional(text("y")),
            ],
        );
        let names: Vec<Option<&str>> = stage.args.iter().map(|arg| arg.name.as_deref()).collect();
        assert_eq!(names, [Some("cwd"), Some("env"), None]);
        assert_eq!(stage.args[0].value, text("/a"));
    }

    fn program(words: &[&str], later: bool) -> Stage {
        let mut args = vec![positional(Expr::List {
            items: words.iter().map(|word| text(word)).collect(),
            span: None,
        })];
        if later {
            args.push(named(
                "input",
                Expr::Ident {
                    v: "stdin".to_owned(),
                    span: None,
                },
            ));
        }
        Stage {
            name: "run".to_owned(),
            args,
            span: None,
        }
    }

    fn chain(programs: &[&[&str]]) -> Piece {
        Piece {
            stages: programs
                .iter()
                .enumerate()
                .map(|(index, words)| program(words, index > 0))
                .collect(),
            kind: EXEC_KIND.to_owned(),
            why: None,
        }
    }

    fn written(piece: &Piece) -> String {
        super::super::tree::print_stage(&piece.stages[0])
    }

    #[test]
    fn a_chain_of_plain_programs_is_one_line() {
        let folded = fold_programs(chain(&[&["tar", "-cf", "-", "src"], &["gzip", "-9"]]));
        assert_eq!(folded.stages.len(), 1);
        assert_eq!(written(&folded), "run line: \"tar -cf - src | gzip -9\"");
    }

    #[test]
    fn a_word_that_needs_a_quote_is_quoted_in_the_line() {
        let folded = fold_programs(chain(&[&["grep", "a b"], &["wc", "-l"]]));
        assert_eq!(written(&folded), "run line: \"grep 'a b' | wc -l\"");
    }

    #[test]
    fn a_word_without_a_form_in_the_line_makes_the_list() {
        let folded = fold_programs(chain(&[&["echo", "it's \"x\""], &["cat"]]));
        assert_eq!(folded.stages.len(), 1);
        let text = written(&folded);
        let compact: String = text.split_whitespace().collect();
        assert!(compact.starts_with("run[[\"echo\""), "{text}");
    }

    #[test]
    fn a_chain_with_options_of_its_own_stays_a_chain() {
        let mut piece = chain(&[&["a"], &["b"]]);
        piece.stages[0].args.push(named(
            "merge_stderr",
            Expr::Bool {
                v: true,
                span: None,
            },
        ));
        assert_eq!(fold_programs(piece).stages.len(), 2);
        let mut elsewhere = chain(&[&["a"], &["b"]]);
        elsewhere.stages[1].args.push(named("cwd", text("/other")));
        assert_eq!(fold_programs(elsewhere).stages.len(), 2);
    }

    #[test]
    fn the_options_of_the_whole_pipe_stay_on_the_folded_stage() {
        let mut piece = chain(&[&["a", "x"], &["b", "y"]]);
        piece.stages[0].args.push(named("cwd", text("/srv")));
        piece.stages[1]
            .args
            .push(named("stdout", text("/srv/out.txt")));
        let folded = fold_programs(piece);
        assert_eq!(folded.stages.len(), 1);
        let names: Vec<Option<&str>> = folded.stages[0]
            .args
            .iter()
            .map(|arg| arg.name.as_deref())
            .collect();
        assert_eq!(names, [Some("line"), Some("cwd"), Some("stdout")]);
    }

    #[test]
    fn a_stage_that_is_not_a_program_is_not_folded() {
        let mut piece = chain(&[&["a"], &["b"]]);
        piece.stages.push(Stage {
            name: "count".to_owned(),
            args: Vec::new(),
            span: None,
        });
        assert_eq!(fold_programs(piece).stages.len(), 3);
    }

    #[test]
    fn an_empty_pipeline_has_an_unnamed_head() {
        let built = pipeline(&[]);
        assert!(matches!(&built.head, Head::Stage(stage) if stage.name.is_empty()));
        assert!(built.stages.is_empty());
    }

    #[test]
    fn absolute_paths_accept_both_separators() {
        assert!(is_absolute("C:\\x"));
        assert!(!is_absolute("C:"));
        assert!(!is_absolute(""));
        assert_eq!(trim_trailing_slash("//"), "/");
        assert_eq!(join_path("/srv/zażółć", "./ą/"), "/srv/zażółć/ą");
    }

    #[test]
    fn paths_are_joined_without_normalisation() {
        assert_eq!(join_path("/srv/app", "./src/"), "/srv/app/src");
        assert_eq!(join_path("/srv/app", "."), "/srv/app");
        assert_eq!(join_path("/", "etc"), "/etc");
        assert_eq!(join_path("/srv/app", "../x"), "/srv/app/../x");
        assert_eq!(trim_trailing_slash("/"), "/");
        assert_eq!(trim_trailing_slash("/srv//"), "/srv");
        assert!(is_absolute("C:/x"));
        assert!(is_absolute("c:\\x"));
        assert!(!is_absolute("x/y"));
    }

    #[test]
    fn alternatives_join_with_the_primary_of_the_other_side() {
        let piece = |name: &str| Piece {
            stages: vec![Stage {
                name: name.to_owned(),
                args: Vec::new(),
                span: None,
            }],
            kind: "line".to_owned(),
            why: None,
        };
        let left = Variants(vec![piece("a"), piece("b")]);
        let right = Variants(vec![piece("c"), piece("d")]);
        let joined = left.then(right);
        let names: Vec<String> = joined
            .0
            .iter()
            .map(|piece| {
                piece
                    .stages
                    .iter()
                    .map(|s| s.name.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        assert_eq!(names, ["a c", "b c", "a d"]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
