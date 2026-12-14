// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-resolve/src/resolver.rs
// Responsibility:   The resolver: shared state, caches, package.json reading and package scope lookup.
// Dependencies:     std, url, crate::fs, crate::options, crate::package_json, crate::file_url
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The resolver.
//!
//! [`Resolver`] owns the file system, the options and the caches. This module
//! holds what both algorithms share: the reading and the cache of
//! `package.json` files, the lookup of the package scope of a file, the
//! warnings that resolution produces, and the conversion between paths and
//! URLs. The CommonJS algorithm is in [`crate::cjs`], the ES module algorithm
//! in [`crate::esm`] and the `exports` and `imports` matching in
//! [`crate::exports`].

use std::collections::{HashMap, HashSet};
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use url::Url;

use crate::builtins::Builtins;
use crate::error::ResolveError;
use crate::esm::EsmResolution;
use crate::file_url::{file_url_to_path, path_to_file_url};
use crate::fs::{FileKind, ResolverFs, StdFs};
use crate::options::{Conditions, ResolveOptions};
use crate::package_json::{ImportContext, PackageJson, PackageType};
use crate::platform::PathStyle;

/// Warning that resolution produced. Node.js prints it with
/// `process.emitWarning(message, name, code)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolveWarning {
    /// The code, for example `DEP0151`.
    pub code: &'static str,
    /// The name of the warning, `DeprecationWarning`.
    pub name: &'static str,
    /// The text of the warning.
    pub message: String,
}

#[derive(Default)]
struct State {
    package_json: HashMap<String, Option<Arc<PackageJson>>>,
    scopes: HashMap<String, Option<Arc<PackageJson>>>,
    cjs_paths: HashMap<String, String>,
    esm: HashMap<String, EsmResolution>,
    warned: HashSet<String>,
    warnings: Vec<ResolveWarning>,
}

/// Module resolver with the CommonJS and the ES module algorithm.
///
/// A resolver is cheap to share: it is `Send` and `Sync`, and its caches sit
/// behind a lock that is never held while the file system is read.
pub struct Resolver {
    pub(crate) fs: Arc<dyn ResolverFs>,
    pub(crate) options: ResolveOptions,
    pub(crate) style: PathStyle,
    pub(crate) builtins: Builtins,
    pub(crate) esm_conditions: Conditions,
    pub(crate) cjs_conditions: Conditions,
    pub(crate) global_paths: Vec<String>,
    state: Mutex<State>,
}

impl Resolver {
    /// Creates a resolver on `fs` with `options`.
    pub fn new(fs: Arc<dyn ResolverFs>, options: ResolveOptions) -> Resolver {
        let builtins = Builtins::with_options(
            options.enabled_options.clone(),
            options.disabled_options.clone(),
        );
        Resolver {
            fs,
            style: options.style,
            builtins,
            esm_conditions: options.esm_conditions(),
            cjs_conditions: options.cjs_conditions(),
            global_paths: options.global_paths(),
            options,
            state: Mutex::new(State::default()),
        }
    }

    /// Creates a resolver on the file system of the host.
    pub fn with_std_fs(options: ResolveOptions) -> Resolver {
        Resolver::new(Arc::new(StdFs), options)
    }

    /// The options.
    pub fn options(&self) -> &ResolveOptions {
        &self.options
    }

    /// The path conventions.
    pub fn style(&self) -> PathStyle {
        self.style
    }

    /// The rules of the names of built-in modules.
    pub fn builtins(&self) -> &Builtins {
        &self.builtins
    }

    /// The file system.
    pub fn fs(&self) -> &dyn ResolverFs {
        self.fs.as_ref()
    }

    /// The global folders that a bare request is searched in after the
    /// `node_modules` directories (`Module.globalPaths`).
    pub fn global_paths(&self) -> &[String] {
        &self.global_paths
    }

    /// Default conditions of ES module resolution.
    pub fn esm_conditions(&self) -> &Conditions {
        &self.esm_conditions
    }

    /// Default conditions of CommonJS resolution.
    pub fn cjs_conditions(&self) -> &Conditions {
        &self.cjs_conditions
    }

    /// Locks the state and recovers it when another thread panicked while holding the lock.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Forgets every cached `package.json`, package scope and result. Call it
    /// after files changed, for example after an installation.
    pub fn clear_caches(&self) {
        let mut state = self.lock();
        state.package_json.clear();
        state.scopes.clear();
        state.cjs_paths.clear();
        state.esm.clear();
    }

    /// Removes the warnings that resolution has produced so far.
    pub fn take_warnings(&self) -> Vec<ResolveWarning> {
        std::mem::take(&mut self.lock().warnings)
    }

    /// Records the deprecation warning with the code and the message.
    pub(crate) fn warn(&self, code: &'static str, message: String) {
        self.lock().warnings.push(ResolveWarning {
            code,
            name: "DeprecationWarning",
            message,
        });
    }

    /// Records a warning once per `key`.
    pub(crate) fn warn_once(&self, key: String, code: &'static str, message: String) {
        let mut state = self.lock();
        if state.warned.insert(key) {
            state.warnings.push(ResolveWarning {
                code,
                name: "DeprecationWarning",
                message,
            });
        }
    }

