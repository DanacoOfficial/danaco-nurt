// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-nodehost/src/loaders.rs
// Responsibility:   The module loaders of the node personality: the resolver, the module host of the engine, the CommonJS loader natives and the main entry point.
// Dependencies:     nurt_js, nurt_node_bindings, nurt_node_resolve, url
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The module loaders of the node personality.
//!
//! [`LoaderState`] owns the [`Resolver`] of `nurt-node-resolve` and the object
//! that `loaders.js` returns. [`install`] gives `loaders.js` its natives
//! (resolution, file access, the CommonJS function wrapper, `require(esm)`) and
//! evaluates it. [`NodeModuleHost`] is the [`ModuleHost`] of the engine: it
//! resolves and loads what `import` and `import()` name.
//!
//! * `file:` modules whose format is `module` are loaded as source text; JSON
//!   needs the import attribute `type: 'json'`;
//! * `file:` modules whose format is `commonjs` are executed by the CommonJS
//!   loader when the engine loads them, and the names that
//!   [`cjs_lexer`](nurt_node_bindings::bindings::cjs_lexer) finds in the source
//!   (following `module.exports = require(...)`) become the named exports,
//!   `default` being `module.exports`;
//! * `node:` modules come from the library loader of `nurt-node-lib` when the
//!   realm is available, and from the small set of `loaders.js` (`module`,
//!   `process`, `console`, `timers`) otherwise;
//! * the modules that a `ModuleWrap` of the binding `module_wrap` registered
//!   are answered from the [`ModuleRegistry`], so that the loader of `lib/` and
//!   this host agree on one graph.
//!
//! `import.meta` of a registered `ModuleWrap` is filled by the callback of
//! `setInitializeImportMetaObjectCallback` when the library registered one;
//! every other module gets `url`, `dirname`, `filename` and `resolve`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nurt_js::{
    CodeKind, ErrorSpec, ImportAttributes, JsResult, ModuleHost, ModuleSource, Persistent,
    PromiseState, PropertyKey, Scope, ScopeExt, ScriptOptions, SyntheticModule, Thrown, Value,
    ValueKind,
};
use nurt_node_bindings::bindings::module_wrap::{self, ModuleCallbacks, ModuleRegistry};
use nurt_node_bindings::bindings::{builtins, cjs_lexer};
use nurt_node_bindings::errors;
use nurt_node_resolve::{
    CjsParent, CjsResolution, CjsResolveOptions, ErrorKind as ResolveErrorKind, FileFormat,
    ModuleFormat, PathStyle, ResolveError, ResolveOptions, Resolver,
};
use url::Url;

use crate::options::NodeOptions;

const LOADERS_SOURCE: &str = include_str!("loaders.js");

/// Parameters of the function that wraps a CommonJS module.
const WRAPPER_PARAMETERS: [&str; 5] = ["exports", "require", "module", "__filename", "__dirname"];

/// Depth limit of the search for re-exported names of a CommonJS module.
const MAX_REEXPORT_DEPTH: usize = 8;

/// Function that starts the JavaScript library of Node on the context.
pub(crate) type LibraryStarter = Rc<dyn Fn(&mut dyn Scope) -> JsResult<()>>;

/// The resolver and the loader object of one runtime.
pub(crate) struct LoaderState {
    resolver: Rc<Resolver>,
    cwd: String,
    object: Cell<Option<Persistent>>,
    library_starter: RefCell<Option<LibraryStarter>>,
    library_starting: Cell<bool>,
}

impl LoaderState {
    /// Builds the resolver from the options of the command line and the
    /// environment of the process.
    pub(crate) fn new(options: &NodeOptions) -> Rc<LoaderState> {
        let style = PathStyle::host();
        let cwd = std::env::current_dir()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_else(|_| style.resolve("", "."));
        let mut resolve_options = ResolveOptions::new(style, cwd.clone())
            .with_environment(|name| std::env::var(name).ok());
        resolve_options.user_conditions = options.flags.conditions.clone();
        resolve_options.exec_path = std::env::current_exe()
            .ok()
            .map(|path| path.to_string_lossy().into_owned());
        Rc::new(LoaderState {
            resolver: Rc::new(Resolver::with_std_fs(resolve_options)),
            cwd,
            object: Cell::new(None),
            library_starter: RefCell::new(None),
            library_starting: Cell::new(false),
        })
    }

    /// Sets the function that starts the library before the first built-in
    /// module of the library.
    pub(crate) fn set_library_starter(&self, starter: LibraryStarter) {
        *self.library_starter.borrow_mut() = Some(starter);
    }

