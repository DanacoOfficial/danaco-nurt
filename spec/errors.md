<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/errors.md -->
<!-- Responsibility:   Documents Error codes. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Error codes

Every error of the language has a stable code written in upper case with the prefix `E_`, a message and, where known, the stage, the position in the program and ready replacements of the program text. Errors of the stages `parse` and `bind` have no effect on the world: they describe a mistake in the program and how to correct it, never a refusal. Codes are only added within a major version of the language; the meaning of a code never changes.

The list of codes below, the enumeration `ErrorCode` of the crate `nurt-contracts` and the definition `ErrorCode` of the schema `nurt-value-1.schema.json` are the same; a test of the crate compares them, and another test checks that every code mentioned in the specification and in the documentation is in the list.

## Error object

The error is the member `error` of the effect report. Members other than `code` and `message` are present only when they have a value.

| Member | Type | Meaning |
|---|---|---|
| `code` | text | Stable code from the table below. |
| `message` | text | Message in English, one or two sentences. |
| `at` | object | Position of the error: `stage`, the stage in which the error occurred (`0` to `7` or `5a`), and the place in the program, `line`, `column` and `length`, counted in Unicode scalar values from 1. Errors raised while a stage runs carry `stage` without a place in the program. |
| `location` | object | Position in a data file: `path`, `line`, `column`, `end_line`, `end_column`, `byte`. |
| `found` | text | The fragment that was found, for example the name of an unsupported construct. |
| `problem` | text | Short name of the specific problem, for example `not_merged`. |
| `fix` | list of text | Ready replacements of the program text, best first. |
| `help` | text | Help topic with the rules that apply. |
| `expected` | any | What was expected: names, types, counts or hashes; up to eight nearest names for unknown names. |
| `actual` | any | What was found instead. |
| `sample` | list of text | Sample of the records or paths concerned. |
| `candidates` | list of objects | Ranked ready programs: `rank`, `ref` (identifier for `accept`), `program`, `why`. An unknown value, parameter or field and an invalid value (`E_UNKNOWN_VALUE`, `E_UNKNOWN_PARAM`, `E_UNKNOWN_FIELD`, `E_INVALID_VALUE`) keep their code and offer the programs that write one value of `expected` in place of `found` and compile: one such program is the `fix`, several are the `candidates`. A syntax error (`E_SYNTAX`) offers in the same way the programs that write one token of `expected` before `found`. |
| `next_steps` | list of text | Further calls that complete the task, for example the parts of a split program. |
| `effect_applied` | bool | The effect of the program is in the world despite the error, as after a failed assertion in stage `5a` or a merge with conflicts; absent when false. |
| `details` | object | Data specific to the code, for example `path`, `os_error`, `holders` of a file in use, `partial_read` of a failed stage, `released` items of a partial trash entry. An error about the form of the call of a command (`E_UNKNOWN_PARAM`, `E_UNKNOWN_VALUE`, `E_MISSING_PARAM`, `E_PARAM_CONFLICT`, `E_TYPE`, `E_ARITY`, `E_INVALID_VALUE`) whose `help` names the command carries `usage`: the signature of the command on one line, with the positional parameters and every named parameter. The named parameters have their defaults or values (`order:asc|desc`) when the line has at most 300 characters, else their names alone (`glob: mode:`). |
| `cause` | object | Error that caused this one, in the same form. The `cause` of `E_ROLLED_BACK` is the whole error of the check, not shortened: for a check that ran a program and asserted its exit code it is the `E_ASSERT` with `details.exec`. |

`details.exec` of `E_ASSERT` with the condition `exit_code`, when the failing record is the result of a run (`exec`): the evidence of the failure, so that no second call is needed.

| Field | Type | Meaning |
|---|---|---|
| `command` | list of text | The arguments of the run. |
| `exit_code` | int or null | Exit code of the run; null for a run ended by a signal or a limit. |
| `diagnostics` | object | Only when the output was a known tool: `tool`, `errors`, `warnings` (the numbers of all), `distinct_errors` (the number of distinct causes, when larger than the number listed) and `first`, the first at most 10 distinct errors (`file`, `line`, `col`, `code`, `message`, `severity`, `count`). |
| `tail` | list of text | The last at most 10 lines of the output (standard output, then standard error), each at most 200 characters. |
| `output_file` | text | File with the whole output; absent when the run kept none. |

