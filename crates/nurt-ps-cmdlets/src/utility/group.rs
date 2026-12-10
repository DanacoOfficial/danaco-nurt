// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::utility::group
// Responsibility:   Group-Object and Measure-Object.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `Group-Object` and `Measure-Object`.

use nurt_ps_runtime::value::fold_case;
use nurt_ps_runtime::{
    CmdletContext, CommandRegistry, ErrorCategory, Platform, PsHashtable, RuntimeError, Value,
};

use crate::objects::{
    group_info_no_element, group_info_object, measure_info_object, text_measure_object,
};
use crate::support::{Args, Flow, Run, Spec, collect_input, input_object, p, sw};
use crate::utility::sort::{key_values, parse_keys};
use crate::values::num_f64;

const MODULE: &str = "Microsoft.PowerShell.Utility";

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Group-Object",
        MODULE,
        "Groups objects that contain the same value for specified properties.",
    )
    .aliases(&["group"])
    .params(vec![
        input_object(),
        sw("NoElement"),
        sw("AsHashTable").aliases(&["AHT"]),
        sw("AsString"),
        p("Property", "object[]").position(0),
        sw("CaseSensitive"),
        p("Culture", "string"),
    ])
    .add(registry, platform, || {
        Flow::boxed(Vec::<Value>::new(), collect_input, group_done)
    });

    Spec::new("Measure-Object", MODULE, "Calculates the numeric properties of objects, and the characters, words, and lines in string objects.")
        .aliases(&["measure"])
        .params(vec![
            input_object(),
            p("Property", "string[]").position(0),
            sw("Sum"),
            sw("Average"),
            sw("Maximum"),
            sw("Minimum"),
            sw("StandardDeviation"),
            sw("AllStats"),
            sw("Line"),
            sw("Word"),
            sw("Character"),
            sw("IgnoreWhiteSpace"),
        ])
        .add(registry, platform, || {
            Flow::boxed(Vec::<Value>::new(), collect_input, measure_done)
        });
}

struct Group {
    key: String,
    values: Vec<Value>,
    items: Vec<Value>,
}

/// Finishes the Group-Object cmdlet.
fn group_done(items: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let keys = parse_keys(cx, &args.items("Property"))?;
    let case_sensitive = args.flag("CaseSensitive");
    let mut groups: Vec<Group> = Vec::new();
    for item in items.iter() {
        let values = if keys.is_empty() {
            vec![item.clone()]
        } else {
            key_values(cx, item, &keys)?
        };
        let mut texts: Vec<String> = Vec::new();
        for value in &values {
            texts.push(cx.to_text(value));
        }
        let name = texts.join(", ");
        let compare = if case_sensitive {
            name.clone()
        } else {
            fold_case(&name)
        };
        let existing = groups.iter_mut().find(|group| {
            if case_sensitive {
                group.key == compare
            } else {
                fold_case(&group.key) == compare
            }
        });
        match existing {
            Some(group) => group.items.push(item.clone()),
            None => groups.push(Group {
                key: name,
                values,
                items: vec![item.clone()],
            }),
        }
    }
    if args.flag("AsHashTable") {
        let table = PsHashtable::new(false);
        for group in groups {
            let key = match group.values.as_slice() {
                [only] if !args.flag("AsString") => only.clone(),
                _ => Value::from(group.key.clone()),
            };
            table.insert(key, Value::array(group.items));
        }
        return cx.write_object(Value::Hashtable(table));
    }
    for group in groups {
        let object = if args.flag("NoElement") {
            group_info_no_element(&group.key, group.items.len(), group.values)
        } else {
            group_info_object(&group.key, group.items, group.values)
        };
        cx.write_object(object)?;
    }
    Ok(())
}

/// Builds the error for the value that is not numeric.
fn not_numeric(cx: &mut dyn CmdletContext, value: &Value) -> RuntimeError {
    let shown = cx.to_text(value);
    RuntimeError::new(
        "System.Management.Automation.PSInvalidOperationException",
        format!("Input object \"{shown}\" is not numeric."),
    )
    .with_id("NonNumericInputObject")
    .with_category(ErrorCategory::InvalidType)
}

