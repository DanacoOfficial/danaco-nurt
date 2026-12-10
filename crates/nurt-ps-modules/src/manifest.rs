// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-modules::manifest
// Responsibility:   Reader and validator of module manifests (.psd1 data files).
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reader and validator of module manifests (`.psd1` data files).
//!
//! A manifest is a PowerShell data file: one hashtable literal that holds
//! only constants. The reader accepts strings (single-quoted, double-quoted
//! without expansion, here-strings), numbers, `$true`, `$false`, `$null`,
//! arrays (`@( )` and comma lists), nested hashtables and comments. Any other
//! expression is an error, as in `Test-ModuleManifest`.
//!
//! [`Manifest::parse`] adds the checks of `Test-ModuleManifest` that need no
//! file system: required and well-formed keys.

use std::fmt;

use nurt_ps_runtime::module::ModuleSpec;
use nurt_ps_runtime::{PsHashtable, Value};

use crate::version::ModuleVersion;

/// Editions a manifest may name in `CompatiblePSEditions`.
pub const KNOWN_EDITIONS: [&str; 2] = ["Desktop", "Core"];

/// A constant of a data file.
#[derive(Clone, Debug, PartialEq)]
pub enum ManifestValue {
    /// `$null`.
    Null,
    /// `$true` or `$false`.
    Bool(bool),
    /// A number as written, such as `3`, `1.5` or `0x1F`.
    Number(String),
    /// A string.
    String(String),
    /// An array.
    Array(Vec<ManifestValue>),
    /// A hashtable, with the keys as written, in order.
    Table(Vec<(String, ManifestValue)>),
}

impl ManifestValue {
    /// The value of `key` of a table, compared without regard to case.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&ManifestValue> {
        match self {
            ManifestValue::Table(entries) => entries
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(key))
                .map(|(_, value)| value),
            _ => None,
        }
    }

    /// The text of a string value.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            ManifestValue::String(text) => Some(text),
            _ => None,
        }
    }

    /// The elements of an array; a single value is one element and `$null`
    /// has none.
    #[must_use]
    pub fn items(&self) -> Vec<&ManifestValue> {
        match self {
            ManifestValue::Array(items) => items.iter().collect(),
            ManifestValue::Null => Vec::new(),
            other => vec![other],
        }
    }

    /// The value as a runtime value: tables become hashtables and arrays
    /// become `object[]`.
    #[must_use]
    pub fn to_value(&self) -> Value {
        match self {
            ManifestValue::Null => Value::Null,
            ManifestValue::Bool(flag) => Value::Bool(*flag),
            ManifestValue::Number(text) => number_value(text),
            ManifestValue::String(text) => Value::from(text.as_str()),
            ManifestValue::Array(items) => Value::from(
                items
                    .iter()
                    .map(ManifestValue::to_value)
                    .collect::<Vec<_>>(),
            ),
            ManifestValue::Table(entries) => {
                let table = PsHashtable::new(false);
                for (key, value) in entries {
                    table.insert(Value::from(key.as_str()), value.to_value());
                }
                Value::Hashtable(table)
            }
        }
    }
}

/// Returns the integer as a 32-bit value when it fits, otherwise as a 64-bit value.
fn int_value(number: i64) -> Value {
    i32::try_from(number).map_or(Value::Int64(number), Value::Int32)
}

/// Converts the text of a number to a value.
fn number_value(text: &str) -> Value {
    if let Ok(number) = text.parse::<i64>() {
        return int_value(number);
    }
    let hex = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"));
    if let Some(number) = hex.and_then(|digits| i64::from_str_radix(digits, 16).ok()) {
        return int_value(number);
    }
    Value::Double(text.parse::<f64>().unwrap_or(0.0))
}

/// An error of reading or validating a manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestError {
    /// One-based line of a syntax error; 0 for an error of the content.
    pub line: usize,
    /// Description of the error.
    pub message: String,
}

impl ManifestError {
    /// Creates the error of the content with the message and no line.
    fn content(message: impl Into<String>) -> Self {
        ManifestError {
            line: 0,
            message: message.into(),
        }
    }
}

