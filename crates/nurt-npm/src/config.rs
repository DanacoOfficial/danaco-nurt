// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-npm::config
// Responsibility:   The settings of npm from .npmrc files, the environment and the command line.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The settings of npm.
//!
//! The settings come, from the weakest to the strongest, from the user file
//! `~/.npmrc` (or the file named by `NPM_CONFIG_USERCONFIG`), the project file
//! `.npmrc` next to `package.json`, the environment variables
//! `npm_config_<key>` and `NPM_CONFIG_<KEY>`, and the options `--<key>=<value>`
//! of the command line. A line of a file is `key=value`; `;` and `#` start a
//! comment; `${NAME}` in a value is the environment variable.
//!
//! | Key | Default | Use |
//! |---|---|---|
//! | `registry` | `https://registry.npmjs.org/` | the registry of the packages |
//! | `@scope:registry` | the registry | the registry of the packages of a scope |
//! | `//host/path/:_authToken` | none | the token sent to that registry |
//! | `cache` | `~/.npm/_nurt` | the downloaded tarballs |
//! | `prefix` | `~/.npm-global` | the target of `--global` |
//! | `ignore-scripts` | `false` | no lifecycle scripts |
//! | `production`, `omit` | none | `dev` leaves the development dependencies out |
//! | `save-exact` | `false` | `install` records the exact version instead of `^` |

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The default registry.
pub const DEFAULT_REGISTRY: &str = "https://registry.npmjs.org/";

/// The settings in force.
#[derive(Debug, Clone, Default)]
pub struct Config {
    values: BTreeMap<String, String>,
    /// The project file `.npmrc` that was read, for `config set --location project`.
    pub project_file: Option<PathBuf>,
    /// The user file `.npmrc`.
    pub user_file: Option<PathBuf>,
}

/// The home directory of the user.
#[must_use]
pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// Replaces `${NAME}` by the environment variable `NAME` (empty when unset).
fn substitute(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find('}') {
            Some(end) => {
                out.push_str(&std::env::var(&after[..end]).unwrap_or_default());
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Reads the lines `key=value` of an `.npmrc` text.
#[must_use]
pub fn parse_npmrc(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                return None;
            }
            let (key, value) = line.split_once('=')?;
            let value = value.trim().trim_matches('"');
            Some((key.trim().to_owned(), substitute(value)))
        })
        .collect()
}

impl Config {
    /// The settings for a project in `project`, with the options of the
    /// command line given as `key=value` pairs.
    #[must_use]
    pub fn load(project: &Path, options: &[(String, String)]) -> Config {
        let mut config = Config::default();
        let user_file = options
            .iter()
            .rev()
            .find(|(key, _)| key == "userconfig")
            .map(|(_, value)| PathBuf::from(value))
            .or_else(|| std::env::var_os("NPM_CONFIG_USERCONFIG").map(PathBuf::from))
            .or_else(|| home().map(|home| home.join(".npmrc")));
        if let Some(file) = &user_file {
            config.read_file(file);
        }
        config.user_file = user_file;
        let project_file = project.join(".npmrc");
        if project_file.is_file() {
            config.read_file(&project_file);
        }
        config.project_file = Some(project_file);
        for (name, value) in std::env::vars() {
            let lower = name.to_ascii_lowercase();
            if let Some(key) = lower.strip_prefix("npm_config_") {
                config.values.insert(key.replace('_', "-"), value);
            }
        }
        for (key, value) in options {
            config.values.insert(key.clone(), value.clone());
        }
        config
    }

    /// Reads the `.npmrc` file and adds its entries to the configuration.
    fn read_file(&mut self, file: &Path) {
        if let Ok(text) = std::fs::read_to_string(file) {
            for (key, value) in parse_npmrc(&text) {
                self.values.insert(key, value);
            }
        }
    }

    /// The value of `key`.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Whether `key` is set to `true`.
    #[must_use]
    pub fn flag(&self, key: &str) -> bool {
        self.get(key)
            .is_some_and(|value| value.is_empty() || value.eq_ignore_ascii_case("true"))
    }

