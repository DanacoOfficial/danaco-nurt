<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/configuration.md -->
<!-- Responsibility:   Documents Configuration `nurt-config/1`. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Configuration `nurt-config/1`

Danaco Nurt reads its configuration from TOML files, environment variables
and run-time settings at seven levels of precedence. The machine-readable form
of the format is the JSON Schema `spec/schemas/nurt-config-1.schema.json`,
generated from the Rust type `nurt_contracts::config::Config`. Example files are in `spec/golden/config/`;
`spec/golden/config/defaults.toml` lists every key with its default.

## 1. Files

A configuration file is a TOML document. Tables correspond to the sections
below, and every key is optional: an empty file is the built-in
configuration.

| System | System file | User file | State directory |
|---|---|---|---|
| Linux | `/etc/nurt/nurt.toml` | `$XDG_CONFIG_HOME/nurt/nurt.toml` (by default `~/.config/nurt/nurt.toml`) | `$XDG_STATE_HOME/nurt/` |
| macOS | `/Library/Application Support/Nurt/nurt.toml` | `~/Library/Application Support/Nurt/nurt.toml` | `~/Library/Application Support/Nurt/` |
| Windows | `%PROGRAMDATA%\Nurt\nurt.toml` | `%APPDATA%\Nurt\nurt.toml` | `%LOCALAPPDATA%\Nurt\` |

A project file is named `.nurt.toml` and lies in the project directory. The
recipes saved by the command `recipe` are not configuration: they are kept in
`recipes.toml` in the directory of the user file and in `.nurt.recipes.toml`
of the project, in the format of [`recipes.md`](recipes.md). The
variable `NURT_CONFIG` names one more file. An application that embeds the
library may pass a configuration in JSON when it opens the engine
(`nurt_engine_open`); it is applied at the level of the `NURT_CONFIG` file,
after that file.

## 2. Levels and precedence

| Level | Identifier | Source |
|---|---|---|
| 1 | `builtin` | built-in defaults |
| 2 | `system` | system file |
| 3 | `user` | user file |
| 4 | `project` | `.nurt.toml` of the project |
| 5 | `config_file` | file named by `NURT_CONFIG`; configuration of an embedding application |
| 6 | `environment` | `NURT_*` variables, read when the process starts |
| 7 | `runtime` | invocation parameters, request options, `trash.limits` |

A higher level overrides a lower one, key by key:

- tables merge: a key set at a higher level replaces only that key;
- scalars and arrays are replaced as a whole (an array is never appended);
- layers of the same level are applied in the order in which they are read.

The level that set each key is recorded. It is reported, for example, by
`log.status` for the effective trash limits.

A key that the format does not define is ignored and reported to the
caller as the notable effect `unknown_config_key` with the key and its file,
once for each session; a value that does not match the type of its key is an error that
names the key, the level and the file.

## 3. Project files and trust

A project file comes from a repository and is not trusted. It may set only:

| Keys | Condition |
|---|---|
| `scope.base`, `scope.project_roots` | always |
| `report.*`, `run.*` | always |
| `trash.*` | only for a trusted project |

A project is trusted when its directory is listed in `scope.trusted_projects`.
The list can be set in the system file, the user file, the `NURT_CONFIG` file
(or the configuration of an embedding application) and the variable
`NURT_TRUSTED_PROJECTS`. It cannot be set in a project file or at run time,
so that neither a repository nor a request can grant trust.

Keys that are not applied are reported with these notable codes:

| Key | Level | Notable code |
|---|---|---|
| `scope.trust*` | project, runtime | `trust_config_ignored` |
| `service.*` | project | `trust_config_ignored` |
| `privilege.*` | project | `trust_config_ignored` |
| `trash.*` | project that is not trusted | `trash_config_ignored` |
| any other key outside the list above | project | `project_config_ignored` |

The rule is available to implementations as the pure function
`nurt_contracts::config::allowed_at(level, key)`.

## 4. Protection floors

`nurt-log.floor.max_ops` and `nurt-trash.floor.max_age` are the lowest step and
age limits of the trash. A lower effective value, from any level, is raised
to the floor and the change is noted in `log.status`; `unlimited` is
above every floor. Values that come from a project file are raised to at
least 10 steps and 5 minutes even when no floor is set. Floors are normally
set by an administrator (system file) or by an embedding application when it
opens the engine; a floor can only raise protection: when several levels set
the same floor, the highest value wins, whatever the precedence of the levels,
so that a user file cannot lower a floor set in the system file.

## 5. Values

| Type | Syntax | Examples |
|---|---|---|
| duration | digits followed by `ms`, `s`, `m`, `h`, `d` or `w`, also combined; no bare numbers | `"1500ms"`, `"30m"`, `"1h30m"` |
| size | number with `b`, `kb`, `mb`, `gb`, `tb` (powers of 1000) or `kib`, `mib`, `gib`, `tib` (powers of 1024); a fraction is allowed; an integer means bytes | `"256mib"`, `"1.5tb"`, `4096` |
| percentage | number with up to two decimal places followed by `%` | `"15%"`, `"12.5%"` |
| step limit | integer `1` to `100000`, or `"unlimited"`; `0` is not accepted | `30`, `"unlimited"` |
| age limit | duration from `10s` to `365d`, or `"unlimited"` | `"24h"` |
| size budget | size of at least `1mib`, percentage of the volume capacity (`1%` to `90%`), percentage of the free space including trash data (`1%free` to `100%free`), or `"unlimited"` | `"20gib"`, `"10%"`, `"50%free"` |
| byte limit | size or `"unlimited"` | `"unlimited"` |
| size or percentage | size, or percentage of the volume capacity | `"5gib"`, `"15%"` |

Units are written in lower case. When the configuration is written back (for
example by `nurt_engine_config_get`), durations and sizes use the largest
unit that represents the value exactly: `"120s"` is written as `"2m"`,
`"24h"` as `"1d"`.

## 6. Environment variables

| Variable | Key | Value |
|---|---|---|
| `NURT_CONFIG` | — | path of an additional configuration file |
| `NURT_SYNTAX` | `syntax.variant` | text |
| `NURT_SYNTAX_TOLERANT` | `syntax.tolerant` | boolean |
| `NURT_CORRECTION` | `correction.enabled` | boolean |
| `NURT_BASE` | `scope.base` | text |
| `NURT_PROJECT_ROOTS` | `scope.project_roots` | list |
| `NURT_TRUSTED_PROJECTS` | `scope.trusted_projects` | list |
| `NURT_TRASH` | `nurt-trash.enabled` | boolean |
| `NURT_TRASH_ANCHORS` | `nurt-trash.anchors` | list |
| `NURT_LOG_MAX_OPS` | `nurt-log.max_ops` | text |
| `NURT_TRASH_MAX_AGE` | `nurt-trash.max_age` | text |
| `NURT_TRASH_MAX_SIZE` | `nurt-trash.max_size` | text |
| `NURT_TRASH_MAX_OP_SIZE` | `nurt-trash.max_op_size` | text |
| `NURT_TRASH_OVERSIZE` | `nurt-trash.oversize` | text |
| `NURT_TRASH_OVERWRITE` | `nurt-trash.overwrite` | text |
| `NURT_TRASH_NETWORK` | `nurt-trash.volumes.network` | boolean |
| `NURT_TRASH_REMOVABLE` | `nurt-trash.volumes.removable` | boolean |
| `NURT_SPACE_RESERVE` | `space.reserve` | text |
| `NURT_SPACE_SOFT` | `space.soft` | text |
| `NURT_SPACE_POLL_MS` | `space.poll_ms` | integer |
| `NURT_RUN_TIMEOUT` | `run.timeout` | text |
| `NURT_RUN_WAIT` | `run.wait` | text |
| `NURT_RUN_DENIED_SHELLS` | `run.denied_shells` | list |
| `NURT_LANGUAGE` | `output.language` | text |
| `NURT_COLOR` | `output.color` | text |
| `NURT_RESULTS_DIR` | `output.results_dir` | text |
| `NURT_MAX_RECORDS` | `limits.max_records` | integer |
| `NURT_THREADS` | `limits.threads` | integer |
| `NURT_PROGRAMS_CATALOGS` | `programs.catalogs` | list |
| `NURT_HTTP_PROXY` | `http.proxy` | text |
| `NURT_EXT_DIR` | `ext.dir` | text |
| `NURT_STATE_DIR` | `state.dir` | text |
| `NURT_LOG` | `log.level` | text |
| `NURT_SESSION` | `session.id` | text |

Booleans are `1`, `true`, `yes`, `on`, `0`, `false`, `no` or `off` (in any
case). Lists are separated by `:` (`;` on Windows); empty items are skipped.
Text is converted by the type of the key, so `NURT_LOG_MAX_OPS=unlimited`
and `NURT_LOG_MAX_OPS=30` are both valid. The HTTP client also honours
the standard variables `HTTP_PROXY`, `HTTPS_PROXY` and `NO_PROXY`. Other
variables are ignored.

## 7. Keys

"None" in the default column means that the key is not set and the
behaviour in the meaning column applies.

### 7.1 `[syntax]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `syntax.variant` | `a`, `b`, `c` | `a` | notation variant of the text form |
| `syntax.tolerant` | boolean | `true` | also accept the notation of the other variants |