impl fmt::Display for ManifestError {
    /// Writes the message, with the line when there is one.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            f.write_str(&self.message)
        } else {
            write!(f, "line {}: {}", self.line, self.message)
        }
    }
}

impl std::error::Error for ManifestError {}

/// Reads the hashtable literal of a data file.
///
/// # Errors
///
/// A [`ManifestError`] with the line of the first element that is not a
/// constant of the data language or that breaks the syntax.
pub fn parse_manifest_data(text: &str) -> Result<ManifestValue, ManifestError> {
    let mut parser = Parser {
        chars: text.trim_start_matches('\u{feff}').chars().collect(),
        pos: 0,
    };
    parser.skip_trivia(true)?;
    if !parser.starts_with("@{") {
        return parser.fail("a manifest must be a hashtable literal: @{ ... }");
    }
    let table = parser.parse_table()?;
    parser.skip_trivia(true)?;
    if parser.peek().is_some() {
        return parser.fail("unexpected content after the hashtable");
    }
    Ok(table)
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    /// Returns the line number of the current position.
    fn line(&self) -> usize {
        let end = self.pos.min(self.chars.len());
        let before = self.chars.get(..end).unwrap_or_default();
        1 + before.iter().filter(|c| **c == '\n').count()
    }

    /// Returns the error with the message at the current line.
    fn fail<T>(&self, message: impl Into<String>) -> Result<T, ManifestError> {
        Err(ManifestError {
            line: self.line(),
            message: message.into(),
        })
    }

    /// Returns the current character.
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    /// Returns the character at the offset from the current position.
    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    /// Reports whether the text follows at the current position.
    fn starts_with(&self, text: &str) -> bool {
        text.chars()
            .enumerate()
            .all(|(offset, expected)| self.peek_at(offset) == Some(expected))
    }

    /// Skips blanks, comments and, when `newlines` is set, line breaks.
    fn skip_trivia(&mut self, newlines: bool) -> Result<(), ManifestError> {
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\r') => self.pos += 1,
                Some('\n') if newlines => self.pos += 1,
                Some('#') => {
                    while !matches!(self.peek(), None | Some('\n')) {
                        self.pos += 1;
                    }
                }
                Some('<') if self.starts_with("<#") => {
                    self.pos += 2;
                    while !self.starts_with("#>") {
                        if self.peek().is_none() {
                            return self.fail("unterminated block comment");
                        }
                        self.pos += 1;
                    }
                    self.pos += 2;
                }
                _ => return Ok(()),
            }
        }
    }

    /// Parses a table.
    fn parse_table(&mut self) -> Result<ManifestValue, ManifestError> {
        self.pos += 2;
        let mut entries: Vec<(String, ManifestValue)> = Vec::new();
        loop {
            self.skip_trivia(true)?;
            while self.peek() == Some(';') {
                self.pos += 1;
                self.skip_trivia(true)?;
            }
            match self.peek() {
                None => return self.fail("the hashtable is not closed: } is missing"),
                Some('}') => {
                    self.pos += 1;
                    return Ok(ManifestValue::Table(entries));
                }
                Some(_) => {}
            }
            let key = self.parse_key()?;
            self.skip_trivia(false)?;
            if self.peek() != Some('=') {
                return self.fail(format!("= is expected after the key '{key}'"));
            }
            self.pos += 1;
            self.skip_trivia(true)?;
            let value = self.parse_value()?;
            if entries
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case(&key))
            {
                return self.fail(format!("the key '{key}' occurs twice"));
            }
            entries.push((key, value));
            self.skip_trivia(false)?;
            if !matches!(self.peek(), None | Some('\n' | ';' | '}')) {
                return self.fail("a line break or ; is expected after the value");
            }
        }
    }

    /// Parses the key of a table entry.
    fn parse_key(&mut self) -> Result<String, ManifestError> {
        match self.peek() {
            Some('\'') => self.parse_single_quoted(),
            Some('"') => self.parse_double_quoted(),
            _ => {
                let start = self.pos;
                while matches!(self.peek(), Some(c) if c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
                {
                    self.pos += 1;
                }
                if start == self.pos {
                    return self.fail("a key is expected");
                }
                Ok(self
                    .chars
                    .get(start..self.pos)
                    .unwrap_or_default()
                    .iter()
                    .collect())
            }
        }
    }

    /// A primary value, or a comma list of primary values.
    fn parse_value(&mut self) -> Result<ManifestValue, ManifestError> {
        let first = self.parse_primary()?;
        self.skip_trivia(false)?;
        if self.peek() != Some(',') {
            return Ok(first);
        }
        let mut items = vec![first];
        while self.peek() == Some(',') {
            self.pos += 1;
            self.skip_trivia(true)?;
            items.push(self.parse_primary()?);
            self.skip_trivia(false)?;
        }
        Ok(ManifestValue::Array(items))
    }

    /// Parses a value that has no operator.
    fn parse_primary(&mut self) -> Result<ManifestValue, ManifestError> {
        match self.peek() {
            Some('\'') => self.parse_single_quoted().map(ManifestValue::String),
            Some('"') => self.parse_double_quoted().map(ManifestValue::String),
            Some('@') => match self.peek_at(1) {
                Some('{') => self.parse_table(),
                Some('(') => self.parse_array(),
                Some('\'' | '"') => self.parse_here_string().map(ManifestValue::String),
                _ => self.fail("@ must start a hashtable, an array or a here-string"),
            },
            Some('$') => self.parse_variable(),
            Some(c) if c.is_ascii_digit() => self.parse_number(),
            Some('-') if matches!(self.peek_at(1), Some(c) if c.is_ascii_digit()) => {
                self.parse_number()
            }
            Some(c) => self.fail(format!(
                "'{c}' starts an expression that a data file does not allow"
            )),
            None => self.fail("a value is expected"),
        }
    }

    /// Parses a variable.
    fn parse_variable(&mut self) -> Result<ManifestValue, ManifestError> {
        self.pos += 1;
        let start = self.pos;
        while matches!(self.peek(), Some(c) if c.is_alphanumeric() || matches!(c, '_' | ':' | '?'))
        {
            self.pos += 1;
        }
        let name: String = self
            .chars
            .get(start..self.pos)
            .unwrap_or_default()
            .iter()
            .collect();
        match name.to_ascii_lowercase().as_str() {
            "true" => Ok(ManifestValue::Bool(true)),
            "false" => Ok(ManifestValue::Bool(false)),
            "null" => Ok(ManifestValue::Null),
            _ => self.fail(format!(
                "the variable ${name} is not allowed in a data file; only $true, $false and $null are"
            )),
        }
    }

    /// Parses a number.
    fn parse_number(&mut self) -> Result<ManifestValue, ManifestError> {
        let start = self.pos;
        self.pos += 1;
        while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-'))
        {
            self.pos += 1;
        }
        let text: String = self
            .chars
            .get(start..self.pos)
            .unwrap_or_default()
            .iter()
            .collect();
        if is_number(&text) {
            Ok(ManifestValue::Number(text))
        } else {
            self.fail(format!("'{text}' is not a valid number"))
        }
    }

    /// Parses an array.
    fn parse_array(&mut self) -> Result<ManifestValue, ManifestError> {
        self.pos += 2;
        let mut items = Vec::new();
        loop {
            self.skip_trivia(true)?;
            while matches!(self.peek(), Some(',' | ';')) {
                self.pos += 1;
                self.skip_trivia(true)?;
            }
            match self.peek() {
                None => return self.fail("the array is not closed: ) is missing"),
                Some(')') => {
                    self.pos += 1;
                    return Ok(ManifestValue::Array(items));
                }
                Some(_) => {}
            }
            items.push(self.parse_primary()?);
            self.skip_trivia(false)?;
            if !matches!(self.peek(), Some(',' | ';' | '\n' | ')')) {
                return self.fail("a comma, a line break or ) is expected after the element");
            }
        }
    }

    /// Parses a single-quoted string.
    fn parse_single_quoted(&mut self) -> Result<String, ManifestError> {
        self.pos += 1;
        let mut text = String::new();
        loop {
            match self.peek() {
                None => return self.fail("the string is not closed: ' is missing"),
                Some('\'') if self.peek_at(1) == Some('\'') => {
                    text.push('\'');
                    self.pos += 2;
                }
                Some('\'') => {
                    self.pos += 1;
                    return Ok(text);
                }
                Some(c) => {
                    text.push(c);
                    self.pos += 1;
                }
            }
        }
    }

    /// Parses a double-quoted string.
    fn parse_double_quoted(&mut self) -> Result<String, ManifestError> {
        self.pos += 1;
        let mut text = String::new();
        loop {
            match self.peek() {
                None => return self.fail("the string is not closed: \" is missing"),
                Some('"') if self.peek_at(1) == Some('"') => {
                    text.push('"');
                    self.pos += 2;
                }
                Some('"') => {
                    self.pos += 1;
                    return Ok(text);
                }
                Some('`') => {
                    self.pos += 1;
                    match self.peek() {
                        Some(escaped) => {
                            text.push(unescape(escaped));
                            self.pos += 1;
                        }
                        None => return self.fail("the string is not closed: \" is missing"),
                    }
                }
                Some('$') if expands(self.peek_at(1)) => {
                    return self.fail(
                        "a double-quoted string with a variable or a subexpression is not allowed in a data file",
                    );
                }
                Some(c) => {
                    text.push(c);
                    self.pos += 1;
                }
            }
        }
    }

    /// Parses a here-string.
    fn parse_here_string(&mut self) -> Result<String, ManifestError> {
        let quote = self.peek_at(1).unwrap_or('\'');
        self.pos += 2;
        while matches!(self.peek(), Some(' ' | '\t' | '\r')) {
            self.pos += 1;
        }
        if self.peek() != Some('\n') {
            return self.fail("a line break must follow the opening of a here-string");
        }
        self.pos += 1;
        let closing = format!("{quote}@");
        let mut lines: Vec<String> = Vec::new();
        loop {
            if self.starts_with(&closing) {
                self.pos += 2;
                break;
            }
            if self.peek().is_none() {
                return self.fail("the here-string is not closed");
            }
            let mut line = String::new();
            while let Some(c) = self.peek() {
                self.pos += 1;
                if c == '\n' {
                    break;
                }
                line.push(c);
            }
            lines.push(line.trim_end_matches('\r').to_owned());
        }
        let text = lines.join("\n");
        if quote == '"'
            && text
                .char_indices()
                .any(|(at, c)| c == '$' && expands(text[at + 1..].chars().next()))
        {
            return self
                .fail("a double-quoted here-string with a variable is not allowed in a data file");
        }
        Ok(text)
    }
}

