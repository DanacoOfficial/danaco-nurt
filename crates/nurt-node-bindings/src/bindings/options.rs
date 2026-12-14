// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/options.rs
// Responsibility:   The internalBinding('options') binding: the table of command line options and their current values.
// Dependencies:     nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `options` binding.
//!
//! `getOptionValue('--name')` of `lib/internal/options.js` reads one object that
//! this binding builds from the table [`OPTIONS`] and from the command line of
//! the process (`ProcessConfig::exec_argv` and the flags of
//! [`NodeFlags`](crate::environment::NodeFlags)):
//!
//! * an option that is on by default (`--warnings`, `--deprecation`,
//!   `--addons`, `--require-module`, `--strip-types`, ...) appears under its own
//!   name and under its negated name (`--no-deprecation`), as in Node, so
//!   `getOptionValue` works with either spelling;
//! * a list option (`--require`, `--import`, `--conditions`, `--env-file`, ...)
//!   is an array of strings, a string option is a string (empty by default), a
//!   number option is a number;
//! * the command line is read in the forms `--name`, `--no-name`, `--name=value`
//!   and `--name value`, and the short names `-r`, `-e`, `-p`, `-c`, `-i`, `-C`.
//!   An option that is not in the table is ignored here, and the host has
//!   rejected it before the runtime starts.
//!
//! The binding also provides `getCLIOptionsInfo()` (maps of options and
//! aliases), `getOptionsAsFlags()`, `getEmbedderOptions()`,
//! `getEnvOptionsInputType()`, `getNamespaceOptionsInputType()`,
//! `parseNodeOptionsEnvVar(text)`, `envSettings` and `types`.

use nurt_js::{CallInfo, JsResult, Scope, ScopeExt, Value};

use crate::environment::{Environment, ProcessConfig, UnhandledRejections};
use crate::errors;

/// Type and default of an option.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spec {
    /// A switch with its default value.
    Bool(bool),
    /// A string with its default value.
    Text(&'static str),
    /// A number with its default value.
    Number(f64),
    /// A list of strings, empty by default.
    List,
}

