// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::record::command_records
// Responsibility:   Records of the results of the commands
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

record_struct! {
    /// File system entry: file, directory, link or another object.
    ///
    /// For an entry that does not exist (`exists: false` in the result of
    /// `info`), only the path and name fields and `exists` are present: a
    /// missing entry has no type, size or time, and its name is no evidence
    /// of a stem or an extension.
    Entry (Entry) {
        /// Absolute path in canonical form.
        path: Path,
        /// Native bytes of the path; present only when the path is not valid
        /// Unicode, in which case `path` shows the invalid bytes as U+FFFD.
        raw_path: Option<Bytes>,
        /// Last component of the path, in NFC.
        name: String,
        /// Name without the last extension.
        stem: Option<String>,
        /// Last extension, without the leading period.
        extension: Option<String>,
        /// Parent directory.
        parent: Option<Path>,
        /// Native bytes of the parent directory; present only when it is not
        /// valid Unicode.
        raw_parent: Option<Bytes>,
        /// Type of the entry; absent for an entry that does not exist.
        kind as "type": Option<EntryType>,
        /// Whether the entry exists; set in the result of `info`.
        exists: Option<bool>,
        /// Size in bytes; for directories as reported by the system; absent
        /// for an entry that does not exist.
        size: Option<Size>,
        /// Time of the last modification; absent for an entry that does not
        /// exist.
        modified: Option<Instant>,
        /// Time of creation.
        created: Option<Instant>,
        /// Time of the last access.
        accessed: Option<Instant>,
        /// Permission bits in octal, for example `0644`.
        mode: Option<String>,
        /// Owning account: name and identifier.
        owner: Option<String>,
        /// Owning group.
        group: Option<String>,
        /// Access control entries.
        acl: Option<Vec<String>>,
        /// Read-only.
        readonly: Option<bool>,
        /// Hidden.
        hidden: Option<bool>,
        /// Target of a link.
        link_target: Option<Path>,
        /// Native bytes of the target of a link; present only when it is not
        /// valid Unicode.
        raw_link_target: Option<Bytes>,
        /// Kind of a link.
        link_type: Option<LinkType>,
        /// Major device number of a device node.
        major: Option<u64>,
        /// Minor device number of a device node.
        minor: Option<u64>,
        /// Number of hard links.
        links: Option<u64>,
        /// Mount point of the volume.
        volume: Option<Path>,
        /// File identifier on the volume.
        file_id: Option<String>,
        /// Programming or markup language.
        language: Option<String>,
        /// Media type.
        mime: Option<String>,
        /// Binary content.
        binary: Option<bool>,
        /// Detected encoding of a text file.
        encoding: Option<String>,
        /// Line endings of a text file.
        line_ending: Option<LineEnding>,
        /// Whether the text starts with a byte order mark.
        bom: Option<bool>,
        /// Number of lines.
        lines: Option<u64>,
        /// Content hash, for example `sha256:…`.
        hash: Option<String>,
        /// Entity tag of the content at the time of reading.
        etag: Option<String>,
        /// Name as bytes when it is not valid Unicode or differs from the
        /// NFC form.
        raw_name: Option<Bytes>,
        /// Path after resolving links.
        real_path: Option<Path>,
        /// Actual spelling on a volume that ignores case.
        case_alias: Option<String>,
        /// Portability problems of the name, for example
        /// `windows_reserved_name`.
        portability: Option<Vec<String>>,
        /// Depth below the root of the listing.
        depth: Option<u64>,
        /// Path relative to the root of the listing.
        relative: Option<String>,
        /// Native bytes of the relative path, with `/` separators; present
        /// only when it is not valid Unicode.
        raw_relative: Option<Bytes>,
        /// Total size of a directory tree.
        total_size: Option<Size>,
        /// Number of files in a directory tree.
        file_count: Option<u64>,
        /// Similarity rank of a fuzzy search.
        rank: Option<f64>,
        /// Number of matches in the file.
        match_count: Option<u64>,
        /// Extended attributes.
        xattrs: Option<IndexMap<String, String>>,
        /// Alternate data streams.
        streams: Option<Vec<String>>,
        /// File flags such as `immutable`.
        flags: Option<Vec<String>>,
        /// Details requested with `details:`, by kind.
        details: Option<IndexMap<String, Value>>,
        /// Error that kept the entry from being read completely.
        error: Option<String>,
    }
}

