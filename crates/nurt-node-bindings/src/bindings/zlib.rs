// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/zlib.rs
// Responsibility:   The internalBinding('zlib') binding: deflate, inflate, gzip and gunzip engines, CRC-32 and the zlib constants.
// Dependencies:     nurt_js, flate2, crc32fast, crate::environment, crate::registry
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `zlib` binding.
//!
//! `new Zlib(mode)` is the engine of `lib/zlib.js` for the modes `DEFLATE`
//! (1), `INFLATE` (2), `GZIP` (3), `GUNZIP` (4), `DEFLATERAW` (5),
//! `INFLATERAW` (6) and `UNZIP` (7):
//!
//! * `init(windowBits, level, memLevel, strategy, writeState, callback,
//!   dictionary, rejectGarbageAfterEnd)` keeps the `Uint32Array` `writeState`
//!   and the callback;
//! * `writeSync(flush, input, inOff, inLen, output, outOff, outLen)` runs the
//!   engine and stores the free output bytes and the unread input bytes in
//!   `writeState[0]` and `writeState[1]`; `write(...)` does the same and calls
//!   the callback in the pending phase;
//! * a failure calls `onerror(message, errno, code)` (`Z_DATA_ERROR` for
//!   corrupt data);
//! * `reset()`, `params(level, strategy)`, `close()`.
//!
//! A gzip stream gets the 10-byte header and the CRC-32 and size trailer;
//! gunzip reads concatenated members. `UNZIP` detects gzip or zlib from the
//! first two bytes. The binding fills `internalBinding('constants').zlib`
//! with the values of Node. Brotli and Zstandard engines are not
//! implemented: their `init` throws `ERR_ZLIB_INITIALIZATION_FAILED`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};
use nurt_js::{
    CallInfo, ClassSpec, ErrorKind, JsResult, MemberSpec, Persistent, Scope, ScopeExt, Value,
    ValueKind, native_fn,
};

use crate::environment::Environment;

const DEFLATE: u32 = 1;
const INFLATE: u32 = 2;
const GZIP: u32 = 3;
const GUNZIP: u32 = 4;
const DEFLATERAW: u32 = 5;
const INFLATERAW: u32 = 6;
const UNZIP: u32 = 7;
const Z_FINISH: u32 = 4;
const Z_DATA_ERROR: i32 = -3;
const Z_BUF_ERROR: i32 = -5;

