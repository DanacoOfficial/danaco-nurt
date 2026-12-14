// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-resolve/src/options.rs
// Responsibility:   Options of the resolver and the sets of export conditions.
// Dependencies:     std, crate::platform
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Options of the resolver.
//!
//! [`ResolveOptions`] holds what the command line and the environment decide:
//! the path conventions, the working directory, `--preserve-symlinks`,
//! `--conditions`, `--no-addons`, `--no-require-module`, the type-stripping
//! switch, `NODE_PATH` and the home directory. [`Conditions`] is a set of
//! condition names that the keys of `exports` and `imports` are matched
//! against.

use crate::platform::PathStyle;

/// Set of condition names that select a branch of `exports` or `imports`.
///
/// The set decides only whether a name is present. The order of the matching
/// is the order of the keys in the package, not the order of this set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Conditions {
    names: Vec<String>,
}

impl Conditions {
    /// Creates a set; repeated names are kept once.
    pub fn new<I, S>(names: I) -> Conditions
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut set = Conditions::default();
        for name in names {
            set.insert(name.into());
        }
        set
    }

    /// Adds a name.
    pub fn insert(&mut self, name: String) {
        if !self.names.contains(&name) {
            self.names.push(name);
        }
    }

    /// `true` when the set holds `name`.
    pub fn contains(&self, name: &str) -> bool {
        self.names.iter().any(|candidate| candidate == name)
    }

    /// The names in insertion order.
    pub fn names(&self) -> &[String] {
        &self.names
    }
}

/// Options of a [`Resolver`](crate::Resolver).
#[derive(Clone, Debug)]
pub struct ResolveOptions {
    /// Path conventions of the platform whose paths are resolved.
    pub style: PathStyle,
    /// Absolute working directory. Relative paths are resolved against it and
    /// a main entry point without a parent module is resolved from it.
    pub cwd: String,
    /// `--preserve-symlinks`: keep symbolic links of modules that are not the
    /// main entry point instead of resolving them to real paths.
    pub preserve_symlinks: bool,
    /// `--preserve-symlinks-main`: the same for the main entry point.
    pub preserve_symlinks_main: bool,
    /// Extra conditions from `--conditions` or `-C`.
    pub user_conditions: Vec<String>,
    /// `--no-addons`: do not match the condition `node-addons`.
    pub no_addons: bool,
    /// `--no-require-module` inverts this flag. When set (the default of the
    /// pinned line), the condition `module-sync` matches.
    pub require_module: bool,
    /// The resolution runs inside a worker: the condition `worker` matches.
    pub worker: bool,
    /// Type stripping is enabled: `.ts`, `.mts` and `.cts` are tried as
    /// extensions of CommonJS requests and have module formats.
    pub strip_types: bool,
    /// `--experimental-addon-modules`: `.node` files have the format
    /// `addon` in ES module resolution.
    pub addon_modules: bool,
    /// Syntax detection is enabled (`--experimental-detect-module`, on by
    /// default): a `.js` file without a package `type` asks for detection.
    /// Off, such a file is CommonJS.
    pub detect_module: bool,
    /// Directories of `NODE_PATH`, in order. Relative entries are resolved
    /// against the working directory.
    pub node_path: Vec<String>,
    /// Home directory (`HOME`, `USERPROFILE` on Windows). `~/.node_modules`
    /// and `~/.node_libraries` are searched when it is set.
    pub home_dir: Option<String>,
    /// Path of the running executable. Its installation prefix contributes
    /// `<prefix>/lib/node` to the global folders.
    pub exec_path: Option<String>,
    /// The global folders are not searched.
    pub no_global_search_paths: bool,
    /// Results are cached. A cached result is returned without reading the
    /// file system until [`Resolver::clear_caches`](crate::Resolver::clear_caches)
    /// runs.
    pub cache_results: bool,
    /// Experimental options that enable built-in modules, for example
    /// `--experimental-vfs`.
    pub enabled_options: Vec<String>,
    /// Options that are on by default and that the command line turned off,
    /// for example `--experimental-sqlite`.
    pub disabled_options: Vec<String>,
}

impl ResolveOptions {
    /// Options with the defaults of Node.js for the given conventions and
    /// working directory.
    pub fn new(style: PathStyle, cwd: impl Into<String>) -> ResolveOptions {
        ResolveOptions {
            style,
            cwd: cwd.into(),
            preserve_symlinks: false,
            preserve_symlinks_main: false,
            user_conditions: Vec::new(),
            no_addons: false,
            require_module: true,
            worker: false,
            strip_types: false,
            addon_modules: false,
            detect_module: true,
            node_path: Vec::new(),
            home_dir: None,
            exec_path: None,
            no_global_search_paths: false,
            cache_results: true,
            enabled_options: Vec::new(),
            disabled_options: Vec::new(),
        }
    }

    /// Reads `NODE_PATH`, and `HOME` (`USERPROFILE` on Windows) through `get`.
    pub fn with_environment(mut self, get: impl Fn(&str) -> Option<String>) -> ResolveOptions {
        let (home_key, path_key) = ("HOME", "NODE_PATH");
        let home = if self.style.is_windows() {
            get("USERPROFILE")
        } else {
            get(home_key)
        };
        self.home_dir = home.filter(|value| !value.is_empty());
        self.node_path = get(path_key)
            .map(|list| self.style.split_list(&list))
            .unwrap_or_default();
        self
    }

    /// Default conditions of ES module resolution (`import` branch).
    pub fn esm_conditions(&self) -> Conditions {
        let mut conditions = Conditions::new(["node", "import"]);
        if self.require_module {
            conditions.insert("module-sync".to_string());
        }
        self.add_common_conditions(&mut conditions);
        conditions
    }

    /// Default conditions of CommonJS resolution (`require` branch).
    pub fn cjs_conditions(&self) -> Conditions {
        let mut conditions = Conditions::new(["require", "node"]);
        self.add_common_conditions(&mut conditions);
        if self.require_module {
            conditions.insert("module-sync".to_string());
        }
        conditions
    }

    /// Adds the conditions that every resolution has, depending on the options.
    fn add_common_conditions(&self, conditions: &mut Conditions) {
        if !self.no_addons {
            conditions.insert("node-addons".to_string());
        }
        if self.worker {
            conditions.insert("worker".to_string());
        }
        for name in &self.user_conditions {
            conditions.insert(name.clone());
        }
    }

    /// The global folders that follow the `node_modules` directories in the
    /// search of a bare request: the entries of `NODE_PATH`, `~/.node_modules`,
    /// `~/.node_libraries` and `<prefix>/lib/node`.
    pub fn global_paths(&self) -> Vec<String> {
        if self.no_global_search_paths {
            return Vec::new();
        }
        let style = self.style;
        let mut paths: Vec<String> = self
            .node_path
            .iter()
            .map(|entry| style.resolve(&self.cwd, entry))
            .collect();
        if let Some(home) = &self.home_dir {
            paths.push(style.resolve(&self.cwd, &style.join_segment(home, ".node_modules")));
            paths.push(style.resolve(&self.cwd, &style.join_segment(home, ".node_libraries")));
        }
        if let Some(exec) = &self.exec_path {
            let executable = style.resolve(&self.cwd, exec);
            let prefix = if style.is_windows() {
                style.dirname(&executable)
            } else {
                style.dirname(&style.dirname(&executable))
            };
            paths.push(style.join_segment(&style.join_segment(&prefix, "lib"), "node"));
        }
        paths
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
