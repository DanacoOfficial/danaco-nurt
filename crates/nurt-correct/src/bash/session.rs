// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::bash::session
// Responsibility:   Translation of shell structure.
// Dependencies:     nurt_contracts, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-08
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
    /// Builds the variants of one piece.
    pub(crate) fn one(stages: Vec<Stage>, kind: &str) -> Self {
        Self(vec![Piece {
            stages,
            kind: kind.to_owned(),
            why: None,
        }])
    }

    /// Returns the first piece.
    pub(crate) fn primary(&self) -> &Piece {
        self.0.first().unwrap_or(&NO_PIECE)
    }

    /// Returns the first piece for modification.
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

    /// Maps every piece of the variants.
    pub(crate) fn map(self, f: impl Fn(Piece) -> Piece) -> Variants {
        Variants(self.0.into_iter().map(f).collect())
    }
}

#[derive(Debug, Clone)]
struct Pending {
    rule: String,
    class: CorrectionClass,
    /// Place of the corrected command; it orders the corrections.
    span: Span,
    /// Place the correction shows instead of `span`: the pipe sign for the
    /// rule of a pipe, so that the correction does not repeat the one of the
    /// command after the sign.
    shown: Option<Span>,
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
    /// Reports whether the prefix has no environment, timeout or other settings.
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

/// Translates the input to the notation of Nurt.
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

/// Translates the tokens to the notation of Nurt.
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

/// Returns the need of constructs of the tokens.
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

/// Returns the steps of the script.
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

/// Adds the item to the steps.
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
    /// Creates the session of the translation.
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

    /// Translates the script.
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
    /// Translates the steps to statements.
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

    /// Returns the text of the word of the command at the index.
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

    /// Translates a change of the directory.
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

    /// Translates the unset command.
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

    /// Translates the export command.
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

    /// Builds the bound value of the text.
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
                    self.record_pipe(simple.span, piece_text(stage.primary()));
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
}
mod descriptors_and_coprocesses;
mod program_execution;

mod conversion;
pub(crate) use self::conversion::*;
#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
