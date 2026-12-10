// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::fs
// Responsibility:   File system interface.
// Dependencies:     schemars, serde
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! File system interface.
//!
//! The interface is split in two layers:
//!
//! * [`Fs`] is the read-only interface. Every command implementation receives
//!   a `&dyn Fs` and uses it to inspect entries, read content and describe
//!   volumes.
//! * [`FsWrite`] performs mutations. Every mutating method requires a
//!   [`TxScope`], a proof that a mutation transaction is active. Scopes are
//!   created only by log implementations, so command implementations never
//!   change data directly: they change data only through
//!   [`MutationTx`](crate::log::MutationTx).
//!
//! Non-file resources addressed like paths (for example `registry:` or `env:`)
//! are served by a [`Provider`]; writable providers implement
//! [`ProviderWrite`], which also requires a [`TxScope`].
//!
//! Paths are absolute ([`AbsPath`]); the language has no current directory.
//! Errors are reported as [`FsError`] with a classification ([`FsErrorKind`])
//! that maps to a stable language error code.
//!
//! # Test implementations
//!
//! A virtual file system used in tests implements [`Fs`] and [`FsWrite`] with
//! the reference semantics documented in the log specification of the
//! repository (section "Reference semantics for test implementations"): one
//! error kind per failure condition, deterministic directory order, entity
//! tags derived from size, modification time and file identity, and
//! timestamps taken from the injected clock.

use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io;
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::log::OpId;
use crate::value::Bytes;

/// Result alias of the file system layer.
pub type FsResult<T> = std::result::Result<T, FsError>;

/// Absolute, lexically normalised path in the native form of the host system.
///
/// Invariants: the path is absolute and contains no `.` or `..` components.
/// Symbolic links are not resolved. On Windows the long-path prefix (`\\?\`)
/// is added by the back end when calling the system and is never part of an
/// `AbsPath`.
///
/// Serialization uses the language form ([`AbsPath::to_language_string`]):
/// `/` separators and an upper-case drive letter on Windows. A path that is
/// not valid Unicode is serialized as an object that holds the display form
/// in `path` and the native bytes in `raw_path` (standard base64), so that a
/// persisted path leads back to the same entry; a path that is valid Unicode
/// stays a plain string.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AbsPath(PathBuf);

impl AbsPath {
    /// Absolute path from a POSIX-style literal of a test. On Windows a
    /// leading `/` gets the drive `C:`, so one literal names an absolute
    /// path on every platform.
    ///
    /// # Panics
    ///
    /// Panics when the literal is not an absolute path.
    #[doc(hidden)]
    #[must_use]
    #[allow(clippy::panic)] // test-support constructor; a wrong literal is a defect of the test
    pub fn for_test(text: &str) -> Self {
        #[cfg(windows)]
        let text = if text.starts_with('/') && !text.starts_with("//") {
            format!("C:{text}")
        } else {
            text.to_owned()
        };
        #[cfg(not(windows))]
        let text = text.to_owned();
        Self::new(text).unwrap_or_else(|error| panic!("the test path is not absolute: {error:?}"))
    }

    /// Creates an absolute path after lexical normalisation.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::InvalidPath`] when the path is relative,
    /// when a `..` component would escape the root, when it contains a NUL
    /// character or, on Windows, when it carries the long-path prefix `\\?\`.
    pub fn new(path: impl Into<PathBuf>) -> FsResult<Self> {
        let path: PathBuf = path.into();
        if !path.is_absolute() || path.to_string_lossy().contains('\0') {
            return Err(FsError::new(
                FsErrorKind::InvalidPath,
                "abs_path",
                Some(&path),
            ));
        }
        let mut out = PathBuf::new();
        for component in path.components() {
            match component {
                Component::Prefix(prefix)
                    if matches!(
                        prefix.kind(),
                        Prefix::Verbatim(_) | Prefix::VerbatimUNC(..) | Prefix::VerbatimDisk(_)
                    ) =>
                {
                    return Err(FsError::new(
                        FsErrorKind::InvalidPath,
                        "abs_path",
                        Some(&path),
                    ));
                }
                Component::CurDir => {}
                Component::ParentDir => {
                    let at_root = out.parent().is_none();
                    if at_root || !out.pop() {
                        return Err(FsError::new(
                            FsErrorKind::InvalidPath,
                            "abs_path",
                            Some(&path),
                        ));
                    }
                }
                other => out.push(other.as_os_str()),
            }
        }
        Ok(Self(out))
    }

