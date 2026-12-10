// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-archive::decompress
// Responsibility:   Whole-stream decompression, detection of the algorithm and the names of decompressed files.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Whole-stream decompression, detection of the algorithm and the names of
//! decompressed files.

use std::io::{self, Cursor, Read, Write};

use crate::codec::{self, Algorithm, Error};

/// Number of leading bytes that identify every supported algorithm.
const SIGNATURE_LEN: usize = 6;

/// Size of the buffer used to move decompressed data to the output.
const COPY_BUFFER_LEN: usize = 64 * 1024;

/// Extensions that stand for a tar archive compressed with one algorithm.
const TAR_SHORT_EXTENSIONS: [&str; 4] = ["tgz", "tzst", "txz", "tbz2"];

/// Result of a successful decompression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decompressed {
    /// Algorithm of the input stream.
    pub algorithm: Algorithm,
    /// Number of compressed bytes consumed from the input.
    pub bytes_in: u64,
    /// Number of bytes written to the output.
    pub bytes_out: u64,
}

/// Returns the name of the decompressed form of `file_name` and the algorithm
/// its extension denotes.
///
/// The extension is compared without regard to case. The short forms `tgz`,
/// `tzst`, `txz` and `tbz2` are replaced by `tar`. Returns `None` when the
/// extension is not one of the supported algorithms or when nothing remains
/// of the name after removing it.
///
/// # Examples
///
/// ```
/// use nurt_archive::codec::Algorithm;
/// use nurt_archive::decompress::decompressed_name;
///
/// assert_eq!(decompressed_name("log.txt.gz"), Some(("log.txt".to_string(), Algorithm::Gzip)));
/// assert_eq!(decompressed_name("src.tgz"), Some(("src.tar".to_string(), Algorithm::Gzip)));
/// assert_eq!(decompressed_name(".gz"), None);
/// ```
/// The example shows the use of `decompressed_name`.
pub fn decompressed_name(file_name: &str) -> Option<(String, Algorithm)> {
    let (stem, extension) = file_name.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    let algorithm = Algorithm::from_extension(extension)?;
    let is_tar_short_form = TAR_SHORT_EXTENSIONS
        .iter()
        .any(|short| extension.eq_ignore_ascii_case(short));
    let name = if is_tar_short_form {
        format!("{stem}.tar")
    } else {
        stem.to_string()
    };
    Some((name, algorithm))
}

/// Identifies the algorithm of a stream and returns a reader that yields the
/// whole stream again.
///
/// At most six bytes are consumed from `input` and replayed by the returned
/// reader.
///
/// # Errors
///
/// Returns [`Error::Format`] when the content matches no supported algorithm
/// and [`Error::Io`] when reading fails.
///
/// # Examples
///
/// ```
/// use std::io::Read;
/// use nurt_archive::codec::Algorithm;
/// use nurt_archive::compress::compress;
/// use nurt_archive::decompress::sniff;
///
/// let mut packed = Vec::new();
/// compress(Algorithm::Zstd, None, &b"data"[..], &mut packed)?;
/// let (algorithm, mut replay) = sniff(packed.as_slice())?;
/// assert_eq!(algorithm, Algorithm::Zstd);
/// let mut all = Vec::new();
/// replay.read_to_end(&mut all)?;
/// assert_eq!(all, packed);
/// # Ok::<(), nurt_archive::codec::Error>(())
/// ```
/// The example shows the use of `sniff`.
pub fn sniff<R: Read>(mut input: R) -> Result<(Algorithm, impl Read), Error> {
    let mut prefix = Vec::with_capacity(SIGNATURE_LEN);
    (&mut input)
        .take(SIGNATURE_LEN as u64)
        .read_to_end(&mut prefix)?;
    let algorithm = codec::detect(&prefix).ok_or_else(|| {
        Error::Format(
            "content matches no supported algorithm; name the algorithm explicitly".to_string(),
        )
    })?;
    Ok((algorithm, Cursor::new(prefix).chain(input)))
}

