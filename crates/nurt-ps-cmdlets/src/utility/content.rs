// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::utility::content
// Responsibility:   Reading and writing the content of files: Get-Content, Set-Content, Add-Content, Clear-Content, Out-File, Get-FileHash.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reading and writing the content of files through the engine:
//! `Get-Content` (`read`, `lines`), `Set-Content`, `Add-Content`,
//! `Clear-Content` and `Out-File` (`write`), and `Get-FileHash` (`hash`).

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::{CmdletContext, CommandRegistry, Platform, RuntimeError, Value};

use crate::objects::file_hash_object;
use crate::paths::{entry_info, expand_one};
use crate::program::Prog;
use crate::support::{
    Args, Flow, Run, Spec, bad_value, collect_input, literal_path_param, newline, not_found,
    nothing, p, run_change, run_nurt, split_lines, sw, unsupported,
};
use crate::values::{items_of, wildcard_match};

const MODULE: &str = "Microsoft.PowerShell.Management";
const UTILITY: &str = "Microsoft.PowerShell.Utility";

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    register_get_content(registry, platform);
    register_set_content(registry, platform);
    register_clear_content(registry, platform);
    register_get_filehash(registry, platform);
}

/// Performs the step of `register` that covers `Get-Content`.
fn register_get_content(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Get-Content",
        MODULE,
        "Gets the content of the item at the specified location.",
    )
    .aliases(&["gc", "cat", "type"])
    .params(vec![
        p("Path", "string[]").position(0).from_property(),
        literal_path_param(),
        p("ReadCount", "long").position(1),
        p("TotalCount", "long").aliases(&["First", "Head"]),
        p("Tail", "int").aliases(&["Last"]),
        p("Filter", "string"),
        p("Include", "string[]"),
        p("Exclude", "string[]"),
        sw("Force"),
        p("Delimiter", "string"),
        sw("Wait"),
        sw("Raw"),
        p("Encoding", "string"),
        sw("AsByteStream"),
        p("Stream", "string"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), get_content_step, nothing)
    });
}

/// Performs the step of `register` that covers `Set-Content`.
fn register_set_content(registry: &mut CommandRegistry, platform: Platform) {
    let writers: [(&'static str, &'static [&'static str], bool, &'static str); 2] = [
        (
            "Set-Content",
            &[],
            false,
            "Writes new content or replaces existing content in a file.",
        ),
        (
            "Add-Content",
            &["ac"],
            true,
            "Appends content, such as words or data, to a file.",
        ),
    ];
    for (name, aliases, append, synopsis) in writers {
        let spec = Spec::new(name, MODULE, synopsis)
            .aliases(aliases)
            .should_process(ConfirmImpact::Medium)
            .params(vec![
                p("Path", "string[]").position(0).from_property(),
                p("Value", "object[]")
                    .position(1)
                    .mandatory()
                    .from_pipeline(),
                literal_path_param(),
                p("Filter", "string"),
                p("Include", "string[]"),
                p("Exclude", "string[]"),
                sw("PassThru"),
                sw("Force"),
                p("Encoding", "string"),
                sw("NoNewline"),
                p("Stream", "string"),
            ]);
        if append {
            spec.add(registry, platform, || {
                Flow::boxed(Vec::<Value>::new(), collect_value, add_content_done)
            });
        } else {
            spec.add(registry, platform, || {
                Flow::boxed(Vec::<Value>::new(), collect_value, set_content_done)
            });
        }
    }
}

/// Performs the step of `register` that covers `Clear-Content`.
fn register_clear_content(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Clear-Content",
        MODULE,
        "Deletes the contents of an item, but does not delete the item.",
    )
    .aliases(&["clc"])
    .should_process(ConfirmImpact::Medium)
    .params(vec![
        p("Path", "string[]")
            .position(0)
            .from_pipeline()
            .from_property(),
        literal_path_param(),
        p("Filter", "string"),
        p("Include", "string[]"),
        p("Exclude", "string[]"),
        sw("Force"),
        p("Stream", "string"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), clear_content_step, nothing)
    });

    Spec::new("Out-File", UTILITY, "Sends output to a file.")
        .aliases(&[])
        .should_process(ConfirmImpact::Medium)
        .params(vec![
            crate::support::input_object(),
            p("FilePath", "string").position(0).aliases(&["Path"]),
            literal_path_param(),
            p("Encoding", "string").position(1),
            sw("Append"),
            sw("Force"),
            sw("NoClobber"),
            p("Width", "int"),
            sw("NoNewline"),
        ])
        .add(registry, platform, || {
            Flow::boxed(Vec::<Value>::new(), collect_input, out_file_done)
        });
}