record_struct! {
    /// Text content of a file, decoded to UTF-8.
    Content (Content) {
        /// File.
        path: Path,
        /// Native bytes of the path; present only when it is not valid
        /// Unicode.
        raw_path: Option<Bytes>,
        /// Text, possibly limited to a range.
        text: String,
        /// Number of lines in `text`.
        lines: u64,
        /// Size of the file in bytes.
        size: Size,
        /// Entity tag of the content.
        etag: String,
        /// Encoding of the file.
        encoding: String,
        /// Whether the file starts with a byte order mark.
        bom: bool,
        /// Line endings of the file.
        line_ending: LineEnding,
        /// Range of lines in `text`.
        range: Option<Range>,
        /// Ranges of lines when several were requested.
        ranges: Option<Vec<Range>>,
        /// Total number of lines of the file.
        total_lines: Option<u64>,
        /// The file did not change since the given entity tag.
        unchanged: Option<bool>,
        /// The text was cut at a limit.
        truncated: Option<bool>,
        /// Binary content.
        binary: Option<bool>,
        /// Image content.
        image: Option<ContentImage>,
        /// Page of a document, from 1.
        page: Option<u64>,
        /// Number of pages of the document.
        pages_total: Option<u64>,
        /// Cells of a notebook.
        cells: Option<Vec<Cell>>,
        /// Symbols of the outline view.
        symbols: Option<Vec<Symbol>>,
        /// The content given with `since:` was not available.
        since_missing: Option<bool>,
        /// Difference against the content given with `since:`.
        diff: Option<Vec<Hunk>>,
        /// Compressed file the text was read from.
        decompressed_from: Option<Path>,
        /// View used, for example `outline`.
        view: Option<String>,
        /// Full identifier of the repository revision the content was read
        /// from.
        revision: Option<String>,
    }
}

record_struct! {
    /// One line of a file.
    Line (Line) {
        /// File.
        path: Path,
        /// Native bytes of the path; present only when it is not valid
        /// Unicode.
        raw_path: Option<Bytes>,
        /// Line number, from 1.
        no: u64,
        /// Text without the line ending.
        text: String,
        /// Line ending.
        line_ending: LineEnding,
        /// Entity tag of the file.
        etag: String,
        /// Byte offset of the line from the start of the file.
        start: Option<u64>,
        /// Byte offset after the line, without the line ending.
        end: Option<u64>,
        /// Index of the requested range the line belongs to.
        range_index: Option<u64>,
        /// Encoding of the file.
        encoding: Option<String>,
    }
}

record_struct! {
    /// Match of a search.
    ///
    /// `start` and `end` are byte offsets from the start of the file;
    /// `column` counts Unicode scalar values from 1.
    Match (Match) {
        /// File.
        path: Path,
        /// Native bytes of the path; present only when it is not valid
        /// Unicode.
        raw_path: Option<Bytes>,
        /// Line number, from 1.
        no: u64,
        /// Column of the match, from 1.
        column: u64,
        /// Byte offset of the match from the start of the file.
        start: u64,
        /// Byte offset after the match.
        end: u64,
        /// Matched text.
        text: String,
        /// Whole line.
        line: String,
        /// Entity tag of the file.
        etag: String,
        /// Capture groups by number; `null` for a group that did not match.
        groups: Option<Vec<Option<String>>>,
        /// Named capture groups.
        named: Option<IndexMap<String, Option<String>>>,
        /// Lines before the match.
        before: Option<Vec<String>>,
        /// Lines after the match.
        after: Option<Vec<String>>,
        /// Number of matches in the file (`output: counts`).
        count: Option<u64>,
        /// Index of the pattern in a list of patterns.
        pattern: Option<u64>,
        /// Enclosing symbol.
        container: Option<MatchContainer>,
        /// Engine that evaluated the pattern.
        regex_engine: Option<RegexEngine>,
        /// Last line of a multi-line match.
        end_line: Option<u64>,
        /// Column after the match on the last line.
        end_column: Option<u64>,
        /// Only counted, not shown in full.
        summarized: Option<bool>,
        /// The further matches of the line, in order, when it holds more than
        /// one and a record stands for a line (without `only_matching`);
        /// `replace` replaces them with the first one.
        others: Option<Vec<MatchPart>>,
    }
}

