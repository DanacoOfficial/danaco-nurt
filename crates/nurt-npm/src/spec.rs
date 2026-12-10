// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-npm::spec
// Responsibility:   Package specifiers of the command line and of package.json.
// Dependencies:     crate::semver
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Package specifiers.
//!
//! A specifier of the command line is `name`, `name@range`, `name@tag`,
//! `@scope/name@range`, `alias@npm:name@range`, a path (`./dir`, `file:dir`)
//! or a tarball (`./pkg.tgz`, `https://host/pkg.tgz`). A value of the
//! dependencies of `package.json` is a range, a tag, `npm:name@range`,
//! `file:path` or a tarball URL. Git references are recognized and refused
//! with a clear message.

use crate::semver::Range;

/// What a specifier asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A range of versions of the registry.
    Range(String),
    /// A distribution tag of the registry (`latest`, `next`).
    Tag(String),
    /// A directory or a tarball file on the disk.
    Path(String),
    /// A tarball at a URL.
    Url(String),
    /// A git repository; not supported.
    Git(String),
}

/// A specifier: the name under `node_modules`, the name in the registry and
/// the target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    /// The name under `node_modules` and in `dependencies`.
    pub name: String,
    /// The name in the registry; differs from `name` for an alias.
    pub registry_name: String,
    /// The requested target.
    pub target: Target,
}

/// Reports whether the text is a path.
fn is_path(text: &str) -> bool {
    text.starts_with("./")
        || text.starts_with("../")
        || text.starts_with('/')
        || text.starts_with(".\\")
        || text.starts_with("..\\")
        || text.starts_with('~')
        || matches!(text.as_bytes(), [drive, b':', _, ..] if drive.is_ascii_alphabetic())
        || text.ends_with(".tgz")
        || text.ends_with(".tar.gz")
        || text == "."
        || text == ".."
}

/// Reports whether the text is a Git address.
fn is_git(text: &str) -> bool {
    text.starts_with("git+")
        || text.starts_with("git:")
        || text.starts_with("github:")
        || text.starts_with("gitlab:")
        || text.starts_with("bitbucket:")
        || text.ends_with(".git")
        || (text.contains('/') && !text.contains(':') && !text.starts_with('@') && !is_path(text))
}

/// Reads the value of a dependency of `package.json`.
#[must_use]
pub fn target_of(value: &str) -> Target {
    let value = value.trim();
    if let Some(path) = value.strip_prefix("file:") {
        return Target::Path(path.to_owned());
    }
    if value.starts_with("http://") || value.starts_with("https://") {
        return Target::Url(value.to_owned());
    }
    if is_git(value) {
        return Target::Git(value.to_owned());
    }
    if value.is_empty() || value == "*" {
        return Target::Range("*".to_owned());
    }
    if Range::parse(value).is_some() {
        Target::Range(value.to_owned())
    } else {
        Target::Tag(value.to_owned())
    }
}

/// Reads a dependency `name` with the value `value` of `package.json`.
#[must_use]
pub fn from_dependency(name: &str, value: &str) -> Spec {
    if let Some(aliased) = value.strip_prefix("npm:") {
        let inner = parse(aliased);
        return Spec {
            name: name.to_owned(),
            registry_name: inner.registry_name,
            target: inner.target,
        };
    }
    Spec {
        name: name.to_owned(),
        registry_name: name.to_owned(),
        target: target_of(value),
    }
}

/// Reads a specifier of the command line.
#[must_use]
pub fn parse(text: &str) -> Spec {
    let text = text.trim();
    if let Some(path) = text.strip_prefix("file:") {
        return Spec {
            name: String::new(),
            registry_name: String::new(),
            target: Target::Path(path.to_owned()),
        };
    }
    if text.starts_with("http://") || text.starts_with("https://") {
        return Spec {
            name: String::new(),
            registry_name: String::new(),
            target: Target::Url(text.to_owned()),
        };
    }
    if is_path(text) {
        return Spec {
            name: String::new(),
            registry_name: String::new(),
            target: Target::Path(text.to_owned()),
        };
    }
    let split_at = if let Some(rest) = text.strip_prefix('@') {
        rest.find('@').map(|index| index + 1)
    } else {
        text.find('@')
    };
    let (name, value) = match split_at {
        Some(index) => (&text[..index], &text[index + 1..]),
        None => (text, ""),
    };
    if let Some(aliased) = value.strip_prefix("npm:") {
        let inner = parse(aliased);
        return Spec {
            name: name.to_owned(),
            registry_name: inner.registry_name,
            target: inner.target,
        };
    }
    if is_git(text) && split_at.is_none() {
        return Spec {
            name: String::new(),
            registry_name: String::new(),
            target: Target::Git(text.to_owned()),
        };
    }
    let target = if value.is_empty() {
        Target::Tag("latest".to_owned())
    } else {
        target_of(value)
    };
    Spec {
        name: name.to_owned(),
        registry_name: name.to_owned(),
        target,
    }
}

/// Whether `name` is a valid name of a package.
#[must_use]
pub fn valid_name(name: &str) -> bool {
    let bare = match name.strip_prefix('@') {
        Some(rest) => match rest.split_once('/') {
            Some((scope, bare)) if !scope.is_empty() => bare,
            _ => return false,
        },
        None => name,
    };
    !bare.is_empty()
        && name.len() <= 214
        && !bare.starts_with('.')
        && !bare.starts_with('_')
        && bare
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-._~".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: names ranges tags and aliases are read.
    #[test]
    fn names_ranges_tags_and_aliases_are_read() {
        assert_eq!(parse("left-pad").target, Target::Tag("latest".into()));
        assert_eq!(parse("left-pad@^1.2").target, Target::Range("^1.2".into()));
        let scoped = parse("@types/node@next");
        assert_eq!(scoped.name, "@types/node");
        assert_eq!(scoped.target, Target::Tag("next".into()));
        let alias = parse("old@npm:lodash@4");
        assert_eq!(
            (alias.name.as_str(), alias.registry_name.as_str()),
            ("old", "lodash")
        );
        assert_eq!(alias.target, Target::Range("4".into()));
        assert_eq!(parse("./lib").target, Target::Path("./lib".into()));
        assert!(matches!(parse("github:user/repo").target, Target::Git(_)));
        assert!(matches!(parse("user/repo").target, Target::Git(_)));
    }

    /// Covers the case: dependency values are read.
    #[test]
    fn dependency_values_are_read() {
        assert_eq!(target_of(""), Target::Range("*".into()));
        assert_eq!(target_of("file:../x"), Target::Path("../x".into()));
        assert_eq!(from_dependency("a", "npm:b@1").registry_name, "b");
    }

    /// Covers the case: names are validated.
    #[test]
    fn names_are_validated() {
        assert!(valid_name("@scope/pkg"));
        assert!(valid_name("pkg.js"));
        assert!(!valid_name("Pkg"));
        assert!(!valid_name("@scope"));
        assert!(!valid_name(".hidden"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
