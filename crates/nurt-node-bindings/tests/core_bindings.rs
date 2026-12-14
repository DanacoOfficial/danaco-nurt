// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/tests/core_bindings.rs
// Responsibility:   Tests of the bootstrap bindings: constants, options, types, util, async_wrap, icu, blob, messaging, contextify, modules and the small bindings.
// Dependencies:     nurt_js, nurt_node_bindings
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the bindings that the bootstrap of `lib/` reads. Each test starts a
//! runtime, installs an environment, registers the bindings in an object named
//! `bindings` and runs a script that returns a string (JSON text for
//! structures), so the expected values are plain text.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::rc::Rc;

use nurt_js::{JsResult, Runtime, RuntimeOptions, Scope, ScopeExt, ScriptOptions};
use nurt_node_bindings::bindings::builtins;
use nurt_node_bindings::bindings::options::{self, Setting};
use nurt_node_bindings::{
    Environment, EventLoop, LoopConfig, LoopCore, NodeFlags, ProcessConfig, ThreadRole,
    internal_binding,
};

const BINDINGS: [&str; 29] = [
    "async_context_frame",
    "async_wrap",
    "blob",
    "cjs_lexer",
    "config",
    "constants",
    "contextify",
    "credentials",
    "diagnostics_channel",
    "errors",
    "icu",
    "inspector",
    "messaging",
    "mksnapshot",
    "module_wrap",
    "modules",
    "options",
    "performance",
    "permission",
    "profiler",
    "sea",
    "signal_wrap",
    "symbols",
    "task_queue",
    "trace_events",
    "types",
    "util",
    "wasm_web_api",
    "worker",
];