record_struct! {
    /// Value at a key path in a structured document.
    Item (Item) {
        /// File.
        path: Path,
        /// Format of the document, for example `json`.
        format: String,
        /// Key path in canonical form.
        key: String,
        /// Value.
        value: Value,
        /// Type of the value in the document.
        value_type: ValueType,
        /// Entity tag of the file.
        etag: String,
        /// Line, from 1.
        line: Option<u64>,
        /// Column, from 1.
        column: Option<u64>,
        /// Last line.
        end_line: Option<u64>,
        /// Byte offset of the value from the start of the file.
        start: Option<u64>,
        /// Byte offset after the value.
        end: Option<u64>,
        /// Comment attached to the value.
        comment: Option<String>,
        /// Index of the document in a file with several documents.
        document: Option<u64>,
        /// Anchor of the value.
        anchor: Option<String>,
        /// Anchor this value is an alias of.
        alias_of: Option<String>,
        /// Tag of the value.
        tag: Option<String>,
    }
}

record_struct! {
    /// Row of a table, a CSV file or a query.
    Row (Row) {
        /// File.
        path: Path,
        /// Row number, from 1.
        no: u64,
        /// Cells by column name.
        cells: IndexMap<String, Value>,
        /// Table or statement the row comes from.
        table: Option<String>,
    }
}

record_struct! {
    /// Node of a syntax tree.
    Node (Node) {
        /// File.
        path: Path,
        /// Language.
        language: String,
        /// Kind of node in the grammar.
        kind: String,
        /// Byte offset from the start of the file.
        start: u64,
        /// Byte offset after the node.
        end: u64,
        /// First line, from 1.
        line: u64,
        /// First column, from 1.
        column: u64,
        /// Last line.
        end_line: u64,
        /// Text of the node.
        text: String,
        /// Entity tag of the file.
        etag: String,
        /// Column after the node on the last line.
        end_column: Option<u64>,
        /// Captured metavariables of the pattern.
        captures: Option<IndexMap<String, String>>,
    }
}

record_struct! {
    /// Symbol of source code.
    Symbol (Symbol) {
        /// Name.
        name: String,
        /// Kind.
        kind: SymbolKind,
        /// File.
        path: Path,
        /// First line, from 1.
        line: u64,
        /// Column, from 1.
        column: u64,
        /// Last line.
        end_line: u64,
        /// Language.
        language: String,
        /// Source of the information.
        source: SymbolSource,
        /// Entity tag of the file.
        etag: String,
        /// Column after the symbol on the last line.
        end_column: Option<u64>,
        /// Enclosing symbol.
        container: Option<String>,
        /// Signature.
        signature: Option<String>,
        /// Text of the definition.
        text: Option<String>,
        /// Exported from its module.
        exported: Option<bool>,
        /// Number of references.
        references: Option<u64>,
    }
}

record_struct! {
    /// Reference to a symbol.
    Reference (Reference) {
        /// Name of the symbol.
        name: String,
        /// File.
        path: Path,
        /// Line, from 1.
        line: u64,
        /// Column, from 1.
        column: u64,
        /// Role.
        role: ReferenceRole,
        /// Source of the information.
        source: SymbolSource,
        /// Entity tag of the file.
        etag: String,
        /// Column after the reference.
        end_column: Option<u64>,
        /// Text of the line.
        text: Option<String>,
        /// Enclosing symbol.
        container: Option<String>,
    }
}

record_struct! {
    /// Diagnostic of a compiler, a linter or a language server.
    Diagnostic (Diagnostic) {
        /// File.
        path: Path,
        /// Line, from 1.
        line: u64,
        /// Column, from 1.
        column: u64,
        /// Severity.
        severity: DiagnosticSeverity,
        /// Message.
        message: String,
        /// Tool or server that reported it.
        source: String,
        /// Code of the diagnostic.
        code: Option<String>,
        /// Last line.
        end_line: Option<u64>,
        /// Column after the fragment on the last line.
        end_column: Option<u64>,
        /// Language.
        language: Option<String>,
        /// Related positions.
        related: Option<Vec<RelatedLocation>>,
    }
}

