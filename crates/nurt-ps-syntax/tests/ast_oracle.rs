// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::tests::ast_oracle
// Responsibility:   Differential test of the syntax tree against the tree PowerShell builds.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Differential test of the syntax tree.
//!
//! The directory `tests/ps/ast` holds scripts (`*.ps1`) and, for the scripts
//! recorded with `tools/ps-oracle/record-ast.ps1` or checked by hand, the
//! tree PowerShell builds for them (`*.ast.json`). The test parses every
//! script, serializes the tree with `ast_to_json` and compares the result
//! with the recorded document as data: the order of members and white space
//! do not matter. Scripts without a recorded tree are listed in
//! `tests/ps/ast/pending.toml`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]
#![allow(
    unused_imports,
    dead_code,
    missing_docs,
    clippy::result_large_err,
    clippy::large_enum_variant,
    clippy::approx_constant,
    reason = "the tests of the PowerShell crates share fixtures and compare the full error record"
)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use nurt_ps_syntax::{ast_to_json, parse_file};

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    Array(Vec<Value>),
    Object(BTreeMap<String, Value>),
}

struct Reader<'a> {
    bytes: &'a [u8],
    index: usize,
}

impl<'a> Reader<'a> {
    fn new(text: &'a str) -> Self {
        Reader {
            bytes: text.as_bytes(),
            index: 0,
        }
    }

    fn skip_space(&mut self) {
        while self
            .bytes
            .get(self.index)
            .is_some_and(|b| b.is_ascii_whitespace())
        {
            self.index += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> Result<(), String> {
        self.skip_space();
        if self.bytes.get(self.index) == Some(&byte) {
            self.index += 1;
            Ok(())
        } else {
            Err(format!("expected '{}' at {}", char::from(byte), self.index))
        }
    }

    fn literal(&mut self, word: &str, value: Value) -> Result<Value, String> {
        let end = self.index + word.len();
        if self.bytes.get(self.index..end) == Some(word.as_bytes()) {
            self.index = end;
            Ok(value)
        } else {
            Err(format!("bad literal at {}", self.index))
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.eat(b'"')?;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let Some(&byte) = self.bytes.get(self.index) else {
                return Err("unterminated string".to_owned());
            };
            self.index += 1;
            match byte {
                b'"' => break,
                b'\\' => {
                    let Some(&escape) = self.bytes.get(self.index) else {
                        return Err("unterminated escape".to_owned());
                    };
                    self.index += 1;
                    match escape {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'/' => out.push(b'/'),
                        b'u' => {
                            let digits = self
                                .bytes
                                .get(self.index..self.index + 4)
                                .and_then(|d| std::str::from_utf8(d).ok())
                                .and_then(|d| u32::from_str_radix(d, 16).ok())
                                .and_then(char::from_u32)
                                .ok_or_else(|| "bad unicode escape".to_owned())?;
                            self.index += 4;
                            let mut buffer = [0u8; 4];
                            out.extend_from_slice(digits.encode_utf8(&mut buffer).as_bytes());
                        }
                        other => out.push(other),
                    }
                }
                other => out.push(other),
            }
        }
        String::from_utf8(out).map_err(|_| "invalid UTF-8 in string".to_owned())
    }

    fn number(&mut self) -> Result<Value, String> {
        let start = self.index;
        while self
            .bytes
            .get(self.index)
            .is_some_and(|b| matches!(b, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E'))
        {
            self.index += 1;
        }
        let text = std::str::from_utf8(self.bytes.get(start..self.index).unwrap_or(&[]))
            .map_err(|_| "bad number".to_owned())?;
        text.parse::<f64>()
            .map(Value::Number)
            .map_err(|_| format!("bad number {text}"))
    }

    fn value(&mut self) -> Result<Value, String> {
        self.skip_space();
        match self.bytes.get(self.index) {
            Some(b'{') => {
                self.index += 1;
                let mut members = BTreeMap::new();
                self.skip_space();
                if self.bytes.get(self.index) == Some(&b'}') {
                    self.index += 1;
                    return Ok(Value::Object(members));
                }
                loop {
                    let name = self.string()?;
                    self.eat(b':')?;
                    let member = self.value()?;
                    members.insert(name, member);
                    self.skip_space();
                    match self.bytes.get(self.index) {
                        Some(b',') => self.index += 1,
                        Some(b'}') => {
                            self.index += 1;
                            return Ok(Value::Object(members));
                        }
                        _ => return Err(format!("bad object at {}", self.index)),
                    }
                }
            }
            Some(b'[') => {
                self.index += 1;
                let mut items = Vec::new();
                self.skip_space();
                if self.bytes.get(self.index) == Some(&b']') {
                    self.index += 1;
                    return Ok(Value::Array(items));
                }
                loop {
                    items.push(self.value()?);
                    self.skip_space();
                    match self.bytes.get(self.index) {
                        Some(b',') => self.index += 1,
                        Some(b']') => {
                            self.index += 1;
                            return Ok(Value::Array(items));
                        }
                        _ => return Err(format!("bad array at {}", self.index)),
                    }
                }
            }
            Some(b'"') => self.string().map(Value::Text),
            Some(b't') => self.literal("true", Value::Bool(true)),
            Some(b'f') => self.literal("false", Value::Bool(false)),
            Some(b'n') => self.literal("null", Value::Null),
            Some(_) => self.number(),
            None => Err("unexpected end".to_owned()),
        }
    }
}

fn read_json(text: &str) -> Result<Value, String> {
    let mut reader = Reader::new(text);
    let value = reader.value()?;
    reader.skip_space();
    if reader.index == reader.bytes.len() {
        Ok(value)
    } else {
        Err(format!("trailing text at {}", reader.index))
    }
}

fn describe_difference(left: &Value, right: &Value, path: &str) -> Option<String> {
    match (left, right) {
        (Value::Object(a), Value::Object(b)) => {
            for (name, value) in a {
                match b.get(name) {
                    Some(other) => {
                        if let Some(found) =
                            describe_difference(value, other, &format!("{path}.{name}"))
                        {
                            return Some(found);
                        }
                    }
                    None => return Some(format!("{path}.{name} is missing in the actual tree")),
                }
            }
            b.keys()
                .find(|name| !a.contains_key(*name))
                .map(|name| format!("{path}.{name} is not in the expected tree"))
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return Some(format!(
                    "{path} has {} elements, expected {}",
                    b.len(),
                    a.len()
                ));
            }
            for (index, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                if let Some(found) = describe_difference(x, y, &format!("{path}[{index}]")) {
                    return Some(found);
                }
            }
            None
        }
        (a, b) if a == b => None,
        (a, b) => Some(format!("{path}: expected {a:?}, actual {b:?}")),
    }
}

fn corpus_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("ps")
        .join("ast")
}

fn scripts() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(corpus_dir())
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "ps1"))
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

