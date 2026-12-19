// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::record::change_records
// Responsibility:   Records of the changes, the hunks and the effect reports
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

record_struct! {
    /// Event of a system log.
    LogEvent (LogEvent) {
        /// Time.
        time: Instant,
        /// Program, provider or subsystem that logged the event.
        source: String,
        /// Level.
        level: LogLevel,
        /// Message.
        message: String,
        /// Event identifier.
        id: Option<String>,
        /// Host name.
        host: Option<String>,
        /// Unit, channel or category.
        unit: Option<String>,
        /// Process identifier.
        pid: Option<u64>,
        /// Boot identifier.
        boot_id: Option<String>,
        /// Position for paging and resuming.
        cursor: Option<String>,
        /// Other fields.
        fields: Option<IndexMap<String, String>>,
    }
}

record_struct! {
    /// Commit of a repository.
    Commit (Commit) {
        /// Full object identifier.
        id: String,
        /// Abbreviated identifier.
        short_id: String,
        /// Author name.
        author: String,
        /// Author time.
        time: Instant,
        /// Complete message.
        message: String,
        /// First line of the message.
        subject: String,
        /// Parent identifiers.
        parents: Vec<String>,
        /// Author e-mail.
        author_email: Option<String>,
        /// Committer name.
        committer: Option<String>,
        /// Committer e-mail.
        committer_email: Option<String>,
        /// Commit time.
        commit_time: Option<Instant>,
        /// Names of references that point to the commit.
        refs: Option<Vec<String>>,
        /// Signature.
        signature: Option<CommitSignature>,
        /// Change statistics.
        stats: Option<CommitStats>,
        /// Trailers of the message.
        trailers: Option<IndexMap<String, String>>,
        /// Tree identifier.
        tree: Option<String>,
        /// Files changed.
        files: Option<Vec<CommitFile>>,
        /// Branch that received the commit, in the result of `git.commit`.
        branch: Option<String>,
    }
}

record_struct! {
    /// Status of a path in a repository.
    GitStatus (GitStatus) {
        /// Path in the repository.
        path: String,
        /// Bytes of `path`; present only when it is not valid Unicode.
        raw_path: Option<Bytes>,
        /// State in the index.
        index: GitFileState,
        /// State in the working tree.
        worktree: GitFileState,
        /// Kind of entry.
        kind: GitStatusKind,
        /// Root of the repository.
        repo: Path,
        /// Path before a rename.
        renamed_from: Option<String>,
        /// Bytes of `renamed_from`; present only when it is not valid Unicode.
        raw_renamed_from: Option<Bytes>,
        /// Kind of conflict.
        conflict: Option<GitConflictKind>,
        /// Status of a submodule.
        submodule: Option<Submodule>,
        /// Mode before.
        mode_before: Option<String>,
        /// Mode after.
        mode_after: Option<String>,
        /// Lines added.
        added: Option<u64>,
        /// Lines removed.
        removed: Option<u64>,
        /// Similarity of a rename in percent.
        similarity: Option<u64>,
    }
}

record_struct! {
    /// Branch of a repository.
    Branch (Branch) {
        /// Name.
        name: String,
        /// Checked out in this working tree.
        current: bool,
        /// Commit identifier.
        commit: String,
        /// Remote-tracking branch.
        remote: bool,
        /// Upstream branch.
        upstream: Option<String>,
        /// Commits ahead of the upstream.
        ahead: Option<u64>,
        /// Commits behind the upstream.
        behind: Option<u64>,
        /// The upstream no longer exists.
        upstream_gone: Option<bool>,
        /// Working tree where the branch is checked out.
        worktree: Option<Path>,
        /// Subject of the last commit.
        subject: Option<String>,
        /// Time of the last commit.
        time: Option<Instant>,
    }
}