    /// Starts the library once, unless its loaders exist already or the
    /// start is in progress.
    pub(crate) fn ensure_library(&self, scope: &mut dyn Scope) -> JsResult<()> {
        if builtins::internal_loaders(scope).is_some() || self.library_starting.get() {
            return Ok(());
        }
        let Some(starter) = self.library_starter.borrow().clone() else {
            return Ok(());
        };
        self.library_starting.set(true);
        let outcome = starter(scope);
        self.library_starting.set(false);
        outcome
    }

    /// The module host of the engine.
    pub(crate) fn module_host(self: &Rc<LoaderState>) -> Rc<dyn ModuleHost> {
        Rc::new(NodeModuleHost {
            state: self.clone(),
        })
    }

    /// Calls the method of the object with the arguments.
    fn call(&self, scope: &mut dyn Scope, name: &str, arguments: &[Value]) -> JsResult<Value> {
        let handle = self
            .object
            .get()
            .ok_or_else(|| Thrown::error("the module loader is not installed"))?;
        let object = scope
            .persistent_get(handle)
            .ok_or_else(|| Thrown::error("the module loader was released"))?;
        let function = scope.get_named(object, name)?;
        scope.call(function, object, arguments)
    }

    /// Runs the `-r` preloads in order, each resolved from the working
    /// directory.
    pub(crate) fn preload(&self, scope: &mut dyn Scope, request: &str) -> JsResult<()> {
        let value = scope.string(request)?;
        self.call(scope, "preload", &[value])?;
        Ok(())
    }

    /// Defines `require`, `module`, `exports`, `__filename` and `__dirname` as
    /// globals for `-e` and `-p`.
    pub(crate) fn prepare_eval(&self, scope: &mut dyn Scope, name: &str) -> JsResult<()> {
        let value = scope.string(name)?;
        self.call(scope, "prepareEval", &[value])?;
        Ok(())
    }

    /// Starts the main script. A CommonJS entry runs to its end and gives
    /// `None`; an ES module entry gives the promise of its evaluation.
    ///
    /// As `path.resolve(main)` of Node.js, the script is a path relative to
    /// the working directory even without `./`: `node app.mjs` runs the file
    /// `app.mjs`, not a package of `node_modules`.
    pub(crate) fn run_main(&self, scope: &mut dyn Scope, script: &str) -> JsResult<Option<Value>> {
        let absolute = std::path::absolute(script).map_or_else(
            |_| script.to_owned(),
            |path| path.to_string_lossy().into_owned(),
        );
        let path = match self.resolver.cjs_resolve_main(&absolute) {
            Ok(CjsResolution::File(path)) => path,
            Ok(CjsResolution::Builtin(id)) => {
                return Err(Thrown::error_with_code(
                    "MODULE_NOT_FOUND",
                    format!("Cannot find module '{id}'"),
                ));
            }
            Err(error) => return Err(resolve_thrown(&error)),
        };
        let format = self
            .resolver
            .cjs_file_format(&path)
            .map_err(|error| resolve_thrown(&error))?;
        let as_module = match format {
            FileFormat::Known(ModuleFormat::Module) => true,
            FileFormat::NeedsDetection => {
                let text = read_text(&path).map_err(|error| read_failure(&path, &error))?;
                self.detects_module(scope, &text, &path)
            }
            _ => false,
        };
        if as_module {
            let text = read_text(&path).map_err(|error| read_failure(&path, &error))?;
            let url = self.url_of_path(&path)?;
            let promise = scope.eval_module(&prepare_text(&text), &url)?;
            return Ok(Some(promise));
        }
        let value = scope.string(&path)?;
        self.call(scope, "runMain", &[value])?;
        Ok(None)
    }

    /// Imports `specifier` as `--import` does, relative to the working
    /// directory, and returns the promise of the namespace.
    pub(crate) fn import_from_cwd(
        &self,
        scope: &mut dyn Scope,
        specifier: &str,
    ) -> JsResult<Value> {
        let referrer = self.url_of_path(&format!("{}{}", self.cwd_directory(), "[import]"))?;
        scope.import_module(specifier, &referrer, &ImportAttributes::default())
    }

    /// The `file:` URL that names the code of `-e` or of the standard input in
    /// the working directory, the referrer of its imports.
    pub(crate) fn eval_url(&self, name: &str) -> String {
        self.url_of_path(&format!("{}{name}", self.cwd_directory()))
            .unwrap_or_else(|_| format!("file:///{name}"))
    }