    /// Native path for system calls.
    pub fn as_path(&self) -> &Path {
        &self.0
    }

    /// Parent directory; `None` for a root.
    pub fn parent(&self) -> Option<AbsPath> {
        self.0.parent().map(|parent| AbsPath(parent.to_path_buf()))
    }

    /// Last component; `None` for a root.
    pub fn file_name(&self) -> Option<&OsStr> {
        self.0.file_name()
    }

    /// Joins a single file name.
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::InvalidPath`] when `name` is empty, is `.`
    /// or `..`, or contains a separator or a NUL character. On Windows a colon is rejected as
    /// well, because a name that starts with a drive prefix replaces the
    /// whole path when it is joined.
    pub fn join_name(&self, name: &str) -> FsResult<AbsPath> {
        let invalid = name.is_empty()
            || name == "."
            || name == ".."
            || name.contains(['/', '\0'])
            || (cfg!(windows) && name.contains(['\\', ':']));
        if invalid {
            return Err(FsError::new(
                FsErrorKind::InvalidPath,
                "join_name",
                Some(&self.0),
            ));
        }
        Ok(AbsPath(self.0.join(name)))
    }

    /// Whether `self` equals `other` or lies below it (lexical comparison).
    pub fn starts_with(&self, other: &AbsPath) -> bool {
        self.0.starts_with(&other.0)
    }

    /// Native bytes of the path when it is not valid Unicode, so that the
    /// language form (which replaces the invalid bytes) does not lead back to
    /// the entry; `None` for a path that is valid Unicode and on systems whose
    /// paths are not byte strings.
    pub fn raw_bytes(&self) -> Option<Bytes> {
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            self.0
                .to_str()
                .is_none()
                .then(|| Bytes::new(self.0.as_os_str().as_bytes().to_vec()))
        }
        #[cfg(not(unix))]
        {
            None
        }
    }

    /// Path from the native bytes given by [`AbsPath::raw_bytes`].
    ///
    /// # Errors
    ///
    /// Fails with [`FsErrorKind::InvalidPath`] when the path is relative,
    /// leads above the root, or the system does not take paths as bytes.
    pub fn from_raw_bytes(bytes: &[u8]) -> FsResult<Self> {
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            Self::new(PathBuf::from(OsStr::from_bytes(bytes)))
        }
        #[cfg(not(unix))]
        {
            let _ = bytes;
            Err(FsError::new(
                FsErrorKind::InvalidPath,
                "abs_path",
                None::<&Path>,
            ))
        }
    }

    /// Language form: `/` separators, upper-case drive letter on Windows.
    pub fn to_language_string(&self) -> String {
        let text = self.0.to_string_lossy();
        if cfg!(windows) {
            let mut text = text.replace('\\', "/");
            if text.as_bytes().get(1) == Some(&b':')
                && let Some(drive) = text.get_mut(..1)
            {
                drive.make_ascii_uppercase();
            }
            text
        } else {
            text.into_owned()
        }
    }
}

impl fmt::Debug for AbsPath {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AbsPath({})", self.to_language_string())
    }
}

impl fmt::Display for AbsPath {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_language_string())
    }
}

impl AsRef<Path> for AbsPath {
    /// Returns the value as a reference.
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

/// Serialized form of a path that is not valid Unicode.
#[derive(Serialize, Deserialize)]
struct RawPathForm {
    path: String,
    raw_path: Bytes,
}

/// Serialized forms of a path: text, or the object of [`RawPathForm`].
#[derive(Deserialize)]
#[serde(untagged)]
enum PathForm {
    Text(String),
    Raw(RawPathForm),
}

impl Serialize for AbsPath {
    /// Serializes the value.
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        match self.raw_bytes() {
            None => serializer.serialize_str(&self.to_language_string()),
            Some(raw) => RawPathForm {
                path: self.to_language_string(),
                raw_path: raw,
            }
            .serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for AbsPath {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        match PathForm::deserialize(deserializer)? {
            PathForm::Text(text) => AbsPath::new(PathBuf::from(text)),
            PathForm::Raw(form) => AbsPath::from_raw_bytes(form.raw_path.as_slice()),
        }
        .map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for AbsPath {
    /// Returns the name of the schema of the type.
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("AbsPath")
    }

    /// Returns the JSON schema of the type.
    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "anyOf": [
                { "type": "string" },
                {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "raw_path": { "type": "string", "contentEncoding": "base64" }
                    },
                    "required": ["path", "raw_path"]
                }
            ],
            "description": "Absolute, normalised path in language form (`/` separators); a path that is not valid Unicode is an object with the display form `path` and the native bytes `raw_path`."
        })
    }
}

/// Identity key of a path on its volume, used to detect that two spellings
/// denote the same entry (case-insensitive volumes, Unicode normalisation).
///
/// Linux uses raw bytes. macOS and Windows use NFC followed by case folding
/// when the volume is case-insensitive. Produced by [`Fs::path_key`].
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub struct PathKey(pub Vec<u8>);

/// SHA-256 digest of content.
///
/// The text form is `sha256:` followed by 64 lower-case hexadecimal digits;
/// it is also the serialized form.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct ContentHash(pub [u8; 32]);

impl ContentHash {
    /// Prefix of the text form.
    pub const PREFIX: &'static str = "sha256:";

    /// Parses the text form.
    ///
    /// # Errors
    ///
    /// Fails with [`ContentHashError`] when the prefix is missing, the length
    /// is not 64 digits or a digit is not a lower-case hexadecimal digit.
    pub fn parse(text: &str) -> std::result::Result<Self, ContentHashError> {
        let digits = text.strip_prefix(Self::PREFIX).ok_or(ContentHashError)?;
        let digits = digits.as_bytes();
        let mut out = [0_u8; 32];
        if digits.len() != 2 * out.len() {
            return Err(ContentHashError);
        }
        let (pairs, _) = digits.as_chunks::<2>();
        for (slot, &[high, low]) in out.iter_mut().zip(pairs) {
            let high = hex_value(high).ok_or(ContentHashError)?;
            let low = hex_value(low).ok_or(ContentHashError)?;
            *slot = (high << 4) | low;
        }
        Ok(Self(out))
    }
}

/// Returns the value of the hexadecimal digit.
const fn hex_value(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        _ => None,
    }
}

impl fmt::Display for ContentHash {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(Self::PREFIX)?;
        for byte in &self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for ContentHash {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ContentHash({self})")
    }
}

impl std::str::FromStr for ContentHash {
    type Err = ContentHashError;

    /// Parses the value from text.
    fn from_str(text: &str) -> std::result::Result<Self, Self::Err> {
        Self::parse(text)
    }
}

impl From<ContentHash> for String {
    /// Converts the value into this type.
    fn from(hash: ContentHash) -> Self {
        hash.to_string()
    }
}

impl TryFrom<String> for ContentHash {
    type Error = ContentHashError;

    /// Converts the value into this type, reporting an error when it is invalid.
    fn try_from(text: String) -> std::result::Result<Self, Self::Error> {
        Self::parse(&text)
    }
}

impl JsonSchema for ContentHash {
    /// Returns the name of the schema of the type.
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("ContentHash")
    }

    /// Returns the JSON schema of the type.
    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "pattern": "^sha256:[0-9a-f]{64}$",
            "description": "SHA-256 digest: `sha256:` followed by 64 lower-case hexadecimal digits."
        })
    }
}

/// Error of [`ContentHash::parse`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentHashError;

impl fmt::Display for ContentHashError {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("expected `sha256:` followed by 64 lower-case hexadecimal digits")
    }
}

impl std::error::Error for ContentHashError {}

/// Platform file identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct FileId {
    /// Device number (Unix `st_dev`) or volume serial number (Windows).
    pub volume: u64,
    /// Inode number (Unix) or low part of the 128-bit file id (Windows).
    pub low: u64,
    /// High part of the 128-bit file id (Windows); zero on Unix.
    pub high: u64,
}

/// Entity tag of a file as observed by a read stage.
///
/// Carried in records from the read stage to the mutation stage. Two tags
/// match when size, modification time and file identity are equal; `hash` is
/// compared only when both tags carry it ([`Etag::matches`]). A read stage
/// that read the content puts the hash of the bytes it returned into the tag,
/// because a same-size rewrite within the timestamp granularity of the file
/// system changes none of the other fields; the log then compares the hash
/// with the current content. A tag from metadata only (`list`, `find`, `info`,
/// the git apply) is checked by metadata. A mismatch
/// between the tag and the state at mutation time yields `E_STALE`. When
/// `hash` is present, the log reuses it as the hash of the previous
/// content without reading the file again.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Etag {
    /// Size in bytes.
    pub size: u64,
    /// Modification time, nanoseconds since the Unix epoch.
    pub modified_ns: i64,
    /// Platform file identity.
    pub file_id: FileId,
    /// Content hash, when the read stage computed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<ContentHash>,
}

impl Etag {
    /// Whether the tag denotes the same state as `other`, by the rule given in
    /// the type documentation.
    pub fn matches(&self, other: &Etag) -> bool {
        let hashes_agree = match (&self.hash, &other.hash) {
            (Some(left), Some(right)) => left == right,
            _ => true,
        };
        self.size == other.size
            && self.modified_ns == other.modified_ns
            && self.file_id == other.file_id
            && hashes_agree
    }

    /// Text form of the tag, as records carry it:
    /// `<size>-<modified>-<volume>-<id low>-<id high>` in lower-case
    /// hexadecimal, with the modification time as its 64-bit two's
    /// complement, followed by `-sha256:<hex>` when the tag holds a hash.
    #[must_use]
    pub fn to_text(&self) -> String {
        let modified = u64::from_ne_bytes(self.modified_ns.to_ne_bytes());
        let mut text = format!(
            "{:x}-{modified:x}-{:x}-{:x}-{:x}",
            self.size, self.file_id.volume, self.file_id.low, self.file_id.high
        );
        if let Some(hash) = &self.hash {
            text.push('-');
            text.push_str(&hash.to_string());
        }
        text
    }

    /// Parses the text form of [`Etag::to_text`]; `None` when `text` is not a
    /// tag in that form.
    #[must_use]
    pub fn parse_text(text: &str) -> Option<Etag> {
        let mut parts = text.split('-');
        let mut numbers = [0_u64; 5];
        for slot in &mut numbers {
            let part = parts.next().filter(|part| {
                !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_hexdigit())
            })?;
            *slot = u64::from_str_radix(part, 16).ok()?;
        }
        let hash = match parts.next() {
            Some(part) => Some(ContentHash::parse(part).ok()?),
            None => None,
        };
        if parts.next().is_some() {
            return None;
        }
        let [size, modified, volume, low, high] = numbers;
        Some(Etag {
            size,
            modified_ns: i64::from_ne_bytes(modified.to_ne_bytes()),
            file_id: FileId { volume, low, high },
            hash,
        })
    }
}

/// State a caller expects of a file, as `if_match` states it: a full tag in
/// the text form of [`Etag::to_text`], the content hash alone
/// (`sha256:<hex>`), or the first digits of the content hash, as the reports
/// show it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum EtagExpectation {
    /// Tag of size, modification time and identity, optionally with a hash.
    Tag(Etag),
    /// Content hash only.
    Hash(ContentHash),
    /// The first digits of the content hash, in lower case, at least
    /// [`EtagExpectation::MIN_HASH_DIGITS`] of them.
    HashPrefix(String),
}

impl EtagExpectation {
    /// Fewest digits of a content hash that name a state, as in the digits
    /// that the reports show.
    pub const MIN_HASH_DIGITS: usize = 8;

    /// Parses one of the forms; `None` when `text` is none of them.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match ContentHash::parse(text) {
            Ok(hash) => Some(Self::Hash(hash)),
            Err(_) => Etag::parse_text(text)
                .map(Self::Tag)
                .or_else(|| Self::parse_prefix(text)),
        }
    }

    /// Reads the first digits of a content hash, with or without `sha256:`.
    fn parse_prefix(text: &str) -> Option<Self> {
        let written = text.trim();
        let digits = written.strip_prefix(ContentHash::PREFIX).unwrap_or(written);
        let digits_count = digits.len();
        let fits = (Self::MIN_HASH_DIGITS..2 * 32).contains(&digits_count);
        (fits && digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .then(|| Self::HashPrefix(digits.to_ascii_lowercase()))
    }

    /// Whether the expectation needs the content hash of the target to be
    /// decided.
    #[must_use]
    pub fn needs_hash(&self) -> bool {
        match self {
            Self::Tag(tag) => tag.hash.is_some(),
            Self::Hash(_) | Self::HashPrefix(_) => true,
        }
    }

    /// Content hash the expectation holds, when it holds the whole of one.
    #[must_use]
    pub fn hash(&self) -> Option<ContentHash> {
        match self {
            Self::Tag(tag) => tag.hash,
            Self::Hash(hash) => Some(*hash),
            Self::HashPrefix(_) => None,
        }
    }

    /// Whether `actual` denotes the expected state. A hash-only expectation
    /// needs the hash in `actual`.
    #[must_use]
    pub fn matches(&self, actual: &Etag) -> bool {
        match self {
            Self::Tag(tag) => tag.matches(actual),
            Self::Hash(hash) => actual.hash.as_ref() == Some(hash),
            Self::HashPrefix(prefix) => actual.hash.as_ref().is_some_and(|hash| {
                let text = hash.to_string();
                text.strip_prefix(ContentHash::PREFIX)
                    .is_some_and(|digits| digits.starts_with(prefix.as_str()))
            }),
        }
    }

    /// Text of the expectation in the form it was given.
    #[must_use]
    pub fn to_text(&self) -> String {
        match self {
            Self::Tag(tag) => tag.to_text(),
            Self::Hash(hash) => hash.to_string(),
            Self::HashPrefix(prefix) => format!("{}{prefix}", ContentHash::PREFIX),
        }
    }

    /// Text of `actual` in the form of this expectation, so that it can be
    /// given back as the new `if_match`: the hash alone for a hash-only
    /// expectation whose actual hash is known, the tag without a hash for a
    /// tag given without one (the form of `info`), the full tag otherwise.
    #[must_use]
    pub fn render_actual(&self, actual: &Etag) -> String {
        match (self, &actual.hash) {
            (Self::Hash(_) | Self::HashPrefix(_), Some(hash)) => hash.to_string(),
            (Self::Tag(tag), _) if tag.hash.is_none() => Etag {
                hash: None,
                ..actual.clone()
            }
            .to_text(),
            _ => actual.to_text(),
        }
    }
}

/// Kind of a special entry that the log can create: a named pipe or a
/// device node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SpecialKind {
    /// Named pipe (FIFO).
    Fifo,
    /// Character device node.
    Char,
    /// Block device node.
    Block,
}

impl SpecialKind {
    /// Name used by the language: `fifo`, `char` or `block`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fifo => "fifo",
            Self::Char => "char",
            Self::Block => "block",
        }
    }
}

/// A special entry: its kind and, for a device node, its device numbers.
///
/// # Examples
///
/// ```
/// use nurt_contracts::fs::{SpecialKind, SpecialNode};
///
/// let node = SpecialNode::device(SpecialKind::Char, 1, 3);
/// assert_eq!((node.major, node.minor), (1, 3));
/// assert_eq!(SpecialNode::fifo().kind, SpecialKind::Fifo);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct SpecialNode {
    /// Kind of the entry.
    pub kind: SpecialKind,
    /// Major device number; 0 for a named pipe.
    pub major: u32,
    /// Minor device number; 0 for a named pipe.
    pub minor: u32,
}

