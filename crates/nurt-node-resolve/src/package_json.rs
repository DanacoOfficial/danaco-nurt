// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-resolve/src/package_json.rs
// Responsibility:   Parsed package.json with the fields that resolution and package installation read.
// Dependencies:     serde_json, crate::error
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parsed `package.json`.
//!
//! [`PackageJson::parse`] reads the fields that module resolution depends on
//! with the rules of the native reader of Node.js: `name` must be a string,
//! `main` is used only when it is a string, `exports` and `imports` are kept
//! only when they are an object, an array or a string, `type` must be a string
//! and counts only as `commonjs` or `module`, `private` only as a boolean. A
//! file that is not a JSON object, or a field of the wrong type where the
//! rules demand one, is `ERR_INVALID_PACKAGE_CONFIG`.
//!
//! The whole document stays available as [`PackageJson::raw`], and the
//! accessors read the other fields that the package manager needs:
//! `version`, `bin`, `scripts`, the four dependency maps, `workspaces`,
//! `engines`, `os`, `cpu`, `files` and `publishConfig`.

use serde_json::{Map, Value};

use crate::error::ResolveError;

/// Value of the `type` field that selects the module system of `.js` files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PackageType {
    /// No `type` field, or a value other than `commonjs` and `module`.
    #[default]
    None,
    /// `"type": "commonjs"`.
    CommonJs,
    /// `"type": "module"`.
    Module,
}

impl PackageType {
    /// The text that `getPackageType` of Node.js returns: `none`, `commonjs`
    /// or `module`.
    pub const fn as_str(self) -> &'static str {
        match self {
            PackageType::None => "none",
            PackageType::CommonJs => "commonjs",
            PackageType::Module => "module",
        }
    }
}

/// Importing module that an invalid `package.json` is reported against.
#[derive(Clone, Copy, Debug)]
pub struct ImportContext<'a> {
    /// The specifier that was being resolved.
    pub specifier: &'a str,
    /// Path of the importing module.
    pub base_path: &'a str,
}

/// Parsed `package.json`.
#[derive(Clone, Debug)]
pub struct PackageJson {
    /// Absolute path of the `package.json` file.
    pub path: String,
    /// The `name` field.
    pub name: Option<String>,
    /// The `version` field when it is a string.
    pub version: Option<String>,
    /// The `main` field when it is a string.
    pub main: Option<String>,
    /// The `type` field.
    pub package_type: PackageType,
    /// The `exports` field when it is an object, an array or a string.
    pub exports: Option<Value>,
    /// The `imports` field when it is an object, an array or a string.
    pub imports: Option<Value>,
    /// The `private` field when it is a boolean.
    pub private: Option<bool>,
    /// The whole document.
    pub raw: Value,
}

impl PackageJson {
    /// Parses the content of the file at `path`.
    ///
    /// A UTF-8 byte order mark is skipped. `context` is the importing module
    /// of an ES module resolution; it only changes the message of the error.
    pub fn parse(
        path: &str,
        source: &[u8],
        context: Option<ImportContext<'_>>,
    ) -> Result<PackageJson, ResolveError> {
        let invalid = || {
            let message = match context {
                Some(context) => format!(
                    "Invalid package config {path} while importing \"{}\" from {}.",
                    context.specifier, context.base_path
                ),
                None => format!("Invalid package config {path}."),
            };
            ResolveError::invalid_package_config_text(message)
        };
        let text = source.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(source);
        let raw: Value = serde_json::from_slice(text).map_err(|_| invalid())?;
        let Value::Object(object) = &raw else {
            return Err(invalid());
        };
        let name = match object.get("name") {
            None => None,
            Some(Value::String(name)) => Some(name.clone()),
            Some(_) => return Err(invalid()),
        };
        let package_type = match object.get("type") {
            None => PackageType::None,
            Some(Value::String(kind)) => match kind.as_str() {
                "commonjs" => PackageType::CommonJs,
                "module" => PackageType::Module,
                _ => PackageType::None,
            },
            Some(_) => return Err(invalid()),
        };
        let structured = |key: &str| match object.get(key) {
            Some(value @ (Value::Object(_) | Value::Array(_) | Value::String(_))) => {
                Some(value.clone())
            }
            _ => None,
        };
        Ok(PackageJson {
            path: path.to_string(),
            name,
            version: object
                .get("version")
                .and_then(Value::as_str)
                .map(str::to_string),
            main: object
                .get("main")
                .and_then(Value::as_str)
                .map(str::to_string),
            package_type,
            exports: structured("exports"),
            imports: structured("imports"),
            private: object.get("private").and_then(Value::as_bool),
            raw,
        })
    }

