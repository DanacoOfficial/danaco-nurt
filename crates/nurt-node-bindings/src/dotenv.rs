// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/dotenv.rs
// Responsibility:   Parser of .env files for process.loadEnvFile and --env-file.
// Dependencies:     std
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parser of `.env` files.
//!
//! The grammar follows `util.parseEnv` of Node: one `KEY=value` pair per
//! line, an optional `export ` prefix, `#` comments, values in single quotes,
//! double quotes or backticks, `\n` escapes inside double quotes, and values
//! in double quotes or backticks that continue over several lines.

/// Parses the text of a `.env` file into ordered key and value pairs. A later
/// definition of a key replaces an earlier one in the result.
pub fn parse(text: &str) -> Vec<(String, String)> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let chars: Vec<char> = normalized.chars().collect();
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut position = 0;
    while position < chars.len() {
        position = skip_blank(&chars, position);
        if position >= chars.len() {
            break;
        }
        if chars[position] == '#' {
            position = skip_line(&chars, position);
            continue;
        }
        let line_end = skip_line(&chars, position);
        let equals = (position..line_end).find(|index| chars[*index] == '=');
        let Some(equals) = equals else {
            position = line_end;
            continue;
        };
        let mut key: String = chars[position..equals].iter().collect();
        key = key.trim().to_owned();
        if let Some(rest) = key.strip_prefix("export ") {
            key = rest.trim().to_owned();
        }
        let (value, next) = parse_value(&chars, equals + 1);
        position = next;
        if key.is_empty() {
            continue;
        }
        match pairs.iter_mut().find(|(existing, _)| *existing == key) {
            Some(entry) => entry.1 = value,
            None => pairs.push((key, value)),
        }
    }
    pairs
}

/// Reads the file `path` and sets the variables that the process environment
/// does not define yet, the behavior of `--env-file`.
pub fn apply_file(path: &str) -> std::io::Result<()> {
    let text = std::fs::read_to_string(path)?;
    for (key, value) in parse(&text) {
        if key.is_empty() || key.contains(['=', '\0']) || value.contains('\0') {
            continue;
        }
        if std::env::var_os(&key).is_none() {
            crate::sys::set_env(key.as_ref(), value.as_ref());
        }
    }
    Ok(())
}

fn skip_blank(chars: &[char], mut position: usize) -> usize {
    while position < chars.len()
        && (chars[position] == ' ' || chars[position] == '\t' || chars[position] == '\n')
    {
        position += 1;
    }
    position
}

fn skip_line(chars: &[char], mut position: usize) -> usize {
    while position < chars.len() && chars[position] != '\n' {
        position += 1;
    }
    if position < chars.len() {
        position + 1
    } else {
        position
    }
}

fn parse_value(chars: &[char], start: usize) -> (String, usize) {
    let mut position = start;
    while position < chars.len() && (chars[position] == ' ' || chars[position] == '\t') {
        position += 1;
    }
    if position < chars.len() && matches!(chars[position], '"' | '\'' | '`') {
        let quote = chars[position];
        if let Some(close) = (position + 1..chars.len()).find(|index| chars[*index] == quote) {
            let mut value: String = chars[position + 1..close].iter().collect();
            if quote == '"' {
                value = value.replace("\\n", "\n");
            }
            return (value, skip_line(chars, close));
        }
    }
    let line_end = skip_line(chars, position);
    let mut raw: String = chars[position..line_end].iter().collect();
    if let Some(comment) = raw.find('#') {
        raw.truncate(comment);
    }
    (raw.trim().to_owned(), line_end)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
