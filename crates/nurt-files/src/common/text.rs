// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::common::text
// Responsibility:   Reading text files and writing changed text in their original form.
// Dependencies:     nurt_contracts, nurt_testkit, nurt_text
// Author:           Danaco Official
// Version:          0.1.12, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reading text files and writing changed text in their original form.
//!
//! A command that changes text reads the file with [`read_text`], computes
//! the new text, and writes it with [`write_text_preserving`]: the encoding,
//! the byte order mark and the line endings of the original are kept, so
//! only the intended change reaches the file. A character the encoding
//! cannot represent fails with `E_ENCODING` before anything is written.

use std::io::Read;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, ContentHash, Etag, FileKind, FileMeta, Follow, Fs};
use nurt_contracts::log::{
    Applied, Expect, Mutation, MutationTx, TargetAction, TargetIndex, TargetPath, TargetSpec,
};
use nurt_contracts::record::{self, Change, ChangeAction};
use nurt_contracts::services::{LineEnding, TextCodecService, TextEncoding};
use nurt_contracts::stage::ExecCtx;
use nurt_contracts::value::Size;
use nurt_text::TextCodec;
use nurt_text::codec::{decode, encode};
use nurt_text::codec_service::line_ending;
use nurt_text::eol;
use nurt_text::hash::content_hash;

use super::params::EncodingParam;
use super::path::path_field;

/// Text file read for a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextFile {
    /// File: the path given, or for a link the file the link names.
    pub path: AbsPath,
    /// Metadata of the file at `path`; the source of the entity tag that the
    /// log checks.
    pub meta: FileMeta,
    /// Metadata of the path as given, a link in the last component not
    /// followed, as `read`, `info` and [`observe`](super::etag::observe)
    /// report it; the same as `meta` unless the path is a link.
    pub entry: FileMeta,
    /// Size of the content in bytes.
    pub size: u64,
    /// SHA-256 hash of the bytes read.
    pub hash: ContentHash,
    /// Decoded text, without the byte order mark.
    pub text: String,
    /// Encoding of the file.
    pub encoding: TextEncoding,
    /// Line endings of the file.
    pub line_ending: LineEnding,
}

impl TextFile {
    /// Entity tag of the file as read, with the hash of the content read.
    #[must_use]
    pub fn etag(&self) -> Etag {
        Etag {
            hash: Some(self.hash),
            ..self.meta.etag()
        }
    }

    /// Entity tag of the path as given, with the hash of the content read:
    /// the tag that `read` reports for the path, and so the tag that
    /// `if_match` and the tags of input records are checked against.
    #[must_use]
    pub fn entry_etag(&self) -> Etag {
        Etag {
            hash: Some(self.hash),
            ..self.entry.etag()
        }
    }

    /// Declaration of the file as a modified target that must still have the
    /// tag it had when it was read.
    #[must_use]
    pub fn target(&self) -> TargetSpec {
        TargetSpec {
            path: TargetPath::Fs(self.path.clone()),
            action: TargetAction::Modify,
            expect: Expect::Etag(self.etag()),
            size_hint: Some(self.size),
        }
    }
}

/// Codec with the legacy encodings of the configuration key
/// `text.legacy_encodings`.
#[must_use]
pub fn text_codec(ctx: &ExecCtx) -> TextCodec {
    TextCodec::with_legacy_encodings(&ctx.config().text.legacy_encodings)
}

