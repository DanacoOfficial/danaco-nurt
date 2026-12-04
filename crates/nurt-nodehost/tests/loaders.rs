// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-nodehost/tests/loaders.rs
// Responsibility:   Tests of the module loaders: require, module, the CommonJS wrapper, ES modules, import(), import.meta, require(esm), -e, -r and --import.
// Dependencies:     nurt_interp_host, nurt_nodehost
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the loaders of the node personality. Each test writes a small
//! project into a directory under the target directory of the tests and runs
//! `nurt_nodehost::run` on it. The scripts check what they load and end with
//! `process.exit(code)` on a mismatch, so the expected exit code of every test
//! is `0` unless the test names another one.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use nurt_interp_host::Invocation;

/// Files of a project: relative path and content.
type Files<'a> = &'a [(&'a str, &'a str)];

fn project(name: &str, files: Files<'_>) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("loaders-{name}"));
    let _ = std::fs::remove_dir_all(&root);
    for (relative, content) in files {
        let target = root.join(relative);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, content).unwrap();
    }
    root
}

fn run_with(arguments: &[String]) -> i32 {
    let mut vector: Vec<OsString> = vec![OsString::from("node")];
    vector.extend(arguments.iter().map(OsString::from));
    nurt_nodehost::run(Invocation::from_arguments(vector, None, None))
}

fn run_main(name: &str, files: Files<'_>, main: &str) -> i32 {
    let root = project(name, files);
    run_with(&[root.join(main).to_string_lossy().into_owned()])
}

#[test]
fn require_loads_relative_files_and_caches_them() {
    let code = run_main(
        "relative",
        &[
            (
                "main.js",
                "const a = require('./a'); const again = require('./a.js');\n\
                 if (a.value !== 41 || a !== again) process.exit(2);\n\
                 if (require.cache[require.resolve('./a')] === undefined) process.exit(3);",
            ),
            ("a.js", "exports.value = 41;"),
        ],
        "main.js",
    );
    assert_eq!(code, 0);
}

#[test]
fn the_wrapper_provides_module_exports_and_filename() {
    let code = run_main(
        "wrapper",
        &[(
            "main.js",
            "if (!__filename.endsWith('main.js')) process.exit(2);\n\
             if (module.id !== '.' || require.main !== module) process.exit(3);\n\
             if (this !== module.exports || exports !== module.exports) process.exit(4);\n\
             if (module.filename !== __filename || !__dirname.length) process.exit(5);\n\
             if (typeof require.resolve !== 'function' || !Array.isArray(module.paths)) process.exit(6);",
        )],
        "main.js",
    );
    assert_eq!(code, 0);
}

#[test]
fn a_shebang_line_and_a_byte_order_mark_are_accepted() {
    let code = run_main(
        "shebang",
        &[
            (
                "main.js",
                "#!/usr/bin/env node\nif (require('./bom').ok !== true) process.exit(2);",
            ),
            ("bom.js", "\u{feff}exports.ok = true;"),
        ],
        "main.js",
    );
    assert_eq!(code, 0);
}

#[test]
fn packages_resolve_through_main_and_exports() {
    let code = run_main(
        "packages",
        &[
            (
                "main.js",
                "if (require('plain') !== 'plain-main') process.exit(2);\n\
                 if (require('mapped/feature') !== 'mapped-feature') process.exit(3);\n\
                 try { require('mapped/private'); process.exit(4); } catch (error) {\n\
                   if (error.code !== 'ERR_PACKAGE_PATH_NOT_EXPORTED') process.exit(5);\n\
                 }",
            ),
            (
                "node_modules/plain/package.json",
                "{\"name\":\"plain\",\"main\":\"./lib/entry.js\"}",
            ),
            (
                "node_modules/plain/lib/entry.js",
                "module.exports = 'plain-main';",
            ),
            (
                "node_modules/mapped/package.json",
                "{\"name\":\"mapped\",\"exports\":{\"./feature\":\"./feature.js\"}}",
            ),
            (
                "node_modules/mapped/feature.js",
                "module.exports = 'mapped-feature';",
            ),
            (
                "node_modules/mapped/private.js",
                "module.exports = 'hidden';",
            ),
        ],
        "main.js",
    );
    assert_eq!(code, 0);
}

#[test]
fn json_files_are_parsed() {
    let code = run_main(
        "json",
        &[
            (
                "main.js",
                "const data = require('./data.json'); if (data.items.length !== 2 || data.name !== 'x') process.exit(2);",
            ),
            ("data.json", "{\"name\":\"x\",\"items\":[1,2]}"),
        ],
        "main.js",
    );
    assert_eq!(code, 0);
}

