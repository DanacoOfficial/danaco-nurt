// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-archive/src/decompress_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (decompress_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::codec::ALGORITHMS;
use crate::compress::compress;

fn pack(algorithm: Algorithm, data: &[u8]) -> Vec<u8> {
    let mut packed = Vec::new();
    compress(algorithm, None, data, &mut packed).unwrap();
    packed
}

fn noise(len: usize) -> Vec<u8> {
    let mut state = 0x9e37_79b9_u32;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            num_traits::AsPrimitive::<u8>::as_(state >> 16)
        })
        .collect()
}

#[test]
fn strips_the_extension_and_reports_the_algorithm() {
    let cases = [
        ("a.txt.gz", "a.txt", Algorithm::Gzip),
        ("a.txt.zst", "a.txt", Algorithm::Zstd),
        ("a.txt.xz", "a.txt", Algorithm::Xz),
        ("a.txt.bz2", "a.txt", Algorithm::Bzip2),
        ("a.txt.lz4", "a.txt", Algorithm::Lz4),
        ("A.TXT.GZ", "A.TXT", Algorithm::Gzip),
    ];
    for (input, name, algorithm) in cases {
        assert_eq!(
            decompressed_name(input),
            Some((name.to_string(), algorithm))
        );
    }
}

#[test]
fn expands_short_tar_extensions() {
    let cases = [
        ("a.tgz", Algorithm::Gzip),
        ("a.tzst", Algorithm::Zstd),
        ("a.txz", Algorithm::Xz),
        ("a.tbz2", Algorithm::Bzip2),
    ];
    for (input, algorithm) in cases {
        assert_eq!(
            decompressed_name(input),
            Some(("a.tar".to_string(), algorithm))
        );
    }
}

#[test]
fn refuses_names_without_a_usable_extension() {
    for name in ["", "plain", "a.txt", ".gz", "a.", "gz"] {
        assert_eq!(decompressed_name(name), None, "{name:?}");
    }
}

#[test]
fn removes_only_the_last_extension() {
    assert_eq!(
        decompressed_name("a.gz.gz"),
        Some(("a.gz".to_string(), Algorithm::Gzip))
    );
}

#[test]
fn round_trips_every_algorithm_by_detection() {
    let data = noise(30_000);
    for algorithm in ALGORITHMS {
        let packed = pack(algorithm, &data);
        let mut plain = Vec::new();
        let result = decompress(packed.as_slice(), &mut plain, None).unwrap();
        assert_eq!(plain, data, "{}", algorithm.name());
        assert_eq!(result.algorithm, algorithm);
        assert_eq!(result.bytes_in, packed.len() as u64);
        assert_eq!(result.bytes_out, data.len() as u64);
    }
}

#[test]
fn round_trips_every_level() {
    let data = noise(4_000);
    for algorithm in ALGORITHMS {
        let (low, high) = algorithm.level_range();
        for level in low..=high {
            let mut packed = Vec::new();
            compress(algorithm, Some(level), data.as_slice(), &mut packed).unwrap();
            let mut plain = Vec::new();
            decompress(packed.as_slice(), &mut plain, None).unwrap();
            assert_eq!(plain, data, "{} level {level}", algorithm.name());
        }
    }
}

#[test]
fn rejects_unrecognised_content() {
    for input in [&b""[..], b"plain text", b"\x1f"] {
        let error = decompress(input, Vec::new(), None).unwrap_err();
        assert!(matches!(error, Error::Format(_)), "{input:?}");
    }
}

#[test]
fn reports_corrupt_data_as_format_error() {
    let data = noise(8_000);
    for algorithm in ALGORITHMS {
        let mut packed = pack(algorithm, &data);
        let middle = packed.len() / 2;
        packed[middle] ^= 0xff;
        let error = decompress(packed.as_slice(), Vec::new(), None).unwrap_err();
        assert!(matches!(error, Error::Format(_)), "{}", algorithm.name());
    }
}

#[test]
fn reports_truncated_data_as_format_error() {
    let data = noise(8_000);
    for algorithm in ALGORITHMS {
        let packed = pack(algorithm, &data);
        let cut = &packed[..packed.len() - 5];
        let error = decompress(cut, Vec::new(), None).unwrap_err();
        assert!(matches!(error, Error::Format(_)), "{}", algorithm.name());
    }
}

#[test]
fn enforces_the_output_limit() {
    let bomb = vec![0u8; 2 * 1024 * 1024];
    for algorithm in ALGORITHMS {
        let packed = pack(algorithm, &bomb);
        let error = decompress(packed.as_slice(), Vec::new(), Some(1024)).unwrap_err();
        assert!(
            matches!(error, Error::Limit { limit: 1024 }),
            "{}",
            algorithm.name()
        );
    }
}

#[test]
fn accepts_output_of_exactly_the_limit() {
    let data = vec![3u8; 5_000];
    let packed = pack(Algorithm::Gzip, &data);
    let mut plain = Vec::new();
    decompress(packed.as_slice(), &mut plain, Some(5_000)).unwrap();
    assert_eq!(plain, data);
}

#[test]
fn decodes_concatenated_members() {
    for algorithm in ALGORITHMS {
        let mut packed = pack(algorithm, b"first;");
        packed.extend(pack(algorithm, b"second"));
        let mut plain = Vec::new();
        decompress(packed.as_slice(), &mut plain, None).unwrap();
        assert_eq!(plain, b"first;second", "{}", algorithm.name());
    }
}

#[test]
fn reports_input_read_failure_as_io_error() {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("device removed"))
        }
    }
    let prefix = pack(Algorithm::Gzip, &noise(1_000));
    let input = Cursor::new(prefix[..10].to_vec()).chain(Broken);
    let error = decompress(input, Vec::new(), None).unwrap_err();
    assert!(matches!(error, Error::Io(_)));
}

#[test]
fn reports_output_write_failure_as_io_error() {
    struct Broken;
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("disk full"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let packed = pack(Algorithm::Zstd, b"content");
    let error = decompress(packed.as_slice(), Broken, None).unwrap_err();
    assert!(matches!(error, Error::Io(_)));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
