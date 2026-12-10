// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-npm::commands
// Responsibility:   The commands of npm: install, ci, uninstall, update, run, exec, init, view, config, pack, version, ls, prune, audit, outdated.
// Dependencies:     serde_json, flate2, tar, crate::*
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The commands of npm.
//!
//! Every command returns the exit code of the process: 0 on success, 1 on a
//! failure with a message on the error stream, or the exit code of the
//! script or program it ran.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::cli::Line;
use crate::config::{self, Config};
use crate::install::{self, ReifyOptions};
use crate::manifest::{self, Manifest};
use crate::registry::Registry;
use crate::scripts::{self, ScriptContext};
use crate::semver::{Range, Version};
use crate::spec::{self, Target};
use crate::tree::{self, Resolution, Tree};

/// The state of one run of npm.
pub struct Run {
    /// The command line.
    pub line: Line,
    /// The project folder (the nearest folder with `package.json`, else the
    /// current folder).
    pub project: PathBuf,
    /// The settings.
    pub config: Config,
}

/// Prints the error and returns the failure exit code.
fn fail(message: &str) -> i32 {
    eprintln!("npm error {message}");
    1
}

/// Prints the warning.
fn warn(message: &str) {
    eprintln!("npm warn {message}");
}

impl Run {
    /// The state for the command line `line`.
    #[must_use]
    pub fn new(line: Line) -> Run {
        let current = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let project = match line.option("prefix") {
            Some(prefix) if !line.flag("global") => PathBuf::from(prefix),
            _ => manifest::find_project(&current).unwrap_or(current),
        };
        let config = Config::load(&project, &line.options);
        Run {
            line,
            project,
            config,
        }
    }

    /// Returns the root directory of the global packages under the prefix.
    fn global_root(&self) -> PathBuf {
        let prefix = self.config.prefix();
        if cfg!(windows) {
            prefix
        } else {
            prefix.join("lib")
        }
    }

    /// Returns the directory of the global executables under the prefix.
    fn global_bin(&self) -> PathBuf {
        let prefix = self.config.prefix();
        if cfg!(windows) {
            prefix
        } else {
            prefix.join("bin")
        }
    }

    /// Reports whether the option `ignore-scripts` is set.
    fn ignore_scripts(&self) -> bool {
        self.config.flag("ignore-scripts")
    }

    /// Reports whether optional dependencies are omitted by the option `omit`.
    fn omit_optional(&self) -> bool {
        self.config
            .get("omit")
            .is_some_and(|value| value.split([',', ' ']).any(|part| part == "optional"))
    }

    /// Builds the context of scripts from the configuration and the command.
    fn context(&self) -> ScriptContext {
        ScriptContext::new(&self.config, &self.line.command)
    }

    /// Resolves and places the dependencies of the project in `project`.
    fn install_project(
        &self,
        project: &Path,
        refresh: &HashSet<String>,
        refresh_all: bool,
        frozen: bool,
    ) -> Result<(), String> {
        let root = Manifest::read(project)?;
        let lock_path = project.join("package-lock.json");
        let lock: Option<Value> = std::fs::read_to_string(&lock_path)
            .ok()
            .or_else(|| std::fs::read_to_string(project.join("npm-shrinkwrap.json")).ok())
            .and_then(|text| serde_json::from_str(&text).ok());
        let mut registry = Registry::new(&self.config);
        let in_sync = lock
            .as_ref()
            .is_some_and(|lock| tree::lock_in_sync(lock, &root));
        if frozen && !in_sync {
            return Err(
                "`npm ci` can only install packages when package.json and package-lock.json are in sync; run `npm install` first"
                    .to_owned(),
            );
        }
        let previous = lock.as_ref().map(Tree::from_lock).unwrap_or_default();
        let (wanted, warnings) = if in_sync && refresh.is_empty() && !refresh_all {
            (previous, Vec::new())
        } else {
            tree::resolve(
                &Resolution {
                    project,
                    root: &root,
                    previous: &previous,
                    refresh,
                    refresh_all,
                    include_dev: true,
                },
                &mut registry,
            )?
        };
        for warning in &warnings {
            warn(warning);
        }
        let actual = if frozen {
            let modules = project.join("node_modules");
            if modules.is_dir() {
                std::fs::remove_dir_all(&modules)
                    .map_err(|error| format!("{}: {error}", modules.display()))?;
            }
            Tree::default()
        } else {
            install::actual_tree(project)
        };
        let context = self.context();
        let options = ReifyOptions {
            project,
            actual: &actual,
            omit_dev: self.config.omit_dev(),
            omit_optional: self.omit_optional(),
            ignore_scripts: self.ignore_scripts(),
            scripts: &context,
        };
        let (report, _) = install::reify(&wanted, &options, &registry)?;
        for warning in &report.warnings {
            warn(warning);
        }
        if !frozen
            && !self.config.flag("no-package-lock")
            && self.config.get("package-lock") != Some("false")
        {
            std::fs::write(&lock_path, manifest::to_json(&wanted.to_lock(&root), "  "))
                .map_err(|error| format!("{}: {error}", lock_path.display()))?;
        }
        let total = wanted.nodes.len();
        let mut summary = Vec::new();
        if report.added > 0 {
            summary.push(format!(
                "added {} package{}",
                report.added,
                plural(report.added)
            ));
        }
        if report.removed > 0 {
            summary.push(format!(
                "removed {} package{}",
                report.removed,
                plural(report.removed)
            ));
        }
        if summary.is_empty() {
            summary.push("up to date".to_owned());
        }
        if self.config.get("loglevel") != Some("silent") {
            println!(
                "\n{}, audited {} package{}",
                summary.join(", "),
                total + 1,
                plural(total + 1)
            );
        }
        Ok(())
    }

    /// Runs the lifecycle scripts of the root package for the events, unless scripts are ignored.
    fn root_lifecycle(&self, events: &[&str]) -> Result<(), String> {
        if self.ignore_scripts() {
            return Ok(());
        }
        let Ok(root) = Manifest::read(&self.project) else {
            return Ok(());
        };
        let context = self.context();
        for event in events {
            let code = scripts::run_event(&context, &root, event, &[])?;
            if code != 0 {
                return Err(format!(
                    "the script {event} of the project failed with the code {code}"
                ));
            }
        }
        Ok(())
    }