/// The constants of `internalBinding('constants').zlib`.
const CONSTANTS: &[(&str, f64)] = &[
    ("Z_NO_FLUSH", 0.0),
    ("Z_PARTIAL_FLUSH", 1.0),
    ("Z_SYNC_FLUSH", 2.0),
    ("Z_FULL_FLUSH", 3.0),
    ("Z_FINISH", 4.0),
    ("Z_BLOCK", 5.0),
    ("Z_OK", 0.0),
    ("Z_STREAM_END", 1.0),
    ("Z_NEED_DICT", 2.0),
    ("Z_ERRNO", -1.0),
    ("Z_STREAM_ERROR", -2.0),
    ("Z_DATA_ERROR", -3.0),
    ("Z_MEM_ERROR", -4.0),
    ("Z_BUF_ERROR", -5.0),
    ("Z_VERSION_ERROR", -6.0),
    ("Z_NO_COMPRESSION", 0.0),
    ("Z_BEST_SPEED", 1.0),
    ("Z_BEST_COMPRESSION", 9.0),
    ("Z_DEFAULT_COMPRESSION", -1.0),
    ("Z_FILTERED", 1.0),
    ("Z_HUFFMAN_ONLY", 2.0),
    ("Z_RLE", 3.0),
    ("Z_FIXED", 4.0),
    ("Z_DEFAULT_STRATEGY", 0.0),
    ("ZLIB_VERNUM", 4865.0),
    ("DEFLATE", 1.0),
    ("INFLATE", 2.0),
    ("GZIP", 3.0),
    ("GUNZIP", 4.0),
    ("DEFLATERAW", 5.0),
    ("INFLATERAW", 6.0),
    ("UNZIP", 7.0),
    ("BROTLI_DECODE", 8.0),
    ("BROTLI_ENCODE", 9.0),
    ("ZSTD_COMPRESS", 10.0),
    ("ZSTD_DECOMPRESS", 11.0),
    ("Z_MIN_WINDOWBITS", 8.0),
    ("Z_MAX_WINDOWBITS", 15.0),
    ("Z_DEFAULT_WINDOWBITS", 15.0),
    ("Z_MIN_CHUNK", 64.0),
    ("Z_MAX_CHUNK", f64::INFINITY),
    ("Z_DEFAULT_CHUNK", 16384.0),
    ("Z_MIN_MEMLEVEL", 1.0),
    ("Z_MAX_MEMLEVEL", 9.0),
    ("Z_DEFAULT_MEMLEVEL", 8.0),
    ("Z_MIN_LEVEL", -1.0),
    ("Z_MAX_LEVEL", 9.0),
    ("Z_DEFAULT_LEVEL", -1.0),
    ("BROTLI_OPERATION_PROCESS", 0.0),
    ("BROTLI_OPERATION_FLUSH", 1.0),
    ("BROTLI_OPERATION_FINISH", 2.0),
    ("BROTLI_OPERATION_EMIT_METADATA", 3.0),
    ("BROTLI_PARAM_MODE", 0.0),
    ("BROTLI_MODE_GENERIC", 0.0),
    ("BROTLI_MODE_TEXT", 1.0),
    ("BROTLI_MODE_FONT", 2.0),
    ("BROTLI_DEFAULT_MODE", 0.0),
    ("BROTLI_PARAM_QUALITY", 1.0),
    ("BROTLI_MIN_QUALITY", 0.0),
    ("BROTLI_MAX_QUALITY", 11.0),
    ("BROTLI_DEFAULT_QUALITY", 11.0),
    ("BROTLI_PARAM_LGWIN", 2.0),
    ("BROTLI_MIN_WINDOW_BITS", 10.0),
    ("BROTLI_MAX_WINDOW_BITS", 24.0),
    ("BROTLI_LARGE_MAX_WINDOW_BITS", 30.0),
    ("BROTLI_DEFAULT_WINDOW", 22.0),
    ("BROTLI_PARAM_LGBLOCK", 3.0),
    ("BROTLI_MIN_INPUT_BLOCK_BITS", 16.0),
    ("BROTLI_MAX_INPUT_BLOCK_BITS", 24.0),
    ("BROTLI_PARAM_DISABLE_LITERAL_CONTEXT_MODELING", 4.0),
    ("BROTLI_PARAM_SIZE_HINT", 5.0),
    ("BROTLI_PARAM_LARGE_WINDOW", 6.0),
    ("BROTLI_PARAM_NPOSTFIX", 7.0),
    ("BROTLI_PARAM_NDIRECT", 8.0),
    ("BROTLI_DECODER_RESULT_ERROR", 0.0),
    ("BROTLI_DECODER_RESULT_SUCCESS", 1.0),
    ("BROTLI_DECODER_RESULT_NEEDS_MORE_INPUT", 2.0),
    ("BROTLI_DECODER_RESULT_NEEDS_MORE_OUTPUT", 3.0),
    ("BROTLI_DECODER_PARAM_DISABLE_RING_BUFFER_REALLOCATION", 0.0),
    ("BROTLI_DECODER_PARAM_LARGE_WINDOW", 1.0),
    ("BROTLI_DECODER_NO_ERROR", 0.0),
    ("BROTLI_DECODER_SUCCESS", 1.0),
    ("BROTLI_DECODER_NEEDS_MORE_INPUT", 2.0),
    ("BROTLI_DECODER_NEEDS_MORE_OUTPUT", 3.0),
    ("ZSTD_e_continue", 0.0),
    ("ZSTD_e_flush", 1.0),
    ("ZSTD_e_end", 2.0),
    ("ZSTD_c_compressionLevel", 100.0),
    ("ZSTD_c_windowLog", 101.0),
    ("ZSTD_c_hashLog", 102.0),
    ("ZSTD_c_chainLog", 103.0),
    ("ZSTD_c_searchLog", 104.0),
    ("ZSTD_c_minMatch", 105.0),
    ("ZSTD_c_targetLength", 106.0),
    ("ZSTD_c_strategy", 107.0),
    ("ZSTD_c_enableLongDistanceMatching", 160.0),
    ("ZSTD_c_contentSizeFlag", 200.0),
    ("ZSTD_c_checksumFlag", 201.0),
    ("ZSTD_c_dictIDFlag", 202.0),
    ("ZSTD_c_nbWorkers", 400.0),
    ("ZSTD_d_windowLogMax", 100.0),
    ("ZSTD_CLEVEL_DEFAULT", 3.0),
];

