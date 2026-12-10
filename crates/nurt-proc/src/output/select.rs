// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::output::select
// Responsibility:   Response views of captured output.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Response views of captured output.
//!
//! The lines of each stream pass, in this order, through decoding, line
//! cleaning, the `summary` and `progress` patterns, collapsing of repeated
//! lines (`dedupe`), line selection (`filter` with `context`, or the error
//! lines of `show: errors` and of `show: auto` after a failure) and the
//! `head` and `tail` limits. The text of all streams together then shares
//! the byte budget `max_bytes`: the errors found in the output of a known
//! tool come first, then the end of standard error, the end of standard
//! output and the beginning of the output. `quiet_on_success` and `show:
//! none` leave the text out and keep the counters, summary lines and
//! progress.

use std::collections::VecDeque;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::{ExecDiagnostics, OutputShown};
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::stage::OutputStream;

use super::cursor::{Cursor, LineReader, Position};
use super::decode::{self, DETECT_SAMPLE_BYTES, LineUnit, TextEncoding};
use super::filter::{Dedupe, ErrorLines, Pattern, clean_line};
use super::formats::{Collector, MAX_ERRORS_LISTED, entry_bytes};
use super::progress::{self, Observer, Watch};
use super::spool::{Snapshot, Source, io_error};
use super::window::{HeadTail, ShownLine, Window, allocate};
use crate::iface::{
    DedupeMode, LinesContinuation, OutputView, RenderedOutput, ShowMode, UNLIMITED_LINES,
};

/// Lines of a stream that `show: auto` returns whole after a failure;
/// longer output returns its error lines when it has any.
const SHORT_OUTPUT_LINES: u64 = 20;

/// Key `run.error_context`: lines of context around error lines.
const RUN_ERROR_CONTEXT: usize = 2;

/// Last lines returned by `show: summary`.
const SUMMARY_TAIL_LINES: usize = 5;

/// Error lines, with their context, that `show: summary` adds to the last
/// lines of a failed run whose program is not a known tool.
const SUMMARY_ERROR_LINES: usize = 10;

/// Bytes of one stream read by one incremental read.
const READ_BUDGET_BYTES: u64 = 1024 * 1024;

/// Last lines kept of a failed run whose errors were found in its output;
/// the errors themselves come with the diagnostics.
const DIAGNOSED_TAIL_LINES: usize = 10;

/// What a response covers.
#[derive(Debug, Clone, Copy)]
pub(super) enum Mode {
    /// The whole output of a run that ended with `exit_code`, or that still
    /// runs (`None`).
    Whole {
        /// Exit code of the program.
        exit_code: Option<i32>,
    },
    /// The complete lines written after a cursor.
    Since {
        /// Cursor of an earlier response; `None` reads from the start.
        from: Option<Cursor>,
    },
}

/// Line selection applied to one stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lines {
    /// All lines.
    Plain,
    /// Lines matching `filter`, with context.
    Filter,
    /// Error lines with context; the last lines when there are none.
    Errors,
    /// Error lines with context for long output with error lines; all lines
    /// otherwise.
    AutoFailure,
    /// The last lines.
    Summary,
    /// The first error lines with context and the last lines of a failed
    /// run; only the last lines when there are no error lines or a known
    /// tool explains the failure.
    SummaryFailure,
}

#[derive(Debug, Clone, Copy)]
enum Matcher<'a> {
    Pattern(&'a Pattern),
    Errors(&'static ErrorLines),
}

impl Matcher<'_> {
    /// Returns whether the text matches.
    fn matches(self, text: &str) -> bool {
        match self {
            Self::Pattern(pattern) => pattern.is_match(text),
            Self::Errors(lines) => lines.is_error(text),
        }
    }
}

/// Lines matching a pattern with `context` lines before and after each;
/// overlapping ranges are merged.
#[derive(Debug)]
struct ContextSelect<'a> {
    matcher: Matcher<'a>,
    context: usize,
    before: VecDeque<ShownLine>,
    after: usize,
    hits: u64,
    out: HeadTail,
}