/// Reads a whole file as text.
///
/// With [`EncodingParam::Auto`] the encoding is detected; with a named
/// encoding the file is decoded in it, and a byte order mark of that
/// encoding at the start is recognised.
///
/// # Errors
///
/// Fails with `E_STAGE_FAILED` when the context has no file system, with the
/// errors of the file system (`E_NOT_FOUND`, `E_PERMISSION`, `E_IO`), with
/// `E_LIMIT` when the file is larger than
/// [`Limits::max_file_bytes_text`](nurt_contracts::stage::Limits), with
/// `E_BINARY` when detection finds binary content and with `E_ENCODING` when
/// the content is not valid in the encoding.
pub fn read_text(ctx: &ExecCtx, path: &AbsPath, encoding: EncodingParam) -> Result<TextFile> {
    let fs = ctx.require_fs()?;
    let (path, entry) = &through_link(fs, path)?;
    let meta = fs.metadata(path, Follow::NoFollow)?;
    let bytes = read_limited(fs, path, ctx.limits().max_file_bytes_text)?;
    let encoding = match encoding {
        EncodingParam::Auto => text_codec(ctx)
            .detect(&bytes)
            .encoding
            .ok_or_else(|| binary_error(path))?,
        EncodingParam::Codec(codec) => {
            codec.text_encoding(codec.bom().is_some_and(|bom| bytes.starts_with(bom)))
        }
    };
    let text = decode(&bytes, &encoding)
        .map_err(|error| error.into_error(Some(&path.to_language_string())))?;
    Ok(TextFile {
        path: path.clone(),
        meta,
        entry: entry.clone(),
        size: byte_count(bytes.len()),
        hash: content_hash(&bytes),
        line_ending: line_ending(&bytes, &encoding),
        text,
        encoding,
    })
}

/// The file a path names: the path itself, or for a link the file the link
/// names, with the metadata of the path as given. A change through a link is
/// made at that file and the log checks that file, so the content, its tag
/// and its target all describe it; the tag given by the caller names the
/// path as given.
fn through_link(fs: &dyn Fs, path: &AbsPath) -> Result<(AbsPath, FileMeta)> {
    let meta = fs.metadata(path, Follow::NoFollow)?;
    if matches!(meta.kind, FileKind::Symlink | FileKind::Junction) {
        Ok((fs.real_path(path)?, meta))
    } else {
        Ok((path.clone(), meta))
    }
}

/// Bytes read at a time from the start of a file by [`read_text_head`].
const HEAD_CHUNK: usize = 64 * 1024;

/// Label of UTF-8 in [`TextEncoding::label`].
const UTF8_LABEL: &str = "utf-8";

/// Reads the start of a file as text: whole lines, at least `lines` of them
/// when the file has so many, without reading the rest of a large file.
///
/// The result is the start of the file, cut after a line ending, so that the
/// text, the hash and the line endings describe what was read; a file that
/// ends within the bytes read is read whole, as by [`read_text`]. A file that
/// is not UTF-8 is read whole, because the line ending of other encodings is
/// not a byte of its own.
///
/// # Errors
///
/// Fails as [`read_text`].
pub fn read_text_head(ctx: &ExecCtx, path: &AbsPath, lines: u64) -> Result<TextFile> {
    let fs = ctx.require_fs()?;
    let (path, entry) = &through_link(fs, path)?;
    let meta = fs.metadata(path, Follow::NoFollow)?;
    let limit = ctx.limits().max_file_bytes_text;
    let mut handle = fs.open_read(path)?;
    let size = handle.meta()?.size;
    if size > limit {
        return Err(limit_error(path, size, limit));
    }
    let failed = |error: std::io::Error| {
        Error::new(ErrorCode::Io, format!("reading `{path}` failed: {error}"))
    };
    let mut bytes = Vec::new();
    let mut chunk = vec![0_u8; HEAD_CHUNK];
    let mut line_endings = 0_u64;
    while line_endings < lines {
        let read = handle.read(&mut chunk).map_err(failed)?;
        if read == 0 {
            break;
        }
        let piece = chunk.get(..read).unwrap_or_default();
        line_endings += byte_count(piece.iter().filter(|byte| **byte == b'\n').count());
        bytes.extend_from_slice(piece);
    }
    if byte_count(bytes.len()) < size {
        let cut = bytes
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map_or(0, |at| at + 1);
        bytes.truncate(cut);
    }
    let encoding = text_codec(ctx)
        .detect(&bytes)
        .encoding
        .ok_or_else(|| binary_error(path))?;
    if encoding.label != UTF8_LABEL && byte_count(bytes.len()) < size {
        return read_text(ctx, path, EncodingParam::Auto);
    }
    let text = decode(&bytes, &encoding)
        .map_err(|error| error.into_error(Some(&path.to_language_string())))?;
    Ok(TextFile {
        path: path.clone(),
        meta,
        entry: entry.clone(),
        size,
        hash: content_hash(&bytes),
        line_ending: line_ending(&bytes, &encoding),
        text,
        encoding,
    })
}