impl SpecialNode {
    /// A named pipe.
    #[must_use]
    pub const fn fifo() -> Self {
        Self {
            kind: SpecialKind::Fifo,
            major: 0,
            minor: 0,
        }
    }

    /// A device node of `kind` with the given numbers.
    #[must_use]
    pub const fn device(kind: SpecialKind, major: u32, minor: u32) -> Self {
        Self { kind, major, minor }
    }
}

/// Kind of a directory entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FileKind {
    /// Regular file.
    File,
    /// Directory.
    Directory,
    /// Symbolic link.
    Symlink,
    /// Windows junction (mount-point reparse point).
    Junction,
    /// Device, FIFO, socket or other special entry.
    Special,
}

/// Whether to follow a symbolic link in the last path component.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Follow {
    /// Report the link itself (`lstat`, `FILE_FLAG_OPEN_REPARSE_POINT`).
    NoFollow,
    /// Report the link target.
    Follow,
}

/// Basic metadata of an entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FileMeta {
    /// Entry kind.
    pub kind: FileKind,
    /// Logical size in bytes.
    pub size: u64,
    /// Unix permission bits; on Windows synthesised from the read-only
    /// attribute.
    pub mode: u32,
    /// User id of the file (Unix); `None` on Windows, where
    /// [`ExtendedMeta::account_sid`] identifies the account.
    pub uid: Option<u32>,
    /// Group id of the file (Unix).
    pub gid: Option<u32>,
    /// Number of hard links.
    pub links: u64,
    /// Modification time, nanoseconds since the Unix epoch.
    pub modified_ns: i64,
    /// Access time, nanoseconds since the Unix epoch.
    pub accessed_ns: Option<i64>,
    /// Birth time, when the system reports it.
    pub created_ns: Option<i64>,
    /// Status change time (Unix `ctime`), when the system reports it.
    pub changed_ns: Option<i64>,
    /// File identity.
    pub file_id: FileId,
    /// Windows file attribute bits (`FILE_ATTRIBUTE_*`); zero on Unix.
    pub windows_attributes: u32,
}