    /// `npm install [<spec>...]`.
    pub fn install(&self) -> i32 {
        if self.line.flag("global") {
            return self.install_global();
        }
        if self.line.args.is_empty() {
            if !self.project.join("package.json").is_file() {
                return fail("no package.json in the folder; run `npm init` first");
            }
            let result = self
                .root_lifecycle(&["preinstall"])
                .and_then(|()| self.install_project(&self.project, &HashSet::new(), false, false))
                .and_then(|()| {
                    self.root_lifecycle(&[
                        "install",
                        "postinstall",
                        "prepublish",
                        "preprepare",
                        "prepare",
                        "postprepare",
                    ])
                });
            return finish(result);
        }
        finish(self.add_specs(&self.project.clone(), &self.line.args))
    }

    /// Adds the specifications of packages to the project.
    fn add_specs(&self, project: &Path, specs: &[String]) -> Result<(), String> {
        if !project.join("package.json").is_file() {
            std::fs::create_dir_all(project).map_err(|error| error.to_string())?;
            Manifest::new(project, Map::new())
                .write()
                .map_err(|error| error.to_string())?;
        }
        let mut root = Manifest::read(project)?;
        let kind = if self.line.flag("save-dev") {
            "devDependencies"
        } else if self.line.flag("save-optional") {
            "optionalDependencies"
        } else if self.line.flag("save-peer") {
            "peerDependencies"
        } else {
            "dependencies"
        };
        let exact = self.config.flag("save-exact");
        let prefix = self.config.get("save-prefix").unwrap_or("^").to_owned();
        let mut registry = Registry::new(&self.config);
        let mut refresh = HashSet::new();
        for text in specs {
            let parsed = spec::parse(text);
            let value = match &parsed.target {
                Target::Git(reference) => {
                    return Err(format!(
                        "{reference}: git dependencies are not supported by the npm of Nurt"
                    ));
                }
                Target::Path(path) if !path.ends_with(".tgz") && !path.ends_with(".tar.gz") => {
                    let directory = project.join(path);
                    let target = Manifest::read(&directory)?;
                    let name = target.name().to_owned();
                    root.set_dependency(kind, &name, &format!("file:{}", path.replace('\\', "/")));
                    refresh.insert(name);
                    continue;
                }
                Target::Path(_) | Target::Url(_) => {
                    let url = match &parsed.target {
                        Target::Path(path) => format!("file://{}", project.join(path).display()),
                        Target::Url(url) => url.clone(),
                        _ => unreachable!(),
                    };
                    let data = registry.tarball(&url, None, None)?;
                    let package = install::read_tarball_manifest(&data)?;
                    let name = package
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                    let value = match &parsed.target {
                        Target::Path(path) => format!("file:{}", path.replace('\\', "/")),
                        _ => url,
                    };
                    root.set_dependency(kind, &name, &value);
                    refresh.insert(name);
                    continue;
                }
                Target::Range(range) => {
                    let resolved = registry.resolve(&parsed.registry_name, range)?;
                    if exact {
                        resolved.version
                    } else if Range::parse(range).is_some()
                        && range != "*"
                        && !range.is_empty()
                        && range.chars().any(|c| !c.is_ascii_digit() && c != '.')
                    {
                        range.clone()
                    } else {
                        format!("{prefix}{}", resolved.version)
                    }
                }
                Target::Tag(tag) => {
                    let resolved = registry.resolve(&parsed.registry_name, tag)?;
                    if exact {
                        resolved.version
                    } else {
                        format!("{prefix}{}", resolved.version)
                    }
                }
            };
            let value = if parsed.registry_name == parsed.name {
                value
            } else {
                format!("npm:{}@{value}", parsed.registry_name)
            };
            if !spec::valid_name(&parsed.registry_name) {
                return Err(format!("{}: invalid package name", parsed.registry_name));
            }
            root.set_dependency(kind, &parsed.name, &value);
            refresh.insert(parsed.name.clone());
        }
        if !self.config.flag("no-save") && self.config.get("save") != Some("false") {
            root.write().map_err(|error| error.to_string())?;
            self.install_project(project, &refresh, false, false)
        } else {
            let original = Manifest::read(project)?;
            root.write().map_err(|error| error.to_string())?;
            let result = self.install_project(project, &refresh, false, false);
            original.write().map_err(|error| error.to_string())?;
            result
        }
    }

    /// Installs the packages globally and returns the exit code.
    fn install_global(&self) -> i32 {
        let root = self.global_root();
        let before = global_bins(&root);
        let result = self.add_specs(&root, &self.line.args);
        if let Err(error) = result {
            return fail(&error);
        }
        sync_global_bins(&root, &self.global_bin(), &before);
        0
    }

    /// `npm ci`.
    pub fn ci(&self) -> i32 {
        let result = self
            .root_lifecycle(&["preinstall"])
            .and_then(|()| self.install_project(&self.project, &HashSet::new(), false, true))
            .and_then(|()| {
                self.root_lifecycle(&[
                    "install",
                    "postinstall",
                    "prepublish",
                    "preprepare",
                    "prepare",
                    "postprepare",
                ])
            });
        finish(result)
    }

    /// `npm uninstall <name>...`.
    pub fn uninstall(&self) -> i32 {
        if self.line.args.is_empty() {
            return fail("npm uninstall needs the names of the packages");
        }
        let (project, global) = if self.line.flag("global") {
            (self.global_root(), true)
        } else {
            (self.project.clone(), false)
        };
        let before = global_bins(&project);
        let mut root = match Manifest::read(&project) {
            Ok(root) => root,
            Err(error) => return fail(&error),
        };
        for name in &self.line.args {
            if !root.remove_dependency(name) {
                warn(&format!("{name} is not a dependency of the project"));
            }
        }
        if let Err(error) = root.write() {
            return fail(&error.to_string());
        }
        let result = self.install_project(&project, &HashSet::new(), false, false);
        if global {
            sync_global_bins(&project, &self.global_bin(), &before);
        }
        finish(result)
    }

    /// `npm update [<name>...]`.
    pub fn update(&self) -> i32 {
        let project = if self.line.flag("global") {
            self.global_root()
        } else {
            self.project.clone()
        };
        let refresh: HashSet<String> = self.line.args.iter().cloned().collect();
        let refresh_all = refresh.is_empty();
        finish(self.install_project(&project, &refresh, refresh_all, false))
    }

    /// `npm prune`.
    pub fn prune(&self) -> i32 {
        finish(self.install_project(&self.project, &HashSet::new(), false, false))
    }

