// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::utility::select
// Responsibility:   Select-Object and Get-Unique.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `Select-Object` and `Get-Unique`.

use std::collections::{HashSet, VecDeque};
use std::sync::Arc;

use nurt_ps_runtime::{
    CallContext, CmdletContext, CommandRegistry, ErrorCategory, Platform, PsObject, RuntimeError,
    Value,
};

use crate::support::{Args, Flow, Run, Spec, current_input, input_object, nothing, p, sw};
use crate::values::{
    collapse, expand_property, fingerprint, get_member, has_wildcard, items_of, member_names,
    wildcard_match,
};

const MODULE: &str = "Microsoft.PowerShell.Utility";

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Select-Object",
        MODULE,
        "Selects objects or object properties.",
    )
    .aliases(&["select"])
    .params(vec![
        input_object(),
        p("Property", "object[]").position(0),
        p("ExcludeProperty", "string[]"),
        p("ExpandProperty", "string"),
        sw("Unique"),
        p("Last", "int"),
        p("First", "int"),
        p("Skip", "int"),
        p("SkipLast", "int"),
        sw("Wait"),
        p("Index", "int[]"),
    ])
    .add(registry, platform, || {
        Flow::boxed(SelectState::default(), select_step, select_done)
    });

    Spec::new(
        "Get-Unique",
        MODULE,
        "Returns the unique items from a sorted list.",
    )
    .aliases(&["gu"])
    .params(vec![
        input_object(),
        sw("AsString"),
        sw("CaseInsensitive"),
        sw("OnType"),
    ])
    .add(registry, platform, || {
        Flow::boxed(UniqueState::default(), unique_step, nothing)
    });
}

/// Adds the property unless a property of the same name exists.
fn push_unique(selected: &mut Vec<(String, Value)>, name: String, value: Value) {
    if !selected
        .iter()
        .any(|(existing, _)| existing.eq_ignore_ascii_case(&name))
    {
        selected.push((name, value));
    }
}

#[derive(Default)]
struct SelectState {
    seen: i64,
    emitted: i64,
    tail: VecDeque<Value>,
    held: VecDeque<Value>,
    uniques: HashSet<String>,
}

/// Returns the label of the property definition.
fn label_of(table: &nurt_ps_runtime::PsHashtable, names: &[&str]) -> Option<Value> {
    for name in names {
        if let Some(value) = table.get_str(name) {
            return Some(value);
        }
    }
    None
}

/// Evaluates the expression for the item.
fn evaluate_expression(
    cx: &mut dyn CmdletContext,
    expression: &Value,
    item: &Value,
) -> Result<Value, RuntimeError> {
    match expression {
        Value::ScriptBlock(block) => {
            let output = cx.invoke_script_block(block, None, Some(item.clone()), Vec::new())?;
            Ok(collapse(output))
        }
        other => {
            let name = cx.to_text(other);
            Ok(get_member(cx, item, &name)?.unwrap_or(Value::Null))
        }
    }
}

/// Returns whether the name matches an excluded pattern.
fn excluded(patterns: &[String], name: &str) -> bool {
    patterns.iter().any(|pattern| {
        if has_wildcard(pattern) {
            wildcard_match(pattern, name)
        } else {
            pattern.eq_ignore_ascii_case(name)
        }
    })
}

/// Builds the object of `Select-Object -Property`: the selected properties
/// in order, calculated properties from hashtables, without the excluded
/// ones.
pub(crate) fn project_properties(
    cx: &mut dyn CmdletContext,
    item: &Value,
    properties: &[Value],
    exclude: &[String],
) -> Result<Value, RuntimeError> {
    let mut selected: Vec<(String, Value)> = Vec::new();
    if properties.is_empty() {
        for name in member_names(item) {
            if excluded(exclude, &name) {
                continue;
            }
            let value = get_member(cx, item, &name)?.unwrap_or(Value::Null);
            push_unique(&mut selected, name, value);
        }
    }
    for property in properties {
        match property {
            Value::Hashtable(table) => {
                let label = label_of(table, &["name", "n", "label", "l"]);
                let expression = label_of(table, &["expression", "e"]);
                let label_text = match &label {
                    Some(value) => cx.to_text(value),
                    None => {
                        return Err(RuntimeError::new(
                            "System.Management.Automation.PSArgumentException",
                            "The calculated property needs a Name (or Label) and an Expression.",
                        )
                        .with_id("NewObjectPropertyNameMissing")
                        .with_category(ErrorCategory::InvalidArgument));
                    }
                };
                let value = match &expression {
                    Some(expression) => evaluate_expression(cx, expression, item)?,
                    None => get_member(cx, item, &label_text)?.unwrap_or(Value::Null),
                };
                push_unique(&mut selected, label_text, value);
            }
            Value::ScriptBlock(_) => {
                let value = evaluate_expression(cx, property, item)?;
                let name = cx.to_text(property);
                push_unique(&mut selected, name, value);
            }
            other => {
                let pattern = cx.to_text(other);
                for name in expand_property(item, &pattern) {
                    if excluded(exclude, &name) {
                        continue;
                    }
                    let value = get_member(cx, item, &name)?.unwrap_or(Value::Null);
                    let display = if has_wildcard(&pattern) {
                        name.clone()
                    } else {
                        pattern.clone()
                    };
                    push_unique(&mut selected, display, value);
                }
            }
        }
    }
    let object = PsObject::with_properties(selected);
    let original = item
        .type_name()
        .unwrap_or_else(|| "System.Object".to_owned());
    object.insert_type_name(&format!("Selected.{original}"));
    Ok(Value::Object(Arc::new(object)))
}

