// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::utility::strings
// Responsibility:   ConvertFrom-StringData, Join-String, ConvertTo-Html, ConvertFrom-Markdown and Show-Markdown.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `ConvertFrom-StringData`, `Join-String`, `ConvertTo-Html`,
//! `ConvertFrom-Markdown` and `Show-Markdown`: conversions of text.

use nurt_ps_runtime::{
    CmdletContext, CommandRegistry, ErrorCategory, Platform, PsHashtable, RuntimeError, Value,
};

use crate::paths::expand_one;
use crate::support::{
    Args, Flow, Run, Spec, collect_input, current_input, input_object, literal_path_param,
    not_found, nothing, p, split_lines, sw,
};
use crate::utility::content::read_text;
use crate::values::{collapse, custom_typed, get_member, member_names};

const MODULE: &str = "Microsoft.PowerShell.Utility";

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    register_convertfrom_stringdata(registry, platform);
    register_convertto_html(registry, platform);
    register_show_markdown(registry, platform);
}

/// Performs the step of `register` that covers `ConvertFrom-StringData`.
fn register_convertfrom_stringdata(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "ConvertFrom-StringData",
        MODULE,
        "Converts a string containing one or more key and value pairs to a hash table.",
    )
    .params(vec![
        p("StringData", "string")
            .position(0)
            .mandatory()
            .from_pipeline(),
        p("Delimiter", "string"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), string_data_step, nothing)
    });

    Spec::new(
        "Join-String",
        MODULE,
        "Combines objects from the pipeline into a single string.",
    )
    .params(vec![
        input_object(),
        p("Property", "object").position(0),
        p("Separator", "string").position(1),
        p("OutputPrefix", "string"),
        p("OutputSuffix", "string"),
        sw("SingleQuote"),
        sw("DoubleQuote"),
        p("FormatString", "string"),
        sw("UseCulture"),
    ])
    .add(registry, platform, || {
        Flow::boxed(Vec::<Value>::new(), collect_input, join_done)
    });
}

/// Performs the step of `register` that covers `ConvertTo-Html`.
fn register_convertto_html(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "ConvertTo-Html",
        MODULE,
        "Converts .NET objects into HTML that can be displayed in a web browser.",
    )
    .params(vec![
        input_object(),
        p("Property", "object[]").position(0),
        p("Body", "string[]").position(1),
        p("Head", "string[]").position(2),
        p("Title", "string").position(3),
        p("As", "string").one_of(&["Table", "List"]),
        p("CssUri", "string"),
        sw("Fragment"),
        p("PostContent", "string[]"),
        p("PreContent", "string[]"),
        p("Meta", "hashtable"),
        p("Charset", "string"),
        p("Transitional", "switch"),
    ])
    .add(registry, platform, || {
        Flow::boxed(Vec::<Value>::new(), collect_input, html_done)
    });

    Spec::new(
        "ConvertFrom-Markdown",
        MODULE,
        "Converts the contents of a string or a file to a MarkdownInfo object.",
    )
    .params(vec![
        p("Path", "string[]").position(0),
        literal_path_param(),
        p("InputObject", "object").from_pipeline(),
        sw("AsVT100EncodedString"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), markdown_step, nothing)
    });
}

/// Performs the step of `register` that covers `Show-Markdown`.
fn register_show_markdown(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Show-Markdown",
        MODULE,
        "Shows a Markdown file or string as text.",
    )
    .params(vec![
        p("Path", "string[]").position(0),
        literal_path_param(),
        p("InputObject", "object").from_pipeline(),
        sw("UseBrowser"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), show_markdown_step, nothing)
    });
}

/// Unescapes the characters of the string data.
fn unescape_data(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(character) = chars.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match chars.peek().copied() {
            Some('\\') => {
                chars.next();
                out.push('\\');
            }
            Some('n') => {
                chars.next();
                out.push('\n');
            }
            Some('r') => {
                chars.next();
                out.push('\r');
            }
            Some('t') => {
                chars.next();
                out.push('\t');
            }
            _ => out.push('\\'),
        }
    }
    out
}