/// Width of the window before "now" in which a modification time does not
/// tell two contents apart. File systems store modification times with a
/// granularity from a few milliseconds (ZFS, ext4 without multigrain
/// timestamps) up to 2 s (FAT) and 1 s (HFS+), so a rewrite of the same size
/// within that window can leave the stored time unchanged. 3 s covers the
/// coarsest of them. A file modified inside the window is racy, as in the Git
/// index.
pub const RACY_WINDOW: Duration = Duration::from_secs(3);

/// Modification times at or after the returned value (nanoseconds since the
/// Unix epoch) are racy for a reader that looks at `now`.
#[must_use]
pub fn racy_cutoff_ns(now: SystemTime) -> i64 {
    let cutoff = now.checked_sub(RACY_WINDOW).unwrap_or(UNIX_EPOCH);
    cutoff.duration_since(UNIX_EPOCH).map_or(0, |since| {
        i64::try_from(since.as_nanos()).unwrap_or(i64::MAX)
    })
}

impl FileMeta {
    /// Whether a rewrite of this file at the time of `now` could leave its
    /// size, modification time and identity unchanged: a regular file whose
    /// modification time lies within [`RACY_WINDOW`] before `now` or after it.
    #[must_use]
    pub fn is_racy(&self, now: SystemTime) -> bool {
        self.kind == FileKind::File && self.modified_ns >= racy_cutoff_ns(now)
    }

