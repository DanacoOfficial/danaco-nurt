// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/src/tests/text.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (text).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn versions_start_with_the_package_version() {
    assert_eq!(short_version(), format!("nurt {VERSION}"));
    assert!(full_version().starts_with(&format!("nurt {VERSION}")));
    assert_eq!(full_version().lines().count(), 3);
}

#[test]
fn help_intro_lowers_the_first_letter_of_the_description() {
    let first = help_intro().lines().next().map(str::to_owned);
    assert_eq!(
            first.as_deref(),
            Some(
                format!(
                    "Danaco Nurt {VERSION} - command shell and language where every change can be undone"
                )
                .as_str()
            )
        );
}

#[test]
fn help_introduction_points_to_topics_and_the_catalog() {
    let intro = help_intro();
    assert!(intro.contains("Run 'help <topic>' for a command or a topic."));
    assert!(intro.ends_with("Run 'help \"commands\"' to list the commands."));
}

#[test]
fn usage_names_every_option_of_a_program() {
    let usage = usage();
    for option in [
        "--variant",
        "--preview",
        "--approve",
        "--answer",
        "--json",
        "--format",
        "--limit",
        "--cursor",
        "--verbosity",
        "-V, --version",
        "-h, --help",
    ] {
        assert!(usage.contains(option), "{option}");
    }
    assert!(usage.contains("Usage: nurt [OPTIONS] <PROGRAM>"));
}

#[test]
fn banner_carries_the_version_and_a_hint() {
    let banner = banner();
    assert!(banner.contains("Danaco Nurt"));
    assert!(banner.contains(&format!("nurt {VERSION}")));
    assert!(banner.contains("Type 'help' to get started."));
    assert!(banner.contains("All rights reserved."));
}

#[test]
fn full_version_has_the_copyright_and_the_license() {
    let lines: Vec<String> = full_version().lines().map(str::to_owned).collect();
    assert!(lines[1].starts_with("Copyright (c) 2026"));
    assert_eq!(lines[2], "License: Apache-2.0");
}

#[test]
fn a_file_is_read_as_utf8_or_as_utf16_with_a_byte_order_mark() {
    assert_eq!(decode_file(b"echo 1\n").unwrap(), "echo 1\n");
    let little: Vec<u8> = [0xFF, 0xFE]
        .into_iter()
        .chain("a\u{105}".encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    assert_eq!(decode_file(&little).unwrap(), "a\u{105}");
    let big: Vec<u8> = [0xFE, 0xFF]
        .into_iter()
        .chain("a\u{105}".encode_utf16().flat_map(u16::to_be_bytes))
        .collect();
    assert_eq!(decode_file(&big).unwrap(), "a\u{105}");
    assert_eq!(decode_file(&[0x61, 0x00, 0xFF]), Err(NOT_TEXT.to_owned()));
    assert_eq!(
        decode_file(&[0xFF, 0xFE, 0x00, 0xD8]),
        Err(NOT_UTF16.to_owned())
    );
}

#[test]
fn product_lines_are_ascii() {
    for text in [short_version(), full_version(), help_intro(), usage()] {
        assert!(text.is_ascii());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
