// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::record::value_enums
// Responsibility:   Enumerations and small records of the fields of the results
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

text_enum! {
    /// Scope of a service.
    ServiceScope {
        /// The whole system.
        #[default]
        System = "system",
        /// One user.
        User = "user",
    }
}

text_enum! {
    /// Package manager or package database.
    PackageManager {
        /// APT.
        #[default]
        Apt = "apt",
        /// DNF.
        Dnf = "dnf",
        /// The pacman manager.
        Pacman = "pacman",
        /// The zypper manager.
        Zypper = "zypper",
        /// Homebrew.
        Brew = "brew",
        /// The winget manager.
        Winget = "winget",
        /// Chocolatey.
        Choco = "choco",
        /// Scoop.
        Scoop = "scoop",
        /// The dpkg database read without a manager.
        Dpkg = "dpkg",
        /// The RPM database read without a manager.
        Rpm = "rpm",
        /// Any other manager.
        Other = "other",
    }
}

text_enum! {
    /// Kind of an account.
    AccountKind {
        /// User.
        #[default]
        User = "user",
        /// Group.
        Group = "group",
    }
}

text_enum! {
    /// Level of a log event, unified across systems.
    LogLevel {
        /// Critical, alert or emergency.
        Critical = "critical",
        /// Error.
        Error = "error",
        /// Warning.
        Warning = "warning",
        /// Notice or information.
        #[default]
        Info = "info",
        /// Debugging.
        Debug = "debug",
    }
}

text_enum! {
    /// State of a path in the index or the working tree of a repository.
    GitFileState {
        /// Not modified.
        #[default]
        Unmodified = "unmodified",
        /// Modified.
        Modified = "modified",
        /// Added.
        Added = "added",
        /// Deleted.
        Deleted = "deleted",
        /// Renamed.
        Renamed = "renamed",
        /// Copied.
        Copied = "copied",
        /// Type changed, for example from a file to a link.
        TypeChanged = "type_changed",
        /// Not merged.
        Unmerged = "unmerged",
        /// Not tracked.
        Untracked = "untracked",
        /// Ignored.
        Ignored = "ignored",
    }
}

text_enum! {
    /// Kind of an entry of the repository status.
    GitStatusKind {
        /// Tracked path.
        #[default]
        Tracked = "tracked",
        /// Untracked path.
        Untracked = "untracked",
        /// Ignored path.
        Ignored = "ignored",
        /// Path with a conflict.
        Conflict = "conflict",
    }
}

text_enum! {
    /// Kind of a merge conflict.
    GitConflictKind {
        /// Both sides modified.
        #[default]
        BothModified = "both_modified",
        /// Both sides added.
        BothAdded = "both_added",
        /// Both sides deleted.
        BothDeleted = "both_deleted",
        /// Added by the current side.
        AddedByUs = "added_by_us",
        /// Added by the other side.
        AddedByThem = "added_by_them",
        /// Deleted by the current side.
        DeletedByUs = "deleted_by_us",
        /// Deleted by the other side.
        DeletedByThem = "deleted_by_them",
        /// Renamed differently on both sides.
        RenameRename = "rename_rename",
        /// Renamed on one side and deleted on the other.
        RenameDelete = "rename_delete",
        /// A directory on one side and a file on the other.
        DirectoryFile = "directory_file",
        /// Binary content.
        Binary = "binary",
        /// Submodule.
        Submodule = "submodule",
    }
}

text_enum! {
    /// Verification status of a signature.
    SignatureStatus {
        /// Not signed.
        #[default]
        None = "none",
        /// Valid signature.
        Good = "good",
        /// Invalid signature.
        Bad = "bad",
        /// The key is not known.
        UnknownKey = "unknown_key",
        /// The format is not supported.
        Unsupported = "unsupported",
    }
}

