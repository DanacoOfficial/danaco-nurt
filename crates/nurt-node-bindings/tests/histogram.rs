// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/tests/histogram.rs
// Responsibility:   Tests of the Histogram handle of internalBinding('performance').
// Dependencies:     nurt_js, nurt_node_bindings
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the histogram handles of `internalBinding('performance')`. The
//! expected values are the results of `perf_hooks.createHistogram()` of Node 26
//! for the same recorded values.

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

/// Runs `source` with `Histogram` and `entries(handle)` (the percentile map as
/// text) in scope and returns the text of its value.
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
            let exports = internal_binding(scope, &environment, "performance")?;
            let global = scope.global();
            scope.set_named(global, "binding", exports)?;
            let script = format!(
                "(() => {{ const {{ Histogram }} = binding;\n\
                 const entries = (handle) => {{ const map = new Map(); handle.percentiles(map); return [...map].map((pair) => pair.join('=')).join(','); }};\n\
                 return eval({source:?}); }})()"
            );
            let value = scope.eval_script(&script, &ScriptOptions::new("histogram-test.js"))?;
            scope.to_rust_string(value)
        })
        .unwrap()
}

#[test]
fn bounded_histogram_counts_values_above_the_highest_as_exceeding() {
    let text = evaluate(
        "const h = new Histogram(1, 1000, 3, 0, 0);
         for (const v of [5, 10, 1000, 1500, 100000]) h.record(v);
         [h.count(), h.exceeds(), h.min(), h.max(), h.mean(), h.stddev(), h.percentile(50), h.percentile(99), entries(h)].join('|')",
    );
    assert_eq!(
        text,
        "3|2|5|1000|338.3333333333333|467.8734396773935|10|1000|0=5,50=10,75=1000,100=1000"
    );
}

#[test]
fn percentiles_follow_the_buckets_of_the_histogram() {
    let text = evaluate(
        "const h = new Histogram(1, 9007199254740991, 3, 0, 0);
         for (let i = 1; i <= 100; i++) h.record(i * 37);
         [h.percentile(1), h.percentile(50), h.percentile(90), h.percentile(99.9), h.percentile(100), entries(h)].join('|')",
    );
    assert_eq!(
        text,
        "37|1850|3331|3701|3701|0=37,50=1850,75=2774,87.5=3256,93.75=3478,96.875=3588,98.4375=3662,99.21875=3700,100=3700"
    );
}

#[test]
fn large_values_are_quantized_like_hdr_histogram() {
    let text = evaluate(
        "const h = new Histogram(1, 9007199254740991, 3, 0, 0);
         for (let i = 1; i <= 20; i++) h.record(i * 123457);
         [h.min(), h.max(), h.mean(), h.stddev(), entries(h)].join('|')",
    );
    assert_eq!(
        text,
        "123456|2469887|1296347.2|711920.5309556398|0=123456,50=1233920,75=1851392,87.5=2222080,93.75=2344960,96.875=2467840,100=2467840"
    );
}

#[test]
fn empty_add_reset_and_bigint_forms() {
    let text = evaluate(
        "const h = new Histogram(1, 9007199254740991, 3, 0, 0);
         const out = [h.min(), h.max(), h.mean(), h.stddev(), h.count(), h.exceeds(), entries(h), h.percentile(50)];
         const a = new Histogram(1, 9007199254740991, 3, 0, 0); a.record(5);
         const b = new Histogram(1, 9007199254740991, 3, 0, 0); b.record(7); b.record(7);
         a.add(b);
         out.push(a.count(), a.max(), a.mean());
         a.reset();
         out.push(a.count(), a.min(), a.max(), a.resetCount());
         b.recordCorrected(1000, 100);
         out.push(b.count(), String(b.maxBigInt()), String(b.minBigInt()), String(b.countBigInt()), String(b.percentileBigInt(50)));
         out.join('|')",
    );
    assert_eq!(
        text,
        "9223372036854776000|0|NaN|NaN|0|0|100=0|0|3|7|6.333333333333333|0|9223372036854776000|0|1|12|1000|7|12|400"
    );
}