/// Whether `$` followed by `next` starts an expansion in a double-quoted
/// string.
fn expands(next: Option<char>) -> bool {
    matches!(next, Some(c) if c.is_alphanumeric() || matches!(c, '_' | '{' | '(' | '?' | '$' | '^'))
}

/// Returns the character that the escape sequence denotes.
fn unescape(escaped: char) -> char {
    match escaped {
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        '0' => '\0',
        'a' => '\u{7}',
        'b' => '\u{8}',
        'f' => '\u{c}',
        'v' => '\u{b}',
        'e' => '\u{1b}',
        other => other,
    }
}

/// Reports whether the text is a number.
fn is_number(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    if !digits.starts_with(|c: char| c.is_ascii_digit()) {
        return false;
    }
    if let Some(hex) = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        return !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit());
    }
    text.parse::<i64>().is_ok() || text.parse::<f64>().is_ok()
}

/// A module manifest after reading and validation.
#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    /// `RootModule` (`ModuleToProcess`).
    pub root_module: Option<String>,
    /// `ModuleVersion`, as written.
    pub module_version: String,
    /// `GUID`.
    pub guid: Option<String>,
    /// `Author`.
    pub author: Option<String>,
    /// `CompanyName`.
    pub company_name: Option<String>,
    /// `Copyright`.
    pub copyright: Option<String>,
    /// `Description`.
    pub description: Option<String>,
    /// `PowerShellVersion`.
    pub powershell_version: Option<String>,
    /// `CompatiblePSEditions`.
    pub compatible_ps_editions: Vec<String>,
    /// `RequiredModules`.
    pub required_modules: Vec<ModuleSpec>,
    /// `NestedModules`; an entry that is a file name has only `name` set.
    pub nested_modules: Vec<ModuleSpec>,
    /// `ScriptsToProcess`.
    pub scripts_to_process: Vec<String>,
    /// `TypesToProcess`.
    pub types_to_process: Vec<String>,
    /// `FormatsToProcess`.
    pub formats_to_process: Vec<String>,
    /// `RequiredAssemblies`.
    pub required_assemblies: Vec<String>,
    /// `FileList`.
    pub file_list: Vec<String>,
    /// `FunctionsToExport`; `None` when the key is missing.
    pub functions_to_export: Option<Vec<String>>,
    /// `CmdletsToExport`; `None` when the key is missing.
    pub cmdlets_to_export: Option<Vec<String>>,
    /// `VariablesToExport`; `None` when the key is missing.
    pub variables_to_export: Option<Vec<String>>,
    /// `AliasesToExport`; `None` when the key is missing.
    pub aliases_to_export: Option<Vec<String>>,
    /// `PrivateData`.
    pub private_data: ManifestValue,
}