impl<'a> ContextSelect<'a> {
    /// Creates the context collector with the matcher and the context size.
    fn new(matcher: Matcher<'a>, context: usize, out: HeadTail) -> Self {
        Self {
            matcher,
            context,
            before: VecDeque::new(),
            after: 0,
            hits: 0,
            out,
        }
    }

    /// Adds the line to the collector.
    fn push(&mut self, line: ShownLine) {
        if self.matcher.matches(&line.text) {
            self.hits += 1;
            for earlier in self.before.drain(..) {
                self.out.push(earlier);
            }
            self.out.push(line);
            self.after = self.context;
        } else if self.after > 0 {
            self.after -= 1;
            self.out.push(line);
        } else if self.context > 0 {
            if self.before.len() == self.context {
                self.before.pop_front();
            }
            self.before.push_back(line);
        }
    }
}

/// Processing of the lines of one shown stream.
struct Pipeline<'a> {
    lines: Lines,
    dedupe: Dedupe,
    plain: Option<HeadTail>,
    select: Option<ContextSelect<'a>>,
    scanned: u64,
    emitted: u64,
    raw_emitted: u64,
    /// Every line is kept, so no error lines need to be picked out.
    unlimited: bool,
}

impl<'a> Pipeline<'a> {
    /// Creates the line selector for the view.
    fn new(
        lines: Lines,
        limits: (usize, usize),
        view: &OutputView,
        matchers: Matchers<'a>,
    ) -> Self {
        let (head, tail) = limits;
        let unlimited = head >= UNLIMITED_LINES as usize && tail >= UNLIMITED_LINES as usize;
        // The head and the tail hold at most `max_bytes` bytes each, so that
        // the memory of a run without a limit of lines stays flat.
        let bytes = usize::try_from(view.max_bytes).unwrap_or(usize::MAX);
        let held = |head, tail| HeadTail::new(head, tail).with_byte_limit(bytes);
        let errors =
            |out| ContextSelect::new(Matcher::Errors(matchers.errors), RUN_ERROR_CONTEXT, out);
        let (plain, select) = match (lines, matchers.filter) {
            (Lines::Filter, Some(filter)) => {
                let context = usize::try_from(view.context).unwrap_or(usize::MAX);
                let out = held(head, tail);
                (
                    None,
                    Some(ContextSelect::new(Matcher::Pattern(filter), context, out)),
                )
            }
            (Lines::Errors, _) => (Some(held(0, tail)), Some(errors(held(head, tail)))),
            (Lines::AutoFailure, _) => (Some(held(head, tail)), Some(errors(held(head, tail)))),
            (Lines::Summary, _) => (Some(HeadTail::new(0, SUMMARY_TAIL_LINES)), None),
            (Lines::SummaryFailure, _) => (
                Some(HeadTail::new(0, SUMMARY_TAIL_LINES)),
                Some(errors(held(SUMMARY_ERROR_LINES, 0))),
            ),
            (Lines::Plain | Lines::Filter, _) => (Some(held(head, tail)), None),
        };
        Self {
            lines,
            dedupe: Dedupe::new(view.dedupe != DedupeMode::Off)
                .with_numbers(view.dedupe == DedupeMode::Numbers)
                .with_errors(matchers.errors),
            plain,
            select,
            scanned: 0,
            emitted: 0,
            raw_emitted: 0,
            unlimited,
        }
    }

    /// Adds the text of a line to the selector.
    fn push(&mut self, text: String) {
        self.scanned += 1;
        if let Some((line, raw)) = self.dedupe.push(text) {
            self.emit(line, raw);
        }
    }

    /// Emits the line with the count of repeated lines.
    fn emit(&mut self, text: String, raw: u64) {
        let line = ShownLine {
            index: self.emitted,
            text,
            raw_start: self.raw_emitted + 1,
            raw_len: raw,
        };
        self.emitted += 1;
        self.raw_emitted += raw;
        match (&mut self.select, &mut self.plain) {
            (Some(select), Some(plain)) => {
                select.push(line.clone());
                plain.push(line);
            }
            (Some(select), None) => select.push(line),
            (None, Some(plain)) => plain.push(line),
            (None, None) => {}
        }
    }

