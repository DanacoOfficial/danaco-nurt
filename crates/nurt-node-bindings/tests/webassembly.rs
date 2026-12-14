// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/tests/webassembly.rs
// Responsibility:   Tests of the WebAssembly namespace of internalBinding('webassembly').
// Dependencies:     nurt_js, nurt_node_bindings
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the `WebAssembly` namespace of `internalBinding('webassembly')`.
//! The modules are assembled by hand from the sections of the binary format.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::rc::Rc;

use nurt_js::{JsResult, Runtime, RuntimeOptions, Scope, ScopeExt, ScriptOptions};
use nurt_node_bindings::bindings::builtins;
use nurt_node_bindings::{
    Environment, EventLoop, LoopConfig, LoopCore, NodeFlags, ProcessConfig, ThreadRole,
    internal_binding,
};

fn config() -> ProcessConfig {
    ProcessConfig {
        argv: vec!["node".to_owned()],
        exec_argv: Vec::new(),
        exec_path: "/usr/local/bin/node".to_owned(),
        argv0: "node".to_owned(),
        title: "node".to_owned(),
        version: "v26.14.0".to_owned(),
        versions: vec![("node".to_owned(), "26.14.0".to_owned())],
        release_name: "node".to_owned(),
        flags: NodeFlags::default(),
    }
}

/// Runs `source` with `WebAssembly` and the helper `bytes(...)` in scope and
/// returns the text of its value.
fn evaluate(source: &str) -> String {
    let runtime =
        Runtime::with_engine(nurt_js::default_engine(), &RuntimeOptions::default()).unwrap();
    let context = runtime.new_context().unwrap();
    context
        .run(|scope: &mut dyn Scope| -> JsResult<String> {
            let event_loop: Rc<dyn LoopCore> =
                Rc::new(EventLoop::new(LoopConfig::default()).unwrap());
            let environment =
                Environment::new(config(), event_loop, ThreadRole::Main).install(scope);
            builtins::initialize_per_context(scope)?;
            let exports = internal_binding(scope, &environment, "webassembly")?;
            let global = scope.global();
            scope.set_named(global, "binding", exports)?;
            let script = format!(
                "(() => {{ const WebAssembly = binding.WebAssembly;\n\
                 const header = [0, 0x61, 0x73, 0x6d, 1, 0, 0, 0];\n\
                 const text = (s) => [s.length, ...Array.from(s).map((c) => c.charCodeAt(0))];\n\
                 const bytes = (...parts) => Uint8Array.from(parts.flat());\n\
                 return String(eval({source:?})); }})()"
            );
            let value = scope.eval_script(&script, &ScriptOptions::new("webassembly-test.js"))?;
            scope.to_rust_string(value)
        })
        .unwrap()
}

/// The module with `add(i32, i32) -> i32` and `id64(i64) -> i64`.
const ARITHMETIC: &str = "bytes(header, [1, 12, 2, 0x60, 2, 0x7f, 0x7f, 1, 0x7f, 0x60, 1, 0x7e, 1, 0x7e], \
     [3, 3, 2, 0, 1], [7, 14, 2, ...text('add'), 0, 0, ...text('id64'), 0, 1], \
     [10, 14, 2, 7, 0, 0x20, 0, 0x20, 1, 0x6a, 0x0b, 4, 0, 0x20, 0, 0x0b])";

/// The module that imports `env.log(i32)` and exports `mem` and `run()`, which
/// calls `log(42)`.
const IMPORTING: &str = "bytes(header, [1, 8, 2, 0x60, 1, 0x7f, 0, 0x60, 0, 0], \
     [2, 11, 1, ...text('env'), ...text('log'), 0, 0], [3, 2, 1, 1], [5, 3, 1, 0, 1], \
     [7, 13, 2, ...text('mem'), 2, 0, ...text('run'), 0, 1], [10, 8, 1, 6, 0, 0x41, 0x2a, 0x10, 0, 0x0b])";

#[test]
fn functions_take_and_return_numbers_and_bigints() {
    let text = evaluate(&format!(
        "const exports = new WebAssembly.Instance(new WebAssembly.Module({ARITHMETIC}), {{}}).exports; \
         [exports.add(2, 40), exports.add(2147483647, 1), exports.id64(123456789012345678n), exports.add.length].join('|')"
    ));
    assert_eq!(text, "42|-2147483648|123456789012345678|2");
}

#[test]
fn validate_and_compile_errors() {
    let text = evaluate(&format!(
        "let message = ''; try {{ new WebAssembly.Module(Uint8Array.of(1, 2, 3, 4)); }} catch (error) {{ \
         message = error instanceof WebAssembly.CompileError ? error.name : 'wrong'; }} \
         [WebAssembly.validate({ARITHMETIC}), WebAssembly.validate(Uint8Array.of(1, 2)), message].join('|')"
    ));
    assert_eq!(text, "true|false|CompileError");
}

#[test]
fn imports_exports_and_exceptions() {
    let text = evaluate(&format!(
        "const module = new WebAssembly.Module({IMPORTING}); const seen = []; \
         const instance = new WebAssembly.Instance(module, {{ env: {{ log: (value) => seen.push(value) }} }}); \
         instance.exports.run(); let thrown = ''; \
         try {{ new WebAssembly.Instance(module, {{ env: {{ log() {{ throw new RangeError('boom'); }} }} }}).exports.run(); }} \
         catch (error) {{ thrown = error.name + ':' + error.message; }} \
         let missing = ''; try {{ new WebAssembly.Instance(module, {{}}); }} catch (error) {{ missing = error.constructor.name; }} \
         [seen.join(), thrown, missing, JSON.stringify(WebAssembly.Module.imports(module))].join('|')"
    ));
    assert_eq!(
        text,
        "42|RangeError:boom|TypeError|[{\"module\":\"env\",\"name\":\"log\",\"kind\":\"function\"}]"
    );
}

#[test]
fn memory_is_shared_with_an_array_buffer_and_grows() {
    let text = evaluate(&format!(
        "const instance = new WebAssembly.Instance(new WebAssembly.Module({IMPORTING}), {{ env: {{ log() {{}} }} }}); \
         const memory = instance.exports.mem; new Uint8Array(memory.buffer)[5] = 9; const before = memory.buffer; \
         const same = memory.buffer === before; const grown = memory.grow(1); \
         [new Uint8Array(memory.buffer)[5], same, grown, memory.buffer.byteLength, before.byteLength].join('|')"
    ));
    assert_eq!(text, "9|true|1|131072|0");
}

#[test]
fn standalone_memory_table_and_global() {
    let text = evaluate(&format!(
        "const memory = new WebAssembly.Memory({{ initial: 1, maximum: 2 }}); \
         const global = new WebAssembly.Global({{ value: 'i32', mutable: true }}, 5); global.value = 9; \
         const table = new WebAssembly.Table({{ element: 'anyfunc', initial: 2 }}); \
         const add = new WebAssembly.Instance(new WebAssembly.Module({ARITHMETIC}), {{}}).exports.add; table.set(0, add); \
         let range = ''; try {{ memory.grow(5); }} catch (error) {{ range = error.name; }} \
         [memory.buffer.byteLength, global.value, table.length, table.get(1), table.get(0)(1, 2), range].join('|')"
    ));
    assert_eq!(text, "65536|9|2||3|RangeError");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