/// Performs the step of `register` that covers `Get-FileHash`.
fn register_get_filehash(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Get-FileHash",
        UTILITY,
        "Computes the hash value for a file.",
    )
    .params(vec![
        p("Path", "string[]").position(0).from_property(),
        literal_path_param(),
        p("InputStream", "object"),
        p("Algorithm", "string")
            .position(1)
            .one_of(&["SHA1", "SHA256", "SHA384", "SHA512", "MD5"]),
    ])
    .add(registry, platform, || {
        Flow::boxed((), file_hash_step, nothing)
    });
}

/// The `encoding` (and, for `write`, `bom`) options for a PowerShell
/// `-Encoding` name; `writing` selects the program `write` over `read`,
/// which has no `bom` option.
pub(crate) fn with_encoding(
    program: Prog,
    encoding: Option<&str>,
    writing: bool,
) -> Result<Prog, RuntimeError> {
    let Some(name) = encoding else {
        return Ok(program);
    };
    let lowered = name.to_ascii_lowercase();
    let (label, bom): (String, Option<bool>) = match lowered.as_str() {
        "utf8" | "utf8nobom" | "utf-8" => ("utf-8".to_owned(), Some(false)),
        "utf8bom" => ("utf-8".to_owned(), Some(true)),
        "ascii" | "us-ascii" => ("us-ascii".to_owned(), None),
        "unicode" | "utf-16" | "utf16" | "utf-16le" => ("utf-16le".to_owned(), Some(true)),
        "bigendianunicode" | "utf-16be" => ("utf-16be".to_owned(), Some(true)),
        "utf32" | "utf-32" | "utf-32le" => ("utf-32le".to_owned(), Some(true)),
        "bigendianutf32" | "utf-32be" => ("utf-32be".to_owned(), Some(true)),
        "oem" | "default" => ("auto".to_owned(), None),
        "utf7" => return Err(unsupported("The encoding utf7")),
        other => {
            if !other.is_empty() && other.chars().all(|c| c.is_ascii_digit()) {
                (format!("cp{other}"), None)
            } else {
                (other.to_owned(), None)
            }
        }
    };
    let program = program.opt("encoding", &label);
    Ok(match (writing, bom) {
        (true, Some(flag)) => program.opt_bool("bom", flag),
        _ => program,
    })
}

/// Writes `text` to a file through `write`; `mode` is `overwrite`, `append`
/// or `create`. The change is confirmed with `-WhatIf` and `-Confirm`
/// semantics of the command.
pub(crate) fn write_text(
    cx: &mut dyn CmdletContext,
    path: &str,
    text: &str,
    mode: &str,
    encoding: Option<&str>,
    action: &str,
) -> Result<(), RuntimeError> {
    let program = Prog::new("write").arg(path).arg(text).opt_raw("mode", mode);
    let program = with_encoding(program, encoding, true)?;
    run_change(cx, path, action, &program.text())?;
    Ok(())
}

/// The text of a file.
pub(crate) fn read_text(
    cx: &mut dyn CmdletContext,
    path: &str,
    encoding: Option<&str>,
) -> Result<String, RuntimeError> {
    let program = with_encoding(Prog::new("read").arg(path), encoding, false)?;
    let result = run_nurt(cx, &program.text(), false)?;
    let mut text = String::new();
    for record in &result.records {
        if let Some(part) = record.get("text").and_then(|v| v.as_str()) {
            text.push_str(part);
        }
    }
    Ok(text)
}

/// Splits the text by the delimiter.
fn split_delimited(text: &str, delimiter: &str) -> Vec<String> {
    let mut parts: Vec<String> = text.split(delimiter).map(str::to_owned).collect();
    if parts.last().is_some_and(|last| last.is_empty()) {
        parts.pop();
    }
    parts
}

/// Returns the paths that the arguments select.
fn target_paths(
    cx: &mut dyn CmdletContext,
    args: &Args,
    must_exist: bool,
) -> Result<Vec<String>, RuntimeError> {
    let literal = args.texts(cx, "LiteralPath");
    let (texts, is_literal) = if literal.is_empty() {
        (args.texts(cx, "Path"), false)
    } else {
        (literal, true)
    };
    if texts.is_empty() {
        return Err(RuntimeError::argument(
            "Cannot process the command because the Path parameter is missing.",
        )
        .with_id("ParameterBindingException"));
    }
    let include = args.texts(cx, "Include");
    let exclude = args.texts(cx, "Exclude");
    let filter = args.text(cx, "Filter");
    let mut paths = Vec::new();
    for text in texts {
        let expanded = expand_one(cx, &text, is_literal)?;
        if expanded.wildcard && expanded.paths.is_empty() {
            cx.write_error(not_found(&expanded.pattern))?;
            continue;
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
            if let Some(filter) = &filter
                && !wildcard_match(filter, &leaf)
            {
                continue;
            }
            if must_exist && entry_info(cx, &path)?.is_none() {
                cx.write_error(not_found(&path))?;
                continue;
            }
            paths.push(path);
        }
    }
    Ok(paths)
}