/// Registers the binding.
pub fn register(scope: &mut dyn Scope, environment: &Environment, exports: Value) -> JsResult<()> {
    let constants = crate::registry::internal_binding(scope, environment, "constants")?;
    let table = scope.get_named(constants, "zlib")?;
    if matches!(scope.kind(table), ValueKind::Object) {
        for (name, value) in CONSTANTS {
            scope.set_number(table, name, *value)?;
        }
    }
    let zlib = scope.new_class(
        ClassSpec::new("Zlib", 1, native_fn(construct))
            .with_member(MemberSpec::method("init", native_fn(init)))
            .with_member(MemberSpec::method(
                "writeSync",
                native_fn(|scope, call| write(scope, call, false)),
            ))
            .with_member(MemberSpec::method(
                "write",
                native_fn(|scope, call| write(scope, call, true)),
            ))
            .with_member(MemberSpec::method("reset", native_fn(reset)))
            .with_member(MemberSpec::method(
                "params",
                native_fn(|scope, _call| Ok(scope.undefined())),
            ))
            .with_member(MemberSpec::method("close", native_fn(close)))
            .with_member(MemberSpec::method(
                "getAsyncId",
                native_fn(|scope, _call| Ok(scope.number(-1.0))),
            )),
    )?;
    scope.set_named(exports, "Zlib", zlib)?;
    for name in [
        "BrotliEncoder",
        "BrotliDecoder",
        "ZstdCompress",
        "ZstdDecompress",
    ] {
        let class = scope.new_class(
            ClassSpec::new(name, 1, native_fn(|_scope, call| Ok(call.this)))
                .with_member(MemberSpec::method(
                    "init",
                    native_fn(|_scope, _call| {
                        Err(crate::errors::node_error(
                            ErrorKind::Error,
                            "ERR_ZLIB_INITIALIZATION_FAILED",
                            "Initialization failed: Brotli and Zstandard are not available in Nurt",
                        ))
                    }),
                ))
                .with_member(MemberSpec::method(
                    "close",
                    native_fn(|scope, _call| Ok(scope.undefined())),
                )),
        )?;
        scope.set_named(exports, name, class)?;
    }
    scope.set_method(exports, "crc32", 2, |scope, call| {
        let data = call.arg(scope, 0);
        let bytes = data_bytes(scope, data)?;
        let value = call.arg(scope, 1);
        let initial = num_traits::AsPrimitive::<u32>::as_(scope.to_number(value).unwrap_or(0.0));
        let mut hasher = crc32fast::Hasher::new_with_initial(initial);
        hasher.update(&bytes);
        Ok(scope.number(f64::from(hasher.finalize())))
    })?;
    scope.set_method(exports, "crc32c", 2, |scope, call| {
        let data = call.arg(scope, 0);
        let bytes = data_bytes(scope, data)?;
        let value = call.arg(scope, 1);
        let initial = num_traits::AsPrimitive::<u32>::as_(scope.to_number(value).unwrap_or(0.0));
        Ok(scope.number(f64::from(crc32c(initial, &bytes))))
    })?;
    Ok(())
}

/// Returns the bytes of the given buffer value.
fn data_bytes(scope: &mut dyn Scope, value: Value) -> JsResult<Vec<u8>> {
    if matches!(scope.kind(value), ValueKind::String) {
        return Ok(scope.to_rust_string(value)?.into_bytes());
    }
    let mut out = Vec::new();
    scope.with_bytes(value, &mut |bytes: &mut [u8]| out.extend_from_slice(bytes));
    Ok(out)
}

