// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::report
// Responsibility:   Effect report `nurt-report/1`.
// Dependencies:     schemars, serde
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Effect report `nurt-report/1`.
//!
//! Every program returns one [`Report`]. The report describes the **effect**
//! of the program, not the fact that it ran: the targets, the changes with
//! sizes and hashes before and after, a sample of differences, a summary for
//! bulk operations, unusual effects ([`Notable`]) and irreversible effects
//! ([`Irreversible`]).
//!
//! The report never says whether, until when or how an operation can be
//! undone. It carries the operation number ([`Report::op`]) and nothing else
//! about the log: no log state, no expiry, no countdown. The field
//! [`Report::irreversible`] is present only when an effect is irreversible;
//! its absence carries no information about undo. The state of log
//! entries is shown only by an explicit `history` query.
//!
//! The JSON form is described by the published schema
//! [`crate::schema::REPORT`]. Within major version 1 the format only gains
//! optional fields and new values of the enumerations marked as
//! non-exhaustive; readers ignore fields they do not know.
//!
//! # Examples
//!
//! ```
//! use nurt_contracts::report::{Notable, NotableEntry, Report, ReportStatus, Severity};
//!
//! let mut report = Report::new(ReportStatus::Ok, "replace");
//! report.op = Some(18);
//! report.notable.push(NotableEntry::new(Notable::ManyPerFile));
//! assert_eq!(report.notable[0].severity, Severity::Notice);
//! assert!(report.validate().is_ok());
//! ```

use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ast::AST_HASH_PREFIX;
use crate::continuation::Continuation;
use crate::error::{Error, ErrorCode};
use crate::value::{Bytes, Record, RecordKind};

pub use crate::record::{Change, ChangeAction, Hunk};

mod tree_flags;
pub use self::tree_flags::*;
#[cfg(test)]
mod tree_note_tests;

/// Number of hexadecimal digits of a SHA-256 digest.
const SHA256_HEX_DIGITS: usize = 64;

/// Name of the report format.
pub const REPORT_FORMAT: &str = "nurt-report/1";

/// Version written in the `nurt` field of every report produced by this
/// version of the contract.
pub const REPORT_VERSION: &str = "1.0";

/// Stable identifier (`$id`) of the published report schema.
pub const REPORT_SCHEMA_ID: &str = "https://nurt.danaco-group.pl/schema/nurt-report-1.schema.json";

/// Error returned when a text does not name a known value of a code
/// enumeration.
///
/// # Examples
///
/// ```
/// use nurt_contracts::report::Notable;
///
/// let error = "no_such_code".parse::<Notable>().unwrap_err();
/// assert_eq!(error.code(), "no_such_code");
/// assert_eq!(error.enumeration(), "Notable");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownCode {
    enumeration: &'static str,
    code: String,
}

impl UnknownCode {
    /// Name of the enumeration that was asked for the code.
    #[must_use]
    pub fn enumeration(&self) -> &'static str {
        self.enumeration
    }

    /// The code that was not recognized.
    #[must_use]
    pub fn code(&self) -> &str {
        &self.code
    }
}

impl fmt::Display for UnknownCode {
    /// Writes the description of the error.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown {} code `{}`", self.enumeration, self.code)
    }
}

impl std::error::Error for UnknownCode {}

/// Finds the value of a code enumeration whose stable code is `code`.
fn parse_code<T: Copy>(
    all: &[T],
    as_str: fn(T) -> &'static str,
    enumeration: &'static str,
    code: &str,
) -> Result<T, UnknownCode> {
    all.iter()
        .copied()
        .find(|value| as_str(*value) == code)
        .ok_or_else(|| UnknownCode {
            enumeration,
            code: code.to_owned(),
        })
}

