// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::utility::csv
// Responsibility:   ConvertTo-Csv, ConvertFrom-Csv, Export-Csv and Import-Csv.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `ConvertTo-Csv`, `ConvertFrom-Csv`, `Export-Csv` and `Import-Csv`.
//!
//! The text is the text of PowerShell 7: every field in double quotes
//! (`-UseQuotes Always`), no `#TYPE` line unless `-IncludeTypeInformation`,
//! quotes inside a field doubled.

use std::sync::Arc;

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::{CmdletContext, CommandRegistry, Platform, PsObject, RuntimeError, Value};

use crate::paths::expand_one;
use crate::support::{
    Args, Flow, Run, Spec, collect_input, input_object, literal_path_param, newline, not_found, p,
    sw,
};
use crate::utility::content::{read_text, write_text};
use crate::values::{get_member, member_names};

const MODULE: &str = "Microsoft.PowerShell.Utility";

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    register_delimiter(registry, platform);
    register_convertfrom_csv(registry, platform);
}

/// Performs the step of `register` that covers `Delimiter`.
fn register_delimiter(registry: &mut CommandRegistry, platform: Platform) {
    let writer_params = |with_path: bool| {
        let mut list = vec![
            input_object(),
            p("Delimiter", "char").position(if with_path { 1 } else { 0 }),
            sw("UseCulture"),
            sw("IncludeTypeInformation"),
            sw("NoTypeInformation"),
            p("QuoteFields", "string[]"),
            p("UseQuotes", "string").one_of(&["Always", "Never", "AsNeeded"]),
            sw("NoHeader"),
        ];
        if with_path {
            list.push(p("Path", "string").position(0));
            list.push(literal_path_param());
            list.push(sw("Append"));
            list.push(sw("Force"));
            list.push(sw("NoClobber"));
            list.push(p("Encoding", "string"));
        }
        list
    };

    Spec::new(
        "ConvertTo-Csv",
        MODULE,
        "Converts objects into a series of character-separated value (CSV) strings.",
    )
    .params(writer_params(false))
    .add(registry, platform, || {
        Flow::boxed(Vec::<Value>::new(), collect_input, to_csv_done)
    });

    Spec::new(
        "Export-Csv",
        MODULE,
        "Converts objects into a series of CSV strings and saves them in a file.",
    )
    .should_process(ConfirmImpact::Medium)
    .params(writer_params(true))
    .add(registry, platform, || {
        Flow::boxed(Vec::<Value>::new(), collect_input, export_csv_done)
    });
}

/// Performs the step of `register` that covers `ConvertFrom-Csv`.
fn register_convertfrom_csv(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new("ConvertFrom-Csv", MODULE, "Converts object properties in character-separated value (CSV) format into CSV versions of the original objects.")
        .params(vec![
            p("InputObject", "string[]").mandatory().from_pipeline(),
            p("Delimiter", "char").position(1),
            sw("UseCulture"),
            p("Header", "string[]").position(2),
        ])
        .add(registry, platform, || {
            Flow::boxed(Vec::<String>::new(), from_csv_step, from_csv_done)
        });

    Spec::new(
        "Import-Csv",
        MODULE,
        "Creates table-like custom objects from the items in a CSV file.",
    )
    .params(vec![
        p("Path", "string[]").position(0).from_property(),
        literal_path_param(),
        p("Delimiter", "char").position(1),
        sw("UseCulture"),
        p("Header", "string[]"),
        p("Encoding", "string"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), import_csv_step, crate::support::nothing)
    });
}

/// Returns the delimiter of the arguments.
fn delimiter_of(cx: &mut dyn CmdletContext, args: &Args) -> char {
    args.text(cx, "Delimiter")
        .and_then(|text| text.chars().next())
        .unwrap_or(',')
}

/// How fields are quoted.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Quoting {
    Always,
    Never,
    AsNeeded,
}

/// Quotes the field according to the quoting mode.
fn quote_field(field: &str, delimiter: char, mode: Quoting) -> String {
    let needs = match mode {
        Quoting::Always => true,
        Quoting::Never => false,
        Quoting::AsNeeded => {
            field.contains(delimiter)
                || field.contains('"')
                || field.contains('\n')
                || field.contains('\r')
        }
    };
    if needs {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_owned()
    }
}