#[test]
fn a_missing_module_fails_with_module_not_found_and_a_require_stack() {
    let code = run_main(
        "missing",
        &[(
            "main.js",
            "try { require('./absent'); process.exit(2); } catch (error) {\n\
               if (error.code !== 'MODULE_NOT_FOUND') process.exit(3);\n\
               if (!Array.isArray(error.requireStack) || !error.requireStack[0].endsWith('main.js')) process.exit(4);\n\
               if (!error.message.includes('Cannot find module')) process.exit(5);\n\
             }",
        )],
        "main.js",
    );
    assert_eq!(code, 0);
}

#[test]
fn circular_requires_see_the_partial_exports() {
    let code = run_main(
        "circular",
        &[
            (
                "main.js",
                "const a = require('./a'); if (a.sawB !== 'b-done' || a.done !== true) process.exit(2);",
            ),
            (
                "a.js",
                "exports.done = false; const b = require('./b'); exports.sawB = b.value; exports.done = true;",
            ),
            (
                "b.js",
                "const a = require('./a'); if (a.done !== false) process.exit(3); exports.value = 'b-done';",
            ),
        ],
        "main.js",
    );
    assert_eq!(code, 0);
}

#[test]
fn a_throwing_module_is_removed_from_the_cache() {
    let code = run_main(
        "throwing",
        &[
            (
                "main.js",
                "const key = require.resolve('./bad');\n\
                 try { require('./bad'); process.exit(2); } catch (error) { if (error.message !== 'boom') process.exit(3); }\n\
                 if (require.cache[key] !== undefined) process.exit(4);",
            ),
            ("bad.js", "throw new Error('boom');"),
        ],
        "main.js",
    );
    assert_eq!(code, 0);
}

#[test]
fn builtin_names_are_recognised() {
    let code = run_main(
        "builtins",
        &[(
            "main.js",
            "const Module = require('module');\n\
             if (!Module.isBuiltin('node:fs') || Module.isBuiltin('nope')) process.exit(2);\n\
             if (require('process') !== process) process.exit(3);\n\
             try { require('node:nope'); process.exit(4); } catch (error) {\n\
               if (error.code !== 'ERR_UNKNOWN_BUILTIN_MODULE') process.exit(5);\n\
             }",
        )],
        "main.js",
    );
    assert_eq!(code, 0);
}

#[test]
fn create_require_resolves_from_another_file() {
    let code = run_main(
        "create-require",
        &[
            (
                "main.js",
                "const { createRequire } = require('module');\n\
                 const inner = createRequire(require.resolve('./sub/index.js'));\n\
                 if (inner('./peer') !== 'peer') process.exit(2);",
            ),
            ("sub/index.js", "module.exports = null;"),
            ("sub/peer.js", "module.exports = 'peer';"),
        ],
        "main.js",
    );
    assert_eq!(code, 0);
}

#[test]
fn an_es_module_main_imports_modules_and_reads_import_meta() {
    let code = run_main(
        "esm-main",
        &[
            (
                "main.mjs",
                "import { value } from './dep.mjs';\n\
                 if (value !== 7) process.exit(2);\n\
                 if (!import.meta.url.startsWith('file://') || !import.meta.url.endsWith('main.mjs')) process.exit(3);\n\
                 if (!import.meta.filename.endsWith('main.mjs') || !import.meta.dirname.length) process.exit(4);\n\
                 if (!import.meta.resolve('./dep.mjs').endsWith('dep.mjs')) process.exit(5);",
            ),
            ("dep.mjs", "export const value = 7;"),
        ],
        "main.mjs",
    );
    assert_eq!(code, 0);
}

#[test]
fn a_package_with_type_module_runs_js_files_as_modules() {
    let code = run_main(
        "type-module",
        &[
            ("package.json", "{\"type\":\"module\"}"),
            (
                "main.js",
                "import { value } from './dep.js'; if (value !== 3) process.exit(2);",
            ),
            ("dep.js", "export const value = 3;"),
        ],
        "main.js",
    );
    assert_eq!(code, 0);
}

#[test]
fn a_js_file_with_import_syntax_is_detected_as_a_module() {
    let code = run_main(
        "detect",
        &[
            (
                "main.js",
                "import { readyState } from './state.mjs'; if (readyState !== 'ready') process.exit(2);",
            ),
            ("state.mjs", "export const readyState = 'ready';"),
        ],
        "main.js",
    );
    assert_eq!(code, 0);
}

#[test]
fn an_es_module_imports_commonjs_named_exports_and_default() {
    let code = run_main(
        "esm-imports-cjs",
        &[
            (
                "main.mjs",
                "import whole, { named, other } from './c.cjs';\n\
                 if (named !== 1 || other !== 2) process.exit(2);\n\
                 if (whole.named !== 1 || whole.other !== 2) process.exit(3);",
            ),
            ("c.cjs", "exports.named = 1; module.exports.other = 2;"),
        ],
        "main.mjs",
    );
    assert_eq!(code, 0);
}