    /// Returns the working directory with a trailing separator.
    fn cwd_directory(&self) -> String {
        let separator = self.resolver.style().separator();
        if self.cwd.ends_with(separator) {
            self.cwd.clone()
        } else {
            format!("{}{separator}", self.cwd)
        }
    }

    /// Converts the path into a URL.
    fn url_of_path(&self, path: &str) -> JsResult<String> {
        self.resolver
            .path_to_url(path)
            .map(|url| url.to_string())
            .map_err(|error| resolve_thrown(&error))
    }

    /// `true` when the text only parses as an ES module: it fails as the body
    /// of the CommonJS wrapper and parses as a module.
    fn detects_module(&self, scope: &mut dyn Scope, text: &str, path: &str) -> bool {
        let prepared = prepare_text(text);
        let options = ScriptOptions::new(path);
        if scope
            .compile_function(&WRAPPER_PARAMETERS, &prepared, &options)
            .is_ok()
        {
            return false;
        }
        scope
            .check_syntax(&prepared, CodeKind::Module, &options)
            .is_ok()
    }

    /// Returns the URL of the referrer.
    fn referrer_url(&self, referrer: &str) -> String {
        if let Ok(parsed) = Url::parse(referrer)
            && parsed.scheme().len() > 1
        {
            return referrer.to_owned();
        }
        let style = self.resolver.style();
        let absolute = if style.is_absolute(referrer) {
            referrer.to_owned()
        } else {
            format!("{}{referrer}", self.cwd_directory())
        };
        self.resolver
            .path_to_url(&absolute)
            .map(|url| url.to_string())
            .unwrap_or_else(|_| referrer.to_owned())
    }

    /// Collects the names of the directory entries up to the depth.
    fn collect_names(
        &self,
        path: &str,
        depth: usize,
        seen: &mut Vec<String>,
        names: &mut Vec<String>,
    ) {
        if depth > MAX_REEXPORT_DEPTH || seen.iter().any(|visited| visited == path) {
            return;
        }
        seen.push(path.to_owned());
        let Ok(text) = read_text(path) else {
            return;
        };
        let analysis = cjs_lexer::analyze(&text);
        for name in analysis.exports {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        for specifier in analysis.reexports {
            let parent = CjsParent::module(path);
            let options = CjsResolveOptions::default();
            if let Ok(CjsResolution::File(target)) =
                self.resolver.cjs_resolve(&specifier, &parent, &options)
                && !target.ends_with(".json")
            {
                self.collect_names(&target, depth + 1, seen, names);
            }
        }
    }
}

/// The module host of the engine for the node personality.
struct NodeModuleHost {
    state: Rc<LoaderState>,
}

impl NodeModuleHost {
    /// Loads the source of a CommonJS module.
    fn load_commonjs(&self, scope: &mut dyn Scope, path: &str) -> Result<ModuleSource, ErrorSpec> {
        let value = scope
            .string(path)
            .map_err(|thrown| failure(scope, thrown))?;
        let exports = self
            .state
            .call(scope, "loadCommonJs", &[value])
            .map_err(|thrown| failure(scope, thrown))?;
        let mut names = Vec::new();
        self.state
            .collect_names(path, 0, &mut Vec::new(), &mut names);
        names.retain(|name| name != "default");
        let carrier = match scope.kind(exports) {
            ValueKind::Object | ValueKind::Function => exports,
            _ => scope
                .new_object()
                .map_err(|thrown| failure(scope, thrown))?,
        };
        Ok(ModuleSource::Synthetic(SyntheticModule {
            export_names: names,
            exports: carrier,
            default_value: Some(exports),
        }))
    }

    /// Loads the source of a built-in module.
    fn load_builtin(&self, scope: &mut dyn Scope, id: &str) -> Result<ModuleSource, ErrorSpec> {
        let value = scope.string(id).map_err(|thrown| failure(scope, thrown))?;
        let exports = self
            .state
            .call(scope, "requireBuiltin", &[value])
            .map_err(|thrown| failure(scope, thrown))?;
        let listed = self
            .state
            .call(scope, "exportNames", &[exports])
            .map_err(|thrown| failure(scope, thrown))?;
        let length = scope
            .array_length(listed)
            .map_err(|thrown| failure(scope, thrown))?;
        let mut names = Vec::new();
        for index in 0..length {
            let item = scope
                .get(listed, PropertyKey::Index(index))
                .map_err(|thrown| failure(scope, thrown))?;
            if let Some(name) = scope.as_string(item)
                && name != "default"
            {
                names.push(name);
            }
        }
        let carrier = match scope.kind(exports) {
            ValueKind::Object | ValueKind::Function => exports,
            _ => scope
                .new_object()
                .map_err(|thrown| failure(scope, thrown))?,
        };
        Ok(ModuleSource::Synthetic(SyntheticModule {
            export_names: names,
            exports: carrier,
            default_value: Some(exports),
        }))
    }