    /// Every setting, for `npm config list`.
    #[must_use]
    pub fn entries(&self) -> &BTreeMap<String, String> {
        &self.values
    }

    /// The registry of `package`: the registry of its scope, or the default.
    #[must_use]
    pub fn registry_for(&self, package: &str) -> String {
        let scoped = package
            .strip_prefix('@')
            .and_then(|rest| rest.split_once('/'))
            .and_then(|(scope, _)| self.get(&format!("@{scope}:registry")));
        let registry = scoped
            .or_else(|| self.get("registry"))
            .unwrap_or(DEFAULT_REGISTRY);
        if registry.ends_with('/') {
            registry.to_owned()
        } else {
            format!("{registry}/")
        }
    }

    /// The token of the registry that serves `url`: the setting
    /// `//host/path/:_authToken` with the longest path that begins the URL.
    #[must_use]
    pub fn token_for(&self, url: &str) -> Option<String> {
        let without_scheme = url.split_once("//").map_or(url, |(_, rest)| rest);
        self.values
            .iter()
            .filter_map(|(key, value)| {
                let prefix = key.strip_prefix("//")?.strip_suffix(":_authToken")?;
                without_scheme
                    .starts_with(prefix)
                    .then_some((prefix.len(), value.clone()))
            })
            .max_by_key(|(length, _)| *length)
            .map(|(_, value)| value)
    }

    /// The directory of the cache of tarballs.
    #[must_use]
    pub fn cache_dir(&self) -> PathBuf {
        match self.get("cache") {
            Some(directory) => PathBuf::from(directory),
            None => home()
                .unwrap_or_else(std::env::temp_dir)
                .join(".npm")
                .join("_nurt"),
        }
    }

    /// The prefix of a global installation.
    #[must_use]
    pub fn prefix(&self) -> PathBuf {
        match self.get("prefix") {
            Some(directory) => PathBuf::from(directory),
            None => home()
                .unwrap_or_else(std::env::temp_dir)
                .join(".npm-global"),
        }
    }

    /// Whether the development dependencies are left out.
    #[must_use]
    pub fn omit_dev(&self) -> bool {
        self.flag("production")
            || self
                .get("omit")
                .is_some_and(|value| value.split([',', ' ']).any(|part| part == "dev"))
            || std::env::var("NODE_ENV").is_ok_and(|value| value == "production")
    }
}

/// Writes the setting into the project or user file, replacing the line of
/// the key when it exists; the value `None` removes the key.
///
/// # Errors
///
/// The error of the file system.
pub fn write_setting(file: &Path, key: &str, value: Option<&str>) -> std::io::Result<()> {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let mut lines: Vec<String> = text
        .lines()
        .filter(|line| {
            line.split_once('=')
                .is_none_or(|(name, _)| name.trim() != key)
        })
        .map(str::to_owned)
        .collect();
    if let Some(value) = value {
        lines.push(format!("{key}={value}"));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    std::fs::write(file, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: lines are read without comments and with variables.
    #[test]
    fn lines_are_read_without_comments_and_with_variables() {
        let pairs = parse_npmrc("; comment\nregistry=https://r.example/\n# x\nkey = \"v\"\n");
        assert_eq!(
            pairs[0],
            ("registry".to_owned(), "https://r.example/".to_owned())
        );
        assert_eq!(pairs[1], ("key".to_owned(), "v".to_owned()));
    }

    /// Covers the case: scopes and tokens select the registry.
    #[test]
    fn scopes_and_tokens_select_the_registry() {
        let mut config = Config::default();
        config
            .values
            .insert("@acme:registry".into(), "https://npm.acme.test".into());
        config
            .values
            .insert("//npm.acme.test/:_authToken".into(), "secret".into());
        assert_eq!(config.registry_for("@acme/tool"), "https://npm.acme.test/");
        assert_eq!(config.registry_for("left-pad"), DEFAULT_REGISTRY);
        assert_eq!(
            config
                .token_for("https://npm.acme.test/@acme%2ftool")
                .as_deref(),
            Some("secret")
        );
        assert_eq!(config.token_for("https://registry.npmjs.org/x"), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