    /// Returns the cached path of the CommonJS resolution when caching is on.
    pub(crate) fn cached_cjs_path(&self, key: &str) -> Option<String> {
        if !self.options.cache_results {
            return None;
        }
        self.lock().cjs_paths.get(key).cloned()
    }

    /// Stores the path of the CommonJS resolution when caching is on.
    pub(crate) fn store_cjs_path(&self, key: String, path: String) {
        if self.options.cache_results {
            self.lock().cjs_paths.insert(key, path);
        }
    }

    /// Returns the cached ES module resolution when caching is on.
    pub(crate) fn cached_esm(&self, key: &str) -> Option<EsmResolution> {
        if !self.options.cache_results {
            return None;
        }
        self.lock().esm.get(key).cloned()
    }

    /// Stores the ES module resolution when caching is on.
    pub(crate) fn store_esm(&self, key: String, resolution: EsmResolution) {
        if self.options.cache_results {
            self.lock().esm.insert(key, resolution);
        }
    }

    /// Reads and parses the `package.json` at `path`.
    ///
    /// Returns `None` when there is no such file. A file that exists but is
    /// not valid, or cannot be read, is `ERR_INVALID_PACKAGE_CONFIG`. Results
    /// are cached, including the absence of a file; errors are not.
    pub fn read_package_json(
        &self,
        path: &str,
        context: Option<ImportContext<'_>>,
    ) -> Result<Option<Arc<PackageJson>>, ResolveError> {
        let key = self.style.cache_key(path);
        let cached = self.lock().package_json.get(&key).cloned();
        if let Some(entry) = cached {
            return Ok(entry);
        }
        let bytes = match self.fs.read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                let absent = matches!(
                    error.kind(),
                    io::ErrorKind::NotFound
                        | io::ErrorKind::NotADirectory
                        | io::ErrorKind::IsADirectory
                ) || self.fs.kind(path) == Some(FileKind::Directory);
                if absent {
                    self.lock().package_json.insert(key, None);
                    return Ok(None);
                }
                return Err(ResolveError::invalid_package_config_text(format!(
                    "Cannot read package config {path}: {}.",
                    describe_io_error(&error)
                )));
            }
        };
        let parsed = Arc::new(PackageJson::parse(path, &bytes, context)?);
        self.lock().package_json.insert(key, Some(parsed.clone()));
        Ok(Some(parsed))
    }

    /// The `package.json` that governs `path`: the nearest one in the
    /// directory of the file and its ancestors.
    ///
    /// A path with a trailing separator names a directory and starts the
    /// search in that directory. The search stops without a result at a
    /// directory named `node_modules`, and the root of the file system is not
    /// examined.
    pub fn package_scope(&self, path: &str) -> Result<Option<Arc<PackageJson>>, ResolveError> {
        let style = self.style;
        let start = if style.has_trailing_separator(path) {
            style.strip_trailing_separators(path)
        } else {
            style.dirname(path)
        };
        let mut directory = style.normalize(&start);
        let mut visited: Vec<String> = Vec::new();
        let mut found: Option<Arc<PackageJson>> = None;
        loop {
            let key = style.cache_key(&directory);
            let cached = self.lock().scopes.get(&key).cloned();
            if let Some(entry) = cached {
                found = entry;
                break;
            }
            visited.push(key);
            let parent = style.dirname(&directory);
            if parent == directory || style.basename(&directory) == "node_modules" {
                break;
            }
            let candidate = style.join_segment(&directory, "package.json");
            if let Some(package) = self.read_package_json(&candidate, None)? {
                found = Some(package);
                break;
            }
            directory = parent;
        }
        let mut state = self.lock();
        for entry in visited {
            state.scopes.insert(entry, found.clone());
        }
        Ok(found)
    }

    /// The `type` of the package that governs `path`.
    pub fn package_type(&self, path: &str) -> Result<PackageType, ResolveError> {
        Ok(self
            .package_scope(path)?
            .map(|package| package.package_type)
            .unwrap_or_default())
    }

    /// `pathToFileURL`.
    pub fn path_to_url(&self, path: &str) -> Result<Url, ResolveError> {
        path_to_file_url(self.style, path)
    }

    /// `fileURLToPath`.
    pub fn url_to_path(&self, url: &Url) -> Result<String, ResolveError> {
        file_url_to_path(self.style, url)
    }

    /// Path of a `file:` URL for use in a message; the text of the URL when it
    /// has no path.
    pub(crate) fn url_to_path_for_message(&self, url: &Url) -> String {
        file_url_to_path(self.style, url).unwrap_or_else(|_| url.as_str().to_string())
    }

    /// URL of the working directory, with a trailing slash.
    pub fn cwd_url(&self) -> Result<Url, ResolveError> {
        let mut cwd = self.options.cwd.clone();
        if !self.style.has_trailing_separator(&cwd) {
            cwd.push(self.style.separator());
        }
        path_to_file_url(self.style, &cwd)
    }
}

/// Describes the I/O error, naming a denied permission in words.
fn describe_io_error(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::PermissionDenied => "permission denied".to_string(),
        _ => error.to_string(),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