record_struct! {
    /// Cell of a notebook.
    Cell (Cell) {
        /// Notebook file.
        path: Path,
        /// Position of the cell, from 0.
        index: u64,
        /// Type of the cell.
        cell_type: CellType,
        /// Source of the cell.
        source: String,
        /// Entity tag of the notebook file.
        etag: String,
        /// Identifier of the cell.
        id: Option<String>,
        /// Outputs as stored in the notebook.
        outputs: Option<Vec<Value>>,
        /// Number and kinds of outputs, without their content.
        outputs_summary: Option<String>,
        /// Execution counter.
        execution_count: Option<u64>,
        /// Metadata of the cell.
        metadata: Option<IndexMap<String, Value>>,
    }
}

record_struct! {
    /// Hunk of a unified difference.
    Hunk (Hunk) {
        /// File after the change.
        path: Path,
        /// Native bytes of the path; present only when it is not valid
        /// Unicode.
        raw_path: Option<Bytes>,
        /// First line before, from 1.
        old_start: u64,
        /// Number of lines before.
        old_len: u64,
        /// First line after, from 1.
        new_start: u64,
        /// Number of lines after.
        new_len: u64,
        /// Lines with the prefixes `+`, `-` and space, and the marker line
        /// `\ No newline at end of file`.
        lines: Vec<String>,
        /// Stable identifier, `path#number`.
        id: Option<String>,
        /// Section heading after `@@`.
        header: Option<String>,
        /// File before a rename.
        old_path: Option<Path>,
        /// Native bytes of `old_path`; present only when it is not valid
        /// Unicode.
        raw_old_path: Option<Bytes>,
        /// Status of the file.
        status: Option<HunkStatus>,
        /// Binary content.
        binary: Option<bool>,
        /// Mode before.
        old_mode: Option<String>,
        /// Mode after.
        new_mode: Option<String>,
        /// White space was ignored.
        ignore_whitespace: Option<bool>,
        /// First six hexadecimal digits of the SHA-256 hash of the hunk
        /// lines; part of the identifier `path#number:fingerprint`.
        fingerprint: Option<String>,
        /// The hunk is in the index (staged) rather than in the worktree.
        staged: Option<bool>,
        /// The hunk adds an untracked file.
        untracked: Option<bool>,
        /// Unit of the difference.
        unit: Option<DiffUnit>,
        /// Blocks of lines moved within the difference.
        moved: Option<Vec<MovedBlock>>,
    }
}

/// Line of a hunk that marks a missing line feed at the end of the preceding
/// line, as in a unified difference.
pub const NO_NEWLINE_MARKER: &str = "\\ No newline at end of file";

impl Hunk {
    /// Index of the first line that has neither a valid prefix nor is the
    /// marker [`NO_NEWLINE_MARKER`], if any.
    ///
    /// ```
    /// use nurt_contracts::record::Hunk;
    ///
    /// let hunk = Hunk {
    ///     lines: vec!["+new".to_owned(), "old".to_owned()],
    ///     ..Hunk::default()
    /// };
    /// assert_eq!(hunk.first_invalid_line(), Some(1));
    /// ```
    /// The example shows the use of `first_invalid_line`.
    #[must_use]
    pub fn first_invalid_line(&self) -> Option<usize> {
        self.lines.iter().position(|line| {
            !(line.starts_with('+')
                || line.starts_with('-')
                || line.starts_with(' ')
                || line == NO_NEWLINE_MARKER)
        })
    }
}

