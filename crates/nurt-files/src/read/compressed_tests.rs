// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-files/src/read/compressed_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (compressed_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::io::Write;

use super::*;

fn compress(algorithm: Algorithm, data: &[u8]) -> Vec<u8> {
    let mut encoder = codec::encoder(algorithm, None, Vec::new()).unwrap();
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

fn sample_text() -> Vec<u8> {
    b"line of a log file\n".repeat(500)
}

#[test]
fn every_automatic_format_round_trips_and_is_recognised() {
    let names = ["a.log.gz", "a.log.zst", "a.log.xz", "a.log.bz2"];
    for (algorithm, name) in AUTO_ALGORITHMS.into_iter().zip(names) {
        let compressed = compress(algorithm, &sample_text());
        assert_eq!(
            compression_of(name, &compressed[..SIGNATURE_LEN]),
            Some(algorithm)
        );
        assert_eq!(
            read_limited(algorithm, &compressed[..], u64::MAX).unwrap(),
            sample_text(),
            "{name}"
        );
    }
}

#[test]
fn lz4_and_mismatched_extensions_are_not_decompressed() {
    let lz4 = compress(Algorithm::Lz4, b"data");
    assert_eq!(compression_of("a.lz4", &lz4), None);
    let gzip = compress(Algorithm::Gzip, b"data");
    assert_eq!(compression_of("a.zst", &gzip), None);
    assert_eq!(compression_of("archive", &gzip), None);
    assert_eq!(compression_of("A.GZ", &gzip), Some(Algorithm::Gzip));
}

#[test]
fn decompressed_names_drop_extension() {
    assert_eq!(
        decompressed_name("dir/app.log.zst").as_deref(),
        Some("dir/app.log")
    );
    assert_eq!(decompressed_name("data.txz").as_deref(), Some("data.tar"));
    assert_eq!(decompressed_name(".gz"), None);
    assert_eq!(decompressed_name("dir/.gz"), None);
    assert_eq!(decompressed_name("gz"), None);
}

#[test]
fn output_at_limit_is_accepted_and_beyond_is_rejected() {
    let compressed = compress(Algorithm::Zstd, &[0; 4096]);
    assert_eq!(
        read_limited(Algorithm::Zstd, &compressed[..], 4096)
            .unwrap()
            .len(),
        4096
    );
    let error = read_limited(Algorithm::Zstd, &compressed[..], 4095).unwrap_err();
    assert!(matches!(error, DecompressError::Limit { limit: 4095 }));
    assert_eq!(error.code(), ErrorCode::Limit);
    assert!(error.to_string().contains("decompress: none"));
}

#[test]
fn expansion_bomb_stops_at_limit() {
    let bomb = compress(Algorithm::Bzip2, &vec![0; 8 * 1024 * 1024]);
    let mut reader = DecompressedReader::new(Algorithm::Bzip2, &bomb[..], 1000).unwrap();
    let mut output = Vec::new();
    let error = reader.read_to_end(&mut output).unwrap_err();
    assert_eq!(output.len(), 1000);
    assert_eq!(reader.produced(), reader.limit());
    assert!(matches!(
        DecompressError::from_io(error),
        DecompressError::Limit { limit: 1000 }
    ));
    assert!(format!("{reader:?}").contains("limit: 1000"));
}

#[test]
fn damaged_and_truncated_data_is_corrupt() {
    let compressed = compress(Algorithm::Gzip, &sample_text());
    let mut damaged = compressed.clone();
    for byte in &mut damaged[12..40] {
        *byte ^= 0xa5;
    }
    let truncated = &compressed[..compressed.len() / 2];
    for data in [&damaged[..], truncated] {
        let error = read_limited(Algorithm::Gzip, data, u64::MAX).unwrap_err();
        assert!(matches!(error, DecompressError::Corrupt { .. }), "{error}");
        assert_eq!(error.code(), ErrorCode::Format);
    }
    let error = read_limited(Algorithm::Xz, &b"\xfd7zXZ\x00garbage"[..], u64::MAX).unwrap_err();
    assert!(matches!(error, DecompressError::Corrupt { .. }), "{error}");
}

#[test]
fn failure_of_source_is_io_error() {
    struct Failing;
    impl Read for Failing {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "access denied",
            ))
        }
    }
    for algorithm in AUTO_ALGORITHMS {
        let error = DecompressedReader::new(algorithm, Failing, u64::MAX)
            .and_then(|mut reader| {
                reader
                    .read_to_end(&mut Vec::new())
                    .map_err(DecompressError::from_io)
            })
            .unwrap_err();
        match &error {
            DecompressError::Io(inner) => {
                assert_eq!(inner.kind(), io::ErrorKind::PermissionDenied);
            }
            other => panic!("{}: {other}", algorithm.name()),
        }
        assert_eq!(error.code(), ErrorCode::Io);
        assert!(std::error::Error::source(&error).is_some());
    }
}

#[test]
fn empty_buffer_reads_nothing() {
    let compressed = compress(Algorithm::Gzip, b"abc");
    let mut reader = DecompressedReader::new(Algorithm::Gzip, &compressed[..], 10).unwrap();
    assert_eq!(reader.read(&mut []).unwrap(), 0);
    assert_eq!(reader.produced(), 0);
}

#[test]
fn error_without_inner_value_is_corrupt() {
    let error = DecompressError::from_io(io::ErrorKind::UnexpectedEof.into());
    assert!(matches!(error, DecompressError::Corrupt { .. }));
    assert!(std::error::Error::source(&error).is_none());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
