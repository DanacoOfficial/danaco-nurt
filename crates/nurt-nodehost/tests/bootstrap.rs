// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-nodehost/tests/bootstrap.rs
// Responsibility:   Bootstrap stages that need no binding beyond builtins: per-context scripts, process object, process.env, loaders.
// Dependencies:     nurt_js, nurt_node_bindings, nurt_nodehost
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Bootstrap stages that need no binding beyond `builtins`: the per-context
//! scripts, the `process` object, `process.env`, the loader functions and the
//! compilation of every module of the library. The stages from `realm.js` on
//! need the bindings that `bootstrap::REQUIRED_BINDINGS` lists and are tested
//! when those exist.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_js::{
    JsResult, KeyFilter, PropertyKey, Runtime, RuntimeOptions, Scope, ScopeExt, ScriptOptions,
    Thrown, ValueKind,
};
use nurt_node_bindings::bindings::builtins;
use nurt_node_bindings::{NodeFlags, ProcessConfig};
use nurt_nodehost::bootstrap::{
    self, ExitState, LTS_CODENAME, REQUIRED_BINDINGS, create_env_proxy, create_process_object,
    read_exit_state,
};

fn runtime() -> Runtime {
    Runtime::with_engine(nurt_js::default_engine(), &RuntimeOptions::default()).unwrap()
}

/// Runs `callback` in a fresh context and returns its result.
fn run<R>(callback: impl FnOnce(&mut dyn Scope) -> JsResult<R>) -> R {
    let runtime = runtime();
    let context = runtime.new_context().unwrap();
    context.run(callback).unwrap()
}

/// Evaluates a script and returns the string conversion of its value.
fn eval_text(scope: &mut dyn Scope, source: &str) -> JsResult<String> {
    let value = scope.eval_script(source, &ScriptOptions::new("bootstrap-test.js"))?;
    scope.to_rust_string(value)
}

fn config() -> ProcessConfig {
    ProcessConfig {
        argv: vec!["node".to_owned()],
        exec_argv: Vec::new(),
        exec_path: "/usr/local/bin/node".to_owned(),
        argv0: "node".to_owned(),
        title: "node".to_owned(),
        version: "v26.14.0".to_owned(),
        versions: vec![
            ("node".to_owned(), "26.14.0".to_owned()),
            ("nurt".to_owned(), "0.1.6".to_owned()),
            ("modules".to_owned(), "147".to_owned()),
        ],
        release_name: "node".to_owned(),
        flags: NodeFlags::default(),
    }
}