/// Returns the type line of the item.
fn type_line(item: &Value) -> String {
    let name = match item {
        Value::Object(object) => object
            .type_names()
            .first()
            .cloned()
            .unwrap_or_else(|| "System.Management.Automation.PSCustomObject".to_owned()),
        other => other
            .type_name()
            .unwrap_or_else(|| "System.Object".to_owned()),
    };
    format!("#TYPE {name}")
}

/// The CSV lines of the objects.
fn csv_lines(
    cx: &mut dyn CmdletContext,
    items: &[Value],
    args: &Args,
) -> Result<Vec<String>, RuntimeError> {
    let delimiter = delimiter_of(cx, args);
    let separator = delimiter.to_string();
    let mode = match args
        .text(cx, "UseQuotes")
        .as_deref()
        .map(str::to_ascii_lowercase)
    {
        Some(text) if text == "never" => Quoting::Never,
        Some(text) if text == "asneeded" => Quoting::AsNeeded,
        _ => Quoting::Always,
    };
    let quote_only = args.texts(cx, "QuoteFields");
    let mut lines: Vec<String> = Vec::new();
    let Some(first) = items.first() else {
        return Ok(lines);
    };
    let scalar_item = !matches!(
        first,
        Value::Object(_) | Value::Hashtable(_) | Value::Instance(_)
    );
    let columns: Vec<String> = if scalar_item {
        vec!["Length".to_owned()]
    } else {
        member_names(first)
    };
    let quote_column = |name: &str| -> Quoting {
        if quote_only.is_empty() {
            mode
        } else if quote_only.iter().any(|q| q.eq_ignore_ascii_case(name)) {
            Quoting::Always
        } else {
            Quoting::Never
        }
    };
    if args.flag("IncludeTypeInformation") {
        lines.push(type_line(first));
    }
    if !args.flag("NoHeader") {
        let header: Vec<String> = columns
            .iter()
            .map(|name| quote_field(name, delimiter, quote_column(name)))
            .collect();
        lines.push(header.join(&separator));
    }
    for item in items {
        let mut fields: Vec<String> = Vec::new();
        for column in &columns {
            let value = if scalar_item {
                Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    cx.to_text(item).encode_utf16().count(),
                ))
            } else {
                get_member(cx, item, column)?.unwrap_or(Value::Null)
            };
            let text = if value.is_null() {
                String::new()
            } else {
                cx.to_text(&value)
            };
            fields.push(quote_field(&text, delimiter, quote_column(column)));
        }
        lines.push(fields.join(&separator));
    }
    Ok(lines)
}

/// Finishes the ConvertTo-Csv cmdlet.
fn to_csv_done(items: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    for line in csv_lines(cx, items, args)? {
        cx.write_object(Value::from(line))?;
    }
    Ok(())
}

/// Finishes the Export-Csv cmdlet.
fn export_csv_done(items: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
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
    let append = args.flag("Append");
    let mut lines = csv_lines(cx, items, args)?;
    if append {
        let mut skip = 0;
        if args.flag("IncludeTypeInformation") {
            skip += 1;
        }
        if !args.flag("NoHeader") {
            skip += 1;
        }
        let skip = skip.min(lines.len());
        lines.drain(..skip);
    }
    let separator = newline(cx.platform());
    let mut body = String::new();
    for line in lines {
        body.push_str(&line);
        body.push_str(separator);
    }
    let mode = if append {
        "append"
    } else if args.flag("NoClobber") {
        "create"
    } else {
        "overwrite"
    };
    let encoding = args.text(cx, "Encoding");
    write_text(cx, &path, &body, mode, encoding.as_deref(), "Export-Csv")
}

/// Splits CSV text into records of fields; quoted fields may hold the
/// delimiter and line breaks, and `""` is a quote.
pub(crate) fn split_csv(text: &str, delimiter: char) -> Vec<Vec<String>> {
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut was_quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        if quoted {
            if character == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    quoted = false;
                }
            } else {
                field.push(character);
            }
            continue;
        }
        if character == '"' && field.is_empty() && !was_quoted {
            quoted = true;
            was_quoted = true;
        } else if character == delimiter {
            record.push(std::mem::take(&mut field));
            was_quoted = false;
        } else if character == '\r' || character == '\n' {
            if character == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            record.push(std::mem::take(&mut field));
            was_quoted = false;
            records.push(std::mem::take(&mut record));
        } else {
            field.push(character);
        }
    }
    if !field.is_empty() || !record.is_empty() || was_quoted {
        record.push(field);
        records.push(record);
    }
    records
}