impl Manifest {
    /// Reads and validates the text of a manifest.
    ///
    /// # Errors
    ///
    /// A [`ManifestError`] for a syntax error, a missing `ModuleVersion`, a
    /// value of the wrong type, an invalid version, `GUID` or edition.
    pub fn parse(text: &str) -> Result<Manifest, ManifestError> {
        let data = parse_manifest_data(text)?;
        Manifest::from_value(&data)
    }

    /// Validates a hashtable read by [`parse_manifest_data`].
    ///
    /// # Errors
    ///
    /// See [`Manifest::parse`].
    pub fn from_value(data: &ManifestValue) -> Result<Manifest, ManifestError> {
        let Some(module_version) = text_field(data, "ModuleVersion")? else {
            return Err(ManifestError::content(
                "the manifest does not contain the required key ModuleVersion",
            ));
        };
        if ModuleVersion::parse(&module_version).is_none() {
            return Err(ManifestError::content(format!(
                "ModuleVersion '{module_version}' is not a valid version"
            )));
        }
        let guid = text_field(data, "GUID")?;
        if let Some(text) = &guid
            && !is_guid(text)
        {
            return Err(ManifestError::content(format!(
                "GUID '{text}' is not a valid GUID"
            )));
        }
        let powershell_version = text_field(data, "PowerShellVersion")?;
        if let Some(text) = &powershell_version
            && ModuleVersion::parse_lenient(text).is_none()
        {
            return Err(ManifestError::content(format!(
                "PowerShellVersion '{text}' is not a valid version"
            )));
        }
        let compatible_ps_editions = list_field(data, "CompatiblePSEditions")?.unwrap_or_default();
        for edition in &compatible_ps_editions {
            if !KNOWN_EDITIONS
                .iter()
                .any(|known| known.eq_ignore_ascii_case(edition))
            {
                return Err(ManifestError::content(format!(
                    "CompatiblePSEditions contains '{edition}'; the values are Desktop and Core"
                )));
            }
        }
        let root_module = match text_field(data, "RootModule")? {
            Some(root) => Some(root),
            None => text_field(data, "ModuleToProcess")?,
        };
        Ok(Manifest {
            root_module,
            module_version,
            guid,
            author: text_field(data, "Author")?,
            company_name: text_field(data, "CompanyName")?,
            copyright: text_field(data, "Copyright")?,
            description: text_field(data, "Description")?,
            powershell_version,
            compatible_ps_editions,
            required_modules: spec_list(data, "RequiredModules")?,
            nested_modules: spec_list(data, "NestedModules")?,
            scripts_to_process: list_field(data, "ScriptsToProcess")?.unwrap_or_default(),
            types_to_process: list_field(data, "TypesToProcess")?.unwrap_or_default(),
            formats_to_process: list_field(data, "FormatsToProcess")?.unwrap_or_default(),
            required_assemblies: list_field(data, "RequiredAssemblies")?.unwrap_or_default(),
            file_list: list_field(data, "FileList")?.unwrap_or_default(),
            functions_to_export: list_field(data, "FunctionsToExport")?,
            cmdlets_to_export: list_field(data, "CmdletsToExport")?,
            variables_to_export: list_field(data, "VariablesToExport")?,
            aliases_to_export: list_field(data, "AliasesToExport")?,
            private_data: data
                .get("PrivateData")
                .cloned()
                .unwrap_or(ManifestValue::Null),
        })
    }
}

