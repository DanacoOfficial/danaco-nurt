// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::config::sections
// Responsibility:   The configuration `nurt-config/1` and its sections, one structure per table of the TOML file.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Complete configuration `nurt-config/1`.
///
/// Every key has a built-in default, so an empty file is a valid
/// configuration. Keys are grouped in sections that correspond to tables of
/// the TOML file.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct Config {
    /// Text notation of programs.
    pub syntax: SyntaxConfig,
    /// Correction of the written form of programs.
    pub correction: CorrectionConfig,
    /// Base directory, project directories and trusted projects.
    pub scope: ScopeConfig,
    /// Keeping previous content in the trash: retention, floor and volumes.
    #[serde(rename = "nurt-trash")]
    pub nurt_trash: NurtTrashConfig,
    /// Steps of the operation log: step limit, floor and sessions.
    #[serde(rename = "nurt-log")]
    pub nurt_log: NurtLogConfig,
    /// Free space reserve and the space service.
    pub space: SpaceConfig,
    /// Programs started with `run`.
    pub run: RunConfig,
    /// Output for people and models.
    pub output: OutputConfig,
    /// Thresholds of the effect report.
    pub report: ReportConfig,
    /// Continuation of shortened results: lifetime and space.
    pub continuation: ContinuationConfig,
    /// Text encodings and line endings.
    pub text: TextConfig,
    /// Resource limits.
    pub limits: LimitsConfig,
    /// Limits of the loops of the language.
    #[serde(rename = "loop")]
    pub loop_limits: LoopConfig,
    /// Limits of the functions of the language.
    pub function: FunctionConfig,
    /// File system behaviour.
    pub fs: FsConfig,
    /// Source code analysis and language servers.
    pub code: CodeConfig,
    /// Structured documents.
    pub documents: DocumentsConfig,
    /// SQLite databases.
    pub sql: SqlConfig,
    /// Installed programs and external program catalogs.
    pub programs: ProgramsConfig,
    /// Proxy used by the HTTP client.
    pub http: HttpConfig,
    /// Git repositories.
    pub git: GitConfig,
    /// Tests and analysis.
    pub verify: VerifyConfig,
    /// Extensions.
    pub ext: ExtConfig,
    /// Background service.
    pub service: ServiceConfig,
    /// State directory.
    pub state: StateConfig,
    /// Diagnostic logs.
    pub log: LogConfig,
    /// Session recorded in the log.
    pub session: SessionConfig,
    /// Privilege elevation.
    pub privilege: PrivilegeConfig,
    /// Model Context Protocol server.
    pub mcp: McpConfig,
    /// Runs of `run` in a copy-on-write layer.
    pub sandbox: SandboxConfig,
    /// The engine of `remote.run` on another host.
    pub remote: RemoteConfig,
}

/// Section `[syntax]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct SyntaxConfig {
    /// Key `syntax.variant`, variable `NURT_SYNTAX`: notation variant of the
    /// text form (`a`, `b` or `c`). Default `a`.
    pub variant: SyntaxVariant,
    /// Key `syntax.tolerant`, variable `NURT_SYNTAX_TOLERANT`: also accept the
    /// notation of the other variants. Default `true`.
    pub tolerant: bool,
}

impl Default for SyntaxConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            variant: SyntaxVariant::A,
            tolerant: true,
        }
    }
}

/// Section `[correction]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct CorrectionConfig {
    /// Key `correction.enabled`, variable `NURT_CORRECTION`: correct the
    /// written form of programs. Default `true`.
    pub enabled: bool,
    /// Key `correction.max_read`: correction budget of programs that only
    /// read. Default `8`.
    pub max_read: u32,
    /// Key `correction.max_effect`: correction budget of programs that change
    /// something. Default `4`.
    pub max_effect: u32,
    /// Key `correction.require_first_char`: fuzzy correction of names keeps
    /// the first character. Default `true`.
    pub require_first_char: bool,
    /// Key `correction.candidates_ttl`: lifetime of candidates that can be
    /// accepted after an ambiguous program. Default `10m`.
    pub candidates_ttl: DurationSetting,
    /// Key `correction.auto_accept`: which ambiguous programs run without
    /// `accept`. `none` accepts nothing; `case_only` runs a program whose
    /// only candidate differs from the written program by the letter case of
    /// command names, and reports the correction. Default `none`.
    pub auto_accept: AutoAccept,
}

impl Default for CorrectionConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            enabled: true,
            max_read: 8,
            max_effect: 4,
            require_first_char: true,
            candidates_ttl: DurationSetting::from_secs(10 * 60),
            auto_accept: AutoAccept::None,
        }
    }
}

/// Ambiguous programs that run without `accept`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AutoAccept {
    /// No ambiguous program runs without `accept`.
    #[default]
    None,
    /// The only candidate differs from the program by the letter case of
    /// command names.
    CaseOnly,
}

