// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::format
// Responsibility:   The formatting engine: tables, lists, wide lists and default views.
// Dependencies:     unicode width tables of the standard library only
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The formatting engine.
//!
//! `Out-Default` formats the objects a script writes: scalars print as text,
//! objects as a table when they have at most four properties and as a list
//! when they have more, with the views PowerShell ships for dates, time
//! spans, hashtables, files, processes and services. `Format-Table`,
//! `Format-List` and `Format-Wide` use the same engine with explicit
//! properties.

use std::sync::Arc;

use crate::numfmt;
use crate::psobject::PsMember;
use crate::types::MemberKind;
use crate::value::{PsHashtable, Value};

/// The kind of view to produce.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ViewKind {
    /// Table up to four properties, list from five.
    Default,
    /// Always a table.
    Table,
    /// Always a list.
    List,
    /// A single property in columns.
    Wide,
}

/// A property selected for a view: a name and how to read it.
#[derive(Clone)]
pub(crate) struct Column {
    /// Header text.
    pub(crate) header: String,
    /// Property to read; `None` when `expression` computes the value.
    pub(crate) property: Option<String>,
    /// Script block that computes the value.
    pub(crate) expression: Option<Value>,
    /// Format string applied to the value.
    pub(crate) format: Option<String>,
    /// Fixed width.
    pub(crate) width: Option<usize>,
    /// Alignment override.
    pub(crate) right: Option<bool>,
}

/// Options of the format cmdlets.
#[derive(Clone)]
pub(crate) struct FormatOptions {
    /// The view.
    pub(crate) kind: ViewKind,
    /// Selected properties; empty for the default ones.
    pub(crate) columns: Vec<Column>,
    /// `-HideTableHeaders`.
    pub(crate) hide_headers: bool,
    /// `-GroupBy`.
    pub(crate) group_by: Option<Column>,
    /// Width of the output; the host width when `None`.
    pub(crate) width: Option<usize>,
    /// `-Wrap`.
    pub(crate) wrap: bool,
    /// `-Column` of `Format-Wide`.
    pub(crate) wide_columns: Option<usize>,
}

impl Default for FormatOptions {
    /// Returns the default format options.
    fn default() -> Self {
        FormatOptions {
            kind: ViewKind::Default,
            columns: Vec::new(),
            hide_headers: false,
            group_by: None,
            width: None,
            wrap: false,
            wide_columns: None,
        }
    }
}

/// Returns the display width of the text.
fn display_width(text: &str) -> usize {
    text.chars()
        .map(|c| {
            let code = c as u32;
            if code < 0x20 {
                0
            } else if (0x1100..=0x115F).contains(&code)
                || (0x2E80..=0xA4CF).contains(&code)
                || (0xAC00..=0xD7A3).contains(&code)
                || (0xF900..=0xFAFF).contains(&code)
                || (0xFE30..=0xFE6F).contains(&code)
                || (0xFF00..=0xFF60).contains(&code)
                || (0xFFE0..=0xFFE6).contains(&code)
                || (0x1F300..=0x1FAFF).contains(&code)
            {
                2
            } else if (0x0300..=0x036F).contains(&code) || code == 0x200B {
                0
            } else {
                1
            }
        })
        .sum()
}

/// Truncates the text to the width.
fn truncate_to(text: &str, width: usize) -> String {
    if display_width(text) <= width {
        return text.to_owned();
    }
    if width == 0 {
        return String::new();
    }
    let mut result = String::new();
    let mut used = 0;
    for c in text.chars() {
        let w = display_width(&c.to_string());
        if used + w + 1 > width {
            break;
        }
        result.push(c);
        used += w;
    }
    result.push('\u{2026}');
    result
}

/// Pads the text to the width.
fn pad(text: &str, width: usize, right: bool) -> String {
    let length = display_width(text);
    if length >= width {
        return text.to_owned();
    }
    let padding = " ".repeat(width - length);
    if right {
        format!("{padding}{text}")
    } else {
        format!("{text}{padding}")
    }
}

/// A group of objects shown by one view.
struct Group {
    key: String,
    items: Vec<Value>,
}

