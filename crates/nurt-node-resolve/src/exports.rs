// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-resolve/src/exports.rs
// Responsibility:   Matching of exports and imports: subpath patterns, conditions and targets.
// Dependencies:     serde_json, url, crate::resolver
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Matching of the `exports` and `imports` fields of `package.json`.
//!
//! The functions are the algorithms of "Resolution Algorithm Specification" of
//! the ES module documentation of Node.js, in the form that
//! `lib/internal/modules/esm/resolve.js` implements them:
//!
//! * `PACKAGE_EXPORTS_RESOLVE`: [`Resolver::package_exports_resolve`];
//! * `PACKAGE_IMPORTS_RESOLVE`: [`Resolver::package_imports_resolve`];
//! * `PACKAGE_IMPORTS_EXPORTS_RESOLVE`: the exact-key and the pattern search
//!   inside both functions, ordered by [`pattern_key_compare`];
//! * `PACKAGE_TARGET_RESOLVE`: strings, arrays of fallbacks and objects of
//!   conditions in the order of the keys of the package.
//!
//! A target resolves to a URL, to `null` (an explicit block) or to
//! `undefined` (no condition matched). The distinction decides whether an
//! array of fallbacks continues and whether `exports` reports the subpath as
//! not exported.

use serde_json::{Map, Value};
use url::Url;

use crate::error::{ErrorCode, ResolveError};
use crate::options::Conditions;
use crate::resolver::Resolver;

/// Everything a target resolution needs from its caller.
pub(crate) struct TargetContext<'a> {
    pub(crate) package_json_url: &'a Url,
    pub(crate) base: Option<&'a Url>,
    pub(crate) conditions: &'a Conditions,
}

/// Outcome of the resolution of a target.
pub(crate) enum Target {
    Resolved(Url),
    Null,
    Undefined,
}

/// Compares two keys that may contain one `*`, in descending order of
/// specificity: a longer part before the `*` first, then the longer key.
///
/// Returns `-1` when `a` is more specific, `1` when `b` is, `0` when they are
/// equally specific. A key without `*` is less specific than a key with one
/// of the same base length.
pub fn pattern_key_compare(a: &str, b: &str) -> i32 {
    let star_a = a.find('*');
    let star_b = b.find('*');
    let base_a = star_a.map_or_else(|| js_len(a), |index| js_len(&a[..index]) + 1);
    let base_b = star_b.map_or_else(|| js_len(b), |index| js_len(&b[..index]) + 1);
    if base_a > base_b {
        return -1;
    }
    if base_b > base_a {
        return 1;
    }
    if star_a.is_none() {
        return 1;
    }
    if star_b.is_none() {
        return -1;
    }
    if js_len(a) > js_len(b) {
        return -1;
    }
    if js_len(b) > js_len(a) {
        return 1;
    }
    0
}

/// Length in UTF-16 code units, the unit of `String.prototype.length`.
fn js_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// `true` when `key` is a canonical array index of ECMAScript: a decimal
/// integer without sign or leading zeros below 2^32 - 1.
fn is_array_index(key: &str) -> bool {
    if key.is_empty() || !key.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    if key.len() > 1 && key.starts_with('0') {
        return false;
    }
    key.parse::<u64>().is_ok_and(|number| number < 0xFFFF_FFFF)
}

/// `true` when a segment is `.`, `..` or `node_modules` in any case and with
/// any percent-encoding, or (when `empty_counts` is set) is empty.
fn is_invalid_segment(segment: &str, empty_counts: bool) -> bool {
    if segment.is_empty() {
        return empty_counts;
    }
    let bytes = segment.as_bytes();
    let mut decoded: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        if byte == b'%'
            && let Some([high, low]) = bytes.get(index + 1..index + 3)
            && let (Some(high), Some(low)) = (
                char::from(*high).to_digit(16),
                char::from(*low).to_digit(16),
            )
        {
            decoded.push(num_traits::AsPrimitive::<u8>::as_(high * 16 + low));
            index += 3;
            continue;
        }
        decoded.push(byte);
        index += 1;
    }
    decoded.eq_ignore_ascii_case(b".")
        || decoded.eq_ignore_ascii_case(b"..")
        || decoded.eq_ignore_ascii_case(b"node_modules")
}

