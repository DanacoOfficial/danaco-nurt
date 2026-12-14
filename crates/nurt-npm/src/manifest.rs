// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-npm::manifest
// Responsibility:   Reading and writing package.json with the order of its keys kept.
// Dependencies:     serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The file `package.json`.
//!
//! The manifest is kept as a JSON object, so a write keeps every key and the
//! order of the keys; the indentation of the file (two blanks, four blanks or
//! a tab) and its final line break are kept as well.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

/// The kinds of dependencies, in the order npm installs them.
pub const KINDS: [&str; 4] = [
    "dependencies",
    "optionalDependencies",
    "devDependencies",
    "peerDependencies",
];

/// A `package.json`.
#[derive(Debug, Clone)]
pub struct Manifest {
    /// The file.
    pub path: PathBuf,
    /// The content.
    pub data: Map<String, Value>,
    indent: String,
}

/// Formats `value` as JSON with the indentation `indent` and a final line break.
#[must_use]
pub fn to_json(value: &Value, indent: &str) -> String {
    let mut out = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(indent.as_bytes());
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
    serde::Serialize::serialize(value, &mut serializer).ok();
    let mut text = String::from_utf8(out).unwrap_or_default();
    text.push('\n');
    text
}

/// Returns the indentation of the first indented line of the JSON text.
fn detect_indent(text: &str) -> String {
    text.lines()
        .skip(1)
        .find(|line| !line.trim().is_empty())
        .map(|line| {
            line.chars()
                .take_while(|c| *c == ' ' || *c == '\t')
                .collect::<String>()
        })
        .filter(|indent| !indent.is_empty())
        .unwrap_or_else(|| "  ".to_owned())
}

impl Manifest {
    /// Reads `package.json` of the directory `directory`.
    ///
    /// # Errors
    ///
    /// A message when the file is missing or is not a JSON object.
    pub fn read(directory: &Path) -> Result<Manifest, String> {
        let path = directory.join("package.json");
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let text = text.trim_start_matches('\u{feff}');
        let value: Value = serde_json::from_str(text)
            .map_err(|error| format!("{} is not valid JSON: {error}", path.display()))?;
        let Value::Object(data) = value else {
            return Err(format!("{} is not a JSON object", path.display()));
        };
        Ok(Manifest {
            path,
            data,
            indent: detect_indent(text),
        })
    }

    /// A new manifest at `directory` with the content `data`.
    #[must_use]
    pub fn new(directory: &Path, data: Map<String, Value>) -> Manifest {
        Manifest {
            path: directory.join("package.json"),
            data,
            indent: "  ".to_owned(),
        }
    }

    /// Writes the manifest.
    ///
    /// # Errors
    ///
    /// The error of the file system.
    pub fn write(&self) -> std::io::Result<()> {
        std::fs::write(
            &self.path,
            to_json(&Value::Object(self.data.clone()), &self.indent),
        )
    }

    /// A string field.
    #[must_use]
    pub fn string(&self, key: &str) -> Option<&str> {
        self.data.get(key).and_then(Value::as_str)
    }

    /// The name, or an empty string.
    #[must_use]
    pub fn name(&self) -> &str {
        self.string("name").unwrap_or("")
    }

    /// The version, or an empty string.
    #[must_use]
    pub fn version(&self) -> &str {
        self.string("version").unwrap_or("")
    }

    /// The dependencies of the kind `kind` as pairs name and value.
    #[must_use]
    pub fn dependencies(&self, kind: &str) -> Vec<(String, String)> {
        dependencies_of(&self.data, kind)
    }

    /// The script `name`.
    #[must_use]
    pub fn script(&self, name: &str) -> Option<&str> {
        self.data
            .get("scripts")
            .and_then(|scripts| scripts.get(name))
            .and_then(Value::as_str)
    }