    /// The lines kept; with `prefer_plain` the plain first and last lines
    /// replace the error lines selected after a failure.
    fn finish(mut self, prefer_plain: bool) -> OutputShownText {
        if let Some((line, raw)) = self.dedupe.finish() {
            self.emit(line, raw);
        }
        let hits = self.select.as_ref().map_or(0, |select| select.hits);
        let selected = match self.lines {
            Lines::Filter => true,
            Lines::Errors => hits > 0,
            Lines::AutoFailure => {
                hits > 0 && self.emitted > SHORT_OUTPUT_LINES && !prefer_plain && !self.unlimited
            }
            Lines::SummaryFailure => hits > 0 && !prefer_plain,
            Lines::Plain | Lines::Summary => false,
        };
        let mut window = if selected && self.lines == Lines::SummaryFailure {
            Some(errors_and_last_lines(self.select, self.plain))
        } else if selected {
            self.select.map(|select| select.out.finish(true))
        } else {
            self.plain.map(|plain| plain.finish(false))
        }
        .unwrap_or_default();
        window.raw_total = self.scanned;
        window.cut_long_lines();
        OutputShownText::Lines {
            filtered: self.scanned - window.total,
            selected_by_errors: selected && self.lines != Lines::Filter,
            window,
        }
    }
}

/// The first error lines of a failed run followed by its last lines; a last
/// line that is also an error line shown above is not repeated.
fn errors_and_last_lines(select: Option<ContextSelect<'_>>, plain: Option<HeadTail>) -> Window {
    let mut window = select
        .map(|select| select.out.finish(true))
        .unwrap_or_default();
    let last = plain.map(|plain| plain.finish(false)).unwrap_or_default();
    let after = window.head.last().map(|line| line.index);
    window.tail = last
        .tail
        .into_iter()
        .filter(|line| after.is_none_or(|index| line.index > index))
        .collect();
    window.total = last.total;
    window
}

/// What is shown of one stream.
enum OutputShownText {
    /// Lines of text.
    Lines {
        window: Window,
        /// Lines removed by the filters.
        filtered: u64,
        /// The lines are the error lines selected by Nurt, not by `filter`.
        selected_by_errors: bool,
    },
    /// A stream that is not text, with its bytes and lines.
    Binary { bytes: u64, lines: u64 },
}

#[derive(Debug, Clone, Copy)]
struct Matchers<'a> {
    filter: Option<&'a Pattern>,
    errors: &'static ErrorLines,
}

/// Compiled parameters of a view.
struct Compiled {
    filter: Option<Pattern>,
    watch: Watch,
    encoding: Option<TextEncoding>,
    errors: &'static ErrorLines,
}

impl Compiled {
    /// Compiles the filters of the view.
    fn new(view: &OutputView) -> Result<Self> {
        let compile = |parameter, source: &String| Pattern::compile(parameter, source);
        let summary = view
            .summary
            .iter()
            .map(|source| compile("summary", source))
            .collect::<Result<Vec<_>>>()?;
        let progress = view
            .progress
            .as_ref()
            .map(|source| compile("progress", source))
            .transpose()?;
        Ok(Self {
            filter: view
                .filter
                .as_ref()
                .map(|source| compile("filter", source))
                .transpose()?,
            watch: Watch::new(summary, progress),
            encoding: decode::requested(view.encoding.as_deref())?,
            errors: ErrorLines::builtin()?,
        })
    }

    /// Returns the matchers of the filters.
    fn matchers(&self) -> Matchers<'_> {
        Matchers {
            filter: self.filter.as_ref(),
            errors: self.errors,
        }
    }
}

/// Result of reading one stream file.
struct Scan {
    end: Position,
    length: u64,
    shortened: u64,
}

/// A stream whose lines are being processed for the response.
struct Held<'a> {
    stream: OutputStream,
    path: PathBuf,
    pipeline: Pipeline<'a>,
    /// Bytes and lines of a stream that is not text.
    binary: Option<(u64, u64)>,
}