/// Section `[scope]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct ScopeConfig {
    /// Key `scope.base`, variable `NURT_BASE`: absolute directory for
    /// relative paths. Default none.
    pub base: Option<String>,
    /// Key `scope.project_roots`, variable `NURT_PROJECT_ROOTS` (list
    /// separated by `:`, `;` on Windows): project directories; changes outside
    /// them are reported as `outside_project`. Default empty.
    pub project_roots: Vec<String>,
    /// Key `scope.trusted_projects`, variable `NURT_TRUSTED_PROJECTS`:
    /// projects whose `.nurt.toml` may change `nurt-trash.*` and `nurt-log.*`. Set only in the
    /// system or user file, the `NURT_CONFIG` file or the variable; never in a
    /// project file or at run time. Default empty.
    pub trusted_projects: Vec<String>,
    /// Key `scope.approve_targets`: number of targets, summed over the
    /// program, from which the report of a change gets the entry
    /// `target_count_high`; the change is applied. `0` turns the check off.
    /// Not a key of a project file. Default `5000`.
    pub approve_targets: u32,
    /// Key `scope.approve_bytes`: size of a change (the larger of the sizes
    /// before and after, summed over the targets) from which the report gets
    /// the entry `target_count_high`; the change is applied. `0` turns the
    /// check off. Not a key of a project file. Default `10gib`.
    pub approve_bytes: SizeSetting,
    /// Key `scope.zones`: the rule of the zones of risk. With `true` a
    /// program needs an approval, whatever its size, when it runs a critical
    /// command (`git.push` with force or delete, `disks.format`,
    /// `disks.partition`, `directory.remove`, `power.shutdown`, `erase`) or runs with
    /// elevated rights; `false` turns the approval off. Not a key of a
    /// project file. Default `true`.
    pub zones: bool,
}

impl Default for ScopeConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            base: None,
            project_roots: Vec::new(),
            trusted_projects: Vec::new(),
            approve_targets: 5000,
            approve_bytes: SizeSetting::from_gib(10),
            zones: true,
        }
    }
}

/// Section `[nurt-trash]`: keeping the previous content of changed files in
/// the trash (`nurt.trash`), so that `undo` can restore it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct NurtTrashConfig {
    /// Key `nurt-trash.enabled`, variable `NURT_TRASH`: keep the previous
    /// content of changes in the trash. Default `true`.
    pub enabled: bool,
    /// Key `nurt-trash.max_age`, variable `NURT_TRASH_MAX_AGE`: how long the
    /// trash keeps previous content (`10s..365d` or `unlimited`). Default
    /// `24h`.
    pub max_age: AgeLimit,
    /// Key `nurt-trash.max_size`, variable `NURT_TRASH_MAX_SIZE`: size budget
    /// per volume (size, percentage of capacity, percentage of free space or
    /// `unlimited`). Default `unlimited`; the space reserve always applies.
    pub max_size: SizeLimit,
    /// Key `nurt-trash.max_size_min`: lower clamp of percentage budgets.
    /// Default `2gib`.
    pub max_size_min: SizeSetting,
    /// Key `nurt-trash.max_size_max`: upper clamp of percentage budgets.
    /// Default `50gib`.
    pub max_size_max: SizeSetting,
    /// Key `nurt-trash.max_size_total`: budget summed over all volumes.
    /// Default `unlimited`.
    pub max_size_total: ByteLimit,
    /// Key `nurt-trash.max_op_size`, variable `NURT_TRASH_MAX_OP_SIZE`: limit
    /// of a single operation. Default `unlimited`.
    pub max_op_size: ByteLimit,
    /// Key `nurt-trash.oversize`, variable `NURT_TRASH_OVERSIZE`: operation
    /// larger than the budget (`skip` or `keep`). Default `skip`.
    pub oversize: Oversize,
    /// Key `nurt-trash.age_clock`: clock of entry age (`wall` or `active`).
    /// Default `wall`.
    pub age_clock: AgeClock,
    /// Keys `nurt-trash.floor.*`: protection floor of the age limit.
    pub floor: NurtTrashFloor,
    /// Key `nurt-trash.pin_max_age`: default duration of `trash.pin`. Default
    /// `24h`.
    pub pin_max_age: DurationSetting,
    /// Key `nurt-trash.overwrite`, variable `NURT_TRASH_OVERWRITE`: keeping
    /// overwritten files (`exchange` or `clone_or_copy`). Default `exchange`.
    pub overwrite: OverwriteStrategy,
    /// Key `nurt-trash.dir_name`: name of the directory that holds the command
    /// log (`nurt.log`) and the trash (`nurt.trash`) on a volume without the
    /// system directories that `nurt setup` prepares. Default `.nurt`.
    pub dir_name: String,
    /// Key `nurt-trash.anchors`, variable `NURT_TRASH_ANCHORS` (list separated
    /// by `:`, `;` on Windows): directories that hold the command log and the
    /// trash instead of the system directories and the highest writable
    /// directory of a volume. The trash of a volume lies in the first listed
    /// directory on that volume, a volume without one keeps no trash, and the
    /// command log lies in the first listed directory on the volume of the
    /// state directory, otherwise in the state directory. Test harnesses and
    /// sandboxes use it to keep their changes apart from the trash of the
    /// account. Default empty.
    pub anchors: Vec<String>,
    /// Keys `nurt-trash.volumes.*`: trash on network and removable volumes.
    pub volumes: VolumeClasses,
    /// Keys `nurt-trash.volume."<mount point>".*`: settings of one volume.
    /// Default empty.
    pub volume: IndexMap<String, VolumeOverride>,
}

impl Default for NurtTrashConfig {
    /// Built-in values of `[nurt-trash]`, the lowest configuration level.
    fn default() -> Self {
        Self {
            enabled: true,
            max_age: AgeLimit::Limited(DurationSetting::from_secs(24 * 3600)),
            max_size: SizeLimit::Unlimited,
            max_size_min: SizeSetting::from_gib(2),
            max_size_max: SizeSetting::from_gib(50),
            max_size_total: ByteLimit::Unlimited,
            max_op_size: ByteLimit::Unlimited,
            oversize: Oversize::Skip,
            age_clock: AgeClock::Wall,
            floor: NurtTrashFloor::default(),
            pin_max_age: DurationSetting::from_secs(24 * 3600),
            overwrite: OverwriteStrategy::Exchange,
            dir_name: ".nurt".to_owned(),
            anchors: Vec::new(),
            volumes: VolumeClasses::default(),
            volume: IndexMap::new(),
        }
    }
}