### 7.2 `[correction]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `correction.enabled` | boolean | `true` | correction of the written form of programs |
| `correction.max_read` | integer | `8` | correction budget of programs that only read |
| `correction.max_effect` | integer | `4` | correction budget of programs that change something |
| `correction.require_first_char` | boolean | `true` | fuzzy correction of names keeps the first character |
| `correction.candidates_ttl` | duration | `10m` | lifetime of candidates that can be accepted after an ambiguous program |
| `correction.auto_accept` | `none`, `case_only` | `none` | ambiguous programs that run without `accept`; `case_only` runs a program whose only candidate differs from the written program by the letter case of command names, and the report names the correction |

### 7.3 `[scope]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `scope.base` | path | none | absolute directory for relative paths |
| `scope.project_roots` | list of paths | `[]` | project directories; changes outside them are reported as `outside_project` |
| `scope.trusted_projects` | list of paths | `[]` | projects whose `.nurt.toml` may change `trash.*` (section 3) |
| `scope.approve_targets` | integer | `5000` | number of targets, summed over the program, from which the report gets the entry `target_count_high`; the change is applied; `0` turns the check off; not a key of a project file |
| `scope.approve_bytes` | size | `10gib` | size of a change (the larger of the sizes before and after, summed over the targets) from which the report gets the entry `target_count_high`; the change is applied; `0` turns the check off; not a key of a project file |
| `scope.zones` | boolean | `true` | the rule of the zones of risk: a critical command and an operation with elevated rights need an approval whatever their size; `false` turns the approval off; not a key of a project file |