    /// Loads the source of a JSON module.
    fn load_json(
        &self,
        scope: &mut dyn Scope,
        path: &str,
        url: &str,
        attributes: &ImportAttributes,
    ) -> Result<ModuleSource, ErrorSpec> {
        if attributes.get("type") != Some("json") {
            return Err(ErrorSpec::type_error(format!(
                "Module \"{url}\" needs an import attribute of \"type: json\""
            ))
            .with_code("ERR_IMPORT_ATTRIBUTE_MISSING"));
        }
        let text = read_text(path).map_err(|error| read_spec(path, &error))?;
        let parsed = scope
            .json_parse(text.strip_prefix('\u{feff}').unwrap_or(&text))
            .map_err(|thrown| failure(scope, thrown))?;
        let exports = scope
            .new_object()
            .map_err(|thrown| failure(scope, thrown))?;
        Ok(ModuleSource::Synthetic(SyntheticModule {
            export_names: Vec::new(),
            exports,
            default_value: Some(parsed),
        }))
    }

    /// Loads the source of the module at the file URL.
    fn load_file(
        &self,
        scope: &mut dyn Scope,
        parsed: &Url,
        url: &str,
        attributes: &ImportAttributes,
    ) -> Result<ModuleSource, ErrorSpec> {
        let resolver = &self.state.resolver;
        let path = resolver
            .url_to_path(parsed)
            .map_err(|error| resolve_spec(&error))?;
        let format = resolver
            .file_format(parsed, false)
            .map_err(|error| resolve_spec(&error))?;
        let known = match format {
            FileFormat::Known(known) => known,
            FileFormat::Unknown => {
                return Err(unsupported_format(&path, "has no module format"));
            }
            FileFormat::NeedsDetection => {
                let text = read_text(&path).map_err(|error| read_spec(&path, &error))?;
                if self.state.detects_module(scope, &text, &path) {
                    return Ok(ModuleSource::Text(prepare_text(&text)));
                }
                return self.load_commonjs(scope, &path);
            }
        };
        match known {
            ModuleFormat::Module => {
                let text = read_text(&path).map_err(|error| read_spec(&path, &error))?;
                Ok(ModuleSource::Text(prepare_text(&text)))
            }
            ModuleFormat::CommonJs => self.load_commonjs(scope, &path),
            ModuleFormat::Json => self.load_json(scope, &path, url, attributes),
            ModuleFormat::Wasm | ModuleFormat::Addon => Err(unsupported_format(
                &path,
                "is a WebAssembly or native addon module, which this build does not load",
            )),
            ModuleFormat::ModuleTypeScript | ModuleFormat::CommonJsTypeScript => {
                Err(unsupported_format(
                    &path,
                    "is a TypeScript module, which needs the package nurt-node-typescript",
                ))
            }
            ModuleFormat::Builtin => Err(unsupported_format(&path, "names a built-in module")),
        }
    }
}

impl ModuleHost for NodeModuleHost {
    /// Resolves the specifier against the referrer.
    fn resolve(
        &self,
        scope: &mut dyn Scope,
        specifier: &str,
        referrer: &str,
        _attributes: &ImportAttributes,
    ) -> Result<String, ErrorSpec> {
        if let Some(registry) = ModuleRegistry::from_scope(scope) {
            if let Some(record) = registry.get(referrer)
                && let Some(url) = record.link_for(specifier)
            {
                return Ok(url);
            }
            if registry.get(specifier).is_some() {
                return Ok(specifier.to_owned());
            }
        }
        let parent = self.state.referrer_url(referrer);
        self.state
            .resolver
            .esm_resolve(specifier, Some(&parent))
            .map(|resolution| resolution.url.to_string())
            .map_err(|error| resolve_spec(&error))
    }