/// Builds the response for `mode` from the spool state `snapshot`.
///
/// # Errors
///
/// `E_REGEX` for an invalid pattern, `E_INVALID_VALUE` for an unknown
/// encoding or a cursor past the end of the output, and I/O errors of the
/// spool files.
pub(super) fn respond(
    snapshot: &Snapshot,
    view: &OutputView,
    mode: Mode,
) -> Result<RenderedOutput> {
    let compiled = Compiled::new(view)?;
    let start = match mode {
        Mode::Since { from: Some(cursor) } => cursor,
        Mode::Since { from: None } | Mode::Whole { .. } => Cursor::default(),
    };
    let failed = matches!(mode, Mode::Whole { exit_code } if exit_code != Some(0));
    let collects = matches!(view.show, ShowMode::Auto | ShowMode::Summary);
    let mut collector = (matches!(mode, Mode::Whole { .. }) && collects).then(Collector::default);
    let mut output = base_output(snapshot);
    let mut cursor = start;
    let mut observers: Vec<Observer<'_>> = Vec::new();
    let mut detected = Vec::new();
    let mut shortened = 0;
    let mut held: Vec<Held<'_>> = Vec::new();
    for source in &snapshot.sources {
        let from = start.position(source.stream);
        let encoding = match compiled.encoding {
            Some(encoding) => encoding,
            None => detect_file(source)?,
        };
        let mut pipeline = plan(snapshot, view, mode, source.stream).map(|lines| {
            Pipeline::new(
                lines,
                limits(snapshot, view, mode),
                view,
                compiled.matchers(),
            )
        });
        let mut observer = compiled
            .watch
            .is_active()
            .then(|| compiled.watch.observer());
        let budget = matches!(mode, Mode::Since { .. }).then_some(READ_BUDGET_BYTES);
        let scan = scan(
            source,
            from,
            encoding,
            budget,
            Sinks {
                pipeline: pipeline.as_mut(),
                observer: observer.as_mut(),
                collector: collector.as_mut(),
            },
        )?;
        // A stream left out by `show` keeps its position, so that a later
        // read of that stream starts where the previous read of it ended.
        let left_out =
            matches!(mode, Mode::Since { .. }) && pipeline.is_none() && view.show != ShowMode::None;
        if !left_out {
            cursor.set_position(source.stream, scan.end);
        }
        shortened += scan.shortened;
        record_read(&mut output, snapshot, source, encoding, from, &scan);
        if let Some(pipeline) = pipeline {
            held.push(Held {
                stream: source.stream,
                path: source.path.clone(),
                pipeline,
                binary: (encoding == TextEncoding::Binary)
                    .then(|| (scan.end.offset - from.offset, scan.end.line - from.line)),
            });
        }
        observers.extend(observer);
        detected.push((source, encoding, scan.length));
    }
    let (shown, diagnostics) = shape(view, failed, collector, held);
    let cuts = cuts_of(&shown);
    shortened = shortened.max(cuts.iter().map(|cut| cut.cut_lines).sum::<u64>());
    for (stream, _, text) in shown {
        place(&mut output, stream, text);
    }
    let findings = progress::combine(observers);
    output.summary_lines = findings.summary_lines;
    output.progress = findings.progress;
    output.decoded_as = decoded_as(&detected, compiled.encoding);
    output.notes = notes(snapshot, &detected, shortened);
    output.output_cursor = Some(cursor.encode(&snapshot.tag));
    output.diagnostics = diagnostics;
    output.continuation = matches!(mode, Mode::Whole { .. })
        .then(|| continuation_of(&cuts))
        .flatten();
    Ok(output)
}