/// CRC-32C (Castagnoli) continued from `initial`.
#[must_use]
pub fn crc32c(initial: u32, data: &[u8]) -> u32 {
    let mut crc = !initial;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0x82f6_3b78
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// The state of the gzip framing of an engine.
enum Framing {
    /// No framing: zlib or raw deflate.
    None,
    /// Gzip compression: the header is queued, the CRC and size grow.
    GzipOut { crc: crc32fast::Hasher, size: u32 },
    /// Gzip decompression: reading the header of a member.
    GzipHeader { bytes: Vec<u8> },
    /// Gzip decompression: inflating a member.
    GzipBody { crc: crc32fast::Hasher, size: u32 },
    /// Gzip decompression: reading the trailer of a member.
    GzipTrailer { bytes: Vec<u8>, crc: u32, size: u32 },
    /// Gzip decompression: the last member ended.
    GzipDone,
    /// Unzip: waiting for the two bytes that tell gzip from zlib.
    Detect { bytes: Vec<u8> },
}

enum Engine {
    Compress(Compress),
    Decompress(Decompress),
}

/// An engine of a mode.
pub(crate) struct Machine {
    engine: Engine,
    framing: Framing,
    pending: VecDeque<u8>,
    finished: bool,
    reject_garbage: bool,
}

const GZIP_HEADER: [u8; 10] = [
    0x1f,
    0x8b,
    8,
    0,
    0,
    0,
    0,
    0,
    0,
    if cfg!(windows) { 0x0a } else { 3 },
];

impl Machine {
    /// Creates a compression machine for the given mode and level.
    pub(crate) fn new(mode: u32, level: i32, reject_garbage: bool) -> Machine {
        let level = if (0..=9).contains(&level) {
            num_traits::AsPrimitive::<u32>::as_(level)
        } else {
            6
        };
        let compression = Compression::new(level);
        let (engine, framing, pending) = match mode {
            DEFLATE => (
                Engine::Compress(Compress::new(compression, true)),
                Framing::None,
                VecDeque::new(),
            ),
            DEFLATERAW => (
                Engine::Compress(Compress::new(compression, false)),
                Framing::None,
                VecDeque::new(),
            ),
            GZIP => (
                Engine::Compress(Compress::new(compression, false)),
                Framing::GzipOut {
                    crc: crc32fast::Hasher::new(),
                    size: 0,
                },
                GZIP_HEADER.iter().copied().collect(),
            ),
            INFLATE => (
                Engine::Decompress(Decompress::new(true)),
                Framing::None,
                VecDeque::new(),
            ),
            INFLATERAW => (
                Engine::Decompress(Decompress::new(false)),
                Framing::None,
                VecDeque::new(),
            ),
            GUNZIP => (
                Engine::Decompress(Decompress::new(false)),
                Framing::GzipHeader { bytes: Vec::new() },
                VecDeque::new(),
            ),
            _ => (
                Engine::Decompress(Decompress::new(false)),
                Framing::Detect { bytes: Vec::new() },
                VecDeque::new(),
            ),
        };
        Machine {
            engine,
            framing,
            pending,
            finished: false,
            reject_garbage,
        }
    }

    /// Copies the pending output into the output buffer and advances the produced count.
    fn drain_pending(&mut self, output: &mut [u8], produced: &mut usize) {
        while let Some(slot) = output.get_mut(*produced) {
            let Some(byte) = self.pending.pop_front() else {
                break;
            };
            *slot = byte;
            *produced += 1;
        }
    }

    /// Runs the engine over `input` into `output`; the counts of bytes read
    /// and written, or the error message and the zlib error code.
    pub(crate) fn run(
        &mut self,
        flush: u32,
        input: &[u8],
        output: &mut [u8],
    ) -> Result<(usize, usize), (String, i32)> {
        let mut consumed = 0;
        let mut produced = 0;
        self.drain_pending(output, &mut produced);
        let mut guard = 0;
        loop {
            guard += 1;
            if guard > 100_000 {
                break;
            }
            if produced >= output.len() || !self.pending.is_empty() {
                break;
            }
            let progress_before = (consumed, produced);
            match &mut self.engine {
                Engine::Compress(compress) => {
                    if self.finished {
                        break;
                    }
                    let mode = match flush {
                        1 => FlushCompress::Partial,
                        2 | 5 => FlushCompress::Sync,
                        3 => FlushCompress::Full,
                        4 => FlushCompress::Finish,
                        _ => FlushCompress::None,
                    };
                    let (in_before, out_before) = (compress.total_in(), compress.total_out());
                    let status = compress
                        .compress(
                            input.get(consumed..).unwrap_or_default(),
                            output.get_mut(produced..).unwrap_or_default(),
                            mode,
                        )
                        .map_err(|error| (error.to_string(), Z_BUF_ERROR))?;
                    let read =
                        num_traits::AsPrimitive::<usize>::as_(compress.total_in() - in_before);
                    let wrote =
                        num_traits::AsPrimitive::<usize>::as_(compress.total_out() - out_before);
                    if let Framing::GzipOut { crc, size } = &mut self.framing {
                        crc.update(input.get(consumed..consumed + read).unwrap_or_default());
                        *size = size.wrapping_add(num_traits::AsPrimitive::<u32>::as_(read));
                    }
                    consumed += read;
                    produced += wrote;
                    if status == Status::StreamEnd {
                        self.finished = true;
                        if let Framing::GzipOut { crc, size } = &self.framing {
                            let checksum = crc.clone().finalize();
                            self.pending.extend(checksum.to_le_bytes());
                            self.pending.extend(size.to_le_bytes());
                        }
                        self.drain_pending(output, &mut produced);
                        break;
                    }
                    if read == 0 && wrote == 0 {
                        break;
                    }
                }
                Engine::Decompress(_) => {
                    if !self.decompress_step(flush, input, output, &mut consumed, &mut produced)? {
                        break;
                    }
                }
            }
            if (consumed, produced) == progress_before {
                break;
            }
        }
        Ok((consumed, produced))
    }

    /// One step of decompression; `false` when no more progress is possible.
    fn decompress_step(
        &mut self,
        flush: u32,
        input: &[u8],
        output: &mut [u8],
        consumed: &mut usize,
        produced: &mut usize,
    ) -> Result<bool, (String, i32)> {
        let data_error = |message: &str| (message.to_owned(), Z_DATA_ERROR);
        match &mut self.framing {
            Framing::Detect { bytes } => {
                while bytes.len() < 2
                    && let Some(&byte) = input.get(*consumed)
                {
                    bytes.push(byte);
                    *consumed += 1;
                }
                if bytes.len() < 2 {
                    return Ok(false);
                }
                let first = std::mem::take(bytes);
                if first == [0x1f, 0x8b] {
                    self.framing = Framing::GzipHeader { bytes: first };
                    self.engine = Engine::Decompress(Decompress::new(false));
                } else {
                    self.framing = Framing::None;
                    self.engine = Engine::Decompress(Decompress::new(true));
                    let Engine::Decompress(decompress) = &mut self.engine else {
                        return Ok(false);
                    };
                    let mut scratch = vec![0_u8; output.len() - *produced];
                    decompress
                        .decompress(&first, &mut scratch, FlushDecompress::None)
                        .map_err(|_| data_error("incorrect header check"))?;
                    let wrote = num_traits::AsPrimitive::<usize>::as_(decompress.total_out());
                    if let (Some(target), Some(source)) = (
                        output.get_mut(*produced..*produced + wrote),
                        scratch.get(..wrote),
                    ) {
                        target.copy_from_slice(source);
                    }
                    *produced += wrote;
                }
                Ok(true)
            }
            Framing::GzipHeader { bytes } => {
                while let Some(&byte) = input.get(*consumed) {
                    bytes.push(byte);
                    *consumed += 1;
                    match gzip_header_length(bytes) {
                        Some(Ok(_)) => {
                            self.framing = Framing::GzipBody {
                                crc: crc32fast::Hasher::new(),
                                size: 0,
                            };
                            self.engine = Engine::Decompress(Decompress::new(false));
                            return Ok(true);
                        }
                        Some(Err(message)) => return Err(data_error(message)),
                        None => {}
                    }
                }
                Ok(false)
            }
            Framing::GzipBody { .. } | Framing::None => {
                if self.finished {
                    if *consumed < input.len() && self.reject_garbage {
                        return Err(data_error("trailing garbage after end of stream"));
                    }
                    *consumed = input.len();
                    return Ok(false);
                }
                let Engine::Decompress(decompress) = &mut self.engine else {
                    return Ok(false);
                };
                let mode = if flush == Z_FINISH {
                    FlushDecompress::Finish
                } else {
                    FlushDecompress::None
                };
                let (in_before, out_before) = (decompress.total_in(), decompress.total_out());
                let status = decompress
                    .decompress(
                        input.get(*consumed..).unwrap_or_default(),
                        output.get_mut(*produced..).unwrap_or_default(),
                        mode,
                    )
                    .map_err(|error| {
                        let text = error.to_string();
                        data_error(if text.is_empty() {
                            "invalid stored block lengths"
                        } else {
                            &text
                        })
                    })?;
                let read = num_traits::AsPrimitive::<usize>::as_(decompress.total_in() - in_before);
                let wrote =
                    num_traits::AsPrimitive::<usize>::as_(decompress.total_out() - out_before);
                if let Framing::GzipBody { crc, size } = &mut self.framing {
                    crc.update(output.get(*produced..*produced + wrote).unwrap_or_default());
                    *size = size.wrapping_add(num_traits::AsPrimitive::<u32>::as_(wrote));
                }
                *consumed += read;
                *produced += wrote;
                if status == Status::StreamEnd {
                    match &self.framing {
                        Framing::GzipBody { crc, size } => {
                            self.framing = Framing::GzipTrailer {
                                bytes: Vec::new(),
                                crc: crc.clone().finalize(),
                                size: *size,
                            };
                        }
                        _ => self.finished = true,
                    }
                    return Ok(true);
                }
                Ok(read > 0 || wrote > 0)
            }
            Framing::GzipTrailer { bytes, crc, size } => {
                while bytes.len() < 8
                    && let Some(&byte) = input.get(*consumed)
                {
                    bytes.push(byte);
                    *consumed += 1;
                }
                let Some(&[c0, c1, c2, c3, s0, s1, s2, s3]) = bytes.first_chunk::<8>() else {
                    return Ok(false);
                };
                let expected_crc = u32::from_le_bytes([c0, c1, c2, c3]);
                let expected_size = u32::from_le_bytes([s0, s1, s2, s3]);
                if expected_crc != *crc {
                    return Err(data_error("incorrect data check"));
                }
                if expected_size != *size {
                    return Err(data_error("incorrect length check"));
                }
                if input
                    .get(*consumed..)
                    .is_some_and(|rest| rest.starts_with(&[0x1f, 0x8b]))
                {
                    self.framing = Framing::GzipHeader { bytes: Vec::new() };
                } else {
                    self.framing = Framing::GzipDone;
                }
                Ok(true)
            }
            Framing::GzipDone => {
                if *consumed < input.len() && self.reject_garbage {
                    return Err(data_error("trailing garbage after end of stream"));
                }
                *consumed = input.len();
                Ok(false)
            }
            Framing::GzipOut { .. } => Ok(false),
        }
    }
}

/// The length of a complete gzip header at the start of `bytes`, `None` when
/// more bytes are needed, or an error for a header that is not gzip.
fn gzip_header_length(bytes: &[u8]) -> Option<Result<usize, &'static str>> {
    if bytes.first().is_some_and(|&byte| byte != 0x1f)
        || bytes.get(1).is_some_and(|&byte| byte != 0x8b)
    {
        return Some(Err("incorrect header check"));
    }
    if bytes.get(2).is_some_and(|&byte| byte != 8) {
        return Some(Err("unknown compression method"));
    }
    if bytes.len() < 10 {
        return None;
    }
    let flags = bytes.get(3).copied()?;
    let mut position = 10;
    if flags & 4 != 0 {
        let extra = bytes.get(position..)?.first_chunk::<2>()?;
        position += 2 + usize::from(u16::from_le_bytes(*extra));
    }
    for flag in [8_u8, 16] {
        if flags & flag != 0 {
            {
                let end = bytes.get(position..)?.iter().position(|byte| *byte == 0)?;
                position += end + 1
            }
        }
    }
    if flags & 2 != 0 {
        position += 2;
    }
    (bytes.len() >= position).then_some(Ok(position))
}