The text of the report writes it as the lines `exec <tool>: N errors, M warnings`, `exec error <file>:<line>:<col>  <code>  <message>` for each listed error (at most 10), `exec tail <line>` for each of the last 5 lines when no tool was recognised, and `exec full <file>`.

## Stages

| Stage | Name | Effect in the world |
|---|---|---|
| `0` | `parse` | none |
| `1` | `bind` | none |
| `2` | `read` | reads only |
| `3` | `check` | none; a failed assertion changes nothing |
| `4` | `plan` | none; a preview ends here |
| `5` | `apply` | the change, recorded in the trash |
| `5a` | `after` | none; stages on the records of the effect, the effect stays |
| `6` | `verify` | a failed verification rolls the effect back |
| `7` | `report` | none |

## Status of the C interface

Functions of the C interface that return a response document (`nurt_run_json`, `nurt_check`, `nurt_parse`, `nurt_correct`, `nurt_exec_wait`, `nurt_page`, `nurt_history`, `nurt_space`) return `NURT_OK` for every language error and carry the error in the document. Functions without a response document, such as `nurt_engine_open`, `nurt_print` and `nurt_ext_load`, return the status in the column `C status` and give the error object through `nurt_last_error`. `NURT_E_ABI` is reserved for a mismatch of interface versions; no language error maps to it. Codes with the status `NURT_OK` occur only in calls that return a response document.

## Codes