/// Writes the lines in groups of the given size.
fn group_lines(cx: &mut dyn CmdletContext, lines: Vec<Value>, count: i64) -> Run {
    if count == 1 {
        return cx.write_enumerated(lines);
    }
    if count <= 0 {
        return cx.write_object(Value::array(lines));
    }
    let size = num_traits::AsPrimitive::<usize>::as_(count);
    for chunk in lines.chunks(size) {
        cx.write_object(Value::array(chunk.to_vec()))?;
    }
    Ok(())
}

/// Writes the text as lines or as one value.
fn emit_text(cx: &mut dyn CmdletContext, args: &Args, text: &str) -> Run {
    if args.flag("AsByteStream") {
        let bytes: Vec<Value> = text.bytes().map(Value::Byte).collect();
        return cx.write_enumerated(bytes);
    }
    if args.flag("Raw") {
        return cx.write_object(Value::from(text));
    }
    let lines: Vec<Value> = match args.text(cx, "Delimiter") {
        Some(delimiter) if !delimiter.is_empty() => split_delimited(text, &delimiter),
        _ => split_lines(text),
    }
    .into_iter()
    .map(Value::from)
    .collect();
    let count = args.int("ReadCount").unwrap_or(1);
    group_lines(cx, lines, count)
}

/// Implements the Get-Content cmdlet.
fn get_content_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let encoding = args.text(cx, "Encoding");
    let paths = target_paths(cx, args, false)?;
    for path in paths {
        let text = if let Some(tail) = args.int("Tail") {
            let program = with_encoding(
                Prog::new("read").arg(&path).opt_int("last", tail),
                encoding.as_deref(),
                false,
            )?;
            collect_text(&run_nurt(cx, &program.text(), false)?)
        } else if let Some(total) = args.int("TotalCount") {
            let program = Prog::new("lines")
                .arg(&path)
                .pipe(Prog::new("first").raw(&total.max(0).to_string()));
            let result = run_nurt(cx, &program.text(), false)?;
            let mut joined = String::new();
            for record in &result.records {
                if let Some(line) = record.get("text").and_then(|v| v.as_str()) {
                    joined.push_str(line);
                    joined.push('\n');
                }
            }
            joined
        } else {
            read_text(cx, &path, encoding.as_deref())?
        };
        emit_text(cx, args, &text)?;
        if args.flag("Wait") {
            follow(cx, args, &path, text.len(), encoding.as_deref())?;
        }
    }
    Ok(())
}

/// Returns the text collected from the gateway result.
fn collect_text(result: &nurt_ps_runtime::GatewayResult) -> String {
    let mut text = String::new();
    for record in &result.records {
        if let Some(part) = record.get("text").and_then(|v| v.as_str()) {
            text.push_str(part);
        }
    }
    text
}

/// Follows the file and writes the new lines.
fn follow(
    cx: &mut dyn CmdletContext,
    args: &Args,
    path: &str,
    mut seen: usize,
    encoding: Option<&str>,
) -> Run {
    while !cx.stopping() {
        std::thread::sleep(std::time::Duration::from_millis(1000));
        let now = read_text(cx, path, encoding)?;
        if now.len() > seen {
            if let Some(fresh) = now.get(seen..) {
                emit_text(cx, args, fresh)?;
            }
            seen = now.len();
        } else if now.len() < seen {
            seen = 0;
        }
    }
    Ok(())
}

/// Collects the input value of the content cmdlet.
fn collect_value(state: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    match args.get("Value") {
        Some(value) => state.push(value.clone()),
        None => {
            if let Some(input) = cx.input() {
                state.push(input.clone());
            }
        }
    }
    Ok(())
}

/// Returns the text of the values for writing to a file.
fn content_text(cx: &mut dyn CmdletContext, values: &[Value], no_newline: bool) -> String {
    let separator = newline(cx.platform());
    let mut parts: Vec<String> = Vec::new();
    for value in values {
        for item in items_of(value) {
            parts.push(cx.to_text(&item));
        }
    }
    if no_newline {
        parts.concat()
    } else {
        let mut text = String::new();
        for part in parts {
            text.push_str(&part);
            text.push_str(separator);
        }
        text
    }
}

