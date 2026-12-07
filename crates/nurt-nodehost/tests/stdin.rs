// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-nodehost/tests/stdin.rs
// Responsibility:   Tests of process.stdin for a pipe, a file, an empty device and an unread descriptor.
// Dependencies:     nurt_interp_host, nurt_nodehost, libc
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of `process.stdin` of the node personality. Descriptor 0 is shared by
//! the whole test process, so a lock lets only one case at a time replace it,
//! and the original descriptor is restored after every case. Each
//! script ends with `process.exit(code)` on a mismatch, so the expected exit
//! code of every case is `0`. A script that never ends fails the case after a
//! time limit instead of hanging the test run.
//!
//! The descriptor is replaced with `dup2`, which exists on Unix only.

#![cfg(unix)]
// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(
    unsafe_code,
    reason = "the tests replace descriptor 0 with dup and dup2"
)]

use std::ffi::OsString;
use std::fs::File;
use std::io::Write;
use std::os::fd::FromRawFd;
use std::path::Path;
use std::sync::{Mutex, mpsc};
use std::time::Duration;

use nurt_interp_host::Invocation;

/// The time a script gets before the case counts as hung.
const LIMIT: Duration = Duration::from_secs(60);

/// Held while descriptor 0 is replaced, so that the tests of this file never overlap.
static DESCRIPTOR_ZERO: Mutex<()> = Mutex::new(());