record_struct! {
    /// Change of one file within an effect.
    Change (Change) {
        /// File.
        path: Path,
        /// Native bytes of the path; present only when it is not valid
        /// Unicode, in which case `path` shows the invalid bytes as U+FFFD.
        raw_path: Option<Bytes>,
        /// Action.
        action: ChangeAction,
        /// Previous path of a rename.
        from: Option<Path>,
        /// Native bytes of `from`; present only when it is not valid Unicode.
        raw_from: Option<Bytes>,
        /// New path of a move or a copy.
        to: Option<Path>,
        /// Native bytes of `to`; present only when it is not valid Unicode.
        raw_to: Option<Bytes>,
        /// Size before.
        size_before: Option<Size>,
        /// Size after.
        size_after: Option<Size>,
        /// Hash before.
        hash_before: Option<String>,
        /// Hash after.
        hash_after: Option<String>,
        /// Lines added.
        added: Option<u64>,
        /// Lines removed.
        removed: Option<u64>,
        /// Replacements made.
        replacements: Option<u64>,
        /// Rows inserted, updated or deleted by SQL statements.
        rows_changed: Option<u64>,
        /// Logged operations of the session that changed the file; present
        /// only in the result of `session.changes`.
        operations: Option<u64>,
        /// Notes about the change, for example `crlf_preserved`.
        flags: Option<Vec<String>>,
        /// Similarity of a rename in percent.
        similarity: Option<u64>,
        /// Encoding before.
        encoding_before: Option<String>,
        /// Encoding after.
        encoding_after: Option<String>,
        /// Line endings before.
        line_ending_before: Option<LineEnding>,
        /// Line endings after.
        line_ending_after: Option<LineEnding>,
        /// Byte order mark before.
        bom_before: Option<bool>,
        /// Byte order mark after.
        bom_after: Option<bool>,
        /// Target of a created link.
        link_target: Option<Path>,
        /// Native bytes of `link_target`; present only when it is not valid
        /// Unicode.
        raw_link_target: Option<Bytes>,
        /// How the previous content was kept.
        store: Option<String>,
        /// Reason why the change cannot be undone, for example
        /// `no_space_for_copy`.
        irreversible: Option<Irreversible>,
        /// Difference of the content.
        diff: Option<Vec<Hunk>>,
        /// State before a change of the action `state`, for example
        /// `running`.
        before: Option<String>,
        /// State after a change of the action `state`.
        after: Option<String>,
    }
}

impl Change {
    /// Change of a target with no details.
    ///
    /// For targets outside the file system, `path` holds an identifier of the
    /// form `<provider>:<name>` (for example `service:nginx`), the action is
    /// [`ChangeAction::State`] and `before` and `after` hold the states.
    ///
    /// ```
    /// use nurt_contracts::record::{Change, ChangeAction};
    ///
    /// let change = Change::new("/srv/app/a.go", ChangeAction::Modify);
    /// assert_eq!(change.size_after, None);
    /// assert_eq!(
    ///     serde_json::to_value(&change).unwrap(),
    ///     serde_json::json!({"path": "/srv/app/a.go", "action": "modify"})
    /// );
    /// ```
    /// The example shows the use of `new`.
    #[must_use]
    pub fn new(path: impl Into<Path>, action: ChangeAction) -> Self {
        Self {
            path: path.into(),
            action,
            ..Self::default()
        }
    }
}