record_struct! {
    /// Scheduled task.
    Schedule (Schedule) {
        /// Identifier, for example `s3`.
        id: String,
        /// Trigger.
        trigger: Trigger,
        /// Next run.
        next_run: Instant,
        /// The task runs.
        active: bool,
        /// Action: the canonical program text.
        action: String,
        /// Label.
        label: Option<String>,
        /// Last run.
        last_run: Option<Instant>,
        /// Outcome of the last run.
        last_result: Option<ScheduleRunState>,
        /// State.
        state: Option<ScheduleState>,
        /// Runs so far.
        runs: Option<u64>,
        /// Maximum number of runs.
        max_runs: Option<u64>,
        /// Expiry time.
        expires: Option<Instant>,
        /// Handling of runs missed while the service was not running.
        on_missed: Option<String>,
        /// Tolerance for a late start.
        misfire: Option<Duration>,
        /// Handling of a run that starts while the previous one runs.
        overlap: Option<String>,
        /// Time limit of a run.
        timeout: Option<Duration>,
        /// Creation time.
        created: Option<Instant>,
        /// Session that created the task.
        session: Option<String>,
        /// Kind of action, for example `pipeline`.
        action_kind: Option<String>,
        /// Why the task is not active, for example `service_not_running`.
        reason: Option<String>,
    }
}

object_struct! {
    /// Item of a log entry: one target of the operation.
    OperationItem {
        /// Target of the item.
        path: Path,
        /// Native bytes of the target; present only when it is not valid
        /// Unicode.
        raw_path: Option<Bytes>,
        /// Action on the target, the name of the log target action, for
        /// example `create`, `modify` or `rename`.
        action: String,
        /// Preserve mode of the previous content, for example `clone` or
        /// `none`.
        mode: String,
        /// Hash of the content before the operation; absent when there was
        /// none.
        before_hash: Option<String>,
        /// Hash of the content after the operation; absent when there is
        /// none.
        after_hash: Option<String>,
        /// The item has been undone.
        undone: bool,
        /// The preserved previous content of the item has been released.
        released: bool,
    }
}

record_struct! {
    /// Entry of the operation log.
    ///
    /// The record shows the time at which the age limit expires an available
    /// operation and the reason why an expired operation expired. Every other
    /// quantity of the retention state is shown only by `log.status`.
    Operation (Operation) {
        /// Operation number, one sequence per account, from 1.
        id: u64,
        /// Commit time.
        time: Instant,
        /// Command as named in the catalog, for example `replace` or
        /// `git.stash`.
        kind: String,
        /// Changing action of a command with several actions, for example
        /// `push`.
        action: Option<String>,
        /// One-line summary of the effect.
        summary: String,
        /// State.
        state: OperationState,
        /// Number of items.
        files: u64,
        /// Logical bytes changed.
        bytes: Size,
        /// Effects that cannot be undone; empty when everything can.
        irreversible: Vec<IrreversibleEntry>,
        /// Several targets in one operation.
        bulk: bool,
        /// Session of the call.
        session: Option<String>,
        /// Operations this one undid; empty for other operations.
        undo_of: Vec<u64>,
        /// Undo operation this one redid.
        redo_of: Option<u64>,
        /// Scope of an undo operation.
        undo_scope: Option<UndoScope>,
        /// Hash of the canonical bound program, `sha256:` and 64 hexadecimal
        /// digits.
        ast_hash: String,
        /// Hash of the manifest of the entry.
        manifest_sha256: String,
        /// Hash of the manifest of the previous entry of the account;
        /// absent for the first entry.
        chain: Option<String>,
        /// Protected from expiry by steps, age and size, but not from the need
        /// for space.
        pinned: bool,
        /// Earliest time at which the age limit (`nurt-trash.max_age`) expires
        /// the operation, so that `undo` stops working; absent for an
        /// operation that is not available, for a pinned one and when the age
        /// is unlimited. The step limit, the size budget and the need for
        /// space can expire it earlier. An entry of a session that has not
        /// ended does not expire before the session ends
        /// (`nurt-log.session_idle` after its newest entry): the field then
        /// holds the later of the two times.
        expires: Option<Instant>,
        /// Why an expired operation expired: `ops` (step limit), `time` (age
        /// limit), `size` (size budget), `space` (free space for other
        /// programs) or `purge` (`trash.purge`); absent for other operations.
        expired_by: Option<String>,
        /// Items of the entry; present only when details are requested, and
        /// empty for an expired entry.
        items: Option<Vec<OperationItem>>,
    }
}

