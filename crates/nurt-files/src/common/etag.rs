// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::common::etag
// Responsibility:   Entity tags: text form, observed state of targets and `E_STALE`.
// Dependencies:     nurt_contracts, nurt_testkit, serde_json
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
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
//! declares the target with [`Observed::expect`]; the journal repeats the
//! check atomically with the change and fails with `E_STALE` when the target
//! changed in between.

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{
    AbsPath, ContentHash, Etag, EtagExpectation, FileKind, FileMeta, Follow, Fs, FsErrorKind,
};
use nurt_contracts::journal::Expect;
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

    /// State the journal checks immediately before the change:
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
/// journal does when it checks [`Expect::Etag`].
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
    let observed = match (observed, expected.and_then(EtagExpectation::hash)) {
        (Observed::Present(meta, None), Some(_)) if meta.kind == FileKind::File => {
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
            format!("`{path}` changed since it was read: read it again and use the new etag")
        }
        None => format!("`{path}` no longer exists: read it again before changing it"),
    };
    Error::new(ErrorCode::Stale, message)
        .with_expected(Json::from(expected.to_text()))
        .with_actual(actual.map_or(Json::Null, |tag| Json::from(expected.render_actual(tag))))
        .with_detail("path", Json::from(path.to_language_string()))
}

#[cfg(test)]
mod tests {
    use nurt_testkit::ctx::TestContext;

    use nurt_contracts::fs::FileId;

    use super::*;
    use crate::common::fixture::{abs, with_file};

    fn tag(modified_ns: i64, hash: Option<ContentHash>) -> Etag {
        Etag {
            size: 1024,
            modified_ns,
            file_id: FileId {
                volume: 0xfd01,
                low: 42,
                high: 7,
            },
            hash,
        }
    }

    #[test]
    fn text_form_round_trips_negative_times_and_hashes() {
        let hash = ContentHash([0xab; 32]);
        for etag in [
            tag(-1, None),
            tag(i64::MIN, Some(hash)),
            tag(i64::MAX, None),
        ] {
            assert_eq!(parse_etag(&etag_text(&etag)).unwrap(), etag);
        }
        let text = etag_text(&tag(0, Some(hash)));
        assert!(text.ends_with(&format!("-{hash}")));
    }

    #[test]
    fn malformed_text_is_rejected() {
        for text in [
            "",
            "1-2-3-4",
            "1-2-3-4-x",
            "1-2-3--5",
            "+1-2-3-4-5",
            "1-2-3-4-5-sha256:00",
            "1-2-3-4-5-sha256:0000000000000000000000000000000000000000000000000000000000000000-6",
            "10000000000000000-0-0-0-0",
        ] {
            let error = parse_etag(text).unwrap_err();
            assert_eq!(error.code(), ErrorCode::InvalidValue, "{text}");
            assert_eq!(error.problem.as_deref(), Some("etag_syntax"));
        }
    }

    #[test]
    fn observation_reports_present_and_absent_targets() {
        let (test, path) = with_file("/data/a.txt", b"abc");
        let observed = observe(test.fs().as_ref(), &path).unwrap();
        assert!(observed.exists());
        assert_eq!(observed.meta().map(|meta| meta.size), Some(3));
        let tag = observed.etag().unwrap();
        assert_eq!(observed.expectation(), Expect::Etag(tag));

        let missing = observe(test.fs().as_ref(), &abs("/data/b.txt")).unwrap();
        assert_eq!(missing, Observed::Absent);
        assert!(!missing.exists());
        assert_eq!(missing.etag(), None);
        assert_eq!(missing.expectation(), Expect::Absent);
    }

    #[test]
    fn observation_propagates_other_failures() {
        let (test, path) = with_file("/data/a.txt", b"abc");
        let inner = path.join_name("inner").unwrap();
        let error = observe(test.fs().as_ref(), &inner).unwrap_err();
        assert_ne!(error.code(), ErrorCode::NotFound);
    }

    #[test]
    fn if_match_passes_for_the_observed_tag() {
        let (test, path) = with_file("/data/a.txt", b"abc");
        let observed = observe(test.fs().as_ref(), &path).unwrap();
        let current = observed.etag().unwrap();
        check_if_match(&path, &observed, Some(&current)).unwrap();
        check_if_match(&path, &observed, None).unwrap();
        check_if_match(&path, &Observed::Absent, None).unwrap();
    }

    #[test]
    fn if_match_fails_with_stale_for_changed_or_missing_targets() {
        let test = TestContext::new();
        let path = abs("/data/a.txt");
        test.fs().write_file(&path, b"abc").unwrap();
        let before = observe(test.fs().as_ref(), &path).unwrap().etag().unwrap();
        test.fs().write_file(&path, b"abcdef").unwrap();
        let after = observe(test.fs().as_ref(), &path).unwrap();

        let changed = check_if_match(&path, &after, Some(&before)).unwrap_err();
        assert_eq!(changed.code(), ErrorCode::Stale);
        assert_eq!(changed.expected, Some(Json::from(etag_text(&before))));
        assert_eq!(
            changed.actual,
            Some(Json::from(etag_text(&after.etag().unwrap())))
        );
        assert_eq!(
            changed.details.get("path"),
            Some(&Json::from(path.to_language_string()))
        );

        let missing = check_if_match(&path, &Observed::Absent, Some(&before)).unwrap_err();
        assert_eq!(missing.code(), ErrorCode::Stale);
        assert_eq!(missing.actual, Some(Json::Null));
        assert!(missing.message.contains("no longer exists"));
    }

    #[test]
    fn hashed_check_rejects_a_tag_with_the_same_stat_and_another_hash() {
        let (test, path) = with_file("/data/a.txt", b"abc");
        let observed = observe(test.fs().as_ref(), &path).unwrap();
        let stat_only = observed.etag().unwrap();
        let real = test.fs().content_hash(&path).unwrap();
        let forged = Etag {
            hash: Some(ContentHash([0xab; 32])),
            ..stat_only.clone()
        };
        assert_ne!(forged.hash, Some(real));

        check_if_match(&path, &observed, Some(&forged)).unwrap();
        let stale =
            check_if_match_hashed(test.fs().as_ref(), &path, &observed, Some(&forged)).unwrap_err();
        assert_eq!(stale.code(), ErrorCode::Stale);

        let genuine = Etag {
            hash: Some(real),
            ..stat_only.clone()
        };
        check_if_match_hashed(test.fs().as_ref(), &path, &observed, Some(&genuine)).unwrap();
        check_if_match_hashed(test.fs().as_ref(), &path, &observed, Some(&stat_only)).unwrap();
        check_if_match_hashed(test.fs().as_ref(), &path, &observed, None).unwrap();
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