text_enum! {
    /// Format of a signature.
    SignatureFormat {
        /// OpenPGP.
        #[default]
        Openpgp = "openpgp",
        /// SSH.
        Ssh = "ssh",
        /// X.509.
        X509 = "x509",
    }
}

text_enum! {
    /// State of a scheduled task.
    ScheduleState {
        /// Active.
        #[default]
        Active = "active",
        /// Paused.
        Paused = "paused",
        /// All runs done.
        Completed = "completed",
        /// Past its expiry time.
        Expired = "expired",
    }
}

text_enum! {
    /// Kind of a schedule trigger.
    TriggerKind {
        /// Cron expression.
        #[default]
        Cron = "cron",
        /// Fixed interval.
        Every = "every",
        /// Single point in time.
        At = "at",
    }
}

text_enum! {
    /// Outcome of a run of a scheduled task.
    ScheduleRunState {
        /// Succeeded.
        #[default]
        Ok = "ok",
        /// Failed.
        Failed = "failed",
        /// Ended by the time limit.
        TimedOut = "timed_out",
        /// Skipped because the previous run was still running.
        SkippedOverlap = "skipped_overlap",
        /// Missed while the service was not running.
        Missed = "missed",
        /// Cancelled.
        Cancelled = "cancelled",
    }
}

text_enum! {
    /// State of an operation of the log as shown by `history`.
    OperationState {
        /// Can be undone.
        #[default]
        Available = "available",
        /// Can be undone for the remaining items only.
        Partial = "partial",
        /// Can no longer be undone.
        Expired = "expired",
        /// Has been undone.
        Undone = "undone",
    }
}

text_enum! {
    /// Scope of an undo entry.
    UndoScope {
        /// One operation.
        #[default]
        Op = "op",
        /// Operations back to a point.
        To = "to",
        /// The history of one file.
        File = "file",
        /// Selected paths of an operation.
        Paths = "paths",
    }
}

text_enum! {
    /// Source of a program card.
    ProgramSource {
        /// The search path.
        #[default]
        Path = "path",
        /// A package database.
        Package = "package",
        /// An installed application.
        App = "app",
        /// A program catalog.
        Catalog = "catalog",
    }
}

text_enum! {
    /// Kind of a program card.
    ProgramKind {
        /// A command started by name.
        #[default]
        Program = "program",
        /// An application without a command in the search path.
        App = "app",
        /// A usage guide not bound to a program.
        Guide = "guide",
    }
}

text_enum! {
    /// Origin of the category of a program card.
    ProgramCategorySource {
        /// An external catalog.
        #[default]
        Catalog = "catalog",
        /// A desktop entry or an application bundle.
        Desktop = "desktop",
        /// Package metadata.
        Package = "package",
        /// The section of the manual page.
        Man = "man",
        /// The keyword classifier.
        Inferred = "inferred",
    }
}

text_enum! {
    /// How a requested name relates to the program that answered it.
    ProgramAliasKind {
        /// Another name of the same function.
        #[default]
        Alias = "alias",
        /// The same program with a version in its name.
        Versioned = "versioned",
        /// A helper command of the same package.
        Companion = "companion",
        /// A symbolic link in the search path to another program there.
        Symlink = "symlink",
        /// A Debian alternative.
        Alternative = "alternative",
        /// A shim of Scoop or Chocolatey.
        Shim = "shim",
        /// A Windows application execution alias.
        AppAlias = "app_alias",
    }
}

text_enum! {
    /// Outcome of reading the help text of a program.
    ProgramHelpStatus {
        /// The help text was read.
        #[default]
        Ok = "ok",
        /// The program did not answer in time.
        Timeout = "timeout",
        /// The program is never started for its help.
        Refused = "refused",
        /// The program failed.
        Failed = "failed",
        /// The program printed no help text.
        Empty = "empty",
    }
}

text_enum! {
    /// Level of a category of programs.
    ProgramCategoryLevel {
        /// A category.
        #[default]
        Category = "category",
        /// A subcategory of a category.
        Subcategory = "subcategory",
    }
}