#[test]
fn import_of_json_needs_the_type_attribute() {
    let accepted = run_main(
        "json-import",
        &[
            (
                "main.mjs",
                "import data from './d.json' with { type: 'json' }; if (data.k !== 1) process.exit(2);",
            ),
            ("d.json", "{\"k\":1}"),
        ],
        "main.mjs",
    );
    assert_eq!(accepted, 0);
    let rejected = run_main(
        "json-import-missing",
        &[
            (
                "main.mjs",
                "import data from './d.json'; process.exit(data.k);",
            ),
            ("d.json", "{\"k\":1}"),
        ],
        "main.mjs",
    );
    assert_eq!(rejected, 1);
}

#[test]
fn dynamic_import_from_commonjs_resolves_modules() {
    let code = run_main(
        "dynamic",
        &[
            (
                "main.js",
                "import('./e.mjs').then((ns) => { if (ns.x !== 5) process.exit(2); }, () => process.exit(3));",
            ),
            ("e.mjs", "export const x = 5;"),
        ],
        "main.js",
    );
    assert_eq!(code, 0);
}

#[test]
fn require_of_an_es_module_returns_its_namespace_with_es_module_flag() {
    let code = run_main(
        "require-esm",
        &[
            (
                "main.js",
                "const ns = require('./e.mjs');\n\
                 if (ns.x !== 5 || ns.default !== 'd' || ns.__esModule !== true) process.exit(2);",
            ),
            ("e.mjs", "export const x = 5; export default 'd';"),
        ],
        "main.js",
    );
    assert_eq!(code, 0);
}

#[test]
fn require_of_an_es_module_with_top_level_await_fails() {
    let code = run_main(
        "require-tla",
        &[
            (
                "main.js",
                "try { require('./t.mjs'); process.exit(2); } catch (error) {\n\
                   if (error.code !== 'ERR_REQUIRE_ASYNC_MODULE') process.exit(3);\n\
                 }",
            ),
            ("t.mjs", "await new Promise(() => {}); export const y = 1;"),
        ],
        "main.js",
    );
    assert_eq!(code, 0);
}

#[test]
fn an_unsettled_top_level_await_ends_with_code_13() {
    let code = run_main(
        "unsettled",
        &[("main.mjs", "await new Promise(() => {});")],
        "main.mjs",
    );
    assert_eq!(code, 13);
}

#[test]
fn eval_provides_require_and_module_globals() {
    let root = project("eval", &[("a.js", "exports.value = 41;")]);
    let target = root.join("a.js").to_string_lossy().into_owned();
    let script = format!(
        "if (require({target:?}).value !== 41) process.exit(2); if (typeof module !== 'object' || __filename !== '[eval]') process.exit(3);"
    );
    assert_eq!(run_with(&["-e".to_owned(), script]), 0);
}

#[test]
fn print_shows_the_value_of_the_expression() {
    assert_eq!(run_with(&["-p".to_owned(), "1 + 1".to_owned()]), 0);
}

#[test]
fn require_option_preloads_a_commonjs_module() {
    let root = project(
        "preload",
        &[
            ("pre.js", "globalThis.preloaded = 'yes';"),
            (
                "main.js",
                "if (globalThis.preloaded !== 'yes') process.exit(2);",
            ),
        ],
    );
    let code = run_with(&[
        "-r".to_owned(),
        root.join("pre.js").to_string_lossy().into_owned(),
        root.join("main.js").to_string_lossy().into_owned(),
    ]);
    assert_eq!(code, 0);
}

#[cfg(unix)]
#[test]
fn import_option_preloads_an_es_module() {
    let root = project(
        "import-option",
        &[
            ("pre.mjs", "globalThis.imported = 'yes';"),
            (
                "main.js",
                "if (globalThis.imported !== 'yes') process.exit(2);",
            ),
        ],
    );
    let code = run_with(&[
        "--import".to_owned(),
        format!("file://{}", root.join("pre.mjs").to_string_lossy()),
        root.join("main.js").to_string_lossy().into_owned(),
    ]);
    assert_eq!(code, 0);
}

#[test]
fn transform_types_is_rejected_with_code_9() {
    let root = project("transform", &[("main.js", "")]);
    let code = run_with(&[
        "--experimental-transform-types".to_owned(),
        root.join("main.js").to_string_lossy().into_owned(),
    ]);
    assert_eq!(code, 9);
}

#[test]
fn a_syntax_error_in_a_required_file_is_reported() {
    let code = run_main(
        "syntax",
        &[
            (
                "main.js",
                "try { require('./broken'); process.exit(2); } catch (error) { if (!(error instanceof SyntaxError)) process.exit(3); }",
            ),
            ("broken.js", "const = ;"),
        ],
        "main.js",
    );
    assert_eq!(code, 0);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