| Code | Stages | C status | Meaning |
|---|---|---|---|
| `E_LEXICAL` | 0 | `NURT_E_ARG` | A token is not valid: an unknown character, an unterminated text or a malformed number, size or duration. |
| `E_ESCAPE` | 0 | `NURT_E_ARG` | An escape sequence in a text is not valid; the help shows the accepted escapes and the raw text form. |
| `E_SYNTAX` | 0 | `NURT_E_ARG` | The program does not follow the grammar. |
| `E_AMBIGUOUS` | 0, 1 | `NURT_E_ARG` | A correction is possible but touches a target of a change; `candidates` lists ranked ready programs. |
| `E_UNCORRECTABLE` | 0, 1 | `NURT_E_ARG` | The program cannot be corrected by the correction rules; `fix` and `help` show the way forward. |
| `E_INTERNAL_CORRECTION` | 0, 1 | `NURT_E_INTERNAL` | The correction violated an invariant; nothing is executed. |
| `E_EXPIRED_CANDIDATE` | 0, 1 | `NURT_E_ARG` | `accept` names a correction candidate that expired or is unknown; the program must be sent again. |
| `E_AST_VERSION` | 0 | `NURT_E_ARG` | The version of a syntax tree is newer than the instance supports; the unknown nodes are listed. |
| `E_AST_SCHEMA` | 0 | `NURT_E_ARG` | A syntax tree does not conform to its schema. |
| `E_UNKNOWN_COMMAND` | 1 | `NURT_E_ARG` | Unknown command; `expected` lists up to eight nearest names. |
| `E_UNKNOWN_PARAM` | 1 | `NURT_E_ARG` | Unknown parameter of a command; `expected` lists every parameter that the form accepts, the nearest first, as `usage` does. |
| `E_UNKNOWN_NAME` | 1 | `NURT_E_ARG` | Unknown name `@name` of a `let` result. |
| `E_UNKNOWN_FIELD` | 1, 2 | `NURT_E_ARG` | Unknown field of a record; `expected` lists the fields. |
| `E_UNKNOWN_VALUE` | 1 | `NURT_E_ARG` | Unknown value of an enumeration; `expected` lists the values. |
| `E_MISSING_PARAM` | 1 | `NURT_E_ARG` | A required parameter is missing. |
| `E_PARAM_CONFLICT` | 1 | `NURT_E_ARG` | Parameters that exclude each other were given together; `expected` lists the admissible combinations. |
| `E_TYPE` | 1, 2 | `NURT_E_ARG` | A value or a record stream has a type the place does not accept; `expected` lists the accepted types. |
| `E_ARITY` | 1 | `NURT_E_ARG` | Wrong number of arguments. |
| `E_INVALID_VALUE` | 1 | `NURT_E_ARG` | A value has the right type but is not valid for the place, for example a cron expression, a time zone or a too short interval. |
| `E_CONFIG` | 0, 1 | `NURT_E_ARG` | The configuration is not valid: an unknown key, a value of the wrong type or out of range, or a file that does not parse; `location` points into the file. |
| `E_PATH_RELATIVE` | 1 | `NURT_E_ARG` | A relative path was given without the call parameter `base`. The paths of the `git` commands that name files of a repository (`paths` of `git.stage`, `git.restore`, `git.commit`, `git.review`, `git.show`, `git.checkpoint` and `git.stash`, `path` of `git.diff`, `git.log`, `git.blame` and `git.resolve`, `file` of `git.show` and `git.blame`) are an exception: a relative path there is read in the repository of the command, as in `git add`, also with `base`. It is the path relative to the root of the repository, the form that `git.status` and `git.resolve` print, or else the path relative to `base` when that names a file the repository has (in the working tree or in the index); a path that exists in both forms is the one relative to the root of the repository. |
| `E_PATH_FOREIGN` | 1 | `NURT_E_ARG` | A path is written in a form foreign to the system, for example a drive letter on Linux or a name Windows does not allow. |
| `E_ONE_EFFECT` | 1 | `NURT_E_ARG` | More than one changing or running stage, or a stage after the effect that is not allowed there; `next_steps` splits the program. |
| `E_OS_ONLY` | 1 | `NURT_E_ARG` | The command exists only on another operating system. |
| `E_UNSUPPORTED` | 1, 4, 5 | `NURT_E_ARG` | A parameter or a mode is not available on this system, for example a memory limit without kernel support. |
| `E_REGEX` | 1 | `NURT_E_ARG` | A regular expression or a replacement template is not valid. |
| `E_KEY_SYNTAX` | 1 | `NURT_E_ARG` | A key path into a document is not valid. |
| `E_PATTERN_SYNTAX` | 1 | `NURT_E_ARG` | A syntax pattern does not parse in the target language. |
| `E_QUERY` | 1, 2, 5 | `NURT_E_ARG` | A document query does not compile or fails to run. |
| `E_SQL` | 1, 2, 5 | `NURT_E_ARG` | An SQL statement cannot be prepared or executed, or changes data with `write: false`. |
| `E_ARG` | 1, 5 | `NURT_E_ARG` | An argument of a call cannot be passed without changing its meaning, for example a NUL character in a process argument. |
| `E_CONTINUATION_EXPIRED` | 2 | `NURT_E_ARG` | A continuation read by `next` expired or was removed by the limits `continuation.max_age`, `continuation.max_count` or `continuation.max_size`, or none is kept; `next_steps` holds the call that produced it. |
| `E_EXTERNAL_MISSING` | 1, 5 | `NURT_OK` | A program required by the command is not installed; `fix` shows how to install it. |
| `E_EXTERNAL_FAILED` | 2, 5 | `NURT_OK` | An external program used by the command, such as a language server, failed or broke its protocol. |
| `E_PROGRAM_NOT_FOUND` | 1, 5 | `NURT_OK` | A program to run was not found in the search path; `candidates` lists similar names. The `fix` offers a program of the search path only within 1 edit of a name of up to 5 characters and within 2 edits of a longer name, and for the name of the running executable (`nurt`) its full path. |
| `E_SPAWN` | 5 | `NURT_OK` | A program could not be started: no permission to execute, an unknown format, a missing interpreter or working directory. |
| `E_ASSERT` | 3, 4, 5a | `NURT_OK` | An assertion does not hold. Before the effect nothing changed; after the effect the effect stays and the report is complete, except in a `verify` check, which rolls the effect back (`E_ROLLED_BACK`). |
| `E_BINARY` | 2, 5 | `NURT_OK` | Binary content where text is required. |
| `E_DOC_PARSE` | 2, 5 | `NURT_E_ARG` | A file is not a valid document of its format; `location` shows where. |
| `E_FORMAT` | 2, 4, 5 | `NURT_OK` | A format is damaged or not supported, for example an archive or a notebook. |
| `E_ENCRYPTED` | 2 | `NURT_OK` | An archive or a document is encrypted. |
| `E_ARCHIVE_UNSAFE` | 4 | `NURT_OK` | A member of an archive resolves outside the target directory and the call has `strict: true`; nothing was extracted. |
| `E_UNSUPPORTED_CONSTRUCT` | 4, 5 | `NURT_OK` | A construct of a document cannot be changed without losing its layout; the construct is named in `found`; nothing changed. |
| `E_KEY_NOT_FOUND` | 2, 5 | `NURT_OK` | A key path does not exist in the document. |
| `E_KEY_CONFLICT` | 5 | `NURT_OK` | A key path passes through a value of another kind, for example an index into a map. |
| `E_UNSUPPORTED_LANGUAGE` | 2, 5 | `NURT_OK` | No grammar is available for the language of a file. |
| `E_SYMBOL_NOT_FOUND` | 2, 5 | `NURT_OK` | A symbol has no definition. |
| `E_SYMBOL_AMBIGUOUS` | 2, 5 | `NURT_OK` | A symbol has several definitions; `candidates` lists ready programs. |
| `E_RENAME_CONFLICT` | 4, 5 | `NURT_OK` | A new name collides with an existing symbol in its scope. |
| `E_NO_MATCH` | 4 | `NURT_OK` | A replacement or an edit found no match while the call required one. |
| `E_PATCH_REJECTED` | 4 | `NURT_OK` | A hunk of a patch does not apply. |
| `E_OUT_OF_RANGE` | 2, 4 | `NURT_OK` | A line number, a page or a position lies outside the content, for example a line after the end of the file. |
| `E_STALE` | 5 | `NURT_OK` | A file changed after it was read; the whole operation was rolled back. |
| `E_ENCODING` | 5 | `NURT_OK` | A character cannot be represented in the encoding of the file. |
| `E_IO` | 2, 5 | `NURT_E_IO` | Input or output error of the file system. |
| `E_PERMISSION` | 2, 5 | `NURT_E_IO` | Access denied by permissions. |
| `E_EXISTS` | 2, 5 | `NURT_E_IO` | The target already exists. |
| `E_NOT_FOUND` | 2, 4, 5 | `NURT_E_IO` | The target does not exist. |
| `E_IN_USE` | 2, 4, 5 | `NURT_E_IO` | The target is in use; the processes holding it are listed. |
| `E_PRIVILEGE` | 2, 5 | `NURT_E_IO` | The operation needs privileges that are not available: no elevation backend ran it, or the system denied the elevation to the account. Details: `backend` (the backends tried and the result of each: `not_installed`, `password_required`, `denied`, `not_administrator`, `cannot_switch_user`, `failed`), `reason` (`disabled_by_configuration` when `privilege.allowed` is `false`, `embedded_engine` when the engine runs inside another program than the executable `nurt`); `next_steps` names the way forward. |
| `E_NO_SPACE` | 2, 5 | `NURT_E_IO` | Not enough space on the volume. |
| `E_TIMEOUT` | 2, 5 | `NURT_E_TIMEOUT` | A time limit was reached. |
| `E_CANCELLED` | 2, 5 | `NURT_E_CANCELLED` | The execution was cancelled. |
| `E_LIMIT` | 2, 5 | `NURT_OK` | A resource limit was reached. |
| `E_CONFIRM` | 4 | `NURT_OK` | A permanent removal with `confirm` whose token does not match the targets any more, because the set of entries changed or the token belongs to other targets; nothing was removed. `fix` holds the call with the current token. |
| `E_APPROVAL_REQUIRED` | 4 | `NURT_OK` | The rule of the zones of risk (`scope.zones`) holds the effect back (a critical command, elevated rights, content that the trash would not keep, a change of a database that no copy covers) and the call does not approve it: the status is `planned`, the plan is listed and nothing was changed by that effect. The thresholds `scope.approve_targets` and `scope.approve_bytes` do not give this error. `fix` holds the same program, which is repeated with the call option `approve: true` (command line `--approve`); `details.approve` names the option, the flag and the host variable. The command `erase` does not use this error. |
| `E_SHELL_DENIED` | 4 | `NURT_OK` | A `run` starts a shell that `run.denied_shells` denies (by default `bash`, `sh`, `dash` and `ash`, which Nurt replaces): the command list names it first, also after `env`, `sudo`, `doas`, `nice`, `nohup`, `timeout`, `stdbuf`, `setsid` or `time`, or the parameter `shell` names it. Nothing ran. `found` names the shell; `fix` holds the program of Nurt that replaces a line of `-c` when the correction has one. `run ["program", "argument"]` with `|> lines`, `filter` and `first` replaces a pipe of a shell. |
| `E_STAGE_FAILED` | 2, 5, 6 | `NURT_OK` | A stage failed; `partial_read` in `details` may carry what was read. |
| `E_ROLLED_BACK` | 2, 5, 6 | `NURT_OK` | A verification or a part of a construct (`steps`, `atomic`) failed and the effect was rolled back; the cause names the failure. |
| `E_ROLLBACK_FAILED` | 2, 5, 6 | `NURT_OK` | A rollback could not restore everything; the files are listed with instructions. |
| `E_LOG_NOOP` | 4 | `NURT_OK` | No such operation in the log, or nothing to undo or redo. |
| `E_TRASH_EXPIRED` | 4 | `NURT_OK` | An entry of the trash has expired; nothing changed. |
| `E_LOG_CONFLICT` | 4 | `NURT_OK` | The current state differs from the state after the operation; the differences and the choices are listed; nothing changed. |
| `E_LOG_PARTIAL` | 4 | `NURT_OK` | The entry is partial: some items were released; the call asked for the whole entry; nothing changed. |
| `E_TRASH_CORRUPT` | 4, 5 | `NURT_E_IO` | An entry of the trash failed its integrity check; its data is kept for repair. |
| `E_SANDBOX_CORRUPT` | 2, 5 | `NURT_E_IO` | The store of a sandbox layer is damaged or was replaced: a manifest does not parse, an entry is missing or the owner of the store changed; the layer is kept for inspection and nothing was committed. |
| `E_UNKNOWN_JOB` | 2 | `NURT_OK` | An unknown background job. |
| `E_JOB_STATE` | 5 | `NURT_OK` | The action is not allowed in the current state of the job, for example resuming a job that is not suspended. |
| `E_INTERACTIVE` | 4, 5 | `NURT_OK` | A program needs a terminal or an answer that the call did not give: a known interactive program run without a terminal, or the question of a program on a captured terminal that no `answers` entry matches. `fix` holds the non-interactive form of the command or the call with the answer. |
| `E_TEST_NO_FRAMEWORK` | 2 | `NURT_OK` | The test framework of the project was not recognised. |
| `E_UNKNOWN_RUN` | 2 | `NURT_OK` | An unknown test run. |
| `E_UNKNOWN_ANALYSIS` | 2 | `NURT_OK` | An unknown analysis. |
| `E_OUTPUT_PARSE` | 5 | `NURT_OK` | The output of a test framework or an analyser could not be read; the raw execution result is included. |
| `E_NETWORK` | 2, 5 | `NURT_OK` | A network error: name resolution, connection, TLS, proxy, redirects or protocol. |
| `E_HASH_MISMATCH` | 5 | `NURT_OK` | A downloaded file does not have the expected hash; it was not kept. |
| `E_SERVICE` | 5 | `NURT_OK` | The service manager reported an error. |
| `E_SERVICE_NOT_RUNNING` | 2, 5 | `NURT_OK` | The background service of the instance is not running. |
| `E_CATALOG` | 2 | `NURT_OK` | A program catalog configured explicitly cannot be read. |
| `E_GIT_NOT_REPOSITORY` | 2 | `NURT_OK` | The path is not inside a repository; `candidates` lists nearby repositories. With no repository nearby the `fix` is `git.init` of the path, except for a protected path, which has no `fix`. |
| `E_GIT_REVISION` | 2 | `NURT_OK` | A revision is unknown, ambiguous or malformed. |
| `E_GIT_REF` | 2, 5 | `NURT_OK` | A reference name is invalid, exists, is missing, is not merged or is checked out elsewhere. |
| `E_GIT_DIRTY` | 4 | `NURT_OK` | Local changes would be overwritten; nothing changed. |
| `E_GIT_CONFLICT` | 5 | `NURT_OK` | A merge ended with conflicts; the effect is applied and the conflicts are listed. |
| `E_GIT_IN_PROGRESS` | 4 | `NURT_OK` | A merge or rebase is in progress, or none is when one is required. |
| `E_GIT_LOCKED` | 4, 5 | `NURT_OK` | A lock file of the repository exists. |
| `E_GIT_NON_FAST_FORWARD` | 4 | `NURT_OK` | The histories diverged where only a fast-forward is allowed. |
| `E_GIT_NOTHING_TO_COMMIT` | 4 | `NURT_OK` | There is nothing to commit. |
| `E_GIT_HOOK` | 5 | `NURT_OK` | A hook ended with a non-zero exit code; no commit was created. |
| `E_GIT_SIGN` | 5 | `NURT_OK` | A commit or a tag could not be signed. |
| `E_GIT_AUTH` | 5 | `NURT_OK` | Authentication is required or was rejected by the remote. |
| `E_GIT_HOST_KEY` | 5 | `NURT_OK` | The host key of the remote is unknown or changed. |
| `E_GIT_PUSH_REJECTED` | 5 | `NURT_OK` | The remote rejected an update of at least one reference. |
| `E_GIT_PROTOCOL` | 5 | `NURT_OK` | The remote broke the protocol or lacks a required capability. |
| `E_GIT_UNSUPPORTED` | 2, 4 | `NURT_OK` | A feature of the repository is not supported. |
| `E_GIT_HUNK` | 4, 5 | `NURT_OK` | A hunk identifier is malformed or unknown, the hunk changed since it was listed, or the selected lines cannot be applied. |
| `E_GIT_CHECKPOINT` | 4, 6 | `NURT_OK` | A checkpoint has no saved index, or its content does not match after a restore; the paths are listed. |
| `E_GIT_WORKTREE` | 4 | `NURT_OK` | A worktree is unknown, is the main worktree, is locked or contains the working directory. |
| `E_GIT_CONFIG` | 2, 4, 5 | `NURT_OK` | The configuration of the repository is not valid: a value cannot be parsed or a required key is missing. |
| `E_INTERNAL` | 0, 1, 2, 3, 4, 5, 5a, 6, 7 | `NURT_E_INTERNAL` | An internal error; the report is complete up to this point. |

