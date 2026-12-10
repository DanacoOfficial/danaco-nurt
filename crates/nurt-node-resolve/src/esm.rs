// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-resolve/src/esm.rs
// Responsibility:   ES module resolution: ESM_RESOLVE, PACKAGE_RESOLVE, format determination.
// Dependencies:     url, crate::resolver, crate::exports, crate::cjs
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! ES module resolution.
//!
//! [`Resolver::esm_resolve`] is `ESM_RESOLVE` of the specification of Node.js:
//! the specifier is a URL, a relative or absolute reference, an internal
//! `#imports` name or a bare package specifier. A `file:` result is checked
//! (encoded separators, directories, existence), resolved to its real path
//! unless symbolic links are preserved, and given its format
//! (`ESM_FILE_FORMAT`). The result carries the URL and the [`FileFormat`].
//!
//! Resolution does not load. Two checks that Node.js makes when loading are
//! separate functions: [`Resolver::check_load_url`] (the URL scheme and the
//! name of a `node:` module) and [`Resolver::file_format`] with
//! `ignore_errors` unset (an extension that has no format).

use url::Url;

use crate::cjs::{CjsParent, CjsResolution, CjsResolveOptions};
use crate::error::{ErrorCode, ResolveError, json_quote};
use crate::file_url::file_url_to_path;
use crate::format::{FileFormat, ModuleFormat};
use crate::fs::FileKind;
use crate::options::Conditions;
use crate::package_json::{ImportContext, PackageType};
use crate::resolver::Resolver;

/// Result of an ES module resolution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EsmResolution {
    /// The resolved URL. For a file it is the real path unless symbolic
    /// links are preserved; the query and the fragment of the specifier are
    /// kept.
    pub url: Url,
    /// The format that the URL and the governing `package.json` decide.
    pub format: FileFormat,
}

struct PackageLocation {
    package_json_url: Url,
    package_json_path: String,
    package_subpath: String,
}

/// `true` for `/x`, `.`, `./x`, `..` and `../x`.
fn is_relative_specifier(specifier: &str) -> bool {
    matches!(
        specifier.as_bytes(),
        [b'.'] | [b'.', b'/', ..] | [b'.', b'.'] | [b'.', b'.', b'/', ..]
    )
}

/// Reports whether the specifier is treated as a relative or an absolute path.
fn should_be_treated_as_relative_or_absolute_path(specifier: &str) -> bool {
    !specifier.is_empty() && (specifier.starts_with('/') || is_relative_specifier(specifier))
}

/// `true` when the text contains `%2F` or `%5C` in either case.
pub(crate) fn has_encoded_separator(pathname: &str) -> bool {
    let bytes = pathname.as_bytes();
    bytes.iter().enumerate().any(|(index, byte)| {
        if *byte != b'%' {
            return false;
        }
        let first = bytes.get(index + 1).copied().unwrap_or(0);
        let second = bytes.get(index + 2).copied().unwrap_or(0) | 0x20;
        (first == b'2' && second == b'f') || (first == b'5' && second == b'c')
    })
}

/// Extension of the last segment of a URL path, as `extname(url)` of Node.js
/// returns it: empty for a dot file and for a name without a dot.
fn url_extension(pathname: &str) -> &str {
    let bytes = pathname.as_bytes();
    for index in (1..bytes.len()).rev() {
        match bytes.get(index) {
            Some(b'/') => return "",
            Some(b'.') => {
                return if bytes.get(index - 1) == Some(&b'/') {
                    ""
                } else {
                    &pathname[index..]
                };
            }
            _ => {}
        }
    }
    ""
}

/// Format of a `data:` URL from its media type.
fn data_url_format(url: &Url) -> FileFormat {
    let path = url.path();
    let Some(comma) = path.find(',') else {
        return FileFormat::Unknown;
    };
    let media_type = path[..comma]
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match media_type.as_str() {
        "text/javascript" | "application/javascript" => FileFormat::Known(ModuleFormat::Module),
        "application/json" => FileFormat::Known(ModuleFormat::Json),
        "application/wasm" => FileFormat::Known(ModuleFormat::Wasm),
        _ => FileFormat::Unknown,
    }
}

/// `true` when the bytes start with the header of a WebAssembly binary.
pub fn is_wasm_binary(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x00, 0x61, 0x73, 0x6d])
}