    /// Loads the module at the URL.
    fn load(
        &self,
        scope: &mut dyn Scope,
        url: &str,
        attributes: &ImportAttributes,
    ) -> Result<ModuleSource, ErrorSpec> {
        if let Some(registry) = ModuleRegistry::from_scope(scope)
            && let Some(record) = registry.get(url)
        {
            if let Some(text) = record.source_text() {
                return Ok(ModuleSource::Text(text.to_owned()));
            }
            if let Some(module) = record
                .synthetic(scope)
                .map_err(|thrown| failure(scope, thrown))?
            {
                return Ok(ModuleSource::Synthetic(module));
            }
        }
        let parsed = Url::parse(url).map_err(|_| {
            ErrorSpec::type_error(format!("Invalid module URL '{url}'"))
                .with_code("ERR_INVALID_URL")
        })?;
        match parsed.scheme() {
            "node" => self.load_builtin(scope, parsed.path()),
            "file" => self.load_file(scope, &parsed, url, attributes),
            other => Err(ErrorSpec::error(format!(
                "Only URLs with a scheme in: file and node are supported by the default ESM loader. Received protocol '{other}:'"
            ))
            .with_code("ERR_UNSUPPORTED_ESM_URL_SCHEME")),
        }
    }

    /// Initialises the metadata of the module.
    fn init_meta(&self, scope: &mut dyn Scope, url: &str, meta: Value) -> JsResult<()> {
        if let (Some(registry), Some(callbacks)) = (
            ModuleRegistry::from_scope(scope),
            ModuleCallbacks::from_scope(scope),
        ) && let Some(record) = registry.get(url)
            && let (Some(callback), Some(object)) = (
                callbacks.initialize_import_meta(scope),
                record.object(scope),
            )
        {
            let symbol = record
                .host_defined(scope)
                .unwrap_or_else(|| scope.undefined());
            let receiver = scope.undefined();
            scope.call(callback, receiver, &[symbol, meta, object])?;
            return Ok(());
        }
        scope.set_string(meta, "url", url)?;
        if let Ok(parsed) = Url::parse(url)
            && parsed.scheme() == "file"
            && let Ok(path) = self.state.resolver.url_to_path(&parsed)
        {
            let style = self.state.resolver.style();
            scope.set_string(meta, "dirname", &style.dirname(&path))?;
            scope.set_string(meta, "filename", &path)?;
        }
        let resolver = self.state.resolver.clone();
        let base = url.to_owned();
        scope.set_method(meta, "resolve", 1, move |scope, call| {
            let value = call.arg(scope, 0);
            let Some(specifier) = scope.as_string(value) else {
                return Err(errors::invalid_arg_type(
                    scope,
                    "specifier",
                    &["string"],
                    value,
                ));
            };
            match resolver.esm_resolve(&specifier, Some(&base)) {
                Ok(resolution) => scope.string(resolution.url.as_str()),
                Err(error) => Err(resolve_thrown(&error)),
            }
        })
    }
}

/// Converts the resolution error into an error specification.
fn resolve_spec(error: &ResolveError) -> ErrorSpec {
    let mut spec = match error.kind {
        ResolveErrorKind::TypeError => ErrorSpec::type_error(error.message.clone()),
        ResolveErrorKind::Error => ErrorSpec::error(error.message.clone()),
    }
    .with_code(error.code.as_str());
    if let Some(path) = &error.path {
        spec = spec.with_property("path", path.clone());
    }
    if let Some(url) = &error.url {
        spec = spec.with_property("url", url.clone());
    }
    if let Some(input) = &error.input {
        spec = spec.with_property("input", input.clone());
    }
    spec
}

/// Converts the resolution error into a thrown error.
fn resolve_thrown(error: &ResolveError) -> Thrown {
    Thrown::Error(resolve_spec(error))
}

/// Creates the error of a module format that is not supported.
fn unsupported_format(path: &str, reason: &str) -> ErrorSpec {
    ErrorSpec::type_error(format!("The module '{path}' {reason}"))
        .with_code("ERR_UNKNOWN_FILE_EXTENSION")
}

/// Converts the thrown value into an error specification.
fn failure(scope: &mut dyn Scope, thrown: Thrown) -> ErrorSpec {
    match thrown {
        Thrown::Error(spec) => spec,
        Thrown::Value(value) => {
            let description = scope.describe_exception(value);
            let mut spec = ErrorSpec::error(description.message);
            if let Some(code) = description.code {
                spec = spec.with_code(code);
            }
            if let Some(stack) = description.stack {
                spec = spec.with_property("stack", stack);
            }
            spec
        }
        Thrown::Terminated(_) => ErrorSpec::error("the script was terminated"),
    }
}

/// Returns the error code of the read failure.
fn read_code(error: &std::io::Error) -> &'static str {
    match error.kind() {
        std::io::ErrorKind::NotFound => "ENOENT",
        std::io::ErrorKind::PermissionDenied => "EACCES",
        _ => "EIO",
    }
}