/// Section `[nurt-log]`: steps of the operation log (`nurt.log`) that `undo`
/// can reverse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct NurtLogConfig {
    /// Key `nurt-log.max_ops`, variable `NURT_LOG_MAX_OPS`: number of recent
    /// changing operations that can be undone (`1..100000` or `unlimited`).
    /// Default `30`.
    pub max_ops: StepLimit,
    /// Keys `nurt-log.floor.*`: protection floor of the step limit.
    pub floor: NurtLogFloor,
    /// Key `nurt-log.session_idle`: time without an operation of a session
    /// after which the session counts as ended. The entries of a session that
    /// has not ended are kept whatever their number and age
    /// (`nurt-log.max_ops`, `nurt-trash.max_age`); the entries of an ended
    /// session expire by the limits. The size budget and the need for free
    /// space apply to every entry. Default `4h`.
    pub session_idle: DurationSetting,
    /// Key `nurt-log.count_undo_as_op`: an undo counts as a step. Default
    /// `true`.
    pub count_undo_as_op: bool,
    /// Key `nurt-log.history_keep`: number of expired entries whose metrics
    /// are kept for `history`. Default `1000`.
    pub history_keep: u32,
}

impl Default for NurtLogConfig {
    /// Built-in values of `[nurt-log]`, the lowest configuration level.
    fn default() -> Self {
        Self {
            max_ops: StepLimit::Limited(30),
            floor: NurtLogFloor::default(),
            session_idle: DurationSetting::from_secs(4 * 3600),
            count_undo_as_op: true,
            history_keep: 1000,
        }
    }
}

/// Section `[nurt-trash.floor]`: lowest age limit that other settings cannot
/// go below. A lower value is raised to the floor and the change is noted in
/// `log.status`. A value that comes from a project file is raised at least to
/// [`PROJECT_FLOOR_MAX_AGE`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct NurtTrashFloor {
    /// Key `nurt-trash.floor.max_age`: lowest age limit. Default none.
    pub max_age: Option<AgeLimit>,
}

/// Section `[nurt-log.floor]`: lowest step limit that other settings cannot
/// go below. A lower value is raised to the floor and the change is noted in
/// `log.status`. A value that comes from a project file is raised at least to
/// [`PROJECT_FLOOR_MAX_OPS`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct NurtLogFloor {
    /// Key `nurt-log.floor.max_ops`: lowest step limit. Default none.
    pub max_ops: Option<StepLimit>,
}

/// Effective protection floors: the step limit of `[nurt-log.floor]` and the
/// age limit of `[nurt-trash.floor]` together.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct LogFloor {
    /// Lowest step limit (`nurt-log.floor.max_ops`). Default none.
    pub max_ops: Option<StepLimit>,
    /// Lowest age limit (`nurt-trash.floor.max_age`). Default none.
    pub max_age: Option<AgeLimit>,
}

impl LogFloor {
    /// Floors of a configuration.
    #[must_use]
    pub fn of(trash: &NurtTrashConfig, log: &NurtLogConfig) -> Self {
        Self {
            max_ops: log.floor.max_ops,
            max_age: trash.floor.max_age,
        }
    }
}

/// Section `[nurt-trash.volumes]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct VolumeClasses {
    /// Key `nurt-trash.volumes.network`, variable `NURT_TRASH_NETWORK`: keep a
    /// trash on network volumes. Default `false`.
    pub network: bool,
    /// Key `nurt-trash.volumes.removable`, variable `NURT_TRASH_REMOVABLE`:
    /// keep a log on removable volumes. Default `false`.
    pub removable: bool,
}

/// Table `[nurt-trash.volume."<mount point>"]`: settings of one volume; absent
/// keys are inherited.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct VolumeOverride {
    /// Log enabled on this volume.
    pub enabled: Option<bool>,
    /// Space reserve of this volume.
    pub reserve: Option<SizeOrPercent>,
    /// Soft threshold of this volume.
    pub soft: Option<SizeOrPercent>,
    /// Step limit on this volume.
    pub max_ops: Option<StepLimit>,
    /// Age limit on this volume.
    pub max_age: Option<AgeLimit>,
    /// Size budget on this volume.
    pub max_size: Option<SizeLimit>,
}

/// Section `[space]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct SpaceConfig {
    /// Key `space.reserve`, variable `NURT_SPACE_RESERVE`: free space that
    /// the log never takes (size or percentage of capacity). Default
    /// `15%`.
    pub reserve: SizeOrPercent,
    /// Key `space.reserve_min`: lower clamp of a percentage reserve. Default
    /// `5gib`.
    pub reserve_min: SizeSetting,
    /// Key `space.reserve_max`: upper clamp of a percentage reserve. Default
    /// `50gib`.
    pub reserve_max: SizeSetting,
    /// Key `space.soft`, variable `NURT_SPACE_SOFT`: soft threshold at which
    /// the service starts releasing trash data. Default none: reserve plus
    /// the larger of 5 % and 2 GiB, no more than reserve plus 20 GiB.
    pub soft: Option<SizeOrPercent>,
    /// Key `space.margin`: margin above the reserve. Default none: the
    /// smaller of 1 % and 1 GiB.
    pub margin: Option<SizeOrPercent>,
    /// Key `space.warn_below`: free space of the volume of a target below
    /// which a write is reported with the note `low_space`, measured after the
    /// write (size or percentage of capacity). `0` turns the note off.
    /// Default `1gib`.
    pub warn_below: SizeOrPercent,
    /// Key `space.poll_ms`, variable `NURT_SPACE_POLL_MS`: period of free
    /// space measurement in milliseconds. Default `250`.
    pub poll_ms: u32,
    /// Key `space.poll_fast_ms`: measurement period near a threshold, in
    /// milliseconds. Default `50`.
    pub poll_fast_ms: u32,
    /// Key `space.heartbeat_ms`: heartbeat period of the service, in
    /// milliseconds. Default `500`.
    pub heartbeat_ms: u32,
    /// Key `space.heartbeat_max_age_ms`: age after which a heartbeat is stale,
    /// in milliseconds. Default `2000`.
    pub heartbeat_max_age_ms: u32,
    /// Key `space.sync_budget_ms`: budget of synchronous release before a
    /// write, in milliseconds. Default `1500`.
    pub sync_budget_ms: u32,
    /// Key `space.settle_ms`: wait for free space to grow after a release, in
    /// milliseconds. Default `1000`.
    pub settle_ms: u32,
    /// Key `space.quota_aware`: take quotas of the account into account.
    /// Default `true`.
    pub quota_aware: bool,
    /// Key `space.volume_probe_ms`: time limit for asking the recorded
    /// volumes at start, in milliseconds. A volume that does not answer in
    /// time is skipped for the session. Default `1500`.
    pub volume_probe_ms: u32,
}

