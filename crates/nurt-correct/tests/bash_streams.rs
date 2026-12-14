// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/bash_streams.rs
// Responsibility:   Translation of process substitutions, descriptors above 2, connections of `/dev/tcp` and `coproc`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of the streams of a shell: `<(…)` and `>(…)` become `as_file`
//! and `as_sink` of `run`, `3>file` and its relatives become `fds`,
//! `exec 3<>/dev/tcp/HOST/PORT` with the text written to descriptor 3 becomes
//! one `net.tcp`, and `coproc` becomes `run … coproc:`.

// Test failures report through panics.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::error::{Error, ErrorCode};
use nurt_correct::bash::{Mode, TranslateContext, Translation, translate_with};

fn script(input: &str) -> Result<Translation, Error> {
    let context = TranslateContext {
        mode: Mode::Script,
        ..TranslateContext::default()
    };
    translate_with(input, &context).expect("a bash habit")
}

fn text_of(input: &str) -> String {
    script(input)
        .unwrap_or_else(|error| panic!("{input}: {error:?}"))
        .text()
}

#[test]
fn a_process_substitution_for_reading_is_a_file_of_as_file() {
    let text = text_of("cd /srv/app\ndiff <(sort a.txt) <(sort b.txt)");
    assert!(
        text.starts_with("run [\"diff\", \"<p1>\", \"<p2>\"]"),
        "{text}"
    );
    assert!(text.contains("cwd: \"/srv/app\""), "{text}");
    assert!(text.contains("as_file:"), "{text}");
    assert!(text.contains("[\"sort\", \"a.txt\"]"), "{text}");
    assert!(text.contains("[\"sort\", \"b.txt\"]"), "{text}");
    assert!(!text.contains("as_sink"), "{text}");
}

#[test]
fn a_process_substitution_for_writing_is_a_sink_of_as_sink() {
    let text = text_of("cd /srv/app\ntool --log >(gzip -c)");
    assert!(
        text.starts_with("run [\"tool\", \"--log\", \"<p1>\"]"),
        "{text}"
    );
    assert!(text.contains("as_sink:"), "{text}");
    assert!(text.contains("[\"gzip\", \"-c\"]"), "{text}");
    assert!(!text.contains("as_file"), "{text}");
}

#[test]
fn both_kinds_in_one_command_are_numbered_in_order() {
    let text = text_of("cd /srv/app\ntool <(cat in.txt) >(cat)");
    assert!(text.contains("\"<p1>\", \"<p2>\""), "{text}");
    assert!(
        text.contains("as_file:") && text.contains("as_sink:"),
        "{text}"
    );
}

#[test]
fn a_substitution_with_a_pipe_inside_is_refused() {
    let error = script("cd /srv/app\ndiff <(sort a.txt | uniq) b.txt").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Uncorrectable);
}

#[test]
fn descriptors_above_two_become_fds() {
    let text = text_of("cd /srv/app\ntool 3>status.log 4<key.bin");
    assert!(text.contains("fds:"), "{text}");
    assert!(
        text.contains(">/srv/app/status.log") || text.contains(">status.log"),
        "{text}"
    );
    assert!(text.contains("<"), "{text}");
}

#[test]
fn append_and_read_write_descriptors_keep_their_operators() {
    let text = text_of("cd /srv/app\ntool 5>>log.txt 6<>both.txt");
    assert!(text.contains(">>"), "{text}");
    assert!(text.contains("<>"), "{text}");
}

#[test]
fn a_connection_with_text_written_and_read_is_one_exchange() {
    let text = text_of(
        "exec 3<>/dev/tcp/example.org/80\nprintf 'HEAD / HTTP/1.0\\r\\n\\r\\n' >&3\ncat <&3",
    );
    assert!(
        text.starts_with("net.tcp \"example.org\" 80 send:"),
        "{text}"
    );
    assert!(text.contains("HEAD / HTTP/1.0"), "{text}");
    assert!(text.contains("|> select data"), "{text}");
}

#[test]
fn a_connection_that_is_only_written_to_does_not_wait_for_an_answer() {
    let text = text_of("exec 3<>/dev/tcp/192.0.2.5/9000\necho ping >&3\nexec 3>&-");
    assert!(text.starts_with("net.tcp \"192.0.2.5\" 9000"), "{text}");
    assert!(text.contains("send: \"ping\\n\""), "{text}");
    assert!(text.contains("receive: none"), "{text}");
}

#[test]
fn a_connection_that_is_only_opened_is_a_check_of_the_connection() {
    let text = text_of("exec 3<>/dev/tcp/example.org/22");
    assert_eq!(text, "net.tcp \"example.org\" 22 receive: none");
}

#[test]
fn a_datagram_connection_is_udp() {
    let text = text_of("exec 4<>/dev/udp/192.0.2.5/514\necho hello >&4\ncat <&4");
    assert!(
        text.starts_with("net.udp \"192.0.2.5\" 514 send:"),
        "{text}"
    );
}

#[test]
fn a_coprocess_starts_and_is_sent_lines() {
    let text = text_of("cd /srv/app\ncoproc bc -l\necho '1/3' >&\"${COPROC[1]}\"");
    assert!(text.contains("coproc: \"COPROC\""), "{text}");
    assert!(text.contains("send: \"1/3\""), "{text}");
}

#[test]
fn a_named_coprocess_with_a_group_keeps_its_name() {
    let text = text_of("cd /srv/app\ncoproc CALC { bc -l; }\necho '2+2' >&\"${CALC[1]}\"");
    assert!(text.contains("coproc: \"CALC\""), "{text}");
    assert!(text.contains("send: \"2+2\""), "{text}");
}

#[test]
fn a_coprocess_group_of_several_commands_is_refused() {
    let error = script("cd /srv/app\ncoproc CALC { bc -l; sort; }").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Uncorrectable);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