    /// `npm run-script [<name> [<args>...]]`, `npm test`, `npm start`, `npm stop`, `npm restart`.
    pub fn run_script(&self, name: Option<&str>, args: &[String]) -> i32 {
        let root = match Manifest::read(&self.project) {
            Ok(root) => root,
            Err(error) => return fail(&error),
        };
        let Some(name) = name else {
            let scripts = root.data.get("scripts").and_then(Value::as_object);
            match scripts {
                Some(scripts) if !scripts.is_empty() => {
                    println!(
                        "Scripts available in {}@{} via `npm run-script`:",
                        root.name(),
                        root.version()
                    );
                    for (key, value) in scripts {
                        println!("  {key}\n    {}", value.as_str().unwrap_or(""));
                    }
                }
                _ => println!("no scripts in {}", root.path.display()),
            }
            return 0;
        };
        let context = self.context();
        if root.script(name).is_none() {
            if name == "start" && self.project.join("server.js").is_file() {
                return match scripts::run_text(&context, &root, "start", "node server.js", args) {
                    Ok(code) => code,
                    Err(error) => fail(&error),
                };
            }
            if name == "restart" {
                for step in ["stop", "start"] {
                    let code = self.run_script(Some(step), &[]);
                    if code != 0 {
                        return code;
                    }
                }
                return 0;
            }
            if name == "stop" {
                return 0;
            }
            if self.line.flag("if-present") {
                return 0;
            }
            if name == "test" {
                return fail("no test specified");
            }
            return fail(&format!("Missing script: \"{name}\""));
        }
        match scripts::run_with_hooks(&context, &root, name, args, self.ignore_scripts()) {
            Ok(code) => code,
            Err(error) => fail(&error),
        }
    }

    /// `npm exec` and `npx`: runs an executable of the project or of a package
    /// fetched into the cache.
    pub fn exec(&self, program: Option<&str>, args: &[String]) -> i32 {
        let context = self.context();
        let packages: Vec<String> = self
            .line
            .options
            .iter()
            .filter(|(key, _)| key == "package")
            .map(|(_, value)| value.clone())
            .collect();
        if let Some(call) = self.line.option("call") {
            let path = self.exec_path(&packages);
            return match path {
                Ok(extra) => run_command_in_shell(&context, &self.project, call, &extra),
                Err(error) => fail(&error),
            };
        }
        let Some(program) = program else {
            return fail("npm exec needs a command, or --call");
        };
        let mut wanted = packages.clone();
        let parsed = spec::parse(program);
        let command = if packages.is_empty() {
            let local_bin = self
                .project
                .ancestors()
                .map(|folder| folder.join("node_modules").join(".bin"))
                .find(|folder| bin_exists(folder, program));
            if local_bin.is_some() {
                String::new()
            } else {
                wanted.push(program.to_owned());
                let bare = parsed.registry_name.rsplit('/').next().unwrap_or(program);
                bare.to_owned()
            }
        } else {
            program.to_owned()
        };
        let extra = match self.exec_path(&wanted) {
            Ok(extra) => extra,
            Err(error) => return fail(&error),
        };
        let command = if command.is_empty() {
            program.to_owned()
        } else {
            self.pick_bin(&extra, &command, &wanted)
        };
        let mut full = scripts::quote(&command);
        for argument in args {
            full.push(' ');
            full.push_str(&scripts::quote(argument));
        }
        run_command_in_shell(&context, &self.project, &full, &extra)
    }

    /// The `.bin` folders of the packages `wanted` installed into the cache
    /// (missing ones are installed).
    fn exec_path(&self, wanted: &[String]) -> Result<Vec<PathBuf>, String> {
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        let key = crate::integrity::sha1_hex(wanted.join("\n").as_bytes());
        let folder = self.config.cache_dir().join("_npx").join(&key[..16]);
        if !folder.join("node_modules").is_dir() {
            if !self.line.flag("yes")
                && self.line.option("yes") != Some("true")
                && std::env::var_os("CI").is_none()
                && self.config.get("yes") != Some("true")
            {
                eprintln!(
                    "Need to install the following packages:\n  {}",
                    wanted.join("\n  ")
                );
                eprintln!("Ok to proceed? (y) ");
                let mut answer = String::new();
                if std::io::stdin().read_line(&mut answer).is_ok() {
                    let answer = answer.trim().to_ascii_lowercase();
                    if !(answer.is_empty() || answer == "y" || answer == "yes") {
                        return Err("canceled".to_owned());
                    }
                }
            }
            std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
            let quiet = Run {
                line: Line {
                    command: "exec".to_owned(),
                    args: Vec::new(),
                    options: vec![("loglevel".to_owned(), "silent".to_owned())],
                    rest: Vec::new(),
                },
                project: folder.clone(),
                config: self.config.clone(),
            };
            quiet.add_specs(&folder, wanted)?;
        }
        Ok(vec![folder.join("node_modules").join(".bin")])
    }

    /// Picks the name of the executable to run for the command.
    fn pick_bin(&self, extra: &[PathBuf], command: &str, wanted: &[String]) -> String {
        if extra.iter().any(|folder| bin_exists(folder, command)) {
            return command.to_owned();
        }
        let Some(folder) = extra.first() else {
            return command.to_owned();
        };
        let package_folder = folder.parent().map(Path::to_path_buf).unwrap_or_default();
        for text in wanted {
            let name = spec::parse(text).name;
            if let Ok(package) = Manifest::read(&package_folder.join(&name)) {
                let bins = package.bins();
                if let [bin] = bins.as_slice() {
                    return bin.0.clone();
                }
            }
        }
        command.to_owned()
    }