/// Outcome of a program as a whole.
///
/// | Status | Meaning |
/// |---|---|
/// | `ok` | the program finished; a changing program applied its effect |
/// | `planned` | preview: targets and effect computed, nothing changed |
/// | `running` | a program started in the background is still running; the report carries the job |
/// | `partial` | the effect was applied to part of the targets; the rest is listed in `irreversible` or `error` |
/// | `rolled_back` | the effect was applied and then reverted because a later check failed |
/// | `failed` | the program stopped with an error; see `error` |
///
/// # Examples
///
/// ```
/// use nurt_contracts::report::ReportStatus;
///
/// assert_eq!(ReportStatus::RolledBack.as_str(), "rolled_back");
/// assert_eq!("planned".parse::<ReportStatus>(), Ok(ReportStatus::Planned));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ReportStatus {
    /// The program finished.
    Ok,
    /// Preview: the effect was computed and nothing was changed.
    Planned,
    /// A background program is still running.
    Running,
    /// The effect was applied to part of the targets only.
    Partial,
    /// The effect was applied and then reverted.
    RolledBack,
    /// The program stopped with an error.
    Failed,
}

impl ReportStatus {
    /// Every status, in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Ok,
        Self::Planned,
        Self::Running,
        Self::Partial,
        Self::RolledBack,
        Self::Failed,
    ];

    /// Returns the stable code of the status, as written in JSON.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Planned => "planned",
            Self::Running => "running",
            Self::Partial => "partial",
            Self::RolledBack => "rolled_back",
            Self::Failed => "failed",
        }
    }

    /// Whether a report with this status must carry an error.
    #[must_use]
    pub const fn requires_error(self) -> bool {
        matches!(self, Self::Failed | Self::RolledBack)
    }
}

impl fmt::Display for ReportStatus {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ReportStatus {
    type Err = UnknownCode;

    /// Parses the value from text.
    fn from_str(code: &str) -> Result<Self, Self::Err> {
        parse_code(Self::ALL, Self::as_str, "ReportStatus", code)
    }
}

/// Verdict of a result: the one word that opens its text and the field
/// `verdict` of its JSON.
///
/// The verdict is computed from the report alone: `error` when the answer
/// carries an error or a run did not succeed, `decision` when the result is a
/// plan or a refusal that waits for an approval or a choice, and `ok` in every
/// other case. The words are written the same in every language of the text.
///
/// # Examples
///
/// ```
/// use nurt_contracts::report::Verdict;
///
/// assert_eq!(Verdict::Decision.as_str(), "DECISION");
/// assert_eq!("ERROR".parse::<Verdict>(), Ok(Verdict::Error));
/// assert_eq!(serde_json::to_string(&Verdict::Ok).unwrap(), "\"OK\"");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum Verdict {
    /// The program finished and nothing waits for the caller.
    #[serde(rename = "OK")]
    Ok,
    /// The answer carries an error, or a run did not succeed.
    #[serde(rename = "ERROR")]
    Error,
    /// The result is a plan or a refusal that waits for an approval or a
    /// choice.
    #[serde(rename = "DECISION")]
    Decision,
}

impl Verdict {
    /// Every verdict, in declaration order.
    pub const ALL: &'static [Self] = &[Self::Ok, Self::Error, Self::Decision];

    /// Returns the word of the verdict, as written in the first line of the
    /// text and in JSON.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Error => "ERROR",
            Self::Decision => "DECISION",
        }
    }
}

impl fmt::Display for Verdict {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Verdict {
    type Err = UnknownCode;

    /// Parses the value from text.
    fn from_str(code: &str) -> Result<Self, Self::Err> {
        parse_code(Self::ALL, Self::as_str, "Verdict", code)
    }
}

/// Importance of an unusual effect, in increasing order of importance.
///
/// # Examples
///
/// ```
/// use nurt_contracts::report::Severity;
///
/// assert!(Severity::Alert > Severity::Warning);
/// assert_eq!(Severity::Notice.as_str(), "notice");
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Informational; the effect is as requested, with a detail worth knowing.
    Info,
    /// Worth noticing.
    Notice,
    /// Differs from the usual result of the command and needs attention.
    Warning,
    /// Touches a sensitive location or a large amount of data.
    Alert,
}

impl Severity {
    /// Every severity, in increasing order of importance.
    pub const ALL: &'static [Self] = &[Self::Info, Self::Notice, Self::Warning, Self::Alert];

    /// Returns the stable code of the severity, as written in JSON.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Notice => "notice",
            Self::Warning => "warning",
            Self::Alert => "alert",
        }
    }
}

impl fmt::Display for Severity {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Severity {
    type Err = UnknownCode;

