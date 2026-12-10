// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-proc/examples/proc_fixture/pipe.rs
// Responsibility:   Modes for the tests of byte pipes between programs and of redirections.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Modes for the tests of byte pipes between programs and of redirections.
//!
//! | Mode | Arguments | Behaviour |
//! |---|---|---|
//! | `emit-bytes` | count | writes that many bytes of lines of 63 letters, in chunks of 64 KiB, and exits |
//! | `take-bytes` | count | reads that many bytes of standard input and exits without reading the rest |
//! | `slow-count` | milliseconds | reads standard input in chunks, sleeps after each chunk and prints the number of bytes |
//! | `echo-both` | text | prints the text to standard output and, after it, to standard error |
//! | `fail-after-emit` | text, code | prints the text and exits with the code |
//! | `print-file` | path | writes the content of the file to standard output |
//! | `echo-lines` | prefix | answers every line of standard input with the prefix and the line, flushed at once, until the input ends, then prints `bye` |
//! | `fd-write` | number, text | writes the text and a line break to the descriptor with that number |
//! | `fd-read` | number | writes the content of the descriptor with that number to standard output |
//! | `fd-open` | number | exits with 0 when the descriptor with that number is open, with 3 when it is not |

#![allow(
    clippy::indexing_slicing,
    reason = "the fixture slices its buffers to the lengths that the reads and writes return"
)]
use std::io::{Read, Write};
use std::process::ExitCode;
use std::time::Duration;

/// Exit code for missing or malformed arguments.
const BAD_ARGUMENTS: u8 = 65;
/// Exit code when the mode cannot read or write what it needs.
const IO_FAILED: u8 = 74;
/// Size of the chunks that are written and read.
const CHUNK: usize = 64 * 1024;
/// Letters in a line of the generated output, without the line break.
const LINE: usize = 63;

/// Runs `mode` when it belongs to this area.
pub(crate) fn run(mode: &str, args: &[String]) -> Option<ExitCode> {
    let code = match mode {
        "emit-bytes" => number(args).map_or(ExitCode::from(BAD_ARGUMENTS), emit_bytes),
        "take-bytes" => number(args).map_or(ExitCode::from(BAD_ARGUMENTS), take_bytes),
        "slow-count" => number(args).map_or(ExitCode::from(BAD_ARGUMENTS), slow_count),
        "echo-both" => echo_both(args),
        "fail-after-emit" => fail_after_emit(args),
        "print-file" => print_file(args),
        "echo-lines" => echo_lines(args),
        "fd-write" => fd_write(args),
        "fd-read" => fd_read(args),
        "fd-open" => fd_open(args),
        _ => return None,
    };
    Some(code)
}

/// Parses the numeric argument from the first position.
fn number(args: &[String]) -> Option<u64> {
    args.first().and_then(|text| text.parse::<u64>().ok())
}

/// Writes the requested number of bytes to the standard output.
fn emit_bytes(count: u64) -> ExitCode {
    let mut line = vec![b'a'; LINE];
    line.push(b'\n');
    let chunk: Vec<u8> = line.iter().copied().cycle().take(CHUNK).collect();
    let mut stdout = std::io::stdout().lock();
    let mut left = count;
    while left > 0 {
        let size = usize::try_from(left).map_or(CHUNK, |left| left.min(CHUNK));
        if stdout.write_all(&chunk[..size]).is_err() {
            return ExitCode::from(IO_FAILED);
        }
        left -= u64::try_from(size).unwrap_or(left);
    }
    match stdout.flush() {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(IO_FAILED),
    }
}

/// Reads the requested number of bytes from the standard input.
fn take_bytes(count: u64) -> ExitCode {
    let mut stdin = std::io::stdin().lock();
    let mut buffer = vec![0u8; CHUNK];
    let mut left = count;
    while left > 0 {
        let size = usize::try_from(left).map_or(CHUNK, |left| left.min(CHUNK));
        match stdin.read(&mut buffer[..size]) {
            Ok(0) | Err(_) => break,
            Ok(read) => left -= u64::try_from(read).unwrap_or(left),
        }
    }
    ExitCode::SUCCESS
}

