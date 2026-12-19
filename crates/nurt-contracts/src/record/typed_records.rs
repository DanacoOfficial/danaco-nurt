// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::record::typed_records
// Responsibility:   Records of code navigation, network, schedules, analysis, project checks and git, and the enumeration of all typed records.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

record_struct! {
    /// Line annotated with the commit that last changed it.
    BlameLine (BlameLine) {
        /// File.
        path: String,
        /// Line number, from 1.
        no: u64,
        /// Commit identifier.
        commit: String,
        /// Abbreviated identifier.
        short_id: String,
        /// Author.
        author: String,
        /// Author time.
        time: Instant,
        /// Text of the line.
        text: String,
        /// Author e-mail.
        author_email: Option<String>,
        /// Path in that commit.
        original_path: Option<String>,
        /// Line number in that commit.
        original_no: Option<u64>,
        /// The commit is a boundary of the history.
        boundary: Option<bool>,
    }
}

record_struct! {
    /// Description of a symbol at a position.
    Hover (Hover) {
        /// File.
        path: Path,
        /// Line, from 1.
        line: u64,
        /// Column, from 1.
        column: u64,
        /// Source of the information.
        source: SymbolSource,
        /// Signature.
        signature: Option<String>,
        /// Documentation.
        documentation: Option<String>,
    }
}

record_struct! {
    /// Code action offered by a language server.
    CodeAction (CodeAction) {
        /// File.
        path: Path,
        /// Line, from 1.
        line: u64,
        /// Title.
        title: String,
        /// Source of the information.
        source: SymbolSource,
        /// Last line.
        end_line: Option<u64>,
        /// Kind, for example `quickfix`.
        kind: Option<String>,
    }
}

record_struct! {
    /// Supported language and its server.
    Language (Language) {
        /// Language.
        language: String,
        /// File extensions.
        extensions: Vec<String>,
        /// A server was found.
        server_found: bool,
        /// Version of the built-in grammar.
        grammar_version: Option<String>,
        /// Server program.
        server: Option<String>,
        /// The server runs.
        server_running: Option<bool>,
        /// Process of the server.
        server_pid: Option<u64>,
        /// Root directory of the server.
        server_root: Option<Path>,
        /// Name that the running server reports in its answer to `initialize`.
        server_name: Option<String>,
    }
}

record_struct! {
    /// Planned edit of a rename.
    RenameEdit (RenameEdit) {
        /// File.
        path: Path,
        /// Line, from 1.
        line: u64,
        /// Column, from 1.
        column: u64,
        /// Last line.
        end_line: u64,
        /// Column after the fragment.
        end_column: u64,
        /// Text before.
        old_text: String,
        /// Text after.
        new_text: String,
        /// Kind of text.
        kind: RenameEditKind,
        /// Source of the information.
        source: SymbolSource,
    }
}

record_struct! {
    /// Entry of a repository profile.
    ProfileEntry (ProfileEntry) {
        /// Section.
        section: ProfileSection,
        /// Name.
        name: String,
        /// File.
        path: Option<Path>,
        /// Command.
        command: Option<String>,
        /// Where the entry comes from, for example a manifest.
        origin: Option<String>,
        /// Number of changes in the history.
        changes: Option<u64>,
        /// Time of the last change.
        last_change: Option<Instant>,
    }
}

record_struct! {
    /// Result of a reachability test; times in milliseconds.
    PingResult (PingResult) {
        /// Host as given.
        host: String,
        /// Address used.
        address: String,
        /// Requests sent.
        sent: u64,
        /// Replies received.
        received: u64,
        /// Loss in percent.
        loss: f64,
        /// Shortest round trip.
        rtt_min: Option<f64>,
        /// Average round trip.
        rtt_avg: Option<f64>,
        /// Longest round trip.
        rtt_max: Option<f64>,
        /// Standard deviation of the round trip.
        rtt_stddev: Option<f64>,
    }
}

record_struct! {
    /// DNS resource record.
    DnsRecord (DnsRecord) {
        /// Name.
        name: String,
        /// Type, for example `AAAA`.
        kind as "type": String,
        /// Data.
        value: String,
        /// Time to live.
        ttl: Duration,
        /// Server that answered.
        server: Option<String>,
    }
}

