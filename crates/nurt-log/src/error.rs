// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-log::error
// Responsibility:   Errors of reading and decoding the files of the journal.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Errors of reading and decoding the files of the journal.

use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::fs::FsError;

/// Error of decoding or encoding a journal file.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum FormatError {
    /// The content is not a valid document of the expected format.
    Decoding(String),
    /// The value cannot be serialized.
    Encoding(String),
    /// The manifest has a format version this implementation does not read.
    Version(u64),
    /// The content of a state file is not a known state.
    State(String),
    /// The checksum of an item state file is missing or wrong.
    Checksum,
    /// The file belongs to another account and the process may not read it,
    /// for example a state file written by a process of the administrator in
    /// the journal of an account. The entry is treated as damaged, so that
    /// one such entry does not stop the journal.
    Unreadable(String),
}

impl std::fmt::Display for FormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Decoding(detail) => write!(f, "malformed journal file: {detail}"),
            Self::Encoding(detail) => write!(f, "journal file cannot be encoded: {detail}"),
            Self::Version(version) => write!(f, "unsupported manifest version {version}"),
            Self::State(text) => write!(f, "unknown entry state `{}`", text.trim_end()),
            Self::Checksum => f.write_str("checksum of the item state file does not match"),
            Self::Unreadable(path) => {
                write!(f, "journal file {path} cannot be read: permission denied")
            }
        }
    }
}

impl std::error::Error for FormatError {}

/// Error of reading a journal file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// The file system failed.
    Fs(FsError),
    /// The content is malformed.
    Format(FormatError),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Fs(error) => error.fmt(f),
            Self::Format(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ReadError {}

impl From<FsError> for ReadError {
    fn from(error: FsError) -> Self {
        Self::Fs(error)
    }
}

impl From<FormatError> for ReadError {
    fn from(error: FormatError) -> Self {
        Self::Format(error)
    }
}

impl From<ReadError> for Error {
    /// File system errors keep their code; malformed content is
    /// `E_JOURNAL_CORRUPT`.
    fn from(error: ReadError) -> Self {
        match error {
            ReadError::Fs(error) => error.into(),
            ReadError::Format(error) => Error::new(ErrorCode::JournalCorrupt, error.to_string()),
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