/// The options that `lib/` reads, with their types and defaults.
pub const OPTIONS: &[(&str, Spec)] = &[
    ("--abort-on-uncaught-exception", Spec::Bool(false)),
    ("--addons", Spec::Bool(true)),
    ("--allow-addons", Spec::Bool(false)),
    ("--allow-child-process", Spec::Bool(false)),
    ("--allow-fs-read", Spec::List),
    ("--allow-fs-vfs", Spec::Bool(false)),
    ("--allow-fs-write", Spec::List),
    ("--allow-wasi", Spec::Bool(false)),
    ("--allow-worker", Spec::Bool(false)),
    ("--async-context-frame", Spec::Bool(false)),
    ("--bench", Spec::Bool(false)),
    ("--bench-isolation", Spec::Text("process")),
    ("--bench-name-pattern", Spec::List),
    ("--bench-reporter", Spec::List),
    ("--bench-reporter-destination", Spec::List),
    ("--bench-samples", Spec::Number(0.0)),
    ("--bench-warmup", Spec::Number(0.0)),
    ("--build-snapshot", Spec::Bool(false)),
    ("--check", Spec::Bool(false)),
    ("--conditions", Spec::List),
    ("--cpu-prof", Spec::Bool(false)),
    ("--deprecation", Spec::Bool(true)),
    ("--diagnostic-dir", Spec::Text("")),
    ("--disable-warning", Spec::List),
    ("--dns-result-order", Spec::Text("")),
    ("--enable-fips-indicator-events", Spec::Bool(false)),
    ("--enable-source-maps", Spec::Bool(false)),
    ("--entry-url", Spec::Bool(false)),
    ("--env-file", Spec::List),
    ("--env-file-if-exists", Spec::List),
    ("--eval", Spec::Text("")),
    ("--experimental-addon-modules", Spec::Bool(false)),
    ("--experimental-default-type", Spec::Text("")),
    ("--experimental-detect-module", Spec::Bool(true)),
    ("--experimental-dtls", Spec::Bool(false)),
    ("--experimental-eventsource", Spec::Bool(false)),
    ("--experimental-fetch", Spec::Bool(true)),
    ("--experimental-ffi", Spec::Bool(false)),
    ("--experimental-global-customevent", Spec::Bool(true)),
    ("--experimental-global-navigator", Spec::Bool(true)),
    ("--experimental-global-webcrypto", Spec::Bool(true)),
    ("--experimental-import-meta-resolve", Spec::Bool(false)),
    ("--experimental-import-text", Spec::Bool(false)),
    (
        "--experimental-inspector-network-resource",
        Spec::Bool(false),
    ),
    ("--experimental-loader", Spec::List),
    ("--experimental-network-inspection", Spec::Bool(false)),
    ("--experimental-package-map", Spec::Text("")),
    ("--experimental-permission", Spec::Bool(false)),
    ("--experimental-print-required-tla", Spec::Bool(false)),
    ("--experimental-quic", Spec::Bool(false)),
    ("--experimental-repl-await", Spec::Bool(true)),
    ("--experimental-require-module", Spec::Bool(true)),
    ("--experimental-sqlite", Spec::Bool(true)),
    ("--experimental-storage-inspection", Spec::Bool(false)),
    ("--experimental-strip-private-modules", Spec::Bool(false)),
    ("--experimental-stream-iter", Spec::Bool(false)),
    ("--experimental-test-coverage", Spec::Bool(false)),
    ("--experimental-test-module-mocks", Spec::Bool(false)),
    ("--experimental-test-tag-filter", Spec::List),
    ("--experimental-vm-modules", Spec::Bool(false)),
    ("--experimental-wasm-modules", Spec::Bool(false)),
    ("--experimental-web-worker", Spec::Bool(false)),
    ("--experimental-webstorage", Spec::Bool(true)),
    ("--experimental-websocket", Spec::Bool(true)),
    ("--expose-internals", Spec::Bool(false)),
    ("--force-context-aware", Spec::Bool(false)),
    ("--force-fips", Spec::Bool(false)),
    ("--frozen-intrinsics", Spec::Bool(false)),
    ("--global-search-paths", Spec::Bool(true)),
    ("--heapsnapshot-near-heap-limit", Spec::Number(0.0)),
    ("--heapsnapshot-signal", Spec::Text("")),
    ("--icu-data-dir", Spec::Text("")),
    ("--import", Spec::List),
    ("--input-type", Spec::Text("")),
    ("--insecure-http-parser", Spec::Bool(false)),
    ("--inspect-brk", Spec::Bool(false)),
    ("--interactive", Spec::Bool(false)),
    ("--localstorage-file", Spec::Text("")),
    ("--max-http-header-size", Spec::Number(16384.0)),
    ("--network-family-autoselection", Spec::Bool(true)),
    (
        "--network-family-autoselection-attempt-timeout",
        Spec::Number(250.0),
    ),
    ("--node-snapshot", Spec::Bool(false)),
    ("--openssl-config", Spec::Text("")),
    ("--pending-deprecation", Spec::Bool(false)),
    ("--permission", Spec::Bool(false)),
    ("--permission-audit", Spec::Bool(false)),
    ("--preserve-symlinks", Spec::Bool(false)),
    ("--preserve-symlinks-main", Spec::Bool(false)),
    ("--print", Spec::Bool(false)),
    ("--redirect-warnings", Spec::Text("")),
    ("--report-on-signal", Spec::Bool(false)),
    ("--report-signal", Spec::Text("SIGUSR2")),
    ("--require", Spec::List),
    ("--require-module", Spec::Bool(true)),
    ("--secure-heap", Spec::Number(0.0)),
    ("--secure-heap-min", Spec::Number(2.0)),
    ("--stack-trace-limit", Spec::Number(10.0)),
    ("--strip-types", Spec::Bool(true)),
    ("--test", Spec::Bool(false)),
    ("--test-concurrency", Spec::Number(0.0)),
    ("--test-coverage-branches", Spec::Number(0.0)),
    ("--test-coverage-exclude", Spec::List),
    ("--test-coverage-functions", Spec::Number(0.0)),
    ("--test-coverage-include", Spec::List),
    ("--test-coverage-include-all", Spec::Bool(false)),
    ("--test-coverage-lines", Spec::Number(0.0)),
    ("--test-forbid-only", Spec::Bool(false)),
    ("--test-force-exit", Spec::Bool(false)),
    ("--test-global-setup", Spec::Text("")),
    ("--test-isolation", Spec::Text("process")),
    ("--test-name-pattern", Spec::List),
    ("--test-only", Spec::Bool(false)),
    ("--test-random-seed", Spec::Number(0.0)),
    ("--test-randomize", Spec::Bool(false)),
    ("--test-reporter", Spec::List),
    ("--test-reporter-destination", Spec::List),
    ("--test-rerun-failures", Spec::Text("")),
    ("--test-shard", Spec::Text("")),
    ("--test-skip-pattern", Spec::List),
    ("--test-timeout", Spec::Number(0.0)),
    ("--test-update-snapshots", Spec::Bool(false)),
    ("--throw-deprecation", Spec::Bool(false)),
    ("--title", Spec::Text("")),
    ("--tls-cipher-list", Spec::Text(crate::bindings::constants::DEFAULT_CIPHER_LIST)),
    ("--tls-keylog", Spec::Text("")),
    ("--trace-deprecation", Spec::Bool(false)),
    ("--trace-exit", Spec::Bool(false)),
    ("--trace-require-module", Spec::Text("")),
    ("--trace-sigint", Spec::Bool(false)),
    ("--trace-sync-io", Spec::Bool(false)),
    ("--trace-tls", Spec::Bool(false)),
    ("--trace-uncaught", Spec::Bool(false)),
    ("--trace-warnings", Spec::Bool(false)),
    ("--unhandled-rejections", Spec::Text("")),
    ("--use-env-proxy", Spec::Bool(false)),
    ("--use-openssl-ca", Spec::Bool(false)),
    ("--use-system-ca", Spec::Bool(false)),
    ("--verify-base-objects", Spec::Bool(false)),
    ("--vfs-load", Spec::List),
    ("--warnings", Spec::Bool(true)),
    ("--watch", Spec::Bool(false)),
    ("--watch-kill-signal", Spec::Text("SIGTERM")),
    ("--watch-path", Spec::List),
    ("--watch-preserve-output", Spec::Bool(false)),
];