text_enum! {
    /// Test framework.
    TestFramework {
        /// Bun.
        #[default]
        Bun = "bun",
        /// Vitest.
        Vitest = "vitest",
        /// Jest.
        Jest = "jest",
        /// The pytest framework.
        Pytest = "pytest",
        /// Go tests.
        Go = "go",
        /// Cargo tests.
        Cargo = "cargo",
        /// Tests run by the `test` script of `package.json` through npm.
        Npm = "npm",
        /// A command given by the user.
        Custom = "custom",
    }
}

text_enum! {
    /// Outcome of a test run.
    TestRunStatus {
        /// All tests passed.
        #[default]
        Passed = "passed",
        /// Some tests failed.
        Failed = "failed",
        /// The framework did not start or the code did not compile.
        Error = "error",
        /// Ended by the time limit.
        TimedOut = "timed_out",
        /// No tests were found.
        NoTests = "no_tests",
    }
}

text_enum! {
    /// Outcome of one test.
    TestStatus {
        /// Passed.
        #[default]
        Passed = "passed",
        /// Failed.
        Failed = "failed",
        /// Skipped.
        Skipped = "skipped",
        /// Could not run.
        Error = "error",
        /// Marked as not yet written.
        Todo = "todo",
    }
}

text_enum! {
    /// Format of a coverage report.
    CoverageFormat {
        /// LCOV.
        #[default]
        Lcov = "lcov",
        /// Cobertura XML.
        Cobertura = "cobertura",
        /// Istanbul JSON.
        Istanbul = "istanbul",
        /// Go cover profile.
        Go = "go",
        /// LLVM coverage export.
        Llvm = "llvm",
    }
}

text_enum! {
    /// Kind of a finding.
    FindingKind {
        /// Type checking.
        Types = "types",
        /// Linting.
        #[default]
        Lint = "lint",
        /// Formatting.
        Format = "format",
        /// Complexity.
        Complexity = "complexity",
        /// Duplicated code.
        Duplication = "duplication",
        /// Leftover conflict markers.
        ConflictMarkers = "conflict_markers",
        /// White space errors.
        Whitespace = "whitespace",
        /// Large files.
        LargeFiles = "large_files",
        /// Binary files.
        Binary = "binary",
        /// Secrets in content.
        Secrets = "secrets",
        /// Commit subject rules.
        Subject = "subject",
        /// Any other kind.
        Other = "other",
    }
}

text_enum! {
    /// Severity of a finding.
    FindingSeverity {
        /// Error.
        #[default]
        Error = "error",
        /// Warning.
        Warning = "warning",
        /// Information; hints and notes of tools map here.
        Info = "info",
    }
}

text_enum! {
    /// Outcome of one check of an analysis.
    CheckStatus {
        /// Passed.
        #[default]
        Ok = "ok",
        /// Failed.
        Failed = "failed",
        /// Skipped.
        Skipped = "skipped",
        /// The tool is missing.
        Missing = "missing",
    }
}

text_enum! {
    /// Verdict of an analysis or of a project check.
    VerdictStatus {
        /// Every requested check ran and found nothing that fails it.
        #[default]
        Passed = "passed",
        /// A check that ran found something that fails it.
        Failed = "failed",
        /// A requested check did not run, so nothing is known about it; the
        /// verdict is not `passed`.
        Incomplete = "incomplete",
    }
}

text_enum! {
    /// Outcome of one step of a project check.
    CheckStepStatus {
        /// The step ran and found nothing that fails it.
        #[default]
        Passed = "passed",
        /// The step ran and failed.
        Failed = "failed",
        /// The step did not run.
        Skipped = "skipped",
        /// The step could not be carried out, for example because it timed out.
        Error = "error",
    }
}

