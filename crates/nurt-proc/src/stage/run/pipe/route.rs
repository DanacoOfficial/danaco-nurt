// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::run::pipe::route
// Responsibility:   Routes of the output of the programs of a byte pipe: to the next program, to the captured output and to counters.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Routes of the output of the programs of a byte pipe.
//!
//! Every program of a pipe has a [`StageSink`] that receives its standard
//! output and standard error. Standard output goes to the next program through
//! a bounded channel, so a program that reads slowly stops the one before it,
//! or, for the last program, to the captured output. Standard error of every
//! program goes to the captured output. The captured output is one spool that
//! ends when its last writer ends: [`Capture`] counts the writers.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::stage::OutputStream;

use crate::iface::{OutputSink, OutputStore};

/// How a redirection opens its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FileMode {
    /// The file must not exist.
    Create,
    /// The content is replaced.
    Overwrite,
    /// Output is added at the end.
    Append,
}

impl FileMode {
    /// The mode a word of the parameter `mode` names.
    pub(super) fn from_word(word: &str) -> Option<Self> {
        match word {
            "create" => Some(Self::Create),
            "overwrite" => Some(Self::Overwrite),
            "append" => Some(Self::Append),
            _ => None,
        }
    }
}

/// A file that receives output. Several streams may share one file; a write
/// is one call, so the lines of two streams are not cut in the middle by each
/// other.
pub(super) struct FileOut {
    file: Mutex<File>,
    path: PathBuf,
}

impl FileOut {
    /// Opens `path` as `mode` says.
    ///
    /// # Errors
    ///
    /// Fails with `E_EXISTS` for `create` when the file exists, with
    /// `E_NOT_FOUND` when the directory is missing, with `E_PERMISSION` and
    /// with `E_IO`.
    pub(super) fn open(path: &Path, mode: FileMode) -> Result<Arc<Self>> {
        let mut options = OpenOptions::new();
        match mode {
            FileMode::Create => options.write(true).create_new(true),
            FileMode::Overwrite => options.write(true).create(true).truncate(true),
            FileMode::Append => options.append(true).create(true),
        };
        let file = options.open(path).map_err(|error| {
            let code = match error.kind() {
                io::ErrorKind::AlreadyExists => ErrorCode::Exists,
                io::ErrorKind::NotFound => ErrorCode::NotFound,
                io::ErrorKind::PermissionDenied => ErrorCode::Permission,
                _ => ErrorCode::Io,
            };
            Error::new(
                code,
                format!("cannot open {} for output: {error}", path.display()),
            )
        })?;
        Ok(Arc::new(Self {
            file: Mutex::new(file),
            path: path.to_path_buf(),
        }))
    }

    /// Writes the bytes to the file.
    fn write(&self, bytes: &[u8]) -> Result<()> {
        self.file
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .write_all(bytes)
            .map_err(|error| {
                Error::new(
                    ErrorCode::Io,
                    format!("cannot write {}: {error}", self.path.display()),
                )
            })
    }

    /// Flushes the file.
    fn flush(&self) {
        self.file
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .flush()
            .ok();
    }
}

/// Where the standard error of the programs goes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) enum ErrorTarget {
    /// To the captured output.
    #[default]
    Capture,
    /// To the destination of the standard output of the last program.
    Output,
    /// To a file.
    File(PathBuf),
}

/// Redirections of a call: the files and how they are opened.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct RedirectPlan {
    /// File that receives the standard output of the last program.
    pub(super) stdout: Option<PathBuf>,
    /// Destination of the standard error.
    pub(super) stderr: ErrorTarget,
    /// Files that receive a copy of the standard output of the last program.
    pub(super) tee: Vec<PathBuf>,
    /// How the files are opened.
    pub(super) mode: Option<FileMode>,
}

impl RedirectPlan {
    /// The files the call writes, each once, in the order given.
    pub(super) fn paths(&self) -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> = Vec::new();
        let named = self
            .stdout
            .iter()
            .chain(match &self.stderr {
                ErrorTarget::File(path) => Some(path),
                _ => None,
            })
            .chain(&self.tee);
        for path in named {
            if !paths.contains(path) {
                paths.push(path.clone());
            }
        }
        paths
    }

    /// Opens the files. A file named by several redirections is opened once
    /// and shared, so that their output keeps the order of the writes.
    ///
    /// # Errors
    ///
    /// Fails with the errors of [`FileOut::open`].
    pub(super) fn open(&self) -> Result<Redirects> {
        let mode = self.mode.unwrap_or(FileMode::Overwrite);
        let mut opened: Vec<(PathBuf, Arc<FileOut>)> = Vec::new();
        let mut file = |path: &PathBuf| -> Result<Arc<FileOut>> {
            if let Some((_, found)) = opened.iter().find(|(known, _)| known == path) {
                return Ok(Arc::clone(found));
            }
            let created = FileOut::open(path, mode)?;
            opened.push((path.clone(), Arc::clone(&created)));
            Ok(created)
        };
        let stdout = self.stdout.as_ref().map(&mut file).transpose()?;
        let stderr = match &self.stderr {
            ErrorTarget::Capture => None,
            ErrorTarget::Output => stdout.clone(),
            ErrorTarget::File(path) => Some(file(path)?),
        };
        let tee = self.tee.iter().map(&mut file).collect::<Result<Vec<_>>>()?;
        Ok(Redirects {
            stdout,
            stderr,
            tee,
        })
    }
}