impl Resolver {
    /// `ESM_RESOLVE` with the default conditions of the resolver.
    ///
    /// `parent_url` is the URL of the importing module. `None` marks the main
    /// entry point: the specifier is resolved against the working directory
    /// and `preserve_symlinks_main` applies.
    pub fn esm_resolve(
        &self,
        specifier: &str,
        parent_url: Option<&str>,
    ) -> Result<EsmResolution, ResolveError> {
        self.esm_resolve_with(specifier, parent_url, &self.esm_conditions)
    }

    /// `ESM_RESOLVE` with explicit conditions.
    pub fn esm_resolve_with(
        &self,
        specifier: &str,
        parent_url: Option<&str>,
        conditions: &Conditions,
    ) -> Result<EsmResolution, ResolveError> {
        let parsed_parent = parent_url.and_then(|parent| Url::parse(parent).ok());
        let parsed = if should_be_treated_as_relative_or_absolute_path(specifier) {
            parsed_parent
                .as_ref()
                .and_then(|parent| parent.join(specifier).ok())
        } else {
            Url::parse(specifier).ok()
        };
        if let Some(parsed) = parsed {
            let scheme = parsed.scheme().to_string();
            match scheme.as_str() {
                "data" => {
                    let format = data_url_format(&parsed);
                    return Ok(EsmResolution {
                        url: parsed,
                        format,
                    });
                }
                "node" => {
                    return Ok(EsmResolution {
                        url: parsed,
                        format: FileFormat::Known(ModuleFormat::Builtin),
                    });
                }
                _ => {}
            }
        }

        let is_main = parent_url.is_none();
        let parent = match parent_url {
            Some(text) => Url::parse(text).map_err(|_| ResolveError::invalid_url(text))?,
            None => self.cwd_url()?,
        };
        let key = format!(
            "{}\0{}\0{}\0{}",
            parent.as_str(),
            specifier,
            conditions.names().join(","),
            u8::from(is_main)
        );
        if let Some(hit) = self.cached_esm(&key) {
            return Ok(hit);
        }
        let preserve = if is_main {
            self.options.preserve_symlinks_main
        } else {
            self.options.preserve_symlinks
        };
        let url = match self.module_resolve(specifier, &parent, conditions, preserve) {
            Ok(url) => url,
            Err(error) => {
                if matches!(
                    error.code,
                    ErrorCode::ModuleNotFound | ErrorCode::UnsupportedDirImport
                ) {
                    let hint_specifier = match Url::parse(specifier) {
                        Ok(url) if specifier.starts_with("file://") => {
                            file_url_to_path(self.style, &url)
                                .unwrap_or_else(|_| specifier.to_string())
                        }
                        _ => specifier.to_string(),
                    };
                    return Err(self.decorate_with_commonjs_hint(error, &hint_specifier, &parent));
                }
                return Err(error);
            }
        };
        let format = self.file_format(&url, true)?;
        let resolution = EsmResolution { url, format };
        self.store_esm(key, resolution.clone());
        Ok(resolution)
    }

    /// Resolves the specifier of an ES module against the base URL under the conditions.
    fn module_resolve(
        &self,
        specifier: &str,
        base: &Url,
        conditions: &Conditions,
        preserve_symlinks: bool,
    ) -> Result<Url, ResolveError> {
        let resolved = if should_be_treated_as_relative_or_absolute_path(specifier) {
            base.join(specifier)
                .map_err(|_| ResolveError::unsupported_resolve_request(specifier, base.as_str()))?
        } else if base.scheme() == "file" && specifier.starts_with('#') {
            self.package_imports_resolve(specifier, base, conditions)?
        } else if let Ok(url) = Url::parse(specifier) {
            url
        } else {
            if base.scheme() == "data" && !self.builtins.can_be_required_without_scheme(specifier) {
                return Err(ResolveError::unsupported_resolve_request(
                    specifier,
                    base.as_str(),
                ));
            }
            self.package_resolve(specifier, base, conditions)?
        };
        if resolved.scheme() != "file" {
            return Ok(resolved);
        }
        self.finalize_resolution(resolved, base, preserve_symlinks)
    }

