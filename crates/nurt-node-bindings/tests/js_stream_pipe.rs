// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/tests/js_stream_pipe.rs
// Responsibility:   Tests of the JSStream handle and of StreamPipe: the callbacks, the stream state, back pressure and unpiping.
// Dependencies:     nurt_js, nurt_node_bindings
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of `internalBinding('js_stream')` and `internalBinding('stream_pipe')`.
//! Each test starts a runtime, registers the bindings in an object named
//! `bindings` and runs a script that returns a string. The script replaces
//! `setImmediate` with a queue that it drains itself, because the tests do not
//! run the event loop.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::rc::Rc;

use nurt_js::{JsResult, Runtime, RuntimeOptions, Scope, ScopeExt, ScriptOptions};
use nurt_node_bindings::bindings::builtins;
use nurt_node_bindings::{
    Environment, EventLoop, LoopConfig, LoopCore, NodeFlags, ProcessConfig, ThreadRole,
    internal_binding,
};

const BINDINGS: [&str; 4] = ["js_stream", "stream_pipe", "stream_wrap", "uv"];

/// Defines the helpers of every script: the queue behind `setImmediate`, the
/// fields of `streamBaseState` and a function that makes bytes from text.
const PRELUDE: &str = r"
const queue = [];
globalThis.setImmediate = (callback) => { queue.push(callback); };
const drain = () => { while (queue.length > 0) queue.shift()(); };
const { JSStream } = bindings.js_stream;
const { StreamPipe } = bindings.stream_pipe;
const { streamBaseState, kReadBytesOrError, kArrayBufferOffset, kBytesWritten, kLastWriteErr } = bindings.stream_wrap;
const { UV_EOF } = bindings.uv;
const bytes = (text) => Uint8Array.from(text, (char) => char.charCodeAt(0));
const text = (view) => String.fromCharCode(...new Uint8Array(view.buffer ?? view, view.byteOffset ?? 0, view.byteLength));
";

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

/// Runs `source` after the prelude in a fresh runtime and returns the text of
/// its value.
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
            let holder = scope.new_object()?;
            for name in BINDINGS {
                let exports = internal_binding(scope, &environment, name)?;
                scope.set_named(holder, name, exports)?;
            }
            let global = scope.global();
            scope.set_named(global, "bindings", holder)?;
            let script = format!("(() => {{ {PRELUDE}\nreturn eval({source:?}); }})()");
            let value =
                scope.eval_script(&script, &ScriptOptions::new("js-stream-pipe-test.js"))?;
            scope.to_rust_string(value)
        })
        .unwrap()
}

#[test]
fn js_stream_delivers_reads_to_onread() {
    let text = evaluate(
        "const handle = new JSStream(); const seen = [];
         handle.onread = (buffer) => { const count = streamBaseState[kReadBytesOrError]; seen.push((count === UV_EOF ? 'eof' : count) + ':' + streamBaseState[kArrayBufferOffset] + ':' + (buffer === undefined ? '-' : text(new Uint8Array(buffer, 0, count)))); };
         handle.readBuffer(bytes('abcdef'));
         const user = new Uint8Array(4); handle.useUserBuffer(user);
         handle.readBuffer(bytes('0123456789'));
         handle.useUserBuffer(undefined);
         handle.emitEOF();
         seen.push(String(streamBaseState[kReadBytesOrError] === UV_EOF));
         seen.push(String(handle.bytesRead));
         seen.join('|')",
    );
    assert_eq!(text, "6:0:abcdef|4:0:0123|4:0:4567|2:0:89|eof:0:-|true|16");
}

#[test]
fn js_stream_write_calls_onwrite_and_completes_asynchronously() {
    let text = evaluate(
        "const handle = new JSStream(); const log = [];
         handle.onwrite = (request, buffers) => { log.push('write:' + buffers.map(text).join('+')); return 0; };
         const request = handle.writeBuffer(null, bytes('xyz'));
         log.push(typeof request + ':' + request.writeStatus + ':' + streamBaseState[kBytesWritten] + ':' + streamBaseState[kLastWriteErr] + ':' + handle.writeQueueSize);
         request.oncomplete = (status, owner) => log.push('done:' + status + ':' + (owner === handle));
         handle.finishWrite(request, 0);
         const early = handle.writev(null, [bytes('a'), bytes('bc')], true);
         handle.finishWrite(early, 0);
         log.push('early:' + early.writeStatus + ':' + handle.writeQueueSize);
         handle.onwrite = () => -32;
         log.push('error:' + handle.writeBuffer(null, bytes('e')) + ':' + streamBaseState[kLastWriteErr] + ':' + streamBaseState[kBytesWritten]);
         log.push('written:' + handle.bytesWritten);
         log.join('|')",
    );
    assert_eq!(
        text,
        "write:xyz|object:null:3:0:3|done:0:true|write:a+bc|early:0:0|error:-32:-32:0|written:6"
    );
}

