// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-resolve/src/cjs.rs
// Responsibility:   CommonJS resolution: require.resolve with node_modules, package main, exports, imports and global folders.
// Dependencies:     url, crate::resolver, crate::exports, crate::esm
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! CommonJS resolution.
//!
//! [`Resolver::cjs_resolve`] is `require.resolve` of Node.js, the algorithm of
//! the section "All together" of the CommonJS documentation:
//!
//! 1. a built-in module (with or without `node:`) resolves to itself;
//! 2. a request that starts with `./`, `../`, `/` or is `.` or `..` is a path
//!    (`LOAD_AS_FILE`, then `LOAD_AS_DIRECTORY`);
//! 3. a request that starts with `#` is looked up in `imports`
//!    (`LOAD_PACKAGE_IMPORTS`);
//! 4. the package that governs the requesting file may name itself
//!    (`LOAD_PACKAGE_SELF`);
//! 5. otherwise the `node_modules` directories from the directory of the
//!    requesting file to the root, then the global folders (`NODE_PATH`,
//!    `~/.node_modules`, `~/.node_libraries`, `<prefix>/lib/node`), are
//!    searched (`LOAD_NODE_MODULES`): in each directory the `exports` of the
//!    package win (`LOAD_PACKAGE_EXPORTS`), then the file with the extensions
//!    `.js`, `.json` and `.node` (and `.ts`, `.mts`, `.cts` when type
//!    stripping is enabled), then the directory with its `main` field and
//!    its `index` files (`LOAD_AS_DIRECTORY`, `LOAD_INDEX`).
//!
//! The result is a built-in module or the path of a file, which is a real path
//! unless symbolic links are preserved.

use std::sync::Arc;

use url::Url;

use crate::error::{ErrorCode, ResolveError};
use crate::esm::has_encoded_separator;
use crate::format::{FileFormat, ModuleFormat};
use crate::fs::FileKind;
use crate::options::Conditions;
use crate::package_json::{PackageJson, PackageType};
use crate::resolver::Resolver;

/// The module that calls `require`.
#[derive(Clone, Debug, Default)]
pub struct CjsParent {
    /// Absolute path of the requiring file. `None` for the main entry point
    /// and for code without a file; a trailing separator marks a directory
    /// (the preload and the REPL).
    pub filename: Option<String>,
    /// The `module.paths` of the requiring module. `None` computes them from
    /// the directory of the file.
    pub paths: Option<Vec<String>>,
    /// The files that required the module, innermost first. It appears in the
    /// message and in `requireStack` of `MODULE_NOT_FOUND`.
    pub require_stack: Vec<String>,
}

impl CjsParent {
    /// No requiring module: the main entry point.
    pub fn none() -> CjsParent {
        CjsParent::default()
    }

    /// A requiring file. The require stack starts with the file.
    pub fn module(filename: &str) -> CjsParent {
        CjsParent {
            filename: Some(filename.to_string()),
            paths: None,
            require_stack: vec![filename.to_string()],
        }
    }
}

/// Options of one CommonJS resolution.
#[derive(Clone, Debug, Default)]
pub struct CjsResolveOptions {
    /// The request is the main entry point. `preserve_symlinks_main`
    /// applies instead of `preserve_symlinks`.
    pub is_main: bool,
    /// The `paths` option of `require.resolve`: directories that replace the
    /// default lookup paths.
    pub paths: Option<Vec<String>>,
    /// Conditions that replace the default ones.
    pub conditions: Option<Conditions>,
    /// The resolution serves `require.resolve`, not `require`. A request with
    /// the prefix `node:` that names no built-in module then falls through
    /// to the file search instead of `ERR_UNKNOWN_BUILTIN_MODULE`.
    pub for_require_resolve: bool,
}

/// Result of a CommonJS resolution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CjsResolution {
    /// A built-in module. The identifier has no `node:` prefix.
    Builtin(String),
    /// The absolute path of a file.
    File(String),
}

/// `true` for `.`, `..`, `./x` and `../x` (`isRelative` of the loader of
/// Node.js, including its acceptance of `..\` on every platform).
fn is_relative_request(windows: bool, request: &str) -> bool {
    if !request.starts_with('.') {
        return false;
    }
    request.len() == 1
        || request == ".."
        || request.starts_with("./")
        || request.starts_with("../")
        || (windows && request.starts_with(".\\"))
        || request.starts_with("..\\")
}