#[test]
fn sliding_window_keeps_the_most_recent_chunks() {
    let text = evaluate(
        "const { SlidingWindowHistogram } = binding;
         const w = new SlidingWindowHistogram(1, 9007199254740991, 3, 2, false, 3n);
         for (let v = 1; v <= 7; v++) w.record(v);
         const s = w.snapshot();
         const out = [s.count(), s.min(), s.max()];
         w.reset();
         out.push(w.snapshot().count());
         out.join('|')",
    );
    assert_eq!(text, "4|4|7|0");
}

#[test]
fn event_loop_delay_samples_once_per_iteration() {
    let text = evaluate(
        "let queued = [];
         globalThis.setImmediate = (fn) => { const handle = { fn, unref() {} }; queued.push(handle); return handle; };
         globalThis.clearImmediate = (handle) => { queued = queued.filter((item) => item !== handle); };
         const h = binding.createELDHistogram(10, true, 1, 9007199254740991, 3);
         const out = [h.start()];
         for (let iteration = 0; iteration < 3; iteration++) queued.shift().fn();
         out.push(h.count(), queued.length, h.stop(), queued.length, h.stop());
         out.join('|')",
    );
    assert_eq!(text, "true|3|1|true|0|false");
}

#[test]
fn unsupported_statistics_throw_not_implemented() {
    let text = evaluate(
        "const h = new Histogram(1, 9007199254740991, 3, 0, 0);
         const codes = [];
         for (const name of ['kurtosis', 'ksTest', 'qrde']) { try { h[name](); } catch (error) { codes.push(error.code); } }
         codes.join(',')",
    );
    assert_eq!(
        text,
        "ERR_METHOD_NOT_IMPLEMENTED,ERR_METHOD_NOT_IMPLEMENTED,ERR_METHOD_NOT_IMPLEMENTED"
    );
}

#[test]
fn an_exported_histogram_is_imported_with_the_same_statistics() {
    let text = evaluate(
        "const h = new Histogram(1, 1000, 3, 0, 0);
         for (const v of [5, 10, 1000, 1500, 100000]) h.record(v);
         const bytes = h.export();
         const copy = Histogram.import(bytes);
         const out = [bytes instanceof Uint8Array, copy.count(), copy.exceeds(), copy.min(), copy.max(), copy.mean(), copy.percentile(50), entries(copy) === entries(h)];
         out.push(copy.export().join() === bytes.join());
         for (const bad of [new Uint8Array([1, 2, 3]), bytes.slice(0, bytes.length - 1), new Uint8Array([...bytes, 0])]) {
           try { Histogram.import(bad); out.push('imported'); } catch (error) { out.push(error.code); }
         }
         out.join('|')",
    );
    assert_eq!(
        text,
        "true|3|2|5|1000|338.3333333333333|10|true|true|ERR_INVALID_ARG_VALUE|ERR_INVALID_ARG_VALUE|ERR_INVALID_ARG_VALUE"
    );
}

#[test]
fn a_half_life_weights_the_recent_values_more() {
    let text = evaluate(
        "const wait = (ms) => { const end = binding.now() + ms; while (binding.now() < end); };
         const h = new Histogram(1, 9007199254740991, 3, 10, 150);
         const out = [h.ewmaMean(), h.ewmaStddev(), h.ewmaErrorRate()];
         h.record(100);
         out.push(h.ewmaMean(), h.ewmaStddev(), h.ewmaErrorRate());
         wait(30);
         h.record(200);
         out.push(h.ewmaMean() >= 187.5 && h.ewmaMean() <= 200, h.ewmaStddev() > 0, h.ewmaErrorRate() >= 0.875 && h.ewmaErrorRate() <= 1);
         const copy = Histogram.import(h.export());
         out.push(copy.ewmaMean() === h.ewmaMean(), copy.ewmaErrorRate() === h.ewmaErrorRate());
         h.reset();
         out.push(h.ewmaMean());
         const plain = new Histogram(1, 9007199254740991, 3, 0, 150);
         plain.record(100);
         out.push(plain.ewmaMean(), plain.ewmaErrorRate());
         out.join('|')",
    );
    assert_eq!(text, "0|0|0|100|0|0|true|true|true|true|true|0|0|0");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