#[test]
fn js_stream_passes_one_write_at_a_time_to_onwrite() {
    let text = evaluate(
        "const handle = new JSStream(); const log = []; const pending = [];
         handle.onwrite = (request, buffers) => { log.push('write:' + text(buffers[0])); pending.push(request); return 0; };
         const first = handle.writeBuffer(null, bytes('1'));
         const second = handle.writeBuffer(null, bytes('2'));
         const third = handle.writeBuffer(null, bytes('3'));
         first.oncomplete = () => log.push('done:1');
         second.oncomplete = () => log.push('done:2');
         third.oncomplete = () => log.push('done:3');
         log.push('queued:' + handle.writeQueueSize);
         handle.finishWrite(pending.shift(), 0);
         handle.finishWrite(pending.shift(), 0);
         handle.finishWrite(pending.shift(), 0);
         log.push('queued:' + handle.writeQueueSize);
         handle.onwrite = (request, buffers) => { log.push('write:' + text(buffers[0])); return request === undefined ? 0 : (buffers[0][0] === 52 ? 0 : -32); };
         const a = handle.writeBuffer(null, bytes('4'));
         const b = handle.writeBuffer(null, bytes('5'));
         b.oncomplete = (status) => log.push('failed:' + status);
         handle.finishWrite(a, 0);
         log.join('|')",
    );
    assert_eq!(
        text,
        "write:1|queued:3|done:1|write:2|done:2|write:3|done:3|queued:0|write:4|write:5|failed:-32"
    );
}

#[test]
fn js_stream_shutdown_and_read_control_use_the_callbacks() {
    let text = evaluate(
        "const handle = new JSStream(); const log = [];
         log.push(String(handle.readStart()) + String(handle.readStop()));
         handle.onreadstart = () => { log.push('start'); return 0; };
         handle.onreadstop = () => { log.push('stop'); return 0; };
         handle.readStart(); handle.readStop();
         const request = {};
         handle.onshutdown = (given) => { log.push('shutdown:' + (given === request)); return 0; };
         log.push(String(handle.shutdown(request)));
         request.oncomplete = (status, owner) => log.push('shutdown-done:' + status + ':' + (owner === handle));
         handle.finishShutdown(request, 0);
         log.push(handle.isStreamBase + ':' + handle.fd);
         log.join('|')",
    );
    assert_eq!(
        text,
        "00|start|stop|shutdown:true|0|shutdown-done:0:true|true:-1"
    );
}

#[test]
fn stream_pipe_copies_every_chunk_and_unpipes_after_the_end() {
    let text = evaluate(
        "const source = new JSStream(); const sink = new JSStream(); const log = [];
         const chunks = ['one-', 'two-', 'three'];
         let eof = 0;
         source.onread = () => { if (streamBaseState[kReadBytesOrError] === UV_EOF) eof++; };
         source.onreadstart = () => { queue.push(() => { const next = chunks.shift(); if (next === undefined) source.emitEOF(); else source.readBuffer(bytes(next)); }); return 0; };
         source.onreadstop = () => 0;
         const written = [];
         sink.onwrite = (request, buffers) => { written.push(buffers.map(text).join('')); queue.push(() => sink.finishWrite(request, 0)); return 0; };
         const pipe = new StreamPipe(source, sink);
         pipe.onunpipe = () => log.push('onunpipe');
         log.push(pipe.isClosed() + ':' + pipe.pendingWrites() + ':' + (pipe.source === source));
         pipe.start();
         drain();
         log.push(written.join(''));
         log.push(pipe.isClosed() + ':' + pipe.pendingWrites() + ':' + eof);
         log.push(String(pipe.source) + ':' + String(pipe.sink));
         log.join('|')",
    );
    assert_eq!(
        text,
        "false:0:true|onunpipe|one-two-three|true:0:1|undefined:undefined"
    );
}

#[test]
fn stream_pipe_stops_the_source_while_a_write_is_pending() {
    let text = evaluate(
        "const source = new JSStream(); const sink = new JSStream(); const log = [];
         let reading = false;
         source.onreadstart = () => { reading = true; log.push('start'); return 0; };
         source.onreadstop = () => { reading = false; log.push('stop'); return 0; };
         let pendingRequest;
         sink.onwrite = (request) => { pendingRequest = request; return 0; };
         const pipe = new StreamPipe(source, sink);
         pipe.start();
         source.readBuffer(bytes('data'));
         log.push('pending:' + pipe.pendingWrites() + ':' + reading);
         sink.finishWrite(pendingRequest, 0);
         log.push('pending:' + pipe.pendingWrites() + ':' + reading);
         log.join('|')",
    );
    assert_eq!(text, "start|stop|pending:1:false|start|pending:0:true");
}

#[test]
fn stream_pipe_unpipes_on_a_write_error_and_on_request() {
    let text = evaluate(
        "const log = [];
         const source = new JSStream(); const sink = new JSStream();
         source.onreadstart = () => 0; source.onreadstop = () => 0;
         sink.onwrite = () => -32;
         const pipe = new StreamPipe(source, sink);
         pipe.onunpipe = () => log.push('onunpipe-error');
         pipe.start();
         source.readBuffer(bytes('boom'));
         log.push('closed:' + pipe.isClosed());
         drain();
         const original = () => {};
         const second = new JSStream(); second.onread = original;
         const other = new StreamPipe(second, new JSStream());
         log.push('replaced:' + (second.onread !== original));
         other.onunpipe = () => log.push('onunpipe-request');
         other.unpipe(); other.unpipe();
         log.push('restored:' + (second.onread === original) + ':' + other.isClosed());
         drain();
         let message = '';
         try { new StreamPipe({}, sink); } catch (error) { message = error.name; }
         log.push(message);
         log.join('|')",
    );
    assert_eq!(
        text,
        "closed:true|onunpipe-error|replaced:true|restored:true:true|onunpipe-request|TypeError"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