/// Records in `output` how much of the stream of `source` was read from
/// `from`, and its number of lines when the whole ended stream was read as
/// text.
fn record_read(
    output: &mut RenderedOutput,
    snapshot: &Snapshot,
    source: &Source,
    encoding: TextEncoding,
    from: Position,
    scan: &Scan,
) {
    let covered = scan.end.offset.saturating_sub(from.offset);
    match source.stream {
        OutputStream::Stdout => output.stdout_read = covered,
        OutputStream::Stderr => output.stderr_read = covered,
    }
    if encoding.unit() != LineUnit::Byte
        && from == Position::default()
        && source.ended
        && !snapshot.merged
        && scan.end.offset >= scan.length
    {
        set_lines(output, source.stream, scan.end.line);
    }
}

/// Text shown of each stream with its output file.
type Shown = Vec<(OutputStream, PathBuf, OutputShownText)>;

/// The text and the errors found once every stream is read, within the byte
/// budget. After a failure of long output with errors of a known tool the
/// text keeps only the last lines, because the errors come with their file
/// and line; a short output already holds them, so they are left out.
fn shape(
    view: &OutputView,
    failed: bool,
    collector: Option<Collector>,
    held: Vec<Held<'_>>,
) -> (Shown, Option<ExecDiagnostics>) {
    let mut diagnostics = collector.and_then(Collector::finish);
    // `show: summary` of a failure that a known tool explains has the last
    // lines only; the errors are in the diagnostics.
    let explained = failed
        && view.show == ShowMode::Summary
        && diagnostics.as_ref().is_some_and(|found| found.errors > 0);
    let long = held
        .iter()
        .any(|held| held.pipeline.scanned > SHORT_OUTPUT_LINES);
    let diagnosed = failed
        && long
        && view.show == ShowMode::Auto
        && view.filter.is_none()
        && diagnostics.as_ref().is_some_and(|found| found.errors > 0);
    // `show: summary` shows only the last lines, so the errors of a short failed
    // output are not in the text and stay in the diagnostics.
    if failed && !diagnosed && view.show != ShowMode::Summary {
        diagnostics = None;
    }
    let mut shown: Shown = held
        .into_iter()
        .map(|held| {
            let text = match held.binary {
                Some((bytes, lines)) => OutputShownText::Binary { bytes, lines },
                None => held.pipeline.finish(diagnosed || explained),
            };
            (held.stream, held.path, text)
        })
        .collect();
    // A run that has no limit of lines keeps the whole text; the budget of
    // the response cuts it.
    let limited = view.head != Some(UNLIMITED_LINES) || view.tail != Some(UNLIMITED_LINES);
    for (_, _, text) in &mut shown {
        if let OutputShownText::Lines { window, .. } = text
            && diagnosed
            && limited
        {
            window.keep_last(DIAGNOSED_TAIL_LINES);
        }
    }
    fit_budget(view, diagnostics.as_mut(), &mut shown);
    (shown, diagnostics)
}

/// Shares the byte budget of `view` among the errors found and the text of
/// the streams: the errors first, then the end of standard error, the end of
/// standard output, and the beginning of the output last.
fn fit_budget(
    view: &OutputView,
    diagnostics: Option<&mut ExecDiagnostics>,
    shown: &mut [(OutputStream, PathBuf, OutputShownText)],
) {
    if view.max_bytes == 0 {
        return;
    }
    let mut left = usize::try_from(view.max_bytes).unwrap_or(usize::MAX);
    if let Some(found) = diagnostics {
        let mut used = 0;
        let mut keep = 0;
        for entry in found.first.iter().take(MAX_ERRORS_LISTED) {
            used += entry_bytes(entry);
            if used > left {
                break;
            }
            keep += 1;
        }
        found.first.truncate(keep);
        left -= used
            .min(left)
            .min(found.first.iter().map(entry_bytes).sum());
    }
    let mut slots: Vec<usize> = Vec::new();
    let mut windows: Vec<Window> = Vec::new();
    for (at, (_, _, text)) in shown.iter_mut().enumerate() {
        if let OutputShownText::Lines { window, .. } = text {
            slots.push(at);
            windows.push(std::mem::take(window));
        }
    }
    let order = |first: OutputStream| -> Vec<usize> {
        let mut order: Vec<usize> = (0..windows.len()).collect();
        order.sort_by_key(|&index| {
            slots
                .get(index)
                .and_then(|&slot| shown.get(slot))
                .is_none_or(|entry| entry.0 != first)
        });
        order
    };
    let tails = order(OutputStream::Stderr);
    let heads = order(OutputStream::Stdout);
    allocate(&mut windows, left, &tails, &heads);
    for (slot, mut window) in slots.into_iter().zip(windows) {
        if let Some((_, _, OutputShownText::Lines { window: target, .. })) = shown.get_mut(slot) {
            std::mem::swap(target, &mut window);
        }
    }
}

