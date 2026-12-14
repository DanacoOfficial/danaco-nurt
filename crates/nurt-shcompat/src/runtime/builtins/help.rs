// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::builtins::help
// Responsibility:   The builtin `help` and the help text that a builtin prints for `--help`.
// Dependencies:     builtins, completion, shell
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The builtin `help` and the help text that a builtin prints for `--help`. The
//! texts are those of bash 5.3, stored in `help.txt` by
//! `tools/shcompat/help_data.py`.

use super::print_usage;
use crate::flow::Flow;
use crate::pattern::Pattern;
use crate::runtime::shell::Shell;

/// The texts of the topics: a line `%%%% TOPIC` starts each of them.
const DATA: &str = include_str!("help.txt");

/// The name of the topic that holds the list that `help` prints alone.
const LIST_TOPIC: &str = "*";

/// Returns the topics with their texts, in the order of bash.
fn topics() -> Vec<(&'static str, &'static str)> {
    let mut found = Vec::new();
    let mut rest = DATA;
    while let Some(start) = rest.strip_prefix("%%%% ") {
        let Some((name, after)) = start.split_once('\n') else {
            break;
        };
        let end = after.find("\n%%%% ").map_or(after.len(), |index| index + 1);
        found.push((name, &after[..end]));
        rest = &after[end..];
    }
    found
}

/// Returns the text of a topic.
pub(crate) fn text_of(name: &str) -> Option<&'static str> {
    topics()
        .into_iter()
        .find(|(topic, _)| *topic == name)
        .map(|(_, text)| text)
}

/// Prints the help text of a builtin, for `NAME --help`.
pub(crate) fn print_builtin_help(shell: &Shell, name: &str) {
    if let Some(text) = text_of(name) {
        shell.out(text);
    }
}

/// Returns the synopsis of a topic: the first line without the name.
fn synopsis(name: &str, text: &str) -> String {
    let first = text.lines().next().unwrap_or("");
    first
        .strip_prefix(&format!("{name}: "))
        .unwrap_or(first)
        .to_owned()
}

/// Returns the short description of a topic: the second line.
fn description(text: &str) -> String {
    text.lines().nth(1).unwrap_or("").trim().to_owned()
}

/// Returns the text that `help -m` prints for a topic.
fn man_page(name: &str, text: &str) -> String {
    let mut page = format!(
        "NAME\n    {name} - {}\n\nSYNOPSIS\n    {}\n\nDESCRIPTION\n",
        description(text),
        synopsis(name, text)
    );
    for line in text.lines().skip(1) {
        page.push_str(line);
        page.push('\n');
    }
    page.push_str(
        "\nSEE ALSO\n    bash(1)\n\nIMPLEMENTATION\n    GNU bash, version 5.3.9(1)-release (x86_64-pc-linux-gnu)\n    Copyright (C) 2025 Free Software Foundation, Inc.\n    License GPLv3+: GNU GPL version 3 or later <http://gnu.org/licenses/gpl.html>\n\n",
    );
    page
}

/// Returns whether a pattern has characters that stand for other characters,
/// as the library function `glob_pattern_p` of bash decides: `*` and `?`, and
/// a `[` only when a `]` follows it.
fn has_wildcards(pattern: &str) -> bool {
    let mut open = false;
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        match c {
            '*' | '?' => return true,
            '[' => open = true,
            ']' if open => return true,
            '\\' => {
                chars.next();
            }
            _ => {}
        }
    }
    false
}

/// The builtin `help`.
pub(crate) fn help(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let (mut describe, mut summary, mut manual) = (false, false, false);
    let mut index = 0;
    while let Some(argument) = args.get(index) {
        if argument == "--" {
            index += 1;
            break;
        }
        let Some(letters) = argument.strip_prefix('-') else {
            break;
        };
        if letters.is_empty() {
            break;
        }
        for letter in letters.chars() {
            match letter {
                'd' => describe = true,
                's' => summary = true,
                'm' => manual = true,
                other => {
                    shell.builtin_error(name, &format!("-{other}: invalid option"));
                    print_usage(shell, name);
                    return Ok(2);
                }
            }
        }
        index += 1;
    }
    let patterns = args.get(index..).unwrap_or_default();
    let all = topics();
    if patterns.is_empty() {
        if let Some((_, text)) = all.iter().find(|(topic, _)| *topic == LIST_TOPIC) {
            shell.out(text);
        }
        return Ok(0);
    }
    let mut found = false;
    for pattern in patterns {
        let compiled = has_wildcards(pattern).then(|| Pattern::parse(pattern, true, false));
        let mut text = String::new();
        if compiled.is_some() {
            // The header names every pattern of the call, as bash prints it.
            let (noun, list) = (
                if patterns.len() > 1 {
                    "keywords"
                } else {
                    "keyword"
                },
                patterns.join(", "),
            );
            text.push_str(&format!("Shell commands matching {noun} `{list}'\n\n"));
        }
        let candidates = all.iter().filter(|(topic, _)| *topic != LIST_TOPIC);
        let exact: Vec<&(&str, &str)> = candidates
            .clone()
            .filter(|(topic, _)| *topic == pattern.as_str())
            .collect();
        // A topic that has the name of the pattern is the only match.
        let matches: Vec<&(&str, &str)> = if exact.is_empty() {
            candidates
                .filter(|(topic, _)| {
                    topic.starts_with(pattern.as_str())
                        || compiled.as_ref().is_some_and(|c| c.matches(topic))
                })
                .collect()
        } else {
            exact
        };
        found |= !matches.is_empty();
        for (topic, body) in matches {
            if describe {
                text.push_str(&format!("{topic} - {}\n", description(body)));
            } else if manual {
                text.push_str(&man_page(topic, body));
            } else if summary {
                text.push_str(&format!("{topic}: {}\n", synopsis(topic, body)));
            } else {
                text.push_str(body);
            }
        }
        shell.out(&text);
    }
    if found {
        return Ok(0);
    }
    let first = patterns.first().map_or("", String::as_str);
    shell.builtin_error(
        name,
        &format!(
            "no help topics match `{first}'.  Try `help help' or `man -k {first}' or `info {first}'."
        ),
    );
    Ok(1)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