/// Short names and other names, and the option that each stands for.
pub const ALIASES: &[(&str, &str)] = &[
    ("--webstorage", "--experimental-webstorage"),
    ("--no-webstorage", "--no-experimental-webstorage"),
    ("-r", "--require"),
    ("-e", "--eval"),
    ("-p", "--print"),
    ("-c", "--check"),
    ("-i", "--interactive"),
    ("-C", "--conditions"),
];

/// Current value of an option.
#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    /// A switch.
    Bool(bool),
    /// A string.
    Text(String),
    /// A number.
    Number(f64),
    /// A list of strings.
    List(Vec<String>),
}

/// Returns the default setting of the specification.
fn default_setting(spec: Spec) -> Setting {
    match spec {
        Spec::Bool(value) => Setting::Bool(value),
        Spec::Text(value) => Setting::Text(value.to_string()),
        Spec::Number(value) => Setting::Number(value),
        Spec::List => Setting::List(Vec::new()),
    }
}

/// Returns the position of the option with the name.
fn position(name: &str) -> Option<usize> {
    OPTIONS.iter().position(|(candidate, _)| *candidate == name)
}

/// Applies the option to the settings.
fn apply(settings: &mut [Setting], name: &str, value: Option<&str>, negated: bool) {
    let Some(index) = position(name) else {
        return;
    };
    let Some(setting) = settings.get_mut(index) else {
        return;
    };
    match setting {
        Setting::Bool(flag) => *flag = !negated && value.is_none_or(|text| text != "false"),
        Setting::Text(text) => {
            if let Some(value) = value {
                *text = value.to_string();
            }
        }
        Setting::Number(number) => {
            if let Some(parsed) = value.and_then(|text| text.parse::<f64>().ok()) {
                *number = parsed;
            }
        }
        Setting::List(items) => {
            if let Some(value) = value {
                items.push(value.to_string());
            }
        }
    }
}

/// The values of every option for the process described by `config`.
pub fn current_settings(config: &ProcessConfig) -> Vec<Setting> {
    let mut settings: Vec<Setting> = OPTIONS
        .iter()
        .map(|(_, spec)| default_setting(*spec))
        .collect();
    let flags = &config.flags;
    // The default mode reads as the empty text, as in Node.js, where
    // `lib/internal/process/promises.js` maps it to `throw`.
    if flags.unhandled_rejections != UnhandledRejections::Throw {
        apply(
            &mut settings,
            "--unhandled-rejections",
            Some(flags.unhandled_rejections.as_str()),
            false,
        );
    }
    apply(&mut settings, "--warnings", None, flags.no_warnings);
    apply(&mut settings, "--deprecation", None, flags.no_deprecation);
    apply(
        &mut settings,
        "--trace-warnings",
        None,
        !flags.trace_warnings,
    );
    apply(
        &mut settings,
        "--trace-deprecation",
        None,
        !flags.trace_deprecation,
    );
    apply(
        &mut settings,
        "--throw-deprecation",
        None,
        !flags.throw_deprecation,
    );
    apply(
        &mut settings,
        "--enable-source-maps",
        None,
        !flags.enable_source_maps,
    );
    for condition in &flags.conditions {
        apply(&mut settings, "--conditions", Some(condition), false);
    }
    for flag in &flags.experimental {
        let (name, value) = match flag.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (flag.as_str(), None),
        };
        apply(&mut settings, name, value, false);
    }
    read_arguments(&mut settings, &config.exec_argv);
    settings
}