## Refusals carry a way forward

Every refusal of the engine carries `fix`, one or more programs ready to be sent again, or `expected`, the values that the place accepts. A caller never needs a second call to learn how to continue. The rules by which the way forward is built are fixed and use no estimation:

- `E_EXISTS`: `fix` holds the same program with `mode: overwrite` (`on_conflict: overwrite` for a command that has that parameter) and, for `write`, the program with `mode: append`.
- `E_NOT_FOUND`: For a write whose parent directory is missing, `fix` holds the same program with `parents: true`. For a path whose last existing directory holds an entry with a similar name, `fix` holds the program with that entry. A name is similar when it is within an edit distance of 2 of the written one, both compared in lower case; of several entries the nearest is taken, and entries at the same distance are ordered by name; an entry whose distance is not smaller than the length of the written name is not offered. When no entry is similar, the refusal has no `fix` and states the missing path.
- `E_MISSING_PARAM` for an enumeration: `fix` holds one program with the safest value and `expected` lists the other values. The safest value is the one that only reads, else the one that can be undone, else the one that can be undone when the previous content was kept, by the `effects` of the command in the catalog (a value without an entry has the effect of the command); of equal values one that does not name a destructive operation (`delete`, `overwrite`, `replace`, `force`, `hard`, `reset`) comes first, then the first in the order of the catalog.
- `E_UNKNOWN_PARAM` for an option of the call: A parameter of the request (`limit`, `max_chars`, `save_to`, `cursor`, `format`, `verbosity`, `diff`, `diff_context`, `language`, `base`, `accept`) written in a program whose command has no parameter of that name is refused with the message that it is an option of the call; `details.call_option` names it and `fix` holds the program without it.
- `E_UNKNOWN_FIELD`: `expected` lists the fields of the records of the place. When a parameter of the command that produced the records selects another shape of records that has the field (`git.show` with `hunks: false` has `subject`), `fix` holds the program with that parameter and `details.shape` names the parameter and its value.

