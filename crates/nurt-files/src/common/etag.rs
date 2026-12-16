// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::common::etag
// Responsibility:   Entity tags: text form, observed state of targets and `E_STALE`.
// Dependencies:     nurt_contracts, nurt_testkit, serde_json
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Entity tags: text form, observed state of targets and `E_STALE`.
//!
//! Records carry the entity tag of a file as text, and programs pass it back
//! in `if_match`. The text form is
//! `<size>-<modified>-<volume>-<id low>-<id high>` in lower-case hexadecimal,
//! with the modification time in nanoseconds as its 64-bit two's complement,
//! followed by `-sha256:<hex>` when the tag holds a content hash.
//!
//! An effect stage observes every target in the plan step ([`observe`]),
//! checks `if_match` against the observation ([`check_if_match`]) and
//! declares the target with [`Observed::expectation`]; the log repeats the
//! check atomically with the change and fails with `E_STALE` when the target
//! changed in between.

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{
    AbsPath, ContentHash, Etag, EtagExpectation, FileKind, FileMeta, Follow, Fs, FsErrorKind,
};
use nurt_contracts::log::Expect;
use serde_json::Value as Json;

/// Text form of an entity tag.
///
/// # Examples
///
/// ```
/// use nurt_contracts::fs::{Etag, FileId};
/// use nurt_files::common::etag::{etag_text, parse_etag};
///
/// let tag = Etag {
///     size: 255,
///     modified_ns: 16,
///     file_id: FileId { volume: 1, low: 2, high: 0 },
///     hash: None,
/// };
/// assert_eq!(etag_text(&tag), "ff-10-1-2-0");
/// assert_eq!(parse_etag("ff-10-1-2-0")?, tag);
/// # Ok::<(), nurt_contracts::error::Error>(())
/// ```
/// The example shows the use of `etag_text`.
#[must_use]
pub fn etag_text(etag: &Etag) -> String {
    etag.to_text()
}

/// Parses the text form of an entity tag.
///
/// # Errors
///
/// Fails with `E_INVALID_VALUE` when the text is not an entity tag.
pub fn parse_etag(text: &str) -> Result<Etag> {
    Etag::parse_text(text).ok_or_else(|| syntax_error(text))
}

/// Parses the value of `if_match`: the text form of an entity tag, or a
/// content hash alone (`sha256:<hex>`).
///
/// # Errors
///
/// Fails with `E_INVALID_VALUE` when the text is neither.
pub fn parse_expectation(text: &str) -> Result<EtagExpectation> {
    EtagExpectation::parse(text).ok_or_else(|| syntax_error(text))
}

/// Builds the error of an entity tag that cannot be parsed.
fn syntax_error(text: &str) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!(
            "`{text}` is not an etag: pass the `etag` field of a record read earlier, or `sha256:<hash>`"
        ),
    )
    .with_problem("etag_syntax")
    .with_found(text)
}

/// State of a target observed in the plan step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Observed {
    /// The target does not exist.
    Absent,
    /// The target exists; metadata of the entry itself, a link in the last
    /// component not followed.
    Present(FileMeta, Option<ContentHash>),
}

impl Observed {
    /// Returns `true` when the target exists.
    #[must_use]
    pub fn exists(&self) -> bool {
        matches!(self, Self::Present(..))
    }

    /// Metadata of an existing target.
    #[must_use]
    pub fn meta(&self) -> Option<&FileMeta> {
        match self {
            Self::Absent => None,
            Self::Present(meta, _) => Some(meta),
        }
    }

    /// Entity tag of an existing target.
    #[must_use]
    pub fn etag(&self) -> Option<Etag> {
        match self {
            Self::Absent => None,
            Self::Present(meta, hash) => Some(Etag {
                hash: *hash,
                ..meta.etag()
            }),
        }
    }

    /// State the log checks immediately before the change:
    /// [`Expect::Absent`] for a missing target, otherwise
    /// [`Expect::Etag`] with the observed tag.
    #[must_use]
    pub fn expectation(&self) -> Expect {
        match self {
            Self::Absent => Expect::Absent,
            Self::Present(..) => self.etag().map_or(Expect::Absent, Expect::Etag),
        }
    }
}

/// Observes a target without following a link in its last component, as the
/// log does when it checks [`Expect::Etag`].
///
/// # Errors
///
/// Fails with the error of the file system for any failure other than a
/// missing entry, for example `E_PERMISSION` or `E_IO`.
pub fn observe(fs: &dyn Fs, path: &AbsPath) -> Result<Observed> {
    match fs.metadata(path, Follow::NoFollow) {
        Ok(meta) => Ok(Observed::Present(meta, None)),
        Err(error) if error.kind == FsErrorKind::NotFound => Ok(Observed::Absent),
        Err(error) => Err(error.into()),
    }
}