record_struct! {
    /// Network interface.
    NetworkInterface (NetworkInterface) {
        /// Name.
        name: String,
        /// Addresses with prefix length.
        addresses: Vec<String>,
        /// The interface is up.
        up: bool,
        /// Hardware address.
        mac: Option<String>,
        /// Maximum transmission unit.
        mtu: Option<u64>,
        /// Kind.
        kind: Option<InterfaceKind>,
        /// Default gateway.
        gateway: Option<String>,
    }
}

record_struct! {
    /// Location of a program.
    ProgramLocation (ProgramLocation) {
        /// Name.
        name: String,
        /// The program was found.
        found: bool,
        /// Path that the name resolves to.
        path: Option<Path>,
        /// Version.
        version: Option<String>,
        /// Source.
        source: Option<ProgramSource>,
        /// Every match in the search path, in order of resolution.
        all_paths: Option<Vec<Path>>,
        /// Source that gave the version.
        version_source: Option<ProgramSource>,
        /// Program the name is an alias of.
        alias_of: Option<String>,
    }
}

record_struct! {
    /// Category of programs.
    ProgramCategory (ProgramCategory) {
        /// Name.
        name: String,
        /// Number of programs.
        count: u64,
        /// Source.
        source: String,
        /// Title.
        title: Option<String>,
        /// Description.
        description: Option<String>,
        /// Subcategories.
        subcategories: Option<Vec<String>>,
        /// Level of the category.
        level: Option<ProgramCategoryLevel>,
        /// Category a subcategory belongs to.
        parent: Option<String>,
        /// One sentence.
        summary: Option<String>,
        /// Other names that resolve to the category.
        aliases: Option<Vec<String>>,
        /// Sources the category was declared in.
        sources: Option<Vec<String>>,
        /// Number of programs by source.
        counts_by_source: Option<IndexMap<String, u64>>,
    }
}

record_struct! {
    /// One run of a scheduled task.
    ScheduleRun (ScheduleRun) {
        /// Scheduled task.
        schedule_id: String,
        /// Start time.
        started: Instant,
        /// Outcome.
        exit_state: ScheduleRunState,
        /// Planned time.
        trigger_time: Instant,
        /// Time taken.
        elapsed: Option<Duration>,
        /// Log operation of the run.
        operation: Option<u64>,
        /// Message.
        message: Option<String>,
    }
}

record_struct! {
    /// Verdict of an analysis.
    Analysis (Analysis) {
        /// Identifier, for example `an-3`.
        id: String,
        /// The analysis passed.
        passed: bool,
        /// Lowest severity that fails the analysis.
        fail_on: String,
        /// Errors found.
        errors: u64,
        /// Warnings found.
        warnings: u64,
        /// Information found.
        infos: u64,
        /// Checks performed.
        checks: Vec<AnalysisCheck>,
        /// Analysed paths.
        paths: Vec<Path>,
        /// Only changed files were analysed.
        changed_only: bool,
        /// Start time.
        started: Instant,
        /// Time taken.
        duration: Duration,
        /// Fingerprint of the state of the code.
        fingerprint: Option<String>,
        /// Share of duplicated lines in the analysed files, in percent.
        duplication_percent: Option<f64>,
        /// Log operation of the analysis.
        op: Option<u64>,
        /// Verdict in three states; `passed` is true only for `passed`.
        status: Option<VerdictStatus>,
        /// Checks that did not run, each as `check: reason`.
        not_run: Option<Vec<String>>,
        /// What to do so that the checks that did not run can run.
        hint: Option<String>,
    }
}

record_struct! {
    /// Analysis tool found in a project.
    AnalyzeTool (AnalyzeTool) {
        /// Tool.
        tool: String,
        /// Language.
        language: String,
        /// Check performed.
        check: AnalyzeCheck,
        /// The tool was found.
        found: bool,
        /// Version.
        version: Option<String>,
        /// Configuration file.
        config: Option<Path>,
        /// Command.
        command: Option<Vec<String>>,
    }
}