/// `true` when a path or a subpath has an invalid segment. Segments are
/// separated by `/` and `\`.
fn has_invalid_segment(text: &str, empty_counts: bool) -> bool {
    text.split(['/', '\\'])
        .any(|segment| is_invalid_segment(segment, empty_counts))
}

/// Reports whether the text has two separators in a row.
fn has_double_separator(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes
        .windows(2)
        .any(|pair| matches!(pair, [b'/' | b'\\', b'/' | b'\\']))
}

impl Resolver {
    /// `PACKAGE_EXPORTS_RESOLVE`: resolves `package_subpath` (`.` or `./x`)
    /// against the `exports` of a package.
    ///
    /// `package_json_url` is the URL of the `package.json`. `base` is the URL
    /// of the importing module and only appears in messages. The shorthand
    /// forms (a string, an array, or an object of conditions as `exports`)
    /// stand for the main entry point.
    pub fn package_exports_resolve(
        &self,
        package_json_url: &Url,
        package_subpath: &str,
        exports: &Value,
        base: Option<&Url>,
        conditions: &Conditions,
    ) -> Result<Url, ResolveError> {
        let context = TargetContext {
            package_json_url,
            base,
            conditions,
        };
        let sugar = self.is_conditional_exports_main_sugar(exports, &context)?;
        let owned: Map<String, Value>;
        let map: &Map<String, Value> = match exports {
            Value::Object(map) if !sugar => map,
            _ => {
                let mut wrapper = Map::new();
                if sugar {
                    wrapper.insert(".".to_string(), exports.clone());
                }
                owned = wrapper;
                &owned
            }
        };

        if !package_subpath.contains('*')
            && !package_subpath.ends_with('/')
            && let Some(target) = map.get(package_subpath)
        {
            let outcome = self.resolve_package_target(
                &context,
                target,
                "",
                package_subpath,
                false,
                false,
                false,
            )?;
            return self.exports_result(outcome, package_subpath, &context);
        }

        let mut best_match = String::new();
        let mut best_subpath = String::new();
        for key in map.keys() {
            let Some(star) = key.find('*') else {
                continue;
            };
            if !package_subpath.starts_with(&key[..star]) {
                continue;
            }
            if package_subpath.ends_with('/') {
                self.emit_trailing_slash_deprecation(package_subpath, &context);
            }
            let trailer = &key[star + 1..];
            if package_subpath.len() >= key.len()
                && package_subpath.ends_with(trailer)
                && pattern_key_compare(&best_match, key) == 1
                && key.rfind('*') == Some(star)
            {
                best_match = key.clone();
                best_subpath =
                    package_subpath[star..package_subpath.len() - trailer.len()].to_string();
            }
        }
        if !best_match.is_empty()
            && let Some(target) = map.get(&best_match)
        {
            let outcome = self.resolve_package_target(
                &context,
                target,
                &best_subpath,
                &best_match,
                true,
                false,
                package_subpath.ends_with('/'),
            )?;
            return self.exports_result(outcome, package_subpath, &context);
        }
        Err(self.exports_not_found(package_subpath, &context))
    }

