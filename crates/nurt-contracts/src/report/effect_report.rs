// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::report::effect_report
// Responsibility:   The effect report nurt-report/1: the report structure, its summaries, corrections and irreversibility classes.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Reason why an effect is irreversible, reported in
/// [`Report::irreversible`].
///
/// # Examples
///
/// ```
/// use nurt_contracts::report::Irreversible;
///
/// assert_eq!(Irreversible::RemoteRefUpdated.as_str(), "remote_ref_updated");
/// assert_eq!(
///     "previous_content_not_kept".parse::<Irreversible>(),
///     Ok(Irreversible::PreviousContentNotKept)
/// );
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Irreversible {
    /// A program with an effect outside the local file system was run.
    ExternalEffect,
    /// References of a remote repository were updated.
    RemoteRefUpdated,
    /// References and objects of a remote repository were fetched into the
    /// local repository; the transfer cannot be taken back.
    RemoteRefsFetched,
    /// A network request that changes remote state was sent.
    Network,
    /// A database was changed without a preserved copy.
    Database,
    /// A process or job was stopped.
    ProcessStopped,
    /// The state of a system service was changed.
    ServiceChanged,
    /// System packages were installed, removed or upgraded.
    PackageChanged,
    /// A program changed a file whose previous content was not preserved.
    PreviousContentNotKept,
    /// There was no space for a copy of the previous content.
    NoSpaceForCopy,
    /// The trash is disabled or its space service is not running.
    TrashInactive,
    /// The target lies on a network volume without a trash.
    NetworkVolume,
    /// The target lies on a removable volume without a trash.
    RemovableVolume,
    /// Trash entries were purged.
    Purged,
    /// A special file (device, pipe, socket, pseudo file system) was written.
    SpecialFile,
    /// The operation is larger than the limit for a single trash entry.
    TooLargeForTrash,
    /// Preserved content of part of a bulk operation was released to free disk space.
    ReleasedForSpace,
    /// The kept output of a background job was removed together with the job.
    JobOutputRemoved,
    /// The state of a running process was changed: it was suspended, resumed,
    /// signalled or given another priority.
    ProcessStateChanged,
    /// Trash entries of earlier operations expired because of this
    /// operation, for example when the retention limits were lowered.
    TrashEntriesExpired,
    /// The trash failed while recording the operation; the change was made
    /// without preserved previous content.
    TrashError,
}

impl Irreversible {
    /// Every reason, in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::ExternalEffect,
        Self::RemoteRefUpdated,
        Self::RemoteRefsFetched,
        Self::Network,
        Self::Database,
        Self::ProcessStopped,
        Self::ServiceChanged,
        Self::PackageChanged,
        Self::PreviousContentNotKept,
        Self::NoSpaceForCopy,
        Self::TrashInactive,
        Self::NetworkVolume,
        Self::RemovableVolume,
        Self::Purged,
        Self::SpecialFile,
        Self::TooLargeForTrash,
        Self::ReleasedForSpace,
        Self::JobOutputRemoved,
        Self::ProcessStateChanged,
        Self::TrashEntriesExpired,
        Self::TrashError,
    ];

    /// Returns the stable code of the reason, as written in JSON.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ExternalEffect => "external_effect",
            Self::RemoteRefUpdated => "remote_ref_updated",
            Self::RemoteRefsFetched => "remote_refs_fetched",
            Self::Network => "network",
            Self::Database => "database",
            Self::ProcessStopped => "process_stopped",
            Self::ServiceChanged => "service_changed",
            Self::PackageChanged => "package_changed",
            Self::PreviousContentNotKept => "previous_content_not_kept",
            Self::NoSpaceForCopy => "no_space_for_copy",
            Self::TrashInactive => "trash_inactive",
            Self::NetworkVolume => "network_volume",
            Self::RemovableVolume => "removable_volume",
            Self::Purged => "purged",
            Self::SpecialFile => "special_file",
            Self::TooLargeForTrash => "too_large_for_trash",
            Self::ReleasedForSpace => "released_for_space",
            Self::JobOutputRemoved => "job_output_removed",
            Self::ProcessStateChanged => "process_state_changed",
            Self::TrashEntriesExpired => "trash_entries_expired",
            Self::TrashError => "trash_error",
        }
    }
}