impl crate::interp::Interp {
    /// The text of a value inside a table cell or a list entry.
    pub(crate) fn cell_text(&mut self, value: &Value) -> String {
        match value {
            Value::Null | Value::AutomationNull => String::new(),
            Value::DateTime(date) => {
                numfmt::format_datetime("G", date.ticks, date.kind()).unwrap_or_default()
            }
            Value::Array(array) => {
                let items = array.to_vec();
                let mut parts = Vec::with_capacity(items.len());
                for item in &items {
                    parts.push(self.cell_text(item));
                }
                format!("{{{}}}", parts.join(", "))
            }
            Value::Hashtable(_) => self.text_of(value),
            Value::Instance(instance) => {
                let instance = instance.clone();
                match instance.enumerate(self) {
                    Some(items) => {
                        let mut parts = Vec::with_capacity(items.len());
                        for item in &items {
                            parts.push(self.cell_text(item));
                        }
                        format!("{{{}}}", parts.join(", "))
                    }
                    None => self.text_of(value),
                }
            }
            other => self.text_of(other),
        }
    }

    /// Returns whether the value is printed as a scalar.
    fn is_scalar_for_output(&self, value: &Value) -> bool {
        match value {
            Value::Object(object) => match object.base_value() {
                Some(base) => {
                    let has_view = object.members().iter().any(|m| {
                        matches!(m, PsMember::MemberSet { name, .. } if name.eq_ignore_ascii_case("PSStandardMembers"))
                    });
                    !has_view && self.is_scalar_for_output(&base)
                }
                None => false,
            },
            Value::Instance(_) | Value::Hashtable(_) => false,
            _ => true,
        }
    }