/// Reads the file up to the size limit.
fn read_limited(fs: &dyn Fs, path: &AbsPath, limit: u64) -> Result<Vec<u8>> {
    let mut handle = fs.open_read(path)?;
    let size = handle.meta()?.size;
    if size > limit {
        return Err(limit_error(path, size, limit));
    }
    let mut bytes = Vec::new();
    if let Some(mapped) = handle.as_bytes() {
        bytes.extend_from_slice(mapped);
    } else {
        handle
            .by_ref()
            .take(limit.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|error| {
                Error::new(ErrorCode::Io, format!("reading `{path}` failed: {error}"))
            })?;
    }
    let read = byte_count(bytes.len());
    if read > limit {
        return Err(limit_error(path, read, limit));
    }
    Ok(bytes)
}

/// Converts the length to an unsigned number, saturating at the maximum.
fn byte_count(length: usize) -> u64 {
    u64::try_from(length).unwrap_or(u64::MAX)
}

/// Builds the error of a file larger than the limit.
fn limit_error(path: &AbsPath, size: u64, limit: u64) -> Error {
    Error::new(
        ErrorCode::Limit,
        format!(
            "`{path}` has {size} bytes, more than the {limit} bytes read as text: read a range of lines instead"
        ),
    )
    .with_expected(serde_json::json!(limit))
    .with_actual(serde_json::json!(size))
}

/// Builds the error of a binary file.
fn binary_error(path: &AbsPath) -> Error {
    Error::new(
        ErrorCode::Binary,
        format!("`{path}` has binary content, not text"),
    )
    .with_detail("path", serde_json::Value::from(path.to_language_string()))
}

/// Encodes new text of a file read with [`read_text`] in the form of the
/// original: its encoding and byte order mark, and its line endings as
/// restored by [`eol::preserve`].
///
/// # Errors
///
/// Fails with `E_ENCODING` at the first character the encoding of the
/// original cannot represent; the error carries the location in the new
/// text and a `convert` call as the fix.
pub fn encode_preserving(new_text: &str, original: &TextFile) -> Result<Vec<u8>> {
    let text = eol::preserve(&original.text, new_text);
    encode(&text, &original.encoding)
        .map_err(|error| error.into_error(Some(&original.path.to_language_string())))
}

/// Writes new text of a file read with [`read_text`] through the
/// transaction, in the form of the original ([`encode_preserving`]).
///
/// `target` is the index of the file declared with [`TextFile::target`] (or
/// another declaration that writes content) in this transaction.
///
/// # Errors
///
/// Fails as [`encode_preserving`], before the transaction is used, and with
/// the errors of [`MutationTx::apply`], for example `E_STALE` when the file
/// changed since it was read.
pub fn write_text_preserving(
    tx: &mut dyn MutationTx,
    target: TargetIndex,
    new_text: &str,
    original: &TextFile,
) -> Result<Applied> {
    let bytes = encode_preserving(new_text, original)?;
    tx.apply(target, Mutation::WriteBytes(bytes))
}

/// `change` record of a text file rewritten with `written`, the bytes
/// returned by [`encode_preserving`]: sizes, encodings, line endings and byte
/// order marks before and after.
#[must_use]
pub fn text_change(original: &TextFile, written: &[u8]) -> Change {
    Change {
        size_before: Some(Size::from_bytes(original.size)),
        size_after: Some(Size::from_bytes(byte_count(written.len()))),
        encoding_before: Some(original.encoding.label.clone()),
        encoding_after: Some(original.encoding.label.clone()),
        line_ending_before: Some(record_line_ending(original.line_ending)),
        line_ending_after: Some(record_line_ending(line_ending(written, &original.encoding))),
        bom_before: Some(original.encoding.bom),
        bom_after: Some(original.encoding.bom),
        ..Change::new(path_field(&original.path), ChangeAction::Modify)
    }
}

/// Line endings as the value of a record field.
#[must_use]
pub fn record_line_ending(ending: LineEnding) -> record::LineEnding {
    match ending {
        LineEnding::Lf => record::LineEnding::Lf,
        LineEnding::CrLf => record::LineEnding::Crlf,
        LineEnding::Cr => record::LineEnding::Cr,
        LineEnding::None => record::LineEnding::None,
        _ => record::LineEnding::Mixed,
    }
}

#[cfg(test)]
#[path = "tests/text.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