/// Reads the arguments into the settings.
fn read_arguments(settings: &mut [Setting], arguments: &[String]) {
    let mut index = 0;
    while let Some(argument) = arguments.get(index).map(String::as_str) {
        index += 1;
        let (name, inline_value) = match argument.split_once('=') {
            Some((name, value)) if argument.starts_with("--") => (name, Some(value)),
            _ => (argument, None),
        };
        let name = ALIASES
            .iter()
            .find(|(alias, _)| *alias == name)
            .map_or(name, |(_, target)| *target);
        if !name.starts_with("--") {
            continue;
        }
        let (name, negated) = match name.strip_prefix("--no-") {
            Some(rest) if position(&format!("--{rest}")).is_some() => (format!("--{rest}"), true),
            _ => (name.to_string(), false),
        };
        let Some(slot) = position(&name) else {
            continue;
        };
        let takes_value = OPTIONS
            .get(slot)
            .is_some_and(|option| !matches!(option.1, Spec::Bool(_)));
        let value = match inline_value {
            Some(value) => Some(value.to_string()),
            None if takes_value => {
                let next = arguments.get(index).cloned();
                if next.is_some() {
                    index += 1;
                }
                next
            }
            None => None,
        };
        apply(settings, &name, value.as_deref(), negated);
    }
}

/// Splits the text of `NODE_OPTIONS` into arguments. Whitespace separates the
/// arguments; double quotes group, and a backslash inside quotes escapes the
/// next character. `None` reports an unterminated quote.
pub fn split_node_options(text: &str) -> Option<Vec<String>> {
    let mut arguments = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut started = false;
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' if in_quotes => {
                if let Some(next) = characters.next() {
                    current.push(next);
                }
            }
            '"' => {
                in_quotes = !in_quotes;
                started = true;
            }
            ' ' | '\t' | '\n' | '\r' if !in_quotes => {
                if started || !current.is_empty() {
                    arguments.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            other => current.push(other),
        }
    }
    if in_quotes {
        return None;
    }
    if started || !current.is_empty() {
        arguments.push(current);
    }
    Some(arguments)
}

/// Defines the properties of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.set_method(exports, "getCLIOptionsValues", 0, get_values)?;
    scope.set_method(exports, "getCLIOptionsInfo", 0, get_info)?;
    scope.set_method(exports, "getOptionsAsFlags", 0, get_as_flags)?;
    scope.set_method(exports, "getEmbedderOptions", 0, get_embedder_options)?;
    scope.set_method(
        exports,
        "getEnvOptionsInputType",
        0,
        get_env_options_input_type,
    )?;
    scope.set_method(
        exports,
        "getNamespaceOptionsInputType",
        0,
        get_namespace_options_input_type,
    )?;
    scope.set_method(
        exports,
        "parseNodeOptionsEnvVar",
        1,
        parse_node_options_env_var,
    )?;

    let settings = scope.new_object()?;
    scope.set_number(settings, "kAllowedInEnvvar", 0.0)?;
    scope.set_number(settings, "kDisallowedInEnvvar", 1.0)?;
    scope.set_named(exports, "envSettings", settings)?;

    let types = scope.new_object()?;
    for (index, name) in [
        "kNoOp",
        "kV8Option",
        "kBoolean",
        "kInteger",
        "kUInteger",
        "kString",
        "kHostPort",
        "kStringList",
    ]
    .iter()
    .enumerate()
    {
        scope.set_number(types, name, index as f64)?;
    }
    scope.set_named(exports, "types", types)?;
    Ok(())
}

/// Returns the environment of the scope.
fn environment(scope: &mut dyn Scope) -> JsResult<std::rc::Rc<Environment>> {
    Environment::from_scope(scope)
}

/// Returns the value of the setting.
fn setting_value(scope: &mut dyn Scope, setting: &Setting) -> JsResult<Value> {
    match setting {
        Setting::Bool(flag) => Ok(scope.boolean(*flag)),
        Setting::Text(text) => scope.string(text),
        Setting::Number(number) => Ok(scope.number(*number)),
        Setting::List(items) => {
            let mut values = Vec::with_capacity(items.len());
            for item in items {
                values.push(scope.string(item)?);
            }
            scope.new_array_from(&values)
        }
    }
}