fn expected_path(script: &Path) -> PathBuf {
    script.with_extension("ast.json")
}

fn pending_names() -> Vec<String> {
    let text = fs::read_to_string(corpus_dir().join("pending.toml")).unwrap_or_default();
    text.lines()
        .map(str::trim)
        .filter(|line| line.starts_with('"'))
        .filter_map(|line| line.trim_end_matches(',').trim().strip_prefix('"'))
        .filter_map(|line| line.strip_suffix('"'))
        .map(str::to_owned)
        .collect()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[test]
fn recorded_trees_match() {
    let mut checked = 0usize;
    let mut failures = Vec::new();
    for script in scripts() {
        let expected = expected_path(&script);
        if !expected.exists() {
            continue;
        }
        let source = fs::read_to_string(&script).unwrap_or_default();
        let expected_text = fs::read_to_string(&expected).unwrap_or_default();
        let parsed = parse_file(&script, &source);
        let actual_text = ast_to_json(&parsed);
        let (Ok(want), Ok(got)) = (read_json(&expected_text), read_json(&actual_text)) else {
            failures.push(format!(
                "{}: a document is not valid JSON",
                file_name(&script)
            ));
            continue;
        };
        if let Some(found) = describe_difference(&want, &got, "$") {
            failures.push(format!("{}: {found}", file_name(&script)));
        }
        checked += 1;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(checked >= 30, "only {checked} recorded trees");
}

#[test]
fn every_script_is_recorded_or_pending() {
    let pending = pending_names();
    let mut problems = Vec::new();
    let mut total = 0usize;
    for script in scripts() {
        total += 1;
        let name = file_name(&script);
        let recorded = expected_path(&script).exists();
        let listed = pending.contains(&name);
        if !recorded && !listed {
            problems.push(format!("{name} has no recorded tree and is not pending"));
        }
        if recorded && listed {
            problems.push(format!("{name} is recorded but still listed as pending"));
        }
    }
    for name in &pending {
        if !corpus_dir().join(name).exists() {
            problems.push(format!("{name} is pending but does not exist"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(total >= 80, "only {total} scripts");
}

#[test]
fn the_corpus_parses_without_panic() {
    for script in scripts() {
        let source = fs::read_to_string(&script).unwrap_or_default();
        let parsed = parse_file(&script, &source);
        assert_eq!(
            parsed.tokens.last().map(|token| token.kind),
            Some(nurt_ps_syntax::TokenKind::EndOfInput),
            "{}",
            file_name(&script)
        );
        let _ = ast_to_json(&parsed);
    }
}

#[test]
fn error_free_scripts_have_no_errors() {
    for script in scripts() {
        let name = file_name(&script);
        if name.contains("-error-") {
            continue;
        }
        let source = fs::read_to_string(&script).unwrap_or_default();
        let parsed = parse_file(&script, &source);
        assert!(
            parsed.errors.is_empty(),
            "{name}: {:?}",
            parsed
                .errors
                .iter()
                .map(|e| e.id.clone())
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn error_scripts_have_errors() {
    for script in scripts() {
        let name = file_name(&script);
        if !name.contains("-error-") {
            continue;
        }
        let source = fs::read_to_string(&script).unwrap_or_default();
        let parsed = parse_file(&script, &source);
        assert!(!parsed.errors.is_empty(), "{name} parses without errors");
    }
}

#[test]
fn comparison_reads_json_as_data() {
    let a = read_json("{\"A\":1,\"B\":[true,null,\"x\\n\"]}");
    let b = read_json("{ \"B\" : [ true , null , \"x\\n\" ] , \"A\" : 1.0 }");
    assert_eq!(a, b);
    assert!(read_json("{\"A\":").is_err());
    let left = read_json("{\"A\":[1,2]}").unwrap_or(Value::Null);
    let right = read_json("{\"A\":[1,3]}").unwrap_or(Value::Null);
    assert!(describe_difference(&left, &right, "$").is_some());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