record_struct! {
    /// Verdict of a project check.
    CheckRun (CheckRun) {
        /// Identifier, for example `ck-4`.
        id: String,
        /// No step failed or ended in an error.
        passed: bool,
        /// Kind of project the steps were planned for, for example `cargo`.
        project: String,
        /// Project directory.
        cwd: Path,
        /// Outcome of every planned step, in order.
        steps: Vec<CheckStepSummary>,
        /// Start time.
        started: Instant,
        /// Time taken.
        duration: Duration,
        /// First step that failed or ended in an error.
        failed_step: Option<String>,
        /// Diagnostics of that step as `file:line:column code message`, as many
        /// as `failures` allows.
        first: Option<Vec<String>>,
        /// Diagnostics of that step that are not listed in `first`.
        more: Option<u64>,
        /// Program that runs only the failed step again.
        rerun: Option<String>,
        /// Earlier check the diagnostics were compared with.
        baseline: Option<String>,
        /// Log operation of the check.
        op: Option<u64>,
        /// Verdict in three states; `passed` is true only for `passed`.
        status: Option<VerdictStatus>,
        /// Steps that did not run, each as `step: reason`.
        not_run: Option<Vec<String>>,
        /// What to do so that the steps that did not run can run.
        hint: Option<String>,
    }
}

record_struct! {
    /// One step of a project check.
    CheckStep (CheckStep) {
        /// Check the step belongs to, for example `ck-4`.
        run: String,
        /// Step, for example `build`.
        name: String,
        /// Outcome.
        status: CheckStepStatus,
        /// The step did not fail: true unless its status is `failed` or `error`.
        passed: bool,
        /// Time taken.
        duration: Duration,
        /// Errors found.
        errors: u64,
        /// Warnings found.
        warnings: u64,
        /// Diagnostics that the previous check did not report.
        new: Option<u64>,
        /// Diagnostics of the previous check that are gone.
        fixed: Option<u64>,
        /// Counts of the step in words, for example `118 passed`.
        detail: Option<String>,
        /// Why the step was skipped or could not be carried out.
        reason: Option<String>,
        /// First diagnostics as `file:line:column code message`.
        first: Option<Vec<String>>,
        /// Command of the step.
        command: Option<Vec<String>>,
        /// File with the complete output of the step.
        output_file: Option<Path>,
    }
}

record_struct! {
    /// Tag of a repository.
    GitTag (GitTag) {
        /// Name.
        name: String,
        /// Identifier of the tagged object.
        target: String,
        /// Kind.
        kind: GitTagKind,
        /// Tagger.
        tagger: Option<String>,
        /// Time.
        time: Option<Instant>,
        /// Message.
        message: Option<String>,
        /// Signature.
        signature: Option<CommitSignature>,
    }
}

record_struct! {
    /// Working tree of a repository.
    GitWorktree (GitWorktree) {
        /// Directory.
        path: Path,
        /// Commit identifier of `HEAD`.
        head: String,
        /// `HEAD` is detached.
        detached: bool,
        /// Bare repository.
        bare: bool,
        /// The main working tree.
        main: bool,
        /// Branch.
        branch: Option<String>,
        /// Lock reason.
        locked: Option<String>,
        /// Can be pruned.
        prunable: Option<bool>,
    }
}

record_struct! {
    /// Stash entry.
    GitStash (GitStash) {
        /// Position, 0 for the newest.
        index: u64,
        /// Commit identifier.
        id: String,
        /// Message.
        message: String,
        /// Time.
        time: Instant,
        /// Untracked files included.
        includes_untracked: bool,
        /// Branch the entry was made on.
        branch: Option<String>,
    }
}

record_struct! {
    /// Checkpoint of a working tree.
    GitCheckpoint (GitCheckpoint) {
        /// Identifier, for example `cp-2`.
        id: String,
        /// Commit identifier.
        commit: String,
        /// Time.
        time: Instant,
        /// Reference, for example `refs/nurt/checkpoints/cp-2`.
        reference as "ref": String,
        /// The index was included.
        index_included: bool,
        /// Label.
        label: Option<String>,
        /// Number of files.
        files: Option<u64>,
    }
}