/// Projects the item to the selected properties.
fn project(
    cx: &mut dyn CmdletContext,
    args: &Args,
    item: &Value,
) -> Result<Vec<Value>, RuntimeError> {
    if let Some(expand) = args.text(cx, "ExpandProperty") {
        return match get_member(cx, item, &expand)? {
            Some(value) => Ok(items_of(&value)),
            None => {
                let shown = cx.to_text(item);
                cx.write_error(
                    RuntimeError::new(
                        "System.Management.Automation.PSArgumentException",
                        format!("Property \"{expand}\" cannot be found in the input {shown}."),
                    )
                    .with_id("ExpandPropertyNotFound")
                    .with_category(ErrorCategory::InvalidArgument),
                )?;
                Ok(Vec::new())
            }
        };
    }
    let properties = args.items("Property");
    let exclude = args.texts(cx, "ExcludeProperty");
    if properties.is_empty() && exclude.is_empty() {
        return Ok(vec![item.clone()]);
    }
    Ok(vec![project_properties(cx, item, &properties, &exclude)?])
}

/// Emits the projection of `item`; returns how many objects were written.
fn emit(
    state: &mut SelectState,
    cx: &mut dyn CmdletContext,
    args: &Args,
    item: &Value,
) -> Result<i64, RuntimeError> {
    let mut written = 0;
    for value in project(cx, args, item)? {
        if args.flag("Unique") {
            let key = fingerprint(cx, &value);
            if !state.uniques.insert(key) {
                continue;
            }
        }
        cx.write_object(value)?;
        written += 1;
    }
    Ok(written)
}

/// Handles the input object of the Select-Object cmdlet.
fn select_step(state: &mut SelectState, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let Some(item) = current_input(cx, args) else {
        return Ok(());
    };
    let position = state.seen;
    state.seen += 1;
    if args.has("Index") {
        let wanted: Vec<i64> = args
            .items("Index")
            .iter()
            .filter_map(crate::values::num_i64)
            .collect();
        if wanted.contains(&position) {
            emit(state, cx, args, &item)?;
        }
        if let Some(max) = wanted.iter().max()
            && position >= *max
        {
            cx.stop_upstream();
        }
        return Ok(());
    }
    if let Some(skip) = args.int("Skip")
        && position < skip
    {
        return Ok(());
    }
    if let Some(last) = args.int("Last") {
        state.tail.push_back(item);
        while num_traits::AsPrimitive::<i64>::as_(state.tail.len()) > last.max(0) {
            state.tail.pop_front();
        }
        return Ok(());
    }
    if let Some(skip_last) = args.int("SkipLast") {
        state.held.push_back(item);
        while num_traits::AsPrimitive::<i64>::as_(state.held.len()) > skip_last.max(0) {
            if let Some(ready) = state.held.pop_front() {
                emit(state, cx, args, &ready)?;
            }
        }
        return Ok(());
    }
    if let Some(first) = args.int("First") {
        if state.emitted >= first {
            cx.stop_upstream();
            return Ok(());
        }
        let written = emit(state, cx, args, &item)?;
        state.emitted += written;
        if state.emitted >= first {
            cx.stop_upstream();
        }
        return Ok(());
    }
    emit(state, cx, args, &item)?;
    Ok(())
}

/// Finishes the Select-Object cmdlet.
fn select_done(state: &mut SelectState, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let items: Vec<Value> = state.tail.drain(..).collect();
    for item in items {
        emit(state, cx, args, &item)?;
    }
    Ok(())
}

#[derive(Default)]
struct UniqueState {
    previous: Option<String>,
    emitted_any: bool,
}

/// Returns the key of the item for the unique selection.
fn unique_key(cx: &mut dyn CallContext, args: &Args, item: &Value) -> String {
    let base = if args.flag("AsString") {
        cx.to_text(item)
    } else {
        fingerprint(cx, item)
    };
    let typed = if args.has("OnType") {
        format!("{}|{base}", item.type_name().unwrap_or_default())
    } else {
        base
    };
    if args.flag("CaseInsensitive") {
        typed.to_lowercase()
    } else {
        typed
    }
}

/// Handles the input object of the unique selection.
fn unique_step(state: &mut UniqueState, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let Some(item) = current_input(cx, args) else {
        return Ok(());
    };
    let key = unique_key(cx, args, &item);
    let same = state.emitted_any && state.previous.as_deref() == Some(key.as_str());
    if !same {
        state.previous = Some(key);
        state.emitted_any = true;
        cx.write_object(item)?;
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