    /// Parses the value from text.
    fn from_str(code: &str) -> Result<Self, Self::Err> {
        parse_code(Self::ALL, Self::as_str, "Severity", code)
    }
}

/// Code of an unusual effect reported in [`Report::notable`].
///
/// A notable effect is a description only; nothing is blocked because of
/// it. Thresholds are configurable under `report.notable.*`. Codes for which
/// [`Notable::computed_by_report`] is true are derived by the report builder
/// from the list of changes; all other codes are emitted by the command that
/// observed the condition.
///
/// # Examples
///
/// ```
/// use nurt_contracts::report::{Notable, Severity};
///
/// assert_eq!(Notable::MassDelete.as_str(), "mass_delete");
/// assert_eq!(Notable::MassDelete.default_severity(), Severity::Warning);
/// assert!(Notable::MassDelete.computed_by_report());
/// assert!(Notable::NothingMatched.computed_by_report());
/// assert!(!Notable::Unchanged.computed_by_report());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Notable {
    /// A target lies outside every configured project root.
    OutsideProject,
    /// A target lies in a system directory.
    SystemPath,
    /// A target is a configuration file or directory in the home directory.
    HomeConfig,
    /// Many files or bytes, or a large share of a directory, are deleted.
    MassDelete,
    /// A non-empty directory is deleted recursively.
    DeleteTree,
    /// Existing files were replaced by a write, move or copy.
    OverwroteExisting,
    /// A file that had content is empty after the change.
    FileEmptied,
    /// The size of a file shrank by at least the configured ratio.
    SizeShrunk,
    /// A single file received at least the configured number of replacements.
    ManyPerFile,
    /// The number of targets reached the configured threshold.
    TargetCountHigh,
    /// A changing program received no targets.
    NothingMatched,
    /// A write produced content identical to the existing content.
    Unchanged,
    /// A file with binary content was changed.
    BinaryTarget,
    /// Files with binary content were skipped; `count` gives their number.
    BinarySkipped,
    /// A special file (device, pipe, socket, pseudo file system) was written.
    SpecialFile,
    /// A change went through a symbolic link to a target outside its directory.
    SymlinkFollowed,
    /// A file with several hard links was replaced, separating the links.
    HardlinkBroken,
    /// A file with several hard links was written in place, keeping the links.
    HardlinkSetPreserved,
    /// Mode, ownership or access control of a file changed.
    AttributesChanged,
    /// A file was written in its original encoding other than UTF-8.
    EncodingPreserved,
    /// A file was written with its original line endings other than `lf`.
    LineEndingPreserved,
    /// A file has mixed line endings.
    LineEndingMixed,
    /// The encoding of a file was converted.
    EncodingChanged,
    /// The line endings of a file were converted.
    LineEndingChanged,
    /// A byte order mark was added or removed.
    BomChanged,
    /// Long lines were shortened in the output.
    TruncatedLines,
    /// A regular expression hit the backtracking limit on some input.
    RegexBacktracking,
    /// Compressed content was decompressed transparently.
    Decompressed,
    /// A move crossed volumes and was performed as copy and delete.
    CrossDevice,
    /// The destination of a move or copy is an existing directory.
    ToIsDir,
    /// Names differing only in letter case collide.
    CaseCollision,
    /// A name was matched in a letter case different from the one given.
    CaseAlias,
    /// A name was matched in a Unicode normalization form different from the one given.
    NfdName,
    /// A name is not portable between operating systems.
    Portability,
    /// A target lies on a network or removable volume.
    ExternalVolume,
    /// Archive entries pointing outside the destination were skipped.
    ArchivePathEscape,
    /// Files without read permission were skipped.
    PermissionDeniedSkipped,
    /// Changes in paths excluded from tracking were not reported.
    Ignored,
    /// A node referenced by aliases was changed; the change is visible through every alias.
    AliasShared,
    /// Intermediate keys were created.
    KeysCreated,
    /// A document has a repeated key; the last occurrence was changed.
    DuplicateKey,
    /// A change kept with `validate: warn` adds syntax errors to a file of a
    /// known format; `count` gives their number and `detail` the first ones.
    SyntaxErrorsAdded,
    /// A code operation fell back to syntax analysis; `detail` gives the cause.
    SemanticFallback,
    /// Textual references to the old name remain after a change.
    ReferencesLeft,
    /// A rename did not reach every reference.
    RenameIncomplete,
    /// Changes made by a program are detected only inside the watched directories.
    DetectionScope,
    /// A program finished with an exit code other than zero.
    ExitNonzero,
    /// Stages after the effect were skipped because the program moved to the background.
    PostStagesDeferred,
    /// A rollback restored only part of the changes.
    RollbackPartial,
    /// A program wrote binary data to an output stream.
    OutputBinary,
    /// The output of a program exceeded the spool limit.
    SpoolLimit,
    /// A program closed its standard input before all input was written.
    StdinClosedEarly,
    /// A background job lost its supervisor.
    JobLost,
    /// A requested analysis tool is not installed.
    ToolMissing,
    /// No tests were found or run.
    TestsNone,
    /// Trust settings in a project configuration file were ignored; a project
    /// cannot make itself trusted.
    TrustConfigIgnored,
    /// Keys of a project configuration file outside the keys allowed for
    /// projects were ignored.
    ProjectConfigIgnored,
    /// Retention settings in an untrusted project configuration file were ignored.
    TrashConfigIgnored,
    /// A configuration file holds a key that the format does not define (for
    /// example a typing error); the key is ignored.
    UnknownConfigKey,
    /// The operation is larger than the trash size limit.
    TrashOversize,
    /// A data source of the operating system was unavailable; results are incomplete.
    SourceUnavailable,
    /// A settings change was broadcast to running programs.
    SettingsBroadcast,
    /// Repository hooks were not run.
    HooksSkipped,
    /// Repository history was rewritten.
    HistoryRewritten,
    /// A remote branch was overwritten by a forced push.
    ForcePush,
    /// The repository is in detached head state.
    DetachedHead,
    /// A branch that was not merged was deleted.
    BranchDeletedUnmerged,
    /// A branch was updated by fast-forward.
    FastForward,
    /// The operation stopped with conflicts; `count` gives their number.
    Conflicts,
    /// Untracked files were removed.
    UntrackedRemoved,
    /// Uncommitted changes were carried to another branch.
    LocalChangesCarried,
    /// A content filter of the repository was not applied.
    FilterNotApplied,
    /// A configured credential helper was not run.
    CredentialHelperIgnored,
    /// A configured SSH command was not run.
    SshCommandIgnored,
    /// A configured file system monitor was not run.
    FsmonitorIgnored,
    /// Submodules were not updated.
    SubmodulesNotUpdated,
    /// The repository uses sparse checkout.
    SparseCheckout,
    /// The repository has shallow history.
    ShallowRepository,
    /// Line endings were converted by repository settings.
    LineEndingsConverted,
    /// An upstream branch was set.
    UpstreamSet,
    /// A stash entry was kept after a conflict.
    StashKept,
    /// A commit or tag was signed.
    Signed,
    /// The amended commit is reachable from a remote-tracking branch.
    AmendPublished,
    /// A commit was created on a detached `HEAD`.
    CommitDetachedHead,
    /// A commit was created while a rebase, cherry-pick, revert or bisection
    /// is in progress.
    OperationInProgress,
    /// Files matched by `exclude` were skipped; `count` gives the number.
    Excluded,
    /// Files were not reviewed: untracked files over the size limit, binary
    /// files or files over the count limit.
    ReviewSkipped,
    /// A checkpoint was created without the index because the index has
    /// conflicts.
    CheckpointWithoutIndex,
    /// A symbolic link that leads back to one of its parent directories was
    /// not followed while walking a directory tree.
    LinkLoopSkipped,
    /// Verification of TLS certificates is disabled by the repository
    /// configuration.
    TlsVerificationDisabled,
    /// An HTTP setting of the repository configuration is not supported and
    /// was ignored.
    HttpOptionIgnored,
    /// A push sent objects without new delta compression.
    PackWithoutDeltas,
    /// The remote did not report the outcome of a reference update.
    PushStatusUnknown,
    /// The host key of a remote was accepted without verification.
    HostKeyUnverified,
    /// A `Match exec` condition of the SSH configuration was not run.
    MatchExecIgnored,
    /// A signing program named by the repository configuration was not run;
    /// the signature was created without it.
    SigningProgramIgnored,
    /// Credentials written in the URL of a remote were used.
    CredentialsInUrl,
    /// The output stopped at the number of entries given by `limit`; `count`
    /// gives the number of entries left out.
    LimitReached,
    /// A program classified as interactive was run: an editor, a pager, a
    /// terminal monitor or an interpreter without a script. It can wait for
    /// terminal input.
    InteractiveProgram,
    /// A program ran a script given in its arguments, for example `bash -c`
    /// or `python -c`; the effects of the script are not classified.
    OpaqueScript,
    /// The free space of the volume of a target falls below the threshold
    /// `space.warn_below` after the write; `path` names the first target on
    /// the volume and `detail` the numbers.
    LowSpace,
    /// An administration command ran the program of the system because the
    /// native interface (system call, netlink or D-Bus) is not available on
    /// this system; `path` names the target and `detail` is
    /// `fallback: program` with the reason.
    NativeFallback,
    /// A run used a shell: the parameter `shell`, or a call of `bash -c`,
    /// `sh -c`, `pwsh -Command` or `cmd /C`. The form is kept for
    /// compatibility; `detail` names the program of Nurt that replaces it
    /// when the translation of the line has one.
    DeprecatedShell,
    /// A conclusion that joins the result with the facts of its session, for
    /// example a run that took longer than the one before it; `detail` is the
    /// sentence and, after `; next: `, the program of the next step.
    SessionConclusion,
    /// A preview of a change that the call applies only with the call option
    /// `approve: true`: a critical command or a run with elevated rights;
    /// `detail` is the reason.
    ApprovalNeeded,
    /// A lock that excludes concurrent changes of the host was not taken, as
    /// the account may not create its file (on Windows its mutex); `path`
    /// names the file or the mutex and `detail` the reason.
    LockSkipped,
    /// The log did not record the state that the operation gave an entry
    /// (undone by inverse programs, expired as irreversible); `detail` names
    /// the entry and the error.
    LogStateNotRecorded,
}