impl fmt::Display for Irreversible {
    /// Writes the name of the code.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Irreversible {
    type Err = UnknownCode;

    /// Parses the code from its name.
    fn from_str(code: &str) -> Result<Self, Self::Err> {
        parse_code(Self::ALL, Self::as_str, "Irreversible", code)
    }
}

/// Certainty class of a correction of the program text.
///
/// # Examples
///
/// ```
/// use nurt_contracts::report::CorrectionClass;
///
/// assert_eq!(CorrectionClass::Fuzzy.as_str(), "F");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub enum CorrectionClass {
    /// Certain equivalence: the text differs in notation only.
    #[serde(rename = "C")]
    Certain,
    /// Structural: a syntax character was added or removed where the
    /// structure is unambiguous.
    #[serde(rename = "S")]
    Structural,
    /// Fuzzy name: a name was matched by edit distance.
    #[serde(rename = "F")]
    Fuzzy,
    /// Probable: touches the bounds of a literal or resolves an ambiguity.
    #[serde(rename = "P")]
    Probable,
}

impl CorrectionClass {
    /// Every class, in declaration order.
    pub const ALL: &'static [Self] =
        &[Self::Certain, Self::Structural, Self::Fuzzy, Self::Probable];

    /// Returns the stable code of the class, as written in JSON.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Certain => "C",
            Self::Structural => "S",
            Self::Fuzzy => "F",
            Self::Probable => "P",
        }
    }
}

impl fmt::Display for CorrectionClass {
    /// Writes the name of the code.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for CorrectionClass {
    type Err = UnknownCode;

    /// Parses the code from its name.
    fn from_str(code: &str) -> Result<Self, Self::Err> {
        parse_code(Self::ALL, Self::as_str, "CorrectionClass", code)
    }
}

/// Position in the program text, counted from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct TextPosition {
    /// Line number, from 1.
    pub line: u32,
    /// Column in Unicode scalar values, from 1.
    pub column: u32,
    /// Length of the corrected text in Unicode scalar values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u32>,
}

/// A parameter of a changing command that took the default of the catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DefaultedParam {
    /// Command whose parameter was not given.
    pub command: String,
    /// Name of the parameter.
    pub param: String,
    /// Value the parameter took, as text.
    pub value: String,
}

/// A correction applied to the program text before it ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Correction {
    /// Identifier of the correction within the report, for example `C1`.
    pub id: String,
    /// Identifier of the correction rule: a letter of the rule table
    /// (`L`, `T`, `V`, `B`, `P`) and two digits, for example `L01`.
    pub rule: String,
    /// Certainty class of the correction.
    pub class: CorrectionClass,
    /// Position of the corrected text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<TextPosition>,
    /// Text as written.
    pub from: String,
    /// Text after the correction.
    pub to: String,
    /// Kind of corrected element, for example `command` or `param`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Other candidates that were considered.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<String>,
}

impl Correction {
    /// Whether `rule` has the form of a correction rule identifier.
    ///
    /// # Examples
    ///
    /// ```
    /// use nurt_contracts::report::Correction;
    ///
    /// assert!(Correction::is_rule_id("L01"));
    /// assert!(!Correction::is_rule_id("X1"));
    /// ```
    /// The example shows the use of `is_rule_id`.
    #[must_use]
    pub fn is_rule_id(rule: &str) -> bool {
        matches!(
            rule.as_bytes(),
            [b'L' | b'T' | b'V' | b'B' | b'P', tens, units]
                if tens.is_ascii_digit() && units.is_ascii_digit()
        )
    }
}

