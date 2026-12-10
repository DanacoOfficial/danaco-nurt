// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::utility::selectstring
// Responsibility:   Select-String on lines of the pipeline and on files.
// Dependencies:     nurt_ps_runtime, fancy_regex, regex
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `Select-String`.
//!
//! Lines of the pipeline are matched in the interpreter with a regular
//! expression engine that accepts the .NET constructs the scripts use
//! (look-around, back-references, named groups). Files are matched by the
//! `search` command of the engine when one pattern without `-NotMatch` is
//! given, otherwise the content of the file is read with `read` and matched
//! in the interpreter. The result of a match is a `MatchInfo`.

use fancy_regex::Regex;
use nurt_ps_runtime::{CmdletContext, CommandRegistry, Platform, RuntimeError, Value};

use crate::objects::{MatchSpan, match_info_object};
use crate::paths::expand_one;
use crate::program::Prog;
use crate::support::{
    Args, Flow, Run, Spec, input_object, literal_path_param, not_found, p, run_nurt, split_lines,
    sw,
};
use crate::utility::content::read_text;
use crate::values::{get_member, items_of, wildcard_match};

const MODULE: &str = "Microsoft.PowerShell.Utility";

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new("Select-String", MODULE, "Finds text in strings and files.")
        .aliases(&["sls"])
        .params(vec![
            p("Pattern", "string[]").position(0).mandatory(),
            input_object(),
            p("Path", "string[]").position(1).from_property(),
            literal_path_param(),
            sw("SimpleMatch"),
            sw("CaseSensitive"),
            sw("Quiet"),
            sw("List"),
            p("Include", "string[]"),
            p("Exclude", "string[]"),
            sw("NotMatch"),
            sw("AllMatches"),
            p("Encoding", "string"),
            p("Context", "int[]").position(2),
            sw("Raw"),
            sw("NoEmphasis"),
            p("Culture", "string"),
        ])
        .add(registry, platform, || {
            Flow::boxed(Inputs::default(), collect, finish)
        });
}

#[derive(Default)]
struct Inputs {
    lines: Vec<String>,
    files: Vec<String>,
    found: bool,
}

/// Collects the input of the Select-String cmdlet.
fn collect(state: &mut Inputs, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let Some(value) = crate::support::current_input(cx, args) else {
        return Ok(());
    };
    for item in items_of(&value) {
        let is_file = match &item {
            Value::Object(_) | Value::Instance(_) => {
                let container = get_member(cx, &item, "PSIsContainer")?;
                let full = get_member(cx, &item, "FullName")?;
                match (full, container) {
                    (Some(full), Some(Value::Bool(false))) => Some(cx.to_text(&full)),
                    _ => None,
                }
            }
            _ => None,
        };
        match is_file {
            Some(path) => state.files.push(path),
            None => {
                let text = cx.to_text(&item);
                state.lines.push(text);
            }
        }
    }
    Ok(())
}

/// Compiles the pattern to a regular expression.
fn compile(pattern: &str, simple: bool, case_sensitive: bool) -> Result<Regex, RuntimeError> {
    let source = if simple {
        regex::escape(pattern)
    } else {
        pattern.to_owned()
    };
    let source = if case_sensitive {
        source
    } else {
        format!("(?i){source}")
    };
    Regex::new(&source).map_err(|error| {
        RuntimeError::argument(format!(
            "Cannot find a valid regular expression '{pattern}': {error}"
        ))
        .with_id("InvalidRegex")
    })
}

/// Returns the spans of the matches in the line.
fn spans_of(regex: &Regex, line: &str, all: bool) -> Vec<MatchSpan> {
    let mut spans = Vec::new();
    let mut position = 0usize;
    while position <= line.len() {
        let captures = match regex.captures_from_pos(line, position) {
            Ok(Some(captures)) => captures,
            _ => break,
        };
        let Some(whole) = captures.get(0) else {
            break;
        };
        let mut groups: Vec<Option<String>> = Vec::new();
        for number in 1..captures.len() {
            groups.push(captures.get(number).map(|m| m.as_str().to_owned()));
        }
        spans.push(MatchSpan {
            index: line[..whole.start()].chars().count(),
            length: whole.as_str().chars().count(),
            value: whole.as_str().to_owned(),
            groups,
        });
        if !all {
            break;
        }
        position = if whole.end() > whole.start() {
            whole.end()
        } else {
            let step = line[whole.end()..]
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(1);
            whole.end() + step
        };
    }
    spans
}