/// `true` for a request that ends with `/`, `/.` or `/..` (a directory).
fn has_trailing_slash(request: &str) -> bool {
    let bytes = request.as_bytes();
    let Some(&last) = bytes.last() else {
        return false;
    };
    if last == b'/' {
        return true;
    }
    if last != b'.' {
        return false;
    }
    let length = bytes.len();
    length == 1
        || bytes[length - 2] == b'/'
        || (bytes[length - 2] == b'.' && (length == 2 || bytes[length - 3] == b'/'))
}

/// Length of the package name segment at the start of `text`: a first
/// character other than `.`, `/`, `\` and `%`, then characters other than
/// `/`, `\` and `%`.
fn name_segment_end(text: &str) -> Option<usize> {
    let first = text.chars().next()?;
    if matches!(first, '.' | '/' | '\\' | '%') {
        return None;
    }
    let end = text.find('/').unwrap_or(text.len());
    if text[..end].contains(['\\', '%']) {
        return None;
    }
    Some(end)
}

/// End of the name of a scoped request (`@scope/name`).
fn scoped_name_end(request: &str) -> Option<usize> {
    if !request.starts_with('@') {
        return None;
    }
    let slash = request.find('/')?;
    let scope = &request[1..slash];
    if scope.is_empty() || scope.contains(['\\', '%']) {
        return None;
    }
    let start = slash + 1;
    name_segment_end(&request[start..]).map(|end| start + end)
}

/// Splits a request into the package name (with a scope) and the expansion
/// (empty or starting with `/`), the form that `exports` applies to. The
/// expansion must not contain a line terminator.
fn split_package_request(request: &str) -> Option<(&str, &str)> {
    let is_line_terminator = |c: char| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    for end in [scoped_name_end(request), name_segment_end(request)]
        .into_iter()
        .flatten()
    {
        let expansion = &request[end..];
        if expansion.is_empty()
            || (expansion.starts_with('/') && !expansion.chars().any(is_line_terminator))
        {
            return Some((&request[..end], expansion));
        }
    }
    None
}

impl Resolver {
    /// The `node_modules` directories that a module in the directory `from`
    /// searches (`Module._nodeModulePaths`).
    pub fn node_module_paths(&self, from: &str) -> Vec<String> {
        self.style
            .node_modules_paths(&self.style.resolve(&self.options.cwd, from))
    }

    /// Resolves the main entry point of the program, the file that the
    /// command line names (`node file.js`), from the working directory.
    pub fn cjs_resolve_main(&self, main: &str) -> Result<CjsResolution, ResolveError> {
        let options = CjsResolveOptions {
            is_main: true,
            ..CjsResolveOptions::default()
        };
        self.cjs_resolve(main, &CjsParent::none(), &options)
    }

    /// `require.resolve(request)` for a module `parent`.
    ///
    /// Failure is `MODULE_NOT_FOUND` with the require stack of `parent`; an
    /// `exports` map that does not define the subpath is
    /// `ERR_PACKAGE_PATH_NOT_EXPORTED`; an invalid `package.json` is
    /// `ERR_INVALID_PACKAGE_CONFIG`.
    pub fn cjs_resolve(
        &self,
        request: &str,
        parent: &CjsParent,
        options: &CjsResolveOptions,
    ) -> Result<CjsResolution, ResolveError> {
        if let Some(id) = self.builtins.normalize_requirable_id(request) {
            return Ok(CjsResolution::Builtin(id));
        }
        if request.starts_with("node:") && !options.for_require_resolve {
            return Err(ResolveError::unknown_builtin_module(request));
        }
        let conditions = options.conditions.as_ref().unwrap_or(&self.cjs_conditions);
        let style = self.style;
        let parent_paths = match (&parent.paths, &parent.filename) {
            (Some(paths), _) => Some(paths.clone()),
            (None, Some(filename)) => {
                Some(style.node_modules_paths(&self.parent_directory(filename)))
            }
            (None, None) => None,
        };
        let lookup_paths = self.cjs_lookup_paths(request, parent, parent_paths.as_deref(), options);
        let parent_path = parent.filename.as_deref();

        if request.starts_with('#') {
            if let Some(parent_path) = parent_path {
                if let Some(package) = self.package_scope(parent_path)? {
                    if package.imports.is_some() {
                        return self
                            .cjs_resolve_imports(request, parent_path, &package, conditions)
                            .map(CjsResolution::File);
                    }
                }
            }
        }

        if let Some(parent_path) = parent_path {
            if let Some(found) = self.cjs_resolve_self(parent_path, request, conditions)? {
                return Ok(CjsResolution::File(found));
            }
        }

        if let Some(found) = self.find_path(request, &lookup_paths, options.is_main, conditions)? {
            return Ok(CjsResolution::File(found));
        }
        Err(ResolveError::cjs_module_not_found(
            request,
            parent.require_stack.clone(),
        ))
    }