/// Parses `name=value` lines into a hashtable.
///
/// # Errors
///
/// An `InvalidOperation` error for a line without the delimiter or a key
/// that is defined twice.
pub(crate) fn parse_string_data(text: &str, delimiter: &str) -> Result<PsHashtable, RuntimeError> {
    let table = PsHashtable::new(false);
    for raw in split_lines(text) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, value)) = line.split_once(delimiter) else {
            return Err(RuntimeError::new(
                "System.Management.Automation.PSInvalidOperationException",
                format!(
                    "Data item '{line}' in line '{line}' is not in 'name{delimiter}value' format."
                ),
            )
            .with_id("InvalidOperation")
            .with_category(ErrorCategory::InvalidOperation));
        };
        let key = Value::from(name.trim());
        if table.contains_key(&key) {
            return Err(RuntimeError::new(
                "System.Management.Automation.PSInvalidOperationException",
                format!(
                    "Data item '{}' in line '{line}' is already defined.",
                    name.trim()
                ),
            )
            .with_id("InvalidOperation")
            .with_category(ErrorCategory::InvalidOperation));
        }
        table.insert(key, Value::from(unescape_data(value.trim())));
    }
    Ok(table)
}

/// Implements the ConvertFrom-StringData cmdlet.
fn string_data_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let text = match args.text(cx, "StringData") {
        Some(text) => text,
        None => return Ok(()),
    };
    let delimiter = args.text(cx, "Delimiter").unwrap_or_else(|| "=".to_owned());
    let table = parse_string_data(&text, &delimiter)?;
    cx.write_object(Value::Hashtable(table))
}

/// Finishes the Join-String cmdlet.
fn join_done(items: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let separator = match args.text(cx, "Separator") {
        Some(text) => text,
        None => match cx.get_variable("OFS") {
            Some(value) if !value.is_null() => cx.to_text(&value),
            _ => String::new(),
        },
    };
    let property = args.value("Property");
    let format = args.text(cx, "FormatString");
    let mut parts: Vec<String> = Vec::new();
    for item in items.iter() {
        let value = match &property {
            Some(Value::ScriptBlock(block)) => {
                collapse(cx.invoke_script_block(block, None, Some(item.clone()), Vec::new())?)
            }
            Some(other) => {
                let name = cx.to_text(other);
                get_member(cx, item, &name)?.unwrap_or(Value::Null)
            }
            None => item.clone(),
        };
        let mut text = if value.is_null() {
            String::new()
        } else {
            cx.to_text(&value)
        };
        if let Some(format) = &format {
            text = format.replace("{0}", &text);
        }
        if args.flag("SingleQuote") {
            text = format!("'{text}'");
        } else if args.flag("DoubleQuote") {
            text = format!("\"{text}\"");
        }
        parts.push(text);
    }
    let prefix = args.text(cx, "OutputPrefix").unwrap_or_default();
    let suffix = args.text(cx, "OutputSuffix").unwrap_or_default();
    cx.write_object(Value::from(format!(
        "{prefix}{}{suffix}",
        parts.join(&separator)
    )))
}