record_struct! {
    /// Response that an HTTP request received.
    HttpResponse (Response) {
        /// Requested URL.
        url: String,
        /// Status code.
        status: u64,
        /// Headers by lower-case name; repeated headers joined, `set-cookie`
        /// as a list.
        headers: IndexMap<String, Value>,
        /// Body decoded to text.
        body: String,
        /// Bytes received.
        bytes: Size,
        /// Time taken.
        elapsed: Duration,
        /// URL after redirects.
        final_url: String,
        /// File the body was saved to.
        saved: Option<Path>,
        /// Media type.
        content_type: Option<String>,
        /// Character set.
        charset: Option<String>,
        /// The body was cut.
        truncated: Option<bool>,
        /// Offset of the body in characters.
        offset: Option<u64>,
        /// Total characters of the body.
        total_chars: Option<u64>,
        /// URLs of the redirects.
        redirects: Option<Vec<String>>,
        /// Served from the cache.
        from_cache: Option<bool>,
        /// Not changed since the given time or tag.
        unchanged: Option<bool>,
        /// Entity tag of the response.
        etag: Option<String>,
        /// Last modification reported.
        last_modified: Option<Instant>,
        /// Address of the remote host.
        remote_address: Option<String>,
    }
}

record_struct! {
    /// Volume as seen by the trash.
    Volume (Volume) {
        /// Mount point.
        mount: Path,
        /// File system.
        filesystem: String,
        /// Total size.
        total: Size,
        /// Free size.
        free: Size,
        /// Free size if the log held nothing.
        free_without_trash: Size,
        /// Size the log can release.
        reclaimable: Size,
        /// Reserve kept free.
        reserve: Size,
        /// Soft threshold of free space.
        soft: Size,
        /// Bytes held by the trash, the entries that are being released
        /// included.
        trash_bytes: Size,
        /// The part of `trash_bytes` that belongs to the entries that are
        /// being released.
        bytes_expiring: Option<Size>,
        /// The log is active on the volume.
        trash: bool,
        /// Why the log is not active.
        trash_reason: Option<String>,
    }
}