/// Objects of a CSV text: the first record names the properties unless
/// `header` is given.
pub(crate) fn csv_objects(text: &str, delimiter: char, header: Option<Vec<String>>) -> Vec<Value> {
    let mut records = split_csv(text, delimiter);
    if records
        .first()
        .and_then(|record| record.first())
        .is_some_and(|field| field.starts_with("#TYPE "))
    {
        records.remove(0);
    }
    records.retain(|record| !matches!(record.as_slice(), [only] if only.is_empty()));
    let names: Vec<String> = match header {
        Some(names) => names,
        None => {
            if records.is_empty() {
                return Vec::new();
            }
            records.remove(0)
        }
    };
    let names: Vec<String> = names
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            if name.is_empty() {
                format!("H{}", index + 1)
            } else {
                name
            }
        })
        .collect();
    let mut objects = Vec::new();
    for record in records {
        let mut properties: Vec<(String, Value)> = Vec::new();
        for (index, name) in names.iter().enumerate() {
            let value = match record.get(index) {
                Some(field) => Value::from(field.as_str()),
                None => Value::Null,
            };
            if !properties
                .iter()
                .any(|(existing, _)| existing.eq_ignore_ascii_case(name))
            {
                properties.push((name.clone(), value));
            }
        }
        objects.push(Value::Object(Arc::new(PsObject::with_properties(
            properties,
        ))));
    }
    objects
}

/// Collects the input text of the ConvertFrom-Csv cmdlet.
fn from_csv_step(state: &mut Vec<String>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let value = match args.get("InputObject") {
        Some(value) => value.clone(),
        None => match cx.input() {
            Some(value) => value.clone(),
            None => return Ok(()),
        },
    };
    for item in crate::values::items_of(&value) {
        state.push(cx.to_text(&item));
    }
    Ok(())
}

/// Finishes the ConvertFrom-Csv cmdlet.
fn from_csv_done(state: &mut Vec<String>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let delimiter = delimiter_of(cx, args);
    let header = if args.has("Header") {
        Some(args.texts(cx, "Header"))
    } else {
        None
    };
    let text = state.join("\n");
    for object in csv_objects(&text, delimiter, header) {
        cx.write_object(object)?;
    }
    Ok(())
}

/// Implements the Import-Csv cmdlet.
fn import_csv_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let delimiter = delimiter_of(cx, args);
    let header = if args.has("Header") {
        Some(args.texts(cx, "Header"))
    } else {
        None
    };
    let encoding = args.text(cx, "Encoding");
    let literal = args.texts(cx, "LiteralPath");
    let (texts, is_literal) = if literal.is_empty() {
        (args.texts(cx, "Path"), false)
    } else {
        (literal, true)
    };
    for text in texts {
        let expanded = expand_one(cx, &text, is_literal)?;
        if expanded.paths.is_empty() {
            cx.write_error(not_found(&expanded.pattern))?;
            continue;
        }
        for path in expanded.paths {
            let content = read_text(cx, &path, encoding.as_deref())?;
            for object in csv_objects(&content, delimiter, header.clone()) {
                cx.write_object(object)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Quoting, quote_field, split_csv};

    /// Covers the case: records with quotes delimiters and line breaks.
    #[test]
    fn records_with_quotes_delimiters_and_line_breaks() {
        let records = split_csv("a,\"b,c\",\"d\"\"e\"\n1,2,3\r\n\"x\ny\",,z", ',');
        assert_eq!(
            records,
            vec![
                vec!["a".to_owned(), "b,c".to_owned(), "d\"e".to_owned()],
                vec!["1".to_owned(), "2".to_owned(), "3".to_owned()],
                vec!["x\ny".to_owned(), String::new(), "z".to_owned()],
            ]
        );
    }

    /// Covers the case: quoting modes.
    #[test]
    fn quoting_modes() {
        assert_eq!(quote_field("a\"b", ',', Quoting::Always), "\"a\"\"b\"");
        assert_eq!(quote_field("a,b", ',', Quoting::AsNeeded), "\"a,b\"");
        assert_eq!(quote_field("ab", ',', Quoting::AsNeeded), "ab");
        assert_eq!(quote_field("a,b", ',', Quoting::Never), "a,b");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