The thresholds `scope.approve_targets` and `scope.approve_bytes` do not stop a change: the executor adds the targets and the bytes of every effect of the program or script, and the effect that brings the sum to a threshold is applied and gets the entry `target_count_high` in `notable`, with `count` (the targets of the program) and `detail` (the sum and the threshold). An effect that the rule of the zones holds back is not applied: the status is `planned`, the report lists the planned changes of that effect and `error` is `E_APPROVAL_REQUIRED` with the problem `approval_required`; `error.details` holds `command`, `zone`, `reason`, `targets` and `bytes` (the sum of the program including the stopped effect), `effect_targets`, `effect_bytes`, `approve_targets`, `approve_bytes` and `approve`, the ways to repeat the program with an approval: the call option `approve: true` (command line `--approve`) or the variable `NURT_APPROVE` set to `1` for the call; `error.fix` holds the same program. A host can also set the extension `ApprovalPolicy::Granted` of the executor; the extension wins over the option, and the option, also an explicit `approve: false`, over the variable. Effects of the program that were applied before the stopped one stay applied, except in a control construct, which is rolled back as a whole. A target counts once, and so do the files and directories below a removed directory that the change reports. A program with `preview: true` is never stopped. The command `erase` is counted like any other effect and is a critical command (see the zones of risk). The variable is not a configuration key: it is read from the environment of the call only, and a configuration file cannot set it.

#### Zones of risk

With `scope.zones = true` (the default) the approval does not depend on the size alone. The rule is deterministic and reads its facts from the list of the critical commands, from the plan of the effect and from the call options. Whatever its size, a program needs an approval when it

- runs a critical command: a change outside the host that cannot be undone or a destruction of data that `undo` does not restore. The list is `git.push` with `force` set to `true`, `yes` or `lease`, with `force_with_lease` or with `delete: true`, and `disks.format`, `disks.partition`, `directory.remove`, `power.shutdown` and `erase` in every call, so a call of `erase` without `preview` needs the approval, and `confirm` of `erase` only binds the call to a known set of targets. Any other command, also one whose `effect` in the catalog is `external` or whose `reversibility` is `irreversible` (a plain `git.push`, `package.install`, `mount`, `trash.purge`), needs no approval for its class; its report marks what cannot be undone;
- runs with elevated rights: `privilege: elevated` or `as_user` in the call or on the stage, and the elevated run of `privilege: auto`;
- replaces or removes content that the trash would not keep: the plan marks the target with `too_large_for_trash`, `trash_inactive`, `no_space_for_copy`, `network_volume` or `removable_volume`;
- changes a database without a copy that `undo` could put back: the plan of `db.sql` has the mark `database`, for example for `DROP TABLE` or for a table with triggers. A change that the copy covers needs no approval.

Where a change writes does not matter: a write, a removal or a move outside the project, in the home directory or in a system directory runs without an approval below the thresholds, is recorded in the log and is reversed by `undo`; the report marks a target in a system directory (`system_path`) or outside the project (`outside_project`). The command `erase` is on the list of the critical commands: it removes its targets permanently in one approved call and reports the absolute paths of what it removed.

Without the approval the answer is the same as for a threshold: the status `planned`, the plan of the effect and the error `E_APPROVAL_REQUIRED` with a `fix` that holds the same program. `error.message` states the zone and the reason in one line, for example `` git.push needs approval (zone: approval): critical command `git.push`; the change cannot be undone ``, and `error.details` holds `zone` (`free` for a threshold, `approval` for the rule of the zones), `reason` (the same line without the command) and the fields of the thresholds. A project file cannot set `scope.zones`: a repository cannot switch the rule off.

### 7.4 `[nurt-trash]` and `[nurt-log]`