text_enum! {
    /// Check performed by an analysis tool.
    AnalyzeCheck {
        /// Type checking.
        Types = "types",
        /// Linting.
        #[default]
        Lint = "lint",
        /// Formatting.
        Format = "format",
    }
}

text_enum! {
    /// Type of a value in the Windows registry.
    RegistryType {
        /// `REG_SZ`.
        #[default]
        String = "string",
        /// `REG_EXPAND_SZ`.
        ExpandString = "expand_string",
        /// `REG_MULTI_SZ`.
        MultiString = "multi_string",
        /// `REG_DWORD`.
        Dword = "dword",
        /// `REG_QWORD`.
        Qword = "qword",
        /// `REG_BINARY`.
        Binary = "binary",
        /// `REG_NONE`.
        None = "none",
        /// Any other type.
        Other = "other",
    }
}

text_enum! {
    /// View of the Windows registry.
    RegistryView {
        /// The 64-bit view.
        #[default]
        Bits64 = "64",
        /// The 32-bit view.
        Bits32 = "32",
    }
}

text_enum! {
    /// Kind of a network interface.
    InterfaceKind {
        /// Wired Ethernet.
        #[default]
        Ethernet = "ethernet",
        /// Wireless.
        Wireless = "wireless",
        /// Loopback.
        Loopback = "loopback",
        /// Virtual interface.
        Virtual = "virtual",
        /// Any other kind.
        Other = "other",
    }
}

text_enum! {
    /// Kind of the text changed by a rename.
    RenameEditKind {
        /// Code.
        #[default]
        Code = "code",
        /// Comment.
        Comment = "comment",
        /// Text literal.
        String = "string",
        /// Import.
        Import = "import",
    }
}

text_enum! {
    /// Section of a repository profile.
    ProfileSection {
        /// Build and test commands.
        #[default]
        Commands = "commands",
        /// Entry points.
        EntryPoints = "entry_points",
        /// Files changed most often.
        Hotspots = "hotspots",
        /// Manifests.
        Manifests = "manifests",
    }
}

text_enum! {
    /// Kind of a tag.
    GitTagKind {
        /// Reference without an object.
        #[default]
        Lightweight = "lightweight",
        /// Tag object with a message.
        Annotated = "annotated",
    }
}

text_enum! {
    /// Kind of a preserved copy of a deleted reference.
    GitTrashKind {
        /// Deleted branch.
        #[default]
        Branch = "branch",
        /// Dropped stash entry.
        Stash = "stash",
    }
}

text_enum! {
    /// Outcome of an update of a reference.
    GitRefStatus {
        /// Created.
        #[default]
        New = "new",
        /// Updated by a fast-forward.
        Updated = "updated",
        /// Updated by force.
        Forced = "forced",
        /// Deleted.
        Deleted = "deleted",
        /// Already up to date.
        UpToDate = "up_to_date",
        /// Rejected.
        Rejected = "rejected",
        /// Failed.
        Error = "error",
    }
}

text_enum! {
    /// Status of an effect.
    EffectStatus {
        /// The effect was applied.
        #[default]
        Ok = "ok",
        /// The effect was planned only (preview).
        Planned = "planned",
        /// The effect continues in the background.
        Running = "running",
        /// The effect failed.
        Failed = "failed",
        /// The effect was rolled back.
        RolledBack = "rolled_back",
    }
}

object_struct! {
    /// Block of lines moved within a difference.
    MovedBlock {
        /// File the lines were removed from.
        from_path: Path,
        /// First removed line, from 1.
        from_line: u64,
        /// File the lines were added to.
        to_path: Path,
        /// First added line, from 1.
        to_line: u64,
        /// Number of lines.
        lines: u64,
    }
}

object_struct! {
    /// Image carried by a content record.
    ContentImage {
        /// Media type, for example `image/png`.
        mime: String,
        /// Width in pixels.
        width: Option<u64>,
        /// Height in pixels.
        height: Option<u64>,
        /// Image data.
        data: Option<Bytes>,
    }
}