/// The state of a `Zlib` handle.
struct ZlibState {
    machine: RefCell<Option<Machine>>,
    write_state: RefCell<Option<Persistent>>,
    callback: RefCell<Option<Persistent>>,
    mode: u32,
    level: RefCell<i32>,
    reject_garbage: RefCell<bool>,
}

/// Returns the compression state wrapped in the given value.
fn state_of(scope: &mut dyn Scope, value: Value) -> JsResult<Rc<ZlibState>> {
    scope
        .wrapped(value)?
        .and_then(|data| data.downcast::<ZlibState>().ok())
        .ok_or_else(|| crate::errors::invalid_this("Zlib"))
}

/// Constructs a compression handle for the mode given as the first argument.
fn construct(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let mode = call.arg(scope, 0);
    let mode = num_traits::AsPrimitive::<u32>::as_(scope.to_number(mode)?);
    if !(DEFLATE..=UNZIP).contains(&mode) {
        return Err(crate::errors::invalid_arg_value(
            "mode",
            None,
            &mode.to_string(),
        ));
    }
    scope.wrap(
        call.this,
        Rc::new(ZlibState {
            machine: RefCell::new(None),
            write_state: RefCell::new(None),
            callback: RefCell::new(None),
            mode,
            level: RefCell::new(-1),
            reject_garbage: RefCell::new(false),
        }),
    )?;
    Ok(call.this)
}