    /// `PACKAGE_IMPORTS_RESOLVE`: resolves a specifier that starts with `#`
    /// against the `imports` of the package that governs `base`.
    pub fn package_imports_resolve(
        &self,
        name: &str,
        base: &Url,
        conditions: &Conditions,
    ) -> Result<Url, ResolveError> {
        let base_path = self.url_to_path(base)?;
        if name == "#" || name.ends_with('/') {
            return Err(ResolveError::invalid_module_specifier(
                name,
                "is not a valid internal imports specifier name",
                Some(&base_path),
            ));
        }
        let scope = self.package_scope(&base_path)?;
        let mut package_dir: Option<String> = None;
        if let Some(package) = &scope {
            let package_json_url = self.path_to_url(&package.path)?;
            package_dir = Some(self.package_directory_for_message(&package_json_url));
            if let Some(Value::Object(imports)) = &package.imports {
                let context = TargetContext {
                    package_json_url: &package_json_url,
                    base: Some(base),
                    conditions,
                };
                if !name.contains('*') && imports.contains_key(name) {
                    if let Some(target) = imports.get(name) {
                        let outcome = self.resolve_package_target(
                            &context, target, "", name, false, true, false,
                        )?;
                        if let Target::Resolved(url) = outcome {
                            return Ok(url);
                        }
                    }
                } else {
                    let mut best_match = String::new();
                    let mut best_subpath = String::new();
                    for key in imports.keys() {
                        let Some(star) = key.find('*') else {
                            continue;
                        };
                        if !name.starts_with(&key[..star]) {
                            continue;
                        }
                        let trailer = &key[star + 1..];
                        if name.len() >= key.len()
                            && name.ends_with(trailer)
                            && pattern_key_compare(&best_match, key) == 1
                            && key.rfind('*') == Some(star)
                        {
                            best_match = key.clone();
                            best_subpath = name[star..name.len() - trailer.len()].to_string();
                        }
                    }
                    if !best_match.is_empty()
                        && let Some(target) = imports.get(&best_match)
                    {
                        let outcome = self.resolve_package_target(
                            &context,
                            target,
                            &best_subpath,
                            &best_match,
                            true,
                            true,
                            false,
                        )?;
                        if let Target::Resolved(url) = outcome {
                            return Ok(url);
                        }
                    }
                }
            }
        }
        Err(ResolveError::package_import_not_defined(
            name,
            package_dir.as_deref(),
            &base_path,
        ))
    }

    /// Turns the outcome of the resolution of the exports into the result or the error for the package subpath.
    fn exports_result(
        &self,
        outcome: Target,
        package_subpath: &str,
        context: &TargetContext<'_>,
    ) -> Result<Url, ResolveError> {
        match outcome {
            Target::Resolved(url) => Ok(url),
            Target::Null | Target::Undefined => {
                Err(self.exports_not_found(package_subpath, context))
            }
        }
    }

    /// Builds the error for a subpath that the exports of the package do not contain.
    fn exports_not_found(&self, subpath: &str, context: &TargetContext<'_>) -> ResolveError {
        let base = context.base.map(|base| self.url_to_path_for_message(base));
        ResolveError::package_path_not_exported(
            &self.package_directory_for_message(context.package_json_url),
            subpath,
            base.as_deref(),
        )
    }

    /// Directory of a package with a trailing separator, as it appears in
    /// messages: `/app/node_modules/pkg/`.
    pub(crate) fn package_directory_for_message(&self, package_json_url: &Url) -> String {
        match package_json_url.join(".") {
            Ok(directory) => self.url_to_path_for_message(&directory),
            Err(_) => package_json_url.as_str().to_string(),
        }
    }

    /// Reports whether the exports are the shorthand of conditional exports for the main entry.
    fn is_conditional_exports_main_sugar(
        &self,
        exports: &Value,
        context: &TargetContext<'_>,
    ) -> Result<bool, ResolveError> {
        match exports {
            Value::String(_) | Value::Array(_) => Ok(true),
            Value::Object(map) => {
                let mut state: Option<bool> = None;
                for key in map.keys() {
                    let conditional = key.is_empty() || !key.starts_with('.');
                    match state {
                        None => state = Some(conditional),
                        Some(previous) if previous != conditional => {
                            return Err(ResolveError::invalid_package_config(
                                &self.url_to_path_for_message(context.package_json_url),
                                context.base.map(Url::as_str),
                                Some(
                                    "\"exports\" cannot contain some keys starting with '.' and some not. The exports object must either be an object of package subpath keys or an object of main entry condition name keys only.",
                                ),
                            ));
                        }
                        Some(_) => {}
                    }
                }
                Ok(state.unwrap_or(false))
            }
            _ => Ok(false),
        }
    }