`[nurt-trash]` holds the keeping of previous content in the trash (`nurt.trash`): retention by age and size, the age floor and the volumes. `[nurt-log]` holds the steps of the operation log (`nurt.log`) that `undo` can reverse: the step limit, its floor and the sessions. Release 0.1.9 and earlier used one section `[journal]` for both; a key of that section is a configuration error whose message names the new key (for example `journal.max_ops` → `nurt-log.max_ops`, `journal.max_age` → `nurt-trash.max_age`). The variables `NURT_JOURNAL_*` became `NURT_TRASH_*` and `NURT_LOG_MAX_OPS`.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `nurt-trash.enabled` | boolean | `true` | record changes in the trash |
| `nurt-log.max_ops` | step limit | `30` | number of recent changing operations that can be undone |
| `nurt-trash.max_age` | age limit | `24h` | how long previous content is kept |
| `nurt-trash.max_size` | size budget | `10%` | size budget per volume; the space reserve always applies |
| `nurt-trash.max_size_min` | size | `2gib` | lower clamp of percentage budgets |
| `nurt-trash.max_size_max` | size | `50gib` | upper clamp of percentage budgets |
| `nurt-trash.max_size_total` | byte limit | `unlimited` | budget summed over all volumes |
| `nurt-trash.max_op_size` | byte limit | `unlimited` | limit of a single operation |
| `nurt-trash.oversize` | `skip`, `keep` | `skip` | operation larger than the budget: done without keeping previous content (reported as irreversible), or kept above the budget |
| `nurt-trash.age_clock` | `wall`, `active` | `wall` | entries age in wall-clock time, or only while the computer runs |
| `nurt-log.floor.max_ops` | step limit | none | lowest step limit (section 4) |
| `nurt-trash.floor.max_age` | age limit | none | lowest age limit (section 4) |
| `nurt-trash.pin_max_age` | duration | `24h` | default duration of `trash.pin` |
| `nurt-log.session_idle` | duration | `4h` | time without an operation after which a session counts as ended; the newest entries of a session that has not ended are exempt from `nurt-log.max_ops` and `nurt-trash.max_age` |
| `nurt-log.session_max_ops` | step limit | `500` | number of the newest entries of a session that has not ended which are exempt; the older ones expire by the limits |
| `nurt-trash.overwrite` | `exchange`, `clone_or_copy` | `exchange` | keeping overwritten files |
| `nurt-log.count_undo_as_op` | boolean | `true` | an undo counts as a step |
| `nurt-log.history_keep` | integer | `1000` | expired entries whose metrics are kept for `history` |
| `nurt-trash.dir_name` | text | `.nurt` | directory that holds `nurt.log` and `nurt.trash` on a volume without the system directories of `nurt setup` |
| `nurt-trash.anchors` | list of paths | `[]` | directories that hold `nurt.log` and `nurt.trash` instead of the system directories and the highest writable directory of a volume: the trash of a volume lies in the first listed directory on it, a volume without one keeps no trash, the command log lies in the first listed directory on the volume of the state directory, otherwise in the state directory; test harnesses and sandboxes keep their changes apart from the trash of the account with it: such an instance shares the state directory of the account but reads its trash directories from the listed directories, so it neither uses nor records a trash directory of the account in `volumes.json` and never moves the sequence and the index of the account |
| `nurt-trash.volumes.network` | boolean | `false` | keep a trash on network volumes |
| `nurt-trash.volumes.removable` | boolean | `false` | keep a trash on removable volumes |
| `nurt-trash.volume` | table by mount point | empty | settings of one volume: `enabled`, `reserve`, `soft`, `max_ops`, `max_age`, `max_size`; absent keys are inherited |

### 7.5 `[space]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `space.reserve` | size or percentage | `15%` | free space that the trash never takes |
| `space.reserve_min` | size | `5gib` | lower clamp of a percentage reserve |
| `space.reserve_max` | size | `50gib` | upper clamp of a percentage reserve |
| `space.soft` | size or percentage | none: reserve plus the larger of 5 % and 2 GiB, no more than reserve plus 20 GiB | threshold at which the service starts releasing trash data |
| `space.margin` | size or percentage | none: the smaller of 1 % and 1 GiB | margin above the reserve |
| `space.warn_below` | size or percentage | `1gib` | free space of the volume of a write that is considered low: when the write leaves less than this free on the volume (after the quota of the account, when `space.quota_aware`), the report carries the note `low_space` of the severity `warning`; the write is applied; `0` turns the note off |
| `space.poll_ms` | integer | `250` | period of free space measurement, in milliseconds |
| `space.poll_fast_ms` | integer | `50` | measurement period near a threshold, in milliseconds |
| `space.heartbeat_ms` | integer | `500` | heartbeat period of the service, in milliseconds |
| `space.heartbeat_max_age_ms` | integer | `2000` | age after which a heartbeat is stale, in milliseconds |
| `space.sync_budget_ms` | integer | `1500` | budget of synchronous release before a write, in milliseconds |
| `space.settle_ms` | integer | `1000` | wait for free space to grow after a release, in milliseconds |
| `space.quota_aware` | boolean | `true` | take quotas of the account into account |
| `space.volume_probe_ms` | integer | `1500` | time limit for asking the recorded volumes at start, in milliseconds; a volume that does not answer in time is skipped for the session |