/// Targets enumerated by the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Targets {
    /// Number of targets.
    pub count: u64,
    /// Number of files among the targets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<u64>,
    /// Number of directories among the targets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directories: Option<u64>,
    /// Total size of the targets in bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    /// Number of entries in [`Report::changes`] on this page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listed: Option<u64>,
}

/// Totals of a changing operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Summary {
    /// Files created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files_created: Option<u64>,
    /// Files whose content changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files_modified: Option<u64>,
    /// Files deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files_deleted: Option<u64>,
    /// Files renamed or moved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files_renamed: Option<u64>,
    /// Directories created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directories_created: Option<u64>,
    /// Directories deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directories_deleted: Option<u64>,
    /// Replacements made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replacements: Option<u64>,
    /// Lines added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines_added: Option<u64>,
    /// Lines removed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines_removed: Option<u64>,
    /// Total size of the changed targets before the change, in bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes_before: Option<u64>,
    /// Total size of the changed targets after the change, in bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes_after: Option<u64>,
    /// Bytes freed by deletion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes_freed: Option<u64>,
    /// Edits applied from a workspace edit of a language server; set by a
    /// command that can use one (`code.rename`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lsp_edits: Option<u64>,
    /// Edits found by syntax analysis; set by a command that can use it
    /// (`code.rename`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub syntax_edits: Option<u64>,
}

/// Number of targets in one directory of a bulk operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DirectoryCount {
    /// Directory in canonical form.
    pub directory: String,
    /// Native bytes of the directory; present only when it is not valid
    /// Unicode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_directory: Option<Bytes>,
    /// Number of targets in the directory.
    pub count: u64,
    /// Total size of the targets in bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
}

/// Number of targets with one file name extension in a bulk operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExtensionCount {
    /// Extension with the leading dot, for example `.tmp`; empty for names
    /// without an extension.
    pub extension: String,
    /// Number of targets with the extension.
    pub count: u64,
    /// Total size of the targets in bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
}

/// Summary of a bulk operation (at least `report.mass_threshold` targets).
///
/// The full list of targets stays available through [`Report::next_cursor`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Bulk {
    /// Directories ordered by the number of targets, largest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by_directory: Vec<DirectoryCount>,
    /// Extensions ordered by the number of targets, largest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by_extension: Vec<ExtensionCount>,
    /// First targets in enumeration order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sample_head: Vec<String>,
    /// Native bytes of the targets of `sample_head`, item by item, `null` for
    /// a target that is valid Unicode; omitted when all of them are.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub raw_sample_head: Vec<Option<Bytes>>,
    /// Last targets in enumeration order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sample_tail: Vec<String>,
    /// Native bytes of the targets of `sample_tail`, item by item, `null` for
    /// a target that is valid Unicode; omitted when all of them are.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub raw_sample_tail: Vec<Option<Bytes>>,
}

/// Records returned by a reading program.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RecordsPage {
    /// Record kind of the rows, for example `entry` or `match`.
    #[serde(rename = "type")]
    pub record_type: RecordKind,
    /// Number of records produced by the program before paging.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matched: Option<u64>,
    /// Header record of a stream that has one, for example a test run before
    /// its test results.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<Record>,
    /// Records on this page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<Record>,
}

/// An unusual effect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NotableEntry {
    /// Code of the effect.
    pub code: Notable,
    /// Importance of the effect.
    pub severity: Severity,
    /// Target concerned, when the effect concerns one target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Native bytes of `path`; present only when it is not valid Unicode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_path: Option<Bytes>,
    /// Number of targets or occurrences concerned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u64>,
    /// Short description of the effect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Identifier of the continuation (`c3`) that reads what the effect
    /// concerns, for `truncated_lines` and `limit_reached`; absent when
    /// nothing continues.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continuation: Option<String>,
}