record_struct! {
    /// Result of a finished run of a program.
    ///
    /// `exit_code` is `-1` when the process ended by a signal or a limit;
    /// `signal` and `killed_by` tell which.
    Exec (Exec) {
        /// Arguments as given.
        command: Vec<String>,
        /// Program after resolution in the search path.
        program: Path,
        /// Working directory.
        cwd: Path,
        /// Process identifier.
        pid: u64,
        /// Exit code.
        exit_code: i64,
        /// Ended by the time limit.
        timed_out: bool,
        /// Ended by the idle limit.
        stalled: bool,
        /// Start time.
        started: Instant,
        /// Time taken.
        elapsed: Duration,
        /// Standard output after filters.
        stdout: String,
        /// Standard error after filters.
        stderr: String,
        /// Bytes of standard output.
        stdout_bytes: u64,
        /// Bytes of standard error.
        stderr_bytes: u64,
        /// Lines of standard output.
        stdout_lines: u64,
        /// Lines of standard error.
        stderr_lines: u64,
        /// Encoding the output was decoded from, for example `utf-8`.
        decoded_as: String,
        /// Files changed by the run.
        changes: Vec<Change>,
        /// How changes were detected.
        tracking: Tracking,
        /// Directories watched for changes.
        watch: Vec<Path>,
        /// What the list of changes holds; absent when changes are not
        /// detected.
        changes_scope: Option<ChangesScope>,
        /// Number of changes left out of the list because the log holds
        /// them as operations of other sessions made while the program ran.
        other_sessions: Option<u64>,
        /// How the program was started.
        launcher: Option<Launcher>,
        /// Signal that ended the process.
        signal: Option<Signal>,
        /// Number of that signal.
        signal_number: Option<i64>,
        /// Who ended the process.
        killed_by: Option<KilledBy>,
        /// Resource limit reached.
        limit_hit: Option<LimitHit>,
        /// End time.
        finished: Option<Instant>,
        /// Processor time of the process group.
        cpu_time: Option<Duration>,
        /// Peak memory of the process group.
        max_rss: Option<Size>,
        /// What was shown of the output.
        shown: Option<ExecShown>,
        /// File with the merged output.
        output_file: Option<Path>,
        /// File with standard output.
        stdout_file: Option<Path>,
        /// File with standard error.
        stderr_file: Option<Path>,
        /// Cursor for reading further output.
        output_cursor: Option<String>,
        /// Hash of the complete output.
        output_sha256: Option<String>,
        /// Lines matched by `summary:`.
        summary_lines: Option<Vec<String>>,
        /// Last progress.
        progress: Option<Progress>,
        /// Previous content kept before the run.
        preimage: Option<Preimage>,
        /// Number of files kept.
        preimage_entries: Option<u64>,
        /// Bytes kept.
        preimage_bytes: Option<Size>,
        /// Number of the trash entry that holds the changes of the run, when
        /// the run recorded them in an entry of its own; `undo` with this
        /// number reverts them.
        op: Option<u64>,
        /// Effects outside the file system recognised in the arguments.
        external_effect: Option<Vec<String>>,
        /// Batches of a run over a record stream.
        batches: Option<Vec<Batch>>,
        /// Number of failed batches.
        failed_batches: Option<u64>,
        /// Names of the environment variables set explicitly.
        env_keys: Option<Vec<String>>,
        /// Job identifier when the run continued in the background.
        job: Option<String>,
        /// Errors and warnings of a recognised tool.
        diagnostics: Option<ExecDiagnostics>,
        /// One line about a successful run: exit code, time, lines and bytes.
        digest: Option<String>,
        /// Number of attempts, when `retry` allowed more than one.
        attempts: Option<u64>,
        /// Cause of each repeated attempt, in order: the name of the matched
        /// rule of `nurt-transient-rules/1`, or `exit N` for `retry_codes`.
        retried: Option<Vec<String>>,
        /// Job this run repeats, for a run started by `retry`.
        retry_of: Option<String>,
        /// Stages of a pipeline started by `pipe`, in order.
        stages: Option<Vec<PipeStage>>,
        /// Status of every stage of a pipeline as a shell reports it in
        /// `PIPESTATUS`, in stage order.
        pipe_status: Option<Vec<i64>>,
    }
}