/// Escapes the special characters of the text for HTML.
fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Finishes the ConvertTo-Html cmdlet.
fn html_done(items: &mut Vec<Value>, cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let list_mode = args
        .text(cx, "As")
        .is_some_and(|text| text.eq_ignore_ascii_case("List"));
    let wanted = args.texts(cx, "Property");
    let mut columns: Vec<String> = Vec::new();
    if let Some(first) = items.first() {
        let available = member_names(first);
        if wanted.is_empty() {
            columns = available;
        } else {
            for pattern in &wanted {
                for name in crate::values::expand_property(first, pattern) {
                    if !columns.iter().any(|c| c.eq_ignore_ascii_case(&name)) {
                        columns.push(name);
                    }
                }
            }
        }
    }
    let mut lines: Vec<String> = Vec::new();
    if !args.flag("Fragment") {
        lines.push("<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Strict//EN\"  \"http://www.w3.org/TR/xhtml1/DTD/xhtml1-strict.dtd\">".to_owned());
        lines.push("<html xmlns=\"http://www.w3.org/1999/xhtml\">".to_owned());
        lines.push("<head>".to_owned());
        for head in args.texts(cx, "Head") {
            lines.push(head);
        }
        let title = args
            .text(cx, "Title")
            .unwrap_or_else(|| "HTML TABLE".to_owned());
        lines.push(format!("<title>{}</title>", html_escape(&title)));
        if let Some(css) = args.text(cx, "CssUri") {
            lines.push(format!(
                "<link rel=\"stylesheet\" type=\"text/css\" href=\"{css}\" />"
            ));
        }
        lines.push("</head><body>".to_owned());
        for body in args.texts(cx, "Body") {
            lines.push(body);
        }
    }
    for pre in args.texts(cx, "PreContent") {
        lines.push(pre);
    }
    if list_mode {
        for item in items.iter() {
            lines.push("<table>".to_owned());
            for column in &columns {
                let stored = get_member(cx, item, column)?.unwrap_or(Value::Null);
                let text = if stored.is_null() {
                    String::new()
                } else {
                    cx.to_text(&stored)
                };
                lines.push(format!(
                    "<tr><td>{}:</td><td>{}</td></tr>",
                    html_escape(column),
                    html_escape(&text)
                ));
            }
            lines.push("</table>".to_owned());
        }
    } else {
        lines.push("<table>".to_owned());
        let mut group = String::from("<colgroup>");
        for _ in &columns {
            group.push_str("<col/>");
        }
        group.push_str("</colgroup>");
        lines.push(group);
        let mut header = String::from("<tr>");
        for column in &columns {
            header.push_str(&format!("<th>{}</th>", html_escape(column)));
        }
        header.push_str("</tr>");
        lines.push(header);
        for item in items.iter() {
            let mut row = String::from("<tr>");
            for column in &columns {
                let stored = get_member(cx, item, column)?.unwrap_or(Value::Null);
                let text = if stored.is_null() {
                    String::new()
                } else {
                    cx.to_text(&stored)
                };
                row.push_str(&format!("<td>{}</td>", html_escape(&text)));
            }
            row.push_str("</tr>");
            lines.push(row);
        }
        lines.push("</table>".to_owned());
    }
    for post in args.texts(cx, "PostContent") {
        lines.push(post);
    }
    if !args.flag("Fragment") {
        lines.push("</body></html>".to_owned());
    }
    for line in lines {
        cx.write_object(Value::from(line))?;
    }
    Ok(())
}

/// Converts the inline markdown of the text to HTML.
fn inline_markdown(text: &str) -> String {
    let escaped = html_escape(text);
    let mut out = String::new();
    let chars: Vec<char> = escaped.chars().collect();
    let mut index = 0;
    while let Some(&current) = chars.get(index) {
        let rest: String = chars.get(index..).unwrap_or_default().iter().collect();
        if let Some(after) = rest.strip_prefix("**")
            && let Some(end) = after.find("**")
        {
            out.push_str(&format!("<strong>{}</strong>", &after[..end]));
            index += 2 + after[..end].chars().count() + 2;
            continue;
        }
        if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
        {
            out.push_str(&format!("<code>{}</code>", &after[..end]));
            index += 1 + after[..end].chars().count() + 1;
            continue;
        }
        if let Some(after) = rest.strip_prefix('*')
            && let Some(end) = after.find('*')
            && end > 0
        {
            out.push_str(&format!("<em>{}</em>", &after[..end]));
            index += 1 + after[..end].chars().count() + 1;
            continue;
        }
        if let Some(after) = rest.strip_prefix('[')
            && let Some(close) = after.find("](")
            && let Some(end) = after[close + 2..].find(')')
        {
            let label = &after[..close];
            let target = &after[close + 2..close + 2 + end];
            out.push_str(&format!("<a href=\"{target}\">{label}</a>"));
            index += 1 + label.chars().count() + 2 + target.chars().count() + 1;
            continue;
        }
        out.push(current);
        index += 1;
    }
    out
}