/// Initializes the compression state from the arguments of the call.
fn init(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = state_of(scope, call.this)?;
    let level = call.arg(scope, 1);
    let level = num_traits::AsPrimitive::<i32>::as_(scope.to_number(level).unwrap_or(-1.0));
    let write_state = call.arg(scope, 4);
    let callback = call.arg(scope, 5);
    let reject = call.arg(scope, 7);
    let reject = scope.to_boolean(reject);
    *state.level.borrow_mut() = level;
    *state.reject_garbage.borrow_mut() = reject;
    *state.write_state.borrow_mut() = Some(scope.persist(write_state, 1)?);
    if scope.is_callable(callback) {
        *state.callback.borrow_mut() = Some(scope.persist(callback, 1)?);
    }
    *state.machine.borrow_mut() = Some(Machine::new(state.mode, level, reject));
    Ok(scope.boolean(true))
}

/// Resets the compression state.
fn reset(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = state_of(scope, call.this)?;
    let level = *state.level.borrow();
    let reject = *state.reject_garbage.borrow();
    *state.machine.borrow_mut() = Some(Machine::new(state.mode, level, reject));
    Ok(scope.undefined())
}

/// Closes the compression handle and releases its state.
fn close(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let state = state_of(scope, call.this)?;
    state.machine.borrow_mut().take();
    if let Some(kept) = state.write_state.borrow_mut().take() {
        scope.persistent_delete(kept);
    }
    if let Some(kept) = state.callback.borrow_mut().take() {
        scope.persistent_delete(kept);
    }
    Ok(scope.undefined())
}