record_struct! {
    /// Description of a program.
    ProgramCard (ProgramCard) {
        /// Name.
        name: String,
        /// One sentence.
        summary: String,
        /// Main source.
        source: ProgramSource,
        /// Installed.
        installed: bool,
        /// Instructions are not required before use.
        guide_optional: bool,
        /// Sources the card was assembled from.
        sources: Vec<String>,
        /// Category.
        category: Option<String>,
        /// Subcategory.
        subcategory: Option<String>,
        /// Path.
        path: Option<Path>,
        /// Version.
        version: Option<String>,
        /// Description.
        description: Option<String>,
        /// Instructions of use.
        guide: Option<String>,
        /// Name of instructions shared by several programs.
        guide_shared: Option<String>,
        /// Package.
        package: Option<String>,
        /// Home page.
        homepage: Option<String>,
        /// Licence.
        license: Option<String>,
        /// Other names that resolve to the program.
        aliases: Option<Vec<String>>,
        /// Time of the last verification.
        verified: Option<Instant>,
        /// Tags.
        tags: Option<Vec<String>>,
        /// Operating systems.
        platforms: Option<Vec<String>>,
        /// Relevance in a search.
        score: Option<f64>,
        /// Kind of the card.
        kind: Option<ProgramKind>,
        /// Origin of the category.
        category_source: Option<ProgramCategorySource>,
        /// The program has instructions of use.
        has_guide: Option<bool>,
        /// Instructions must be read before use.
        guide_required: Option<bool>,
        /// Name of the instructions of use.
        guide_name: Option<String>,
        /// Programs that share the instructions of use.
        guide_shared_with: Option<Vec<String>>,
        /// Overview of the program.
        overview: Option<String>,
        /// Other paths of the program in the search path.
        alternatives: Option<Vec<String>>,
        /// Path of the entry in the program catalog.
        catalog_path: Option<String>,
        /// Package manager of the package.
        manager: Option<String>,
        /// Identifier of the application.
        app_id: Option<String>,
        /// Language of the summary.
        language: Option<String>,
        /// Query of a search that found the card.
        query: Option<String>,
        /// Program to use instead of the one asked for.
        instead: Option<String>,
        /// Entity tag of the description.
        etag: Option<String>,
        /// Name as requested, when it differs from the name of the card.
        requested: Option<String>,
        /// How the requested name relates to the card.
        alias_kind: Option<ProgramAliasKind>,
        /// The description is unchanged since the entity tag that was given.
        unchanged: Option<bool>,
        /// Headings of the sections of the instructions.
        guide_sections: Option<Vec<String>>,
        /// Files of the instructions.
        guide_files: Option<Vec<String>>,
        /// Entity tag of the instructions.
        guide_etag: Option<String>,
        /// Situations the program is meant for.
        when_to_use: Option<Vec<String>>,
        /// Tasks the program is not meant for.
        not_for: Option<Vec<ProgramNotFor>>,
        /// Example of use.
        example: Option<String>,
        /// Pitfalls of use.
        pitfalls: Option<String>,
        /// Line of the manual page.
        man: Option<String>,
        /// Help text of the program.
        help: Option<String>,
        /// Outcome of reading the help text.
        help_status: Option<ProgramHelpStatus>,
        /// Command line that was run to read the help text.
        executed: Option<Vec<String>>,
    }
}

object_struct! {
    /// Task a program is not meant for.
    ProgramNotFor {
        /// Task.
        task: String,
        /// Program to use instead.
        instead as "use": Option<String>,
    }
}

record_struct! {
    /// Member of an archive.
    ArchiveEntry (ArchiveEntry) {
        /// Archive file.
        archive: Path,
        /// Last component of the member path.
        name: String,
        /// Size after extraction.
        size: Size,
        /// Type.
        kind as "type": EntryType,
        /// Full path inside the archive.
        path: Option<String>,
        /// Size in the archive.
        packed: Option<Size>,
        /// Modification time.
        modified: Option<Instant>,
        /// Permission bits in octal.
        mode: Option<String>,
        /// Target of a link.
        link_target: Option<String>,
        /// Compression method.
        compression: Option<String>,
        /// Encrypted.
        encrypted: Option<bool>,
        /// CRC-32 checksum.
        crc32: Option<String>,
        /// Format of the archive.
        format: Option<String>,
    }
}