struct Totals {
    count: i32,
    sum: f64,
    maximum: Option<f64>,
    minimum: Option<f64>,
}

/// Returns the counts of lines, words and characters of the text.
fn text_stats(text: &str, ignore_whitespace: bool) -> (i32, i32, i32) {
    let lines = num_traits::AsPrimitive::<i32>::as_(text.lines().count());
    let words = num_traits::AsPrimitive::<i32>::as_(text.split_whitespace().count());
    let characters = if ignore_whitespace {
        num_traits::AsPrimitive::<i32>::as_(text.chars().filter(|c| !c.is_whitespace()).count())
    } else {
        num_traits::AsPrimitive::<i32>::as_(text.chars().count())
    };
    (lines, words, characters)
}

/// Finishes the Measure-Object cmdlet.
fn measure_done(items: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let all = args.flag("AllStats");
    let want_sum = all || args.flag("Sum");
    let want_average = all || args.flag("Average");
    let want_maximum = all || args.flag("Maximum");
    let want_minimum = all || args.flag("Minimum");
    let want_deviation = all || args.flag("StandardDeviation");
    let numeric = want_sum || want_average || want_maximum || want_minimum || want_deviation;
    let properties = args.texts(cx, "Property");
    if args.flag("Line") || args.flag("Word") || args.flag("Character") {
        let mut lines = 0;
        let mut words = 0;
        let mut characters = 0;
        for item in items.iter() {
            let text = cx.to_text(item);
            let (l, w, c) = text_stats(&text, args.flag("IgnoreWhiteSpace"));
            lines += l;
            words += w;
            characters += c;
        }
        let object = text_measure_object(
            args.flag("Line").then_some(lines),
            args.flag("Word").then_some(words),
            args.flag("Character").then_some(characters),
            properties.first().map(String::as_str),
        );
        return cx.write_object(object);
    }
    let targets: Vec<Option<String>> = if properties.is_empty() {
        vec![None]
    } else {
        properties.iter().cloned().map(Some).collect()
    };
    for target in targets {
        let mut totals = Totals {
            count: 0,
            sum: 0.0,
            maximum: None,
            minimum: None,
        };
        let mut numbers: Vec<f64> = Vec::new();
        for item in items.iter() {
            let value = match &target {
                Some(name) => match crate::values::get_member(cx, item, name)? {
                    Some(value) => value,
                    None => continue,
                },
                None => item.clone(),
            };
            if target.is_some() && value.is_null() {
                continue;
            }
            totals.count += 1;
            if !numeric {
                continue;
            }
            match num_f64(&value) {
                Some(number) => {
                    totals.sum += number;
                    totals.maximum = Some(totals.maximum.map_or(number, |m| m.max(number)));
                    totals.minimum = Some(totals.minimum.map_or(number, |m| m.min(number)));
                    numbers.push(number);
                }
                None => {
                    totals.count -= 1;
                    let error = not_numeric(cx, &value);
                    cx.write_error(error)?;
                }
            }
        }
        let measured = numbers.len() as f64;
        let average = if numbers.is_empty() {
            None
        } else {
            Some(totals.sum / measured)
        };
        let deviation = if numbers.len() > 1 {
            let mean = totals.sum / measured;
            let variance: f64 =
                numbers.iter().map(|n| (n - mean) * (n - mean)).sum::<f64>() / (measured - 1.0);
            Some(variance.sqrt())
        } else if numbers.len() == 1 {
            Some(0.0)
        } else {
            None
        };
        let object = measure_info_object(
            totals.count,
            if want_average { average } else { None },
            if want_sum && !numbers.is_empty() {
                Some(totals.sum)
            } else if want_sum {
                Some(0.0)
            } else {
                None
            },
            if want_maximum { totals.maximum } else { None },
            if want_minimum { totals.minimum } else { None },
            if want_deviation { deviation } else { None },
            target.as_deref(),
        );
        cx.write_object(object)?;
    }
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