/// Returns the values of the options.
fn get_values(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let environment = environment(scope)?;
    let settings = current_settings(environment.config());
    let values = scope.new_object()?;
    for ((name, spec), setting) in OPTIONS.iter().zip(&settings) {
        let handles = scope.handle_scope_open();
        let outcome = (|| -> JsResult<()> {
            let value = setting_value(scope, setting)?;
            scope.set_named(values, name, value)?;
            if let (Spec::Bool(true), Setting::Bool(flag)) = (spec, setting) {
                let negated_name = format!("--no-{}", &name[2..]);
                let negated = scope.boolean(!*flag);
                scope.set_named(values, &negated_name, negated)?;
            }
            Ok(())
        })();
        scope.handle_scope_close(handles);
        outcome?;
    }
    Ok(values)
}

/// Returns the code of the type of the specification.
fn type_code(spec: Spec) -> f64 {
    match spec {
        Spec::Bool(_) => 2.0,
        Spec::Text(_) => 5.0,
        Spec::Number(_) => 3.0,
        Spec::List => 7.0,
    }
}

/// Returns the name of the type of the specification.
fn type_name(spec: Spec) -> &'static str {
    match spec {
        Spec::Bool(_) => "boolean",
        Spec::Text(_) => "string",
        Spec::Number(_) => "number",
        Spec::List => "array",
    }
}

/// Creates a new map.
fn new_map(scope: &mut dyn Scope) -> JsResult<Value> {
    let global = scope.global();
    let constructor = scope.get_named(global, "Map")?;
    scope.construct(constructor, &[])
}

/// Returns the information about the options.
fn get_info(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let options = new_map(scope)?;
    let set = scope.get_named(options, "set")?;
    for (name, spec) in OPTIONS {
        let handles = scope.handle_scope_open();
        let outcome = (|| -> JsResult<()> {
            let key = scope.string(name)?;
            let detail = scope.new_object()?;
            scope.set_string(detail, "helpText", "")?;
            scope.set_number(detail, "envVarSettings", 0.0)?;
            scope.set_number(detail, "type", type_code(*spec))?;
            scope.set_bool(detail, "defaultIsTrue", matches!(spec, Spec::Bool(true)))?;
            scope.call(set, options, &[key, detail])?;
            Ok(())
        })();
        scope.handle_scope_close(handles);
        outcome?;
    }
    let aliases = new_map(scope)?;
    let alias_set = scope.get_named(aliases, "set")?;
    for (alias, target) in ALIASES {
        let key = scope.string(alias)?;
        let target = scope.string(target)?;
        let list = scope.new_array_from(&[target])?;
        scope.call(alias_set, aliases, &[key, list])?;
    }
    let info = scope.new_object()?;
    scope.set_named(info, "options", options)?;
    scope.set_named(info, "aliases", aliases)?;
    Ok(info)
}

/// Returns the options that are passed to the engine as flags.
fn get_as_flags(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let environment = environment(scope)?;
    let mut flags = Vec::new();
    for argument in &environment.config().exec_argv {
        flags.push(scope.string(argument)?);
    }
    scope.new_array_from(&flags)
}

/// Returns the options of the embedder.
fn get_embedder_options(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let options = scope.new_object()?;
    scope.set_bool(options, "shouldNotRegisterESMLoader", false)?;
    scope.set_bool(options, "noGlobalSearchPaths", false)?;
    scope.set_bool(options, "noBrowserGlobals", false)?;
    scope.set_bool(options, "hasEmbedderPreload", false)?;
    Ok(options)
}

/// Returns the input types of the options of the environment.
fn get_env_options_input_type(scope: &mut dyn Scope, _call: &CallInfo<'_>) -> JsResult<Value> {
    let types = scope.new_object()?;
    for (name, spec) in OPTIONS {
        let detail = scope.new_object()?;
        scope.set_string(detail, "type", type_name(*spec))?;
        scope.set_string(detail, "description", "")?;
        scope.set_named(types, name, detail)?;
    }
    Ok(types)
}

/// Returns the input types of the options of the namespace.
fn get_namespace_options_input_type(
    scope: &mut dyn Scope,
    _call: &CallInfo<'_>,
) -> JsResult<Value> {
    new_map(scope)
}

/// Parses the options of the environment variable.
fn parse_node_options_env_var(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let text = call.arg(scope, 0);
    let text = scope.to_rust_string(text)?;
    let Some(arguments) = split_node_options(&text) else {
        return Err(errors::invalid_arg_value(
            "NODE_OPTIONS",
            Some("has an unterminated string"),
            &text,
        ));
    };
    let mut values = Vec::with_capacity(arguments.len());
    for argument in &arguments {
        values.push(scope.string(argument)?);
    }
    scope.new_array_from(&values)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