    /// Extensions that are appended to a request, in order.
    fn cjs_extensions(&self) -> Vec<&'static str> {
        let mut extensions = vec![".js", ".json", ".node"];
        if self.options.strip_types {
            extensions.extend([".ts", ".mts", ".cts"]);
        }
        extensions
    }

    /// `Module._resolveLookupPaths` and the handling of the `paths` option.
    fn cjs_lookup_paths(
        &self,
        request: &str,
        parent: &CjsParent,
        parent_paths: Option<&[String]>,
        options: &CjsResolveOptions,
    ) -> Vec<String> {
        let style = self.style;
        let Some(list) = &options.paths else {
            return self.resolve_lookup_paths(request, parent_paths, parent.filename.as_deref());
        };
        if is_relative_request(style.is_windows(), request) {
            return list.clone();
        }
        let mut paths: Vec<String> = Vec::new();
        for entry in list {
            let fake = style.node_modules_paths(&style.resolve(&self.options.cwd, entry));
            for path in self.resolve_lookup_paths(request, Some(fake.as_slice()), None) {
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
        }
        paths
    }

    fn resolve_lookup_paths(
        &self,
        request: &str,
        parent_paths: Option<&[String]>,
        parent_filename: Option<&str>,
    ) -> Vec<String> {
        let bytes = request.as_bytes();
        let windows = self.style.is_windows();
        let bare = bytes.first() != Some(&b'.')
            || (bytes.len() > 1
                && bytes[1] != b'.'
                && bytes[1] != b'/'
                && (!windows || bytes[1] != b'\\'));
        if bare {
            let mut paths: Vec<String> = parent_paths.map(<[String]>::to_vec).unwrap_or_default();
            paths.extend(self.global_paths.iter().cloned());
            return paths;
        }
        match parent_filename {
            Some(filename) => vec![self.parent_directory(filename)],
            None => vec![".".to_string()],
        }
    }

    /// Directory of a requiring file. A path with a trailing separator is the
    /// directory itself.
    fn parent_directory(&self, filename: &str) -> String {
        if self.style.has_trailing_separator(filename) {
            self.style.strip_trailing_separators(filename)
        } else {
            self.style.dirname(filename)
        }
    }

    /// `LOAD_PACKAGE_IMPORTS`.
    fn cjs_resolve_imports(
        &self,
        request: &str,
        parent_path: &str,
        package: &Arc<PackageJson>,
        conditions: &Conditions,
    ) -> Result<String, ResolveError> {
        let base = self.path_to_url(parent_path)?;
        let outcome = self
            .package_imports_resolve(request, &base, conditions)
            .and_then(|url| self.finalize_esm_resolution(&url, Some(parent_path), &package.path));
        match outcome {
            Err(error) if error.code == ErrorCode::ModuleNotFound => {
                Err(ResolveError::cjs_not_found_for_target(request, None))
            }
            other => other,
        }
    }

    /// `LOAD_PACKAGE_SELF`: the package that governs the requesting file names
    /// itself and has `exports`.
    fn cjs_resolve_self(
        &self,
        parent_path: &str,
        request: &str,
        conditions: &Conditions,
    ) -> Result<Option<String>, ResolveError> {
        let Some(package) = self.package_scope(parent_path)? else {
            return Ok(None);
        };
        let (Some(exports), Some(name)) = (&package.exports, &package.name) else {
            return Ok(None);
        };
        let expansion = if request == name.as_str() {
            ".".to_string()
        } else if let Some(rest) = request
            .strip_prefix(name.as_str())
            .filter(|rest| rest.starts_with('/'))
        {
            format!(".{rest}")
        } else {
            return Ok(None);
        };
        let package_directory = self.style.dirname(&package.path);
        let package_json_url = self.path_to_url(&package.path)?;
        let base = self.path_to_url(parent_path)?;
        let outcome = self
            .package_exports_resolve(
                &package_json_url,
                &expansion,
                exports,
                Some(&base),
                conditions,
            )
            .and_then(|url| {
                self.finalize_esm_resolution(&url, Some(parent_path), &package_directory)
            });
        match outcome {
            Ok(path) => Ok(Some(path)),
            Err(error) if error.code == ErrorCode::ModuleNotFound => Err(
                ResolveError::cjs_not_found_for_target(&expansion, Some(&package_directory)),
            ),
            Err(error) => Err(error),
        }
    }

    /// `LOAD_PACKAGE_EXPORTS` for one `node_modules` directory.
    fn cjs_resolve_exports(
        &self,
        directory: &str,
        request: &str,
        conditions: &Conditions,
    ) -> Result<Option<String>, ResolveError> {
        let Some((name, expansion)) = split_package_request(request) else {
            return Ok(None);
        };
        let style = self.style;
        let directory_path = style.resolve(&self.options.cwd, directory);
        let package_path = style.resolve(&directory_path, name);
        let package_json_path = style.join_segment(&package_path, "package.json");
        let Some(package) = self.read_package_json(&package_json_path, None)? else {
            return Ok(None);
        };
        let Some(exports) = &package.exports else {
            return Ok(None);
        };
        let package_json_url = self.path_to_url(&package_json_path)?;
        let outcome = self
            .package_exports_resolve(
                &package_json_url,
                &format!(".{expansion}"),
                exports,
                None,
                conditions,
            )
            .and_then(|url| self.finalize_esm_resolution(&url, None, &package_path));
        match outcome {
            Ok(path) => Ok(Some(path)),
            Err(error) if error.code == ErrorCode::ModuleNotFound => Err(
                ResolveError::cjs_not_found_for_target(request, Some(&package_json_path)),
            ),
            Err(error) => Err(error),
        }
    }

    /// Finishes the resolution of a target of `exports` or `imports` for
    /// `require`: encoded separators are rejected and the file must exist.
    fn finalize_esm_resolution(
        &self,
        resolved: &Url,
        parent_path: Option<&str>,
        package_path: &str,
    ) -> Result<String, ResolveError> {
        if has_encoded_separator(resolved.as_str()) {
            return Err(ResolveError::invalid_module_specifier(
                resolved.as_str(),
                "must not include encoded \"/\" or \"\\\" characters",
                parent_path,
            ));
        }
        let filename = self.url_to_path(resolved)?;
        match self.try_file(&filename, false) {
            Some(actual) => Ok(actual),
            None => Err(ResolveError::cjs_not_found_for_target(
                &filename,
                Some(package_path),
            )),
        }
    }

    /// `Module._findPath`: the first file or package directory that matches
    /// `request` in `paths`.
    fn find_path(
        &self,
        request: &str,
        paths: &[String],
        is_main: bool,
        conditions: &Conditions,
    ) -> Result<Option<String>, ResolveError> {
        let style = self.style;
        let absolute = style.is_absolute(request);
        let search: Vec<String> = if absolute {
            vec![String::new()]
        } else if paths.is_empty() {
            return Ok(None);
        } else {
            paths.to_vec()
        };
        let key = format!(
            "{request}\0{}\0{}\0{}",
            search.join("\0"),
            conditions.names().join(","),
            u8::from(is_main)
        );
        if let Some(hit) = self.cached_cjs_path(&key) {
            return Ok(Some(hit));
        }
        let trailing_slash = has_trailing_slash(request);
        let inside_path = !(is_relative_request(style.is_windows(), request)
            && style.normalize(request).starts_with(".."));
        let extensions = self.cjs_extensions();
        for directory in &search {
            if inside_path
                && !directory.is_empty()
                && self.fs.kind(&style.resolve(&self.options.cwd, directory))
                    != Some(FileKind::Directory)
            {
                continue;
            }
            if !absolute {
                if let Some(found) = self.cjs_resolve_exports(directory, request, conditions)? {
                    return Ok(Some(found));
                }
            }
            let directory_path = style.resolve(&self.options.cwd, directory);
            let base_path = style.resolve(&directory_path, request);
            let kind = self.fs.kind(&base_path);
            let mut found: Option<String> = None;
            if !trailing_slash {
                if kind == Some(FileKind::File) {
                    found = Some(self.finalize_file_path(&base_path, is_main));
                }
                if found.is_none() {
                    found = self.try_extensions(&base_path, &extensions, is_main);
                }
            }
            if found.is_none() && kind == Some(FileKind::Directory) {
                found = self.try_package(&base_path, &extensions, is_main, request)?;
            }
            if let Some(path) = found {
                self.store_cjs_path(key, path.clone());
                return Ok(Some(path));
            }
        }
        Ok(None)
    }

    /// The path that a found file is reported as: the real path, or the
    /// resolved path when symbolic links are preserved.
    fn finalize_file_path(&self, path: &str, is_main: bool) -> String {
        let preserve = if is_main {
            self.options.preserve_symlinks_main
        } else {
            self.options.preserve_symlinks
        };
        let resolved = self.style.resolve(&self.options.cwd, path);
        if preserve {
            return resolved;
        }
        self.fs.realpath(path).unwrap_or(resolved)
    }

    /// `tryFile`: the path of an existing file, or `None`.
    fn try_file(&self, path: &str, is_main: bool) -> Option<String> {
        if self.fs.kind(path) != Some(FileKind::File) {
            return None;
        }
        Some(self.finalize_file_path(path, is_main))
    }

    /// `LOAD_AS_FILE` extensions: the first `base + extension` that is a file.
    fn try_extensions(&self, base: &str, extensions: &[&str], is_main: bool) -> Option<String> {
        extensions
            .iter()
            .find_map(|extension| self.try_file(&format!("{base}{extension}"), is_main))
    }

    /// `LOAD_AS_DIRECTORY`: the `main` field of the package in `directory`,
    /// then its `index` files.
    fn try_package(
        &self,
        directory: &str,
        extensions: &[&str],
        is_main: bool,
        original_request: &str,
    ) -> Result<Option<String>, ResolveError> {
        let style = self.style;
        let package_json_path = style.join_segment(directory, "package.json");
        let main = self
            .read_package_json(&package_json_path, None)?
            .and_then(|package| package.main.clone())
            .filter(|main| !main.is_empty());
        let index = style.resolve(directory, "index");
        let Some(main) = main else {
            return Ok(self.try_extensions(&index, extensions, is_main));
        };
        let filename = style.resolve(directory, &main);
        let found = self
            .try_file(&filename, is_main)
            .or_else(|| self.try_extensions(&filename, extensions, is_main))
            .or_else(|| {
                self.try_extensions(&style.resolve(&filename, "index"), extensions, is_main)
            });
        if found.is_some() {
            return Ok(found);
        }
        match self.try_extensions(&index, extensions, is_main) {
            None => {
                let mut error = ResolveError::new(
                    ErrorCode::CommonJsModuleNotFound,
                    format!(
                        "Cannot find module '{filename}'. Please verify that the package.json has a valid \"main\" entry"
                    ),
                );
                error.path = Some(package_json_path);
                error.request_path = Some(original_request.to_string());
                Err(error)
            }
            Some(actual) => {
                self.warn(
                    "DEP0128",
                    format!(
                        "Invalid 'main' field in '{package_json_path}' of '{main}'. Please either fix that or report it to the module author"
                    ),
                );
                Ok(Some(actual))
            }
        }
    }

    /// Format of a file that `require` loads, decided by the extension and the
    /// `type` of the governing package, as the extension handlers of the
    /// CommonJS loader decide it.
    ///
    /// `.cjs` and `.mjs` are fixed; `.json` and `.node` are JSON and addons;
    /// `.js` follows the package `type`; a `.js` file or a file without
    /// extension in a package without `type` is [`FileFormat::NeedsDetection`]
    /// (the loader tries CommonJS and falls back to an ES module on module
    /// syntax); other extensions load as JavaScript.
    pub fn cjs_file_format(&self, path: &str) -> Result<FileFormat, ResolveError> {
        let name = self.style.basename(path);
        let strip = self.options.strip_types;
        let by_type = |package_type: PackageType, module: ModuleFormat, commonjs: ModuleFormat| {
            match package_type {
                PackageType::Module => FileFormat::Known(module),
                PackageType::CommonJs => FileFormat::Known(commonjs),
                PackageType::None => FileFormat::NeedsDetection,
            }
        };
        if name.ends_with(".cjs") {
            return Ok(FileFormat::Known(ModuleFormat::CommonJs));
        }
        if name.ends_with(".mjs") {
            return Ok(FileFormat::Known(ModuleFormat::Module));
        }
        if name.ends_with(".json") {
            return Ok(FileFormat::Known(ModuleFormat::Json));
        }
        if name.ends_with(".node") {
            return Ok(FileFormat::Known(ModuleFormat::Addon));
        }
        if name.ends_with(".js") {
            let package_type = self.package_type(path)?;
            return Ok(by_type(
                package_type,
                ModuleFormat::Module,
                ModuleFormat::CommonJs,
            ));
        }
        if strip && name.ends_with(".mts") {
            return Ok(FileFormat::Known(ModuleFormat::ModuleTypeScript));
        }
        if strip && name.ends_with(".cts") {
            return Ok(FileFormat::Known(ModuleFormat::CommonJsTypeScript));
        }
        if strip && name.ends_with(".ts") {
            let package_type = self.package_type(path)?;
            return Ok(by_type(
                package_type,
                ModuleFormat::ModuleTypeScript,
                ModuleFormat::CommonJsTypeScript,
            ));
        }
        if self.style.extname(path).is_empty() {
            let package_type = self.package_type(path)?;
            return Ok(by_type(
                package_type,
                ModuleFormat::Module,
                ModuleFormat::CommonJs,
            ));
        }
        Ok(FileFormat::NeedsDetection)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