object_struct! {
    /// Symbol enclosing a match.
    MatchContainer {
        /// Name of the symbol.
        name: String,
        /// Kind of the symbol.
        kind: SymbolKind,
        /// First line, from 1.
        line: u64,
        /// Last line.
        end_line: Option<u64>,
    }
}

object_struct! {
    /// Further match on the line of a `match` record, after the first one.
    MatchPart {
        /// Column of the match, from 1.
        column: u64,
        /// Matched text.
        text: String,
        /// Capture groups by number; `null` for a group that did not match.
        groups: Option<Vec<Option<String>>>,
        /// Named capture groups.
        named: Option<IndexMap<String, Option<String>>>,
    }
}

object_struct! {
    /// Related position in a file.
    RelatedLocation {
        /// File.
        path: Path,
        /// Line, from 1.
        line: u64,
        /// Last line.
        end_line: Option<u64>,
        /// Explanation.
        message: Option<String>,
    }
}

object_struct! {
    /// How much of one output stream is shown.
    OutputShown {
        /// Lines shown from the start.
        head: u64,
        /// Lines shown from the end.
        tail: u64,
        /// Lines left out between them.
        omitted_lines: u64,
        /// Lines removed by output filters.
        filtered: u64,
    }
}

object_struct! {
    /// How much of the output of a run is shown.
    ExecShown {
        /// Standard output.
        stdout: Option<OutputShown>,
        /// Standard error.
        stderr: Option<OutputShown>,
    }
}

object_struct! {
    /// Error found in the output of a known tool; every field is one line.
    ExecDiagnostic {
        /// File named by the tool.
        file: Option<String>,
        /// Line, from 1.
        line: Option<u64>,
        /// Column, from 1.
        col: Option<u64>,
        /// Code of the error, for example `E0308` or `TS2322`.
        code: Option<String>,
        /// Message.
        message: String,
        /// Severity.
        severity: DiagnosticSeverity,
        /// Places the same error was reported at, when more than one.
        count: Option<u64>,
    }
}

object_struct! {
    /// Errors and warnings found in the output of a known tool.
    ExecDiagnostics {
        /// Tool whose format was recognised: `cargo` (build, test, `clippy`,
        /// `nextest`), `pytest`, `go`, `npm` (and the test runners it starts),
        /// `tsc`, `eslint`, `ruff`, `mypy`, `make`, `gcc` (gcc or clang) or
        /// `git`.
        tool: String,
        /// Number of errors in the output.
        errors: u64,
        /// Of the errors, the number of tests that failed; for the tools that
        /// run tests. The rest are errors outside a test, such as an error of
        /// collection or of compilation.
        failed: Option<u64>,
        /// Number of tests that passed, when the output reports tests.
        passed: Option<u64>,
        /// Number of tests that were skipped or ignored, when the output
        /// reports tests.
        skipped: Option<u64>,
        /// Number of warnings in the output.
        warnings: u64,
        /// Number of distinct causes of the errors, after the numbers, paths
        /// and addresses of the messages are ignored; only when it is more
        /// than the number of errors listed in `first`. A lower bound when
        /// the output has more than 100000 causes.
        distinct_errors: Option<u64>,
        /// The first distinct errors, at most 10.
        first: Vec<ExecDiagnostic>,
    }
}

object_struct! {
    /// Progress of a run.
    Progress {
        /// Percentage, when the output shows one.
        percent: Option<f64>,
        /// Last progress line. For a verification command (`test.run`,
        /// `analyze.check`, `analyze.format`, `project.check`) the line holds
        /// the counts without times, for example `41/118 tests`, so that it
        /// does not age while the job runs.
        line: String,
        /// Units finished (tests, checks or steps), for a verification command.
        done: Option<u64>,
        /// Units in all, when known.
        total: Option<u64>,
        /// Tests that passed, for a test run.
        passed: Option<u64>,
        /// Tests that failed, for a test run.
        failed: Option<u64>,
        /// Estimated total time of the run, from the history of earlier runs.
        estimate: Option<Duration>,
        /// Start of the whole command when the program of the job is one step
        /// of it (`project.check`); the elapsed time shown with the line
        /// counts from it, not from the start of the job.
        begun: Option<Instant>,
    }
}