    /// Entity tag of this state, without content hash.
    pub fn etag(&self) -> Etag {
        Etag {
            size: self.size,
            modified_ns: self.modified_ns,
            file_id: self.file_id,
            hash: None,
        }
    }
}

/// One extended attribute.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Xattr {
    /// Attribute name including namespace (for example `user.mime`,
    /// `security.selinux`, `com.apple.quarantine`).
    pub name: OsString,
    /// Raw value.
    pub value: Vec<u8>,
}

/// One NTFS alternate data stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AlternateStream {
    /// Stream name without the leading colon and type suffix.
    pub name: String,
    /// Stream size in bytes.
    pub size: u64,
}

/// Complete metadata needed to restore an entry exactly.
///
/// Stored next to preserved content and compared in the metadata round-trip
/// tests (before the change and after undo).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExtendedMeta {
    /// Basic metadata.
    pub basic: FileMeta,
    /// Extended attributes, including POSIX ACL attributes on Linux.
    pub xattrs: Vec<Xattr>,
    /// Platform ACL in a serialised platform form (macOS `acl_t` text,
    /// Windows self-relative security descriptor with DACL and SACL).
    pub acl: Option<Vec<u8>>,
    /// Security identifier of the account of the file (Windows), in string
    /// form.
    pub account_sid: Option<String>,
    /// File flags (Linux `FS_IOC_GETFLAGS`, BSD `st_flags`).
    pub flags: Option<u64>,
    /// NTFS alternate data streams (content is preserved separately).
    pub streams: Vec<AlternateStream>,
    /// Target of a symbolic link or junction.
    pub link_target: Option<PathBuf>,
}

