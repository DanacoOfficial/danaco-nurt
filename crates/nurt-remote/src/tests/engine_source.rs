// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-remote/src/tests/engine_source.rs
// Responsibility:   Tests of the sources of the temporary engine: files, archives and release directories.
// Dependencies:     flate2, tar
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::io::Read;
use std::path::PathBuf;

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;

use super::*;

/// The content of a test engine.
const ENGINE: &[u8] = b"#!/bin/sh\necho engine\n";

/// A new empty directory of one test.
fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("nurt-remote-source-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A target that the running program cannot serve from `self`.
fn foreign_triple() -> &'static str {
    if own_triple() == Some("x86_64-unknown-linux-musl") {
        "aarch64-unknown-linux-musl"
    } else {
        "x86_64-unknown-linux-musl"
    }
}

/// A release archive with `nurt` under a directory, an interpreter link and a text.
fn archive(engine: Option<&[u8]>) -> Vec<u8> {
    let mut builder = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    let mut add = |path: &str, bytes: &[u8]| {
        let mut header = tar::Header::new_gnu();
        header.set_size(u64::try_from(bytes.len()).unwrap());
        header.set_mode(0o755);
        header.set_cksum();
        builder.append_data(&mut header, path, bytes).unwrap();
    };
    add("nurt-0.1.14/LICENSE", b"license\n");
    if let Some(engine) = engine {
        add("nurt-0.1.14/nurt", engine);
    }
    let mut link = tar::Header::new_gnu();
    link.set_entry_type(tar::EntryType::Symlink);
    link.set_size(0);
    link.set_cksum();
    builder
        .append_link(&mut link, "nurt-0.1.14/nurt-sh", "nurt")
        .unwrap();
    builder.into_inner().unwrap().finish().unwrap()
}

/// Options with the file `file` and no directory.
fn with_file(file: PathBuf) -> SourceOptions {
    SourceOptions {
        file: Some(file),
        dir: None,
        max_bytes: 1 << 20,
    }
}

/// Unpacks the gzip copy of a prepared engine.
fn unpacked(prepared: &Prepared) -> Vec<u8> {
    let mut bytes = Vec::new();
    GzDecoder::new(prepared.gzip.as_slice())
        .read_to_end(&mut bytes)
        .unwrap();
    bytes
}

/// Covers the case: the name of the release archive carries the version and the target.
#[test]
fn the_archive_name_carries_the_version_and_the_target() {
    assert_eq!(
        archive_name("x86_64-unknown-linux-musl"),
        format!("nurt-{VERSION}-x86_64-unknown-linux-musl.tar.gz")
    );
}

/// Covers the case: programs and scripts are recognised by their first bytes.
#[test]
fn programs_are_recognised_by_their_first_bytes() {
    assert!(looks_executable(b"\x7fELF\x02\x01"));
    assert!(looks_executable(b"\xcf\xfa\xed\xfe\x07"));
    assert!(looks_executable(b"#!/bin/sh"));
    assert!(!looks_executable(b"MZ\x90\x00"));
    assert!(!looks_executable(b""));
}

/// Covers the case: an executable file is sent unchanged with its hash.
#[test]
fn an_executable_file_is_sent_unchanged_with_its_hash() {
    let dir = scratch("plain");
    let file = dir.join("nurt");
    std::fs::write(&file, ENGINE).unwrap();
    let prepared = prepare(foreign_triple(), &with_file(file)).unwrap();
    assert_eq!(prepared.origin, Origin::File);
    assert_eq!(prepared.sha256, sha256_hex(ENGINE));
    assert_eq!(prepared.bytes, u64::try_from(ENGINE.len()).unwrap());
    assert_eq!(prepared.version, None);
    assert_eq!(unpacked(&prepared), ENGINE);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Covers the case: a release archive gives its program and skips the links.
#[test]
fn a_release_archive_gives_its_program() {
    let dir = scratch("archive");
    let file = dir.join("nurt-0.1.14-x86_64-unknown-linux-musl.tar.gz");
    std::fs::write(&file, archive(Some(ENGINE))).unwrap();
    let prepared = prepare(foreign_triple(), &with_file(file)).unwrap();
    assert_eq!(unpacked(&prepared), ENGINE);
    let empty = dir.join("empty.tgz");
    std::fs::write(&empty, archive(None)).unwrap();
    let error = prepare(foreign_triple(), &with_file(empty)).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Covers the case: a file that is no program, a large file and a missing file are refused.
#[test]
fn a_file_that_is_no_program_is_refused() {
    let dir = scratch("refused");
    let text = dir.join("notes.txt");
    std::fs::write(&text, "notes").unwrap();
    assert_eq!(
        prepare(foreign_triple(), &with_file(text.clone()))
            .unwrap_err()
            .code(),
        ErrorCode::InvalidValue
    );
    let mut small = with_file(text);
    small.max_bytes = 2;
    assert_eq!(
        prepare(foreign_triple(), &small).unwrap_err().code(),
        ErrorCode::Limit
    );
    assert_eq!(
        prepare(foreign_triple(), &with_file(dir.join("absent")))
            .unwrap_err()
            .code(),
        ErrorCode::NotFound
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Covers the case: the directory of a release is checked against its list of sums.
#[test]
fn the_release_directory_is_checked_against_its_sums() {
    let dir = scratch("release");
    let triple = foreign_triple();
    let name = archive_name(triple);
    let bytes = archive(Some(ENGINE));
    std::fs::write(dir.join(&name), &bytes).unwrap();
    std::fs::write(
        dir.join("checksums.txt"),
        format!(
            "{}  other.tar.gz\n{}  {name}\n",
            "0".repeat(64),
            sha256_hex(&bytes)
        ),
    )
    .unwrap();
    let options = SourceOptions {
        file: None,
        dir: Some(dir.clone()),
        max_bytes: 1 << 20,
    };
    let prepared = prepare(triple, &options).unwrap();
    assert_eq!(prepared.origin, Origin::Directory);
    assert_eq!(prepared.version.as_deref(), Some(VERSION));
    assert_eq!(unpacked(&prepared), ENGINE);

    std::fs::write(
        dir.join("checksums.txt"),
        format!("{}  {name}\n", "1".repeat(64)),
    )
    .unwrap();
    assert_eq!(
        prepare(triple, &options).unwrap_err().code(),
        ErrorCode::HashMismatch
    );
    std::fs::write(dir.join("checksums.txt"), "").unwrap();
    assert_eq!(
        prepare(triple, &options).unwrap_err().code(),
        ErrorCode::NotFound
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Covers the case: without a source the error names the archive to download.
#[test]
fn without_a_source_the_error_names_the_archive() {
    let options = SourceOptions {
        file: None,
        dir: None,
        max_bytes: 1 << 20,
    };
    let error = prepare(foreign_triple(), &options).unwrap_err();
    assert_eq!(error.code(), ErrorCode::ExternalMissing);
    assert_eq!(error.problem.as_deref(), Some("engine_not_available"));
    assert!(error.message.contains(&archive_name(foreign_triple())));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