    /// `PACKAGE_TARGET_RESOLVE` for one target value.
    #[allow(
        clippy::too_many_arguments,
        reason = "the parameters are those of the specified algorithm"
    )]
    /// Resolves the target of the package for the subpath and the key.
    pub(crate) fn resolve_package_target(
        &self,
        context: &TargetContext<'_>,
        target: &Value,
        subpath: &str,
        key: &str,
        pattern: bool,
        internal: bool,
        is_path_map: bool,
    ) -> Result<Target, ResolveError> {
        match target {
            Value::String(text) => self
                .resolve_target_string(context, text, subpath, key, pattern, internal, is_path_map)
                .map(Target::Resolved),
            Value::Array(items) => {
                if items.is_empty() {
                    return Ok(Target::Null);
                }
                let mut last_null = false;
                let mut last_error: Option<ResolveError> = None;
                for item in items {
                    match self.resolve_package_target(
                        context,
                        item,
                        subpath,
                        key,
                        pattern,
                        internal,
                        is_path_map,
                    ) {
                        Err(error) => {
                            if error.code == ErrorCode::InvalidPackageTarget {
                                last_error = Some(error);
                                last_null = false;
                                continue;
                            }
                            return Err(error);
                        }
                        Ok(Target::Undefined) => {}
                        Ok(Target::Null) => {
                            last_null = true;
                            last_error = None;
                        }
                        Ok(resolved) => return Ok(resolved),
                    }
                }
                if let Some(error) = last_error {
                    return Err(error);
                }
                Ok(if last_null {
                    Target::Null
                } else {
                    Target::Undefined
                })
            }
            Value::Object(map) => {
                if map.keys().any(|name| is_array_index(name)) {
                    return Err(ResolveError::invalid_package_config(
                        &self.url_to_path_for_message(context.package_json_url),
                        context.base.map(Url::as_str),
                        Some("\"exports\" cannot contain numeric property keys."),
                    ));
                }
                for (name, value) in map {
                    if name == "default" || context.conditions.contains(name) {
                        let outcome = self.resolve_package_target(
                            context,
                            value,
                            subpath,
                            key,
                            pattern,
                            internal,
                            is_path_map,
                        )?;
                        if let Target::Undefined = outcome {
                            continue;
                        }
                        return Ok(outcome);
                    }
                }
                Ok(Target::Undefined)
            }
            Value::Null => Ok(Target::Null),
            other => Err(self.invalid_target(context, key, other, internal)),
        }
    }

    /// Builds the error for an invalid target of the package.
    fn invalid_target(
        &self,
        context: &TargetContext<'_>,
        key: &str,
        target: &Value,
        internal: bool,
    ) -> ResolveError {
        let text = match target {
            Value::String(text) => text.clone(),
            Value::Object(_) | Value::Array(_) => serde_json::to_string(target).unwrap_or_default(),
            other => other.to_string(),
        };
        self.invalid_target_text(context, key, &text, internal)
    }

    /// Builds the error for an invalid target of the package given as text.
    fn invalid_target_text(
        &self,
        context: &TargetContext<'_>,
        key: &str,
        text: &str,
        internal: bool,
    ) -> ResolveError {
        let base = context.base.map(|base| self.url_to_path_for_message(base));
        ResolveError::invalid_package_target(
            &self.package_directory_for_message(context.package_json_url),
            key,
            text,
            internal,
            base.as_deref(),
        )
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "the parameters are those of the specified algorithm"
    )]
    /// Resolves a string target of the package for the subpath and the key.
    fn resolve_target_string(
        &self,
        context: &TargetContext<'_>,
        target: &str,
        subpath: &str,
        key: &str,
        pattern: bool,
        internal: bool,
        is_path_map: bool,
    ) -> Result<Url, ResolveError> {
        if !subpath.is_empty() && !pattern && !target.ends_with('/') {
            return Err(self.invalid_target_text(context, key, target, internal));
        }
        if !target.starts_with("./") {
            if internal
                && !target.starts_with('/')
                && !target.starts_with("../")
                && Url::parse(target).is_err()
            {
                let specifier = if pattern {
                    target.replace('*', subpath)
                } else {
                    format!("{target}{subpath}")
                };
                return self.package_resolve(
                    &specifier,
                    context.package_json_url,
                    context.conditions,
                );
            }
            return Err(self.invalid_target_text(context, key, target, internal));
        }

        let relative = &target[2..];
        if has_invalid_segment(relative, true) {
            if has_invalid_segment(relative, false) {
                return Err(self.invalid_target_text(context, key, target, internal));
            }
            if !is_path_map {
                let request = if pattern {
                    key.replacen('*', subpath, 1)
                } else {
                    format!("{key}{subpath}")
                };
                let shown = if pattern {
                    target.replace('*', subpath)
                } else {
                    target.to_string()
                };
                self.emit_invalid_segment_deprecation(
                    context, &shown, &request, key, internal, true,
                );
            }
        }

        let resolved = context
            .package_json_url
            .join(target)
            .map_err(|_| self.invalid_target_text(context, key, target, internal))?;
        let package_path = match context.package_json_url.join(".") {
            Ok(directory) => directory.path().to_string(),
            Err(_) => String::new(),
        };
        if !resolved.path().starts_with(&package_path) {
            return Err(self.invalid_target_text(context, key, target, internal));
        }
        if subpath.is_empty() {
            return Ok(resolved);
        }

        if has_invalid_segment(subpath, true) {
            let request = if pattern {
                key.replacen('*', subpath, 1)
            } else {
                format!("{key}{subpath}")
            };
            if has_invalid_segment(subpath, false) {
                let package_path_text = self.url_to_path_for_message(context.package_json_url);
                let reason = format!(
                    "request is not a valid match in pattern \"{key}\" for the \"{}\" resolution of {package_path_text}",
                    if internal { "imports" } else { "exports" }
                );
                let base = context.base.map(|base| self.url_to_path_for_message(base));
                return Err(ResolveError::invalid_module_specifier(
                    &request,
                    &reason,
                    base.as_deref(),
                ));
            }
            if !is_path_map {
                let shown = if pattern {
                    target.replace('*', subpath)
                } else {
                    target.to_string()
                };
                self.emit_invalid_segment_deprecation(
                    context, &shown, &request, key, internal, false,
                );
            }
        }

        if pattern {
            let replaced = resolved.as_str().replace('*', subpath);
            return Url::parse(&replaced).map_err(|_| ResolveError::invalid_url(&replaced));
        }
        resolved
            .join(subpath)
            .map_err(|_| ResolveError::invalid_url(&format!("{}{subpath}", resolved.as_str())))
    }

    /// Emits the deprecation warning for a target pattern with a trailing slash.
    fn emit_trailing_slash_deprecation(&self, matched: &str, context: &TargetContext<'_>) {
        let package_json_path = self.url_to_path_for_message(context.package_json_url);
        let base = context
            .base
            .map(|base| format!(" imported from {}", self.url_to_path_for_message(base)))
            .unwrap_or_default();
        let message = format!(
            "Use of deprecated trailing slash pattern mapping \"{matched}\" in the \"exports\" field module resolution of the package at {package_json_path}{base}. Mapping specifiers ending in \"/\" is no longer supported."
        );
        self.warn_once(format!("{package_json_path}|{matched}"), "DEP0155", message);
    }

    /// Emits the deprecation warning for a target that contains an invalid segment.
    fn emit_invalid_segment_deprecation(
        &self,
        context: &TargetContext<'_>,
        target: &str,
        request: &str,
        matched: &str,
        internal: bool,
        is_target: bool,
    ) {
        let package_json_path = self.url_to_path_for_message(context.package_json_url);
        let double = has_double_separator(if is_target { target } else { request });
        let kind = if double {
            "double slash"
        } else {
            "leading or trailing slash matching"
        };
        let matched_text = if request != matched {
            format!("matched to \"{matched}\" ")
        } else {
            String::new()
        };
        let field = if internal { "imports" } else { "exports" };
        let base = context
            .base
            .map(|base| format!(" imported from {}", self.url_to_path_for_message(base)))
            .unwrap_or_default();
        let message = format!(
            "Use of deprecated {kind} resolving \"{target}\" for module request \"{request}\" {matched_text}in the \"{field}\" field module resolution of the package at {package_json_path}{base}."
        );
        self.warn("DEP0166", message);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