/// Writes the values to the target files.
fn write_content(
    cx: &mut dyn CmdletContext,
    values: &[Value],
    args: &Args,
    mode: &str,
    action: &str,
) -> Run {
    let text = content_text(cx, values, args.flag("NoNewline"));
    let encoding = args.text(cx, "Encoding");
    let paths = target_paths(cx, args, false)?;
    for path in paths {
        write_text(cx, &path, &text, mode, encoding.as_deref(), action)?;
        if args.flag("PassThru") {
            let lines: Vec<Value> = split_lines(&text).into_iter().map(Value::from).collect();
            cx.write_enumerated(lines)?;
        }
    }
    Ok(())
}

/// Finishes the Set-Content cmdlet.
fn set_content_done(state: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    write_content(cx, state, args, "overwrite", "Set Content")
}

/// Finishes the Add-Content cmdlet.
fn add_content_done(state: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    write_content(cx, state, args, "append", "Add Content")
}

/// Implements the Clear-Content cmdlet.
fn clear_content_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let paths = target_paths(cx, args, true)?;
    for path in paths {
        write_text(cx, &path, "", "overwrite", None, "Clear Content")?;
    }
    Ok(())
}

/// Renders the items as text of the requested width.
fn render_items(cx: &mut dyn CmdletContext, items: &[Value], width: Option<i64>) -> String {
    let plain = items.iter().all(|item| {
        matches!(
            item,
            Value::String(_)
                | Value::Int32(_)
                | Value::Int64(_)
                | Value::Double(_)
                | Value::Bool(_)
                | Value::Char(_)
        )
    });
    if !plain {
        let mut arguments = Vec::new();
        if let Some(width) = width {
            arguments.push(Value::from("-Width"));
            arguments.push(Value::Int32(i32::try_from(width).unwrap_or(120)));
        }
        if let Ok(output) = cx
            .session()
            .invoke_command("Out-String", arguments, items.to_vec())
            && let Some(first) = output.first()
        {
            return cx.to_text(first);
        }
    }
    let separator = newline(cx.platform());
    let mut text = String::new();
    for item in items {
        text.push_str(&cx.to_text(item));
        text.push_str(separator);
    }
    text
}

/// Finishes the Out-File cmdlet.
fn out_file_done(state: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let literal = args.text(cx, "LiteralPath");
    let (text, is_literal) = match (literal, args.text(cx, "FilePath")) {
        (Some(literal), _) => (literal, true),
        (None, Some(path)) => (path, false),
        (None, None) => {
            return Err(RuntimeError::argument(
                "Cannot process the command because the FilePath parameter is missing.",
            )
            .with_id("ParameterBindingException"));
        }
    };
    let expanded = expand_one(cx, &text, is_literal)?;
    let Some(path) = expanded.paths.first().cloned() else {
        return Err(not_found(&expanded.pattern));
    };
    let mut body = render_items(cx, state, args.int("Width"));
    if args.flag("NoNewline") {
        while body.ends_with('\n') || body.ends_with('\r') {
            body.pop();
        }
    }
    let mode = if args.flag("Append") {
        "append"
    } else if args.flag("NoClobber") {
        "create"
    } else {
        "overwrite"
    };
    let encoding = args.text(cx, "Encoding");
    write_text(
        cx,
        &path,
        &body,
        mode,
        encoding.as_deref(),
        "Output to File",
    )
}

/// Implements the Get-FileHash cmdlet.
fn file_hash_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    if args.has("InputStream") {
        return Err(unsupported("Get-FileHash -InputStream"));
    }
    let algorithm = args
        .text(cx, "Algorithm")
        .unwrap_or_else(|| "SHA256".to_owned());
    let engine_name = match algorithm.to_ascii_uppercase().as_str() {
        "SHA1" => "sha1",
        "SHA256" => "sha256",
        "SHA512" => "sha512",
        "MD5" => "md5",
        "SHA384" => return Err(unsupported("The hash algorithm SHA384")),
        _ => return Err(bad_value("Algorithm", &algorithm)),
    };
    let paths = target_paths(cx, args, false)?;
    let platform = cx.platform();
    for path in paths {
        let program = Prog::new("hash")
            .arg(&path)
            .opt_raw("algorithm", engine_name);
        let result = run_nurt(cx, &program.text(), false)?;
        for record in &result.records {
            cx.write_object(file_hash_object(platform, record))?;
        }
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