record_struct! {
    /// Test run.
    TestRun (TestRun) {
        /// Identifier, for example `run-3`.
        id: String,
        /// Framework.
        framework: TestFramework,
        /// Outcome.
        status: TestRunStatus,
        /// Tests passed.
        passed: u64,
        /// Tests failed.
        failed: u64,
        /// Tests skipped.
        skipped: u64,
        /// Tests that could not run.
        errors: u64,
        /// Time taken.
        duration: Duration,
        /// Arguments of the command.
        command: Vec<String>,
        /// Start time.
        started: Instant,
        /// Working directory.
        cwd: Path,
        /// Version of the framework.
        framework_version: Option<String>,
        /// Tests marked as not yet written.
        todo: Option<u64>,
        /// Tests that passed only on retry.
        flaky: Option<u64>,
        /// Fingerprint of the state of the code.
        fingerprint: Option<String>,
        /// Selected targets.
        targets: Option<Vec<String>>,
        /// Name filter.
        filter: Option<String>,
        /// Exit code of the framework.
        exit_code: Option<i64>,
        /// File with the complete output.
        output_file: Option<Path>,
        /// Run this one repeats.
        retry_of: Option<String>,
        /// Log operation of the run.
        op: Option<u64>,
        /// Code coverage.
        coverage: Option<Coverage>,
        /// Earlier run the results were compared with.
        baseline: Option<String>,
        /// Tests that passed in the baseline and fail now.
        regressions: Option<Vec<String>>,
        /// Tests that failed in the baseline and pass now.
        fixed: Option<Vec<String>>,
        /// The slowest tests, each as `id: <time>ms`.
        slowest: Option<Vec<String>>,
        /// Causes of the failed tests and errors, with their counts, at most
        /// 20; only when more tests failed than the command shows in detail.
        causes: Option<Vec<TestCause>>,
        /// Number of causes left out of `causes`.
        causes_more: Option<u64>,
        /// Packages whose tests the run executed, when `affected` chose them
        /// or asked to.
        selection: Option<TestSelection>,
        /// Earlier run whose result answers this call, when `cache` reused it
        /// and started no tests.
        reused_from: Option<String>,
        /// Number of times the command ran, when `repetitions` asked for
        /// more than one.
        repetitions: Option<u64>,
        /// Tests with different results in the repetitions.
        unstable: Option<Vec<TestUnstable>>,
    }
}

record_struct! {
    /// Result of one test.
    TestResult (TestResult) {
        /// Test run.
        run: String,
        /// Stable identifier, for example `tests/a_test.py::test_x`.
        id: String,
        /// Name.
        name: String,
        /// Outcome.
        status: TestStatus,
        /// Suite.
        suite: Option<String>,
        /// Time taken.
        duration: Option<Duration>,
        /// Failure message.
        message: Option<String>,
        /// File of the test.
        path: Option<Path>,
        /// Line, from 1.
        line: Option<u64>,
        /// Column, from 1.
        column: Option<u64>,
        /// Stack trace.
        stack: Option<String>,
        /// Standard output of the test.
        stdout: Option<String>,
        /// Standard error of the test.
        stderr: Option<String>,
        /// Number of retries.
        retries: Option<u64>,
    }
}

record_struct! {
    /// Finding of an analysis or a review.
    Finding (Finding) {
        /// File.
        path: Path,
        /// Kind.
        kind: FindingKind,
        /// Severity.
        severity: FindingSeverity,
        /// Message.
        message: String,
        /// Line, from 1.
        line: Option<u64>,
        /// Column, from 1.
        column: Option<u64>,
        /// Last line.
        end_line: Option<u64>,
        /// Column after the fragment on the last line.
        end_column: Option<u64>,
        /// Tool that reported it.
        tool: Option<String>,
        /// Identifier, for example `an-3#17`.
        id: Option<String>,
        /// Analysis, for example `an-3`.
        analysis: Option<String>,
        /// Rule of the tool, for example `no-unused-vars`.
        rule: Option<String>,
        /// The tool can fix it.
        fixable: Option<bool>,
        /// Lines of the fragment.
        sample: Option<Vec<String>>,
        /// Measured value, for example a complexity.
        value: Option<f64>,
        /// Threshold exceeded.
        threshold: Option<f64>,
        /// Related positions, for example the other copy of a duplicate.
        related: Option<Vec<RelatedLocation>>,
        /// Identifier of the hunk of a review.
        hunk: Option<String>,
        /// What the finding is about; for a commit message `path` is the
        /// root of the repository.
        target: Option<FindingTarget>,
        /// Number of occurrences aggregated in this finding.
        count: Option<u64>,
    }
}