impl Progress {
    /// Whether the progress comes from a verification command and carries
    /// counts or an estimate, so that its times are shown with the line.
    #[must_use]
    pub fn is_structured(&self) -> bool {
        self.done.is_some() || self.total.is_some() || self.estimate.is_some()
    }

    /// The line with the times: `41/118 tests · elapsed 12s · est. 30s`. The
    /// estimate is left out when it is unknown.
    #[must_use]
    pub fn describe(&self, elapsed: Duration) -> String {
        let mut parts: Vec<String> = Vec::new();
        if !self.line.is_empty() {
            parts.push(self.line.clone());
        }
        parts.push(format!("elapsed {}", compact_duration(elapsed.as_millis())));
        if let Some(estimate) = self.estimate {
            parts.push(format!("est. {}", compact_duration(estimate.as_millis())));
        }
        parts.join(" · ")
    }
}

/// A time as whole seconds, minutes and hours: `12s`, `1m 05s`, `2h 03m`.
#[must_use]
pub fn compact_duration(millis: i64) -> String {
    let seconds = millis.max(0).saturating_add(500) / 1000;
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3600 {
        format!("{}m {:02}s", seconds / 60, seconds % 60)
    } else {
        format!("{}h {:02}m", seconds / 3600, (seconds % 3600) / 60)
    }
}

object_struct! {
    /// One batch of a run over a record stream.
    Batch {
        /// Batch number, from 1.
        no: u64,
        /// Arguments of the batch.
        args: Vec<String>,
        /// Exit code.
        exit_code: i64,
        /// Time taken.
        elapsed: Duration,
    }
}

object_struct! {
    /// One stage of a pipeline of programs started by `pipe`.
    PipeStage {
        /// Stage number, from 1.
        no: u64,
        /// Program and arguments of the stage.
        command: Vec<String>,
        /// Program after resolution in the search path.
        program: Path,
        /// Process identifier.
        pid: u64,
        /// Exit code, `-1` when the stage ended by a signal or a limit.
        exit_code: i64,
        /// Status as a shell reports it in `PIPESTATUS`: the exit code, or
        /// 128 plus the number of the signal that ended the stage.
        status: i64,
        /// Time taken.
        elapsed: Duration,
        /// Signal that ended the stage.
        signal: Option<Signal>,
        /// Who ended the stage.
        killed_by: Option<KilledBy>,
        /// Bytes the stage wrote to standard output.
        stdout_bytes: u64,
        /// Bytes the stage wrote to standard error.
        stderr_bytes: u64,
        /// The stage stopped reading its input before the previous stage
        /// ended, so that the previous stage was cut off from its output.
        input_closed_early: Option<bool>,
        /// Files the redirections of the stage wrote.
        redirected: Option<Vec<Path>>,
    }
}

object_struct! {
    /// Coverage of one file.
    CoverageFile {
        /// File.
        path: Path,
        /// Percentage of covered lines.
        lines_pct: f64,
        /// Ranges of uncovered lines.
        uncovered: Option<Vec<Range>>,
    }
}

object_struct! {
    /// Code coverage of a test run.
    Coverage {
        /// Percentage of covered lines.
        lines_pct: f64,
        /// Percentage of covered branches.
        branches_pct: Option<f64>,
        /// Percentage of covered functions.
        functions_pct: Option<f64>,
        /// Percentage of covered statements.
        statements_pct: Option<f64>,
        /// Coverage per file.
        files: Option<Vec<CoverageFile>>,
        /// Report file written by the framework.
        report_file: Option<Path>,
        /// Format of the report file.
        format: Option<CoverageFormat>,
    }
}