    /// The top-level object of the document.
    pub fn object(&self) -> &Map<String, Value> {
        static EMPTY: std::sync::OnceLock<Map<String, Value>> = std::sync::OnceLock::new();
        match &self.raw {
            Value::Object(object) => object,
            _ => EMPTY.get_or_init(Map::new),
        }
    }

    /// Any top-level field.
    pub fn field(&self, key: &str) -> Option<&Value> {
        self.object().get(key)
    }

    /// A field that is an object whose values are strings, as ordered pairs.
    /// Entries with other values are skipped.
    pub fn string_map(&self, key: &str) -> Vec<(String, String)> {
        match self.field(key) {
            Some(Value::Object(object)) => object
                .iter()
                .filter_map(|(name, value)| {
                    value.as_str().map(|text| (name.clone(), text.to_string()))
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// A field that is an array of strings. Other elements are skipped.
    pub fn string_list(&self, key: &str) -> Vec<String> {
        match self.field(key) {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The `scripts` field.
    pub fn scripts(&self) -> Vec<(String, String)> {
        self.string_map("scripts")
    }

    /// The `dependencies` field.
    pub fn dependencies(&self) -> Vec<(String, String)> {
        self.string_map("dependencies")
    }

    /// The `devDependencies` field.
    pub fn dev_dependencies(&self) -> Vec<(String, String)> {
        self.string_map("devDependencies")
    }

    /// The `peerDependencies` field.
    pub fn peer_dependencies(&self) -> Vec<(String, String)> {
        self.string_map("peerDependencies")
    }

    /// The `optionalDependencies` field.
    pub fn optional_dependencies(&self) -> Vec<(String, String)> {
        self.string_map("optionalDependencies")
    }

    /// The `engines` field.
    pub fn engines(&self) -> Vec<(String, String)> {
        self.string_map("engines")
    }

    /// The `os` field.
    pub fn os(&self) -> Vec<String> {
        self.string_list("os")
    }

    /// The `cpu` field.
    pub fn cpu(&self) -> Vec<String> {
        self.string_list("cpu")
    }

    /// The `files` field.
    pub fn files(&self) -> Vec<String> {
        self.string_list("files")
    }

    /// The `publishConfig` field.
    pub fn publish_config(&self) -> Option<&Value> {
        self.field("publishConfig")
    }

    /// The executables of the package as `(command, file)` pairs. A string
    /// `bin` names one command that has the name of the package without its
    /// scope.
    pub fn bin(&self) -> Vec<(String, String)> {
        match self.field("bin") {
            Some(Value::String(file)) => {
                let name = self.name.as_deref().unwrap_or_default();
                let command = name.rsplit('/').next().unwrap_or(name);
                if command.is_empty() {
                    Vec::new()
                } else {
                    vec![(command.to_string(), file.clone())]
                }
            }
            Some(Value::Object(_)) => self.string_map("bin"),
            _ => Vec::new(),
        }
    }

    /// The workspace patterns: the `workspaces` array, or its `packages`
    /// member when `workspaces` is an object.
    pub fn workspaces(&self) -> Vec<String> {
        match self.field("workspaces") {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect(),
            Some(Value::Object(object)) => match object.get("packages") {
                Some(Value::Array(items)) => items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
