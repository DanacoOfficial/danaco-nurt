// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/tests/url_pattern.rs
// Responsibility:   Tests of the URLPattern class of internalBinding('url_pattern').
// Dependencies:     nurt_js, nurt_node_bindings
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of `internalBinding('url_pattern')`. The expected values are the
//! results of `URLPattern` of Node 26 (`ada::url_pattern`) for the same calls.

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

/// Runs `source` with `URLPattern` and `show` (a function that returns the
/// code of the error that a call throws, or its JSON value) in scope.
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
            let exports = internal_binding(scope, &environment, "url_pattern")?;
            let global = scope.global();
            scope.set_named(global, "binding", exports)?;
            let script = format!(
                "(() => {{ const {{ URLPattern }} = binding;\n\
                 const show = (fn) => {{ try {{ return JSON.stringify(fn()); }} catch (error) {{ return error.name + ':' + error.code; }} }};\n\
                 return eval({source:?}); }})()"
            );
            let value = scope.eval_script(&script, &ScriptOptions::new("url-pattern-test.js"))?;
            scope.to_rust_string(value)
        })
        .unwrap()
}

#[test]
fn constructor_normalizes_the_components_of_a_pattern_string() {
    let text = evaluate(
        "const p = new URLPattern('http{s}?://*.example.com/:path*');
         [p.protocol, p.username, p.password, p.hostname, p.port, p.pathname, p.search, p.hash, p.hasRegExpGroups].join('|')",
    );
    assert_eq!(text, "http{s}?|*|*|*.example.com||/:path*|*|*|false");
}

#[test]
fn constructor_resolves_a_relative_pattern_against_the_base_url() {
    let text = evaluate(
        "const p = new URLPattern('foo', 'https://a.com/bar/baz');
         [p.protocol, p.hostname, p.pathname, p.search].join('|')",
    );
    assert_eq!(text, "https|a.com|/bar/foo|*");
}

#[test]
fn constructor_drops_the_default_port_of_a_special_scheme() {
    let text = evaluate(
        "new URLPattern({ protocol: 'http', port: '80' }).port + '|' + new URLPattern({ protocol: 'http', port: '8080' }).port",
    );
    assert_eq!(text, "|8080");
}

#[test]
fn constructor_reports_invalid_patterns_as_type_errors() {
    let text = evaluate(
        "[show(() => new URLPattern('/foo')), show(() => new URLPattern('((')), show(() => new URLPattern({ pathname: '/:a(' })),
          show(() => new URLPattern({ port: 'abc' })), show(() => new URLPattern({ pathname: '/foo' }, 'https://a.com/')),
          show(() => new URLPattern({ pathname: '/:a(?<x>b)' }))].join('|')",
    );
    let error = "TypeError:ERR_INVALID_URL_PATTERN";
    assert_eq!(
        text,
        format!("{error}|{error}|{error}|{error}|{error}|{error}")
    );
}

#[test]
fn exec_returns_the_inputs_and_the_groups() {
    let text = evaluate(
        "const p = new URLPattern({ pathname: '/books/:id', hostname: '*.example.com' });
         const r = p.exec('https://x.example.com/books/12?q=1#h');
         [JSON.stringify(r.inputs), JSON.stringify(r.pathname), JSON.stringify(r.hostname), JSON.stringify(r.search), p.test('https://a.com/'), p.test({ pathname: '/books/7', hostname: 'a.example.com' })].join('|')",
    );
    assert_eq!(
        text,
        "[\"https://x.example.com/books/12?q=1#h\"]|{\"groups\":{\"id\":\"12\"},\"input\":\"/books/12\"}|{\"groups\":{\"0\":\"x\"},\"input\":\"x.example.com\"}|{\"groups\":{\"0\":\"q=1\"},\"input\":\"q=1\"}|false|true"
    );
}

#[test]
fn exec_with_an_init_object_keeps_the_object_in_the_inputs() {
    let text = evaluate(
        "const p = new URLPattern({ pathname: '/:a' });
         const s = p.exec({ pathname: '/b' });
         [show(() => p.exec({ pathname: '/b' }, 'https://x/')), JSON.stringify(s.inputs), JSON.stringify(s.pathname.groups), String(p.exec('http://x/b', 'x')), String(p.exec(undefined))].join('|')",
    );
    assert_eq!(
        text,
        "TypeError:ERR_OPERATION_FAILED|[{\"pathname\":\"/b\"}]|{\"a\":\"b\"}|null|null"
    );
}

#[test]
fn ignore_case_and_regexp_groups() {
    let text = evaluate(
        "[new URLPattern({ pathname: '/foo' }, { ignoreCase: true }).test({ pathname: '/FOO' }),
          new URLPattern({ pathname: '/foo' }).test({ pathname: '/FOO' }),
          new URLPattern({ pathname: '/(\\\\d+)' }).hasRegExpGroups,
          new URLPattern({ pathname: '/([[a-z]--a])' }).test({ pathname: '/b' })].join('|')",
    );
    assert_eq!(text, "true|false|true|true");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