/// A stream whose response leaves lines out or cuts lines.
struct Cut {
    path: PathBuf,
    total: u64,
    cut_lines: u64,
    unseen: Option<(u64, u64)>,
    left_out: bool,
    shown: u64,
    cut_at: Vec<u64>,
}

/// Returns the cuts of the shown texts.
fn cuts_of(shown: &[(OutputStream, PathBuf, OutputShownText)]) -> Vec<Cut> {
    shown
        .iter()
        .filter_map(|(_, path, text)| {
            let OutputShownText::Lines {
                window,
                filtered,
                selected_by_errors,
            } = text
            else {
                return None;
            };
            let outside = if *selected_by_errors { *filtered } else { 0 };
            let left_out = window.omitted() > 0 || window.cut_lines > 0 || outside > 0;
            left_out.then(|| Cut {
                path: path.clone(),
                total: window.raw_total,
                cut_lines: window.cut_lines,
                unseen: window.unseen_range(),
                left_out: window.omitted() > 0 || outside > 0,
                shown: u64::try_from(window.head.len() + window.tail.len()).unwrap_or(u64::MAX),
                cut_at: window.cut_at.clone(),
            })
        })
        .collect()
}

/// The lines of the output file that the response leaves out or cuts, as the
/// source of the continuation `next` reads: the range of lines between the
/// head and the tail of the first stream that has one; the whole file when
/// the response shows a selection of lines; no lines when the response only
/// cuts long lines.
fn continuation_of(cuts: &[Cut]) -> Option<LinesContinuation> {
    let mut parts: Vec<LinesContinuation> = cuts
        .iter()
        .filter(|cut| cut.left_out || cut.unseen.is_some() || cut.cut_lines > 0)
        .map(|cut| {
            let (first_line, last_line) = match (cut.unseen, cut.left_out) {
                (Some(range), _) => range,
                (None, true) => (1, cut.total),
                (None, false) => (cut.total + 1, cut.total),
            };
            LinesContinuation {
                path: cut.path.clone(),
                first_line,
                last_line,
                shown: cut.shown,
                cut: cut.cut_at.clone(),
                more: Vec::new(),
            }
        })
        .collect();
    if parts.is_empty() {
        return None;
    }
    let mut first = parts.remove(0);
    first.shown += parts.iter().map(|part| part.shown).sum::<u64>();
    first.more = parts;
    Some(first)
}

/// Builds the rendered output from the snapshot.
fn base_output(snapshot: &Snapshot) -> RenderedOutput {
    let [stdout, stderr] = snapshot.counters;
    let path = |stream| {
        snapshot
            .sources
            .iter()
            .find(|source| source.stream == stream)
            .map(|source| source.path.clone())
    };
    let mut output = RenderedOutput {
        stdout_bytes: stdout.bytes,
        stderr_bytes: stderr.bytes,
        stdout_lines: stdout.lines(),
        stderr_lines: stderr.lines(),
        output_sha256: snapshot.sha256.clone(),
        ..RenderedOutput::default()
    };
    if snapshot.merged {
        output.output_file = path(OutputStream::Stdout);
    } else {
        output.stdout_file = path(OutputStream::Stdout);
        output.stderr_file = path(OutputStream::Stderr);
    }
    output
}

/// Sets the number of lines of the stream.
fn set_lines(output: &mut RenderedOutput, stream: OutputStream, lines: u64) {
    match stream {
        OutputStream::Stdout => output.stdout_lines = lines,
        OutputStream::Stderr => output.stderr_lines = lines,
    }
}