impl NotableEntry {
    /// Creates an entry with the default severity of the code.
    #[must_use]
    pub fn new(code: Notable) -> Self {
        Self {
            code,
            severity: code.default_severity(),
            path: None,
            raw_path: None,
            count: None,
            detail: None,
            continuation: None,
        }
    }
}

/// An irreversible effect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IrreversibleEntry {
    /// Reason why the effect is irreversible.
    pub reason: Irreversible,
    /// Target concerned, when the effect concerns one target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Native bytes of `path`; present only when it is not valid Unicode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_path: Option<Bytes>,
    /// Number of targets concerned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u64>,
    /// Short description, for example the program that caused the effect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl IrreversibleEntry {
    /// Creates an entry with a reason only.
    #[must_use]
    pub fn new(reason: Irreversible) -> Self {
        Self {
            reason,
            path: None,
            raw_path: None,
            count: None,
            detail: None,
        }
    }
}

/// Durations of the processing steps, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Timing {
    /// Parsing, correction and binding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parse_ms: Option<u64>,
    /// Reading sources and transforming records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_ms: Option<u64>,
    /// Planning the effect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_ms: Option<u64>,
    /// Applying the effect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub apply_ms: Option<u64>,
}

/// Effect report of one program (`nurt-report/1`).
///
/// Optional fields are omitted from JSON when absent and lists are omitted
/// when empty, so that the report of an ordinary effect stays short.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Report {
    /// Format version, `MAJOR.MINOR`; see [`REPORT_VERSION`].
    pub nurt: String,
    /// Outcome of the program.
    pub status: ReportStatus,
    /// Verdict of the result: `OK`, `ERROR` or `DECISION`; the first word of
    /// the text of the result. Set when the report is reduced for a response.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
    /// Kind of operation: the name of the changing command, or of the source
    /// command of a reading program (for example `replace`, `remove`, `run`,
    /// `find`).
    pub kind: String,
    /// Number of the log entry of the operation, from 1; absent for
    /// reading programs, previews and changing programs without targets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op: Option<u64>,
    /// Whether the operation ran with elevated rights; present only when
    /// `true`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub elevated: bool,
    /// Elevation backend that ran the operation (`self`, `sudo`, `doas`,
    /// `run0`); present only when `elevated` is `true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<String>,
    /// Account the operation ran as, when the call gave `as_user`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_user: Option<String>,
    /// Why the operation was elevated without being asked to: `permission_denied`
    /// when `privilege: auto` repeated the stage after a denial, or
    /// `elevated_entry` when `undo` or `redo` of an elevated entry was sent to a backend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elevation_reason: Option<String>,
    /// Canonical text of the program that ran; present only when corrections
    /// were applied or another program ran in place of the written text: the
    /// reading of a sentence, an accepted candidate or a filled parameter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ran: Option<String>,
    /// Hash of the syntax tree: `sha256:` followed by 64 lowercase
    /// hexadecimal digits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ast_hash: Option<String>,
    /// Path of the file that holds the full result (UTF-8), when the result
    /// was written to a file (`save_to` or `output.results_dir`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_file: Option<String>,
    /// Corrections applied to the program text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corrections: Vec<Correction>,
    /// Parameters of changing commands that the program did not give and
    /// that took the default of the catalog, when the default decides the
    /// effect (`write` without `mode` creates and never replaces).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub defaulted: Vec<DefaultedParam>,
    /// Targets enumerated by the program.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub targets: Option<Targets>,
    /// Totals of a changing operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<Summary>,
    /// Changed targets on this page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<Change>,
    /// Sample of differences on this page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diff: Vec<Hunk>,
    /// Summary of a bulk operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bulk: Option<Bulk>,
    /// Record of kind `exec` describing a program that ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exec: Option<Record>,
    /// Record of kind `job` describing a program that continues in the
    /// background; present when the status is `running`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<Record>,
    /// Record of kind `test_run` describing a test run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test: Option<Record>,
    /// Record of kind `analysis` describing an analysis verdict.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analysis: Option<Record>,
    /// Record describing the effect on a repository: head before and after,
    /// reference updates and conflicts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<Record>,
    /// Records returned by a reading program.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub records: Option<RecordsPage>,
    /// Unusual effects, in descending order of severity.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notable: Vec<NotableEntry>,
    /// Irreversible effects; present only when an effect is irreversible.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub irreversible: Vec<IrreversibleEntry>,
    /// Error that stopped the program, or a check that failed after the
    /// effect was applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<Error>,
    /// Cursor of the next page; absent on the last page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// Continuation of a shortened response: what remains and how `next`
    /// reads it; absent when the response leaves nothing out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continuation: Option<Continuation>,
    /// Durations of the processing steps (verbosity `detailed`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timing: Option<Timing>,
    /// The parts of a control construct in order: the chosen branch, every
    /// iteration, every step, with their effects. Empty for a program that
    /// has no construct. A construct with more parts than the report keeps
    /// lists the first ones and states the total in [`Report::parts_total`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<ReportPart>,
    /// Number of parts of the construct when [`Report::parts`] is shortened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts_total: Option<u64>,
    /// Exit code of the process `nurt` that the program asked for with
    /// `exit N`; absent when the program did not end with `exit`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<u8>,
    /// Lines of the trace of the execution, in the order of the execution;
    /// present only when the call gave `trace` or the program holds a block
    /// `with trace: true`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trace: Vec<String>,
    /// Results of earlier calls of the session that ended in the background
    /// since the previous answer of the session, each given once: a call that
    /// took longer than the wait of the host continued in the background, or a
    /// program of `run` that continued as a job.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub background: Vec<BackgroundResult>,
    /// Whether the program has a `select` stage, so the records hold exactly the
    /// fields the program named and the text view shows all of them. It is a
    /// hint for the text view and is not part of the serialized report.
    #[serde(skip)]
    pub projected: bool,
}