/// Change of metadata requested by a command.
///
/// Every field is optional; absent fields are left unchanged.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MetaChange {
    /// New permission bits.
    pub mode: Option<u32>,
    /// New user id.
    pub uid: Option<u32>,
    /// New group id.
    pub gid: Option<u32>,
    /// New modification time, nanoseconds since the Unix epoch.
    pub modified_ns: Option<i64>,
    /// New access time, nanoseconds since the Unix epoch.
    pub accessed_ns: Option<i64>,
    /// New birth time, where the system allows setting it.
    pub created_ns: Option<i64>,
    /// Extended attributes to set.
    pub set_xattrs: Vec<Xattr>,
    /// Names of extended attributes to remove.
    pub remove_xattrs: Vec<OsString>,
    /// Replacement ACL in platform form.
    pub acl: Option<Vec<u8>>,
    /// Windows attribute bits to set.
    pub set_windows_attributes: u32,
    /// Windows attribute bits to clear.
    pub clear_windows_attributes: u32,
}

/// Result of transferring metadata from an old entry to its replacement.
///
/// Used by the exchange overwrite strategy: when any element could not be
/// transferred, the strategy is abandoned and the next one is used.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MetaTransferReport {
    /// Elements that could not be transferred (for example `account`,
    /// `xattr:security.selinux`, `stream:Summary`).
    pub not_transferred: Vec<String>,
}