    /// Returns the names of the properties of the value.
    fn property_names_of(&mut self, value: &Value) -> Vec<String> {
        match value {
            Value::Object(object) => {
                for member in object.members() {
                    if let PsMember::MemberSet { name, members } = &member
                        && name.eq_ignore_ascii_case("PSStandardMembers")
                    {
                        for inner in members {
                            if let PsMember::PropertySet { name, properties } = inner
                                && name.eq_ignore_ascii_case("DefaultDisplayPropertySet")
                            {
                                return properties.clone();
                            }
                        }
                    }
                }
                let mut names: Vec<String> = object
                    .members()
                    .iter()
                    .filter(|m| m.is_property())
                    .map(|m| m.name().to_owned())
                    .collect();
                if let Some(base) = object.base_value()
                    && names.is_empty()
                {
                    names = self.property_names_of(&base);
                }
                names
            }
            Value::Instance(instance) => instance
                .members()
                .into_iter()
                .filter(|m| {
                    matches!(m.kind, MemberKind::Property | MemberKind::Field) && !m.is_static
                })
                .map(|m| m.name)
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Returns the key of the type of the value.
    fn type_key(&mut self, value: &Value) -> String {
        match value {
            Value::Object(object) if object.is_custom() => {
                let names = object.type_names();
                let properties = self.property_names_of(value);
                format!(
                    "{}|{}",
                    names.first().cloned().unwrap_or_default(),
                    properties.join(",")
                )
            }
            Value::Hashtable(_) => "hashtable".to_owned(),
            Value::Instance(instance) => instance.ps_type().full_name().to_owned(),
            Value::Type(_) => "type".to_owned(),
            Value::DateTime(_) => "datetime".to_owned(),
            Value::TimeSpan(_) => "timespan".to_owned(),
            other => other.type_name().unwrap_or_default(),
        }
    }

    /// Reads the value of the column of the item.
    fn read_column(&mut self, item: &Value, column: &Column) -> Value {
        if let Some(Value::ScriptBlock(block)) = &column.expression {
            return match self.invoke_script_block_values(block, Some(item.clone()), Vec::new()) {
                Ok(output) => crate::eval::value_of_output(output),
                Err(_) => Value::Null,
            };
        }
        match &column.property {
            Some(name) => match self.try_get_member(item, name) {
                Ok(Some(value)) => value,
                _ => Value::Null,
            },
            None => Value::Null,
        }
    }

    /// Returns the text of the column of the item.
    fn column_text(&mut self, item: &Value, column: &Column) -> String {
        let value = self.read_column(item, column);
        if let Some(format) = &column.format {
            let args = vec![value.clone()];
            if let Ok(text) =
                crate::operators::format_string(&format!("{{0:{format}}}"), &args, self)
            {
                return text;
            }
        }
        self.cell_text(&value)
    }

    /// Returns whether the column holds numbers.
    fn column_is_numeric(&mut self, items: &[Value], column: &Column) -> bool {
        if let Some(right) = column.right {
            return right;
        }
        for item in items {
            let value = self.read_column(item, column);
            if value.is_null() {
                continue;
            }
            return value.is_numeric();
        }
        false
    }

    /// Returns the default columns of the items.
    fn default_columns(&mut self, items: &[Value]) -> Vec<Column> {
        let Some(first) = items.first() else {
            return Vec::new();
        };
        let names = self.property_names_of(first);
        names
            .into_iter()
            .map(|name| Column {
                header: name.clone(),
                property: Some(name),
                expression: None,
                format: None,
                width: None,
                right: None,
            })
            .collect()
    }

    /// Expands the wildcard columns of the request.
    fn wildcard_columns(&mut self, items: &[Value], requested: &[Column]) -> Vec<Column> {
        let mut result = Vec::new();
        let available = items
            .first()
            .map(|first| self.property_names_of(first))
            .unwrap_or_default();
        for column in requested {
            match &column.property {
                Some(name) if name.contains('*') || name.contains('?') => {
                    for candidate in &available {
                        if crate::operators::wildcard_match(name, candidate, true) {
                            result.push(Column {
                                header: candidate.clone(),
                                property: Some(candidate.clone()),
                                expression: None,
                                format: None,
                                width: None,
                                right: None,
                            });
                        }
                    }
                }
                _ => result.push(column.clone()),
            }
        }
        result
    }

    /// Returns the known view of the items.
    fn known_view(&mut self, items: &[Value]) -> Option<(Vec<Column>, Option<String>)> {
        let first = items.first()?;
        let Value::Instance(instance) = first else {
            return None;
        };
        let type_name = instance.ps_type().full_name().to_owned();
        let lower = type_name.to_ascii_lowercase();
        let column = |header: &str, width: usize, right: bool| Column {
            header: header.to_owned(),
            property: Some(header.to_owned()),
            expression: None,
            format: None,
            width: Some(width),
            right: Some(right),
        };
        if lower == "system.io.fileinfo"
            || lower == "system.io.directoryinfo"
            || lower == "system.io.filesysteminfo"
        {
            return Some((
                vec![
                    column("Mode", 7, false),
                    column("LastWriteTime", 26, true),
                    column("Length", 14, true),
                    column("Name", 0, false),
                ],
                Some("Directory".to_owned()),
            ));
        }
        if lower == "system.diagnostics.process" {
            return Some((
                vec![
                    column("NPM(K)", 7, true),
                    column("PM(M)", 8, true),
                    column("WS(M)", 10, true),
                    column("CPU(s)", 10, true),
                    column("Id", 7, true),
                    column("SI", 3, true),
                    column("ProcessName", 0, false),
                ],
                None,
            ));
        }
        if lower == "system.serviceprocess.servicecontroller" {
            return Some((
                vec![
                    column("Status", 8, false),
                    column("Name", 18, false),
                    column("DisplayName", 0, false),
                ],
                None,
            ));
        }
        None
    }

    /// Returns the text of a special cell.
    fn special_cell(&mut self, item: &Value, column: &Column) -> String {
        let name = column.header.as_str();
        let Value::Instance(instance) = item else {
            return self.column_text(item, column);
        };
        match name {
            "LastWriteTime" => match self.try_get_member(item, "LastWriteTime") {
                Ok(Some(Value::DateTime(date))) => {
                    let day =
                        numfmt::format_datetime("d", date.ticks, date.kind()).unwrap_or_default();
                    let time =
                        numfmt::format_datetime("t", date.ticks, date.kind()).unwrap_or_default();
                    format!("{day:>10} {time:>8}")
                }
                _ => String::new(),
            },
            "Length" => {
                let type_name = instance.ps_type().full_name().to_ascii_lowercase();
                if type_name.ends_with("directoryinfo") {
                    return String::new();
                }
                self.column_text(item, column)
            }
            "Mode" => match self.try_get_member(item, "Mode") {
                Ok(Some(value)) if !value.is_null() => self.text_of(&value),
                _ => String::new(),
            },
            "NPM(K)" | "PM(M)" | "WS(M)" => {
                let (property, divisor, decimals) = match name {
                    "NPM(K)" => ("NonpagedSystemMemorySize64", 1024.0, 0),
                    "PM(M)" => ("PagedMemorySize64", 1_048_576.0, 2),
                    _ => ("WorkingSet64", 1_048_576.0, 2),
                };
                let value = match self.try_get_member(item, property) {
                    Ok(Some(value)) => crate::convert::float_of(&value).unwrap_or(0.0),
                    _ => 0.0,
                };
                if decimals == 0 {
                    format!(
                        "{}",
                        num_traits::AsPrimitive::<i64>::as_((value / divisor).round())
                    )
                } else {
                    format!("{:.2}", value / divisor)
                }
            }
            "CPU(s)" => match self.try_get_member(item, "CPU") {
                Ok(Some(value)) if !value.is_null() => {
                    format!("{:.2}", crate::convert::float_of(&value).unwrap_or(0.0))
                }
                _ => String::new(),
            },
            "Id" | "SI" | "ProcessName" => {
                let property = if name == "SI" { "SessionId" } else { name };
                match self.try_get_member(item, property) {
                    Ok(Some(value)) => self.cell_text(&value),
                    _ => String::new(),
                }
            }
            _ => self.column_text(item, column),
        }
    }

    /// A table of `items`.
    fn render_table(
        &mut self,
        items: &[Value],
        columns: &[Column],
        options: &FormatOptions,
        special: bool,
        width: usize,
    ) -> String {
        let mut rows: Vec<Vec<String>> = Vec::with_capacity(items.len());
        for item in items {
            let mut row = Vec::with_capacity(columns.len());
            for column in columns {
                let text = if special {
                    self.special_cell(item, column)
                } else {
                    self.column_text(item, column)
                };
                row.push(text.replace(['\r', '\n'], " "));
            }
            rows.push(row);
        }
        let mut right: Vec<bool> = Vec::with_capacity(columns.len());
        for column in columns {
            let numeric = if special {
                column.right.unwrap_or(false)
            } else {
                self.column_is_numeric(items, column)
            };
            right.push(numeric);
        }
        let mut widths: Vec<usize> = columns
            .iter()
            .enumerate()
            .map(|(index, column)| {
                let header = display_width(&column.header);
                let content = rows
                    .iter()
                    .map(|row| row.get(index).map_or(0, |cell| display_width(cell)))
                    .max()
                    .unwrap_or(0);
                match column.width {
                    Some(fixed) if fixed > 0 => fixed.max(header),
                    _ => header.max(content),
                }
            })
            .collect();
        let separators = columns.len().saturating_sub(1);
        let mut total: usize = widths.iter().sum::<usize>() + separators;
        while total > width && !options.wrap {
            let widest = widths
                .iter()
                .enumerate()
                .filter(|(_, w)| **w > 4)
                .max_by_key(|(_, w)| **w)
                .map(|(i, _)| i);
            match widest {
                Some(index) => {
                    if let Some(shrunk) = widths.get_mut(index) {
                        *shrunk -= 1;
                        total -= 1;
                    }
                }
                None => break,
            }
        }
        let mut text = String::new();
        text.push('\n');
        if !options.hide_headers {
            let mut header_line = String::new();
            let mut dash_line = String::new();
            for (index, column) in columns.iter().enumerate() {
                if index > 0 {
                    header_line.push(' ');
                    dash_line.push(' ');
                }
                let column_width = widths.get(index).copied().unwrap_or(0);
                let aligned_right = right.get(index).copied().unwrap_or(false);
                let header = truncate_to(&column.header, column_width);
                let dashes = "-".repeat(display_width(&header));
                header_line.push_str(&pad(&header, column_width, aligned_right));
                dash_line.push_str(&pad(&dashes, column_width, aligned_right));
            }
            text.push_str(header_line.trim_end());
            text.push('\n');
            text.push_str(dash_line.trim_end());
            text.push('\n');
        }
        for row in &rows {
            let mut line = String::new();
            for (index, cell) in row.iter().enumerate() {
                if index > 0 {
                    line.push(' ');
                }
                let column_width = widths.get(index).copied().unwrap_or(0);
                let aligned_right = right.get(index).copied().unwrap_or(false);
                let shown = truncate_to(cell, column_width);
                line.push_str(&pad(&shown, column_width, aligned_right));
            }
            text.push_str(line.trim_end());
            text.push('\n');
        }
        text.push('\n');
        text
    }

    /// A list of `items`.
    fn render_list(&mut self, items: &[Value], columns: &[Column]) -> String {
        let label_width = columns
            .iter()
            .map(|c| display_width(&c.header))
            .max()
            .unwrap_or(0);
        let mut text = String::from("\n");
        for item in items {
            for column in columns {
                let value_text = self.column_text(item, column).replace("\r\n", "\n");
                let mut lines = value_text.lines();
                let first = lines.next().unwrap_or("");
                let label = pad(&column.header, label_width, false);
                text.push_str(&format!("{label} : {first}\n"));
                for line in lines {
                    text.push_str(&format!("{} {}\n", " ".repeat(label_width + 2), line));
                }
            }
            text.push('\n');
        }
        text
    }

    /// Renders the items in the wide view.
    fn render_wide(
        &mut self,
        items: &[Value],
        columns: &[Column],
        options: &FormatOptions,
        width: usize,
    ) -> String {
        let column = columns.first().cloned().unwrap_or(Column {
            header: "Name".to_owned(),
            property: Some("Name".to_owned()),
            expression: None,
            format: None,
            width: None,
            right: None,
        });
        let texts: Vec<String> = items
            .iter()
            .map(|item| self.column_text(item, &column))
            .collect();
        let widest = texts.iter().map(|t| display_width(t)).max().unwrap_or(1);
        let column_width = widest + 1;
        let per_row = options
            .wide_columns
            .unwrap_or_else(|| (width / column_width).max(1))
            .max(1);
        let mut text = String::from("\n");
        for chunk in texts.chunks(per_row) {
            let mut line = String::new();
            for entry in chunk {
                line.push_str(&pad(entry, column_width, false));
            }
            text.push_str(line.trim_end());
            text.push('\n');
        }
        text.push('\n');
        text
    }

    /// Renders the view of the hashtables.
    fn hashtable_view(&mut self, items: &[PsHashtable]) -> String {
        let mut text = String::new();
        for table in items {
            let entries = table.entries();
            let mut rows = Vec::new();
            for (key, value) in &entries {
                rows.push((self.cell_text(key), self.cell_text(value)));
            }
            let name_width = rows
                .iter()
                .map(|(k, _)| display_width(k))
                .max()
                .unwrap_or(0)
                .max(30);
            text.push('\n');
            text.push_str(&format!("{} Value\n", pad("Name", name_width, false)));
            text.push_str(&format!("{} -----\n", pad("----", name_width, false)));
            for (key, value) in rows {
                let value = value.replace(['\r', '\n'], " ");
                text.push_str(format!("{} {}\n", pad(&key, name_width, false), value).trim_end());
                text.push('\n');
            }
            text.push('\n');
        }
        text
    }

    /// Renders the view of the types.
    fn type_view(&mut self, types: &[crate::types::TypeRef]) -> String {
        let mut rows = Vec::new();
        for ty in types {
            let name = ty.full_name();
            let short = name.rsplit('.').next().unwrap_or(name).to_owned();
            let base = ty
                .base_type()
                .map(|b| b.full_name().to_owned())
                .unwrap_or_default();
            let serial = matches!(
                ty.kind(),
                crate::types::TypeKind::ValueType | crate::types::TypeKind::Enum
            );
            rows.push((short, base, serial));
        }
        let name_width = rows
            .iter()
            .map(|r| r.0.chars().count())
            .max()
            .unwrap_or(4)
            .max(4);
        let mut text = String::from("\n");
        text.push_str(&format!(
            "IsPublic IsSerial {} BaseType\n",
            pad("Name", name_width, false)
        ));
        text.push_str(&format!(
            "-------- -------- {} --------\n",
            pad("----", name_width, false)
        ));
        for (short, base, serial) in rows {
            let serial_text = if serial { "True" } else { "False" };
            let line = format!(
                "{:<8} {:<8} {} {}",
                "True",
                serial_text,
                pad(&short, name_width, false),
                base
            );
            text.push_str(line.trim_end());
            text.push('\n');
        }
        text.push('\n');
        text
    }

    /// Renders the time span in the list view.
    fn timespan_list(&mut self, span: crate::value::PsTimeSpan) -> String {
        let value = Value::TimeSpan(span);
        let object = crate::psobject::PsObject::custom();
        for name in [
            "Days",
            "Hours",
            "Minutes",
            "Seconds",
            "Milliseconds",
            "Ticks",
            "TotalDays",
            "TotalHours",
            "TotalMinutes",
            "TotalSeconds",
            "TotalMilliseconds",
        ] {
            let item = self
                .try_get_member(&value, name)
                .ok()
                .flatten()
                .unwrap_or(Value::Null);
            object.set_note(name, item);
        }
        let holder = Value::Object(Arc::new(object));
        let columns = self.default_columns(std::slice::from_ref(&holder));
        self.render_list(std::slice::from_ref(&holder), &columns)
    }

    /// Formats the groups of the items.
    fn format_groups(
        &mut self,
        groups: Vec<Group>,
        options: &FormatOptions,
        width: usize,
    ) -> String {
        let mut output = String::new();
        for group in groups {
            if group.key == "scalar" {
                for item in &group.items {
                    output.push_str(&self.scalar_text(item));
                    output.push('\n');
                }
                continue;
            }
            output.push_str(&self.format_group(&group.items, options, width));
        }
        output
    }

    /// Formats a sequence of objects with the given options.
    pub(crate) fn format_with(&mut self, values: &[Value], options: &FormatOptions) -> String {
        let width = options.width.unwrap_or_else(|| self.host.width());
        let mut output = String::new();
        let mut groups: Vec<Group> = Vec::new();
        for value in values {
            if matches!(value, Value::Null | Value::AutomationNull) {
                continue;
            }
            if let Some(text) = format_text_of(value) {
                let pending = std::mem::take(&mut groups);
                output.push_str(&self.format_groups(pending, options, width));
                output.push_str(&text);
                continue;
            }
            let scalar = self.is_scalar_for_output(value) && options.columns.is_empty();
            let key = if scalar {
                "scalar".to_owned()
            } else {
                self.type_key(value)
            };
            match groups.last_mut() {
                Some(group) if group.key == key && key != "scalar" => {
                    group.items.push(value.clone())
                }
                _ => groups.push(Group {
                    key,
                    items: vec![value.clone()],
                }),
            }
        }
        output.push_str(&self.format_groups(groups, options, width));
        output
    }

    /// Shows one object of the success stream through the host, batching
    /// objects of the same shape into one table.
    pub(crate) fn display_object(&mut self, value: Value) {
        if matches!(value, Value::Null | Value::AutomationNull) {
            return;
        }
        if let Some(text) = format_text_of(&value) {
            self.flush_display();
            self.host.write(crate::context::HostStream::Output, &text);
            return;
        }
        if self.is_scalar_for_output(&value) {
            self.flush_display();
            let text = self.format_default(std::slice::from_ref(&value));
            self.host.write(crate::context::HostStream::Output, &text);
            return;
        }
        if let Some(first) = self.display_pending.first().cloned() {
            let before = self.type_key(&first);
            let now = self.type_key(&value);
            if before != now {
                self.flush_display();
            }
        }
        self.display_pending.push(value);
    }

    /// Writes the batch of objects waiting to be shown.
    pub(crate) fn flush_display(&mut self) {
        if self.display_pending.is_empty() {
            return;
        }
        let items = std::mem::take(&mut self.display_pending);
        let text = self.format_default(&items);
        if !text.is_empty() {
            self.host.write(crate::context::HostStream::Output, &text);
        }
    }

    /// Returns the text of the scalar value.
    fn scalar_text(&mut self, value: &Value) -> String {
        match value {
            Value::DateTime(date) => {
                numfmt::format_datetime("F", date.ticks, date.kind()).unwrap_or_default()
            }
            Value::ScriptBlock(block) => crate::convert::script_block_text(block),
            other => self.text_of(other),
        }
    }

    /// Formats the group of the items.
    fn format_group(&mut self, items: &[Value], options: &FormatOptions, width: usize) -> String {
        let Some(first) = items.first() else {
            return String::new();
        };
        if let Some(error_text) = self.error_record_text(first, items) {
            return error_text;
        }
        if options.columns.is_empty() && options.kind == ViewKind::Default {
            match first {
                Value::TimeSpan(_) => {
                    let mut text = String::new();
                    for item in items {
                        if let Value::TimeSpan(span) = item {
                            text.push_str(&self.timespan_list(*span));
                        }
                    }
                    return text;
                }
                Value::Hashtable(_) => {
                    let tables: Vec<PsHashtable> = items
                        .iter()
                        .filter_map(|v| {
                            if let Value::Hashtable(t) = v {
                                Some(t.clone())
                            } else {
                                None
                            }
                        })
                        .collect();
                    return self.hashtable_view(&tables);
                }
                Value::Type(_) => {
                    let types: Vec<crate::types::TypeRef> = items
                        .iter()
                        .filter_map(|v| {
                            if let Value::Type(t) = v {
                                Some(t.clone())
                            } else {
                                None
                            }
                        })
                        .collect();
                    return self.type_view(&types);
                }
                Value::Instance(instance) => {
                    if let Some(entries) = instance.dictionary_entries() {
                        let table = PsHashtable::new(true);
                        for (key, value) in entries {
                            table.insert(key, value);
                        }
                        return self.hashtable_view(&[table]);
                    }
                }
                Value::DateTime(_) => {
                    let mut text = String::new();
                    for item in items {
                        text.push_str(&self.scalar_text(item));
                        text.push('\n');
                    }
                    return text;
                }
                _ => {}
            }
        }
        if options.columns.is_empty()
            && let Value::Object(object) = first
            && object
                .type_names()
                .first()
                .is_some_and(|n| n == "Microsoft.PowerShell.Commands.MemberDefinition")
        {
            let mut forced = options.clone();
            forced.columns = vec![
                crate::format::column("Name"),
                crate::format::column("MemberType"),
                crate::format::column("Definition"),
            ];
            forced.group_by = Some(crate::format::column("TypeName"));
            forced.kind = ViewKind::Table;
            return self.format_group(items, &forced, width);
        }
        let known = if options.columns.is_empty() {
            self.known_view(items)
        } else {
            None
        };
        let (columns, special, group_property) = match known {
            Some((columns, group)) => (columns, true, group),
            None => {
                let columns = if options.columns.is_empty() {
                    self.default_columns(items)
                } else {
                    self.wildcard_columns(items, &options.columns)
                };
                (columns, false, None)
            }
        };
        if columns.is_empty() {
            let mut text = String::new();
            for item in items {
                text.push_str(&self.scalar_text(item));
                text.push('\n');
            }
            return text;
        }
        let kind = match options.kind {
            ViewKind::Default => {
                if columns.len() <= 4 || special {
                    ViewKind::Table
                } else {
                    ViewKind::List
                }
            }
            other => other,
        };
        let mut text = String::new();
        if special && group_property.is_some() {
            let mut buckets: Vec<(String, Vec<Value>)> = Vec::new();
            for item in items {
                let directory = self.directory_of(item);
                match buckets.last_mut() {
                    Some((name, bucket)) if *name == directory => bucket.push(item.clone()),
                    _ => buckets.push((directory, vec![item.clone()])),
                }
            }
            for (directory, bucket) in buckets {
                text.push('\n');
                text.push_str(&format!("    Directory: {directory}\n"));
                text.push_str(&self.render_table(&bucket, &columns, options, true, width));
            }
            return text;
        }
        if let Some(group_by) = &options.group_by {
            let mut buckets: Vec<(String, Vec<Value>)> = Vec::new();
            for item in items {
                let key = self.column_text(item, group_by);
                match buckets.iter_mut().find(|(name, _)| *name == key) {
                    Some((_, bucket)) => bucket.push(item.clone()),
                    None => buckets.push((key, vec![item.clone()])),
                }
            }
            for (key, bucket) in buckets {
                text.push('\n');
                text.push_str(&format!("   {}: {key}\n", group_by.header));
                text.push_str(&self.render_view(kind, &bucket, &columns, options, special, width));
            }
            return text;
        }
        self.render_view(kind, items, &columns, options, special, width)
    }

    /// Renders the items in the view kind.
    fn render_view(
        &mut self,
        kind: ViewKind,
        items: &[Value],
        columns: &[Column],
        options: &FormatOptions,
        special: bool,
        width: usize,
    ) -> String {
        match kind {
            ViewKind::List => self.render_list(items, columns),
            ViewKind::Wide => self.render_wide(items, columns, options, width),
            _ => self.render_table(items, columns, options, special, width),
        }
    }

    /// Returns the directory of the item.
    fn directory_of(&mut self, item: &Value) -> String {
        for name in ["PSParentPath", "DirectoryName", "Parent"] {
            if let Ok(Some(value)) = self.try_get_member(item, name)
                && !value.is_null()
            {
                let text = self.text_of(&value);
                return text
                    .strip_prefix("Microsoft.PowerShell.Core\\FileSystem::")
                    .unwrap_or(&text)
                    .to_owned();
            }
        }
        String::new()
    }

    /// Returns the text of the error record.
    fn error_record_text(&mut self, first: &Value, items: &[Value]) -> Option<String> {
        crate::errors::error_of_value(first)?;
        let mut text = String::new();
        for item in items {
            if let Some(error) = crate::errors::error_of_value(item) {
                let command = crate::errors::command_of_value(item);
                text.push_str(&crate::errors::concise_view(
                    &error,
                    command.as_deref(),
                    false,
                ));
            }
        }
        Some(text)
    }

    /// Formats objects as `Out-Default` shows them.
    pub(crate) fn format_default(&mut self, values: &[Value]) -> String {
        self.format_with(values, &FormatOptions::default())
    }

    /// The text of a value for a file or a string: strings as they are,
    /// objects formatted, without the final line break.
    pub(crate) fn display_text(&mut self, value: &Value) -> String {
        match value {
            Value::String(text) => text.to_string(),
            other => {
                let text = self.format_default(std::slice::from_ref(other));
                text.trim_matches('\n').to_owned()
            }
        }
    }
}

/// A column that reads the property `name`.
pub(crate) fn column(name: &str) -> Column {
    Column {
        header: name.to_owned(),
        property: Some(name.to_owned()),
        expression: None,
        format: None,
        width: None,
        right: None,
    }
}

/// Text a `Format-*` cmdlet produced; `Out-Default` writes it unchanged.
#[derive(Debug)]
pub(crate) struct FormatText {
    text: String,
    ty: crate::types::TypeRef,
}

/// The value of formatted text.
pub(crate) fn format_text_value(text: String) -> Value {
    Value::Instance(Arc::new(FormatText {
        text,
        ty: crate::lang_types::plain_type_direct(
            "Microsoft.PowerShell.Commands.Internal.Format.FormatStartData",
        ),
    }))
}

/// Returns the formatted text of the value.
fn format_text_of(value: &Value) -> Option<String> {
    if let Value::Instance(instance) = value
        && let Some(formatted) = instance.as_any().downcast_ref::<FormatText>()
    {
        return Some(formatted.text.clone());
    }
    None
}

impl crate::instance::NetInstance for FormatText {
    /// Returns the type of the object.
    fn ps_type(&self) -> crate::types::TypeRef {
        self.ty.clone()
    }

    /// Returns the object for downcasting.
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    /// Returns the value of the property.
    fn get_property(
        &self,
        _name: &str,
        _cx: &mut dyn crate::context::CallContext,
    ) -> Result<Option<Value>, crate::error::RuntimeError> {
        Ok(None)
    }

    /// Invokes the method of the object.
    fn invoke_method(
        &self,
        _name: &str,
        _args: &[Value],
        _cx: &mut dyn crate::context::CallContext,
    ) -> Result<Option<Value>, crate::error::RuntimeError> {
        Ok(None)
    }

    /// Returns the text of the object.
    fn to_text(&self, _cx: &mut dyn crate::context::CallContext) -> String {
        self.text.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::{display_width, pad, truncate_to};

    /// Covers the case: padding and truncation.
    #[test]
    fn padding_and_truncation() {
        assert_eq!(pad("ab", 4, false), "ab  ");
        assert_eq!(pad("ab", 4, true), "  ab");
        assert_eq!(truncate_to("abcdef", 4), "abc\u{2026}");
        assert_eq!(display_width("abc"), 3);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
