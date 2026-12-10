// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::hash
// Responsibility:   `hash`: digests of file contents.
// Dependencies:     nurt_contracts, nurt_testkit, nurt_text
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `hash`: digests of file contents.
//!
//! The source form hashes the files given by `path` and returns one `entry`
//! record per file with the fields `path` and `hash`. The stage form sets the `hash` field of the input
//! `entry` records and passes records of directories and other entries that
//! are not regular files through unchanged. The digest has the form
//! `<algorithm>:<hex>`, for example `sha256:ba78…`.
//!
//! Content is read in chunks, so a file of any size is hashed in fixed
//! memory, and cancellation is checked between chunks. With more than one
//! thread in the limits of the execution, files are hashed in parallel in
//! batches; the records keep the input order.

use std::collections::VecDeque;
use std::io::{self, Read};
use std::sync::Arc;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, FileKind, Follow, Fs};
use nurt_contracts::stage::{
    BoundArgs, ExecCtx, InputKinds, ReadStage, RecordStream, StageDescriptor, StageImpl,
    StageInput, StageOutput,
};
use nurt_contracts::value::{Record, RecordKind, Value};
use nurt_text::hash::{Digest, HashAlgorithm, Hasher};

use crate::common::entry::entry_record;
use crate::common::path::{path_list_arg, record_path};

/// Name of the command in the catalog.
const COMMAND: &str = "hash";

/// Name of the `path` parameter.
const PATH: &str = "path";

/// Name of the `algorithm` parameter.
const ALGORITHM: &str = "algorithm";

/// Field of `entry` records that receives the digest.
const HASH_FIELD: &str = "hash";

/// Algorithm used when `algorithm` has no value, as in the catalog.
const DEFAULT_ALGORITHM: HashAlgorithm = HashAlgorithm::Sha256;

/// Size of the chunks in which content is read; cancellation is checked
/// between chunks.
const CHUNK_SIZE: usize = 64 * 1024;

/// Files given to each thread per batch when hashing in parallel.
const FILES_PER_THREAD: usize = 4;

/// Stage of `hash`: source form with `path`, stage form on `entry` records.
pub(crate) struct Hash;

impl StageImpl for Hash {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::Only(vec![RecordKind::Entry]),
        }
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Hash {
    /// Runs the stage and returns its output.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let hashing = Hashing {
            fs: ctx.require_fs()?,
            ctx,
            algorithm: algorithm_param(args)?,
        };
        if input.is_none() {
            let paths = path_list_arg(args, PATH, ctx)?;
            if paths.is_empty() {
                return Err(missing_path_error());
            }
            let jobs = paths.into_iter().map(|path| Ok(Job::Path(path)));
            return Ok(StageOutput::records(hashed(jobs, hashing)));
        }
        if args.is_given(PATH) {
            return Err(path_conflict_error());
        }
        input.map_records(|stream| hashed(stream.map(|item| item.map(Job::Record)), hashing))
    }
}

/// Stages of this module, for the registry.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![Arc::new(Hash)]
}

/// Reads `algorithm`; [`DEFAULT_ALGORITHM`] without a value.
fn algorithm_param(args: &BoundArgs) -> Result<HashAlgorithm> {
    match args.value(ALGORITHM) {
        None | Some(Value::Null) => Ok(DEFAULT_ALGORITHM),
        Some(Value::Enum(name) | Value::Text(name)) => name.parse().map_err(Error::from),
        Some(_) => Err(Error::new(
            ErrorCode::Type,
            format!("`{COMMAND}` expects a value of the enumeration for `{ALGORITHM}`"),
        )),
    }
}

/// Returns the record of a hashed file with the fields `path` and `hash` only.
fn path_and_digest(mut record: Record) -> Record {
    let others: Vec<String> = record
        .field_names()
        .filter(|name| *name != PATH && *name != HASH_FIELD)
        .map(str::to_owned)
        .collect();
    for name in others {
        record.remove(&name);
    }
    record
}

/// One file to hash: a path of the source form or an input record.
enum Job {
    Path(AbsPath),
    Record(Record),
}

/// What every hashing thread shares.
#[derive(Clone, Copy)]
struct Hashing<'a> {
    fs: &'a dyn Fs,
    ctx: &'a ExecCtx,
    algorithm: HashAlgorithm,
}