record_struct! {
    /// Effect of a changing or running stage, as a record for the stages
    /// after the effect.
    ///
    /// The complete effect is described by the effect report; this record
    /// carries the parts that later stages filter and check.
    Effect (Effect) {
        /// Status.
        status: EffectStatus,
        /// Command, for example `replace`.
        kind: String,
        /// Number of the log operation.
        op: Option<u64>,
        /// Number of targets.
        targets: Option<u64>,
        /// Path of the target; present when the effect changed exactly one
        /// file, so that a later stage can select it (`select path`).
        path: Option<Path>,
        /// Counters of the summary, for example `files_modified`.
        summary: Option<IndexMap<String, u64>>,
        /// Changed files.
        changes: Option<Vec<Change>>,
        /// Codes of unusual effects, for example `mass_delete`.
        notable: Option<Vec<String>>,
        /// Effects that cannot be undone.
        irreversible: Option<Vec<IrreversibleEntry>>,
        /// Run of a program.
        exec: Option<Exec>,
        /// Background job.
        job: Option<Job>,
        /// Test run.
        test: Option<TestRun>,
        /// Analysis.
        analysis: Option<Analysis>,
        /// Target of an effect outside the file system, for example
        /// `service:nginx`.
        target: Option<String>,
        /// Action on that target, for example `restart`.
        action: Option<String>,
        /// State before.
        before: Option<Value>,
        /// State after.
        after: Option<Value>,
        /// Effect on a repository.
        git: Option<GitEffect>,
        /// Return value of a method called on a Windows management instance.
        return_value: Option<i64>,
    }
}

object_struct! {
    /// Progress of an operation with several steps, such as a rebase.
    GitStep {
        /// Steps done.
        done: u64,
        /// Steps in total.
        total: u64,
    }
}

record_struct! {
    /// Effect of an operation on a repository.
    GitEffect (GitEffect) {
        /// Root of the repository.
        repo: Path,
        /// Outcome.
        state: GitEffectState,
        /// Commit of `HEAD` before.
        head_before: Option<String>,
        /// Commit of `HEAD` after.
        head_after: Option<String>,
        /// Current branch after the operation.
        branch: Option<String>,
        /// Updates of references.
        ref_updates: Option<Vec<GitRefUpdate>>,
        /// Conflicts left in the working tree.
        conflicts: Option<Vec<GitConflict>>,
        /// Operation left in progress.
        in_progress: Option<GitInProgress>,
        /// Progress of an operation with several steps.
        step: Option<GitStep>,
        /// Objects written to the object database.
        objects_written: Option<u64>,
        /// Objects received from a remote.
        objects_received: Option<u64>,
        /// Bytes received from a remote.
        bytes_received: Option<Size>,
        /// Bytes sent to a remote.
        bytes_sent: Option<Size>,
        /// Current branch before the operation.
        branch_before: Option<String>,
        /// `HEAD` points to a commit, not to a branch.
        detached: Option<bool>,
        /// Upstream branch of the current branch.
        upstream: Option<String>,
        /// Commits of the current branch not in the upstream.
        ahead: Option<u64>,
        /// Commits of the upstream not in the current branch.
        behind: Option<u64>,
        /// The configured upstream no longer exists.
        upstream_gone: Option<bool>,
        /// Commit being merged while a merge is in progress.
        merge_head: Option<String>,
        /// Numbers of changed paths by state.
        counts: Option<GitCounts>,
        /// Summary of the index after staging.
        index: Option<GitIndexSummary>,
        /// Checkpoint created by the operation.
        checkpoint: Option<String>,
        /// Checkpoint saved before a restore or a switch.
        checkpoint_before: Option<String>,
        /// Hash of the repository state (`HEAD`, merge state, index tree and
        /// targets) for the `expect_state` parameter of a later call.
        state_token: Option<String>,
        /// Command that continues the work after this operation.
        next_step: Option<String>,
        /// Number of paths that still have conflicts after the operation.
        conflicts_left: Option<u64>,
    }
}