/// Creates the error specification of a file that cannot be read.
fn read_spec(path: &str, error: &std::io::Error) -> ErrorSpec {
    ErrorSpec::error(format!(
        "{}: cannot read '{path}': {error}",
        read_code(error)
    ))
    .with_code(read_code(error))
}

/// Creates the thrown error of a file that cannot be read.
fn read_failure(path: &str, error: &std::io::Error) -> Thrown {
    Thrown::Error(read_spec(path, error))
}

/// Reads the file as text.
fn read_text(path: &str) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Removes the byte order mark and turns a `#!` line into a comment.
pub(crate) fn prepare_text(text: &str) -> String {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match text.strip_prefix("#!") {
        Some(rest) => format!("//{rest}"),
        None => text.to_owned(),
    }
}

/// Returns the text argument of the call at the index.
fn text_arg(
    scope: &mut dyn Scope,
    call: &nurt_js::CallInfo<'_>,
    index: usize,
    name: &str,
) -> JsResult<String> {
    let value = call.arg(scope, index);
    scope
        .as_string(value)
        .ok_or_else(|| errors::invalid_arg_type(scope, name, &["string"], value))
}

/// Converts the JavaScript array into a list of strings.
fn string_list(scope: &mut dyn Scope, value: Value) -> JsResult<Vec<String>> {
    if !scope.is_array(value) {
        return Ok(Vec::new());
    }
    let length = scope.array_length(value)?;
    let mut items = Vec::with_capacity(length as usize);
    for index in 0..length {
        let item = scope.get(value, PropertyKey::Index(index))?;
        if let Some(text) = scope.as_string(item) {
            items.push(text);
        }
    }
    Ok(items)
}

/// Converts the list of strings into a JavaScript array.
fn string_array(scope: &mut dyn Scope, items: &[String]) -> JsResult<Value> {
    let mut values = Vec::with_capacity(items.len());
    for item in items {
        values.push(scope.string(item)?);
    }
    scope.new_array_from(&values)
}

/// Returns the name of the file format.
fn format_name(format: FileFormat) -> &'static str {
    match format {
        FileFormat::Known(ModuleFormat::Module) => "module",
        FileFormat::Known(ModuleFormat::Json) => "json",
        FileFormat::Known(ModuleFormat::Addon) => "addon",
        FileFormat::Known(ModuleFormat::ModuleTypeScript | ModuleFormat::CommonJsTypeScript) => {
            "typescript"
        }
        FileFormat::Known(ModuleFormat::Wasm | ModuleFormat::Builtin) => "unknown",
        FileFormat::Known(ModuleFormat::CommonJs) | FileFormat::Unknown => "commonjs",
        FileFormat::NeedsDetection => "detect",
    }
}

/// Converts the outcome of a resolution into a JavaScript object.
fn resolution_object(
    scope: &mut dyn Scope,
    outcome: Result<CjsResolution, ResolveError>,
) -> JsResult<Value> {
    let object = scope.new_object()?;
    match outcome {
        Ok(CjsResolution::Builtin(id)) => {
            scope.set_string(object, "kind", "builtin")?;
            scope.set_string(object, "value", &id)?;
        }
        Ok(CjsResolution::File(path)) => {
            scope.set_string(object, "kind", "file")?;
            scope.set_string(object, "value", &path)?;
        }
        Err(error) => {
            scope.set_string(object, "kind", "error")?;
            scope.set_string(object, "code", error.code.as_str())?;
            scope.set_string(object, "errorKind", error.kind.name())?;
            scope.set_string(object, "message", &error.message)?;
            if let Some(path) = &error.path {
                scope.set_string(object, "path", path)?;
            }
            if let Some(url) = &error.url {
                scope.set_string(object, "url", url)?;
            }
            if let Some(request_path) = &error.request_path {
                scope.set_string(object, "requestPath", request_path)?;
            }
            let stack = string_array(scope, &error.require_stack)?;
            scope.set_named(object, "requireStack", stack)?;
        }
    }
    Ok(object)
}