struct Options {
    all: bool,
    not_match: bool,
    list: bool,
    raw: bool,
    quiet: bool,
    ignore_case: bool,
    before: usize,
    after: usize,
}

/// Returns the numbers of the lines before and after the match.
fn context_of(cx: &mut dyn CmdletContext, args: &Args) -> (usize, usize) {
    let numbers: Vec<usize> = args
        .items("Context")
        .iter()
        .filter_map(crate::values::num_i64)
        .map(|n| num_traits::AsPrimitive::<usize>::as_(n.max(0)))
        .collect();
    let _ = cx;
    match numbers.as_slice() {
        [] => (0, 0),
        [single] => (*single, *single),
        [before, after, ..] => (*before, *after),
    }
}

/// Writes the match to the output.
fn emit_match(
    state: &mut Inputs,
    cx: &mut dyn CmdletContext,
    options: &Options,
    info: Value,
    line: &str,
) -> Run {
    state.found = true;
    if options.quiet {
        return Ok(());
    }
    if options.raw {
        return cx.write_object(Value::from(line));
    }
    cx.write_object(info)
}

#[allow(
    clippy::too_many_arguments,
    reason = "the call passes every part of the request as its own argument"
)]
/// Scans the lines for the matches.
fn scan_lines(
    state: &mut Inputs,
    cx: &mut dyn CmdletContext,
    options: &Options,
    regexes: &[(Regex, String)],
    lines: &[String],
    path: Option<&str>,
) -> Run {
    for (index, line) in lines.iter().enumerate() {
        let mut spans: Vec<MatchSpan> = Vec::new();
        let mut pattern_text = regexes
            .first()
            .map(|(_, text)| text.clone())
            .unwrap_or_default();
        for (regex, text) in regexes {
            let found = spans_of(regex, line, options.all);
            if !found.is_empty() {
                pattern_text = text.clone();
                spans = found;
                break;
            }
        }
        let hit = if options.not_match {
            spans.is_empty()
        } else {
            !spans.is_empty()
        };
        if !hit {
            continue;
        }
        let first = index.saturating_sub(options.before);
        let last = (index + 1 + options.after).min(lines.len());
        let pre: Vec<String> = lines.get(first..index).unwrap_or_default().to_vec();
        let post: Vec<String> = lines
            .get((index + 1).min(lines.len())..last)
            .unwrap_or_default()
            .to_vec();
        let info = match_info_object(
            path,
            num_traits::AsPrimitive::<i64>::as_(index + 1),
            line,
            &pattern_text,
            options.ignore_case,
            &spans,
            &pre,
            &post,
        );
        emit_match(state, cx, options, info, line)?;
        if options.list {
            break;
        }
    }
    Ok(())
}

/// Returns the list of the texts of the JSON array.
fn string_list(value: &serde_json::Value) -> Vec<String> {
    match value.as_array() {
        Some(items) => items
            .iter()
            .map(|item| item.as_str().unwrap_or_default().to_owned())
            .collect(),
        None => Vec::new(),
    }
}