object_struct! {
    /// Numbers of changed paths of a repository by state.
    GitCounts {
        /// Paths with changes in the index.
        staged: u64,
        /// Paths with changes in the worktree not in the index.
        unstaged: u64,
        /// Untracked paths.
        untracked: u64,
        /// Paths with conflicts.
        conflicts: u64,
    }
}

object_struct! {
    /// Summary of the index after staging.
    GitIndexSummary {
        /// Files with staged changes.
        files: u64,
        /// Lines added.
        added: u64,
        /// Lines removed.
        removed: u64,
    }
}

record_struct! {
    /// Value in the Windows registry.
    RegistryValue (RegistryValue) {
        /// Key, for example `registry:/HKCU/Software/Example`.
        path: Path,
        /// Name; empty for the default value of the key.
        name: String,
        /// Type.
        kind as "type": RegistryType,
        /// Value: text, int, list of texts or bytes.
        value: Value,
        /// Size in bytes.
        size: Size,
        /// Registry view.
        view: Option<RegistryView>,
    }
}

record_struct! {
    /// State and limits of the operation log.
    LogState (LogState) {
        /// The log is active.
        active: bool,
        /// Number of entries.
        entries: u64,
        /// Bytes held; the entries that are being released are not counted.
        bytes: Size,
        /// Estimated bytes on disk, a block that files share counted once.
        bytes_physical: Option<Size>,
        /// Bytes of the entries that are being released.
        bytes_expiring: Option<Size>,
        /// Bytes that reclaim for space may release now.
        bytes_reclaimable: Option<Size>,
        /// Entries that the step and age limits do not expire yet, because
        /// their session has not ended.
        entries_in_active_sessions: Option<u64>,
        /// Time without an operation after which a session has ended.
        session_idle: Option<Duration>,
        /// Active limits with their sources.
        limits: Vec<LogLimit>,
        /// Volume, when one was selected.
        volume: Option<Path>,
        /// Time of the oldest entry.
        oldest: Option<Instant>,
        /// Number of the oldest entry.
        oldest_id: Option<u64>,
        /// Number of the newest entry.
        newest_id: Option<u64>,
        /// Pinned entries.
        pinned: Option<u64>,
        /// Why the log is not active.
        reason: Option<String>,
    }
}

record_struct! {
    /// Result of an expression.
    Evaluation (Value) {
        /// Value.
        value: Value,
        /// Language type of the value.
        kind as "type": String,
    }
}

record_struct! {
    /// Group of records with the same key.
    Group (Group) {
        /// Key: one value, or a map for several keys.
        key: Value,
        /// Number of records.
        count: u64,
        /// The records, when requested.
        items: Option<Vec<Value>>,
    }
}

record_struct! {
    /// Statistics of a field.
    FieldSummary (Summary) {
        /// Number of records.
        count: u64,
        /// Field.
        field: Option<String>,
        /// Group key.
        group: Option<Value>,
        /// Sum.
        sum: Option<Value>,
        /// Smallest value.
        min: Option<Value>,
        /// Largest value.
        max: Option<Value>,
        /// Average.
        average: Option<Value>,
    }
}

record_struct! {
    /// Field of the records in a pipeline.
    FieldInfo (FieldInfo) {
        /// Field name.
        field: String,
        /// Language type.
        kind as "type": String,
        /// Example value.
        example: Option<Value>,
        /// Present in every record.
        required: Option<bool>,
        /// Number of records that have it.
        records: Option<u64>,
    }
}

record_struct! {
    /// Management object of Windows.
    CimObject (CimObject) {
        /// Class.
        class: String,
        /// Object path.
        path: String,
        /// Properties.
        properties: IndexMap<String, Value>,
    }
}