/// What descriptor 0 is connected to while a script runs.
enum Input {
    /// The read end of a pipe that already holds the bytes; the write end is closed.
    ClosedPipe(&'static [u8]),
    /// The read end of a pipe whose write end stays open and silent.
    SilentPipe,
    /// A regular file with the bytes.
    File(&'static [u8]),
    /// The empty device.
    Null,
}

fn run_script(source: &str, input: &Input, name: &str) -> i32 {
    let _exclusive = DESCRIPTOR_ZERO
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("stdin-{name}"));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    let script = directory.join("main.js");
    std::fs::write(&script, source).unwrap();

    // SAFETY: dup returns a new descriptor or -1 and takes no memory arguments.
    let saved = unsafe { libc::dup(0) };
    assert!(saved >= 0, "the original descriptor 0 could not be saved");
    // The write end of a silent pipe lives until the script has ended.
    let mut held_open: Option<File> = None;
    let source_fd = match input {
        Input::ClosedPipe(_) | Input::SilentPipe => {
            let mut fds = [0i32; 2];
            // SAFETY: the array has room for the two descriptors of pipe.
            assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
            // SAFETY: both descriptors are new and owned only here.
            let (reader, mut writer) =
                unsafe { (File::from_raw_fd(fds[0]), File::from_raw_fd(fds[1])) };
            if let Input::ClosedPipe(bytes) = input {
                writer.write_all(bytes).unwrap();
                drop(writer);
            } else {
                held_open = Some(writer);
            }
            reader.keep()
        }
        Input::File(bytes) => {
            let path = directory.join("input.txt");
            std::fs::write(&path, bytes).unwrap();
            File::open(&path).unwrap().keep()
        }
        Input::Null => File::open("/dev/null").unwrap().keep(),
    };
    // SAFETY: both descriptors are open; dup2 replaces descriptor 0.
    assert_eq!(unsafe { libc::dup2(source_fd, 0) }, 0);
    // SAFETY: the original of the duplicate is not used any more.
    unsafe { libc::close(source_fd) };

    let (sender, receiver) = mpsc::channel();
    let arguments = vec![OsString::from("node"), script.into_os_string()];
    std::thread::spawn(move || {
        let code = nurt_nodehost::run(Invocation::from_arguments(arguments, None, None));
        let _ = sender.send(code);
    });
    let outcome = receiver.recv_timeout(LIMIT);

    // SAFETY: saved is the descriptor duplicated above; dup2 puts it back as 0.
    unsafe {
        libc::dup2(saved, 0);
        libc::close(saved);
    }
    drop(held_open);
    outcome.unwrap_or_else(|_| panic!("the script of the case {name} did not end in time"))
}

/// Gives up the ownership of a descriptor without closing it.
trait Keep {
    fn keep(self) -> i32;
}

impl Keep for File {
    fn keep(self) -> i32 {
        std::os::fd::IntoRawFd::into_raw_fd(self)
    }
}

#[test]
fn process_stdin_reads_pipes() {
    let pipe = Input::ClosedPipe(b"abc\n");

    let events = "const t = setTimeout(() => process.exit(9), 30000);\n\
        let text = '';\n\
        if (process.stdin.constructor.name !== 'Socket') process.exit(2);\n\
        if (process.stdin.isTTY !== undefined || process.stdin.fd !== 0) process.exit(3);\n\
        process.stdin.on('data', (chunk) => { text += String(chunk); });\n\
        process.stdin.on('end', () => {\n\
          clearTimeout(t);\n\
          if (text !== 'abc\\n') process.exit(4);\n\
        });";
    assert_eq!(run_script(events, &pipe, "pipe-events"), 0);

    let encoding = "const t = setTimeout(() => process.exit(9), 30000);\n\
        process.stdin.setEncoding('utf8');\n\
        let first;\n\
        process.stdin.on('data', (chunk) => { first ??= chunk; });\n\
        process.stdin.on('end', () => {\n\
          clearTimeout(t);\n\
          if (typeof first !== 'string' || first !== 'abc\\n') process.exit(2);\n\
        });";
    assert_eq!(run_script(encoding, &pipe, "pipe-encoding"), 0);

    let readable = "const t = setTimeout(() => process.exit(9), 30000);\n\
        let text = '';\n\
        process.stdin.on('readable', () => {\n\
          let chunk;\n\
          while ((chunk = process.stdin.read()) !== null) text += String(chunk);\n\
        });\n\
        process.stdin.on('end', () => {\n\
          clearTimeout(t);\n\
          if (text !== 'abc\\n') process.exit(2);\n\
        });";
    assert_eq!(run_script(readable, &pipe, "pipe-readable"), 0);

    let iterate = "(async () => {\n\
          let text = '';\n\
          for await (const chunk of process.stdin) text += String(chunk);\n\
          if (text !== 'abc\\n') process.exit(2);\n\
        })();";
    assert_eq!(run_script(iterate, &pipe, "pipe-iterate"), 0);

    let lines = Input::ClosedPipe(b"one\ntwo\nthree\n");
    let readline = "const readline = require('readline');\n\
        const t = setTimeout(() => process.exit(9), 30000);\n\
        const seen = [];\n\
        const rl = readline.createInterface({ input: process.stdin });\n\
        rl.on('line', (line) => seen.push(line));\n\
        rl.on('close', () => {\n\
          clearTimeout(t);\n\
          if (seen.join('|') !== 'one|two|three') process.exit(2);\n\
        });";
    assert_eq!(run_script(readline, &lines, "pipe-readline"), 0);

    let piped = "const { Writable } = require('stream');\n\
        const t = setTimeout(() => process.exit(9), 30000);\n\
        let text = '';\n\
        const sink = new Writable({ write(chunk, encoding, done) { text += String(chunk); done(); } });\n\
        sink.on('finish', () => {\n\
          clearTimeout(t);\n\
          if (text !== 'abc\\n') process.exit(2);\n\
        });\n\
        process.stdin.pipe(sink);";
    assert_eq!(run_script(piped, &pipe, "pipe-pipe"), 0);
}

#[test]
fn process_stdin_reads_files_and_the_empty_device() {
    let file = Input::File(b"from a file\n");
    let file_events = "const t = setTimeout(() => process.exit(9), 30000);\n\
        let text = '';\n\
        if (process.stdin.constructor.name !== 'ReadStream') process.exit(2);\n\
        process.stdin.on('data', (chunk) => { text += String(chunk); });\n\
        process.stdin.on('end', () => {\n\
          clearTimeout(t);\n\
          if (text !== 'from a file\\n') process.exit(3);\n\
        });";
    assert_eq!(run_script(file_events, &file, "file-events"), 0);

    let file_iterate = "(async () => {\n\
          let text = '';\n\
          for await (const chunk of process.stdin) text += String(chunk);\n\
          if (text !== 'from a file\\n') process.exit(2);\n\
        })();";
    assert_eq!(run_script(file_iterate, &file, "file-iterate"), 0);

    let empty = "const t = setTimeout(() => process.exit(9), 30000);\n\
        let seen = 0;\n\
        process.stdin.on('data', () => { seen += 1; });\n\
        process.stdin.on('end', () => {\n\
          clearTimeout(t);\n\
          if (seen !== 0) process.exit(2);\n\
        });";
    assert_eq!(run_script(empty, &Input::Null, "null"), 0);
}

#[test]
fn process_stdin_has_one_kind_and_never_keeps_the_process_alive() {
    let pipe = Input::ClosedPipe(b"abc\n");
    let file = Input::File(b"from a file\n");
    let kind = "if (typeof process.stdin !== 'object' || process.stdin === null) process.exit(2);\n\
        if (process.stdin.isTTY !== undefined) process.exit(3);\n\
        if (process.stdin !== process.stdin) process.exit(4);";
    assert_eq!(run_script(kind, &pipe, "kind-pipe"), 0);
    assert_eq!(run_script(kind, &file, "kind-file"), 0);

    let unread = "if (process.stdin.fd !== 0) process.exit(2);";
    assert_eq!(run_script(unread, &Input::SilentPipe, "unread-touched"), 0);
    assert_eq!(
        run_script(
            "process.stdout.write('');",
            &Input::SilentPipe,
            "unread-ignored"
        ),
        0
    );

    let unref = "process.stdin.on('data', () => {});\n\
        process.stdin.unref();";
    assert_eq!(run_script(unref, &Input::SilentPipe, "unref"), 0);

    let paused = "process.stdin.on('data', () => {});\n\
        process.stdin.pause();";
    assert_eq!(run_script(paused, &Input::SilentPipe, "pause"), 0);
}