record_struct! {
    /// Background job.
    Job (Job) {
        /// Identifier, for example `j7`.
        id: String,
        /// Arguments.
        command: Vec<String>,
        /// Working directory.
        cwd: Path,
        /// Process identifier.
        pid: u64,
        /// State.
        state: JobState,
        /// Start time.
        started: Instant,
        /// Time since the start or until the end.
        elapsed: Duration,
        /// Label.
        label: Option<String>,
        /// Description.
        description: Option<String>,
        /// Program after resolution.
        program: Option<Path>,
        /// Exit code after the end.
        exit_code: Option<i64>,
        /// Signal that ended the process.
        signal: Option<Signal>,
        /// Who ended the process.
        killed_by: Option<KilledBy>,
        /// End time.
        finished: Option<Instant>,
        /// Last progress.
        progress: Option<Progress>,
        /// Progress of a running verification job as one line with its times,
        /// for example `running · 41/118 tests · elapsed 12s · est. 30s`;
        /// absent for other jobs and after the end.
        progress_line: Option<String>,
        /// Standard output, when requested.
        stdout: Option<String>,
        /// Standard error, when requested.
        stderr: Option<String>,
        /// Bytes of standard output.
        stdout_bytes: Option<u64>,
        /// Bytes of standard error.
        stderr_bytes: Option<u64>,
        /// Lines of standard output.
        stdout_lines: Option<u64>,
        /// Lines of standard error.
        stderr_lines: Option<u64>,
        /// File with the merged output.
        output_file: Option<Path>,
        /// File with standard output.
        stdout_file: Option<Path>,
        /// File with standard error.
        stderr_file: Option<Path>,
        /// Cursor for reading further output.
        output_cursor: Option<String>,
        /// Job this one repeats.
        retry_of: Option<String>,
        /// Number of the log operation of the job.
        op: Option<u64>,
        /// Files changed, after the end.
        changes: Option<Vec<Change>>,
        /// Session that started the job.
        session: Option<String>,
        /// Total time suspended.
        suspended_total: Option<Duration>,
        /// Errors and warnings of a recognised tool, after the end.
        diagnostics: Option<ExecDiagnostics>,
        /// One line about a successful run: exit code, time, lines and bytes.
        digest: Option<String>,
        /// Number of attempts, when `retry` allowed more than one.
        attempts: Option<u64>,
        /// Cause of each repeated attempt, in order.
        retried: Option<Vec<String>>,
    }
}

record_struct! {
    /// Process of the operating system.
    Process (Process) {
        /// Process identifier.
        pid: u64,
        /// Parent process identifier.
        parent_pid: u64,
        /// Name.
        name: String,
        /// Arguments.
        command: Vec<String>,
        /// Account name.
        user: String,
        /// Resident memory.
        memory: Size,
        /// Start time.
        started: Instant,
        /// State.
        state: ProcessState,
        /// Executable file.
        executable: Option<Path>,
        /// Account identifier: UID or SID.
        uid: Option<String>,
        /// Processor use in percent of one core.
        cpu: Option<f64>,
        /// Number of threads.
        threads: Option<u64>,
        /// Working directory.
        cwd: Option<Path>,
        /// Child processes.
        children: Option<Vec<u64>>,
        /// Depth in the process tree.
        depth: Option<u64>,
        /// Raw attributes of the system, outside the stability guarantee.
        os_raw: Option<IndexMap<String, Value>>,
    }
}

record_struct! {
    /// Network port.
    Port (Port) {
        /// Protocol.
        protocol: Protocol,
        /// Local address and port, `address:port`.
        local: String,
        /// Local address.
        address: String,
        /// Local port.
        port: u64,
        /// State.
        state: PortState,
        /// Remote address and port.
        remote: Option<String>,
        /// Remote address.
        remote_address: Option<String>,
        /// Remote port.
        remote_port: Option<u64>,
        /// Owning process.
        pid: Option<u64>,
        /// Name of the owning process.
        process: Option<String>,
        /// Address family.
        family: Option<AddressFamily>,
    }
}

record_struct! {
    /// Mounted disk.
    Disk (Disk) {
        /// Mount point.
        mount: Path,
        /// Device.
        device: String,
        /// File system.
        filesystem: String,
        /// Total size.
        total: Size,
        /// Free size available to the account.
        free: Size,
        /// Used size.
        used: Size,
        /// Type.
        kind as "type": DiskType,
        /// Names differ by case.
        case_sensitive: bool,
        /// Mounted read-only.
        readonly: bool,
        /// Label.
        label: Option<String>,
        /// Total number of inodes.
        inodes_total: Option<u64>,
        /// Free inodes.
        inodes_free: Option<u64>,
        /// Mount options.
        options: Option<Vec<String>>,
        /// Raw attributes of the system, outside the stability guarantee.
        os_raw: Option<IndexMap<String, Value>>,
    }
}