record_struct! {
    /// Request that `http.serve` hands to its pipeline `handler`.
    ServeRequest (ServeRequest) {
        /// Method in upper case.
        method: String,
        /// Path without the query, with percent escapes decoded.
        path: String,
        /// Request target as sent.
        target: String,
        /// Parameters of the query; a repeated name keeps the last value.
        query: IndexMap<String, Value>,
        /// Headers by lower-case name; repeated headers joined with `, `.
        headers: IndexMap<String, Value>,
        /// Body as text; absent when it is not valid UTF-8.
        body: Option<String>,
        /// Length of the body in bytes.
        size: u64,
        /// Body parsed as JSON when `Content-Type` names JSON and the body is
        /// valid.
        json: Option<Value>,
        /// Address of the client.
        remote: String,
        /// Protocol version.
        version: String,
        /// The request came over HTTPS.
        secure: bool,
    }
}

record_struct! {
    /// Event of a WebSocket connection that `http.serve` hands to its pipeline
    /// `websocket`.
    ServeMessage (ServeMessage) {
        /// `open`, `text`, `binary` or `close`.
        kind as "type": String,
        /// Text of the message, or its content in base64.
        data: String,
        /// Path of the WebSocket endpoint.
        path: String,
        /// Address of the client.
        remote: String,
        /// Number of the connection.
        connection: u64,
    }
}

record_struct! {
    /// Address that `http.serve` listens on, handed to its pipeline
    /// `on_listen`.
    ServeListen (ServeListen) {
        /// Address and port.
        address: String,
        /// Address without the port.
        host: String,
        /// Port.
        port: u64,
        /// The server answers over HTTPS.
        secure: bool,
        /// URL of the server.
        url: String,
    }
}

record_struct! {
    /// Layer of a copy-on-write run (`sandbox.list`, `sandbox.show`).
    Sandbox (Sandbox) {
        /// Identifier `sb<N>`.
        id: String,
        /// `creating`, `running`, `exporting`, `pending`, `partial`,
        /// `committed`, `discarded`, `failed` or `lost`.
        state: String,
        /// Session that created the layer.
        session: Option<String>,
        /// Creation time.
        created: Instant,
        /// End of the last run.
        finished: Option<Instant>,
        /// `rootless`, `identity` or `rootless_fuse`.
        mode: String,
        /// Identity of the program in the layer: `user` or `root`.
        identity: String,
        /// Network of the layer: `block`, `log` or `allow`.
        net: String,
        /// Store of the writes: `memory` or `disk`.
        store: String,
        /// The layer runs with elevated rights.
        elevated: bool,
        /// Mechanism of the elevation.
        backend: Option<String>,
        /// Program of the first run and its arguments.
        command: Vec<String>,
        /// Working directory of the first run.
        cwd: Path,
        /// Exit code of the program of the last run.
        exit_code: Option<i64>,
        /// Largest size of the writes.
        limit: Size,
        /// Size of the writes and of the store of the layer.
        used: Size,
        /// Number of mounts under an overlay.
        mounts_overlaid: u64,
        /// Number of mounts shown read-only.
        mounts_readonly: u64,
        /// Number of hidden paths and mounts.
        mounts_hidden: u64,
        /// Number of changed entries.
        entries: u64,
        /// Number of created entries.
        created_files: u64,
        /// Number of entries with a changed content.
        modified: u64,
        /// Number of deleted entries.
        deleted: u64,
        /// Number of entries with changed attributes only.
        attributes: u64,
        /// Number of new hard links.
        links: u64,
        /// Number of entries that conflicted with the system at the last check.
        conflicts: u64,
        /// Number of recorded processes.
        processes: u64,
        /// Number of recorded attempts to connect.
        net_attempts: u64,
        /// Every change of the layer is in the system.
        applied: bool,
        /// Log operation of the last commit.
        committed_op: Option<u64>,
        /// Short notes, such as `proc_fallback` or `fs_readonly:/mnt/data`.
        notes: Vec<String>,
        /// Ready program lines for the next steps.
        next: Vec<String>,
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