/// The identifier Markdig gives a heading: lower case letters and digits,
/// other runs of characters become one hyphen.
fn heading_id(title: &str) -> String {
    let mut id = String::new();
    for character in title.chars() {
        if character.is_alphanumeric() {
            id.extend(character.to_lowercase());
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    id.trim_end_matches('-').to_owned()
}

/// Converts Markdown text to HTML: headings, paragraphs, lists, block quotes,
/// code blocks, rules and the inline forms bold, italic, code and links.
pub(crate) fn markdown_to_html(text: &str) -> String {
    let lines = split_lines(text);
    let mut out = String::new();
    let mut paragraph: Vec<String> = Vec::new();
    let mut list: Option<&'static str> = None;
    let mut fence: Option<String> = None;
    let mut code: Vec<String> = Vec::new();
    /// Writes the collected paragraph to the output.
    fn flush(out: &mut String, paragraph: &mut Vec<String>) {
        if !paragraph.is_empty() {
            out.push_str(&format!(
                "<p>{}</p>\n",
                inline_markdown(&paragraph.join("\n"))
            ));
            paragraph.clear();
        }
    }
    /// Closes the open list in the output.
    fn close(out: &mut String, list: &mut Option<&'static str>) {
        if let Some(tag) = list.take() {
            out.push_str(&format!("</{tag}>\n"));
        }
    }
    for line in lines {
        if let Some(language) = fence.clone() {
            if line.trim_start().starts_with("```") {
                let class = if language.is_empty() {
                    String::new()
                } else {
                    format!(" class=\"language-{}\"", html_escape(&language))
                };
                out.push_str(&format!(
                    "<pre><code{class}>{}\n</code></pre>\n",
                    html_escape(&code.join("\n"))
                ));
                code.clear();
                fence = None;
            } else {
                code.push(line);
            }
            continue;
        }
        let trimmed = line.trim();
        if let Some(language) = trimmed.strip_prefix("```") {
            flush(&mut out, &mut paragraph);
            close(&mut out, &mut list);
            fence = Some(language.trim().to_owned());
            continue;
        }
        if trimmed.is_empty() {
            flush(&mut out, &mut paragraph);
            close(&mut out, &mut list);
            continue;
        }
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
            flush(&mut out, &mut paragraph);
            close(&mut out, &mut list);
            let title = trimmed[hashes..].trim();
            out.push_str(&format!(
                "<h{hashes} id=\"{}\">{}</h{hashes}>\n",
                heading_id(title),
                inline_markdown(title)
            ));
            continue;
        }
        if trimmed.len() >= 3 && trimmed.chars().all(|c| c == '-' || c == '*' || c == '_') {
            flush(&mut out, &mut paragraph);
            close(&mut out, &mut list);
            out.push_str("<hr />\n");
            continue;
        }
        if let Some(quote) = trimmed.strip_prefix("> ") {
            flush(&mut out, &mut paragraph);
            close(&mut out, &mut list);
            out.push_str(&format!(
                "<blockquote>\n<p>{}</p>\n</blockquote>\n",
                inline_markdown(quote)
            ));
            continue;
        }
        let bullet = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("+ "));
        let digits = trimmed.chars().take_while(|c| c.is_ascii_digit()).count();
        let ordered = if digits > 0 && trimmed[digits..].starts_with(". ") {
            Some(&trimmed[digits + 2..])
        } else {
            None
        };
        if bullet.is_some() || ordered.is_some() {
            flush(&mut out, &mut paragraph);
            let tag = if bullet.is_some() { "ul" } else { "ol" };
            if list != Some(tag) {
                close(&mut out, &mut list);
                out.push_str(&format!("<{tag}>\n"));
                list = Some(tag);
            }
            let item = bullet.or(ordered).unwrap_or_default();
            out.push_str(&format!("<li>{}</li>\n", inline_markdown(item)));
            continue;
        }
        close(&mut out, &mut list);
        paragraph.push(trimmed.to_owned());
    }
    flush(&mut out, &mut paragraph);
    close(&mut out, &mut list);
    if let Some(language) = fence {
        let _ = language;
        out.push_str(&format!(
            "<pre><code>{}\n</code></pre>\n",
            html_escape(&code.join("\n"))
        ));
    }
    out
}

