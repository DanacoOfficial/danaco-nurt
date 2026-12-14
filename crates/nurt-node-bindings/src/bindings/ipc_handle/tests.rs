// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/ipc_handle/tests.rs
// Responsibility:   Test of the descriptors that travel with a message over a Unix socket.
// Dependencies:     std
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A listening socket sent with a message reaches the other end as a new
//! descriptor of the same socket, and the bytes of the message arrive intact.

use std::net::TcpListener;
use std::os::fd::AsRawFd as _;
use std::os::unix::net::UnixStream;
use std::rc::Rc;

use nurt_js::{JsResult, Runtime, RuntimeOptions, Scope, ScopeExt, ScriptOptions};

use super::{adopt, receive, send};
use crate::bindings::builtins;
use crate::{
    Environment, EventLoop, LoopConfig, LoopCore, NodeFlags, ProcessConfig, ThreadRole,
    internal_binding,
};

/// The configuration of a process that has no options.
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

/// A message and a listener sent over a socket pair arrive together.
#[test]
fn a_listener_travels_with_the_bytes_of_a_message() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a listener");
    let (left, right) = UnixStream::pair().expect("a socket pair");
    send(&left, b"{\"cmd\":1}\n", listener.as_raw_fd()).expect("the message is sent");
    let mut buffer = [0_u8; 64];
    let (count, received) = receive(&right, &mut buffer).expect("the message is received");
    assert_eq!(buffer.get(..count), Some(&b"{\"cmd\":1}\n"[..]));
    let copy = TcpListener::from(received.expect("a descriptor came with it"));
    assert_eq!(
        copy.local_addr().expect("an address"),
        listener.local_addr().expect("an address")
    );
}

/// A listener that arrives over the channel becomes a `TCP` handle that
/// listens on the same port as the sender's socket.
#[test]
fn a_received_listener_becomes_a_tcp_handle_on_the_same_port() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a listener");
    let port = listener.local_addr().expect("an address").port();
    let (left, right) = UnixStream::pair().expect("a socket pair");
    send(&left, b"x", listener.as_raw_fd()).expect("the message is sent");
    let mut buffer = [0_u8; 8];
    let (_, received) = receive(&right, &mut buffer).expect("the message is received");
    let received = received.expect("a descriptor came with it");
    let runtime =
        Runtime::with_engine(nurt_js::default_engine(), &RuntimeOptions::default()).unwrap();
    let context = runtime.new_context().unwrap();
    let text = context
        .run(|scope: &mut dyn Scope| -> JsResult<String> {
            let event_loop: Rc<dyn LoopCore> =
                Rc::new(EventLoop::new(LoopConfig::default()).unwrap());
            let environment =
                Environment::new(config(), event_loop, ThreadRole::Main).install(scope);
            builtins::initialize_per_context(scope)?;
            internal_binding(scope, &environment, "tcp_wrap")?;
            let handle = adopt(scope, received)?;
            let global = scope.global();
            scope.set_named(global, "handle", handle)?;
            let script = "(() => { const out = {}; const status = handle.listen(16); \
                           handle.getsockname(out); const port = out.port; handle.close(); \
                           return status + '|' + port; })()";
            let value = scope.eval_script(script, &ScriptOptions::new("ipc-handle-test.js"))?;
            scope.to_rust_string(value)
        })
        .unwrap();
    assert_eq!(text, format!("0|{port}"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