    /// `npm init [-y]`.
    pub fn init(&self) -> i32 {
        if let Some(initializer) = self.line.args.first() {
            let parsed = spec::parse(initializer);
            let (scope, rest) = match parsed.name.strip_prefix('@') {
                Some(scoped) => match scoped.split_once('/') {
                    Some((scope, name)) => (format!("@{scope}/"), name.to_owned()),
                    None => (format!("@{scoped}/"), String::new()),
                },
                None => (String::new(), parsed.name.clone()),
            };
            let package = if rest.is_empty() {
                format!("{scope}create")
            } else {
                format!("{scope}create-{rest}")
            };
            let package = match &parsed.target {
                Target::Range(range) => format!("{package}@{range}"),
                Target::Tag(tag) if tag != "latest" => format!("{package}@{tag}"),
                _ => package,
            };
            let runner = Run {
                line: Line {
                    command: "exec".to_owned(),
                    args: Vec::new(),
                    options: vec![
                        ("package".to_owned(), package.clone()),
                        ("yes".to_owned(), "true".to_owned()),
                    ],
                    rest: Vec::new(),
                },
                project: std::env::current_dir().unwrap_or_default(),
                config: self.config.clone(),
            };
            let bare = package
                .split('@')
                .find(|part| !part.is_empty())
                .unwrap_or(&package);
            let command = bare.rsplit('/').next().unwrap_or(bare).to_owned();
            return runner.exec(Some(&command), self.line.tail());
        }
        let directory = std::env::current_dir().unwrap_or_default();
        let path = directory.join("package.json");
        if path.is_file() && !self.line.flag("force") {
            println!("{} already exists", path.display());
            return 0;
        }
        let name = directory
            .file_name()
            .map(|name| name.to_string_lossy().to_lowercase().replace(' ', "-"))
            .unwrap_or_else(|| "project".to_owned());
        let main = "index.js";
        let data = json!({
            "name": self.config.get("init-name").unwrap_or(&name),
            "version": self.config.get("init-version").unwrap_or("1.0.0"),
            "description": "",
            "main": main,
            "scripts": {"test": "echo \"Error: no test specified\" && exit 1"},
            "keywords": [],
            "author": self.config.get("init-author-name").unwrap_or(""),
            "license": self.config.get("init-license").unwrap_or("ISC"),
        });
        let Value::Object(map) = data else { return 1 };
        let package = Manifest::new(&directory, map);
        if let Err(error) = package.write() {
            return fail(&error.to_string());
        }
        println!(
            "Wrote to {}:\n\n{}",
            path.display(),
            manifest::to_json(&Value::Object(package.data.clone()), "  ")
        );
        0
    }

    /// `npm view <spec> [<field>...]`.
    pub fn view(&self) -> i32 {
        let Some(text) = self.line.args.first() else {
            return fail("npm view needs a package");
        };
        let parsed = spec::parse(text);
        let mut registry = Registry::new(&self.config);
        let wanted = match &parsed.target {
            Target::Range(range) => range.clone(),
            Target::Tag(tag) => tag.clone(),
            _ => return fail("npm view reads packages of the registry only"),
        };
        let document = match registry.document(&parsed.registry_name, true) {
            Ok(document) => document,
            Err(error) => return fail(&error),
        };
        let resolved = match registry.resolve(&parsed.registry_name, &wanted) {
            Ok(resolved) => resolved,
            Err(error) => return fail(&error),
        };
        let mut data = document
            .get("versions")
            .and_then(|versions| versions.get(&resolved.version))
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or(resolved.manifest);
        for key in ["dist-tags", "time", "versions"] {
            if let Some(value) = document.get(key) {
                let value = if key == "versions" {
                    Value::Array(
                        value
                            .as_object()
                            .map(|map| map.keys().map(|key| Value::String(key.clone())).collect())
                            .unwrap_or_default(),
                    )
                } else {
                    value.clone()
                };
                data.insert(key.to_owned(), value);
            }
        }
        let data = Value::Object(data);
        let fields = self.line.tail();
        let json_out = self.line.flag("json");
        if fields.is_empty() {
            if json_out {
                print!("{}", manifest::to_json(&data, "  "));
            } else {
                print_summary(&data);
            }
            return 0;
        }
        for field in fields {
            let pointer = format!("/{}", field.replace('.', "/"));
            let value = data.pointer(&pointer).cloned().unwrap_or(Value::Null);
            if value.is_null() {
                continue;
            }
            match (&value, json_out) {
                (Value::String(text), false) => println!("{text}"),
                (_, _) => print!("{}", manifest::to_json(&value, "  ")),
            }
        }
        0
    }

    /// `npm config get|set|delete|list`.
    pub fn config_command(&self) -> i32 {
        let action = self.line.args.first().map_or("list", String::as_str);
        let location = self.line.option("location").unwrap_or("user");
        let file = if location == "project" {
            self.config.project_file.clone()
        } else {
            self.config.user_file.clone()
        };
        match action {
            "get" => {
                for key in self.line.tail() {
                    println!("{}", self.config.get(key).unwrap_or("undefined"));
                }
                0
            }
            "set" => {
                let Some(file) = file else {
                    return fail("no configuration file");
                };
                let mut pairs = Vec::new();
                let mut words = self.line.tail().iter();
                while let Some(word) = words.next() {
                    match word.split_once('=') {
                        Some((key, value)) => pairs.push((key.to_owned(), value.to_owned())),
                        None => {
                            pairs.push((word.clone(), words.next().cloned().unwrap_or_default()))
                        }
                    }
                }
                for (key, value) in pairs {
                    if let Err(error) = config::write_setting(&file, &key, Some(&value)) {
                        return fail(&error.to_string());
                    }
                }
                0
            }
            "delete" | "rm" | "del" => {
                let Some(file) = file else {
                    return fail("no configuration file");
                };
                for key in self.line.tail() {
                    if let Err(error) = config::write_setting(&file, key, None) {
                        return fail(&error.to_string());
                    }
                }
                0
            }
            "list" | "ls" => {
                if self.line.flag("json") {
                    let map: Map<String, Value> = self
                        .config
                        .entries()
                        .iter()
                        .filter(|(key, _)| !key.contains("_auth"))
                        .map(|(key, value)| (key.clone(), Value::String(value.clone())))
                        .collect();
                    print!("{}", manifest::to_json(&Value::Object(map), "  "));
                } else {
                    for (key, value) in self.config.entries() {
                        if key.contains("_auth") {
                            println!("{key} = (protected)");
                        } else {
                            println!("{key} = \"{value}\"");
                        }
                    }
                    println!("registry = \"{}\"", self.config.registry_for(""));
                    println!("cache = \"{}\"", self.config.cache_dir().display());
                    println!("prefix = \"{}\"", self.config.prefix().display());
                }
                0
            }
            "edit" => fail("npm config edit is not supported; edit the .npmrc file directly"),
            other => fail(&format!("unknown config action: {other}")),
        }
    }