/// Files that receive the output of the pipe instead of, or besides, the
/// captured output.
#[derive(Default)]
pub(super) struct Redirects {
    /// Receives the standard output of the last program instead of the
    /// captured output.
    pub(super) stdout: Option<Arc<FileOut>>,
    /// Receives the standard error of every program instead of the captured
    /// output.
    pub(super) stderr: Option<Arc<FileOut>>,
    /// Receive a copy of the standard output of the last program.
    pub(super) tee: Vec<Arc<FileOut>>,
}

impl Redirects {
    /// Flushes all files of the redirects.
    fn flush(&self) {
        for file in self.stdout.iter().chain(&self.stderr).chain(&self.tee) {
            file.flush();
        }
    }
}

/// Chunks a channel between two programs holds before the writer waits; with
/// the 64 KiB chunks of the output threads this is the capacity of the pipe
/// between the programs, in addition to the buffers of the system.
pub(super) const CHANNEL_CHUNKS: usize = 4;

/// Moment of the last output of any program of the pipe. The idle limit of a
/// program is measured against the whole pipe, so that a program that waits
/// for the output of the previous one is not idle.
pub(super) struct Activity {
    origin: Instant,
    last: AtomicU64,
}

impl Activity {
    /// Creates the activity tracker that starts now.
    pub(super) fn new() -> Self {
        Self {
            origin: Instant::now(),
            last: AtomicU64::new(0),
        }
    }

    /// Records the time of the last activity.
    fn touch(&self) {
        let nanos = u64::try_from(self.origin.elapsed().as_nanos()).unwrap_or(u64::MAX);
        self.last.store(nanos.saturating_add(1), Ordering::Relaxed);
    }

    /// Returns the time of the last activity.
    fn last(&self) -> Option<Duration> {
        match self.last.load(Ordering::Relaxed) {
            0 => None,
            stamp => Some(Duration::from_nanos(stamp - 1)),
        }
    }
}

/// Bytes a program wrote and whether its output lost its reader.
#[derive(Default)]
pub(super) struct StageStats {
    stdout_bytes: AtomicU64,
    stderr_bytes: AtomicU64,
    next_closed: AtomicBool,
}

impl StageStats {
    /// Bytes written to standard output.
    pub(super) fn stdout_bytes(&self) -> u64 {
        self.stdout_bytes.load(Ordering::Relaxed)
    }

    /// Bytes written to standard error.
    pub(super) fn stderr_bytes(&self) -> u64 {
        self.stderr_bytes.load(Ordering::Relaxed)
    }

    /// The next program stopped reading before this one ended.
    pub(super) fn next_closed(&self) -> bool {
        self.next_closed.load(Ordering::Relaxed)
    }
}

/// The captured output of the pipe and the writers that still feed it.
pub(super) struct Capture {
    store: Arc<dyn OutputStore>,
    merged: bool,
    stdout_writers: AtomicUsize,
    stderr_writers: AtomicUsize,
}

impl Capture {
    /// Capture with `stdout_writers` writers of standard output and
    /// `stderr_writers` writers of standard error. When the streams are
    /// merged every writer writes to the one stream.
    ///
    /// A stream without a writer ends at once.
    pub(super) fn new(
        store: Arc<dyn OutputStore>,
        merged: bool,
        stdout_writers: usize,
        stderr_writers: usize,
    ) -> Self {
        let (stdout_writers, stderr_writers) = if merged {
            (stdout_writers + stderr_writers, 0)
        } else {
            (stdout_writers, stderr_writers)
        };
        if stdout_writers == 0 {
            store.finish(OutputStream::Stdout).ok();
        }
        if stderr_writers == 0 && !merged {
            store.finish(OutputStream::Stderr).ok();
        }
        Self {
            store,
            merged,
            stdout_writers: AtomicUsize::new(stdout_writers),
            stderr_writers: AtomicUsize::new(stderr_writers),
        }
    }