impl Default for SpaceConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            reserve: SizeOrPercent::Percent(Percent::from_percent(15)),
            reserve_min: SizeSetting::from_gib(5),
            reserve_max: SizeSetting::from_gib(50),
            soft: None,
            margin: None,
            warn_below: SizeOrPercent::Size(SizeSetting::from_gib(1)),
            poll_ms: 250,
            poll_fast_ms: 50,
            heartbeat_ms: 500,
            heartbeat_max_age_ms: 2000,
            sync_budget_ms: 1500,
            settle_ms: 1000,
            quota_aware: true,
            volume_probe_ms: 1500,
        }
    }
}

/// Section `[run]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct RunConfig {
    /// Key `run.timeout`, variable `NURT_RUN_TIMEOUT`: time limit of a
    /// program; `0s` is no limit. Default `0s`.
    pub timeout: DurationSetting,
    /// Key `run.wait`, variable `NURT_RUN_WAIT`: time to wait in the
    /// foreground before a program continues in the background. Default `3s`.
    pub wait: DurationSetting,
    /// Key `run.idle_timeout`: time without output and processor activity
    /// after which a program is reported as stalled. Default `60s`.
    pub idle_timeout: DurationSetting,
    /// Key `run.kill_grace`: time between the termination request and killing
    /// the process group. Default `5s`.
    pub kill_grace: DurationSetting,
    /// Table `run.env_defaults`: variables added to the environment of every
    /// program. Default `PYTHONUTF8`, `PYTHONIOENCODING`, `NO_COLOR`, `TERM`,
    /// `GIT_TERMINAL_PROMPT`, `PAGER`, `GIT_PAGER`, `DEBIAN_FRONTEND`.
    pub env_defaults: IndexMap<String, String>,
    /// Key `run.track_changes`: detection of file changes (`auto`, `scan`,
    /// `events` or `none`). Default `auto`.
    pub track_changes: TrackChanges,
    /// Key `run.track_ignore`: names excluded from change detection. Default
    /// `[".git"]`.
    pub track_ignore: Vec<String>,
    /// Key `run.preimage`: keep previous content before a program runs
    /// (`auto` or `off`). Default `auto`.
    pub preimage: PreimageMode,
    /// Key `run.preimage_budget`: time budget of keeping previous content.
    /// Default `1500ms`.
    pub preimage_budget: DurationSetting,
    /// Key `run.preimage_max_entries`: largest number of files kept. Default
    /// `20000`.
    pub preimage_max_entries: u32,
    /// Key `run.preimage_copy_max`: largest amount copied when cloning is not
    /// available. Default `256mib`.
    pub preimage_copy_max: SizeSetting,
    /// Key `run.preimage_exclude`: names never kept. Default `node_modules`,
    /// `.git`, `target`, `build`, `dist`, `.venv`, `__pycache__`.
    pub preimage_exclude: Vec<String>,
    /// Key `run.irreversible_patterns`: argument patterns added to the
    /// built-in table of programs with effects outside the computer, for
    /// example `"deploy-tool publish"`; tokens are separated by spaces, `*`
    /// matches any token and `a|b` matches alternatives. The built-in table
    /// cannot be removed. Default empty.
    pub irreversible_patterns: Vec<String>,
    /// Key `run.parallel`: default number of batches run at the same time.
    /// Default `1`.
    pub parallel: u32,
    /// Key `run.spool_max`: largest output kept per program: its first part
    /// and, up to a quarter of the limit (at most 64 MiB), its last part; the
    /// bytes between them are omitted, marked in the file and reported.
    /// `unlimited` keeps everything. Default `1gib`.
    pub spool_max: ByteLimit,
    /// Key `run.supervisor`: supervision of background programs (`auto` or
    /// `none`). Default `auto`.
    pub supervisor: Supervisor,
    /// Key `run.waits_threshold`: waiting time above which a program is listed
    /// among the waits of a checked program. Default `3s`.
    pub waits_threshold: DurationSetting,
    /// Key `run.max_wait`: longest time one call of `jobs` waits for jobs
    /// (`wait` with `until`). A longer `wait` is shortened to it. Default
    /// `10m`.
    pub max_wait: DurationSetting,
    /// Key `run.denied_shells`, variable `NURT_RUN_DENIED_SHELLS` (an empty
    /// value allows every shell): shells that `run` does not start, by the name
    /// of the program without its directory and `.exe`; Nurt replaces them, so
    /// a run of one of them (`run ["bash", "-c", "..."]`, `shell: bash`, also
    /// after `env`, `sudo`, `timeout` and similar) is refused with
    /// `E_SHELL_DENIED` before anything runs. An empty list allows every
    /// shell. Default `bash`, `sh`, `dash`, `ash`.
    pub denied_shells: Vec<String>,
}