### 7.6 `[run]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `run.timeout` | duration | `0s` | time limit of a program; `0s` is no limit, so a program that outlives `run.wait` continues as a job until it ends, and only a `timeout` given to the call limits it |
| `run.wait` | duration | `3s` | time to wait in the foreground before a program continues in the background |
| `run.idle_timeout` | duration | `60s` | time without output and processor activity after which a program is reported as stalled |
| `run.kill_grace` | duration | `5s` | time between the termination request and killing the process group |
| `run.env_defaults` | table of text | `PYTHONUTF8="1"`, `PYTHONIOENCODING="utf-8"`, `NO_COLOR="1"`, `TERM="dumb"`, `GIT_TERMINAL_PROMPT="0"`, `PAGER="cat"`, `GIT_PAGER="cat"`, `DEBIAN_FRONTEND="noninteractive"` | variables added to the environment of every program |
| `run.track_changes` | `auto`, `scan`, `events`, `none` | `auto` | detection of file changes made by a program |
| `run.track_ignore` | list of names | `[".git"]` | names excluded from change detection |
| `run.preimage` | `auto`, `off` | `auto` | keep previous content of declared and watched files before a program runs |
| `run.preimage_budget` | duration | `1500ms` | time budget of keeping previous content |
| `run.preimage_max_entries` | integer | `20000` | largest number of files kept |
| `run.preimage_copy_max` | size | `256mib` | largest amount copied when cloning is not available |
| `run.preimage_exclude` | list of names | `node_modules`, `.git`, `target`, `build`, `dist`, `.venv`, `__pycache__` | names never kept |
| `run.irreversible_patterns` | list of patterns | `[]` | argument patterns added to the built-in table of programs with effects outside the computer; tokens are separated by spaces, `*` matches any token, `a\|b` matches alternatives; the built-in table cannot be removed |
| `run.parallel` | integer | `1` | default number of batches run at the same time |
| `run.spool_max` | byte limit | `1gib` | largest output kept per program: its first part and, up to a quarter of the limit (at most 64 MiB), its last part; the bytes between them are omitted, marked with a line `[... N bytes omitted ...]` in the spool file and reported with the note `spool_limit`; the counters and the hash cover all output; `unlimited` keeps everything and can be set at any level, including the run-time level for one run |
| `run.supervisor` | `auto`, `none` | `auto` | supervision of programs that continue in the background after the command line exits; `none` allows background programs only inside a long-lived process |
| `run.waits_threshold` | duration | `3s` | waiting time above which a program is listed among the waits of a checked program |
| `run.max_wait` | duration | `10m` | longest time one call of `jobs` waits for jobs (`wait` with `until`); a longer `wait` is shortened to it and the result carries a note |
| `run.denied_shells` | list of names | `["bash", "sh", "dash", "ash"]` | shells that `run` does not start, by the name of the program without its directory and `.exe`; a run of one of them (`run ["bash", "-c", "…"]`, a script `run ["sh", "build.sh"]`, `shell: bash`, also after `env`, `sudo`, `doas`, `nice`, `nohup`, `timeout`, `stdbuf`, `setsid`, `time`) is refused with `E_SHELL_DENIED` before anything runs, and `fix` holds the program of Nurt that replaces the line when the correction has one; Nurt replaces these shells; `[]` allows every shell |
| `run.shell_undo` | `true`, `false` | `true` | `nurt sh` and `nurt bash` record a script or a command line (`-c`) as one entry of the log, so that one `undo` restores the files it changed, and `nurt node` records a JavaScript program; the links `sh`, `bash` and `node` to the executable do the same; an interactive shell, the shell of the system (`/bin/sh` or `/bin/bash` is the executable) and a run inside a program `run` of Nurt are not recorded; the environment variables `NURT_SHELL_TRASH=off` and `NURT_NODE_UNDO=off` turn the record off for one run |

### 7.7 `[output]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `output.language` | `en`, `pl` | `en` | language of messages and help |
| `output.color` | `auto`, `always`, `never` | `auto` | colours for people |
| `output.head` | integer | `0` | first lines of program output kept in the record of a run; `0` is no limit of lines |
| `output.tail` | integer | `0` | last lines of program output kept in the record of a run; `0` is no limit of lines |
| `output.max_bytes` | integer | `1048576` | bytes of text of one program output stream kept in the record of a run (the whole output stays in the spool file); `0` is no limit |
| `output.budget_chars` | integer | `4000` | characters of the text of a response; a text up to the budget is given whole, a longer text is cut at the end of a line, ends with `more: next` and is continued by `next` (the following budget) or `next all` (the rest); the call parameter `budget_chars` overrides it; `0` is no limit |
| `output.first_chars` | integer | none | the earlier name of `output.budget_chars`; when set, it takes the place of the budget |
| `output.spool_ttl` | duration | `1h` | lifetime of files with complete program output |
| `output.results_dir` | path | none: `results` in the state directory | directory of complete results saved to files |

### 7.8 `[report]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `report.mass_threshold` | integer | `200` | targets from which an operation is reported as a bulk operation |
| `report.diff_max_hunks` | integer | `20` | hunks in the sample of differences |
| `report.diff_max_lines` | integer | `200` | lines in the sample of differences |
| `report.notable.mass_files` | integer | `100` | deleted files from which `mass_delete` is reported |
| `report.notable.mass_bytes` | size | `1gib` | deleted bytes from which `mass_delete` is reported |
| `report.notable.mass_ratio` | number | `0.8` | share of a directory deleted from which `mass_delete` is reported |
| `report.notable.shrink_ratio` | number | `0.5` | share of its size by which a file of at least 1 KiB shrinks from which `size_shrunk` is reported |
| `report.notable.per_file_repl` | integer | `100` | replacements in one file from which `many_per_file` is reported |
| `report.notable.targets_high` | integer | `500` | targets from which `target_count_high` is reported |

### 7.8a `[continuation]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `continuation.max_age` | duration | `1h` | a continuation older than this expires |
| `continuation.max_count` | integer | `50` | most continuations kept; the oldest is removed first |
| `continuation.max_size` | size | `256mib` | most space of all kept results; the oldest is removed first |

Kept results live in the `results` area of the state directory, outside the
trash, and are removed at the end of the session of the console or by these
limits.