    /// `npm pack [--dry-run]`.
    pub fn pack(&self) -> i32 {
        let root = match Manifest::read(&self.project) {
            Ok(root) => root,
            Err(error) => return fail(&error),
        };
        if !self.ignore_scripts()
            && let Err(error) = self.root_lifecycle(&["prepack", "prepare"])
        {
            return fail(&error);
        }
        let files = match pack_files(&self.project, &root) {
            Ok(files) => files,
            Err(error) => return fail(&error),
        };
        let name = root.name().trim_start_matches('@').replace('/', "-");
        let file_name = format!("{name}-{}.tgz", root.version());
        let destination = self
            .line
            .option("pack-destination")
            .map_or_else(|| self.project.clone(), PathBuf::from)
            .join(&file_name);
        let data = match build_tarball(&self.project, &files) {
            Ok(data) => data,
            Err(error) => return fail(&error),
        };
        println!("npm notice package: {}@{}", root.name(), root.version());
        for file in &files {
            println!("npm notice {file}");
        }
        println!("npm notice filename: {file_name}");
        println!("npm notice integrity: {}", crate::integrity::sha512(&data));
        println!("npm notice total files: {}", files.len());
        if !self.line.flag("dry-run") {
            if let Err(error) = std::fs::write(&destination, &data) {
                return fail(&error.to_string());
            }
            println!("{file_name}");
        }
        if !self.ignore_scripts()
            && let Err(error) = self.root_lifecycle(&["postpack"])
        {
            return fail(&error);
        }
        0
    }

    /// `npm version [<new> | major | minor | patch | pre*]`.
    pub fn version(&self) -> i32 {
        let mut root = match Manifest::read(&self.project) {
            Ok(root) => root,
            Err(_) if self.line.args.is_empty() => {
                println!("{{ nurt: '{}' }}", env!("CARGO_PKG_VERSION"));
                return 0;
            }
            Err(error) => return fail(&error),
        };
        let Some(wanted) = self.line.args.first() else {
            println!(
                "{{ '{}': '{}', npm: '10.9.2', nurt: '{}' }}",
                root.name(),
                root.version(),
                env!("CARGO_PKG_VERSION")
            );
            return 0;
        };
        let Some(current) = Version::parse(root.version()) else {
            return fail(&format!(
                "the version {} of package.json is not valid",
                root.version()
            ));
        };
        let next = match bump(&current, wanted, self.line.option("preid")) {
            Some(next) => next,
            None => return fail(&format!("invalid version: {wanted}")),
        };
        if let Err(error) = self.root_lifecycle(&["preversion"]) {
            return fail(&error);
        }
        root.data
            .insert("version".to_owned(), Value::String(next.clone()));
        if let Err(error) = root.write() {
            return fail(&error.to_string());
        }
        let lock_path = self.project.join("package-lock.json");
        if let Ok(text) = std::fs::read_to_string(&lock_path)
            && let Ok(mut lock) = serde_json::from_str::<Value>(&text)
        {
            if let Some(members) = lock.as_object_mut() {
                members.insert("version".to_owned(), Value::String(next.clone()));
            }
            if let Some(entry) = lock
                .pointer_mut("/packages/")
                .and_then(Value::as_object_mut)
            {
                entry.insert("version".to_owned(), Value::String(next.clone()));
            }
            std::fs::write(&lock_path, manifest::to_json(&lock, "  ")).ok();
        }
        if let Err(error) = self.root_lifecycle(&["version"]) {
            return fail(&error);
        }
        let tag = self.config.get("git-tag-version") != Some("false")
            && self.project.join(".git").exists();
        if tag {
            let message = self
                .line
                .option("message")
                .unwrap_or("%s")
                .replace("%s", &next);
            let status = std::process::Command::new("git")
                .current_dir(&self.project)
                .args(["add", "package.json"])
                .status()
                .and_then(|_| {
                    if lock_path.is_file() {
                        std::process::Command::new("git")
                            .current_dir(&self.project)
                            .args(["add", "package-lock.json"])
                            .status()?;
                    }
                    std::process::Command::new("git")
                        .current_dir(&self.project)
                        .args(["commit", "-m", &message])
                        .status()
                })
                .and_then(|_| {
                    std::process::Command::new("git")
                        .current_dir(&self.project)
                        .args(["tag", &format!("v{next}"), "-m", &message])
                        .status()
                });
            if let Err(error) = status {
                warn(&format!("git: {error}"));
            }
        }
        if let Err(error) = self.root_lifecycle(&["postversion"]) {
            return fail(&error);
        }
        println!("v{next}");
        0
    }

    /// `npm ls [<name>...] [--all] [--depth n] [--json]`.
    pub fn ls(&self) -> i32 {
        let root = match Manifest::read(&self.project) {
            Ok(root) => root,
            Err(error) => return fail(&error),
        };
        let actual = install::actual_tree(&self.project);
        let depth: usize = if self.line.flag("all") {
            usize::MAX
        } else {
            self.line
                .option("depth")
                .and_then(|value| value.parse().ok())
                .unwrap_or(0)
        };
        let filter: HashSet<&str> = self.line.args.iter().map(String::as_str).collect();
        let mut problems = 0;
        let mut json_deps = Map::new();
        let edges = tree::root_edges(&root, true);
        println!(
            "{}@{} {}",
            root.name(),
            root.version(),
            self.project.display()
        );
        let count = edges.len();
        for (index, (name, value, optional, _)) in edges.iter().enumerate() {
            let last = index + 1 == count;
            problems += list_node(
                &actual,
                "",
                name,
                value,
                *optional,
                0,
                depth,
                last,
                "",
                &filter,
                &mut json_deps,
            );
        }
        if self.line.flag("json") {
            let out = json!({"name": root.name(), "version": root.version(), "dependencies": Value::Object(json_deps)});
            print!("{}", manifest::to_json(&out, "  "));
        }
        i32::from(problems > 0)
    }

    /// `npm outdated`.
    pub fn outdated(&self) -> i32 {
        let root = match Manifest::read(&self.project) {
            Ok(root) => root,
            Err(error) => return fail(&error),
        };
        let actual = install::actual_tree(&self.project);
        let mut registry = Registry::new(&self.config);
        let mut rows = Vec::new();
        for (name, value, _, _) in tree::root_edges(&root, true) {
            let parsed = spec::from_dependency(&name, &value);
            let Target::Range(range) = &parsed.target else {
                continue;
            };
            let current = actual
                .visible("", &name)
                .and_then(|location| actual.nodes.get(&location))
                .map_or_else(|| "MISSING".to_owned(), |node| node.version.clone());
            let wanted = registry
                .resolve(&parsed.registry_name, range)
                .map(|r| r.version)
                .unwrap_or_default();
            let latest = registry
                .resolve(&parsed.registry_name, "latest")
                .map(|r| r.version)
                .unwrap_or_default();
            if current != wanted || current != latest {
                rows.push([name, current, wanted, latest]);
            }
        }
        if rows.is_empty() {
            return 0;
        }
        println!(
            "{:<30} {:<12} {:<12} {:<12}",
            "Package", "Current", "Wanted", "Latest"
        );
        for [name, current, wanted, latest] in &rows {
            println!("{name:<30} {current:<12} {wanted:<12} {latest:<12}");
        }
        1
    }