fn config(exec_argv: &[&str]) -> ProcessConfig {
    ProcessConfig {
        argv: vec!["node".to_owned()],
        exec_argv: exec_argv
            .iter()
            .map(|argument| (*argument).to_owned())
            .collect(),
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

/// Runs `source` in a fresh runtime with the bindings in `bindings` and returns
/// the text of its value.
fn evaluate_with(exec_argv: &[&str], source: &str) -> String {
    let runtime =
        Runtime::with_engine(nurt_js::default_engine(), &RuntimeOptions::default()).unwrap();
    let context = runtime.new_context().unwrap();
    context
        .run(|scope: &mut dyn Scope| -> JsResult<String> {
            let event_loop: Rc<dyn LoopCore> =
                Rc::new(EventLoop::new(LoopConfig::default()).unwrap());
            let environment =
                Environment::new(config(exec_argv), event_loop, ThreadRole::Main).install(scope);
            builtins::initialize_per_context(scope)?;
            let holder = scope.new_object()?;
            for name in BINDINGS {
                let exports = internal_binding(scope, &environment, name)?;
                scope.set_named(holder, name, exports)?;
            }
            let global = scope.global();
            scope.set_named(global, "bindings", holder)?;
            let value = scope.eval_script(source, &ScriptOptions::new("core-bindings-test.js"))?;
            scope.to_rust_string(value)
        })
        .unwrap()
}

fn evaluate(source: &str) -> String {
    evaluate_with(&[], source)
}

#[test]
fn every_binding_of_the_package_registers() {
    let text = evaluate(
        "Object.keys(bindings).filter((name) => typeof bindings[name] !== 'object').join(',')",
    );
    assert_eq!(text, "");
}

#[test]
fn types_answer_from_the_internal_class() {
    let text = evaluate(
        "const t = bindings.types; JSON.stringify([t.isDate(new Date(0)), t.isNativeError(new TypeError('x')), \
         t.isPromise(Promise.resolve()), t.isMap(new Map()), t.isSet(new Set()), t.isRegExp(/x/), \
         t.isArrayBuffer(new ArrayBuffer(1)), t.isAnyArrayBuffer(new SharedArrayBuffer(1)), \
         t.isBoxedPrimitive(Object(1n)), t.isGeneratorFunction(function* () {}), \
         t.isAsyncFunction(async () => {}), t.isDate({}), t.isMap(1), t.isProxy(new Proxy({}, {}))])",
    );
    assert_eq!(
        text,
        "[true,true,true,true,true,true,true,true,true,true,true,false,false,true]"
    );
}

#[test]
fn constants_carry_the_values_of_the_platform() {
    let text = evaluate(
        "const c = bindings.constants; JSON.stringify([c.os.signals.SIGINT, c.os.signals.SIGKILL, \
         c.os.errno.ENOENT === undefined, c.fs.O_RDONLY, c.fs.F_OK, c.fs.COPYFILE_EXCL, \
         c.os.priority.PRIORITY_HIGH, c.internal.EXTENSIONLESS_FORMAT_WASM, typeof c.zlib, typeof c.crypto])",
    );
    assert_eq!(text, "[2,9,false,0,0,1,-14,1,\"object\",\"object\"]");
}

#[cfg(unix)]
#[test]
fn constants_of_posix_have_the_numbers_of_the_system() {
    let text = evaluate(
        "const c = bindings.constants; JSON.stringify([c.os.errno.ENOENT, c.os.errno.EACCES, c.os.signals.SIGTERM, \
         c.fs.S_IFMT, c.fs.S_IFDIR])",
    );
    assert_eq!(text, "[2,13,15,61440,16384]");
}

#[test]
fn config_reports_the_build() {
    let text = evaluate(
        "const c = bindings.config; JSON.stringify([c.hasInspector, c.hasIntl, c.hasOpenSSL, c.hasSmallICU, \
         c.noBrowserGlobals, typeof c.getDefaultLocale()])",
    );
    assert_eq!(text, "[false,true,true,false,false,\"string\"]");
}

#[test]
fn credentials_read_the_environment_and_the_temporary_directory() {
    let text = evaluate(
        "const c = bindings.credentials; JSON.stringify([typeof c.safeGetenv('PATH'), \
         c.safeGetenv('NURT_TEST_ABSENT_VARIABLE'), c.getTempDir().length > 0, \
         typeof c.implementsPosixCredentials])",
    );
    assert!(text.starts_with("[\"string\","), "unexpected text: {text}");
    assert!(text.ends_with(",\"boolean\"]"), "unexpected text: {text}");
}

#[cfg(unix)]
#[test]
fn credentials_of_posix_report_the_identity() {
    let text = evaluate(
        "const c = bindings.credentials; JSON.stringify([typeof c.getuid(), typeof c.geteuid(), \
         Array.isArray(c.getgroups()), c.getgid() >= 0])",
    );
    assert_eq!(text, "[\"number\",\"number\",true,true]");
}

#[test]
fn the_options_table_lists_defaults_and_negations() {
    let text = evaluate(
        "const v = bindings.options.getCLIOptionsValues(); JSON.stringify([v['--warnings'], v['--no-warnings'], \
         v['--require'], v['--import'], v['--max-http-header-size'], v['--strip-types'], \
         v['--no-strip-types'], v['--experimental-vm-modules'], v['--unhandled-rejections'], v['--conditions']])",
    );
    assert_eq!(text, "[true,false,[],[],16384,true,false,false,\"\",[]]");
}

#[test]
fn the_options_read_the_command_line() {
    let text = evaluate_with(
        &[
            "--no-warnings",
            "--require",
            "a.js",
            "-r",
            "b.js",
            "--max-http-header-size=1024",
            "--import=c.mjs",
            "--no-strip-types",
            "--experimental-vm-modules",
            "-C",
            "development",
            "--unknown-option",
        ],
        "const v = bindings.options.getCLIOptionsValues(); JSON.stringify([v['--warnings'], v['--no-warnings'], \
         v['--require'], v['--import'], v['--max-http-header-size'], v['--strip-types'], \
         v['--experimental-vm-modules'], v['--conditions']])",
    );
    assert_eq!(
        text,
        "[false,true,[\"a.js\",\"b.js\"],[\"c.mjs\"],1024,false,true,[\"development\"]]"
    );
}

#[test]
fn the_settings_follow_the_flags_of_the_process() {
    let mut process = config(&["--trace-warnings", "--title=custom"]);
    process.flags.no_deprecation = true;
    process.flags.conditions = vec!["node-addons".to_owned()];
    let settings = options::current_settings(&process);
    let find = |name: &str| {
        let index = options::OPTIONS
            .iter()
            .position(|(candidate, _)| *candidate == name)
            .unwrap();
        settings[index].clone()
    };
    assert_eq!(find("--trace-warnings"), Setting::Bool(true));
    assert_eq!(find("--title"), Setting::Text("custom".to_owned()));
    assert_eq!(find("--deprecation"), Setting::Bool(false));
    assert_eq!(
        find("--conditions"),
        Setting::List(vec!["node-addons".to_owned()])
    );
}

#[test]
fn node_options_split_on_whitespace_and_quotes() {
    assert_eq!(
        options::split_node_options("--a \"b c\"  d\t--e=\"f g\""),
        Some(vec![
            "--a".to_owned(),
            "b c".to_owned(),
            "d".to_owned(),
            "--e=f g".to_owned()
        ])
    );
    assert_eq!(options::split_node_options("--a \"b"), None);
    assert_eq!(options::split_node_options(""), Some(Vec::new()));
}

#[test]
fn util_constants_and_inspection_helpers_work() {
    let text = evaluate(
        "const u = bindings.util; const array = [1, 2, 3]; array.extra = 1; class Foo {} \
         JSON.stringify([u.constants.kPending, u.constants.kRejected, u.constants.ONLY_ENUMERABLE, \
         u.getOwnNonIndexProperties(array, 0), u.getOwnNonIndexProperties(array, u.constants.ONLY_ENUMERABLE), \
         u.getPromiseDetails(Promise.resolve(5)), u.getPromiseDetails(new Promise(() => {})), \
         u.getConstructorName(new Foo()), u.previewEntries(new Map([[1, 2]])), u.previewEntries(new Set([7])), \
         u.guessHandleType(-1), u.parseEnv('A=1\\nB=\"two\"'), typeof u.privateSymbols.arrow_message_private_symbol, \
         u.isConstructor(Foo), u.isConstructor(() => {})])",
    );
    assert_eq!(
        text,
        "[0,2,2,[\"length\",\"extra\"],[\"extra\"],[1,5],[0],\"Foo\",[1,2],[7],5,\
         {\"A\":\"1\",\"B\":\"two\"},\"symbol\",true,false]"
    );
}

#[test]
fn util_defines_lazy_properties_that_become_data_properties() {
    let text = evaluate(
        "const u = bindings.util; const target = {}; u.defineLazyProperties(target, 'unknown/module', ['x'], false); \
         const descriptor = Object.getOwnPropertyDescriptor(target, 'x'); \
         JSON.stringify([typeof descriptor.get, typeof descriptor.set, descriptor.enumerable, descriptor.configurable])",
    );
    assert_eq!(text, "[\"function\",\"function\",false,true]");
}

#[test]
fn util_weak_reference_keeps_the_target_while_counted() {
    let text = evaluate(
        "const { WeakReference } = bindings.util; const target = { id: 1 }; const reference = new WeakReference(target); \
         reference.incRef(); const held = reference.get() === target; reference.decRef(); \
         JSON.stringify([held, reference.get() === target])",
    );
    assert_eq!(text, "[true,true]");
}

#[test]
fn async_wrap_keeps_the_stack_of_async_ids() {
    let text = evaluate(
        "const a = bindings.async_wrap; const k = a.constants; const fields = a.async_hook_fields; \
         const ids = a.async_id_fields; const out = [fields[k.kCheck], ids[k.kAsyncIdCounter], ids[k.kDefaultTriggerAsyncId]]; \
         a.pushAsyncContext(5, 3); out.push(fields[k.kStackLength], ids[k.kExecutionAsyncId], ids[k.kTriggerAsyncId]); \
         for (let id = 6; id < 40; id++) a.pushAsyncContext(id, id - 1); \
         out.push(fields[k.kStackLength], a.async_ids_stack.length >= 70, a.async_ids_stack[2]); \
         for (let id = 39; id >= 6; id--) a.popAsyncContext(id); \
         out.push(a.popAsyncContext(5), fields[k.kStackLength], ids[k.kExecutionAsyncId]); \
         out.push(a.Providers.NONE, a.Providers.PROMISE > 0); JSON.stringify(out)",
    );
    assert_eq!(text, "[1,1,-1,1,5,3,35,true,5,false,0,0,0,true]");
}

#[test]
fn async_wrap_rejects_a_popped_id_that_is_not_current() {
    let text = evaluate(
        "const a = bindings.async_wrap; a.pushAsyncContext(7, 1); let message = ''; \
         try { a.popAsyncContext(8); } catch (error) { message = String(error.message).slice(0, 36); } message",
    );
    assert_eq!(text, "async hook stack has become corrupte");
}

#[test]
fn icu_measures_strings_and_decodes_in_chunks() {
    let text = evaluate(
        "const i = bindings.icu; const converter = i.getConverter('utf-8', 0); \
         const first = i.decode(converter, new Uint8Array([0xE2, 0x82]), 0, 'utf-8'); \
         const second = i.decode(converter, new Uint8Array([0xAC]), 1, 'utf-8'); \
         const latin = i.decode(i.getConverter('windows-1252', 0), new Uint8Array([0x80, 0x41]), 1, 'windows-1252'); \
         const wide = i.decode(i.getConverter('utf-16le', 0), new Uint8Array([0x41, 0x00, 0x42, 0x00]), 1, 'utf-16le'); \
         JSON.stringify([i.getStringWidth('abc'), i.getStringWidth('\\u65e5\\u672c'), i.getStringWidth('e\\u0301'), \
         i.hasConverter('utf-8'), i.hasConverter('shift_jis'), first, second, latin, wide])",
    );
    assert_eq!(
        text,
        "[3,4,1,true,false,\"\",\"\u{20ac}\",\"\u{20ac}A\",\"AB\"]"
    );
}

#[test]
fn icu_fatal_decoding_reports_invalid_data() {
    let text = evaluate(
        "const i = bindings.icu; const converter = i.getConverter('utf-8', 2); let code = ''; \
         try { i.decode(converter, new Uint8Array([0xFF]), 1, 'utf-8'); } catch (error) { code = error.code; } code",
    );
    assert_eq!(text, "ERR_ENCODING_INVALID_ENCODED_DATA");
}

#[test]
fn blob_handles_hold_bytes_and_read_them_once() {
    let text = evaluate(
        "const b = bindings.blob; const handle = b.createBlob([new Uint8Array([1, 2, 3, 4]), new Uint8Array([5])], 5); \
         const part = handle.slice(1, 3); const seen = []; const reader = part.getReader(); \
         reader.pull((status, buffer) => seen.push(status, buffer === undefined ? -1 : new Uint8Array(buffer).join('-'))); \
         reader.pull((status, buffer) => seen.push(status, buffer === undefined ? -1 : 0)); \
         b.storeDataObject('id-1', handle, 5, 'text/plain'); const stored = b.getDataObject('id-1'); \
         b.revokeObjectURL('blob:nodedata:id-1'); \
         JSON.stringify([seen, stored[1], stored[2], b.getDataObject('id-1') === undefined, \
         new Uint8Array(b.concat([new Uint8Array([1]), new Uint8Array([2, 3])])).join('-')])",
    );
    assert_eq!(text, "[[1,\"2-3\",0,-1],5,\"text/plain\",true,\"1-2-3\"]");
}

#[test]
fn structured_clone_copies_values_and_keeps_cycles() {
    let text = evaluate(
        "const { structuredClone } = bindings.messaging; const source = { a: [1, { b: 2 }], d: new Date(5), \
         m: new Map([[1, { c: 3 }]]), s: new Set([1, 2]), r: /x/gi, n: 10n, u: undefined, buffer: new Uint8Array([1, 2]) }; \
         source.self = source; const copy = structuredClone(source); \
         JSON.stringify([copy !== source, copy.self === copy, copy.a[1].b, copy.d.getTime(), copy.m.get(1).c, \
         copy.s.has(2), String(copy.r), typeof copy.n, 'u' in copy, Array.from(copy.buffer).join('-'), \
         copy.buffer !== source.buffer])",
    );
    assert_eq!(
        text,
        "[true,true,2,5,3,true,\"/x/gi\",\"bigint\",true,\"1-2\",true]"
    );
}

#[test]
fn structured_clone_rejects_functions_and_symbols() {
    let text = evaluate(
        "const { structuredClone } = bindings.messaging; const names = []; \
         for (const value of [() => 1, Symbol('s'), Promise.resolve(), new WeakMap()]) { \
         try { structuredClone(value); } catch (error) { names.push(error.name); } } names.join(',')",
    );
    assert_eq!(
        text,
        "DataCloneError,DataCloneError,DataCloneError,DataCloneError"
    );
}

#[test]
fn structured_clone_transfers_array_buffers_and_clones_errors() {
    let text = evaluate(
        "const { structuredClone } = bindings.messaging; const buffer = new ArrayBuffer(4); \
         const moved = structuredClone(buffer, { transfer: [buffer] }); const error = new RangeError('boom', { cause: 'why' }); \
         const copy = structuredClone(error); \
         JSON.stringify([moved.byteLength, buffer.byteLength, copy instanceof RangeError, copy.message, copy.cause])",
    );
    assert_eq!(text, "[4,0,true,\"boom\",\"why\"]");
}

#[test]
fn structured_clone_requires_a_value() {
    let text = evaluate(
        "let code = ''; try { bindings.messaging.structuredClone(); } catch (error) { code = error.code; } code",
    );
    assert_eq!(text, "ERR_MISSING_ARGS");
}

#[test]
fn contextify_compiles_commonjs_and_detects_modules() {
    let text = evaluate(
        "const c = bindings.contextify; const ok = c.compileFunctionForCJSLoader('module.exports = 1', 'a.js', false, true); \
         const esm = c.compileFunctionForCJSLoader('import x from \"y\"; export default x;', 'b.mjs', false, true); \
         let name = ''; try { c.compileFunctionForCJSLoader('import x from \"y\"', 'c.js', false, false); } \
         catch (error) { name = error.name; } \
         JSON.stringify([typeof ok.function, ok.canParseAsESM, esm.function === undefined, esm.canParseAsESM, name, \
         c.containsModuleSyntax('export const a = 1;', 'd.js'), c.containsModuleSyntax('const a = 1;', 'e.js'), \
         c.containsModuleSyntax('const require = 1;', 'f.js')])",
    );
    assert_eq!(
        text,
        "[\"function\",false,true,true,\"SyntaxError\",true,false,true]"
    );
}

#[test]
fn contextify_scripts_run_in_the_main_context_and_in_contexts() {
    let text = evaluate(
        "const { ContextifyScript, compileFunction, makeContext } = bindings.contextify; \
         const script = new ContextifyScript('1 + 2\\n//# sourceMappingURL=map.json', 's.js', 0, 0); \
         const compiled = compileFunction('return a + b', 'f.js', 0, 0, undefined, false, undefined, [], ['a', 'b']); \
         let contextError = ''; try { script.runInContext({}, -1, true, false, false); } catch (error) { contextError = error.code; } \
         const sandbox = { x: 40 }; makeContext(sandbox, 'c', undefined, true, true, false, undefined); \
         const inContext = new ContextifyScript('y = x + 2; typeof process', 'c.js', 0, 0); \
         const kind = inContext.runInContext(sandbox, -1, true, false, false); \
         JSON.stringify([script.runInContext(null, -1, true, false, false), script.sourceMapURL, \
         compiled.function(1, 2), contextError, kind, sandbox.y])",
    );
    assert_eq!(
        text,
        "[3,\"map.json\",3,\"ERR_INVALID_ARG_TYPE\",\"undefined\",42]"
    );
}

#[cfg(unix)]
#[test]
fn modules_read_package_json_files() {
    let directory = std::env::temp_dir().join(format!("nurt-core-bindings-{}", std::process::id()));
    let nested = directory.join("src").join("deep");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(
        directory.join("package.json"),
        "{\"name\":\"fixture\",\"main\":\"i.js\",\"type\":\"module\",\"exports\":{\".\":\"./i.js\"},\"private\":true}",
    )
    .unwrap();
    std::fs::write(nested.join("package.json"), "{\"name\":\"inner\"}").unwrap();
    let root = directory.to_string_lossy();
    let source = format!(
        "const m = bindings.modules; const root = '{root}'; \
         const read = m.readPackageJSON(root + '/package.json', false); \
         const nested = m.getNearestParentPackageJSON(root + '/src/deep/x.js'); \
         const typeOfRoot = m.getNearestParentPackageJSONType(root + '/src/y.js'); \
         const missing = m.readPackageJSON(root + '/absent/package.json', false); \
         JSON.stringify([read[0], read[1], read[2], read[3], read[4], read[6], nested[0], nested[2], typeOfRoot, \
         missing === undefined, m.moduleFormats.kModule, m.compileCacheStatus[3]])"
    );
    let text = evaluate(&source);
    std::fs::remove_dir_all(&directory).unwrap();
    assert_eq!(
        text,
        "[\"fixture\",\"i.js\",\"module\",null,\"{\\\".\\\":\\\"./i.js\\\"}\",true,\"inner\",\"none\",\"module\",true,1,\"DISABLED\"]"
    );
}

#[cfg(unix)]
#[test]
fn modules_report_an_invalid_package_json() {
    let directory =
        std::env::temp_dir().join(format!("nurt-core-bindings-bad-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("package.json"), "{ not json").unwrap();
    let root = directory.to_string_lossy();
    let source = format!(
        "let code = ''; try {{ bindings.modules.readPackageJSON('{root}/package.json', false); }} \
         catch (error) {{ code = error.code; }} code"
    );
    let text = evaluate(&source);
    std::fs::remove_dir_all(&directory).unwrap();
    assert_eq!(text, "ERR_INVALID_PACKAGE_CONFIG");
}

#[test]
fn errors_and_symbols_expose_their_tables() {
    let text = evaluate(
        "const e = bindings.errors; const s = bindings.symbols; \
         JSON.stringify([e.exitCodes.kNoFailure, e.exitCodes.kGenericUserError, e.exitCodes.kUnsettledTopLevelAwait, \
         e.noSideEffectsToString(new TypeError('x')), e.noSideEffectsToString(Symbol('d')), \
         e.noSideEffectsToString(new (class Bar {})()), typeof s.owner_symbol, typeof s.async_id_symbol, \
         s.owner_symbol === s.owner_symbol])",
    );
    assert_eq!(
        text,
        "[0,1,13,\"TypeError: x\",\"Symbol(d)\",\"#<Bar>\",\"symbol\",\"symbol\",true]"
    );
}

#[test]
fn errors_trigger_uncaught_exception_rethrows_the_error() {
    let text = evaluate(
        "let name = ''; try { bindings.errors.triggerUncaughtException(new RangeError('x'), false); } \
         catch (error) { name = error.name; } name",
    );
    assert_eq!(text, "RangeError");
}

#[test]
fn task_queue_and_async_context_frame_keep_their_state() {
    let text = evaluate(
        "const q = bindings.task_queue; const f = bindings.async_context_frame; const marker = { id: 1 }; \
         const before = f.getContinuationPreservedEmbedderData(); f.setContinuationPreservedEmbedderData(marker); \
         const same = f.getContinuationPreservedEmbedderData() === marker; f.setContinuationPreservedEmbedderData(undefined); \
         JSON.stringify([q.tickInfo.length, q.promiseRejectEvents.kPromiseRejectWithNoHandler, \
         q.promiseRejectEvents.kPromiseRejectAfterResolved, before === undefined, same, \
         f.getContinuationPreservedEmbedderData() === undefined, typeof q.runMicrotasks()])",
    );
    assert_eq!(text, "[2,0,3,true,true,true,\"undefined\"]");
}

#[test]
fn small_bindings_answer_as_node_without_the_feature() {
    let text = evaluate(
        "const b = bindings; JSON.stringify([b.permission.has('fs.read', '/x'), b.sea.isSea(), b.sea.getAssetKeys().length, \
         b.worker.isMainThread, b.worker.threadId, b.worker.ownsProcessState, b.inspector.isEnabled(), \
         b.trace_events.isTraceCategoryEnabled('node'), b.trace_events.usePerfetto, \
         b.mksnapshot.isBuildingSnapshotBuffer[0], b.diagnostics_channel.subscribers.length > 0, \
         b.performance.milestones.length, b.performance.now() >= 0, b.wasm_web_api.setImplementation(() => {}) === undefined, \
         b.profiler.startCoverage() === undefined, b.module_wrap.kEvaluated, b.module_wrap.kEvaluationPhase])",
    );
    assert_eq!(
        text,
        "[true,false,0,true,0,true,false,false,false,0,true,8,true,true,true,4,2]"
    );
}

#[test]
fn unsupported_features_fail_with_err_method_not_implemented() {
    // Without a host that registers the entry of worker threads, a Worker
    // cannot start; the inspector is not part of the runtime.
    let text = evaluate(
        "const codes = []; const attempt = (action) => { try { action(); codes.push('none'); } catch (error) { codes.push(error.code); } }; \
         attempt(() => new bindings.worker.Worker()); \
         attempt(() => new bindings.inspector.Connection()); codes.join(',')",
    );
    assert_eq!(
        text,
        "ERR_METHOD_NOT_IMPLEMENTED,ERR_INSPECTOR_NOT_AVAILABLE"
    );
}

#[test]
fn message_channels_deliver_messages_between_their_ports() {
    let text = evaluate(
        "const { MessageChannel, receiveMessageOnPort } = bindings.messaging; \
         const { port1, port2 } = new MessageChannel(); port1.postMessage({ a: [1, 2], b: 3n }); \
         const first = receiveMessageOnPort(port2); const second = receiveMessageOnPort(port2); \
         JSON.stringify([first.a, typeof first.b, typeof second])",
    );
    assert_eq!(text, "[[1,2],\"bigint\",\"symbol\"]");
}

#[test]
fn module_wrap_lists_the_static_requests() {
    let text = evaluate(
        "const w = new bindings.module_wrap.ModuleWrap('file:///m.mjs', undefined, \
         \"import a from './a.js'; export const x = 1; import './b.json' with { type: 'json' };\", 0, 0); \
         JSON.stringify(w.getModuleRequests().map((r) => [r.specifier, r.attributes.type ?? null, r.phase]))",
    );
    assert_eq!(text, "[[\"./a.js\",null,2],[\"./b.json\",\"json\",2]]");
}

#[test]
fn module_wrap_reports_top_level_await() {
    let text = evaluate(
        "const { ModuleWrap } = bindings.module_wrap; \
         const sync = new ModuleWrap('file:///s.mjs', undefined, 'export const v = 1;', 0, 0); \
         const waiting = new ModuleWrap('file:///t.mjs', undefined, 'await 1; export {};', 0, 0); \
         JSON.stringify([sync.hasTopLevelAwait, waiting.hasTopLevelAwait, sync.isGraphAsync(), waiting.isGraphAsync()])",
    );
    assert_eq!(text, "[false,true,false,true]");
}

#[test]
fn module_wrap_rejects_a_syntax_error() {
    let text = evaluate(
        "try { new bindings.module_wrap.ModuleWrap('file:///bad.mjs', undefined, 'export const = ;', 0, 0); 'none' } \
         catch (error) { error.name }",
    );
    assert_eq!(text, "SyntaxError");
}

#[test]
fn module_wrap_evaluates_a_synthetic_module() {
    let text = evaluate(
        "const w = new bindings.module_wrap.ModuleWrap('node:sample', undefined, ['a'], function () { this.setExport('a', 7); }); \
         w.link([]); w.instantiate(); w.evaluate(); \
         JSON.stringify([w.getStatus(), w.getNamespace().a])",
    );
    assert_eq!(text, "[4,7]");
}

#[test]
fn module_wrap_evaluates_a_source_module_synchronously() {
    let text = evaluate(
        "const w = new bindings.module_wrap.ModuleWrap('file:///v.mjs', undefined, 'export const v = 42;', 0, 0); \
         w.link([]); w.instantiate(); \
         JSON.stringify([w.evaluateSync().v, w.getStatus()])",
    );
    assert_eq!(text, "[42,4]");
}

#[test]
fn module_wrap_reports_the_error_of_a_failed_module() {
    let text = evaluate(
        "const w = new bindings.module_wrap.ModuleWrap('file:///f.mjs', undefined, 'throw new RangeError(\"boom\");', 0, 0); \
         w.link([]); w.instantiate(); \
         let thrown = 'none'; try { w.evaluateSync(); } catch (error) { thrown = error.message; } \
         JSON.stringify([thrown, w.getStatus(), w.getError().name])",
    );
    assert_eq!(text, "[\"boom\",5,\"RangeError\"]");
}

#[test]
fn cjs_lexer_finds_the_exports_of_a_commonjs_module() {
    let text = evaluate(
        "JSON.stringify(bindings.cjs_lexer.parse(\
         \"exports.a = 1; module.exports.b = 2; Object.defineProperty(exports, 'c', { value: 1 }); \
         module.exports = require('./d');\"))",
    );
    assert_eq!(
        text,
        "{\"exports\":[\"a\",\"b\",\"c\"],\"reexports\":[\"./d\"]}"
    );
}

#[test]
fn signal_handles_report_their_reference_state() {
    let text = evaluate(
        "const { Signal } = bindings.signal_wrap; const handle = new Signal(); handle.onsignal = () => {}; \
         const answers = [handle.hasRef(), handle.getAsyncId()]; handle.unref(); answers.push(handle.hasRef()); \
         answers.push(handle.stop()); handle.close(); JSON.stringify(answers)",
    );
    assert_eq!(text, "[true,-1,false,0]");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