### 7.9 `[text]`, `[limits]`, `[fs]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `text.legacy_encodings` | list | `windows-1250`, `ibm852`, `iso-8859-2`, `windows-1252` | legacy encodings considered, in order, when a file is not valid UTF-8 |
| `text.new_file_line_ending` | `lf`, `crlf` | `lf` | line ending of new files |
| `limits.max_records` | integer | `5000000` | largest number of records held in memory by one stage; more is an error (`E_LIMIT`), never a silent cut |
| `limits.max_file_bytes_text` | size | `1gib` | largest file read as text |
| `limits.threads` | integer | none: number of processor cores | worker threads |
| `fs.sharing_retry_ms` | integer | `2000` | time of retries after a sharing violation (Windows), in milliseconds |

### 7.9a `[loop]`, `[function]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `loop.max_iterations` | integer | `10000` | largest number of iterations of a `repeat` or `while` without `limit` (an explicit `limit` replaces both loop keys); reaching it ends `repeat` with `E_LIMIT` (`E_ROLLED_BACK` with the cause `E_LIMIT` when the changes of the loop are rolled back) and `while` normally, and the report says so |
| `loop.max_time` | duration | `10m` | longest time of a `repeat` or `while` without `limit`, with the same outcome |
| `function.max_depth` | integer, 1 to 1024 | `64` | deepest nesting of calls of functions defined with `define`; deeper recursion ends with `E_LIMIT` |

### 7.10 `[code]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `code.servers` | table by language | `python`: `pyright-langserver --stdio`; `typescript`, `javascript`: `typescript-language-server --stdio`; `go`: `gopls`; `rust`: `rust-analyzer`; `c`, `cpp`: `clangd` | language servers; each entry has `command` (program and arguments, found in `PATH`) and optional `init` (initialization options) |
| `code.servers_allow` | `all`, `off` or list of languages | `all` | servers that may be started |
| `code.server_idle` | duration | `10m` | time after which an unused server stops; a server also stops when its project root no longer exists and when the Nurt process ends |
| `code.server_retry` | duration | `5m` | time before a failed server is started again |
| `code.max_servers` | integer | `4` | servers running at the same time |
| `code.timeout` | duration | `20s` | time limit of a server request |
| `code.timeout_max` | duration | `2m` | largest time limit a command may request |
| `code.index_max_files` | integer | `20000` | largest number of files indexed for syntax analysis |
| `code.file_bytes_max` | size | `1mib` | largest file analysed |
| `code.diagnostics_quiet` | duration | `1500ms` | time without new diagnostics after which diagnostics are complete (at least `50ms`) |

### 7.11 `[documents]`, `[sql]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `documents.max_bytes` | size | `256mib` | largest structured document read |
| `documents.yaml_version` | `1.1`, `1.2` | `1.2` | YAML version of documents without a directive |
| `documents.xml_external_entities` | boolean | `false` | resolve external entities of XML documents |
| `sql.busy_timeout` | duration | `5s` | wait for a locked SQLite database |
| `sql.lock_timeout` | duration | `15s` | wait of `db.sql` and `db.restore` for a locked table of PostgreSQL or MySQL; MySQL counts whole seconds |
| `sql.copy_max` | size | `256mib` | largest table, in bytes of rows, whose rows a change with `db.sql` copies for `undo`; a larger one is refused with `E_LIMIT` before it is changed; the copy passes through memory |

### 7.12 `[programs]`, `[http]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `programs.catalogs` | list of paths or tables `{ path, priority, enabled }` | `[]` | external catalogs of programs in the format `nurt-program-catalog/1`; without them the commands describe installed programs |
| `programs.index_dir` | path | none: cache directory of the user | directory of the program index |
| `programs.help_timeout` | duration | `3s` | time limit of reading the help of a program on request |
| `programs.sources_disabled` | list of `path`, `package`, `app`, `man`, `catalog` | `[]` | sources of program information that are not used |
| `http.proxy` | URL | none: system setting | proxy of HTTP requests and Git fetches |

### 7.13 `[git]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `git.trash_refs` | boolean | `false` | keep deleted branches under `refs/nurt/trash/` |
| `git.hooks.timeout` | duration | `10m` | time limit of a repository hook |
| `git.ssh.known_hosts` | `strict`, `accept_new` | `strict` | verification of SSH host keys |
| `git.ssh.identity_files` | list of paths | `[]`: standard identity files | private key files |
| `git.signing.key_file` | path | none | OpenPGP secret key file, imported into a temporary GnuPG home directory for signing commits when the repository configuration does not name a key held by `gpg-agent` |
| `git.signing.openpgp_source` | `gpg_agent`, `key_file` | none: gpg-agent, then the key file | the only holder of the secret key used for OpenPGP signatures; GnuPG (`gpg.openpgp.program` or `gpg.program`) makes the signature in both cases |
| `git.checkpoint.keep` | integer | `50` | checkpoints kept per repository |
| `git.status.limit` | integer | `200` | entries listed by `git.status` before paging |
| `git.network.timeout` | duration | `5m` | time limit of a network operation |

The configuration of a Git repository (for example `user.signingKey`,
`commit.gpgSign`, `http.proxy`, `core.*`) applies as in Git; the keys above
cover only what Git does not define.