/// The result of an earlier call of the session that ended in the background.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BackgroundResult {
    /// Identifier of the call (`c1`) or of the job (`j3`) that ended.
    pub id: String,
    /// Program of the call, or the command of the job.
    pub program: String,
    /// Kind of the report of the call that ended.
    pub kind: String,
    /// Status of the report of the call that ended.
    pub status: ReportStatus,
    /// Milliseconds from the start of the call to its end.
    pub elapsed_ms: u64,
    /// Operation of the change, for `undo`, when the call changed something.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op: Option<u64>,
    /// The result in the text form, as the call would have answered.
    pub text: String,
}

/// One part of a control construct in a report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReportPart {
    /// Place of the part in the construct: `when`, `when.branch[1]`,
    /// `each.iteration[3]`, `steps[2]`, `call rotate_logs`.
    pub at: String,
    /// What happened: `condition`, `branch`, `iteration`, `step`, `call`.
    pub kind: String,
    /// Value of the condition for a `condition` part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<bool>,
    /// Number of the chosen branch for a `branch` part; counted from 1,
    /// the branch of `otherwise` is one past the last condition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<u64>,
    /// Command whose effect the part reports, for a `step` part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Number of targets the part changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub targets: Option<u64>,
    /// Whether the part ran to its end: `false` for the part that failed and
    /// for a part rolled back.
    pub ok: bool,
    /// Whether the effects of the part were rolled back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rolled_back: bool,
    /// Whether the effects of the part cannot be rolled back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub irreversible: bool,
    /// Code of the error that ended the part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Number of iterations of a `loop` part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iterations: Option<u64>,
    /// Number of the log entry of the part, when the part has an entry
    /// of its own (`atomic: false`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op: Option<u64>,
    /// Remark on the part, for example that a limit ended the loop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl ReportPart {
    /// A part that ran to its end.
    #[must_use]
    pub fn done(at: impl Into<String>, kind: impl Into<String>) -> Self {
        Self {
            at: at.into(),
            kind: kind.into(),
            condition: None,
            branch: None,
            command: None,
            targets: None,
            ok: true,
            rolled_back: false,
            irreversible: false,
            error: None,
            iterations: None,
            op: None,
            note: None,
        }
    }
}