impl Default for RunConfig {
    /// Creates the default value.
    fn default() -> Self {
        let env_defaults = [
            ("PYTHONUTF8", "1"),
            ("PYTHONIOENCODING", "utf-8"),
            ("NO_COLOR", "1"),
            ("TERM", "dumb"),
            ("GIT_TERMINAL_PROMPT", "0"),
            ("PAGER", "cat"),
            ("GIT_PAGER", "cat"),
            ("DEBIAN_FRONTEND", "noninteractive"),
        ]
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
        Self {
            timeout: DurationSetting::from_secs(0),
            wait: DurationSetting::from_secs(3),
            idle_timeout: DurationSetting::from_secs(60),
            kill_grace: DurationSetting::from_secs(5),
            env_defaults,
            track_changes: TrackChanges::Auto,
            track_ignore: strings(&[".git"]),
            preimage: PreimageMode::Auto,
            preimage_budget: DurationSetting::from_millis(1500),
            preimage_max_entries: 20_000,
            preimage_copy_max: SizeSetting::from_mib(256),
            preimage_exclude: strings(&[
                "node_modules",
                ".git",
                "target",
                "build",
                "dist",
                ".venv",
                "__pycache__",
            ]),
            irreversible_patterns: Vec::new(),
            parallel: 1,
            spool_max: ByteLimit::Bytes(SizeSetting::from_gib(1)),
            supervisor: Supervisor::Auto,
            waits_threshold: DurationSetting::from_secs(3),
            max_wait: DurationSetting::from_secs(600),
            denied_shells: strings(&["bash", "sh", "dash", "ash"]),
        }
    }
}

/// Section `[output]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct OutputConfig {
    /// Key `output.language`, variable `NURT_LANGUAGE`: language of messages
    /// and help (`en` or `pl`). Default `en`.
    pub language: Language,
    /// Key `output.color`, variable `NURT_COLOR`: colours for people (`auto`,
    /// `always` or `never`). Default `auto`.
    pub color: ColorMode,
    /// Key `output.head`: first lines of program output kept in the record of
    /// a run; `0` is no limit of lines, so that the budget of the response
    /// (`output.budget_chars`) is the only limit. Default `0`.
    pub head: u32,
    /// Key `output.tail`: last lines of program output kept in the record of
    /// a run; `0` is no limit of lines. Default `0`.
    pub tail: u32,
    /// Key `output.max_bytes`: bytes of text of one program output stream
    /// kept in the record of a run (the whole output stays in the spool
    /// file); `0` is no limit. Default `1048576`.
    pub max_bytes: u32,
    /// Key `output.budget_chars`: characters
    /// of the text of a response. A text up to the budget is given whole; a
    /// longer text is cut at the end of the last line that fits, ends with
    /// `more: next`, and `next` gives the following budget of the same text
    /// (`next all` gives the rest). A call overrides it with `budget_chars`;
    /// `0` is no limit. Default `4000`.
    pub budget_chars: u32,
    /// Key `output.first_chars`: the earlier name of `output.budget_chars`.
    /// When the key is set it takes the place of the budget; it never cuts
    /// below the budget unless it is set explicitly. Default none.
    pub first_chars: Option<u32>,
    /// Key `output.spool_ttl`: lifetime of files with complete program output.
    /// Default `1h`.
    pub spool_ttl: DurationSetting,
    /// Key `output.results_dir`, variable `NURT_RESULTS_DIR`: directory of
    /// complete results saved to files. Default none: `results` in the state
    /// directory.
    pub results_dir: Option<String>,
}

impl Default for OutputConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            language: Language::En,
            color: ColorMode::Auto,
            head: 0,
            tail: 0,
            max_bytes: 1_048_576,
            budget_chars: 4000,
            first_chars: None,
            spool_ttl: DurationSetting::from_secs(3600),
            results_dir: None,
        }
    }
}

impl OutputConfig {
    /// Characters of the text of a response: `output.first_chars` when the
    /// earlier key is set, else `output.budget_chars`; `0` is no limit.
    #[must_use]
    pub fn budget(&self) -> u32 {
        self.first_chars.unwrap_or(self.budget_chars)
    }
}

/// Section `[continuation]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct ContinuationConfig {
    /// Key `continuation.max_age`: a continuation older than this expires.
    /// Default `1h`.
    pub max_age: DurationSetting,
    /// Key `continuation.max_count`: most continuations kept; the oldest is
    /// removed first. Default `50`.
    pub max_count: u32,
    /// Key `continuation.max_size`: most space of all kept results; the
    /// oldest is removed first. Default `256mib`.
    pub max_size: SizeSetting,
}

impl Default for ContinuationConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            max_age: DurationSetting::from_secs(3600),
            max_count: 50,
            max_size: SizeSetting::from_bytes(256 << 20),
        }
    }
}

/// Section `[report]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct ReportConfig {
    /// Key `report.mass_threshold`: number of targets from which an operation
    /// is reported as a bulk operation. Default `200`.
    pub mass_threshold: u32,
    /// Key `report.diff_max_hunks`: hunks in the sample of differences.
    /// Default `20`.
    pub diff_max_hunks: u32,
    /// Key `report.diff_max_lines`: lines in the sample of differences.
    /// Default `200`.
    pub diff_max_lines: u32,
    /// Keys `report.notable.*`: thresholds of notable effects.
    pub notable: NotableThresholds,
}

impl Default for ReportConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            mass_threshold: 200,
            diff_max_hunks: 20,
            diff_max_lines: 200,
            notable: NotableThresholds::default(),
        }
    }
}