    /// `npm audit [--json] [--audit-level <level>]`.
    pub fn audit(&self) -> i32 {
        let lock_path = self.project.join("package-lock.json");
        let lock: Value = match std::fs::read_to_string(&lock_path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
        {
            Some(lock) => lock,
            None => return fail("npm audit needs package-lock.json; run `npm install` first"),
        };
        let tree = Tree::from_lock(&lock);
        let mut body: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for node in tree.nodes.values().filter(|node| !node.link) {
            let name = node
                .meta
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(&node.name)
                .to_owned();
            let versions = body.entry(name).or_default();
            if !versions.contains(&node.version) {
                versions.push(node.version.clone());
            }
        }
        let registry = Registry::new(&self.config);
        let report = match registry.post_json(
            "-/npm/v1/security/advisories/bulk",
            &serde_json::to_value(&body).unwrap_or(Value::Null),
        ) {
            Ok(report) => report,
            Err(error) => return fail(&format!("audit endpoint returned an error: {error}")),
        };
        let levels = ["info", "low", "moderate", "high", "critical"];
        let threshold = self
            .config
            .get("audit-level")
            .and_then(|level| levels.iter().position(|item| *item == level))
            .unwrap_or(0);
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        let mut worst = 0;
        if self.line.flag("json") {
            print!("{}", manifest::to_json(&report, "  "));
        }
        if let Some(map) = report.as_object() {
            for (name, advisories) in map {
                for advisory in advisories.as_array().into_iter().flatten() {
                    let severity = advisory
                        .get("severity")
                        .and_then(Value::as_str)
                        .unwrap_or("info");
                    let rank = levels
                        .iter()
                        .position(|item| *item == severity)
                        .unwrap_or(0);
                    worst = worst.max(rank);
                    if let Some(level) = levels.get(rank) {
                        *counts.entry(*level).or_default() += 1;
                    }
                    if !self.line.flag("json") {
                        println!(
                            "{name}  {}\nSeverity: {severity}\n{}\nfix available via `npm update {name}` when a fixed version satisfies the range\n",
                            advisory
                                .get("vulnerable_versions")
                                .and_then(Value::as_str)
                                .unwrap_or(""),
                            advisory.get("title").and_then(Value::as_str).unwrap_or(""),
                        );
                    }
                }
            }
        }
        let total: usize = counts.values().sum();
        if !self.line.flag("json") {
            if total == 0 {
                println!("found 0 vulnerabilities");
            } else {
                let parts: Vec<String> = counts
                    .iter()
                    .map(|(level, count)| format!("{count} {level}"))
                    .collect();
                println!(
                    "{total} vulnerabilit{} ({})",
                    if total == 1 { "y" } else { "ies" },
                    parts.join(", ")
                );
            }
        }
        i32::from(total > 0 && worst >= threshold)
    }

    /// `npm root`, `npm bin`, `npm prefix`.
    pub fn locations(&self, which: &str) -> i32 {
        let global = self.line.flag("global");
        let path = match (which, global) {
            ("root", false) => self.project.join("node_modules"),
            ("root", true) => self.global_root().join("node_modules"),
            ("bin", false) => self.project.join("node_modules").join(".bin"),
            ("bin", true) => self.global_bin(),
            (_, false) => self.project.clone(),
            (_, true) => self.config.prefix(),
        };
        println!("{}", path.display());
        0
    }
}

/// Returns the plural suffix for the count.
fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

/// Converts the result to the exit code and prints the error.
fn finish(result: Result<(), String>) -> i32 {
    match result {
        Ok(()) => 0,
        Err(error) => fail(&error),
    }
}

/// Reports whether the folder has the executable of the command.
fn bin_exists(folder: &Path, command: &str) -> bool {
    folder.join(command).exists() || folder.join(format!("{command}.cmd")).exists()
}

/// Runs the command in the shell with the environment of the scripts.
fn run_command_in_shell(
    context: &ScriptContext,
    project: &Path,
    command: &str,
    extra: &[PathBuf],
) -> i32 {
    let mut extra_path: Vec<PathBuf> = extra.to_vec();
    extra_path.extend(
        project
            .ancestors()
            .map(|folder| folder.join("node_modules").join(".bin"))
            .filter(|folder| folder.is_dir()),
    );
    let shell_manifest = Manifest::new(
        &std::env::current_dir().unwrap_or_else(|_| project.to_path_buf()),
        Map::new(),
    );
    let silent = ScriptContext {
        silent: true,
        extra_path,
        ..context.clone()
    };
    let result = scripts::run_text(&silent, &shell_manifest, "npx", command, &[]);
    match result {
        Ok(code) => code,
        Err(error) => fail(&error),
    }
}

/// Returns the executables that the global packages declare.
fn global_bins(root: &Path) -> Vec<(String, PathBuf, String)> {
    let Ok(manifest) = Manifest::read(root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (name, _) in manifest.dependencies("dependencies") {
        let folder = root.join("node_modules").join(&name);
        if let Ok(package) = Manifest::read(&folder) {
            for (command, file) in package.bins() {
                out.push((command, folder.clone(), file));
            }
        }
    }
    out
}

/// Updates the links of the global executables after the installation.
fn sync_global_bins(root: &Path, bin_dir: &Path, before: &[(String, PathBuf, String)]) {
    let after = global_bins(root);
    for (command, _, _) in before {
        if !after.iter().any(|(name, _, _)| name == command) {
            install::unlink_bin(bin_dir, command);
        }
    }
    for (command, folder, file) in &after {
        if let Err(error) = install::link_bin(bin_dir, command, folder, file) {
            warn(&format!(
                "cannot link {command} into {}: {error}",
                bin_dir.display()
            ));
        }
    }
}

/// Prints the summary from the data.
fn print_summary(data: &Value) {
    let text = |key: &str| data.get(key).and_then(Value::as_str).unwrap_or("");
    println!(
        "\n{}@{} | {} | deps: {} | versions: {}",
        text("name"),
        text("version"),
        text("license"),
        data.get("dependencies")
            .and_then(Value::as_object)
            .map_or(0, Map::len),
        data.get("versions")
            .and_then(Value::as_array)
            .map_or(0, Vec::len)
    );
    if !text("description").is_empty() {
        println!("{}", text("description"));
    }
    if !text("homepage").is_empty() {
        println!("{}", text("homepage"));
    }
    if let Some(dist) = data.get("dist") {
        println!(
            "\ndist\n.tarball: {}",
            dist.get("tarball").and_then(Value::as_str).unwrap_or("")
        );
        println!(
            ".shasum: {}",
            dist.get("shasum").and_then(Value::as_str).unwrap_or("")
        );
        println!(
            ".integrity: {}",
            dist.get("integrity").and_then(Value::as_str).unwrap_or("")
        );
    }
    if let Some(dependencies) = data.get("dependencies").and_then(Value::as_object)
        && !dependencies.is_empty()
    {
        println!("\ndependencies:");
        for (name, range) in dependencies {
            println!("{name}: {}", range.as_str().unwrap_or(""));
        }
    }
    if let Some(tags) = data.get("dist-tags").and_then(Value::as_object) {
        println!("\ndist-tags:");
        for (tag, version) in tags {
            println!("{tag}: {}", version.as_str().unwrap_or(""));
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "the call passes every part of the request as its own argument"
)]
/// Prints a node of the tree of dependencies with its children.
fn list_node(
    tree: &Tree,
    parent: &str,
    name: &str,
    value: &str,
    optional: bool,
    level: usize,
    depth: usize,
    last: bool,
    indent: &str,
    filter: &HashSet<&str>,
    json_out: &mut Map<String, Value>,
) -> usize {
    let branch = if last { "└── " } else { "├── " };
    let Some((location, node)) = tree.visible(parent, name).and_then(|location| {
        let node = tree.nodes.get(&location)?;
        Some((location, node))
    }) else {
        if optional {
            return 0;
        }
        if filter.is_empty() || filter.contains(name) {
            println!("{indent}{branch}UNMET DEPENDENCY {name}@{value}");
        }
        json_out.insert(name.to_owned(), json!({"required": value, "missing": true}));
        return 1;
    };
    let parsed = spec::from_dependency(name, value);
    let invalid = matches!(&parsed.target, Target::Range(range) if !node.link
        && Range::parse(range).is_some_and(|range| Version::parse(&node.version).is_none_or(|version| !range.matches(&version))));
    let deduped = location != tree::child_location(parent, name) && level > 0;
    if filter.is_empty() || filter.contains(name) {
        let mut line = format!("{indent}{branch}{name}@{}", node.version);
        if node.link {
            line.push_str(&format!(" -> {}", node.resolved));
        }
        if deduped {
            line.push_str(" deduped");
        }
        if invalid {
            line.push_str(&format!(" invalid: \"{value}\""));
        }
        println!("{line}");
    }
    let mut children = Map::new();
    let mut problems = usize::from(invalid);
    if level < depth && !deduped {
        let edges = node.edges();
        let count = edges.len();
        let next_indent = format!("{indent}{}", if last { "    " } else { "│   " });
        for (index, (child, range, child_optional)) in edges.iter().enumerate() {
            problems += list_node(
                tree,
                &location,
                child,
                range,
                *child_optional,
                level + 1,
                depth,
                index + 1 == count,
                &next_indent,
                filter,
                &mut children,
            );
        }
    }
    let mut entry = json!({"version": node.version, "resolved": node.resolved});
    if !children.is_empty()
        && let Some(members) = entry.as_object_mut()
    {
        members.insert("dependencies".to_owned(), Value::Object(children));
    }
    json_out.insert(name.to_owned(), entry);
    problems
}

/// The next version for `npm version <wanted>`.
#[must_use]
pub fn bump(current: &Version, wanted: &str, preid: Option<&str>) -> Option<String> {
    let core = |major: u64, minor: u64, patch: u64| format!("{major}.{minor}.{patch}");
    let base = core(current.major, current.minor, current.patch);
    let preid = preid.unwrap_or("");
    let pre = |version: String| {
        if preid.is_empty() {
            format!("{version}-0")
        } else {
            format!("{version}-{preid}.0")
        }
    };
    let text = current.to_string();
    Some(match wanted {
        "major" if current.is_prerelease() && current.minor == 0 && current.patch == 0 => base,
        "major" => core(current.major + 1, 0, 0),
        "minor" if current.is_prerelease() && current.patch == 0 => base,
        "minor" => core(current.major, current.minor + 1, 0),
        "patch" if current.is_prerelease() => base,
        "patch" => core(current.major, current.minor, current.patch + 1),
        "premajor" => pre(core(current.major + 1, 0, 0)),
        "preminor" => pre(core(current.major, current.minor + 1, 0)),
        "prepatch" => pre(core(current.major, current.minor, current.patch + 1)),
        "prerelease" if current.is_prerelease() => {
            let (head, tail) = text.split_once('-')?;
            let parts: Vec<&str> = tail.split('.').collect();
            match parts.last().and_then(|last| last.parse::<u64>().ok()) {
                Some(number)
                    if preid.is_empty() || parts.first().is_some_and(|first| *first == preid) =>
                {
                    let mut parts: Vec<String> =
                        parts.iter().map(|part| (*part).to_owned()).collect();
                    if let Some(last) = parts.last_mut() {
                        *last = (number + 1).to_string();
                    }
                    format!("{head}-{}", parts.join("."))
                }
                _ if !preid.is_empty() => format!("{head}-{preid}.0"),
                _ => format!("{text}.0"),
            }
        }
        "prerelease" => pre(core(current.major, current.minor, current.patch + 1)),
        explicit => {
            let explicit = explicit.trim_start_matches('v');
            Version::parse(explicit)?;
            explicit.to_owned()
        }
    })
}

/// The files of the package: the field `files` (with `package.json`,
/// `README*`, `LICENSE*` and the main file always included) or every file
/// except the ignored ones (`.npmignore`, else `.gitignore`, plus the fixed
/// list of npm).
///
/// # Errors
///
/// The message of the file system.
pub fn pack_files(project: &Path, root: &Manifest) -> Result<Vec<String>, String> {
    let mut all = Vec::new();
    collect_files(project, project, &mut all).map_err(|error| error.to_string())?;
    let ignore_file = if project.join(".npmignore").is_file() {
        project.join(".npmignore")
    } else {
        project.join(".gitignore")
    };
    let ignored: Vec<String> = std::fs::read_to_string(ignore_file)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.trim_matches('/').to_owned())
        .collect();
    let always_ignored = [
        ".git",
        "node_modules",
        ".npmrc",
        ".DS_Store",
        "npm-debug.log",
        ".npmignore",
        ".gitignore",
        "package-lock.json",
        ".svn",
        ".hg",
        "CVS",
    ];
    let listed: Option<Vec<String>> =
        root.data
            .get("files")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|item| {
                        item.trim_start_matches("./")
                            .trim_end_matches('/')
                            .to_owned()
                    })
                    .collect()
            });
    let main = root
        .string("main")
        .map(|main| main.trim_start_matches("./").to_owned());
    let mut out: Vec<String> = all
        .into_iter()
        .filter(|file| {
            let parts: Vec<&str> = file.split('/').collect();
            if parts.iter().any(|part| always_ignored.contains(part)) {
                return false;
            }
            let top = parts
                .first()
                .map(|part| part.to_ascii_lowercase())
                .unwrap_or_default();
            if file == "package.json"
                || (parts.len() == 1
                    && (top.starts_with("readme")
                        || top.starts_with("license")
                        || top.starts_with("licence")))
                || main.as_deref() == Some(file.as_str())
            {
                return true;
            }
            match &listed {
                Some(listed) => listed
                    .iter()
                    .any(|entry| glob_match(entry, file) || file.starts_with(&format!("{entry}/"))),
                None => !ignored.iter().any(|pattern| {
                    glob_match(pattern, file)
                        || parts.iter().any(|part| glob_match(pattern, part))
                        || file.starts_with(&format!("{pattern}/"))
                }),
            }
        })
        .collect();
    out.sort();
    Ok(out)
}