/// Decompresses `input` into `output`, taking the algorithm from the content.
///
/// Concatenated members are decoded as one stream. With a `limit`, output
/// beyond that many bytes is refused.
///
/// # Errors
///
/// Returns [`Error::Format`] for unrecognised, corrupt or truncated data,
/// [`Error::Limit`] when the output would exceed `limit` and [`Error::Io`]
/// when reading the input or writing the output fails.
///
/// # Examples
///
/// ```
/// use nurt_archive::codec::Algorithm;
/// use nurt_archive::compress::compress;
/// use nurt_archive::decompress::decompress;
///
/// let mut packed = Vec::new();
/// compress(Algorithm::Xz, None, &b"payload"[..], &mut packed)?;
/// let mut plain = Vec::new();
/// let result = decompress(packed.as_slice(), &mut plain, None)?;
/// assert_eq!(plain, b"payload");
/// assert_eq!(result.algorithm, Algorithm::Xz);
/// # Ok::<(), nurt_archive::codec::Error>(())
/// ```
/// The example shows the use of `decompress`.
pub fn decompress<R: Read + Send, W: Write>(
    input: R,
    output: W,
    limit: Option<u64>,
) -> Result<Decompressed, Error> {
    let (algorithm, replay) = sniff(input)?;
    decompress_as(algorithm, replay, output, limit)
}

/// Decompresses `input` into `output` as a stream of the given algorithm.
///
/// # Errors
///
/// Fails like [`decompress`], except that the algorithm is not detected.
pub fn decompress_as<R: Read + Send, W: Write>(
    algorithm: Algorithm,
    input: R,
    mut output: W,
    limit: Option<u64>,
) -> Result<Decompressed, Error> {
    let mut source = TrackedReader {
        inner: input,
        consumed: 0,
        failed: false,
    };
    let result = copy_decoded(algorithm, &mut source, &mut output, limit);
    match result {
        Ok(bytes_out) => Ok(Decompressed {
            algorithm,
            bytes_in: source.consumed,
            bytes_out,
        }),
        Err(CopyError::Output(error)) => Err(Error::Io(error)),
        Err(CopyError::Decode(error)) => Err(classify(error, source.failed, limit)),
    }
}

enum CopyError {
    Decode(io::Error),
    Output(io::Error),
}

/// Copies the decoded content of the input to the output within the limit.
fn copy_decoded<R: Read + Send, W: Write>(
    algorithm: Algorithm,
    input: &mut TrackedReader<R>,
    output: &mut W,
    limit: Option<u64>,
) -> Result<u64, CopyError> {
    let decoder = codec::decoder(algorithm, input).map_err(CopyError::Decode)?;
    let mut reader: Box<dyn Read + '_> = match limit {
        Some(limit) => Box::new(codec::limited(decoder, limit)),
        None => decoder,
    };
    let mut buffer = vec![0u8; COPY_BUFFER_LEN];
    let mut total = 0u64;
    loop {
        let count = match reader.read(&mut buffer) {
            Ok(0) => return Ok(total),
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(CopyError::Decode(error)),
        };
        output
            .write_all(buffer.get(..count).unwrap_or_default())
            .map_err(CopyError::Output)?;
        total += count as u64;
    }
}

/// Classifies the error as an input failure, a limit violation or a format error.
fn classify(error: io::Error, input_failed: bool, limit: Option<u64>) -> Error {
    if codec::is_limit_exceeded(&error) {
        return Error::Limit {
            limit: limit.unwrap_or_default(),
        };
    }
    if input_failed {
        return Error::Io(error);
    }
    Error::Format(error.to_string())
}

struct TrackedReader<R> {
    inner: R,
    consumed: u64,
    failed: bool,
}

impl<R: Read> Read for TrackedReader<R> {
    /// Reads from the inner reader and counts the consumed bytes.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.inner.read(buf) {
            Ok(count) => {
                self.consumed += count as u64;
                Ok(count)
            }
            Err(error) => {
                if error.kind() != io::ErrorKind::Interrupted {
                    self.failed = true;
                }
                Err(error)
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/decompress.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