    /// Finishes the resolution of the URL, taking the preservation of symbolic links into account.
    fn finalize_resolution(
        &self,
        resolved: Url,
        base: &Url,
        preserve_symlinks: bool,
    ) -> Result<Url, ResolveError> {
        let base_path = self.url_to_path_for_message(base);
        if has_encoded_separator(resolved.path()) {
            return Err(ResolveError::invalid_module_specifier(
                resolved.path(),
                "must not include encoded \"/\" or \"\\\" characters",
                Some(&base_path),
            ));
        }
        let path = self.url_to_path(&resolved)?;
        // A path that ends with a slash is probed as the single character
        // that the slice leaves, which is the root directory. Node.js behaves
        // so, and the effect is that such a specifier is a directory import.
        let probe = if path.ends_with('/') {
            "/"
        } else {
            path.as_str()
        };
        match self.fs.kind(probe) {
            Some(FileKind::Directory) => Err(ResolveError::unsupported_dir_import(
                &path,
                &base_path,
                resolved.as_str(),
            )),
            None => Err(ResolveError::module_not_found(
                &path,
                &base_path,
                Some(resolved.as_str()),
            )),
            Some(FileKind::File) => {
                if preserve_symlinks {
                    return Ok(resolved);
                }
                let real = self.fs.realpath(&path).map_err(|_| {
                    ResolveError::module_not_found(&path, &base_path, Some(resolved.as_str()))
                })?;
                let mut url = self.path_to_url(&real)?;
                url.set_query(resolved.query());
                url.set_fragment(resolved.fragment());
                Ok(url)
            }
        }
    }

    /// `PACKAGE_RESOLVE`: resolves a bare specifier from `base`.
    ///
    /// A built-in module resolves to its `node:` URL. Otherwise the package
    /// is the closest one that `node_modules` directories or the `name` of
    /// the governing package (self-reference through `exports`) provide, and
    /// its `exports` field, its `main` field or the subpath select the file.
    pub fn package_resolve(
        &self,
        specifier: &str,
        base: &Url,
        conditions: &Conditions,
    ) -> Result<Url, ResolveError> {
        if self.builtins.can_be_required_without_scheme(specifier) {
            let text = format!("node:{specifier}");
            return Url::parse(&text).map_err(|_| ResolveError::invalid_url(&text));
        }
        let location = self.locate_package(specifier, base)?;
        let base_path = self.url_to_path_for_message(base);
        let context = ImportContext {
            specifier,
            base_path: &base_path,
        };
        let package = self.read_package_json(&location.package_json_path, Some(context))?;
        if let Some(exports) = package
            .as_ref()
            .and_then(|package| package.exports.as_ref())
        {
            return self.package_exports_resolve(
                &location.package_json_url,
                &location.package_subpath,
                exports,
                Some(base),
                conditions,
            );
        }
        if location.package_subpath == "." {
            let main = package.as_ref().and_then(|package| package.main.as_deref());
            return self.legacy_main_resolve(&location.package_json_url, main, base);
        }
        location
            .package_json_url
            .join(&location.package_subpath)
            .map_err(|_| ResolveError::invalid_url(&location.package_subpath))
    }

    /// Splits a bare specifier into the package name and the subpath
    /// (`.` followed by the rest) and tells whether the name is scoped.
    fn parse_package_name(
        &self,
        specifier: &str,
        base: &Url,
    ) -> Result<(String, String, bool), ResolveError> {
        let mut separator = specifier.find('/');
        let mut valid = !specifier.is_empty();
        let scoped = specifier.starts_with('@');
        if scoped {
            match separator {
                None => valid = false,
                Some(first) => {
                    separator = specifier[first + 1..]
                        .find('/')
                        .map(|index| index + first + 1);
                }
            }
        }
        let name = separator.map_or(specifier, |index| &specifier[..index]);
        if name.starts_with('.') || name.contains('%') || name.contains('\\') {
            valid = false;
        }
        if !valid {
            return Err(ResolveError::invalid_module_specifier(
                specifier,
                "is not a valid package name",
                Some(&self.url_to_path_for_message(base)),
            ));
        }
        let rest = separator.map_or("", |index| &specifier[index..]);
        Ok((name.to_string(), format!(".{rest}"), scoped))
    }

