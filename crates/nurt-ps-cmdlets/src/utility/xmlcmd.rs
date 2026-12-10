// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::utility::xmlcmd
// Responsibility:   ConvertTo-Xml, Export-Clixml and Import-Clixml.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `ConvertTo-Xml`, `Export-Clixml` and `Import-Clixml`.

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::{CmdletContext, CommandRegistry, Platform, RuntimeError, Value};

use crate::clixml::{from_clixml, to_clixml_with, xml_escape};
use crate::paths::expand_one;
use crate::support::{
    Args, Flow, Run, Spec, collect_input, input_object, literal_path_param, newline, not_found,
    nothing, p, sw,
};
use crate::utility::content::{read_text, write_text};
use crate::values::{get_member, member_names};

const MODULE: &str = "Microsoft.PowerShell.Utility";

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "ConvertTo-Xml",
        MODULE,
        "Creates an XML-based representation of an object.",
    )
    .params(vec![
        input_object().position(0),
        p("Depth", "int"),
        sw("NoTypeInformation"),
        p("As", "string").one_of(&["Stream", "String", "Document"]),
    ])
    .add(registry, platform, || {
        Flow::boxed(Vec::<Value>::new(), collect_input, to_xml_done)
    });

    Spec::new(
        "Export-Clixml",
        MODULE,
        "Creates an XML-based representation of an object or objects and stores it in a file.",
    )
    .should_process(ConfirmImpact::Medium)
    .params(vec![
        p("Path", "string").position(0),
        literal_path_param(),
        p("Depth", "int"),
        input_object(),
        sw("Force"),
        sw("NoClobber"),
        p("Encoding", "string"),
    ])
    .add(registry, platform, || {
        Flow::boxed(Vec::<Value>::new(), collect_input, export_clixml_done)
    });

    Spec::new(
        "Import-Clixml",
        MODULE,
        "Imports a CLIXML file and creates corresponding objects.",
    )
    .params(vec![
        p("Path", "string[]").position(0),
        literal_path_param(),
        sw("IncludeTotalCount"),
        p("Skip", "int"),
        p("First", "int"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), import_clixml_step, nothing)
    });
}

#[allow(
    clippy::too_many_arguments,
    reason = "the call passes every part of the request as its own argument"
)]
/// Converts the value to an XML element.
fn object_xml(
    cx: &mut dyn CmdletContext,
    value: &Value,
    tag: &str,
    name: Option<&str>,
    typed: bool,
    depth: i64,
    level: usize,
    out: &mut String,
) -> Result<(), RuntimeError> {
    let indent = "  ".repeat(level);
    let mut attributes = String::new();
    if let Some(name) = name {
        attributes.push_str(&format!(" Name=\"{}\"", xml_escape(name)));
    }
    if typed && let Some(type_name) = value.type_name() {
        attributes.push_str(&format!(" Type=\"{}\"", xml_escape(&type_name)));
    }
    let names = match value {
        Value::Object(_) | Value::Hashtable(_) | Value::Instance(_) => member_names(value),
        _ => Vec::new(),
    };
    if names.is_empty() || depth <= 0 {
        let text = if value.is_null() {
            String::new()
        } else {
            cx.to_text(value)
        };
        out.push_str(&format!(
            "{indent}<{tag}{attributes}>{}</{tag}>\n",
            xml_escape(&text)
        ));
        return Ok(());
    }
    out.push_str(&format!("{indent}<{tag}{attributes}>\n"));
    for property in names {
        let stored = get_member(cx, value, &property)?.unwrap_or(Value::Null);
        object_xml(
            cx,
            &stored,
            "Property",
            Some(&property),
            typed,
            depth - 1,
            level + 1,
            out,
        )?;
    }
    out.push_str(&format!("{indent}</{tag}>\n"));
    Ok(())
}

/// Finishes the ConvertTo-Xml cmdlet.
fn to_xml_done(items: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let depth = args.int("Depth").unwrap_or(2);
    let typed = !args.flag("NoTypeInformation");
    let mode = args
        .text(cx, "As")
        .unwrap_or_else(|| "Document".to_owned())
        .to_ascii_lowercase();
    if mode == "stream" {
        for item in items.iter() {
            let mut text = String::new();
            object_xml(cx, item, "Object", None, typed, depth, 0, &mut text)?;
            cx.write_object(Value::from(text.trim_end().to_owned()))?;
        }
        return Ok(());
    }
    let mut body = String::new();
    for item in items.iter() {
        object_xml(cx, item, "Object", None, typed, depth, 1, &mut body)?;
    }
    let text = format!("<?xml version=\"1.0\"?>\n<Objects>\n{body}</Objects>");
    cx.write_object(Value::from(text))
}

/// Finishes the Export-Clixml cmdlet.
fn export_clixml_done(items: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let literal = args.text(cx, "LiteralPath");
    let (text, is_literal) = match (literal, args.text(cx, "Path")) {
        (Some(path), _) => (path, true),
        (None, Some(path)) => (path, false),
        (None, None) => {
            return Err(RuntimeError::argument(
                "Cannot process the command because the Path parameter is missing.",
            )
            .with_id("ParameterBindingException"));
        }
    };
    let expanded = expand_one(cx, &text, is_literal)?;
    let Some(path) = expanded.paths.first().cloned() else {
        return Err(not_found(&expanded.pattern));
    };
    let depth = usize::try_from(args.int("Depth").unwrap_or(2)).unwrap_or(2);
    let document = {
        let mut text_of = |value: &Value| cx.to_text(value);
        to_clixml_with(items, depth, &mut text_of)
    };
    let body = format!("{document}{}", newline(cx.platform()));
    let mode = if args.flag("NoClobber") {
        "create"
    } else {
        "overwrite"
    };
    let encoding = args.text(cx, "Encoding");
    write_text(cx, &path, &body, mode, encoding.as_deref(), "Export-Clixml")
}

/// Implements the Import-Clixml cmdlet.
fn import_clixml_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let literal = args.texts(cx, "LiteralPath");
    let (texts, is_literal) = if literal.is_empty() {
        (args.texts(cx, "Path"), false)
    } else {
        (literal, true)
    };
    let skip = num_traits::AsPrimitive::<usize>::as_(args.int("Skip").unwrap_or(0).max(0));
    let first = args
        .int("First")
        .map(|n| num_traits::AsPrimitive::<usize>::as_(n.max(0)));
    for text in texts {
        let expanded = expand_one(cx, &text, is_literal)?;
        if expanded.paths.is_empty() {
            cx.write_error(not_found(&expanded.pattern))?;
            continue;
        }
        for path in expanded.paths {
            let content = read_text(cx, &path, None)?;
            let mut values = from_clixml(&content)?;
            if skip > 0 {
                values.drain(..skip.min(values.len()));
            }
            if let Some(first) = first {
                values.truncate(first);
            }
            cx.write_enumerated(values)?;
        }
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