The program of a `fix` is complete and in variant A, so that it is sent unchanged.

## Parameters that took their default

A program that changes something and does not give a parameter whose default decides the effect has the default reported: the text report at verbosity `normal` has the line `defaulted mode=auto` for `write` without `mode`, and `defaulted cwd=/srv/app` for `run` without `cwd`. The list is the member `defaulted` of the report (`command`, `param`, `value`). Parameters of that kind are marked `report_default` in the catalog. A program that only reads has no such line, and verbosity `quiet` leaves it out.

## Errors before the first change: space

Before the transaction of an effect opens, the executor adds up per volume the bytes that the planned changes add (`size_after` minus `size_before` of a change that creates, modifies or extends a file; a change without `size_after` adds nothing) and compares the sum with the space the volume offers to the account (`available`, limited by the remaining quota when `space.quota_aware` is `true`). When the sum is larger the answer is `E_NO_SPACE` in stage 5 and nothing is changed. `details` holds `volume` (mount point), `path` (the first target on the volume), `needed`, `available` and `missing` (`needed` − `available`), all sizes in bytes. A rename of a file to another volume (`move` between volumes) adds its `size_after` to the destination volume. A volume that cannot be identified or measured does not stop the effect. The check refuses only a write that does not fit; the space that the trash needs to keep the previous content is never a reason to refuse or to stop an operation (an operation whose previous content cannot be kept runs and is marked irreversible). A write that fits but leaves less free space than `space.warn_below` is applied, and the report carries the note `low_space`.