    /// Finds the `package.json` of the package that a bare specifier names:
    /// the governing package itself when its `name` matches and it has
    /// `exports`, otherwise the nearest `node_modules` directory up the tree.
    fn locate_package(&self, specifier: &str, base: &Url) -> Result<PackageLocation, ResolveError> {
        let (name, subpath, scoped) = self.parse_package_name(specifier, base)?;
        let base_path = self.url_to_path(base)?;
        if let Some(scope) = self.package_scope(&base_path)?
            && scope.exports.is_some()
            && scope.name.as_deref() == Some(name.as_str())
        {
            return Ok(PackageLocation {
                package_json_url: self.path_to_url(&scope.path)?,
                package_json_path: scope.path.clone(),
                package_subpath: subpath,
            });
        }
        let mut package_json_url = base
            .join(&format!("./node_modules/{name}/package.json"))
            .map_err(|_| {
                ResolveError::invalid_module_specifier(
                    specifier,
                    "is not a valid package name",
                    Some(&base_path),
                )
            })?;
        let mut package_json_path = self.url_to_path(&package_json_url)?;
        let ascend = format!(
            "{}../../../node_modules/{name}/package.json",
            if scoped { "../" } else { "" }
        );
        loop {
            let directory = self.style.dirname(&package_json_path);
            if self.fs.kind(&directory) == Some(FileKind::Directory) {
                return Ok(PackageLocation {
                    package_json_url,
                    package_json_path,
                    package_subpath: subpath,
                });
            }
            let previous_length = package_json_path.len();
            package_json_url = package_json_url
                .join(&ascend)
                .map_err(|_| ResolveError::module_not_found(&name, &base_path, None))?;
            package_json_path = self.url_to_path(&package_json_url)?;
            if package_json_path.len() == previous_length {
                break;
            }
        }
        Err(ResolveError::module_not_found(&name, &base_path, None))
    }

    /// Main entry point of a package without `exports`: the `main` field with
    /// the extensions `.js`, `.json`, `.node` and the `index` forms, then
    /// `index.js`, `index.json` and `index.node` of the package.
    fn legacy_main_resolve(
        &self,
        package_json_url: &Url,
        main: Option<&str>,
        base: &Url,
    ) -> Result<Url, ResolveError> {
        const WITH_MAIN: [&str; 7] = [
            "",
            ".js",
            ".json",
            ".node",
            "/index.js",
            "/index.json",
            "/index.node",
        ];
        const PACKAGE_INDEX: [&str; 3] = [".js", ".json", ".node"];
        let style = self.style;
        let directory_url = package_json_url
            .join(".")
            .map_err(|_| ResolveError::invalid_url(package_json_url.as_str()))?;
        let package_path = self.url_to_path(&directory_url)?;
        let is_file = |candidate: &str| self.fs.kind(candidate) == Some(FileKind::File);

        let mut found: Option<String> = None;
        let mut initial_file = String::new();
        if let Some(main) = main {
            let initial = style.resolve(&package_path, main);
            initial_file = initial.clone();
            found = WITH_MAIN
                .iter()
                .map(|extension| format!("{initial}{extension}"))
                .find(|candidate| is_file(candidate.as_str()));
        }
        if found.is_none() {
            let index = style.resolve(&package_path, "./index");
            found = PACKAGE_INDEX
                .iter()
                .map(|extension| format!("{index}{extension}"))
                .find(|candidate| is_file(candidate.as_str()));
            if initial_file.is_empty() {
                initial_file = format!("{index}.js");
            }
        }
        let base_path = self.url_to_path_for_message(base);
        let Some(path) = found else {
            return Err(ResolveError::module_not_found(
                &initial_file,
                &base_path,
                None,
            ));
        };
        let url = self.path_to_url(&path)?;
        self.emit_legacy_index_deprecation(
            &url,
            &style.normalize(&path),
            &package_path,
            &base_path,
            main,
        )?;
        Ok(url)
    }

