// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-log::error
// Responsibility:   Errors of reading and decoding the files of the log.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Errors of reading and decoding the files of the log.

use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::fs::FsError;

/// Error of decoding or encoding a log file.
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
    /// the log of an account. The entry is treated as damaged, so that
    /// one such entry does not stop the log.
    Unreadable(String),
}

impl std::fmt::Display for FormatError {
    /// Writes the description of the format error.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Decoding(detail) => write!(f, "malformed log file: {detail}"),
            Self::Encoding(detail) => write!(f, "log file cannot be encoded: {detail}"),
            Self::Version(version) => write!(f, "unsupported manifest version {version}"),
            Self::State(text) => write!(f, "unknown entry state `{}`", text.trim_end()),
            Self::Checksum => f.write_str("checksum of the item state file does not match"),
            Self::Unreadable(path) => {
                write!(f, "log file {path} cannot be read: permission denied")
            }
        }
    }
}

impl std::error::Error for FormatError {}

/// Error of reading a log file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// The file system failed.
    Fs(FsError),
    /// The content is malformed.
    Format(FormatError),
}

impl std::fmt::Display for ReadError {
    /// Writes the description of the wrapped error.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Fs(error) => error.fmt(f),
            Self::Format(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ReadError {}

impl From<FsError> for ReadError {
    /// Wraps the file system error.
    fn from(error: FsError) -> Self {
        Self::Fs(error)
    }
}

impl From<FormatError> for ReadError {
    /// Wraps the format error.
    fn from(error: FormatError) -> Self {
        Self::Format(error)
    }
}

impl From<ReadError> for Error {
    /// File system errors keep their code; malformed content is
    /// `E_TRASH_CORRUPT`.
    fn from(error: ReadError) -> Self {
        match error {
            ReadError::Fs(error) => error.into(),
            ReadError::Format(error) => Error::new(ErrorCode::TrashCorrupt, error.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use nurt_contracts::error::{Error, ErrorCode};
    use nurt_contracts::fs::{FsError, FsErrorKind};

    use super::{FormatError, ReadError};

    /// Covers the case: every format error names its cause.
    #[test]
    fn every_format_error_names_its_cause() {
        assert_eq!(
            FormatError::Decoding("bad".to_owned()).to_string(),
            "malformed log file: bad"
        );
        assert_eq!(
            FormatError::Encoding("bad".to_owned()).to_string(),
            "log file cannot be encoded: bad"
        );
        assert_eq!(
            FormatError::Version(9).to_string(),
            "unsupported manifest version 9"
        );
        assert_eq!(
            FormatError::State("odd\n".to_owned()).to_string(),
            "unknown entry state `odd`"
        );
        assert_eq!(
            FormatError::Checksum.to_string(),
            "checksum of the item state file does not match"
        );
        assert_eq!(
            FormatError::Unreadable("/v/f".to_owned()).to_string(),
            "log file /v/f cannot be read: permission denied"
        );
    }

    /// Covers the case: a read error displays the error it wraps.
    #[test]
    fn a_read_error_displays_the_error_it_wraps() {
        let format = FormatError::Checksum;
        assert_eq!(
            ReadError::from(format.clone()).to_string(),
            format.to_string()
        );
        let fs = FsError::new(FsErrorKind::NotFound, "read", None);
        assert_eq!(ReadError::from(fs.clone()).to_string(), fs.to_string());
    }

    /// Checks that malformed content is a corrupt log and a file system error keeps its code.
    #[test]
    fn malformed_content_is_a_corrupt_log_and_a_file_system_error_keeps_its_code() {
        let corrupt = Error::from(ReadError::Format(FormatError::Checksum));
        assert_eq!(corrupt.code(), ErrorCode::TrashCorrupt);
        let fs = FsError::new(FsErrorKind::NotFound, "read", None);
        let kept = Error::from(ReadError::Fs(fs.clone()));
        assert_eq!(kept.code(), Error::from(fs).code());
        assert_ne!(kept.code(), ErrorCode::TrashCorrupt);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