/// Checks the tag expected by `if_match` against the observed state.
///
/// The content hash is compared when both the expected tag and the
/// observation hold one; use [`check_if_match_hashed`] for an observation made
/// by [`observe`], which holds the metadata only.
///
/// # Errors
///
/// Fails with `E_STALE` ([`stale_error`]) when a tag is expected and the
/// target is missing or has another tag.
pub fn check_if_match(path: &AbsPath, observed: &Observed, expected: Option<&Etag>) -> Result<()> {
    let Some(expected) = expected else {
        return Ok(());
    };
    let actual = observed.etag();
    if actual
        .as_ref()
        .is_some_and(|actual| actual.matches(expected))
    {
        Ok(())
    } else {
        Err(stale_error(path, expected, actual.as_ref()))
    }
}

/// Checks the tag expected by `if_match` against an observation made by
/// [`observe`], including the content hash.
///
/// When the expected tag holds a content hash and the target is a regular
/// file, the content of the target is hashed and compared, so a tag whose
/// hash differs is stale even when size, modification time and file identity
/// agree.
///
/// # Errors
///
/// Fails as [`check_if_match`] and with the error of the file system when the
/// content cannot be hashed, for example `E_PERMISSION`.
pub fn check_if_match_hashed(
    fs: &dyn Fs,
    path: &AbsPath,
    observed: &Observed,
    expected: Option<&Etag>,
) -> Result<()> {
    let hashed;
    let observed = match (observed, expected.and_then(|tag| tag.hash)) {
        (Observed::Present(meta, None), Some(_)) if meta.kind == FileKind::File => {
            hashed = Observed::Present(meta.clone(), Some(fs.content_hash(path)?));
            &hashed
        }
        _ => observed,
    };
    check_if_match(path, observed, expected)
}

/// Checks the expectation of `if_match` against the observed state; a
/// hash-only expectation needs the hash in the observation, see
/// [`check_expectation_hashed`].
///
/// # Errors
///
/// Fails with `E_STALE` ([`stale_expectation`]) when a state is expected and
/// the target is missing or differs.
pub fn check_expectation(
    path: &AbsPath,
    observed: &Observed,
    expected: Option<&EtagExpectation>,
) -> Result<()> {
    let Some(expected) = expected else {
        return Ok(());
    };
    let actual = observed.etag();
    if actual
        .as_ref()
        .is_some_and(|actual| expected.matches(actual))
    {
        Ok(())
    } else {
        Err(stale_expectation(path, expected, actual.as_ref()))
    }
}

/// [`check_expectation`] for an observation made by [`observe`]: when the
/// expectation holds a content hash and the target is a regular file, the
/// content is hashed and compared.
///
/// # Errors
///
/// Fails as [`check_expectation`] and with the error of the file system when
/// the content cannot be hashed.
pub fn check_expectation_hashed(
    fs: &dyn Fs,
    path: &AbsPath,
    observed: &Observed,
    expected: Option<&EtagExpectation>,
) -> Result<()> {
    let hashed;
    let needs_hash = expected.is_some_and(EtagExpectation::needs_hash);
    let observed = match (observed, needs_hash) {
        (Observed::Present(meta, None), true) if meta.kind == FileKind::File => {
            hashed = Observed::Present(meta.clone(), Some(fs.content_hash(path)?));
            &hashed
        }
        _ => observed,
    };
    check_expectation(path, observed, expected)
}

/// `E_STALE` for a target that does not have the expected tag; `actual` is
/// `None` when the target no longer exists.
#[must_use]
pub fn stale_error(path: &AbsPath, expected: &Etag, actual: Option<&Etag>) -> Error {
    stale_expectation(path, &EtagExpectation::Tag(expected.clone()), actual)
}

/// `E_STALE` for a target that does not have the expected state: `expected`
/// as given and `actual` in the form of the expectation, which can be passed
/// back as the new `if_match`.
#[must_use]
pub fn stale_expectation(
    path: &AbsPath,
    expected: &EtagExpectation,
    actual: Option<&Etag>,
) -> Error {
    let message = match actual {
        Some(_) => {
            format!(
                "`{path}` changed since it was read: read it again and use the new etag, the `etag` field of `read` or `info` or `actual` of this error; the tag is accepted with or without its content hash (the ending `-sha256:<hex>`)"
            )
        }
        None => format!("`{path}` no longer exists: read it again before changing it"),
    };
    Error::new(ErrorCode::Stale, message)
        .with_expected(Json::from(expected.to_text()))
        .with_actual(actual.map_or(Json::Null, |tag| Json::from(expected.render_actual(tag))))
        .with_detail("path", Json::from(path.to_language_string()))
}

#[cfg(test)]
#[path = "tests/etag.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