/// Returns the number at the given position of the arguments as an index.
fn index(scope: &mut dyn Scope, call: &CallInfo<'_>, position: usize) -> JsResult<usize> {
    let value = call.arg(scope, position);
    Ok(num_traits::AsPrimitive::<usize>::as_(
        scope.to_number(value).unwrap_or(0.0).max(0.0),
    ))
}

/// Reports the error with the given message and code to the handle.
fn report_error(scope: &mut dyn Scope, this: Value, message: &str, code: i32) -> JsResult<()> {
    let callback = scope.get_named(this, "onerror")?;
    if scope.is_callable(callback) {
        let message = scope.string(message)?;
        let errno = scope.number(f64::from(code));
        let name = scope.string(if code == Z_DATA_ERROR {
            "Z_DATA_ERROR"
        } else {
            "Z_BUF_ERROR"
        })?;
        scope.call(callback, this, &[message, errno, name])?;
    }
    Ok(())
}

/// Processes the input chunk given in the arguments, synchronously or asynchronously.
fn write(scope: &mut dyn Scope, call: &CallInfo<'_>, asynchronous: bool) -> JsResult<Value> {
    let state = state_of(scope, call.this)?;
    let flush = call.arg(scope, 0);
    let flush = num_traits::AsPrimitive::<u32>::as_(scope.to_number(flush).unwrap_or(0.0));
    let input_value = call.arg(scope, 1);
    let in_off = index(scope, call, 2)?;
    let in_len = index(scope, call, 3)?;
    let output_value = call.arg(scope, 4);
    let out_off = index(scope, call, 5)?;
    let out_len = index(scope, call, 6)?;
    let mut input = Vec::new();
    scope.with_bytes(input_value, &mut |bytes: &mut [u8]| {
        let end = in_off.saturating_add(in_len).min(bytes.len());
        input.extend_from_slice(bytes.get(in_off.min(end)..end).unwrap_or_default());
    });
    let mut output = vec![0_u8; out_len];
    let outcome = match state.machine.borrow_mut().as_mut() {
        Some(machine) => machine.run(flush, &input, &mut output),
        None => Err(("zlib binding closed".to_owned(), Z_BUF_ERROR)),
    };
    let (consumed, produced) = match outcome {
        Ok(counts) => counts,
        Err((message, code)) => {
            if asynchronous {
                let this = scope.persist(call.this, 1)?;
                let environment = Environment::from_scope(scope)?;
                environment
                    .loop_core()
                    .post_pending(Box::new(move |scope: &mut dyn Scope| {
                        let found = scope.persistent_get(this);
                        scope.persistent_delete(this);
                        match found {
                            Some(this) => report_error(scope, this, &message, code),
                            None => Ok(()),
                        }
                    }));
            } else {
                report_error(scope, call.this, &message, code)?;
            }
            return Ok(scope.undefined());
        }
    };
    scope.with_bytes(output_value, &mut |bytes: &mut [u8]| {
        let end = out_off.saturating_add(produced).min(bytes.len());
        if out_off < end
            && let (Some(target), Some(source)) =
                (bytes.get_mut(out_off..end), output.get(..end - out_off))
        {
            target.copy_from_slice(source);
        }
    });
    let free = num_traits::AsPrimitive::<u32>::as_(out_len - produced);
    let unread = num_traits::AsPrimitive::<u32>::as_(input.len() - consumed);
    if let Some(kept) = *state.write_state.borrow()
        && let Some(array) = scope.persistent_get(kept)
    {
        scope.with_bytes(array, &mut |bytes: &mut [u8]| {
            if let Some((head, tail)) = bytes.split_first_chunk_mut::<4>()
                && let Some(second) = tail.first_chunk_mut::<4>()
            {
                *head = free.to_ne_bytes();
                *second = unread.to_ne_bytes();
            }
        });
    }
    if asynchronous && let Some(callback) = *state.callback.borrow() {
        let this = scope.persist(call.this, 1)?;
        let environment = Environment::from_scope(scope)?;
        environment
            .loop_core()
            .post_pending(Box::new(move |scope: &mut dyn Scope| {
                let function = scope.persistent_get(callback);
                let receiver = scope.persistent_get(this);
                scope.persistent_delete(this);
                if let (Some(function), Some(receiver)) = (function, receiver) {
                    scope.call(function, receiver, &[])?;
                }
                Ok(())
            }));
    }
    Ok(scope.undefined())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feeds the whole input to the machine and returns the produced output.
    fn run_all(machine: &mut Machine, input: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut offset = 0;
        loop {
            let mut chunk = vec![0_u8; 64];
            let (read, wrote) = machine.run(Z_FINISH, &input[offset..], &mut chunk).unwrap();
            offset += read;
            out.extend_from_slice(&chunk[..wrote]);
            if wrote < chunk.len() && offset >= input.len() {
                break;
            }
        }
        out
    }

    /// Covers the case: every mode round trips.
    #[test]
    fn every_mode_round_trips() {
        let text = b"Nurt runs Node.js programs. ".repeat(40);
        for (pack, unpack) in [
            (DEFLATE, INFLATE),
            (DEFLATERAW, INFLATERAW),
            (GZIP, GUNZIP),
            (GZIP, UNZIP),
            (DEFLATE, UNZIP),
        ] {
            let packed = run_all(&mut Machine::new(pack, -1, false), &text);
            let unpacked = run_all(&mut Machine::new(unpack, -1, false), &packed);
            assert_eq!(unpacked, text, "modes {pack} and {unpack}");
        }
    }

    /// Covers the case: gzip output has the header and reads with flate2.
    #[test]
    fn gzip_output_has_the_header_and_reads_with_flate2() {
        let packed = run_all(&mut Machine::new(GZIP, 6, false), b"hello");
        assert_eq!(&packed[..3], &[0x1f, 0x8b, 8]);
        let mut decoder = flate2::read::GzDecoder::new(&packed[..]);
        let mut text = String::new();
        std::io::Read::read_to_string(&mut decoder, &mut text).unwrap();
        assert_eq!(text, "hello");
    }

    /// Covers the case: corrupt input is a data error.
    #[test]
    fn corrupt_input_is_a_data_error() {
        let result =
            Machine::new(GUNZIP, -1, false).run(Z_FINISH, b"not gzip data", &mut [0_u8; 64]);
        assert_eq!(result.unwrap_err().1, Z_DATA_ERROR);
    }

    /// Covers the case: crc32c matches the check value.
    #[test]
    fn crc32c_matches_the_check_value() {
        assert_eq!(crc32c(0, b"123456789"), 0xe306_9283);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