/// Collects the files below the folder as paths relative to the base.
fn collect_files(base: &Path, folder: &Path, out: &mut Vec<String>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if kind.is_dir() {
            if name == "node_modules" || name == ".git" {
                continue;
            }
            collect_files(base, &path, out)?;
        } else if kind.is_file() {
            let relative = path
                .strip_prefix(base)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push(relative);
        }
    }
    Ok(())
}

/// Matches a glob with `*`, `**` and `?` against a path with `/`.
#[must_use]
pub fn glob_match(pattern: &str, text: &str) -> bool {
    fn inner(pattern: &[u8], text: &[u8]) -> bool {
        match (pattern.split_first(), text.split_first()) {
            (None, None) => true,
            (Some((b'*', after)), _) if after.first() == Some(&b'*') => {
                let rest = after.get(1..).unwrap_or_default();
                let rest = rest.strip_prefix(b"/").unwrap_or(rest);
                (0..=text.len())
                    .any(|index| text.get(index..).is_some_and(|tail| inner(rest, tail)))
            }
            (Some((b'*', after)), _) => (0..=text.len())
                .take_while(|index| *index == 0 || text.get(index - 1) != Some(&b'/'))
                .any(|index| text.get(index..).is_some_and(|tail| inner(after, tail))),
            (Some((b'?', after)), Some((c, tail))) if *c != b'/' => inner(after, tail),
            (Some((p, after)), Some((c, tail))) if p == c => inner(after, tail),
            _ => false,
        }
    }
    inner(pattern.as_bytes(), text.as_bytes())
}