/// Reports whether the value is false.
pub(super) fn is_false(value: &bool) -> bool {
    !*value
}

impl Report {
    /// Creates a report with the current format version and no details.
    #[must_use]
    pub fn new(status: ReportStatus, kind: impl Into<String>) -> Self {
        Self {
            nurt: REPORT_VERSION.to_owned(),
            status,
            verdict: None,
            kind: kind.into(),
            op: None,
            elevated: false,
            backend: None,
            as_user: None,
            elevation_reason: None,
            ran: None,
            ast_hash: None,
            result_file: None,
            corrections: Vec::new(),
            defaulted: Vec::new(),
            targets: None,
            summary: None,
            changes: Vec::new(),
            diff: Vec::new(),
            bulk: None,
            exec: None,
            job: None,
            test: None,
            analysis: None,
            git: None,
            records: None,
            notable: Vec::new(),
            irreversible: Vec::new(),
            error: None,
            next_cursor: None,
            continuation: None,
            timing: None,
            parts: Vec::new(),
            parts_total: None,
            exit: None,
            trace: Vec::new(),
            background: Vec::new(),
            projected: false,
        }
    }

    /// Whether there is a further page of the result.
    #[must_use]
    pub fn has_more(&self) -> bool {
        self.next_cursor.is_some()
    }

    /// Sorts [`Report::notable`] in descending order of severity, keeping
    /// the relative order of entries of equal severity.
    pub fn sort_notable(&mut self) {
        self.notable
            .sort_by_key(|entry| std::cmp::Reverse(entry.severity));
    }

    /// Checks the rules of the format that the JSON schema does not express.
    ///
    /// # Errors
    ///
    /// Returns the first rule that the report breaks.
    ///
    /// # Examples
    ///
    /// ```
    /// use nurt_contracts::report::{Report, ReportStatus, ReportViolation};
    ///
    /// let mut report = Report::new(ReportStatus::Planned, "remove");
    /// report.op = Some(3);
    /// assert_eq!(report.validate(), Err(ReportViolation::OpInPreview));
    /// ```
    /// The example shows the use of `validate`.
    pub fn validate(&self) -> Result<(), ReportViolation> {
        self.validate_header()?;
        self.validate_status()?;
        self.validate_corrections()?;
        self.validate_changes()?;
        self.validate_notable()
    }

    /// Checks the header of the report.
    pub(super) fn validate_header(&self) -> Result<(), ReportViolation> {
        if !is_supported_version(&self.nurt) {
            return Err(ReportViolation::UnsupportedVersion {
                found: self.nurt.clone(),
            });
        }
        if self.kind.is_empty() {
            return Err(ReportViolation::EmptyKind);
        }
        if self.op == Some(0) {
            return Err(ReportViolation::ZeroOp);
        }
        if let Some(hash) = self.ast_hash.as_deref().filter(|hash| !is_ast_hash(hash)) {
            return Err(ReportViolation::InvalidAstHash {
                found: hash.to_owned(),
            });
        }
        if self.result_file.as_deref() == Some("") {
            return Err(ReportViolation::EmptyResultFile);
        }
        if self.next_cursor.as_deref() == Some("") {
            return Err(ReportViolation::EmptyCursor);
        }
        Ok(())
    }