/// Places the shown text of the stream in the output.
fn place(output: &mut RenderedOutput, stream: OutputStream, shown: OutputShownText) {
    let (text, description) = match shown {
        OutputShownText::Lines {
            window, filtered, ..
        } => (
            window.text(),
            OutputShown {
                head: window.head.len() as u64,
                tail: window.tail.len() as u64,
                omitted_lines: window.omitted(),
                filtered,
            },
        ),
        OutputShownText::Binary { bytes, lines } => (
            if bytes > 0 {
                format!("binary output, {bytes} bytes")
            } else {
                String::new()
            },
            OutputShown {
                head: 0,
                tail: 0,
                omitted_lines: lines,
                filtered: 0,
            },
        ),
    };
    match stream {
        OutputStream::Stdout => {
            output.stdout = text;
            output.shown.stdout = Some(description);
        }
        OutputStream::Stderr => {
            output.stderr = text;
            output.shown.stderr = Some(description);
        }
    }
}

/// Line selection of `stream`, or `None` when the stream is not shown.
fn plan(snapshot: &Snapshot, view: &OutputView, mode: Mode, stream: OutputStream) -> Option<Lines> {
    let failed = match mode {
        Mode::Whole { exit_code } => exit_code != Some(0),
        Mode::Since { .. } => false,
    };
    let hidden = view.show == ShowMode::None
        || (matches!(mode, Mode::Whole { .. }) && view.quiet_on_success && !failed);
    let shown = match mode {
        Mode::Whole { .. } => shows(snapshot, view.show, stream),
        Mode::Since { .. } => {
            snapshot.merged
                || !matches!(
                    (view.show, stream),
                    (ShowMode::Stdout, OutputStream::Stderr)
                        | (ShowMode::Stderr, OutputStream::Stdout)
                )
        }
    };
    if hidden || !shown {
        return None;
    }
    let lines = match (mode, view.show, stream) {
        (Mode::Since { .. }, _, _) => Lines::Plain,
        (_, ShowMode::Summary, _) if failed => return Some(Lines::SummaryFailure),
        (_, ShowMode::Summary, _) => return Some(Lines::Summary),
        (_, ShowMode::Errors, OutputStream::Stdout) => Lines::Errors,
        (_, ShowMode::Auto, _) if failed => Lines::AutoFailure,
        (_, ShowMode::Auto, _) if view.compact => return Some(Lines::Summary),
        _ => Lines::Plain,
    };
    Some(if view.filter.is_some() {
        Lines::Filter
    } else {
        lines
    })
}

/// Whether `show` includes `stream`. Merged output has one stream, shown
/// as standard output. `auto` and `summary` show standard error next to
/// standard output also after a success, because the diagnostics of a
/// program are written there.
fn shows(snapshot: &Snapshot, show: ShowMode, stream: OutputStream) -> bool {
    if snapshot.merged {
        return true;
    }
    match show {
        ShowMode::Auto | ShowMode::Summary | ShowMode::Both | ShowMode::Errors => true,
        ShowMode::Stdout => stream == OutputStream::Stdout,
        ShowMode::Stderr => stream == OutputStream::Stderr,
        ShowMode::None => false,
    }
}

/// Numbers of first and last lines kept. An incremental read without
/// `head` and `tail` returns every new line.
fn limits(snapshot: &Snapshot, view: &OutputView, mode: Mode) -> (usize, usize) {
    let count = |value: u32| usize::try_from(value).unwrap_or(usize::MAX);
    match (mode, view.head, view.tail) {
        (Mode::Whole { .. }, head, tail) => (
            count(head.unwrap_or(snapshot.head)),
            count(tail.unwrap_or(snapshot.tail)),
        ),
        (Mode::Since { .. }, None, None) => (usize::MAX, 0),
        (Mode::Since { .. }, head, tail) => (head.map_or(0, count), tail.map_or(0, count)),
    }
}