object_struct! {
    /// One check of an analysis.
    AnalysisCheck {
        /// Check, for example `lint`.
        check: String,
        /// Tool that performed it.
        tool: Option<String>,
        /// Outcome.
        status: CheckStatus,
        /// Number of findings.
        findings: Option<u64>,
        /// Time taken.
        duration: Option<Duration>,
        /// Number of files the check examined.
        files: Option<u64>,
        /// Number of files in scope that the check could not examine.
        skipped: Option<u64>,
        /// What the check did, for example `checked 3 files`, or why it did
        /// not run, for example `tool unavailable: ruff`.
        message: Option<String>,
    }
}

object_struct! {
    /// Outcome of one step in the verdict of a project check.
    CheckStepSummary {
        /// Step, for example `build`.
        name: String,
        /// Outcome.
        status: CheckStepStatus,
        /// Time taken.
        duration: Option<Duration>,
        /// Errors found.
        errors: Option<u64>,
        /// Warnings found.
        warnings: Option<u64>,
        /// Diagnostics that the previous check did not report.
        new: Option<u64>,
        /// Diagnostics of the previous check that are gone.
        fixed: Option<u64>,
        /// Counts of the step in words, for example `118 passed`.
        detail: Option<String>,
        /// Why the step was skipped or could not be carried out.
        reason: Option<String>,
        /// File with the complete output of the step.
        output_file: Option<Path>,
    }
}

object_struct! {
    /// Trigger of a scheduled task.
    Trigger {
        /// Kind of trigger.
        kind: TriggerKind,
        /// Cron expression, interval or point in time as written.
        expression: String,
        /// Time zone of the trigger.
        timezone: Option<String>,
    }
}

object_struct! {
    /// File changed by a commit.
    CommitFile {
        /// Path in the repository.
        path: String,
        /// Change.
        status: GitFileState,
        /// Path before a rename.
        old_path: Option<String>,
        /// Lines added.
        added: Option<u64>,
        /// Lines removed.
        removed: Option<u64>,
        /// Binary content.
        binary: Option<bool>,
    }
}

object_struct! {
    /// Signature of a commit or a tag.
    CommitSignature {
        /// Verification status.
        status: SignatureStatus,
        /// Format.
        format: Option<SignatureFormat>,
        /// Key identifier or fingerprint.
        key: Option<String>,
        /// Signer.
        signer: Option<String>,
    }
}

object_struct! {
    /// Change statistics of a commit.
    CommitStats {
        /// Files changed.
        files: u64,
        /// Lines added.
        added: u64,
        /// Lines removed.
        removed: u64,
    }
}

object_struct! {
    /// Status of a submodule.
    Submodule {
        /// The recorded commit changed.
        commit_changed: bool,
        /// Tracked content modified.
        modified: bool,
        /// Untracked content present.
        untracked: bool,
    }
}

object_struct! {
    /// Test whose results differed between the repetitions of a run.
    TestUnstable {
        /// Stable identifier of the test.
        id: String,
        /// Number of repetitions in which the test passed.
        passed: u64,
        /// Number of repetitions in which the test failed or ended with an
        /// error.
        failed: u64,
    }
}

object_struct! {
    /// Active limit of the log.
    LogLimit {
        /// Limit: `steps`, `age` or `size`.
        name: String,
        /// Value, for example an int, a duration or a size; `unlimited` as
        /// an enumeration value.
        value: Value,
        /// Where the value comes from: `default`, `system`, `user`,
        /// `project`, `session` or `floor`.
        source: String,
        /// Scope of a value set during work: `session` or `user`.
        scope: Option<String>,
        /// Protection floor that the value cannot go below.
        floor: Option<Value>,
        /// Entries that expire because of a lowered limit.
        expires: Option<u64>,
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