impl Notable {
    /// Every code, in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::OutsideProject,
        Self::SystemPath,
        Self::HomeConfig,
        Self::MassDelete,
        Self::DeleteTree,
        Self::OverwroteExisting,
        Self::FileEmptied,
        Self::SizeShrunk,
        Self::ManyPerFile,
        Self::TargetCountHigh,
        Self::NothingMatched,
        Self::Unchanged,
        Self::BinaryTarget,
        Self::BinarySkipped,
        Self::SpecialFile,
        Self::SymlinkFollowed,
        Self::HardlinkBroken,
        Self::HardlinkSetPreserved,
        Self::AttributesChanged,
        Self::EncodingPreserved,
        Self::LineEndingPreserved,
        Self::LineEndingMixed,
        Self::EncodingChanged,
        Self::LineEndingChanged,
        Self::BomChanged,
        Self::TruncatedLines,
        Self::RegexBacktracking,
        Self::Decompressed,
        Self::CrossDevice,
        Self::ToIsDir,
        Self::CaseCollision,
        Self::CaseAlias,
        Self::NfdName,
        Self::Portability,
        Self::ExternalVolume,
        Self::ArchivePathEscape,
        Self::PermissionDeniedSkipped,
        Self::Ignored,
        Self::AliasShared,
        Self::KeysCreated,
        Self::DuplicateKey,
        Self::SyntaxErrorsAdded,
        Self::SemanticFallback,
        Self::ReferencesLeft,
        Self::RenameIncomplete,
        Self::DetectionScope,
        Self::ExitNonzero,
        Self::PostStagesDeferred,
        Self::RollbackPartial,
        Self::OutputBinary,
        Self::SpoolLimit,
        Self::StdinClosedEarly,
        Self::JobLost,
        Self::ToolMissing,
        Self::TestsNone,
        Self::TrustConfigIgnored,
        Self::ProjectConfigIgnored,
        Self::TrashConfigIgnored,
        Self::UnknownConfigKey,
        Self::TrashOversize,
        Self::SourceUnavailable,
        Self::SettingsBroadcast,
        Self::HooksSkipped,
        Self::HistoryRewritten,
        Self::ForcePush,
        Self::DetachedHead,
        Self::BranchDeletedUnmerged,
        Self::FastForward,
        Self::Conflicts,
        Self::UntrackedRemoved,
        Self::LocalChangesCarried,
        Self::FilterNotApplied,
        Self::CredentialHelperIgnored,
        Self::SshCommandIgnored,
        Self::FsmonitorIgnored,
        Self::SubmodulesNotUpdated,
        Self::SparseCheckout,
        Self::ShallowRepository,
        Self::LineEndingsConverted,
        Self::UpstreamSet,
        Self::StashKept,
        Self::Signed,
        Self::AmendPublished,
        Self::CommitDetachedHead,
        Self::OperationInProgress,
        Self::Excluded,
        Self::ReviewSkipped,
        Self::CheckpointWithoutIndex,
        Self::LinkLoopSkipped,
        Self::TlsVerificationDisabled,
        Self::HttpOptionIgnored,
        Self::PackWithoutDeltas,
        Self::PushStatusUnknown,
        Self::HostKeyUnverified,
        Self::MatchExecIgnored,
        Self::SigningProgramIgnored,
        Self::CredentialsInUrl,
        Self::LimitReached,
        Self::InteractiveProgram,
        Self::OpaqueScript,
        Self::LowSpace,
        Self::NativeFallback,
        Self::DeprecatedShell,
        Self::SessionConclusion,
        Self::ApprovalNeeded,
        Self::LockSkipped,
        Self::LogStateNotRecorded,
    ];

    /// Returns the stable code, as written in JSON.
    #[must_use]
    #[allow(
        clippy::too_many_lines,
        reason = "a table of the stable codes of the notable notes, one arm for each code"
    )]
    /// Returns the name of the code.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OutsideProject => "outside_project",
            Self::SystemPath => "system_path",
            Self::HomeConfig => "home_config",
            Self::MassDelete => "mass_delete",
            Self::DeleteTree => "delete_tree",
            Self::OverwroteExisting => "overwrote_existing",
            Self::FileEmptied => "file_emptied",
            Self::SizeShrunk => "size_shrunk",
            Self::ManyPerFile => "many_per_file",
            Self::TargetCountHigh => "target_count_high",
            Self::NothingMatched => "nothing_matched",
            Self::Unchanged => "unchanged",
            Self::BinaryTarget => "binary_target",
            Self::BinarySkipped => "binary_skipped",
            Self::SpecialFile => "special_file",
            Self::SymlinkFollowed => "symlink_followed",
            Self::HardlinkBroken => "hardlink_broken",
            Self::HardlinkSetPreserved => "hardlink_set_preserved",
            Self::AttributesChanged => "attributes_changed",
            Self::EncodingPreserved => "encoding_preserved",
            Self::LineEndingPreserved => "line_ending_preserved",
            Self::LineEndingMixed => "line_ending_mixed",
            Self::EncodingChanged => "encoding_changed",
            Self::LineEndingChanged => "line_ending_changed",
            Self::BomChanged => "bom_changed",
            Self::TruncatedLines => "truncated_lines",
            Self::RegexBacktracking => "regex_backtracking",
            Self::Decompressed => "decompressed",
            Self::CrossDevice => "cross_device",
            Self::ToIsDir => "to_is_dir",
            Self::CaseCollision => "case_collision",
            Self::CaseAlias => "case_alias",
            Self::NfdName => "nfd_name",
            Self::Portability => "portability",
            Self::ExternalVolume => "external_volume",
            Self::ArchivePathEscape => "archive_path_escape",
            Self::PermissionDeniedSkipped => "permission_denied_skipped",
            Self::Ignored => "ignored",
            Self::AliasShared => "alias_shared",
            Self::KeysCreated => "keys_created",
            Self::DuplicateKey => "duplicate_key",
            Self::SyntaxErrorsAdded => "syntax_errors_added",
            Self::SemanticFallback => "semantic_fallback",
            Self::ReferencesLeft => "references_left",
            Self::RenameIncomplete => "rename_incomplete",
            Self::DetectionScope => "detection_scope",
            Self::ExitNonzero => "exit_nonzero",
            Self::PostStagesDeferred => "post_stages_deferred",
            Self::RollbackPartial => "rollback_partial",
            Self::OutputBinary => "output_binary",
            Self::SpoolLimit => "spool_limit",
            Self::StdinClosedEarly => "stdin_closed_early",
            Self::JobLost => "job_lost",
            Self::ToolMissing => "tool_missing",
            Self::TestsNone => "tests_none",
            Self::TrustConfigIgnored => "trust_config_ignored",
            Self::ProjectConfigIgnored => "project_config_ignored",
            Self::TrashConfigIgnored => "trash_config_ignored",
            Self::UnknownConfigKey => "unknown_config_key",
            Self::TrashOversize => "trash_oversize",
            Self::SourceUnavailable => "source_unavailable",
            Self::SettingsBroadcast => "settings_broadcast",
            Self::HooksSkipped => "hooks_skipped",
            Self::HistoryRewritten => "history_rewritten",
            Self::ForcePush => "force_push",
            Self::DetachedHead => "detached_head",
            Self::BranchDeletedUnmerged => "branch_deleted_unmerged",
            Self::FastForward => "fast_forward",
            Self::Conflicts => "conflicts",
            Self::UntrackedRemoved => "untracked_removed",
            Self::LocalChangesCarried => "local_changes_carried",
            Self::FilterNotApplied => "filter_not_applied",
            Self::CredentialHelperIgnored => "credential_helper_ignored",
            Self::SshCommandIgnored => "ssh_command_ignored",
            Self::FsmonitorIgnored => "fsmonitor_ignored",
            Self::SubmodulesNotUpdated => "submodules_not_updated",
            Self::SparseCheckout => "sparse_checkout",
            Self::ShallowRepository => "shallow_repository",
            Self::LineEndingsConverted => "line_endings_converted",
            Self::UpstreamSet => "upstream_set",
            Self::StashKept => "stash_kept",
            Self::Signed => "signed",
            Self::AmendPublished => "amend_published",
            Self::CommitDetachedHead => "commit_detached_head",
            Self::OperationInProgress => "operation_in_progress",
            Self::Excluded => "excluded",
            Self::ReviewSkipped => "review_skipped",
            Self::CheckpointWithoutIndex => "checkpoint_without_index",
            Self::LinkLoopSkipped => "link_loop_skipped",
            Self::TlsVerificationDisabled => "tls_verification_disabled",
            Self::HttpOptionIgnored => "http_option_ignored",
            Self::PackWithoutDeltas => "pack_without_deltas",
            Self::PushStatusUnknown => "push_status_unknown",
            Self::HostKeyUnverified => "host_key_unverified",
            Self::MatchExecIgnored => "match_exec_ignored",
            Self::SigningProgramIgnored => "signing_program_ignored",
            Self::CredentialsInUrl => "credentials_in_url",
            Self::LimitReached => "limit_reached",
            Self::InteractiveProgram => "interactive_program",
            Self::OpaqueScript => "opaque_script",
            Self::LowSpace => "low_space",
            Self::NativeFallback => "native_fallback",
            Self::DeprecatedShell => "deprecated_shell",
            Self::SessionConclusion => "session_conclusion",
            Self::ApprovalNeeded => "approval_needed",
            Self::LockSkipped => "lock_skipped",
            Self::LogStateNotRecorded => "log_state_not_recorded",
        }
    }

    /// Severity used when the condition holds at its default threshold.
    ///
    /// The report builder may raise the severity; for example `mass_delete`
    /// at ten times its threshold is an alert.
    #[must_use]
    #[allow(
        clippy::too_many_lines,
        reason = "a table of the default severity of the notable notes, one arm for each code"
    )]
    /// Returns the default severity of the code.
    pub const fn default_severity(self) -> Severity {
        match self {
            Self::OutsideProject | Self::SystemPath | Self::ForcePush | Self::AmendPublished => {
                Severity::Alert
            }
            Self::CommitDetachedHead | Self::OperationInProgress => Severity::Warning,
            Self::ReviewSkipped | Self::CheckpointWithoutIndex => Severity::Notice,
            Self::Excluded => Severity::Info,
            Self::HomeConfig
            | Self::MassDelete
            | Self::OverwroteExisting
            | Self::FileEmptied
            | Self::SizeShrunk
            | Self::BinaryTarget
            | Self::SpecialFile
            | Self::SymlinkFollowed
            | Self::RegexBacktracking
            | Self::ArchivePathEscape
            | Self::PermissionDeniedSkipped
            | Self::AliasShared
            | Self::DuplicateKey
            | Self::SyntaxErrorsAdded
            | Self::RenameIncomplete
            | Self::RollbackPartial
            | Self::SpoolLimit
            | Self::JobLost
            | Self::TrustConfigIgnored
            | Self::UnknownConfigKey
            | Self::TrashOversize
            | Self::SourceUnavailable
            | Self::HistoryRewritten
            | Self::BranchDeletedUnmerged
            | Self::Conflicts
            | Self::UntrackedRemoved
            | Self::FilterNotApplied
            | Self::TlsVerificationDisabled
            | Self::PushStatusUnknown
            | Self::HostKeyUnverified
            | Self::CredentialsInUrl
            | Self::LowSpace
            | Self::LockSkipped
            | Self::LogStateNotRecorded
            | Self::DeprecatedShell => Severity::Warning,
            Self::DeleteTree
            | Self::ManyPerFile
            | Self::TargetCountHigh
            | Self::NothingMatched
            | Self::BinarySkipped
            | Self::HardlinkBroken
            | Self::AttributesChanged
            | Self::LineEndingMixed
            | Self::EncodingChanged
            | Self::LineEndingChanged
            | Self::BomChanged
            | Self::TruncatedLines
            | Self::CrossDevice
            | Self::ToIsDir
            | Self::CaseCollision
            | Self::CaseAlias
            | Self::NfdName
            | Self::Portability
            | Self::ExternalVolume
            | Self::SemanticFallback
            | Self::ReferencesLeft
            | Self::ExitNonzero
            | Self::OutputBinary
            | Self::ToolMissing
            | Self::TestsNone
            | Self::ProjectConfigIgnored
            | Self::TrashConfigIgnored
            | Self::SettingsBroadcast
            | Self::HooksSkipped
            | Self::DetachedHead
            | Self::CredentialHelperIgnored
            | Self::SshCommandIgnored
            | Self::FsmonitorIgnored
            | Self::SubmodulesNotUpdated
            | Self::StashKept
            | Self::LinkLoopSkipped
            | Self::HttpOptionIgnored
            | Self::MatchExecIgnored
            | Self::SigningProgramIgnored
            | Self::InteractiveProgram
            | Self::NativeFallback
            | Self::OpaqueScript => Severity::Notice,
            Self::Unchanged
            | Self::HardlinkSetPreserved
            | Self::EncodingPreserved
            | Self::LineEndingPreserved
            | Self::Decompressed
            | Self::Ignored
            | Self::KeysCreated
            | Self::DetectionScope
            | Self::PostStagesDeferred
            | Self::StdinClosedEarly
            | Self::FastForward
            | Self::LocalChangesCarried
            | Self::SparseCheckout
            | Self::ShallowRepository
            | Self::LineEndingsConverted
            | Self::UpstreamSet
            | Self::Signed
            | Self::PackWithoutDeltas
            | Self::SessionConclusion
            | Self::ApprovalNeeded
            | Self::LimitReached => Severity::Info,
        }
    }

    /// Whether the code is derived by the report builder from the list of
    /// changes, the number of targets and the configured thresholds.
    ///
    /// All other codes are emitted by the command that observed the
    /// condition. An entry of a derived code emitted by a command is merged
    /// with the derived entry.
    #[must_use]
    pub const fn computed_by_report(self) -> bool {
        matches!(
            self,
            Self::OutsideProject
                | Self::SystemPath
                | Self::HomeConfig
                | Self::MassDelete
                | Self::DeleteTree
                | Self::OverwroteExisting
                | Self::FileEmptied
                | Self::SizeShrunk
                | Self::ManyPerFile
                | Self::TargetCountHigh
                | Self::NothingMatched
        )
    }
}

impl fmt::Display for Notable {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Notable {
    type Err = UnknownCode;

    /// Parses the value from text.
    fn from_str(code: &str) -> Result<Self, Self::Err> {
        parse_code(Self::ALL, Self::as_str, "Notable", code)
    }
}

mod effect_report;
pub use self::effect_report::*;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