/// Detects the encoding of the file from a sample.
fn detect_file(source: &Source) -> Result<TextEncoding> {
    let mut sample = Vec::new();
    File::open(&source.path)
        .and_then(|file| {
            file.take(DETECT_SAMPLE_BYTES as u64)
                .read_to_end(&mut sample)
        })
        .map_err(|error| io_error("read", &source.path, &error))?;
    let whole = source.ended && sample.len() < DETECT_SAMPLE_BYTES;
    Ok(decode::detect(&sample, whole))
}

/// Receivers of the cleaned lines of one stream.
struct Sinks<'s, 'a> {
    pipeline: Option<&'s mut Pipeline<'a>>,
    observer: Option<&'s mut Observer<'a>>,
    collector: Option<&'s mut Collector>,
}

/// Reads the lines of `source` from `from`, up to `budget` bytes, into the
/// pipeline, the observer and the collector of errors.
fn scan(
    source: &Source,
    from: Position,
    encoding: TextEncoding,
    budget: Option<u64>,
    sinks: Sinks<'_, '_>,
) -> Result<Scan> {
    let Sinks {
        mut pipeline,
        mut observer,
        mut collector,
    } = sinks;
    let read_error = |error: std::io::Error| io_error("read", &source.path, &error);
    let length = std::fs::metadata(&source.path).map_err(read_error)?.len();
    if from.offset > length {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            "since: the cursor points past the end of the output; read again without since",
        ));
    }
    let keep = encoding != TextEncoding::Binary
        && (pipeline.is_some() || observer.is_some() || collector.is_some());
    let mut reader =
        LineReader::open(&source.path, from, encoding.unit(), source.ended).map_err(read_error)?;
    let mut shortened = 0;
    while budget.is_none_or(|budget| reader.position().offset - from.offset < budget) {
        let Some(line) = reader.next_line(keep).map_err(read_error)? else {
            break;
        };
        if !keep {
            continue;
        }
        shortened += u64::from(line.shortened);
        let text = clean_line(&encoding.decode(&line.bytes));
        if let Some(observer) = observer.as_mut() {
            observer.observe(&text);
        }
        if let Some(collector) = collector.as_mut() {
            collector.observe(&text);
        }
        if let Some(pipeline) = pipeline.as_mut() {
            pipeline.push(text);
        }
    }
    Ok(Scan {
        end: reader.position(),
        length,
        shortened,
    })
}

/// Encoding reported for the output: `binary` when a stream with bytes is
/// binary, else the encoding of the first stream with bytes.
fn decoded_as(
    detected: &[(&Source, TextEncoding, u64)],
    requested: Option<TextEncoding>,
) -> String {
    let mut written = detected
        .iter()
        .filter(|(_, _, length)| *length > 0)
        .map(|(_, encoding, _)| *encoding);
    if written
        .clone()
        .any(|encoding| encoding == TextEncoding::Binary)
    {
        return TextEncoding::Binary.name();
    }
    written
        .next()
        .or(requested)
        .unwrap_or(TextEncoding::Utf8)
        .name()
}

/// Builds the notes about the detected encodings and the shortened lines.
fn notes(
    snapshot: &Snapshot,
    detected: &[(&Source, TextEncoding, u64)],
    shortened: u64,
) -> Vec<NotableEntry> {
    let mut notes: Vec<NotableEntry> = detected
        .iter()
        .filter(|(_, encoding, length)| *encoding == TextEncoding::Binary && *length > 0)
        .map(|(source, _, length)| NotableEntry {
            path: Some(source.path.display().to_string()),
            count: Some(*length),
            ..NotableEntry::new(Notable::OutputBinary)
        })
        .collect();
    if snapshot.dropped > 0 {
        notes.push(NotableEntry {
            count: Some(snapshot.dropped),
            detail: Some(format!(
                "{} bytes of output beyond run.spool_max were not kept",
                snapshot.dropped
            )),
            ..NotableEntry::new(Notable::SpoolLimit)
        });
    }
    if shortened > 0 {
        notes.push(NotableEntry {
            count: Some(shortened),
            ..NotableEntry::new(Notable::TruncatedLines)
        });
    }
    notes
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