/// Builds the gzipped tarball of `files` under the folder `package/`.
///
/// # Errors
///
/// The message of the file system.
pub fn build_tarball(project: &Path, files: &[String]) -> Result<Vec<u8>, String> {
    let encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    let mut builder = tar::Builder::new(encoder);
    for file in files {
        let content =
            std::fs::read(project.join(file)).map_err(|error| format!("{file}: {error}"))?;
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        let executable = {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                std::fs::metadata(project.join(file))
                    .is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0)
            }
            #[cfg(not(unix))]
            {
                false
            }
        };
        header.set_mode(if executable { 0o755 } else { 0o644 });
        header.set_mtime(499_162_500);
        header.set_cksum();
        builder
            .append_data(&mut header, format!("package/{file}"), content.as_slice())
            .map_err(|error| error.to_string())?;
    }
    builder
        .into_inner()
        .and_then(flate2::write::GzEncoder::finish)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: versions are bumped like npm.
    #[test]
    fn versions_are_bumped_like_npm() {
        let version = |text: &str| Version::parse(text).unwrap();
        assert_eq!(bump(&version("1.2.3"), "patch", None).unwrap(), "1.2.4");
        assert_eq!(bump(&version("1.2.3"), "minor", None).unwrap(), "1.3.0");
        assert_eq!(bump(&version("1.2.3"), "major", None).unwrap(), "2.0.0");
        assert_eq!(
            bump(&version("1.2.3"), "prerelease", Some("beta")).unwrap(),
            "1.2.4-beta.0"
        );
        assert_eq!(
            bump(&version("1.2.4-beta.0"), "prerelease", None).unwrap(),
            "1.2.4-beta.1"
        );
        assert_eq!(
            bump(&version("1.2.4-beta.1"), "patch", None).unwrap(),
            "1.2.4"
        );
        assert_eq!(
            bump(&version("2.0.0-rc.1"), "major", None).unwrap(),
            "2.0.0"
        );
        assert_eq!(bump(&version("1.0.0"), "v3.1.0", None).unwrap(), "3.1.0");
        assert!(bump(&version("1.0.0"), "banana", None).is_none());
    }

    /// Covers the case: globs match paths.
    #[test]
    fn globs_match_paths() {
        assert!(glob_match("*.js", "index.js"));
        assert!(!glob_match("*.js", "lib/index.js"));
        assert!(glob_match("lib/**", "lib/a/b.js"));
        assert!(glob_match("**/*.ts", "src/x/y.ts"));
        assert!(glob_match("file?.txt", "file1.txt"));
    }

    /// Covers the case: pack takes the listed files and the fixed ones.
    #[test]
    fn pack_takes_the_listed_files_and_the_fixed_ones() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        std::fs::write(
            root.join("package.json"),
            r#"{"name":"@s/p","version":"1.0.0","main":"index.js","files":["lib"]}"#,
        )
        .unwrap();
        std::fs::write(root.join("index.js"), "").unwrap();
        std::fs::write(root.join("README.md"), "").unwrap();
        std::fs::write(root.join("secret.txt"), "").unwrap();
        std::fs::create_dir_all(root.join("lib")).unwrap();
        std::fs::write(root.join("lib/a.js"), "").unwrap();
        std::fs::create_dir_all(root.join("node_modules/x")).unwrap();
        std::fs::write(root.join("node_modules/x/i.js"), "").unwrap();
        let manifest = Manifest::read(root).unwrap();
        let files = pack_files(root, &manifest).unwrap();
        assert_eq!(files, ["README.md", "index.js", "lib/a.js", "package.json"]);
        let data = build_tarball(root, &files).unwrap();
        assert_eq!(
            install::read_tarball_manifest(&data).unwrap()["name"],
            "@s/p"
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