    /// Emits the deprecation warning for resolving a package through its legacy index file.
    fn emit_legacy_index_deprecation(
        &self,
        url: &Url,
        path: &str,
        package_path: &str,
        base_path: &str,
        main: Option<&str>,
    ) -> Result<(), ResolveError> {
        if self.file_format(url, true)? != FileFormat::Known(ModuleFormat::Module) {
            return Ok(());
        }
        let relative = path.strip_prefix(package_path).unwrap_or(path);
        match main.filter(|main| !main.is_empty()) {
            None => self.warn(
                "DEP0151",
                format!(
                    "No \"main\" or \"exports\" field defined in the package.json for {package_path} resolving the main entry point \"{relative}\", imported from {base_path}.\nDefault \"index\" lookups for the main are deprecated for ES modules."
                ),
            ),
            Some(main) => {
                if self.style.resolve(package_path, main) != path {
                    self.warn(
                        "DEP0151",
                        format!(
                            "Package {package_path} has a \"main\" field set to \"{main}\", excluding the full filename and extension to the resolved file at \"{relative}\", imported from {base_path}.\n Automatic extension resolution of the \"main\" field is deprecated for ES modules."
                        ),
                    );
                }
            }
        }
        Ok(())
    }

    /// `ESM_FILE_FORMAT` for any URL that an ES module resolution returns.
    ///
    /// With `ignore_errors` set, an extension without a format gives
    /// [`FileFormat::Unknown`], as at resolution time; unset, it is
    /// `ERR_UNKNOWN_FILE_EXTENSION`, as at load time. The result
    /// [`FileFormat::NeedsDetection`] means that the loader must inspect the
    /// source (see [`is_wasm_binary`] for the WebAssembly case of a file
    /// without extension).
    pub fn file_format(&self, url: &Url, ignore_errors: bool) -> Result<FileFormat, ResolveError> {
        match url.scheme() {
            "node" => Ok(FileFormat::Known(ModuleFormat::Builtin)),
            "data" => Ok(data_url_format(url)),
            "file" => self.file_protocol_format(url, ignore_errors),
            _ => Ok(FileFormat::Unknown),
        }
    }

    /// Returns the format of the file named by the URL, optionally ignoring errors.
    fn file_protocol_format(
        &self,
        url: &Url,
        ignore_errors: bool,
    ) -> Result<FileFormat, ResolveError> {
        let extension = url_extension(url.path());
        let path = self.url_to_path(url)?;
        let by_package_type = |package_type: PackageType| match package_type {
            PackageType::Module => Some(ModuleFormat::Module),
            PackageType::CommonJs => Some(ModuleFormat::CommonJs),
            PackageType::None => None,
        };
        match extension {
            ".js" => {
                let package_type = self.package_type(&path)?;
                Ok(match by_package_type(package_type) {
                    Some(format) => FileFormat::Known(format),
                    None if self.options.detect_module => FileFormat::NeedsDetection,
                    None => FileFormat::Known(ModuleFormat::CommonJs),
                })
            }
            ".ts" if self.options.strip_types => {
                let package_type = self.package_type(&path)?;
                Ok(match package_type {
                    PackageType::Module => FileFormat::Known(ModuleFormat::ModuleTypeScript),
                    PackageType::CommonJs => FileFormat::Known(ModuleFormat::CommonJsTypeScript),
                    PackageType::None => FileFormat::NeedsDetection,
                })
            }
            "" => {
                let package_type = self.package_type(&path)?;
                Ok(match package_type {
                    PackageType::Module => {
                        let head = self.fs.read_prefix(&path, 4).unwrap_or_default();
                        if is_wasm_binary(&head) {
                            FileFormat::Known(ModuleFormat::Wasm)
                        } else {
                            FileFormat::Known(ModuleFormat::Module)
                        }
                    }
                    PackageType::CommonJs => FileFormat::Known(ModuleFormat::CommonJs),
                    PackageType::None => FileFormat::NeedsDetection,
                })
            }
            ".cjs" => Ok(FileFormat::Known(ModuleFormat::CommonJs)),
            ".mjs" => Ok(FileFormat::Known(ModuleFormat::Module)),
            ".json" => Ok(FileFormat::Known(ModuleFormat::Json)),
            ".wasm" => Ok(FileFormat::Known(ModuleFormat::Wasm)),
            ".node" if self.options.addon_modules => Ok(FileFormat::Known(ModuleFormat::Addon)),
            ".mts" if self.options.strip_types => {
                Ok(FileFormat::Known(ModuleFormat::ModuleTypeScript))
            }
            ".cts" if self.options.strip_types => {
                Ok(FileFormat::Known(ModuleFormat::CommonJsTypeScript))
            }
            other => {
                if ignore_errors {
                    Ok(FileFormat::Unknown)
                } else {
                    Err(ResolveError::unknown_file_extension(other, &path))
                }
            }
        }
    }

