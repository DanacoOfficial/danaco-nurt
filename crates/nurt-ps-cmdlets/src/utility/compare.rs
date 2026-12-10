// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::utility::compare
// Responsibility:   Compare-Object and Tee-Object.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `Compare-Object` and `Tee-Object`.

use std::sync::Arc;

use nurt_ps_runtime::{
    CallContext, CmdletContext, CommandRegistry, Platform, PsMember, PsObject, Value,
};

use crate::paths::expand_one;
use crate::support::{
    Args, Flow, Run, Spec, current_input, input_object, literal_path_param, p, plain_variable, sw,
};
use crate::utility::content::write_text;
use crate::utility::sort::{key_values, parse_keys};
use crate::values::{custom, fingerprint, items_of};

const MODULE: &str = "Microsoft.PowerShell.Utility";

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new("Compare-Object", MODULE, "Compares two sets of objects.")
        .aliases(&["compare", "diff"])
        .params(vec![
            p("ReferenceObject", "object[]").position(0).mandatory(),
            p("DifferenceObject", "object[]")
                .position(1)
                .mandatory()
                .from_pipeline(),
            p("SyncWindow", "int"),
            p("Property", "object[]").position(2),
            sw("ExcludeDifferent"),
            sw("IncludeEqual"),
            sw("PassThru"),
            p("Culture", "string"),
            sw("CaseSensitive"),
        ])
        .add(registry, platform, || {
            Flow::boxed(Vec::<Value>::new(), diff_collect, compare_done)
        });

    Spec::new(
        "Tee-Object",
        MODULE,
        "Saves command output in a file or variable and also sends it down the pipeline.",
    )
    .aliases(&["tee"])
    .should_process(nurt_ps_runtime::cmdlet::ConfirmImpact::Low)
    .params(vec![
        input_object(),
        p("FilePath", "string").position(0).aliases(&["Path"]),
        literal_path_param(),
        sw("Append"),
        p("Variable", "string"),
    ])
    .add(registry, platform, || {
        Flow::boxed(Vec::<Value>::new(), tee_step, tee_done)
    });
}

/// Collects the input objects of the Compare-Object cmdlet.
fn diff_collect(state: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    if let Some(item) = cx.input() {
        state.push(item.clone());
        return Ok(());
    }
    if state.is_empty() {
        for item in args.items("DifferenceObject") {
            state.push(item);
        }
    }
    Ok(())
}

/// Returns whether the two lists of values are the same.
fn same(
    cx: &mut dyn CallContext,
    left: &[Value],
    right: &[Value],
    case_sensitive: bool,
    by_text: bool,
) -> bool {
    if left.len() != right.len() {
        return false;
    }
    for (a, b) in left.iter().zip(right.iter()) {
        let equal = if by_text
            || matches!(a, Value::Object(object) if object.is_custom())
            || matches!(b, Value::Object(object) if object.is_custom())
        {
            let x = fingerprint(cx, a);
            let y = fingerprint(cx, b);
            if case_sensitive {
                x == y
            } else {
                x.to_lowercase() == y.to_lowercase()
            }
        } else {
            cx.equals(a, b, case_sensitive)
        };
        if !equal {
            return false;
        }
    }
    true
}

/// Returns the item with the side indicator.
fn marked(cx: &mut dyn CmdletContext, item: &Value, indicator: &str) -> Value {
    match item {
        Value::Object(object) => {
            let copy = object.shallow_copy();
            copy.set_note("SideIndicator", Value::from(indicator));
            Value::Object(Arc::new(copy))
        }
        other => {
            let names = vec![
                other
                    .type_name()
                    .unwrap_or_else(|| "System.Object".to_owned()),
                "System.Object".to_owned(),
            ];
            let wrapper = PsObject::wrap(other.clone(), names);
            wrapper.set_member(PsMember::NoteProperty {
                name: "SideIndicator".to_owned(),
                value: Value::from(indicator),
            });
            let _ = cx;
            Value::Object(Arc::new(wrapper))
        }
    }
}

/// Builds the description of the difference for the item.
fn describe(
    cx: &mut dyn CmdletContext,
    args: &Args,
    item: &Value,
    keys: &[Value],
    names: &[String],
    indicator: &str,
) -> Value {
    if args.flag("PassThru") {
        return marked(cx, item, indicator);
    }
    if names.is_empty() {
        return custom(vec![
            ("InputObject", item.clone()),
            ("SideIndicator", Value::from(indicator)),
        ]);
    }
    let mut properties: Vec<(String, Value)> = Vec::new();
    for (name, value) in names.iter().zip(keys.iter()) {
        properties.push((name.clone(), value.clone()));
    }
    properties.push(("SideIndicator".to_owned(), Value::from(indicator)));
    crate::values::custom_owned(properties)
}