record_struct! {
    /// Update of a reference by a transfer.
    GitRefUpdate (GitRefUpdate) {
        /// Local reference.
        reference as "ref": String,
        /// Outcome.
        status: GitRefStatus,
        /// Remote.
        remote: String,
        /// Remote reference.
        remote_ref: Option<String>,
        /// Identifier before.
        old: Option<String>,
        /// Identifier after.
        new: Option<String>,
        /// Reason of a rejection, for example `non_fast_forward`.
        reason: Option<String>,
    }
}

record_struct! {
    /// Conflict left by a merge.
    GitConflict (GitConflict) {
        /// Path in the repository.
        path: String,
        /// Bytes of `path`; present only when it is not valid Unicode.
        raw_path: Option<Bytes>,
        /// Kind.
        kind: GitConflictKind,
        /// The file contains conflict markers.
        markers: bool,
        /// Object identifier of the base.
        base: Option<String>,
        /// Object identifier of the current side.
        ours: Option<String>,
        /// Object identifier of the other side.
        theirs: Option<String>,
        /// Conflicting hunks of the file with their sides; present when
        /// `git.resolve` lists a file whose conflict markers can be read.
        hunks: Option<Vec<GitConflictHunk>>,
    }
}

object_struct! {
    /// One conflicting hunk of a file with conflict markers, with the content
    /// of each side.
    GitConflictHunk {
        /// Number of the hunk among the conflicts of the file, from 1.
        number: u64,
        /// Line of the opening marker, from 1.
        start: u64,
        /// Line of the closing marker, from 1.
        end: u64,
        /// Content of the current side.
        ours: String,
        /// Content of the other side.
        theirs: String,
        /// Content of the common ancestor; present when the markers carry it.
        base: Option<String>,
    }
}

record_struct! {
    /// Preserved copy of a deleted branch or a dropped stash entry.
    GitTrashEntry (GitTrashEntry) {
        /// Name of the deleted branch or stash entry.
        name: String,
        /// Kind.
        kind: GitTrashKind,
        /// Reference that keeps the copy, for example `refs/nurt/trash/feature`.
        reference as "ref": String,
        /// Commit identifier.
        commit: String,
        /// Time of the deletion.
        time: Instant,
        /// First line of the message of the commit.
        subject: Option<String>,
    }
}

macro_rules! typed_records {
    ($( $variant:ident ($ty:ident) = $kind:literal ),+ $(,)?) => {
        /// Typed record of any kind.
        ///
        /// The JSON form is `{"kind": "entry", "record": {…}}`.
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
        #[serde(tag = "kind", content = "record", deny_unknown_fields)]
        #[non_exhaustive]
        pub enum TypedRecord {
            $(
                #[doc = concat!("Record of kind `", $kind, "`.")]
                #[serde(rename = $kind)]
                $variant(Box<$ty>),
            )+
        }

        impl TypedRecord {
            /// Kinds that have a typed structure, in a stable order.
            pub const KINDS: &'static [RecordKind] = &[$(RecordKind::$variant),+];

            /// Names and language types of the fields of a record kind;
            /// `None` for a kind without a typed structure.
            #[must_use]
            pub const fn field_types(kind: RecordKind) -> Option<FieldTypes> {
                match kind {
                    $(RecordKind::$variant => Some($ty::FIELD_TYPES),)+
                    _ => None,
                }
            }

            /// Whether `name` is a field that records of `kind` declare. A
            /// declared field may be absent from one record (an entry that
            /// is a directory has no `extension`), and reading it gives
            /// `null`; a name that no record of the kind declares is a
            /// mistake.
            #[must_use]
            pub fn is_declared_field(kind: RecordKind, name: &str) -> bool {
                Self::field_types(kind)
                    .is_some_and(|fields| fields.iter().any(|(field, _)| *field == name))
            }

            /// Kind of the record.
            #[must_use]
            pub const fn kind(&self) -> RecordKind {
                match self {
                    $(Self::$variant(_) => RecordKind::$variant,)+
                }
            }
        }

        impl From<TypedRecord> for Record {
            /// Converts the typed record into a record.
            fn from(record: TypedRecord) -> Self {
                match record {
                    $(TypedRecord::$variant(inner) => Record::from(*inner),)+
                }
            }
        }

        impl TryFrom<Record> for TypedRecord {
            type Error = RecordError;

            /// Converts the record into a typed record.
            fn try_from(record: Record) -> Result<Self, Self::Error> {
                match record.kind {
                    $(RecordKind::$variant => $ty::try_from(record).map(|inner| Self::$variant(Box::new(inner))),)+
                    kind => Err(RecordError::Untyped { kind }),
                }
            }
        }

        $(
            impl From<$ty> for TypedRecord {
                /// Wraps the record into the typed record.
                fn from(record: $ty) -> Self {
                    Self::$variant(Box::new(record))
                }
            }
        )+
    };
}