/// Section `[report.notable]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct NotableThresholds {
    /// Key `report.notable.mass_files`: deleted files from which
    /// `mass_delete` is reported. Default `100`.
    pub mass_files: u32,
    /// Key `report.notable.mass_bytes`: deleted bytes from which
    /// `mass_delete` is reported. Default `1gib`.
    pub mass_bytes: SizeSetting,
    /// Key `report.notable.mass_ratio`: share of a directory deleted from
    /// which `mass_delete` is reported. Default `0.8`.
    pub mass_ratio: f64,
    /// Key `report.notable.shrink_ratio`: share of its size by which a file
    /// of at least 1 KiB shrinks from which `size_shrunk` is reported.
    /// Default `0.5`.
    pub shrink_ratio: f64,
    /// Key `report.notable.per_file_repl`: replacements in one file from which
    /// `many_per_file` is reported. Default `100`.
    pub per_file_repl: u32,
    /// Key `report.notable.targets_high`: targets from which
    /// `target_count_high` is reported. Default `500`.
    pub targets_high: u32,
}

impl Default for NotableThresholds {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            mass_files: 100,
            mass_bytes: SizeSetting::from_gib(1),
            mass_ratio: 0.8,
            shrink_ratio: 0.5,
            per_file_repl: 100,
            targets_high: 500,
        }
    }
}

/// Section `[text]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct TextConfig {
    /// Key `text.legacy_encodings`: legacy encodings considered when a file is
    /// not valid UTF-8, in order. Default `windows-1250`, `ibm852`,
    /// `iso-8859-2`, `windows-1252`.
    pub legacy_encodings: Vec<String>,
    /// Key `text.new_file_line_ending`: line ending of new files (`lf` or
    /// `crlf`). Default `lf`.
    pub new_file_line_ending: LineEnding,
}

impl Default for TextConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            legacy_encodings: strings(&["windows-1250", "ibm852", "iso-8859-2", "windows-1252"]),
            new_file_line_ending: LineEnding::Lf,
        }
    }
}

/// Section `[limits]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct LimitsConfig {
    /// Key `limits.max_records`, variable `NURT_MAX_RECORDS`: largest number
    /// of records held in memory by one stage; more is an error, never a
    /// silent cut. Default `5000000`.
    pub max_records: u64,
    /// Key `limits.max_file_bytes_text`: largest file read as text. Default
    /// `1gib`.
    pub max_file_bytes_text: SizeSetting,
    /// Key `limits.threads`, variable `NURT_THREADS`: worker threads. Default
    /// none: the number of processor cores.
    pub threads: Option<u32>,
}

impl Default for LimitsConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            max_records: 5_000_000,
            max_file_bytes_text: SizeSetting::from_gib(1),
            threads: None,
        }
    }
}

/// Section `[loop]`: limits of a `repeat` or a `while` without `limit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct LoopConfig {
    /// Key `loop.max_iterations`: largest number of iterations of a loop
    /// without `limit`; reaching it ends the loop with `E_LIMIT` in `repeat`
    /// and normally in `while`. Default `10000`.
    pub max_iterations: u64,
    /// Key `loop.max_time`: longest time of a loop without `limit`. Default
    /// `10m`.
    pub max_time: DurationSetting,
}

impl Default for LoopConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            max_iterations: 10_000,
            max_time: DurationSetting::from_millis(600_000),
        }
    }
}

/// Section `[function]`: limits of the functions defined with `define`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct FunctionConfig {
    /// Key `function.max_depth`: deepest nesting of calls of functions;
    /// deeper recursion ends with `E_LIMIT`. From 1 to
    /// [`FUNCTION_DEPTH_LIMIT`]; default `64`.
    #[serde(deserialize_with = "function_depth")]
    #[schemars(range(min = 1, max = 1024))]
    pub max_depth: u32,
}

/// Largest value of `function.max_depth`: calls of functions nest on the stack
/// of the executor, and a larger depth could overflow it before `E_LIMIT`.
pub const FUNCTION_DEPTH_LIMIT: u32 = 1024;

pub(super) fn function_depth<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<u32, D::Error> {
    let depth = u32::deserialize(deserializer)?;
    if (1..=FUNCTION_DEPTH_LIMIT).contains(&depth) {
        Ok(depth)
    } else {
        Err(serde::de::Error::custom(format!(
            "function.max_depth is from 1 to {FUNCTION_DEPTH_LIMIT}, found {depth}"
        )))
    }
}

impl Default for FunctionConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self { max_depth: 64 }
    }
}

/// Section `[fs]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct FsConfig {
    /// Key `fs.sharing_retry_ms`: time of retries after a sharing violation
    /// (Windows), in milliseconds. Default `2000`.
    pub sharing_retry_ms: u32,
}

impl Default for FsConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            sharing_retry_ms: 2000,
        }
    }
}