/// Counts the bytes of the standard input with a delay for each chunk.
fn slow_count(millis: u64) -> ExitCode {
    let mut stdin = std::io::stdin().lock();
    let mut buffer = vec![0u8; CHUNK];
    let mut total = 0u64;
    loop {
        match stdin.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                total += u64::try_from(read).unwrap_or(0);
                std::thread::sleep(Duration::from_millis(millis));
            }
            Err(_) => return ExitCode::from(IO_FAILED),
        }
    }
    let mut stdout = std::io::stdout().lock();
    match writeln!(stdout, "{total}").and_then(|()| stdout.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(IO_FAILED),
    }
}

/// Writes the text to both the standard output and the standard error.
fn echo_both(args: &[String]) -> ExitCode {
    let Some(text) = args.first() else {
        return ExitCode::from(BAD_ARGUMENTS);
    };
    let mut stdout = std::io::stdout().lock();
    let mut stderr = std::io::stderr().lock();
    let written = writeln!(stdout, "{text}")
        .and_then(|()| stdout.flush())
        .and_then(|()| writeln!(stderr, "{text}"))
        .and_then(|()| stderr.flush());
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(IO_FAILED),
    }
}

/// Prints the content of the file.
fn print_file(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        return ExitCode::from(BAD_ARGUMENTS);
    };
    let Ok(content) = std::fs::read(path) else {
        return ExitCode::from(IO_FAILED);
    };
    let mut stdout = std::io::stdout().lock();
    match stdout.write_all(&content).and_then(|()| stdout.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(IO_FAILED),
    }
}

/// Echoes the lines of the standard input with a prefix.
fn echo_lines(args: &[String]) -> ExitCode {
    let prefix = args.first().map_or("got:", String::as_str);
    let stdin = std::io::stdin().lock();
    let mut stdout = std::io::stdout().lock();
    for line in std::io::BufRead::lines(stdin) {
        let Ok(line) = line else {
            return ExitCode::from(IO_FAILED);
        };
        if writeln!(stdout, "{prefix} {line}")
            .and_then(|()| stdout.flush())
            .is_err()
        {
            return ExitCode::from(IO_FAILED);
        }
    }
    match writeln!(stdout, "bye").and_then(|()| stdout.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(IO_FAILED),
    }
}

/// Path of a descriptor of this process, which the system lists under
/// `/dev/fd`.
fn descriptor_path(args: &[String]) -> Option<String> {
    let number = args.first()?.parse::<u32>().ok()?;
    Some(format!("/dev/fd/{number}"))
}

/// Writes the text to the file through an inherited descriptor.
fn fd_write(args: &[String]) -> ExitCode {
    let (Some(path), Some(text)) = (descriptor_path(args), args.get(1)) else {
        return ExitCode::from(BAD_ARGUMENTS);
    };
    let opened = std::fs::OpenOptions::new().write(true).open(path);
    match opened.and_then(|mut file| writeln!(file, "{text}")) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(IO_FAILED),
    }
}

/// Reads the file through an inherited descriptor.
fn fd_read(args: &[String]) -> ExitCode {
    let Some(path) = descriptor_path(args) else {
        return ExitCode::from(BAD_ARGUMENTS);
    };
    let Ok(content) = std::fs::read(path) else {
        return ExitCode::from(IO_FAILED);
    };
    let mut stdout = std::io::stdout().lock();
    match stdout.write_all(&content).and_then(|()| stdout.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(IO_FAILED),
    }
}

/// Opens the file and keeps the descriptor.
fn fd_open(args: &[String]) -> ExitCode {
    let Some(path) = descriptor_path(args) else {
        return ExitCode::from(BAD_ARGUMENTS);
    };
    if std::path::Path::new(&path).exists() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(3)
    }
}

/// Emits the text and then fails with the requested code.
fn fail_after_emit(args: &[String]) -> ExitCode {
    let (Some(text), Some(code)) = (
        args.first(),
        args.get(1).and_then(|code| code.parse::<u8>().ok()),
    ) else {
        return ExitCode::from(BAD_ARGUMENTS);
    };
    let mut stdout = std::io::stdout().lock();
    match writeln!(stdout, "{text}").and_then(|()| stdout.flush()) {
        Ok(()) => ExitCode::from(code),
        Err(_) => ExitCode::from(IO_FAILED),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