/// Scans the input with the engine.
fn scan_with_engine(
    state: &mut Inputs,
    cx: &mut dyn CmdletContext,
    options: &Options,
    pattern: &str,
    simple: bool,
    case_sensitive: bool,
    path: &str,
) -> Run {
    let mut program = Prog::new("search")
        .arg(pattern)
        .arg(path)
        .opt_raw("mode", if simple { "literal" } else { "regex" })
        .opt_bool("case_sensitive", case_sensitive);
    if options.before > 0 {
        program = program.opt_int(
            "before",
            num_traits::AsPrimitive::<i64>::as_(options.before),
        );
    }
    if options.after > 0 {
        program = program.opt_int("after", num_traits::AsPrimitive::<i64>::as_(options.after));
    }
    let result = run_nurt(cx, &program.text(), false)?;
    let mut current_line: i64 = -1;
    let mut spans: Vec<MatchSpan> = Vec::new();
    let mut line_text = String::new();
    let mut before: Vec<String> = Vec::new();
    let mut after: Vec<String> = Vec::new();
    let mut pending: Vec<(i64, String, Vec<MatchSpan>, Vec<String>, Vec<String>)> = Vec::new();
    for record in &result.records {
        let number = record.get("no").and_then(|v| v.as_i64()).unwrap_or(0);
        let span = MatchSpan {
            index: num_traits::AsPrimitive::<usize>::as_(
                (record.get("column").and_then(|v| v.as_i64()).unwrap_or(1) - 1).max(0),
            ),
            length: record
                .get("text")
                .and_then(|v| v.as_str())
                .map(|t| t.chars().count())
                .unwrap_or(0),
            value: record
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_owned(),
            groups: match record.get("groups").and_then(|v| v.as_array()) {
                Some(items) => items
                    .iter()
                    .map(|item| item.as_str().map(str::to_owned))
                    .collect(),
                None => Vec::new(),
            },
        };
        if number != current_line {
            if current_line >= 0 {
                pending.push((
                    current_line,
                    std::mem::take(&mut line_text),
                    std::mem::take(&mut spans),
                    std::mem::take(&mut before),
                    std::mem::take(&mut after),
                ));
            }
            current_line = number;
            line_text = record
                .get("line")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_owned();
            before = record.get("before").map(string_list).unwrap_or_default();
            after = record.get("after").map(string_list).unwrap_or_default();
        }
        if options.all || spans.is_empty() {
            spans.push(span);
        }
    }
    if current_line >= 0 {
        pending.push((current_line, line_text, spans, before, after));
    }
    for (number, line, found, pre, post) in pending {
        let info = match_info_object(
            Some(path),
            number,
            &line,
            pattern,
            !case_sensitive,
            &found,
            &pre,
            &post,
        );
        emit_match(state, cx, options, info, &line)?;
        if options.list {
            break;
        }
    }
    Ok(())
}

/// Finishes the Select-String cmdlet.
fn finish(state: &mut Inputs, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let patterns = args.texts(cx, "Pattern");
    let simple = args.flag("SimpleMatch");
    let case_sensitive = args.flag("CaseSensitive");
    let (before, after) = context_of(cx, args);
    let options = Options {
        all: args.flag("AllMatches"),
        not_match: args.flag("NotMatch"),
        list: args.flag("List"),
        raw: args.flag("Raw"),
        quiet: args.flag("Quiet"),
        ignore_case: !case_sensitive,
        before,
        after,
    };
    let mut regexes: Vec<(Regex, String)> = Vec::new();
    for pattern in &patterns {
        regexes.push((compile(pattern, simple, case_sensitive)?, pattern.clone()));
    }
    let mut files: Vec<String> = std::mem::take(&mut state.files);
    let literal = args.texts(cx, "LiteralPath");
    let (path_texts, is_literal) = if literal.is_empty() {
        (args.texts(cx, "Path"), false)
    } else {
        (literal, true)
    };
    let include = args.texts(cx, "Include");
    let exclude = args.texts(cx, "Exclude");
    for text in path_texts {
        let expanded = expand_one(cx, &text, is_literal)?;
        if expanded.paths.is_empty() {
            cx.write_error(not_found(&expanded.pattern))?;
        }
        for path in expanded.paths {
            let leaf = crate::objects::leaf_of(&path);
            if !include.is_empty() && !include.iter().any(|pattern| wildcard_match(pattern, &leaf))
            {
                continue;
            }
            if exclude.iter().any(|pattern| wildcard_match(pattern, &leaf)) {
                continue;
            }
            files.push(path);
        }
    }
    let lines = std::mem::take(&mut state.lines);
    if !lines.is_empty() {
        scan_lines(state, cx, &options, &regexes, &lines, None)?;
    }
    let encoding = args.text(cx, "Encoding");
    for path in files {
        if let [pattern] = patterns.as_slice()
            && !options.not_match
            && encoding.is_none()
        {
            scan_with_engine(state, cx, &options, pattern, simple, case_sensitive, &path)?;
        } else {
            let content = read_text(cx, &path, encoding.as_deref())?;
            let file_lines = split_lines(&content);
            scan_lines(state, cx, &options, &regexes, &file_lines, Some(&path))?;
        }
    }
    if options.quiet && state.found {
        cx.write_object(Value::Bool(true))?;
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