    /// Checks the status of the report.
    pub(super) fn validate_status(&self) -> Result<(), ReportViolation> {
        let status = self.status;
        if status.requires_error() && self.error.is_none() {
            return Err(ReportViolation::MissingError { status });
        }
        match status {
            ReportStatus::Planned if self.op.is_some() => Err(ReportViolation::OpInPreview),
            ReportStatus::Running if self.job.is_none() => Err(ReportViolation::MissingJob),
            ReportStatus::Partial if self.op.is_none() => {
                Err(ReportViolation::MissingOp { status })
            }
            ReportStatus::Partial if self.irreversible.is_empty() && self.error.is_none() => {
                Err(ReportViolation::PartialWithoutRemainder)
            }
            ReportStatus::RolledBack
                if !self.error.as_ref().is_some_and(|error| {
                    error.code == ErrorCode::RolledBack && error.cause.is_some()
                }) =>
            {
                Err(ReportViolation::RolledBackWithoutCause)
            }
            _ => Ok(()),
        }
    }

    /// Checks the corrections of the report. `ran` needs no correction: the
    /// reading of a sentence and an accepted candidate also name the program
    /// that ran.
    pub(super) fn validate_corrections(&self) -> Result<(), ReportViolation> {
        match self
            .corrections
            .iter()
            .find(|correction| !Correction::is_rule_id(&correction.rule))
        {
            Some(correction) => Err(ReportViolation::InvalidCorrectionRule {
                rule: correction.rule.clone(),
            }),
            None => Ok(()),
        }
    }

    /// Checks the changes of the report.
    pub(super) fn validate_changes(&self) -> Result<(), ReportViolation> {
        if let Some(listed) = self.targets.and_then(|targets| targets.listed)
            && usize::try_from(listed).ok() != Some(self.changes.len())
        {
            return Err(ReportViolation::ListedMismatch {
                listed,
                changes: self.changes.len(),
            });
        }
        if let Some(change) = self
            .changes
            .iter()
            .find(|change| change.action == ChangeAction::Rename && change.from.is_none())
        {
            return Err(ReportViolation::RenameWithoutFrom {
                path: change.path.to_string(),
            });
        }
        for hunk in &self.diff {
            if let Some(line) = hunk.first_invalid_line() {
                return Err(ReportViolation::InvalidHunkLine {
                    path: hunk.path.to_string(),
                    line,
                });
            }
        }
        Ok(())
    }

    /// Checks the notable entries of the report.
    pub(super) fn validate_notable(&self) -> Result<(), ReportViolation> {
        match self
            .notable
            .windows(2)
            .position(|pair| matches!(pair, [first, second] if first.severity < second.severity))
        {
            Some(index) => Err(ReportViolation::NotableOrder { index: index + 1 }),
            None => Ok(()),
        }
    }
}

/// A rule of the report format broken by a [`Report`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReportViolation {
    /// The `nurt` field does not hold a supported version.
    UnsupportedVersion {
        /// Version found in the report.
        found: String,
    },
    /// The `kind` field is empty.
    EmptyKind,
    /// The operation number is zero; numbers start at 1.
    ZeroOp,
    /// The syntax tree hash does not have the form `sha256:<64 hex digits>`.
    InvalidAstHash {
        /// Hash found in the report.
        found: String,
    },
    /// The result file path is empty.
    EmptyResultFile,
    /// The cursor of the next page is empty.
    EmptyCursor,
    /// The status requires an error and none is present.
    MissingError {
        /// Status of the report.
        status: ReportStatus,
    },
    /// A preview report carries an operation number.
    OpInPreview,
    /// A report with status `running` does not carry a job.
    MissingJob,
    /// The status requires an operation number and none is present.
    MissingOp {
        /// Status of the report.
        status: ReportStatus,
    },
    /// A report with status `partial` lists neither irreversible effects nor
    /// an error for the targets left unchanged.
    PartialWithoutRemainder,
    /// A report with status `rolled_back` does not carry the error
    /// `E_ROLLED_BACK` with the `cause` that failed the verification.
    RolledBackWithoutCause,
    /// A correction rule identifier does not have the form of a rule.
    InvalidCorrectionRule {
        /// Rule identifier found in the report.
        rule: String,
    },
    /// `targets.listed` differs from the number of changes on the page.
    ListedMismatch {
        /// Value of `targets.listed`.
        listed: u64,
        /// Number of entries in `changes`.
        changes: usize,
    },
    /// A rename does not give the previous path.
    RenameWithoutFrom {
        /// Path of the renamed target.
        path: String,
    },
    /// A line of a hunk has no valid prefix.
    InvalidHunkLine {
        /// Path of the hunk.
        path: String,
        /// Index of the line within the hunk, from 0.
        line: usize,
    },
    /// Notable effects are not in descending order of severity.
    NotableOrder {
        /// Index of the first entry more important than its predecessor.
        index: usize,
    },
}

