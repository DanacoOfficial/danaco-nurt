// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::utility::sort
// Responsibility:   Implements the Sort-Object cmdlet: ordering of pipeline objects by properties, with the switches for direction, case and uniqueness.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `Sort-Object`.

use std::cmp::Ordering;

use nurt_ps_runtime::{CallContext, CmdletContext, CommandRegistry, Platform, RuntimeError, Value};

use crate::support::{Args, Flow, Run, Spec, collect_input, input_object, p, sw};
use crate::values::{collapse, get_member};

const MODULE: &str = "Microsoft.PowerShell.Utility";

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new("Sort-Object", MODULE, "Sorts objects by property values.")
        .aliases(&["sort"])
        .params(vec![
            input_object(),
            p("Property", "object[]").position(0),
            sw("Descending"),
            sw("Unique"),
            p("Top", "int"),
            p("Bottom", "int"),
            sw("CaseSensitive"),
            p("Culture", "string"),
            sw("Stable"),
        ])
        .add(registry, platform, || {
            Flow::boxed(Vec::<Value>::new(), collect_input, sort_done)
        });
}

/// Compares two values the way `Sort-Object` does: `$null` sorts first and
/// values that cannot be compared are compared as text.
pub(crate) fn compare_values(
    cx: &mut dyn CallContext,
    left: &Value,
    right: &Value,
    case_sensitive: bool,
) -> Ordering {
    match (left.is_null(), right.is_null()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Less,
        (false, true) => return Ordering::Greater,
        (false, false) => {}
    }
    match cx.compare(left, right, case_sensitive) {
        Ok(order) => order,
        Err(_) => {
            let a = cx.to_text(left);
            let b = cx.to_text(right);
            if case_sensitive {
                a.cmp(&b)
            } else {
                a.to_lowercase().cmp(&b.to_lowercase())
            }
        }
    }
}

/// One sort or grouping key: an expression (a property name or a script
/// block) and the direction a hashtable gave it.
pub(crate) struct SortKey {
    pub(crate) expression: Value,
    pub(crate) descending: Option<bool>,
}

/// Returns the flag of the property definition.
fn flag_of(table: &nurt_ps_runtime::PsHashtable, names: &[&str]) -> Option<bool> {
    for name in names {
        if let Some(value) = table.get_str(name) {
            return Some(matches!(
                value,
                Value::Bool(true) | Value::Switch(true) | Value::Int32(1)
            ));
        }
    }
    None
}

/// Reads the `-Property` values: names, script blocks and hashtables
/// with `Expression` and `Descending`.
pub(crate) fn parse_keys(
    cx: &mut dyn CmdletContext,
    properties: &[Value],
) -> Result<Vec<SortKey>, RuntimeError> {
    let mut keys = Vec::new();
    for property in properties {
        match property {
            Value::Hashtable(table) => {
                let expression = table
                    .get_str("expression")
                    .or_else(|| table.get_str("e"))
                    .unwrap_or(Value::Null);
                let descending = match flag_of(table, &["descending", "d"]) {
                    Some(flag) => Some(flag),
                    None => flag_of(table, &["ascending", "a"]).map(|ascending| !ascending),
                };
                keys.push(SortKey {
                    expression,
                    descending,
                });
            }
            other => keys.push(SortKey {
                expression: other.clone(),
                descending: None,
            }),
        }
    }
    let _ = cx;
    Ok(keys)
}

/// The values of the keys for one item.
pub(crate) fn key_values(
    cx: &mut dyn CmdletContext,
    item: &Value,
    keys: &[SortKey],
) -> Result<Vec<Value>, RuntimeError> {
    let mut values = Vec::new();
    for key in keys {
        let value = match &key.expression {
            Value::ScriptBlock(block) => {
                collapse(cx.invoke_script_block(block, None, Some(item.clone()), Vec::new())?)
            }
            Value::Null => Value::Null,
            other => {
                let name = cx.to_text(other);
                get_member(cx, item, &name)?.unwrap_or(Value::Null)
            }
        };
        values.push(value);
    }
    Ok(values)
}

/// Finishes the Sort-Object cmdlet.
fn sort_done(items: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let case_sensitive = args.flag("CaseSensitive");
    let descending_all = args.flag("Descending");
    let keys = parse_keys(cx, &args.items("Property"))?;
    let mut rows: Vec<(Vec<Value>, Value)> = Vec::with_capacity(items.len());
    for item in items.iter() {
        let values = if keys.is_empty() {
            vec![item.clone()]
        } else {
            key_values(cx, item, &keys)?
        };
        rows.push((values, item.clone()));
    }
    let directions: Vec<bool> = if keys.is_empty() {
        vec![descending_all]
    } else {
        keys.iter()
            .map(|key| key.descending.unwrap_or(descending_all))
            .collect()
    };
    rows.sort_by(|left, right| {
        for (index, descending) in directions.iter().enumerate() {
            let (Some(left_value), Some(right_value)) = (left.0.get(index), right.0.get(index))
            else {
                continue;
            };
            let order = compare_values(cx, left_value, right_value, case_sensitive);
            if order != Ordering::Equal {
                return if *descending { order.reverse() } else { order };
            }
        }
        Ordering::Equal
    });
    if args.flag("Unique") {
        let mut kept: Vec<(Vec<Value>, Value)> = Vec::new();
        for row in rows {
            let duplicate = match kept.last() {
                Some(previous) => {
                    let mut same = true;
                    for (before, current) in previous.0.iter().zip(&row.0) {
                        if compare_values(cx, before, current, case_sensitive) != Ordering::Equal {
                            same = false;
                            break;
                        }
                    }
                    same
                }
                None => false,
            };
            if !duplicate {
                kept.push(row);
            }
        }
        rows = kept;
    }
    if let Some(top) = args.int("Top") {
        rows.truncate(num_traits::AsPrimitive::<usize>::as_(top.max(0)));
    } else if let Some(bottom) = args.int("Bottom") {
        let count = num_traits::AsPrimitive::<usize>::as_(bottom.max(0));
        if rows.len() > count {
            rows.drain(..rows.len() - count);
        }
    }
    for (_, item) in rows {
        cx.write_object(item)?;
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