typed_records! {
    Entry(Entry) = "entry",
    Content(Content) = "content",
    Line(Line) = "line",
    Match(Match) = "match",
    Item(Item) = "item",
    Row(Row) = "row",
    Node(Node) = "node",
    Symbol(Symbol) = "symbol",
    Reference(Reference) = "reference",
    Diagnostic(Diagnostic) = "diagnostic",
    Cell(Cell) = "cell",
    Hunk(Hunk) = "hunk",
    Change(Change) = "change",
    Exec(Exec) = "exec",
    Job(Job) = "job",
    Process(Process) = "process",
    Port(Port) = "port",
    Disk(Disk) = "disk",
    Host(HostInfo) = "host",
    EnvironmentVariable(EnvironmentVariable) = "environment_variable",
    Service(Service) = "service",
    Package(Package) = "package",
    Account(Account) = "account",
    LogEvent(LogEvent) = "log_event",
    Commit(Commit) = "commit",
    GitStatus(GitStatus) = "git_status",
    Branch(Branch) = "branch",
    Schedule(Schedule) = "schedule",
    Operation(Operation) = "operation",
    Response(HttpResponse) = "response",
    Volume(Volume) = "volume",
    ProgramCard(ProgramCard) = "program_card",
    ArchiveEntry(ArchiveEntry) = "archive_entry",
    TestRun(TestRun) = "test_run",
    TestResult(TestResult) = "test_result",
    Finding(Finding) = "finding",
    Effect(Effect) = "effect",
    RegistryValue(RegistryValue) = "registry_value",
    LogState(LogState) = "log_state",
    Value(Evaluation) = "value",
    Group(Group) = "group",
    Summary(FieldSummary) = "summary",
    FieldInfo(FieldInfo) = "field_info",
    CimObject(CimObject) = "cim_object",
    BlameLine(BlameLine) = "blame_line",
    Hover(Hover) = "hover",
    CodeAction(CodeAction) = "code_action",
    Language(Language) = "language",
    RenameEdit(RenameEdit) = "rename_edit",
    ProfileEntry(ProfileEntry) = "profile_entry",
    PingResult(PingResult) = "ping_result",
    DnsRecord(DnsRecord) = "dns_record",
    NetworkInterface(NetworkInterface) = "network_interface",
    ProgramLocation(ProgramLocation) = "program_location",
    ProgramCategory(ProgramCategory) = "program_category",
    ScheduleRun(ScheduleRun) = "schedule_run",
    Analysis(Analysis) = "analysis",
    AnalyzeTool(AnalyzeTool) = "analyze_tool",
    GitTag(GitTag) = "git_tag",
    GitWorktree(GitWorktree) = "git_worktree",
    GitStash(GitStash) = "git_stash",
    GitCheckpoint(GitCheckpoint) = "git_checkpoint",
    GitRefUpdate(GitRefUpdate) = "git_ref_update",
    GitConflict(GitConflict) = "git_conflict",
    GitEffect(GitEffect) = "git_effect",
    GitTrashEntry(GitTrashEntry) = "git_trash_entry",
    CheckRun(CheckRun) = "check_run",
    CheckStep(CheckStep) = "check_step",
    ServeRequest(ServeRequest) = "serve_request",
    ServeMessage(ServeMessage) = "serve_message",
    ServeListen(ServeListen) = "serve_listen",
    Sandbox(Sandbox) = "sandbox",
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