### 7.14 `[verify]`, `[ext]`, `[service]`, `[state]`, `[log]`, `[session]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `verify.history_max` | integer | `50` | test runs kept for comparison |
| `ext.dir` | path | none: `ext` in the configuration directory | directory of extensions |
| `ext.native` | boolean | `false` | allow native extension libraries besides WebAssembly |
| `service.mode` | `user`, `system` | `user` | installation mode of the background service; `user` runs for the account (on Linux with lingering enabled), `system` is recommended for servers |
| `state.dir` | path | none: state directory of the operating system | state directory |
| `log.level` | `error`, `warn`, `info`, `debug`, `trace` | `warn` | level of diagnostic logs |
| `session.id` | text | none | session identifier recorded in the trash |
| `session.ttl` | duration | `24h` | time without calls after which session settings (for example limits set by `trash.limits` for a session) expire |
| `session.prompt` | text | none: the prompt of the product with the base directory | format of the left prompt of the interactive session; placeholders in braces: `{dir}`, `{dirname}`, `{git}`, `{code}`, `{time}`, `{user}`, `{host}`, `{jobs}`, `{sigil}`, `{shell}`, `{nl}` and colours; `prompt "<format>"` in the session or in `init.nurt` overrides it |

### 7.15 `[privilege]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `privilege.default` | `account`, `elevated`, `auto` | `account` | value of the call parameter `privilege` when a call does not give it; the embedding engine may set it |
| `privilege.allowed` | boolean | `true` | when `false`, `elevated` and `auto` end with `E_PRIVILEGE` and the reason `disabled_by_configuration`; the switch with which the embedding engine applies its policy |
| `privilege.backends` | list of `self`, `broker`, `sudo`, `doas`, `run0` | none: the list of the system | allowed backends in order of trial; the list of the system is `["self", "broker", "sudo", "doas", "run0"]` on Linux, `["self", "broker", "sudo"]` on macOS and `["self", "broker"]` on Windows; `broker` is the elevation service of Windows (`nurt service install --elevation`), reported as `not_installed` where the service is missing and on other systems |
| `privilege.group` | text | none: `sudo` or `wheel` (Linux), `admin` (macOS) | group allowed to use an elevation service on Linux and macOS; these systems have none, so no backend reads the key. On Windows the accounts are named at the installation of the service |

A project file cannot set `privilege.*`.

### 7.16 `[mcp]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `mcp.notify_jobs` | boolean | `true` | when `true` (the default), the MCP server sends the events `job.started` and `job.finished` of the jobs of a session to that session as `notifications/message` (logger `nurt.job`, level `notice`), also after the call that started the job has ended, so that the agent learns the result of a background job without polling; the `data` of `job.started` and of `job.finished` is an object of one shape with the fields `text`, `job`, `state`, `program`, `label` and `started`, and the end adds `elapsed_ms`, `exit_code`, `signal`, `stdout_tail` and `stderr_tail` (the last 20 lines of each stream), `changes`, `op` (the number of the operation that `undo` takes) and `output_file`; `false` turns the notifications off; the client decides whether the notification reaches the model |

A project file cannot set `mcp.*`.