/// The text of a string or number key; `None` when the key is missing or
/// `$null`.
fn text_field(data: &ManifestValue, key: &str) -> Result<Option<String>, ManifestError> {
    match data.get(key) {
        None | Some(ManifestValue::Null) => Ok(None),
        Some(ManifestValue::String(text) | ManifestValue::Number(text)) => Ok(Some(text.clone())),
        Some(_) => Err(ManifestError::content(format!("{key} must be a string"))),
    }
}

/// The strings of a key that holds a string or an array of strings; `None`
/// when the key is missing.
fn list_field(data: &ManifestValue, key: &str) -> Result<Option<Vec<String>>, ManifestError> {
    let Some(value) = data.get(key) else {
        return Ok(None);
    };
    let mut list = Vec::new();
    for item in value.items() {
        match item {
            ManifestValue::String(text) => list.push(text.clone()),
            _ => {
                return Err(ManifestError::content(format!(
                    "{key} must be a string or an array of strings"
                )));
            }
        }
    }
    Ok(Some(list))
}

/// Reads the list of module specifications under the key.
fn spec_list(data: &ManifestValue, key: &str) -> Result<Vec<ModuleSpec>, ManifestError> {
    let Some(value) = data.get(key) else {
        return Ok(Vec::new());
    };
    value
        .items()
        .into_iter()
        .map(|item| spec_from_value(item, key))
        .collect()
}