    /// Writes the bytes of the stream to the redirects.
    fn write(&self, stream: OutputStream, bytes: &[u8]) -> Result<()> {
        let stream = if self.merged {
            OutputStream::Stdout
        } else {
            stream
        };
        self.store.write(stream, bytes)
    }

    /// Closes the stream of the redirects.
    fn finish(&self, stream: OutputStream) -> Result<()> {
        let (stream, writers) = if self.merged || stream == OutputStream::Stdout {
            (OutputStream::Stdout, &self.stdout_writers)
        } else {
            (OutputStream::Stderr, &self.stderr_writers)
        };
        if writers.fetch_sub(1, Ordering::AcqRel) == 1 {
            return self.store.finish(stream);
        }
        Ok(())
    }

    /// Ends the streams that no writer ended: used when the pipe ends with an
    /// error, so that the spool is complete.
    pub(super) fn finish_all(&self) {
        self.store.finish(OutputStream::Stdout).ok();
        if !self.merged {
            self.store.finish(OutputStream::Stderr).ok();
        }
    }
}

/// Where the standard output of a program goes.
pub(super) enum Output {
    /// To the next program.
    Next(Mutex<Option<SyncSender<Vec<u8>>>>),
    /// To the captured output.
    Capture,
}

/// Receiver of the output of one program of the pipe.
pub(super) struct StageSink {
    output: Output,
    capture: Arc<Capture>,
    redirects: Arc<Redirects>,
    activity: Arc<Activity>,
    stats: Arc<StageStats>,
}

impl StageSink {
    /// Creates the route of the output with the capture and the redirects.
    pub(super) fn new(
        output: Output,
        capture: Arc<Capture>,
        redirects: Arc<Redirects>,
        activity: Arc<Activity>,
        stats: Arc<StageStats>,
    ) -> Self {
        Self {
            output,
            capture,
            redirects,
            activity,
            stats,
        }
    }

    /// Writes the bytes to the last files of the stream.
    fn write_last(&self, stream: OutputStream, bytes: &[u8]) -> Result<()> {
        for file in &self.redirects.tee {
            file.write(bytes)?;
        }
        match &self.redirects.stdout {
            Some(file) => file.write(bytes),
            None => self.capture.write(stream, bytes),
        }
    }
}

/// Adds the number of bytes to the counter.
fn counted(counter: &AtomicU64, bytes: &[u8]) {
    counter.fetch_add(
        u64::try_from(bytes.len()).unwrap_or(u64::MAX),
        Ordering::Relaxed,
    );
}

impl OutputSink for StageSink {
    /// Writes the bytes of the stream to the destination.
    fn write(&self, stream: OutputStream, bytes: &[u8]) -> Result<()> {
        if bytes.is_empty() {
            return Ok(());
        }
        self.activity.touch();
        match stream {
            OutputStream::Stdout => {
                counted(&self.stats.stdout_bytes, bytes);
                match &self.output {
                    Output::Capture => self.write_last(stream, bytes),
                    Output::Next(sender) => {
                        let guard = sender.lock().unwrap_or_else(PoisonError::into_inner);
                        let Some(sender) = guard.as_ref() else {
                            return Ok(());
                        };
                        sender.send(bytes.to_vec()).map_err(|_| {
                            self.stats.next_closed.store(true, Ordering::Relaxed);
                            Error::new(
                                ErrorCode::Io,
                                "the next program of the pipe stopped reading its input",
                            )
                        })
                    }
                }
            }
            OutputStream::Stderr => {
                counted(&self.stats.stderr_bytes, bytes);
                match &self.redirects.stderr {
                    Some(file) => file.write(bytes),
                    None => self.capture.write(stream, bytes),
                }
            }
        }
    }

    /// Closes the stream of the destination.
    fn finish(&self, stream: OutputStream) -> Result<()> {
        match (stream, &self.output) {
            (OutputStream::Stdout, Output::Next(sender)) => {
                sender.lock().unwrap_or_else(PoisonError::into_inner).take();
                Ok(())
            }
            (OutputStream::Stdout, Output::Capture) if self.redirects.stdout.is_some() => {
                self.redirects.flush();
                Ok(())
            }
            (OutputStream::Stderr, _) if self.redirects.stderr.is_some() => {
                self.redirects.flush();
                Ok(())
            }
            _ => self.capture.finish(stream),
        }
    }

    /// Returns the time of the last activity of the output.
    fn last_activity(&self) -> Option<Duration> {
        self.activity.last()
    }

    /// Returns whether the consumer of the output has closed the pipe.
    fn consumer_gone(&self) -> bool {
        self.stats.next_closed()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