/// Section `[code]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct CodeConfig {
    /// Table `code.servers."<language>"`: language servers. Default
    /// `pyright-langserver --stdio` (Python), `typescript-language-server
    /// --stdio` (TypeScript and JavaScript), `gopls` (Go), `rust-analyzer`
    /// (Rust), `clangd` (C and C++).
    pub servers: IndexMap<String, LanguageServerConfig>,
    /// Key `code.servers_allow`: servers that may be started (`all`, `off` or
    /// a list of languages). Default `all`.
    pub servers_allow: ServerAllow,
    /// Key `code.server_idle`: time after which an unused server stops.
    /// Default `10m`.
    pub server_idle: DurationSetting,
    /// Key `code.server_retry`: time before a failed server is started again.
    /// Default `5m`.
    pub server_retry: DurationSetting,
    /// Key `code.max_servers`: servers running at the same time. Default `4`.
    pub max_servers: u32,
    /// Key `code.timeout`: time limit of a server request. Default `20s`.
    pub timeout: DurationSetting,
    /// Key `code.timeout_max`: largest time limit a command may request.
    /// Default `2m`.
    pub timeout_max: DurationSetting,
    /// Key `code.index_max_files`: largest number of files indexed for
    /// syntax analysis. Default `20000`.
    pub index_max_files: u32,
    /// Key `code.file_bytes_max`: largest file analysed. Default `1mib`.
    pub file_bytes_max: SizeSetting,
    /// Key `code.diagnostics_quiet`: time without new diagnostics after which
    /// diagnostics are considered complete (at least `50ms`). Default
    /// `1500ms`.
    pub diagnostics_quiet: DurationSetting,
}

impl Default for CodeConfig {
    /// Creates the default value.
    fn default() -> Self {
        let servers = [
            ("python", &["pyright-langserver", "--stdio"][..]),
            ("typescript", &["typescript-language-server", "--stdio"][..]),
            ("javascript", &["typescript-language-server", "--stdio"][..]),
            ("go", &["gopls"][..]),
            ("rust", &["rust-analyzer"][..]),
            ("c", &["clangd"][..]),
            ("cpp", &["clangd"][..]),
        ]
        .iter()
        .map(|(language, command)| ((*language).to_owned(), LanguageServerConfig::new(command)))
        .collect();
        Self {
            servers,
            servers_allow: ServerAllow::default(),
            server_idle: DurationSetting::from_secs(10 * 60),
            server_retry: DurationSetting::from_secs(5 * 60),
            max_servers: 4,
            timeout: DurationSetting::from_secs(20),
            timeout_max: DurationSetting::from_secs(120),
            index_max_files: 20_000,
            file_bytes_max: SizeSetting::from_mib(1),
            diagnostics_quiet: DurationSetting::from_millis(1500),
        }
    }
}

/// Table `[code.servers."<language>"]`: one language server.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct LanguageServerConfig {
    /// Program and arguments; the program is found in `PATH`.
    pub command: Vec<String>,
    /// Initialization options sent to the server. Default none.
    pub init: Option<Json>,
}

impl LanguageServerConfig {
    /// Server started with the given program and arguments.
    #[must_use]
    pub fn new(command: &[&str]) -> Self {
        Self {
            command: strings(command),
            init: None,
        }
    }
}

/// Section `[documents]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct DocumentsConfig {
    /// Key `documents.max_bytes`: largest structured document read. Default
    /// `256mib`.
    pub max_bytes: SizeSetting,
    /// Key `documents.yaml_version`: YAML version of documents without a
    /// directive (`1.1` or `1.2`). Default `1.2`.
    pub yaml_version: YamlVersion,
    /// Key `documents.xml_external_entities`: resolve external entities of XML
    /// documents. Default `false`.
    pub xml_external_entities: bool,
}

impl Default for DocumentsConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            max_bytes: SizeSetting::from_mib(256),
            yaml_version: YamlVersion::V1_2,
            xml_external_entities: false,
        }
    }
}

/// Section `[sql]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct SqlConfig {
    /// Key `sql.busy_timeout`: wait for a locked SQLite database. Default
    /// `5s`.
    pub busy_timeout: DurationSetting,
}

impl Default for SqlConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            busy_timeout: DurationSetting::from_secs(5),
        }
    }
}

/// Section `[programs]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct ProgramsConfig {
    /// Key `programs.catalogs`, variable `NURT_PROGRAMS_CATALOGS`: external
    /// catalogs of programs in the format `nurt-program-catalog/1`; without
    /// them the commands describe installed programs. Default empty.
    pub catalogs: Vec<CatalogSource>,
    /// Key `programs.index_dir`: directory of the program index. Default none:
    /// the cache directory of the user.
    pub index_dir: Option<String>,
    /// Key `programs.help_timeout`: time limit of reading the help of a
    /// program on request. Default `3s`.
    pub help_timeout: DurationSetting,
    /// Key `programs.sources_disabled`: sources of program information that
    /// are not used (`path`, `package`, `app`, `man`, `catalog`). Default
    /// empty.
    pub sources_disabled: Vec<ProgramSource>,
}

impl Default for ProgramsConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            catalogs: Vec::new(),
            index_dir: None,
            help_timeout: DurationSetting::from_secs(3),
            sources_disabled: Vec::new(),
        }
    }
}

/// Section `[http]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct HttpConfig {
    /// Key `http.proxy`, variable `NURT_HTTP_PROXY` (also `HTTP_PROXY`,
    /// `HTTPS_PROXY`, `NO_PROXY`): proxy of HTTP requests and Git fetches.
    /// Default none: the system setting.
    pub proxy: Option<String>,
}

/// Section `[git]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct GitConfig {
    /// Key `git.trash_refs`: keep deleted branches under `refs/nurt/trash/`.
    /// Default `false`.
    pub trash_refs: bool,
    /// Keys `git.hooks.*`.
    pub hooks: GitHooksConfig,
    /// Keys `git.ssh.*`.
    pub ssh: GitSshConfig,
    /// Keys `git.signing.*`.
    pub signing: GitSigningConfig,
    /// Keys `git.checkpoint.*`.
    pub checkpoint: GitCheckpointConfig,
    /// Keys `git.status.*`.
    pub status: GitStatusConfig,
    /// Keys `git.network.*`.
    pub network: GitNetworkConfig,
}

/// Section `[git.hooks]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct GitHooksConfig {
    /// Key `git.hooks.timeout`: time limit of a repository hook. Default
    /// `10m`.
    pub timeout: DurationSetting,
}