/// Loads the ES module at the path for a call of require.
fn require_esm(scope: &mut dyn Scope, resolver: &Resolver, path: &str) -> JsResult<Value> {
    let text = read_text(path).map_err(|error| read_failure(path, &error))?;
    let url = resolver
        .path_to_url(path)
        .map_err(|error| resolve_thrown(&error))?
        .to_string();
    let promise = scope.eval_module(&prepare_text(&text), &url)?;
    match scope.promise_state(promise) {
        Some(PromiseState::Fulfilled) => module_wrap::required_facade(scope, &url),
        Some(PromiseState::Rejected) => {
            scope.promise_mark_handled(promise)?;
            let reason = scope
                .promise_result(promise)
                .unwrap_or_else(|| scope.undefined());
            Err(Thrown::Value(reason))
        }
        _ => Err(Thrown::error_with_code(
            "ERR_REQUIRE_ASYNC_MODULE",
            "require() cannot be used on an ESM graph with top-level await. Use import() instead.",
        )),
    }
}

/// Installs the native functions of resolution.
fn install_resolution_natives(
    scope: &mut dyn Scope,
    state: &Rc<LoaderState>,
    native: Value,
) -> JsResult<()> {
    let resolver = state.resolver.clone();
    scope.set_method(native, "cjsResolve", 6, move |scope, call| {
        let request = text_arg(scope, call, 0, "request")?;
        let parent_value = call.arg(scope, 1);
        let stack_value = call.arg(scope, 2);
        let main_value = call.arg(scope, 3);
        let paths_value = call.arg(scope, 4);
        let resolve_value = call.arg(scope, 5);
        let parent = CjsParent {
            filename: scope.as_string(parent_value),
            paths: None,
            require_stack: string_list(scope, stack_value)?,
        };
        let options = CjsResolveOptions {
            is_main: scope.to_boolean(main_value),
            paths: scope
                .is_array(paths_value)
                .then(|| string_list(scope, paths_value))
                .transpose()?,
            conditions: None,
            for_require_resolve: scope.to_boolean(resolve_value),
        };
        let outcome = resolver.cjs_resolve(&request, &parent, &options);
        resolution_object(scope, outcome)
    })?;
    let resolver = state.resolver.clone();
    scope.set_method(native, "nodeModulePaths", 1, move |scope, call| {
        let from = text_arg(scope, call, 0, "from")?;
        let paths = resolver.node_module_paths(&from);
        string_array(scope, &paths)
    })?;
    let resolver = state.resolver.clone();
    let cwd = state.cwd.clone();
    scope.set_method(native, "lookupPaths", 2, move |scope, call| {
        let request = text_arg(scope, call, 0, "request")?;
        if resolver.builtins().is_builtin(&request) {
            return Ok(scope.null());
        }
        let parent_value = call.arg(scope, 1);
        let style = resolver.style();
        let directory = scope
            .as_string(parent_value)
            .map_or_else(|| cwd.clone(), |file| style.dirname(&file));
        let relative = request == "."
            || request == ".."
            || request.starts_with("./")
            || request.starts_with("../");
        let paths = if relative {
            vec![directory]
        } else {
            let mut list = resolver.node_module_paths(&directory);
            list.extend(resolver.global_paths().iter().cloned());
            list
        };
        string_array(scope, &paths)
    })?;
    let resolver = state.resolver.clone();
    scope.set_method(native, "isBuiltin", 1, move |scope, call| {
        let name = text_arg(scope, call, 0, "name")?;
        Ok(scope.boolean(resolver.builtins().is_builtin(&name)))
    })?;
    let resolver = state.resolver.clone();
    scope.set_method(native, "builtinIds", 0, move |scope, _call| {
        let ids = resolver.builtins().all_module_ids();
        string_array(scope, &ids)
    })?;
    let resolver = state.resolver.clone();
    scope.set_method(native, "fileFormat", 1, move |scope, call| {
        let path = text_arg(scope, call, 0, "path")?;
        let format = resolver
            .cjs_file_format(&path)
            .map_err(|error| resolve_thrown(&error))?;
        scope.string(format_name(format))
    })?;
    let resolver = state.resolver.clone();
    scope.set_method(native, "fileUrlToPath", 1, move |scope, call| {
        let text = text_arg(scope, call, 0, "url")?;
        let parsed = Url::parse(&text).map_err(|_| {
            Thrown::type_error_with_code("ERR_INVALID_URL", format!("Invalid URL: {text}"))
        })?;
        let path = resolver
            .url_to_path(&parsed)
            .map_err(|error| resolve_thrown(&error))?;
        scope.string(&path)
    })
}

