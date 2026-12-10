// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-programs/src/sources/tests/mod.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
#[cfg(unix)]
use nurt_contracts::env::Os;

#[test]
fn compression_from_name() {
    assert_eq!(Compression::of("ls.1.gz"), (Compression::Gzip, "ls.1"));
    assert_eq!(Compression::of("ls.1.zst"), (Compression::Zstd, "ls.1"));
    assert_eq!(Compression::of("ls.1"), (Compression::None, "ls.1"));
}

#[test]
fn bin_dir_membership() {
    assert!(in_bin_dir("/usr/bin/ls"));
    assert!(!in_bin_dir("/usr/lib/x/ls"));
    assert!(!in_bin_dir("/usr/bin/"));
}

#[test]
fn normalize_resolves_parent_components() {
    assert_eq!(
        normalize(Path::new("/usr/bin/../lib/./x")),
        PathBuf::from("/usr/lib/x")
    );
}

#[cfg(unix)]
#[test]
fn resolve_links_follows_absolute_targets_below_root() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let env = HostEnv::new(Os::Linux).with_root(dir.path());
    std::fs::create_dir_all(dir.path().join("usr/bin")).unwrap_or_default();
    std::fs::write(dir.path().join("usr/bin/vim"), b"").unwrap_or_default();
    std::os::unix::fs::symlink("/usr/bin", dir.path().join("bin")).unwrap_or_default();
    std::os::unix::fs::symlink("/usr/bin/vim", dir.path().join("usr/bin/vi")).unwrap_or_default();
    assert_eq!(
        resolve_links(&env, Path::new("/usr/bin/vi")),
        Some(PathBuf::from("/usr/bin/vim"))
    );
    assert_eq!(
        canonical_dir_path(&env, Path::new("/bin/vi")),
        PathBuf::from("/usr/bin/vi")
    );
    std::os::unix::fs::symlink("loop", dir.path().join("loop")).unwrap_or_default();
    assert_eq!(resolve_links(&env, Path::new("/loop")), None);
}

/// Reader that counts the bytes taken from it.
struct Counting<'a> {
    data: &'a [u8],
    taken: usize,
}

impl Read for Counting<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let count = self.data.len().min(buffer.len());
        buffer[..count].copy_from_slice(&self.data[..count]);
        self.data = &self.data[count..];
        self.taken += count;
        Ok(count)
    }
}

#[test]
fn decompress_reader_stops_reading_at_the_limit() {
    use std::io::Write;
    let mut state = 0x9e37_79b9_u32;
    let noise: Vec<u8> = (0..2 * 1024 * 1024)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect();
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(&noise).unwrap_or_default();
    let packed = encoder.finish().unwrap_or_default();
    assert!(packed.len() > 1024 * 1024);
    let mut source = Counting {
        data: &packed,
        taken: 0,
    };
    let head = decompress_reader(&mut source, Compression::Gzip, 1024).unwrap_or_default();
    assert_eq!(head, &noise[..1024]);
    assert!(source.taken < 256 * 1024, "{} bytes read", source.taken);
}

#[test]
fn decompress_round_trip_and_limit() {
    use std::io::Write;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(b"hello world").unwrap_or_default();
    let packed = encoder.finish().unwrap_or_default();
    assert_eq!(
        decompress(&packed, Compression::Gzip, 5).unwrap_or_default(),
        b"hello"
    );
    assert_eq!(
        decompress(b"abc", Compression::None, 10).unwrap_or_default(),
        b"abc"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