record_struct! {
    /// Description of the device.
    HostInfo (Host) {
        /// Operating system.
        os: OsKind,
        /// Version of the operating system.
        os_version: String,
        /// Processor architecture, for example `x86_64`.
        architecture: String,
        /// Logical processors.
        cpus: u64,
        /// Total memory.
        memory_total: Size,
        /// Host name.
        hostname: String,
        /// Current account.
        user: String,
        /// Home directory.
        home: Path,
        /// Directory for temporary files.
        temp: Path,
        /// Local time zone.
        timezone: String,
        /// Path style: `posix` or `windows`.
        path_style: String,
        /// Version of this implementation.
        nurt_version: String,
        /// Features available, for example `reflink` and `log`.
        features: Vec<String>,
        /// Kernel version.
        kernel: Option<String>,
        /// Free memory.
        memory_free: Option<Size>,
        /// Account identifier.
        uid: Option<String>,
        /// Groups of the account.
        groups: Option<Vec<String>>,
        /// Locale.
        locale: Option<String>,
        /// Time since boot.
        uptime: Option<Duration>,
        /// Boot time.
        boot_time: Option<Instant>,
        /// Programs found in the search path.
        programs: Option<Vec<ProgramLocation>>,
        /// Virtualisation, when detected.
        virtualization: Option<String>,
        /// State of the background service of the instance.
        service: Option<ServiceAvailability>,
    }
}

record_struct! {
    /// Environment variable; the value is never masked.
    EnvironmentVariable (EnvironmentVariable) {
        /// Name.
        name: String,
        /// Value.
        value: String,
        /// Scope.
        scope: EnvironmentScope,
    }
}

record_struct! {
    /// Service of the operating system.
    Service (Service) {
        /// Name.
        name: String,
        /// State.
        state: ServiceState,
        /// Start type.
        start_type: StartType,
        /// Service manager.
        manager: ServiceManager,
        /// Display name.
        display_name: Option<String>,
        /// Raw state reported by the manager.
        state_raw: Option<String>,
        /// Main process.
        pid: Option<u64>,
        /// Description.
        description: Option<String>,
        /// Scope.
        scope: Option<ServiceScope>,
        /// Unit file, property list or program of the service.
        path: Option<Path>,
        /// Account the service runs as.
        account: Option<String>,
        /// Raw attributes of the system, outside the stability guarantee.
        os_raw: Option<IndexMap<String, Value>>,
    }
}

record_struct! {
    /// Installed or available package.
    Package (Package) {
        /// Name.
        name: String,
        /// Installed or offered version.
        version: String,
        /// Package manager.
        manager: PackageManager,
        /// Installed.
        installed: bool,
        /// Newer version available.
        available_version: Option<String>,
        /// Description.
        description: Option<String>,
        /// Architecture.
        architecture: Option<String>,
        /// Installed size.
        size: Option<Size>,
        /// Repository.
        source: Option<String>,
        /// Number of files.
        files_count: Option<u64>,
    }
}

object_struct! {
    /// Choice of the packages whose tests a run executed.
    TestSelection {
        /// `affected` when only the tests of the affected packages ran, `all`
        /// when the tests of every package ran.
        mode: String,
        /// Packages whose tests ran; empty for the mode `all`.
        packages: Vec<String>,
        /// Number of packages of the workspace whose tests did not run.
        skipped_packages: u64,
        /// Why all the tests ran, for the mode `all`: `framework_unsupported`,
        /// `not_a_repository`, `outside_package:<path>`, `metadata_failed` or
        /// `no_changes`.
        reason: Option<String>,
    }
}

object_struct! {
    /// Failure cause shared by the tests of a run.
    TestCause {
        /// First line of the message of the first test with the cause.
        cause: String,
        /// Number of tests with the cause; numbers, paths and addresses of the
        /// messages are ignored.
        count: u64,
        /// Identifier of the first test with the cause.
        example: String,
    }
}

record_struct! {
    /// User or group account.
    Account (Account) {
        /// Name.
        name: String,
        /// Kind.
        kind: AccountKind,
        /// Identifier: UID, GID or SID.
        id: String,
        /// Home directory.
        home: Option<Path>,
        /// Login shell.
        shell: Option<Path>,
        /// Groups of a user or members of a group.
        groups: Option<Vec<String>>,
        /// Disabled.
        disabled: Option<bool>,
        /// Full name.
        full_name: Option<String>,
        /// System account.
        system: Option<bool>,
        /// Last login.
        last_login: Option<Instant>,
        /// Raw attributes of the system, outside the stability guarantee.
        os_raw: Option<IndexMap<String, Value>>,
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