/// Reads one module reference: a name, or a hashtable with `ModuleName` and
/// the version keys `RequiredVersion`, `ModuleVersion` (the minimum),
/// `MaximumVersion` and `GUID`.
///
/// # Errors
///
/// A [`ManifestError`] when the value is neither a string nor a table with a
/// `ModuleName`.
pub fn spec_from_value(value: &ManifestValue, key: &str) -> Result<ModuleSpec, ManifestError> {
    match value {
        ManifestValue::String(name) => Ok(ModuleSpec {
            name: name.clone(),
            ..ModuleSpec::default()
        }),
        ManifestValue::Table(_) => {
            let Some(name) = text_field(value, "ModuleName")? else {
                return Err(ManifestError::content(format!(
                    "an entry of {key} needs the key ModuleName"
                )));
            };
            let guid = match text_field(value, "GUID")? {
                Some(text) => Some(text),
                None => text_field(value, "Guid")?,
            };
            Ok(ModuleSpec {
                name,
                required_version: text_field(value, "RequiredVersion")?,
                minimum_version: text_field(value, "ModuleVersion")?,
                maximum_version: text_field(value, "MaximumVersion")?,
                guid,
            })
        }
        _ => Err(ManifestError::content(format!(
            "{key} must hold module names or hashtables with ModuleName"
        ))),
    }
}

/// Whether `text` is a GUID: 32 hexadecimal digits, or the form
/// `8-4-4-4-12`, optionally in braces.
#[must_use]
pub fn is_guid(text: &str) -> bool {
    let trimmed = text.trim();
    let inner = trimmed
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
        .unwrap_or(trimmed);
    match inner.len() {
        32 => inner.chars().all(|c| c.is_ascii_hexdigit()),
        36 => inner.char_indices().all(|(at, c)| {
            if matches!(at, 8 | 13 | 18 | 23) {
                c == '-'
            } else {
                c.is_ascii_hexdigit()
            }
        }),
        _ => false,
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
