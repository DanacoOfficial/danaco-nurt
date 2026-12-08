// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-transport/src/ssh/channel_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (channel_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn successful_command_has_no_failure() {
    let status = RemoteStatus {
        exit_status: Some(0),
        ..RemoteStatus::default()
    };
    assert!(status.failure("git-upload-pack 'repo'").is_none());
    assert!(RemoteStatus::default().failure("x").is_none());
}

#[test]
fn missing_repository_is_classified() {
    let mut status = RemoteStatus {
        exit_status: Some(128),
        ..RemoteStatus::default()
    };
    status.push_stderr(b"fatal: '/srv/none.git' does not appear to be a git repository\n");
    let error = status.failure("git-upload-pack '/srv/none.git'").unwrap();
    assert_eq!(error.code(), ErrorCode::GitProtocol);
    assert_eq!(
        error.data().problem.as_deref(),
        Some("repository_not_found")
    );
    assert!(error.to_string().contains("exit status 128"));
    assert!(error.to_string().contains("does not appear"));
}

#[test]
fn permission_denied_is_an_auth_error() {
    let mut status = RemoteStatus {
        refused: true,
        ..RemoteStatus::default()
    };
    status.push_stderr(b"Permission denied to user.\n");
    assert_eq!(
        status.failure("git-receive-pack 'r'").unwrap().code(),
        ErrorCode::GitAuth
    );
}

#[test]
fn signal_and_abort_are_reported() {
    let status = RemoteStatus {
        signal: Some("KILL".into()),
        ..RemoteStatus::default()
    };
    assert!(
        status
            .failure("c")
            .unwrap()
            .to_string()
            .contains("signal KILL")
    );
    let status = RemoteStatus {
        aborted: Some(Error::new(ErrorCode::Timeout, "late")),
        ..RemoteStatus::default()
    };
    assert_eq!(status.failure("c").unwrap().code(), ErrorCode::Timeout);
    assert_eq!(
        io_error(&Error::new(ErrorCode::Cancelled, "x")).kind(),
        io::ErrorKind::Interrupted
    );
}

#[test]
fn control_characters_of_remote_text_are_removed_from_messages() {
    let mut status = RemoteStatus {
        exit_status: Some(1),
        ..RemoteStatus::default()
    };
    status.push_stderr("fatal: \u{1b}[2Jdenied\u{7} zażółć\n".as_bytes());
    assert_eq!(
        status.last_stderr_line().as_deref(),
        Some("fatal: [2Jdenied zażółć")
    );
    let message = status.failure("c").unwrap().to_string();
    assert!(!message.contains('\u{1b}') && !message.contains('\u{7}'));
    assert_eq!(without_control_characters("a\r\tb\u{0}c"), "abc");
}

#[test]
fn stderr_is_bounded() {
    let mut status = RemoteStatus::default();
    status.push_stderr(&vec![b'x'; MAX_STDERR + 10]);
    status.push_stderr(b"more");
    assert_eq!(status.stderr.len(), MAX_STDERR);
}

#[test]
fn reader_returns_queued_data_then_end_of_file() {
    let (tx, rx) = mpsc::channel(4);
    let mut reader = ChannelReader {
        queue: rx,
        chunk: Vec::new(),
        position: 0,
        status: Status::default(),
        command: "c".into(),
    };
    tx.try_send(b"hello ".to_vec()).unwrap();
    tx.try_send(b"world".to_vec()).unwrap();
    drop(tx);
    let mut text = String::new();
    reader.read_to_string(&mut text).unwrap();
    assert_eq!(text, "hello world");
}

#[test]
fn reader_reports_remote_failure_at_end() {
    let (tx, rx) = mpsc::channel(1);
    drop(tx);
    let status = Status::default();
    status.lock().exit_status = Some(1);
    let mut reader = ChannelReader {
        queue: rx,
        chunk: Vec::new(),
        position: 0,
        status,
        command: "c".into(),
    };
    assert!(reader.read(&mut [0; 4]).is_err());
}

#[test]
fn writer_fails_after_channel_closed() {
    let (tx, rx) = mpsc::channel(1);
    drop(rx);
    let mut writer = ChannelWriter {
        queue: tx,
        status: Status::default(),
    };
    assert_eq!(
        writer.write(b"x").unwrap_err().kind(),
        io::ErrorKind::BrokenPipe
    );
    assert_eq!(writer.write(b"").unwrap(), 0);
    writer.flush().unwrap();
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