impl Default for GitHooksConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            timeout: DurationSetting::from_secs(10 * 60),
        }
    }
}

/// Section `[git.ssh]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct GitSshConfig {
    /// Key `git.ssh.known_hosts`: verification of host keys (`strict` or
    /// `accept_new`). Default `strict`.
    pub known_hosts: KnownHosts,
    /// Key `git.ssh.identity_files`: private key files. Default empty: the
    /// standard identity files of the user.
    pub identity_files: Vec<String>,
}

/// Section `[git.signing]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct GitSigningConfig {
    /// Key `git.signing.key_file`: key file for signing commits when the
    /// repository configuration does not name one. Default none.
    pub key_file: Option<String>,
    /// Key `git.signing.openpgp_source`: the only holder of the secret key
    /// used for OpenPGP signatures (`gpg_agent` or `key_file`). Default none:
    /// gpg-agent first, then the key file.
    pub openpgp_source: Option<OpenPgpSource>,
}

/// Section `[git.checkpoint]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct GitCheckpointConfig {
    /// Key `git.checkpoint.keep`: checkpoints kept per repository. Default
    /// `50`.
    pub keep: u32,
}

impl Default for GitCheckpointConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self { keep: 50 }
    }
}

/// Section `[git.status]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct GitStatusConfig {
    /// Key `git.status.limit`: entries listed by `git.status` before paging.
    /// Default `200`.
    pub limit: u32,
}

impl Default for GitStatusConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self { limit: 200 }
    }
}

/// Section `[git.network]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct GitNetworkConfig {
    /// Key `git.network.timeout`: time limit of a network operation. Default
    /// `5m`.
    pub timeout: DurationSetting,
}

impl Default for GitNetworkConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            timeout: DurationSetting::from_secs(5 * 60),
        }
    }
}

/// Section `[verify]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct VerifyConfig {
    /// Key `verify.history_max`: test runs kept for comparison. Default `50`.
    pub history_max: u32,
}

impl Default for VerifyConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self { history_max: 50 }
    }
}

/// Section `[ext]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct ExtConfig {
    /// Key `ext.dir`, variable `NURT_EXT_DIR`: directory of extensions.
    /// Default none: `ext` in the configuration directory.
    pub dir: Option<String>,
    /// Key `ext.native`: allow native extension libraries besides WebAssembly.
    /// Default `false`.
    pub native: bool,
}

/// Section `[service]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct ServiceConfig {
    /// Key `service.mode`: installation mode of the service (`user` or
    /// `system`). Default `user`.
    pub mode: ServiceMode,
}

/// Section `[state]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct StateConfig {
    /// Key `state.dir`, variable `NURT_STATE_DIR`: state directory. Default
    /// none: the state directory of the operating system.
    pub dir: Option<String>,
}

/// Section `[log]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct LogConfig {
    /// Key `log.level`, variable `NURT_LOG`: level of diagnostic logs
    /// (`error`, `warn`, `info`, `debug`, `trace`). Default `warn`.
    pub level: LogLevel,
}

/// Section `[privilege]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct PrivilegeConfig {
    /// Key `privilege.default`: value of the call parameter `privilege` when
    /// a call does not give it; the embedding engine may set it. Default
    /// `account`.
    pub default: Privilege,
    /// Key `privilege.allowed`: when `false`, `elevated` and `auto` end with
    /// `E_PRIVILEGE` and the reason `disabled_by_configuration`; the switch
    /// with which the embedding engine applies its policy. Default `true`.
    pub allowed: bool,
    /// Key `privilege.backends`: allowed elevation backends in order of
    /// trial (`self`, `broker`, `sudo`, `doas`, `run0`). Default none: the
    /// list of the system, `["self", "broker", "sudo", "doas", "run0"]` on
    /// Linux, `["self", "broker", "sudo"]` on macOS and `["self", "broker"]`
    /// on Windows.
    pub backends: Option<Vec<String>>,
    /// Key `privilege.group`: group allowed to connect to the service
    /// `nurt-elevation`. Default none: `sudo` or `wheel` on Linux, `admin` on
    /// macOS.
    pub group: Option<String>,
}

impl Default for PrivilegeConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            default: Privilege::Account,
            allowed: true,
            backends: None,
            group: None,
        }
    }
}

/// Section `[session]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct SessionConfig {
    /// Key `session.id`, variable `NURT_SESSION`: session identifier recorded
    /// in the log. Default none.
    pub id: Option<String>,
    /// Key `session.ttl`: time without calls after which session settings
    /// expire. Default `24h`.
    pub ttl: DurationSetting,
    /// Key `session.prompt`: format of the left prompt of the interactive
    /// session, text with placeholders in braces such as `{dir}`, `{git}`,
    /// `{code}`, `{time}`, `{user}` and `{host}`. Default none: the prompt
    /// of the product with the base directory.
    pub prompt: Option<String>,
}

impl Default for SessionConfig {
    /// Creates the default value.
    fn default() -> Self {
        Self {
            id: None,
            ttl: DurationSetting::from_secs(24 * 3600),
            prompt: None,
        }
    }
}

/// Section `[mcp]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[non_exhaustive]
pub struct McpConfig {
    /// Key `mcp.notify_jobs`: when `true`, the MCP server sends the events
    /// `job.started` and `job.finished` of the jobs of a session to that
    /// session as `notifications/message` (logger `nurt.job`, level
    /// `notice`), also after the call that started the job has ended.
    /// Default `true`.
    pub notify_jobs: bool,
}

impl Default for McpConfig {
    /// Builds the section with the delivery of the job events turned on.
    fn default() -> Self {
        Self { notify_jobs: true }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