impl Hashing<'_> {
    /// Runs the job and returns its record.
    fn run(self, job: Job) -> Result<Record> {
        match job {
            Job::Path(path) => self.hash_path(&path),
            Job::Record(record) => self.hash_record(record),
        }
    }

    /// `entry` record of a file given by path, with its digest. The record
    /// describes the entry itself; a link is hashed by the content of its
    /// target.
    fn hash_path(self, path: &AbsPath) -> Result<Record> {
        let meta = self.fs.metadata(path, Follow::NoFollow)?;
        let kind = match meta.kind {
            FileKind::File => FileKind::File,
            _ => self.fs.metadata(path, Follow::Follow)?.kind,
        };
        if kind != FileKind::File {
            return Err(not_a_file_error(path, kind));
        }
        let digest = self.digest(path)?;
        let mut entry = entry_record(path, &meta);
        entry.hash = Some(digest.to_string());
        Ok(path_and_digest(entry.into()))
    }

    /// The input record with its digest; records of entries that are not
    /// regular files are returned unchanged.
    fn hash_record(self, record: Record) -> Result<Record> {
        let path = record_path(&record, self.ctx)?;
        if self.fs.metadata(&path, Follow::Follow)?.kind != FileKind::File {
            return Ok(record);
        }
        let digest = self.digest(&path)?;
        Ok(record.with(HASH_FIELD, Value::Text(digest.to_string())))
    }

    /// Computes the digest of the file.
    fn digest(self, path: &AbsPath) -> Result<Digest> {
        let mut handle = self.fs.open_read(path)?;
        let mut hasher = Hasher::new(self.algorithm);
        if let Some(bytes) = handle.as_bytes() {
            for chunk in bytes.chunks(CHUNK_SIZE) {
                self.ctx.checkpoint()?;
                hasher.update(chunk);
            }
            return Ok(hasher.finalize());
        }
        let mut buffer = vec![0_u8; CHUNK_SIZE];
        loop {
            self.ctx.checkpoint()?;
            match handle.read(&mut buffer) {
                Ok(0) => return Ok(hasher.finalize()),
                Ok(read) => hasher.update(buffer.get(..read).unwrap_or_default()),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(read_error(path, &error)),
            }
        }
    }

    /// Hashes a batch in up to `threads` scoped threads; the results keep
    /// the order of the batch.
    fn run_parallel(self, batch: Vec<Result<Job>>, threads: usize) -> Vec<Result<Record>> {
        let per_thread = batch.len().div_ceil(threads).max(1);
        let mut jobs = batch.into_iter();
        let groups: Vec<Vec<Result<Job>>> = std::iter::from_fn(|| {
            let group: Vec<Result<Job>> = jobs.by_ref().take(per_thread).collect();
            (!group.is_empty()).then_some(group)
        })
        .collect();
        std::thread::scope(|scope| {
            let handles: Vec<_> = groups
                .into_iter()
                .map(|group| {
                    scope.spawn(move || {
                        group
                            .into_iter()
                            .map(|job| job.and_then(|job| self.run(job)))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|handle| handle.join().unwrap_or_else(|_| vec![Err(thread_error())]))
                .collect()
        })
    }
}

/// Lazy stream of hashed records: one file at a time with one thread,
/// otherwise batches of [`FILES_PER_THREAD`] files per thread.
struct Batched<'a, I> {
    jobs: I,
    hashing: Hashing<'a>,
    threads: usize,
    ready: VecDeque<Result<Record>>,
}

impl<I> Iterator for Batched<'_, I>
where
    I: Iterator<Item = Result<Job>>,
{
    type Item = Result<Record>;

    /// Returns the next record of the hashing stream.
    fn next(&mut self) -> Option<Self::Item> {
        if let Some(record) = self.ready.pop_front() {
            return Some(record);
        }
        if self.threads <= 1 {
            let job = self.jobs.next()?;
            return Some(job.and_then(|job| self.hashing.run(job)));
        }
        let batch: Vec<Result<Job>> = self
            .jobs
            .by_ref()
            .take(self.threads.saturating_mul(FILES_PER_THREAD))
            .collect();
        if batch.is_empty() {
            return None;
        }
        self.ready
            .extend(self.hashing.run_parallel(batch, self.threads));
        self.ready.pop_front()
    }
}

/// Hashes the jobs and returns the stream of records.
fn hashed<'a, I>(jobs: I, hashing: Hashing<'a>) -> RecordStream<'a>
where
    I: Iterator<Item = Result<Job>> + Send + 'a,
{
    let ctx = hashing.ctx;
    let threads = usize::try_from(ctx.limits().threads).unwrap_or(1).max(1);
    RecordStream::new(Batched {
        jobs,
        hashing,
        threads,
        ready: VecDeque::new(),
    })
    .checked(ctx)
}

/// Builds the error of a missing path.
fn missing_path_error() -> Error {
    Error::new(
        ErrorCode::MissingParam,
        format!("`{COMMAND}` needs a path: give the files to hash or pass entry records"),
    )
}

/// Builds the error of conflicting path arguments.
fn path_conflict_error() -> Error {
    Error::new(
        ErrorCode::ParamConflict,
        format!(
            "`{PATH}` cannot be given when `{COMMAND}` receives records: remove `{PATH}` or start the pipeline with `{COMMAND}`"
        ),
    )
}

/// Builds the error of a path that is not a file.
fn not_a_file_error(path: &AbsPath, kind: FileKind) -> Error {
    let message = if kind == FileKind::Directory {
        format!("`{path}` is a directory: hash its files with `find` and `|> {COMMAND}`")
    } else {
        format!("`{path}` is not a regular file: give a file")
    };
    Error::new(ErrorCode::InvalidValue, message)
        .with_problem("not_a_file")
        .with_found(path.to_language_string())
        .with_detail("path", serde_json::Value::from(path.to_language_string()))
}

/// Builds the error of a file that cannot be read.
fn read_error(path: &AbsPath, error: &io::Error) -> Error {
    Error::new(ErrorCode::Io, format!("reading `{path}` failed: {error}"))
        .with_detail("path", serde_json::Value::from(path.to_language_string()))
}

/// Builds the error of a hashing thread that failed.
fn thread_error() -> Error {
    Error::new(
        ErrorCode::Internal,
        "a hashing thread stopped unexpectedly: run the command again",
    )
}

#[cfg(test)]
#[path = "tests/hash.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