The commands that declare `size_after` in their plan are covered: `write`, `edit`, `patch`, `convert`, `copy` (a copy that writes the content; a block clone declares none), `move` between volumes, `archive.extract` and the notebook commands. A command whose output size cannot be told before the write declares none and is not checked: `compress`, `decompress`, `archive.create` (the size depends on the compression), `download` (the size is known after the fetch) and `git.clone`.

Free space needed by the trash to keep previous content is not a reason to refuse: the operation runs and the report carries the alert of the trash.

## Errors of the correction

A misspelt name of a command that changes the file system or a remote state, or runs a program (`remvoe "/srv/a.txt"`), is never corrected on its own. The answer is `E_AMBIGUOUS` in stage 1; nothing runs and the first of `candidates` is the program with the name written right, ready to be sent again or accepted with `accept`. A misspelt name of a command that only reads is corrected and the program runs, as are the names written in another letter case or by a synonym.

A bare word in a place of type text (`help run`, rule `L25`) is read as the text of its characters. In a program that only reads, the program runs and the report names the correction (`corrected: help "run"`). In a program that changes something the answer is `E_AMBIGUOUS` with the corrected program, as for every probable correction.

The key `correction.auto_accept` (`none` or `case_only`, default `none`) lets one kind of ambiguous program run without `accept`. With `case_only`, an `E_AMBIGUOUS` whose only candidate differs from the program by the letter case of command names, and by nothing else, runs as that candidate; the report names the correction (rule `L03`) and the program that ran. With `none` the program is not run and the candidate is offered as before.

A text with an escape that the language does not have (`"\d+"`, `"C:\proj\data"`) is read according to its place. In a place of a regular expression it is that expression (`search "\d+" "/srv"` runs as `search /\d+/ "/srv"`), and a text written as a Windows path (`"C:\temp\new"`) in a place of a path is that path with its backslashes as separators. A text is written as a Windows path when it starts with a drive letter and `:\`, with `\\`, with `.\` or with `..\`; on a Windows host every text in a place of a path that holds a backslash is read this way, so that `read "src\a.txt"` needs no doubled backslashes. A text whose backslashes are all valid escapes (`"C:\\proj\\a.txt"`) reads as before, and a `\u` that is not followed by `{` (`"C:\users"`) is an escape the language does not have, not a malformed Unicode escape; `\u{…}` with an invalid value stays `E_ESCAPE` everywhere. These readings are probable: in a program that reads they are applied and shown, in a program that changes something the answer is `E_AMBIGUOUS` with the corrected program. In every other place an unknown escape is `E_ESCAPE` in stage 0, and `fix` lists the whole program with the text written as raw text (`r"\d"`) and, for a Windows path, with `/`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