/// Plain text of Markdown: markers of headings, emphasis and code removed.
pub(crate) fn markdown_to_text(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_fence = false;
    for line in split_lines(text) {
        let trimmed = line.trim_end().to_owned();
        if trimmed.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            out.push(format!("    {trimmed}"));
            continue;
        }
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        let body = if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
            trimmed[hashes..].trim().to_uppercase()
        } else {
            trimmed.clone()
        };
        out.push(body.replace("**", "").replace('`', "").replace("__", ""));
    }
    out
}

/// Returns the markdown texts selected by the arguments.
fn markdown_sources(cx: &mut dyn CmdletContext, args: &Args) -> Result<Vec<String>, RuntimeError> {
    let mut texts: Vec<String> = Vec::new();
    let literal = args.texts(cx, "LiteralPath");
    let (paths, is_literal) = if literal.is_empty() {
        (args.texts(cx, "Path"), false)
    } else {
        (literal, true)
    };
    for path in paths {
        let expanded = expand_one(cx, &path, is_literal)?;
        if expanded.paths.is_empty() {
            cx.write_error(not_found(&expanded.pattern))?;
        }
        for file in expanded.paths {
            texts.push(read_text(cx, &file, None)?);
        }
    }
    if let Some(value) = current_input(cx, args) {
        texts.push(cx.to_text(&value));
    }
    Ok(texts)
}

/// Implements the ConvertFrom-Markdown cmdlet.
fn markdown_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    for text in markdown_sources(cx, args)? {
        let html = markdown_to_html(&text);
        let info = custom_typed(
            &[
                "Microsoft.PowerShell.MarkdownRender.MarkdownInfo",
                "System.Object",
            ],
            vec![
                ("Tokens", Value::array(Vec::new())),
                ("Html", Value::from(html)),
                ("VT100EncodedString", Value::Null),
            ],
        );
        cx.write_object(info)?;
    }
    Ok(())
}

/// Implements the Show-Markdown cmdlet.
fn show_markdown_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    for text in markdown_sources(cx, args)? {
        for line in markdown_to_text(&text) {
            cx.write_object(Value::from(line))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{markdown_to_html, markdown_to_text, parse_string_data};
    use nurt_ps_runtime::Value;

    /// Covers the case: markdown blocks.
    #[test]
    fn markdown_blocks() {
        assert_eq!(
            markdown_to_html("# Title One\n\ntext **b** and `c`\n\n- x\n- y\n"),
            "<h1 id=\"title-one\">Title One</h1>\n<p>text <strong>b</strong> and <code>c</code></p>\n<ul>\n<li>x</li>\n<li>y</li>\n</ul>\n"
        );
        assert_eq!(
            markdown_to_html("1. a\n2. b\n"),
            "<ol>\n<li>a</li>\n<li>b</li>\n</ol>\n"
        );
        assert_eq!(
            markdown_to_html("[l](http://x)"),
            "<p><a href=\"http://x\">l</a></p>\n"
        );
    }

    /// Covers the case: markdown as text.
    #[test]
    fn markdown_as_text() {
        assert_eq!(
            markdown_to_text("# Head\n**bold** `c`"),
            vec!["HEAD".to_owned(), "bold c".to_owned()]
        );
    }

    /// Covers the case: string data pairs.
    #[test]
    fn string_data_pairs() {
        let table = parse_string_data("a = 1\n# note\nb=x y", "=").ok();
        let table = table.unwrap_or_default();
        assert_eq!(table.get_str("a"), Some(Value::from("1")));
        assert_eq!(table.get_str("b"), Some(Value::from("x y")));
        assert!(parse_string_data("a=1\na=2", "=").is_err());
        assert!(parse_string_data("novalue", "=").is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