    /// Sets the dependency `name` to `value` in the kind `kind`, removing it
    /// from the other kinds of installation.
    pub fn set_dependency(&mut self, kind: &str, name: &str, value: &str) {
        for other in ["dependencies", "devDependencies", "optionalDependencies"] {
            if other != kind
                && let Some(Value::Object(map)) = self.data.get_mut(other)
            {
                map.remove(name);
            }
        }
        let entry = self
            .data
            .entry(kind.to_owned())
            .or_insert_with(|| Value::Object(Map::new()));
        if let Value::Object(map) = entry {
            map.insert(name.to_owned(), Value::String(value.to_owned()));
            let mut sorted: Vec<(String, Value)> = std::mem::take(map).into_iter().collect();
            sorted.sort_by(|a, b| a.0.cmp(&b.0));
            map.extend(sorted);
        }
    }

    /// Removes the dependency `name` from every kind; whether it was present.
    pub fn remove_dependency(&mut self, name: &str) -> bool {
        let mut removed = false;
        for kind in KINDS {
            if let Some(Value::Object(map)) = self.data.get_mut(kind) {
                removed |= map.remove(name).is_some();
            }
        }
        removed
    }

    /// The executables of the package as pairs command and path.
    #[must_use]
    pub fn bins(&self) -> Vec<(String, String)> {
        bins_of(&self.data)
    }
}

/// The dependencies of the kind `kind` of a manifest object.
#[must_use]
pub fn dependencies_of(data: &Map<String, Value>, kind: &str) -> Vec<(String, String)> {
    data.get(kind)
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .map(|(name, value)| (name.clone(), value.as_str().unwrap_or("*").to_owned()))
                .collect()
        })
        .unwrap_or_default()
}

/// The executables of a manifest object: `bin` as a string (the command is
/// the name without the scope) or as an object.
#[must_use]
pub fn bins_of(data: &Map<String, Value>) -> Vec<(String, String)> {
    match data.get("bin") {
        Some(Value::String(path)) => {
            let name = data.get("name").and_then(Value::as_str).unwrap_or("");
            let command = name.rsplit('/').next().unwrap_or(name);
            if command.is_empty() {
                Vec::new()
            } else {
                vec![(command.to_owned(), path.clone())]
            }
        }
        Some(Value::Object(map)) => map
            .iter()
            .filter_map(|(command, path)| Some((command.clone(), path.as_str()?.to_owned())))
            .collect(),
        _ => Vec::new(),
    }
}

/// The nearest directory from `start` upwards that holds `package.json`.
#[must_use]
pub fn find_project(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|directory| directory.join("package.json").is_file())
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: a write keeps keys order and indentation.
    #[test]
    fn a_write_keeps_keys_order_and_indentation() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(
            directory.path().join("package.json"),
            "{\n    \"name\": \"x\",\n    \"zeta\": 1,\n    \"alpha\": 2\n}\n",
        )
        .unwrap();
        let mut manifest = Manifest::read(directory.path()).unwrap();
        manifest.set_dependency("dependencies", "b", "^1.0.0");
        manifest.set_dependency("dependencies", "a", "^2.0.0");
        manifest.write().unwrap();
        let text = std::fs::read_to_string(directory.path().join("package.json")).unwrap();
        assert!(text.starts_with("{\n    \"name\": \"x\",\n    \"zeta\": 1,\n    \"alpha\": 2,"));
        assert!(text.find("\"a\"").unwrap() < text.find("\"b\"").unwrap());
        assert!(text.ends_with("}\n"));
    }

    /// Covers the case: bins come from a string or an object.
    #[test]
    fn bins_come_from_a_string_or_an_object() {
        let data: Map<String, Value> =
            serde_json::from_str(r#"{"name":"@s/tool","bin":"cli.js"}"#).unwrap();
        assert_eq!(bins_of(&data), [("tool".to_owned(), "cli.js".to_owned())]);
        let data: Map<String, Value> =
            serde_json::from_str(r#"{"bin":{"a":"a.js","b":"b.js"}}"#).unwrap();
        assert_eq!(bins_of(&data).len(), 2);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