    /// The checks that Node.js makes before it loads a resolved URL: the
    /// scheme must be `file:`, `data:` or `node:` (or one of
    /// `extra_schemes`, for example `http:` and `https:` when network imports
    /// are enabled), and a `node:` URL must name a built-in module.
    pub fn check_load_url(&self, url: &Url, extra_schemes: &[&str]) -> Result<(), ResolveError> {
        let mut supported = vec!["file", "data", "node"];
        supported.extend_from_slice(extra_schemes);
        if !supported.contains(&url.scheme()) {
            return Err(ResolveError::unsupported_esm_url_scheme(
                url,
                &supported,
                self.style.is_windows(),
            ));
        }
        if url.scheme() == "node" && !self.builtins.can_be_required(url.path()) {
            return Err(ResolveError::unknown_builtin_module(url.as_str()));
        }
        Ok(())
    }

    /// Appends the hint that Node.js adds to a failed ES module resolution
    /// when the CommonJS algorithm would have found the module.
    fn decorate_with_commonjs_hint(
        &self,
        mut error: ResolveError,
        specifier: &str,
        parent_url: &Url,
    ) -> ResolveError {
        if let Some(found) = self.resolve_as_commonjs_for_hint(specifier, parent_url)
            && found != specifier
        {
            error
                .message
                .push_str(&format!("\nDid you mean to import {}?", json_quote(&found)));
        }
        error
    }

    /// Resolves the specifier as CommonJS from the parent URL to give a hint in the error message.
    fn resolve_as_commonjs_for_hint(&self, specifier: &str, parent_url: &Url) -> Option<String> {
        let mut parent_path = file_url_to_path(self.style, parent_url).ok()?;
        if self.style.has_trailing_separator(&parent_path) {
            parent_path = self.style.join_segment(&parent_path, "noop.js");
        }
        let parent = CjsParent::module(&parent_path);
        let resolved = self
            .cjs_resolve(specifier, &parent, &CjsResolveOptions::default())
            .ok()?;
        let CjsResolution::File(found) = resolved else {
            return None;
        };
        let separator = self.style.separator();
        if is_relative_specifier(specifier) {
            let found_url = self.path_to_url(&found).ok()?;
            let parent_text = parent_url.as_str();
            let directory = parent_text.get("file://".len()..parent_text.rfind('/')?)?;
            let relative = posix_relative(directory, found_url.path());
            return Some(if relative.starts_with("../") {
                relative
            } else {
                format!("./{relative}")
            });
        }
        let first = specifier.chars().next()?;
        if first != '/' && first != '.' {
            let package = specifier.split('/').next().unwrap_or(specifier);
            let needle = format!("{separator}node_modules{separator}{package}{separator}");
            return Some(match found.rfind(&needle) {
                Some(index) => {
                    let rest = &found[index + needle.len()..];
                    let encoded: Vec<String> =
                        rest.split(separator).map(encode_uri_component).collect();
                    format!("{package}/{}", encoded.join("/"))
                }
                None => self.path_to_url(&found).ok()?.as_str().to_string(),
            });
        }
        Some(found)
    }
}

/// `path.posix.relative(from, to)` for absolute POSIX paths.
fn posix_relative(from: &str, to: &str) -> String {
    let from_parts: Vec<&str> = from.split('/').filter(|part| !part.is_empty()).collect();
    let to_parts: Vec<&str> = to.split('/').filter(|part| !part.is_empty()).collect();
    let common = from_parts
        .iter()
        .zip(to_parts.iter())
        .take_while(|(a, b)| a == b)
        .count();
    let mut parts: Vec<&str> = vec![".."; from_parts.len() - common];
    parts.extend_from_slice(to_parts.get(common..).unwrap_or_default());
    parts.join("/")
}

/// `encodeURIComponent`.
fn encode_uri_component(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => {
                encoded.push(byte as char);
            }
            other => encoded.push_str(&format!("%{other:02X}")),
        }
    }
    encoded
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