impl fmt::Display for ReportViolation {
    /// Writes the description of the violation.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedVersion { found } => {
                write!(
                    f,
                    "unsupported report version `{found}`; expected `1.<minor>`"
                )
            }
            Self::EmptyKind => f.write_str("the operation kind is empty"),
            Self::ZeroOp => f.write_str("operation numbers start at 1"),
            Self::InvalidAstHash { found } => write!(
                f,
                "invalid syntax tree hash `{found}`; expected `sha256:<64 hex digits>`"
            ),
            Self::EmptyResultFile => f.write_str("the result file path is empty"),
            Self::EmptyCursor => f.write_str("the cursor of the next page is empty"),
            Self::MissingError { status } => {
                write!(f, "a report with status `{status}` must carry an error")
            }
            Self::OpInPreview => f.write_str("a preview report must not carry an operation number"),
            Self::MissingJob => f.write_str("a report with status `running` must carry a job"),
            Self::MissingOp { status } => {
                write!(
                    f,
                    "a report with status `{status}` must carry an operation number"
                )
            }
            Self::PartialWithoutRemainder => f.write_str(
                "a report with status `partial` must list irreversible effects or an error",
            ),
            Self::RolledBackWithoutCause => f.write_str(
                "a report with status `rolled_back` must carry the error `E_ROLLED_BACK` with a cause",
            ),
            Self::InvalidCorrectionRule { rule } => {
                write!(f, "invalid correction rule identifier `{rule}`")
            }
            Self::ListedMismatch { listed, changes } => write!(
                f,
                "targets.listed is {listed} but the page lists {changes} changes"
            ),
            Self::RenameWithoutFrom { path } => {
                write!(f, "the rename of `{path}` does not give the previous path")
            }
            Self::InvalidHunkLine { path, line } => write!(
                f,
                "line {line} of a hunk of `{path}` has no `+`, `-` or space prefix"
            ),
            Self::NotableOrder { index } => write!(
                f,
                "notable entry {index} is more important than the entry before it"
            ),
        }
    }
}

impl std::error::Error for ReportViolation {}

/// Whether `version` is a supported value of the `nurt` field: `1.<minor>`.
///
/// # Examples
///
/// ```
/// use nurt_contracts::report::is_supported_version;
///
/// assert!(is_supported_version("1.0"));
/// assert!(is_supported_version("1.12"));
/// assert!(!is_supported_version("2.0"));
/// assert!(!is_supported_version("1."));
/// ```
/// The example shows the use of `is_supported_version`.
#[must_use]
pub fn is_supported_version(version: &str) -> bool {
    version
        .strip_prefix("1.")
        .is_some_and(|minor| !minor.is_empty() && minor.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether `hash` has the form of a syntax tree hash.
///
/// The form is `sha256:` followed by 64 lowercase hexadecimal digits.
///
/// # Examples
///
/// ```
/// use nurt_contracts::report::is_ast_hash;
///
/// assert!(is_ast_hash(&format!("sha256:{}", "0".repeat(64))));
/// assert!(!is_ast_hash("sha256:ABC"));
/// ```
/// The example shows the use of `is_ast_hash`.
#[must_use]
pub fn is_ast_hash(hash: &str) -> bool {
    hash.strip_prefix(AST_HASH_PREFIX).is_some_and(|digits| {
        digits.len() == SHA256_HEX_DIGITS
            && digits
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
