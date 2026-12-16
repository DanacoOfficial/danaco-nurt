// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/tests/node_ipc.rs
// Responsibility:   Tests of the IPC channel of child processes of the node personality: fork, spawn with an ipc entry, send and disconnect.
// Dependencies:     the nurt binary
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the IPC channel between a process of the node personality and the
//! child that it starts with `child_process.fork` or with `spawn` and an
//! `'ipc'` entry of `stdio`. Each test writes one script, runs it with `nurt
//! node` and expects the exit code 0 and the line `OK` on the standard output.
//! The channel is a socket pair, so the tests run on Unix only.

#![cfg(unix)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "assertions of a test file"
)]

use std::process::{Command, Stdio};

/// Path of the binary under test. A nextest archive runs outside the build
/// directory, so the path nextest sets at run time takes precedence over the
/// compile-time path.
fn bin() -> String {
    std::env::var("NEXTEST_BIN_EXE_nurt").unwrap_or_else(|_| env!("CARGO_BIN_EXE_nurt").to_owned())
}

/// Runs `script` with `nurt node` and the arguments; returns the exit code,
/// the standard output and the standard error.
fn run_script(name: &str, script: &str, arguments: &[&str]) -> (i32, String, String) {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join(format!("{name}.js"));
    std::fs::write(&file, script).unwrap();
    let home = tempfile::tempdir().unwrap();
    let output = Command::new(bin())
        .arg("node")
        .arg(&file)
        .args(arguments)
        .env_clear()
        .env("HOME", home.path())
        .env("XDG_STATE_HOME", home.path().join("state"))
        .env("XDG_CONFIG_HOME", home.path().join("config"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// A script that forks itself, talks to the child in the given serialization
/// and checks the messages, the disconnect and the exit code of the child.
const FORK: &str = r#"
'use strict';
const assert = require('assert');
const { fork } = require('child_process');
const mode = process.argv[2];
if (process.argv[3] === 'child') {
  assert.strictEqual(process.connected, true);
  assert.strictEqual(typeof process.send, 'function');
  assert.strictEqual(process.env.NODE_CHANNEL_FD, undefined);
  process.on('message', (message) => {
    if (message === 'bye') { process.disconnect(); return; }
    if (message.kind === 'echo') process.send(message);
    else if (message.kind === 'big') process.send({ length: message.data.length, tail: message.data.slice(-5) });
    else if (message.kind === 'rich') process.send({ ...message, isBuffer: Buffer.isBuffer(message.buffer) });
  });
  process.on('disconnect', () => { process.exitCode = 7; });
} else {
  const child = fork(__filename, [mode, 'child'], { serialization: mode });
  const echoes = [];
  let big = false;
  let rich = false;
  let disconnected = false;
  child.on('message', (message) => {
    if (message.kind === 'echo') echoes.push(message.value);
    else if (message.kind === 'rich') {
      rich = true;
      if (mode === 'advanced') {
        assert.strictEqual(message.big, 12345678901234567890n);
        assert.ok(message.map instanceof Map && message.map.get('a') === 1);
        assert.deepStrictEqual([...message.buffer], [0, 255, 16]);
      }
    } else {
      assert.strictEqual(message.length, 300000);
      assert.strictEqual(message.tail, 'ZZZZZ');
      big = true;
    }
    if (echoes.length === 20 && big && rich) child.send('bye');
  });
  child.on('disconnect', () => { disconnected = true; });
  child.on('exit', (code, signal) => {
    assert.strictEqual(code, 7);
    assert.strictEqual(signal, null);
    assert.ok(disconnected);
    assert.strictEqual(child.connected, false);
    assert.deepStrictEqual(echoes, Array.from({ length: 20 }, (_, index) => index));
    console.log('OK');
  });
  for (let index = 0; index < 20; index++) child.send({ kind: 'echo', value: index });
  child.send({ kind: 'big', data: 'x'.repeat(299995) + 'ZZZZZ' });
  if (mode === 'advanced') {
    child.send({ kind: 'rich', big: 12345678901234567890n, map: new Map([['a', 1]]), buffer: Buffer.from([0, 255, 16]) });
  } else {
    child.send({ kind: 'rich', value: 1 });
  }
}
"#;

#[test]
fn fork_exchanges_json_messages_and_disconnects() {
    let (code, stdout, stderr) = run_script("fork-json", FORK, &["json"]);
    assert_eq!((code, stdout.trim()), (0, "OK"), "stderr: {stderr}");
}

#[test]
fn fork_exchanges_advanced_messages_and_disconnects() {
    let (code, stdout, stderr) = run_script("fork-advanced", FORK, &["advanced"]);
    assert_eq!((code, stdout.trim()), (0, "OK"), "stderr: {stderr}");
}

#[test]
fn spawn_with_an_ipc_entry_connects_the_channel() {
    let script = r#"
'use strict';
const assert = require('assert');
const { spawn } = require('child_process');
if (process.argv[2] === 'child') {
  process.send({ ready: true });
  process.on('message', (message) => process.send({ pong: message.ping }));
  process.on('disconnect', () => process.exit(0));
} else {
  const child = spawn(process.execPath, [__filename, 'child'], { stdio: ['inherit', 'inherit', 'inherit', 'ipc'] });
  const seen = [];
  child.on('message', (message) => {
    seen.push(message);
    if (message.ready) child.send({ ping: 1 });
    if (message.pong) child.disconnect();
  });
  child.on('exit', (code) => {
    assert.strictEqual(code, 0);
    assert.deepStrictEqual(seen, [{ ready: true }, { pong: 1 }]);
    console.log('OK');
  });
}
"#;
    let (code, stdout, stderr) = run_script("spawn-ipc", script, &[]);
    assert_eq!((code, stdout.trim()), (0, "OK"), "stderr: {stderr}");
}

/// A server that the parent sends keeps accepting connections in the child,
/// which answers them over the new handle and closes it when the parent
/// disconnects.
#[test]
fn a_server_sent_to_the_child_accepts_in_the_child() {
    let script = r#"
'use strict';
const assert = require('assert');
const { fork } = require('child_process');
const net = require('net');
if (process.argv[2] === 'child') {
  process.on('message', (message, server) => {
    if (message !== 'server') return;
    assert.ok(server instanceof net.Server);
    server.on('connection', (socket) => socket.end('hello from the child'));
    // A listening server keeps the child alive, as in Node.js: it is closed
    // when the parent disconnects, so the child can exit.
    process.on('disconnect', () => server.close());
    process.send('listening');
  });
} else {
  const child = fork(__filename, ['child']);
  const server = net.createServer();
  server.listen(0, () => {
    const port = server.address().port;
    child.send('server', server);
    child.on('message', (message) => {
      if (message !== 'listening') return;
      server.close();
      setTimeout(() => {
        const client = net.connect(port);
        let received = '';
        client.on('data', (chunk) => { received += chunk; });
        client.on('end', () => {
          assert.strictEqual(received, 'hello from the child');
          child.disconnect();
          child.on('exit', () => console.log('OK'));
        });
      }, 300);
    });
  });
}
"#;
    let (code, stdout, stderr) = run_script("send-server", script, &[]);
    assert_eq!((code, stdout.trim()), (0, "OK"), "stderr: {stderr}");
}

/// A connection that the parent sends stays open in the child after the
/// parent closes its own handle.
#[test]
fn a_socket_sent_to_the_child_is_answered_by_the_child() {
    let script = r#"
'use strict';
const assert = require('assert');
const { fork } = require('child_process');
const net = require('net');
if (process.argv[2] === 'child') {
  process.on('message', (message, socket) => {
    if (message !== 'socket') return;
    assert.ok(socket instanceof net.Socket);
    socket.end('hello from the child');
  });
} else {
  const child = fork(__filename, ['child']);
  const server = net.createServer({ pauseOnConnect: true }, (socket) => {
    child.send('socket', socket, () => server.close());
  });
  server.listen(0, () => {
    const client = net.connect(server.address().port);
    let received = '';
    client.on('data', (chunk) => { received += chunk; });
    client.on('end', () => {
      assert.strictEqual(received, 'hello from the child');
      child.disconnect();
      child.on('exit', () => console.log('OK'));
    });
  });
}
"#;
    let (code, stdout, stderr) = run_script("send-socket", script, &[]);
    assert_eq!((code, stdout.trim()), (0, "OK"), "stderr: {stderr}");
}

#[test]
fn a_process_that_is_not_forked_has_no_channel() {
    let script = "if (process.send !== undefined || process.channel !== undefined || process.connected !== undefined) process.exit(3);\nconsole.log('OK');\n";
    let (code, stdout, stderr) = run_script("no-channel", script, &[]);
    assert_eq!((code, stdout.trim()), (0, "OK"), "stderr: {stderr}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