### 7.17 `[sandbox]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `sandbox.enabled` | boolean | `true` | when `false`, `run` with `sandbox` ends with `E_UNSUPPORTED` and the reason `disabled` |
| `sandbox.mode` | `auto`, `rootless`, `identity`, `fuse` | `auto` | how a layer is built: `identity` for the administrator, otherwise `rootless`, otherwise `fuse` when `fuse-overlayfs` is installed; `fuse` also when the working directory, or one above it, belongs to another group of the account |
| `sandbox.net` | `block`, `log`, `allow` | `block` | network of a program in a layer: own namespace with the loopback interface only, real network with the attempts recorded, or real network without recording |
| `sandbox.identity` | `user`, `root` | `user` | identity of a program in a layer: the identifier of the calling account or identifier 0 in the user namespace |
| `sandbox.store` | `memory`, `disk` | `memory` | where the writes of a layer are kept |
| `sandbox.store_dir` | path | empty | directory of the stores on disk, used with `store = "disk"`: the writes of a run lie in `<store_dir>/sb<N>` while the program runs and its layer is exported; empty keeps them in the directory `disk` of the layer. The directory is created with mode `0700`, hidden in the view and kept out of the lower layers of the overlays; it must be an absolute path without `,`, `:` and `\`, below the mount point of a file system that the layer covers and not under a bind mount of another directory |
| `sandbox.max_size` | size | `2gib` | largest size of the writes of one layer; above it the program gets `ENOSPC` |
| `sandbox.max_entries` | integer | `500000` | largest number of changed entries of one layer after the export |
| `sandbox.max_events` | integer | `50000` | largest number of process and network events kept before they are only counted |
| `sandbox.export_timeout` | duration | `120s` | time for the export of a layer after the program ends |
| `sandbox.retention` | duration | `24h` | how long committed, discarded, failed and lost layers are kept |
| `sandbox.pending_max_age` | duration | `7d` | how long layers waiting for a commit are kept |
| `sandbox.store_max_size` | size | `8gib` | largest size of all stores; above it a new layer ends with `E_LIMIT` |
| `sandbox.max_layers` | integer | `64` | largest number of kept layers |
| `sandbox.hardening` | `default`, `strict`, `relaxed` | `default` | profile of the system calls that the filter of a layer denies: kernel, modules, key rings, `io_uring`, mounts and namespaces; with `strict` also the debugging of other processes; with `relaxed` without the mounts and namespaces |
| `sandbox.unsupported_fs` | `readonly`, `passthrough`, `fail` | `readonly` | behaviour on a file system that cannot carry a layer (FUSE, CIFS, ecryptfs, 9p): visible without writes, writes to the real file system, or `E_UNSUPPORTED` |
| `sandbox.mask` | list of paths | the sockets of Docker, containerd, Podman, the system bus, systemd and snapd | paths replaced by an empty entry that cannot be written |
| `sandbox.diff_max_bytes` | size | `1mib` | largest file for which a text difference is computed |
| `sandbox.diff_exclude` | list of patterns | `**/.env`, `**/.env.*`, `**/*.pem`, `**/*.key`, `**/id_rsa*`, `**/id_ed25519*`, `**/.netrc`, `/etc/shadow`, `/etc/gshadow` | files whose report gives only hashes and the flag `diff_omitted_secret` |
| `sandbox.observe` | `all`, `network`, `none` | `all` | recorded system calls: starts of programs and attempts to connect, attempts to connect only, or nothing |
| `sandbox.kill_on_exit` | boolean | `true` | the remaining processes of a layer end when its main program ends |

A project file cannot set `sandbox.*`.

### 7.18 `[remote]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `remote.engine` | `auto`, `installed`, `upload` | `auto` | engine of `remote.run` on the host when the call names none (variable `NURT_REMOTE_ENGINE`): the installed `nurt`, or a temporary engine uploaded, run and removed when the host has none; the installed `nurt` only; always a temporary engine; over WinRM as over ssh, with the PowerShell phases of a Windows host |
| `remote.engine_dir` | path | empty | local directory with the release archives `nurt-<version>-<target>.tar.gz` and their `checksums.txt` (variable `NURT_REMOTE_ENGINE_DIR`); the source of a temporary engine for a host whose target the running `nurt` does not serve; an archive whose SHA-256 differs from `checksums.txt` ends with `E_HASH_MISMATCH` |
| `remote.engine_max_bytes` | size | `512mib` | largest temporary engine after unpacking; a larger file ends with `E_LIMIT` |
| `remote.stale_after` | duration | `1h` | age after which an upload removes the abandoned temporary directories `nurt-rpc.*` of the account on the host |
| `remote.engine_cache` | `none`, `user` | `none` | cache of `remote.run` on the host when the call names none (variable `NURT_REMOTE_ENGINE_CACHE`): every call uploads the temporary engine; or the engine is kept in `$HOME/.cache/nurt-remote/<version>-<target>` (macOS: `$HOME/Library/Caches/nurt-remote`) with mode 0700, checked by its SHA-256 before every use, and the two entries used last are kept, entries not used for 30 days removed |
| `remote.engine_download` | bool | `false` | whether `remote.run` may download the release archive of the running version for the target of the host when the call names none (variable `NURT_REMOTE_ENGINE_DOWNLOAD`): `curl` downloads the archive, `checksums.txt` and `checksums.txt.asc` from `<NURT_RELEASES_URL>/download/v<version>/` (default address `https://github.com/DanacoOfficial/danaco-nurt/releases`), `gpg` checks the signature with the release key in a temporary home of its own, and the SHA-256 of the archive is compared with `checksums.txt`; a signature that is not valid ends with `E_HASH_MISMATCH` (`signature_invalid`), a missing program with `E_EXTERNAL_MISSING` (`curl_missing`, `gpg_missing`); the files stay in `remote-engines/<version>/<target>/` of the state directory |

A project file cannot set `remote.*`: a project does not choose the program that is sent to other hosts.

### 7.19 `[container]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `container.image_copy_max` | size | `2gib` | largest image that `container` saves before it removes the image |
| `container.volume_copy_max` | size | `1gib` | largest volume that `container` copies before it removes the volume |
| `container.volume_stream_max` | size | `256mib` | largest volume that is copied through the runtime when the account cannot read its directory; the copy passes through memory |

A resource above its limit is removed without a copy, and the removal is reported as irreversible before it runs. A project file cannot set `container.*`.

## 8. Interface for implementations

The module `nurt_contracts::config` provides:

| Item | Purpose |
|---|---|
| `Config` and its sections | typed configuration with built-in defaults (`Default`) and TOML or JSON deserialization |
| `ConfigLevel` | the seven levels, in increasing precedence |
| `allowed_at(level, key)` | the rule of section 3 as a pure function |
| `ConfigLayer`, `resolve(layers, project_trusted)` | merging of levels with admission, notes and the level of each key |
| `trusted_projects(layers)` | trusted projects from the levels that may declare trust |
| `env_layer(vars, separator)` | the environment level built from process variables |
| `known_keys()`, `ENV_VARS` | every key and every variable of the format |
| `PROJECT_FLOOR_MAX_OPS`, `PROJECT_FLOOR_MAX_AGE` | floors of values from project files |

The conformance tests check the
defaults against `spec/golden/config/defaults.toml`, the generated schema
against the approved file, every golden file against the schema, the
precedence of the seven levels for the three retention limits, the trust
rules and the environment level.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