impl MetaTransferReport {
    /// True when every element was transferred.
    pub fn is_complete(&self) -> bool {
        self.not_transferred.is_empty()
    }
}

/// One entry returned by [`Fs::read_dir`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DirEntry {
    /// Entry name as stored by the file system.
    pub name: OsString,
    /// Entry kind, when known without an extra system call.
    pub kind: Option<FileKind>,
}

/// Identity of a volume (file system instance).
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub struct VolumeId {
    /// Device number or volume serial number.
    pub dev: u64,
    /// File system UUID when available; stable across reboots.
    pub uuid: Option<String>,
    /// Btrfs subvolume id, or zero.
    pub subvolume: u64,
}

/// Class of a volume; decides whether the log is enabled by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum VolumeKind {
    /// Local fixed disk.
    Fixed,
    /// Removable medium.
    Removable,
    /// Network file system.
    Network,
    /// Memory-backed file system (`tmpfs`, `ramfs`).
    Memory,
    /// Overlay file system (container root). The log is enabled by
    /// default; entries that live only in a lower layer are preserved by copy,
    /// because renaming them across layers fails with a cross-device error.
    Overlay,
    /// Anything else.
    Other,
}

/// File system capabilities relevant to commands and preservation strategies.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FsFeatures {
    /// Atomic exchange of two names (`RENAME_EXCHANGE`, `RENAME_SWAP`).
    pub exchange: bool,
    /// Rename that fails when the destination exists.
    pub rename_noreplace: bool,
    /// Replace with backup name (`ReplaceFileW`).
    pub replace_with_backup: bool,
    /// Hard links.
    pub hardlink: bool,
    /// Block sharing clones (`FICLONE`, `clonefile`, block cloning on ReFS).
    pub reflink: bool,
    /// Extended attributes.
    pub xattr: bool,
    /// ACLs.
    pub acl: bool,
    /// NTFS alternate data streams.
    pub alternate_streams: bool,
    /// Durable metadata after a flush (false for FAT and some network shares).
    pub durable_metadata: bool,
    /// Case-sensitive names.
    pub case_sensitive: bool,
    /// Names are stored decomposed (NFD), as on HFS+.
    pub decomposes_names: bool,
}

/// Description of a volume.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VolumeInfo {
    /// Volume identity.
    pub id: VolumeId,
    /// Mount point (Unix) or volume root (Windows).
    pub mount: AbsPath,
    /// File system type name (`ext4`, `apfs`, `ntfs`, `overlay`, and so on).
    pub fs_type: String,
    /// Volume class.
    pub kind: VolumeKind,
    /// Capabilities.
    pub features: FsFeatures,
    /// Rotational medium (affects reclaim parallelism).
    pub rotational: bool,
    /// Read-only mount.
    pub read_only: bool,
}

/// Space figures of a volume as seen by ordinary programs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SpaceInfo {
    /// Total capacity, or the account quota when smaller.
    pub total: u64,
    /// Free bytes available to the caller, after quotas.
    pub available: u64,
    /// Remaining account quota, when quotas are enforced.
    pub quota_remaining: Option<u64>,
    /// Size of the account quota, when quotas are enforced; reported together
    /// with `quota_remaining`.
    #[serde(default)]
    pub quota_limit: Option<u64>,
    /// Purgeable bytes reported by the system (macOS); informational only.
    pub purgeable_system: Option<u64>,
}

mod interfaces;
pub use self::interfaces::*;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