fn variables(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn engine_reads_the_embedded_bytecode() {
    let runtime = runtime();
    bootstrap::check_engine(&runtime.info()).unwrap();
}

#[test]
fn per_context_scripts_fill_primordials_and_exports() {
    run(|scope| {
        let context = builtins::initialize_per_context(scope)?;
        let primordials = scope.persistent_get(context.primordials).unwrap();
        for name in [
            "uncurryThis",
            "ArrayPrototypePush",
            "ObjectKeys",
            "SafeMap",
            "SafeSet",
        ] {
            let value = scope.get_named(primordials, name)?;
            assert!(
                scope.is_callable(value),
                "primordials.{name} is not a function"
            );
        }
        let prototype = scope.get_prototype(primordials)?;
        assert_eq!(scope.kind(prototype), ValueKind::Null);

        let exception = builtins::per_context_export(scope, "DOMException")?;
        assert!(scope.is_constructor(exception));
        let message = scope.string("stopped")?;
        let name = scope.string("AbortError")?;
        let error = scope.construct(exception, &[message, name])?;
        let value = scope.get_named(error, "name")?;
        assert_eq!(scope.as_string(value).as_deref(), Some("AbortError"));
        let code = scope.get_named(error, "code")?;
        assert_eq!(scope.as_number(code), Some(20.0));

        let emit = builtins::per_context_export(scope, "emitMessage")?;
        assert!(scope.is_callable(emit));
        Ok(())
    });
}

#[test]
fn per_context_scripts_run_once() {
    run(|scope| {
        builtins::initialize_per_context(scope)?;
        assert!(builtins::initialize_per_context(scope).is_err());
        Ok(())
    });
}

#[test]
fn symbol_tables_are_shared_and_complete() {
    run(|scope| {
        let first = builtins::private_symbols(scope)?;
        let second = builtins::private_symbols(scope)?;
        assert!(scope.strict_equals(first, second));
        for (name, description) in builtins::PRIVATE_SYMBOLS {
            let symbol = scope.get_named(first, name)?;
            assert_eq!(scope.kind(symbol), ValueKind::Symbol, "{name}");
            assert_eq!(
                scope.symbol_description(symbol),
                Some(Some(description.to_owned()))
            );
        }
        let isolate = builtins::per_isolate_symbols(scope)?;
        for (name, description) in builtins::PER_ISOLATE_SYMBOLS {
            let symbol = scope.get_named(isolate, description)?;
            assert_eq!(scope.kind(symbol), ValueKind::Symbol, "{name}");
            assert_eq!(
                scope.symbol_description(symbol),
                Some(Some(description.to_owned()))
            );
        }
        let keys = scope.own_keys(isolate, KeyFilter::OWN_ENUMERABLE_STRINGS)?;
        assert_eq!(keys.len(), builtins::PER_ISOLATE_SYMBOLS.len());
        Ok(())
    });
}

#[test]
fn builtins_binding_exposes_the_loader() {
    run(|scope| {
        let exports = scope.new_object()?;
        builtins::fill_exports(scope, exports)?;

        let ids = scope.get_named(exports, "builtinIds")?;
        let length = scope.array_length(ids)?;
        assert_eq!(
            usize::try_from(length).unwrap(),
            builtins::library_ids().count()
        );

        let cached = scope.get_named(exports, "hasCachedBuiltins")?;
        let answer = scope.call(cached, exports, &[])?;
        assert_eq!(
            scope.as_bool(answer),
            Some(builtins::library_has_bytecode())
        );

        let config = scope.get_named(exports, "config")?;
        let text = scope.to_rust_string(config)?;
        let parsed = scope.json_parse(&text)?;
        let variables = scope.get_named(parsed, "variables")?;
        let module_version = scope.get_named(variables, "node_module_version")?;
        assert_eq!(scope.as_number(module_version), Some(147.0));

        let categories = scope.get_named(exports, "builtinCategories")?;
        let can = scope.get_named(categories, "canBeRequired")?;
        let cannot = scope.get_named(categories, "cannotBeRequired")?;
        let total = scope.array_length(can)? + scope.array_length(cannot)?;
        assert_eq!(total, length);

        let compile = scope.get_named(exports, "compileFunction")?;
        let id = scope.string("path")?;
        let function = scope.call(compile, exports, &[id])?;
        assert!(scope.is_callable(function));

        let unknown = scope.string("no/such/module")?;
        let code = match scope.call(compile, exports, &[unknown]) {
            Err(Thrown::Value(error)) => {
                let value = scope.get_named(error, "code")?;
                scope.as_string(value)
            }
            Err(Thrown::Error(spec)) => spec.code,
            other => panic!("expected a thrown error, got {other:?}"),
        };
        assert_eq!(code.as_deref(), Some("ERR_MODULE_NOT_FOUND"));
        Ok(())
    });
}

#[test]
fn internal_loaders_are_stored_once_given() {
    run(|scope| {
        assert!(builtins::internal_loaders(scope).is_none());
        let exports = scope.new_object()?;
        builtins::fill_exports(scope, exports)?;
        let set = scope.get_named(exports, "setInternalLoaders")?;

        let binding = scope.function_from("internalBinding", 1, |scope, _| Ok(scope.null()))?;
        let require = scope.function_from("requireBuiltin", 1, |scope, _| Ok(scope.null()))?;
        let not_a_function = scope.number(1.0);
        assert!(
            scope
                .call(set, exports, &[not_a_function, require])
                .is_err()
        );
        assert!(builtins::internal_loaders(scope).is_none());

        scope.call(set, exports, &[binding, require])?;
        let (stored_binding, stored_require) = builtins::internal_loaders(scope).unwrap();
        assert!(scope.strict_equals(stored_binding, binding));
        assert!(scope.strict_equals(stored_require, require));
        Ok(())
    });
}

#[test]
fn every_module_of_the_library_compiles_to_a_function() {
    run(|scope| {
        for id in builtins::library_ids() {
            let function = builtins::compile_builtin(scope, id)?;
            assert!(
                scope.is_callable(function),
                "{id} did not compile to a function"
            );
        }
        Ok(())
    });
}

#[test]
fn process_object_has_the_shape_that_node_creates() {
    run(|scope| {
        let private = builtins::private_symbols(scope)?;
        let object = create_process_object(scope, &config(), private)?;
        let process = object.process;

        let version = scope.get_named(process, "version")?;
        assert_eq!(scope.as_string(version).as_deref(), Some("v26.14.0"));
        let versions = scope.get_named(process, "versions")?;
        let node = scope.get_named(versions, "node")?;
        assert_eq!(scope.as_string(node).as_deref(), Some("26.14.0"));
        let platform = scope.get_named(process, "platform")?;
        assert_eq!(
            scope.as_string(platform).as_deref(),
            Some(nurt_node_bindings::node_platform())
        );
        let arch = scope.get_named(process, "arch")?;
        assert_eq!(
            scope.as_string(arch).as_deref(),
            Some(nurt_node_bindings::node_arch())
        );
        let release = scope.get_named(process, "release")?;
        let name = scope.get_named(release, "name")?;
        assert_eq!(scope.as_string(name).as_deref(), Some("node"));
        let lts = scope.get_named(release, "lts")?;
        assert_eq!(scope.as_string(lts).as_deref(), Some(LTS_CODENAME));

        let prototype = scope.get_prototype(process)?;
        let constructor = scope.get_named(prototype, "constructor")?;
        let class_name = scope.get_named(constructor, "name")?;
        assert_eq!(scope.as_string(class_name).as_deref(), Some("process"));

        let raw_debug = scope.get_named(process, "_rawDebug")?;
        assert!(scope.is_callable(raw_debug));

        let symbol = scope.get_named(private, "exit_info_private_symbol")?;
        let stored = scope.get(process, PropertyKey::Value(symbol))?;
        assert!(scope.strict_equals(stored, object.exit_fields));
        Ok(())
    });
}

#[test]
fn exit_state_follows_the_writes_of_the_scripts() {
    run(|scope| {
        let private = builtins::private_symbols(scope)?;
        let object = create_process_object(scope, &config(), private)?;
        let fields = object.exit_fields;
        let fresh = read_exit_state(scope, fields)?;
        assert_eq!(
            fresh,
            ExitState {
                exiting: false,
                exit_code: None
            }
        );

        let seven = scope.number(7.0);
        let one = scope.number(1.0);
        scope.set(fields, PropertyKey::Index(1), seven)?;
        scope.set(fields, PropertyKey::Index(2), one)?;
        let with_code = read_exit_state(scope, fields)?;
        assert_eq!(
            with_code,
            ExitState {
                exiting: false,
                exit_code: Some(7)
            }
        );

        scope.set(fields, PropertyKey::Index(0), one)?;
        let exiting = read_exit_state(scope, fields)?;
        assert_eq!(
            exiting,
            ExitState {
                exiting: true,
                exit_code: Some(7)
            }
        );
        Ok(())
    });
}

#[test]
fn env_proxy_keeps_names_exact_and_values_strings() {
    run(|scope| {
        let env = create_env_proxy(
            scope,
            &variables(&[("PATH", "/bin"), ("Home", "/h")]),
            false,
        )?;
        let global = scope.global();
        scope.set_named(global, "env", env)?;

        let reads = eval_text(
            scope,
            "[env.PATH, String(env.path), 'PATH' in env, 'path' in env, Object.keys(env).join()].join('|')",
        )?;
        assert_eq!(reads, "/bin|undefined|true|false|PATH,Home");

        let coerced = eval_text(scope, "env.COUNT = 5; typeof env.COUNT + env.COUNT")?;
        assert_eq!(coerced, "string5");

        let removed = eval_text(scope, "delete env.PATH; Object.keys(env).join()")?;
        assert_eq!(removed, "Home,COUNT");

        let inherited = eval_text(scope, "typeof env.hasOwnProperty + ('toString' in env)")?;
        assert_eq!(inherited, "functiontrue");
        Ok(())
    });
}

#[test]
fn env_proxy_rejects_what_node_rejects() {
    run(|scope| {
        let env = create_env_proxy(scope, &variables(&[("A", "1")]), false)?;
        let global = scope.global();
        scope.set_named(global, "env", env)?;

        let descriptor = eval_text(
            scope,
            "try { Object.defineProperty(env, 'X', { get() {} }); 'no error' } catch (error) { error.code }",
        )?;
        assert_eq!(descriptor, "ERR_INVALID_OBJECT_DEFINE_PROPERTY");

        let symbol = eval_text(
            scope,
            "try { env[Symbol('x')] = 1; 'no error' } catch (error) { String(error instanceof TypeError) }",
        )?;
        assert_eq!(symbol, "true");

        let plain = eval_text(
            scope,
            "Object.defineProperty(env, 'Y', { value: 2, writable: true, enumerable: true, configurable: true }); env.Y",
        )?;
        assert_eq!(plain, "2");
        Ok(())
    });
}

#[test]
fn env_proxy_folds_names_where_the_host_asks_for_it() {
    run(|scope| {
        let env = create_env_proxy(scope, &variables(&[("Path", "C:/bin")]), true)?;
        let global = scope.global();
        scope.set_named(global, "env", env)?;

        let reads = eval_text(scope, "[env.PATH, env.path, 'pAtH' in env].join('|')")?;
        assert_eq!(reads, "C:/bin|C:/bin|true");

        let renamed = eval_text(
            scope,
            "env.PATH = 'x'; Object.keys(env).join() + '=' + env.Path",
        )?;
        assert_eq!(renamed, "PATH=x");

        let removed = eval_text(scope, "delete env.path; Object.keys(env).length")?;
        assert_eq!(removed, "0");
        Ok(())
    });
}

#[test]
fn script_ids_follow_the_switches_of_node() {
    assert_eq!(
        bootstrap::thread_script(true),
        "internal/bootstrap/switches/is_main_thread"
    );
    assert_eq!(
        bootstrap::thread_script(false),
        "internal/bootstrap/switches/is_not_main_thread"
    );
    assert_eq!(
        bootstrap::process_state_script(true),
        "internal/bootstrap/switches/does_own_process_state"
    );
    assert_eq!(
        bootstrap::process_state_script(false),
        "internal/bootstrap/switches/does_not_own_process_state"
    );
}

#[test]
fn required_bindings_are_unique_and_the_missing_ones_are_named() {
    let mut names = REQUIRED_BINDINGS.to_vec();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), REQUIRED_BINDINGS.len());

    let missing = bootstrap::missing_bindings();
    for name in &missing {
        assert!(
            REQUIRED_BINDINGS.contains(name),
            "{name} is not a required binding"
        );
    }
    assert!(!missing.contains(&"builtins"));
    assert!(!missing.contains(&"uv"));
}

#[test]
fn scripts_of_the_sequence_need_the_loaders_first() {
    run(|scope| {
        let process = scope.new_object()?;
        assert!(bootstrap::run_script(scope, "internal/bootstrap/node", process).is_err());
        Ok(())
    });
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