/// Compares the collected objects and writes the differences.
fn compare_done(difference: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let reference = args.items("ReferenceObject");
    let difference_items: Vec<Value> = difference.clone();
    let case_sensitive = args.flag("CaseSensitive");
    let window = args.int("SyncWindow").unwrap_or(i64::from(i32::MAX));
    let properties = args.items("Property");
    let keys = parse_keys(cx, &properties)?;
    let names: Vec<String> = keys
        .iter()
        .map(|key| match &key.expression {
            Value::ScriptBlock(_) => "ScriptBlock".to_owned(),
            other => other.to_string(),
        })
        .collect();
    let mut reference_keys: Vec<Vec<Value>> = Vec::new();
    for item in &reference {
        reference_keys.push(if keys.is_empty() {
            vec![item.clone()]
        } else {
            key_values(cx, item, &keys)?
        });
    }
    let mut difference_keys: Vec<Vec<Value>> = Vec::new();
    for item in &difference_items {
        difference_keys.push(if keys.is_empty() {
            vec![item.clone()]
        } else {
            key_values(cx, item, &keys)?
        });
    }
    let mut used = vec![false; difference_items.len()];
    let mut matched_reference = vec![false; reference.len()];
    let mut equal_pairs: Vec<usize> = Vec::new();
    for ((i, left), matched) in reference_keys
        .iter()
        .enumerate()
        .zip(matched_reference.iter_mut())
    {
        for (j, (right, taken)) in difference_keys.iter().zip(used.iter_mut()).enumerate() {
            if *taken
                || (num_traits::AsPrimitive::<i64>::as_(j) - num_traits::AsPrimitive::<i64>::as_(i))
                    .abs()
                    > window
            {
                continue;
            }
            if same(cx, left, right, case_sensitive, false) {
                *taken = true;
                *matched = true;
                equal_pairs.push(j);
                break;
            }
        }
    }
    equal_pairs.sort_unstable();
    if args.flag("IncludeEqual") {
        for j in &equal_pairs {
            if let (Some(item), Some(item_keys)) =
                (difference_items.get(*j), difference_keys.get(*j))
            {
                let object = describe(cx, args, item, item_keys, &names, "==");
                cx.write_object(object)?;
            }
        }
    }
    if !args.flag("ExcludeDifferent") {
        for ((item, item_keys), taken) in difference_items.iter().zip(&difference_keys).zip(&used) {
            if !taken {
                let object = describe(cx, args, item, item_keys, &names, "=>");
                cx.write_object(object)?;
            }
        }
        for ((item, item_keys), matched) in reference
            .iter()
            .zip(&reference_keys)
            .zip(&matched_reference)
        {
            if !matched {
                let object = describe(cx, args, item, item_keys, &names, "<=");
                cx.write_object(object)?;
            }
        }
    }
    Ok(())
}

/// Handles the input object of the Tee-Object cmdlet.
fn tee_step(state: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    if let Some(item) = current_input(cx, args) {
        state.push(item.clone());
        cx.write_object(item)?;
    }
    Ok(())
}

/// Finishes the Tee-Object cmdlet and stores the collected objects.
fn tee_done(state: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    if let Some(name) = args.text(cx, "Variable") {
        let value = match state.as_slice() {
            [] => Value::Null,
            [only] => only.clone(),
            _ => Value::array(state.clone()),
        };
        cx.session().set_variable(&name, value, &plain_variable())?;
    }
    let literal = args.text(cx, "LiteralPath");
    let (text, is_literal) = match (literal, args.text(cx, "FilePath")) {
        (Some(path), _) => (Some(path), true),
        (None, Some(path)) => (Some(path), false),
        (None, None) => (None, false),
    };
    if let Some(text) = text {
        let expanded = expand_one(cx, &text, is_literal)?;
        if let Some(path) = expanded.paths.first() {
            let separator = crate::support::newline(cx.platform());
            let mut body = String::new();
            for item in state.iter() {
                for element in items_of(item) {
                    body.push_str(&cx.to_text(&element));
                    body.push_str(separator);
                }
            }
            let mode = if args.flag("Append") {
                "append"
            } else {
                "overwrite"
            };
            write_text(cx, path, &body, mode, None, "Tee-Object")?;
        }
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