/// Installs the native functions of paths.
fn install_path_natives(
    scope: &mut dyn Scope,
    state: &Rc<LoaderState>,
    native: Value,
) -> JsResult<()> {
    let style = state.resolver.style();
    scope.set_method(native, "dirname", 1, move |scope, call| {
        let path = text_arg(scope, call, 0, "path")?;
        scope.string(&style.dirname(&path))
    })?;
    scope.set_method(native, "basename", 1, move |scope, call| {
        let path = text_arg(scope, call, 0, "path")?;
        scope.string(style.basename(&path))
    })?;
    scope.set_method(native, "extname", 1, move |scope, call| {
        let path = text_arg(scope, call, 0, "path")?;
        scope.string(style.extname(&path))
    })?;
    let cwd = state.cwd.clone();
    scope.set_method(native, "cwd", 0, move |scope, _call| scope.string(&cwd))?;
    let directory = state.cwd_directory();
    scope.set_method(native, "cwdDirectory", 0, move |scope, _call| {
        scope.string(&directory)
    })
}

/// Installs the native functions of module sources.
fn install_source_natives(
    scope: &mut dyn Scope,
    state: &Rc<LoaderState>,
    native: Value,
) -> JsResult<()> {
    scope.set_method(native, "readFile", 1, |scope, call| {
        let path = text_arg(scope, call, 0, "path")?;
        let text = read_text(&path).map_err(|error| read_failure(&path, &error))?;
        scope.string(&text)
    })?;
    scope.set_method(native, "compile", 2, |scope, call| {
        let filename = text_arg(scope, call, 0, "filename")?;
        let source = text_arg(scope, call, 1, "source")?;
        let body = prepare_text(&source);
        scope.compile_function(&WRAPPER_PARAMETERS, &body, &ScriptOptions::new(filename))
    })?;
    scope.set_method(native, "isModuleSyntax", 2, |scope, call| {
        let source = text_arg(scope, call, 0, "source")?;
        let filename = text_arg(scope, call, 1, "filename")?;
        let ok = scope
            .check_syntax(
                &prepare_text(&source),
                CodeKind::Module,
                &ScriptOptions::new(filename),
            )
            .is_ok();
        Ok(scope.boolean(ok))
    })?;
    let resolver = state.resolver.clone();
    scope.set_method(native, "requireEsm", 1, move |scope, call| {
        let path = text_arg(scope, call, 0, "path")?;
        require_esm(scope, &resolver, &path)
    })?;
    let library = state.clone();
    scope.set_method(native, "requireBuiltin", 1, move |scope, call| {
        let id = text_arg(scope, call, 0, "id")?;
        library.ensure_library(scope)?;
        let Some((_, require)) = builtins::internal_loaders(scope) else {
            return Ok(scope.undefined());
        };
        let receiver = scope.undefined();
        let value = scope.string(&id)?;
        scope.call(require, receiver, &[value])
    })
}

/// Gives `loaders.js` its natives, evaluates it and keeps the loader object.
/// The `process` object and `console` have to exist already.
pub(crate) fn install(scope: &mut dyn Scope, state: &Rc<LoaderState>) -> JsResult<()> {
    let native = scope.new_object()?;
    install_resolution_natives(scope, state, native)?;
    install_path_natives(scope, state, native)?;
    install_source_natives(scope, state, native)?;
    let global = scope.global();
    let process = scope.get_named(global, "process")?;
    let console = scope.get_named(global, "console")?;
    let options = ScriptOptions::new("node:internal/bootstrap/loaders");
    let factory = scope.eval_script(LOADERS_SOURCE, &options)?;
    let receiver = scope.undefined();
    let loader = scope.call(factory, receiver, &[native, process, console])?;
    state.object.set(Some(scope.persist(loader, 1)?));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::prepare_text;

    /// Covers the case: prepare text removes the byte order mark.
    #[test]
    fn prepare_text_removes_the_byte_order_mark() {
        assert_eq!(prepare_text("\u{feff}let a = 1;"), "let a = 1;");
    }

    /// Covers the case: prepare text turns a shebang into a comment.
    #[test]
    fn prepare_text_turns_a_shebang_into_a_comment() {
        assert_eq!(
            prepare_text("#!/usr/bin/env node\nlet a;"),
            "///usr/bin/env node\nlet a;"
        );
    }

    /// Covers the case: prepare text keeps other text.
    #[test]
    fn prepare_text_keeps_other_text() {
        assert_eq!(prepare_text("'use strict';"), "'use strict';");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
