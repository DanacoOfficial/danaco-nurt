<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/conventions/shell-replacement-measures.md -->
<!-- Responsibility:   Documents the measures M1 to M3 of the replacement of bash and PowerShell. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Shell replacement measures

The release 0.1.6 states its goal in three measures. The program `shell-replacement` of the crate `nurt-bench` computes them from a corpus in `tests/corpus` and a built `nurt`. The result is the same for the same corpus and the same `nurt`, on every machine and with every number of threads.

| Measure | Question | Target of the release 0.1.6 |
|---|---|---|
| M1 | Which share of the commands that agents give to the bash and PowerShell tools runs without a shell? | 100 % of the frozen corpus |
| M2 | How many calls and characters do the reference tasks need in Nurt compared with bash? | Calls not more than bash; characters at most 70 % of bash |
| M3 | Which share of the scripts does `nurt migrate` translate in whole, without `run ["bash", ...]` or `run ["pwsh", ...]`? | 100 % of the scripts of the repository; at least 90 % of the external scripts |

Nothing of the corpus is run. A command or a script is translated with `nurt migrate`, which never runs it. A Nurt solution of a reference task is only bound with `nurt check -e`.

## Running the measures

```text
cargo run -p nurt-bench --bin shell-replacement -- \
    --corpus tests/corpus --nurt target/debug/nurt --check-tasks \
    --text report.txt --json report.json
```

| Option | Default | Meaning |
|---|---|---|
| `--corpus DIR` | required | Corpus directory with `agent-commands`, `scripts` and `reference-tasks`. |
| `--commands DIR` | none | Further directory with command files of the format of `agent-commands`, for example the private commands of the transcripts of your own agents. Can be repeated. The environment variable `NURT_AGENT_COMMANDS` holds more directories, separated like the entries of `PATH`. |
| `--nurt PATH` | environment variable `NURT_BIN`, then `nurt` | The executable that translates the corpus. |
| `--jobs N` | number of processors | Number of threads that call `nurt`. The result does not depend on it. |
| `--json FILE` | none | File that receives the JSON report. |
| `--text FILE` | none | File that receives the text report. Without `--json` and `--text` the text report goes to the standard output. |
| `--check-tasks` | off | Check every Nurt call of the reference tasks with `nurt check -e`. |
| `--limit N` | 0 | Measure only the first N commands and scripts; 0 measures all. |

The measure calls `nurt` as a separate program, so the same program measures any release: the baseline of the release 0.1.5 is the report of `shell-replacement` run with the executable of the release 0.1.5, and the report of a later release is the report of the same program run with the executable of that release. The measure starts about one process of `nurt` for each command and script of the corpus; `--jobs` limits the load of the machine.

## Condition of the release

No measure may be worse than in the previous release. The reports of `shell-replacement` (`--json`) and the runs of the benchmark of long sessions (`bench/sessions/session_bench.py run`) of a release are kept in `bench/measures/` as `NAME-<version>.json`, for example `shell-replacement-0.1.10.json` and `session-change-and-release-nurt-0.1.10.json`. `tools/release/measures_gate.py --directory bench/measures --previous 0.1.9 --current 0.1.10` pairs every file of the previous release with the file of the same name of the release and compares: the share of the commands that run without a shell (M1), the calls and the characters of Nurt in the reference tasks and their share of bash (M2), the share of the scripts translated in whole (M3), and the calls, the characters, the errors and the repeats of every run of a session. A measure that is worse, and a file of the previous release without a file of the release, fails the gate; the preflight of the release (`tools/release/release.sh`) runs it when `bench/measures/` holds a file of the release. The release 0.1.10 holds no reports, because its benchmarks were not run.

## Corpus

| Directory | Content |
|---|---|
| `tests/corpus/agent-commands` | JSON Lines files; one command per line with the members `command`, `shell` (`bash`, `pwsh` or `cmd`), `os` (`linux`, `macos`, `windows` or `any`), `source` and `count`. Files are sorted, identical commands are merged and `count` is their frequency. |
| `tests/corpus/scripts` | Script files in any depth: `repository` holds a frozen copy of the scripts of `tools/`, `packaging/`, `integrations/` and `website/scripts/`; `external` holds public installation scripts with their licenses. |
| `tests/corpus/reference-tasks` | One JSON file per task with the members `id`, `category`, `description`, `expected`, `bash` (the calls of the bash tool), `nurt` (the calls of the Nurt tool) and `source`. |

`tests/corpus/README.md` lists the sources, their licenses and the preparation programs in `tests/corpus/prepare`. The committed corpus holds public sources only. The program has no default corpus and no default command directory: every path comes from `--corpus`, `--commands` or `NURT_AGENT_COMMANDS`.

### Your own agent commands

To measure the commands of your own agents, extract them from the transcripts and pass the result with `--commands`:

```text
python3 -I tests/corpus/prepare/extract_transcripts.py /path/to/transcripts /path/to/private/transcripts.jsonl /path/to/names.txt
shell-replacement --corpus tests/corpus --commands /path/to/private --nurt target/debug/nurt
```

`extract_transcripts.py` takes three arguments: the directory that holds the transcripts as `*.jsonl` files at any depth, the output file and, optionally, a names file. Every `tool_use` entry of a tool whose name contains `bash`, `powershell` or `pwsh`, and whose input has the text member `command`, becomes one record. The output file has one JSON object per line with the members `command` (text), `shell` (`bash`, `pwsh` or `cmd`), `os` (`linux`, `macos`, `windows` or `any`), `source` (name of the source, here `transcripts`) and `count` (frequency). The program removes secrets and e-mail addresses, replaces home directories and IPv4 addresses and drops commands longer than 1200 characters. The names file lists private names that the general rules cannot know, such as host names, internal projects and directories: one regular expression per line, empty lines and lines that start with `#` ignored; every match becomes `example`. Review the output before you share it: the private commands stay on your machine and are not part of this repository.

## Classes

A statement of a script or command is classified from its item in the report of `nurt migrate --format json`. The class of a command or script is the worst class of its statements.

| Class | Meaning |
|---|---|
| `native` | Translated to Nurt commands only. |
| `run` | Translated and runs a program with `run` and no shell. Running a script file of the project (`run ["bash", "tools/x.sh"]`) is a `run`; it is measured by M3. |
| `needs_base` | Depends on the current directory (`E_PATH_RELATIVE`, a lone `cd`, a program without `cwd`). The call parameter `base` supplies the directory. |
| `requires_shell` | A shell construct without translation (loop, condition, function, block, `eval`, `source`, parameters, flow control, `||`, here-document), or a translation that runs a shell: `run ["bash", "-c", ...]`, `run ["sh", "-c", ...]`, `run ["pwsh", "-Command", ...]`, `run ["cmd", "/C", ...]` or the parameter `shell:`. |
| `rejected` | Refused: an unknown flag, program or operand, or an unsupported form. A command of `cmd` is translated with `nurt migrate --language cmd`, as a command of bash is with `--language bash`; one without a rule is rejected. |

A command passes when its class is `native`, `run` or `needs_base`. A single-line bash command is translated as `cd /home/user/work && COMMAND`, which stands for the working directory of the tool of an agent; every other command is translated as it is. The directory applies to the first statement of the line, because `nurt migrate` applies `cd` only to the command after it in the same line; a later statement of the line, or a statement of a multi-line command, that needs a directory is `needs_base`.

## Gaps

A gap is a form that blocks commands or scripts. Each command or script counts once for each of its gaps. The report ranks the gaps by occurrences, then by distinct commands, then by key.

| Key | Meaning |
|---|---|
| `loop`, `condition`, `function`, `block`, `eval`, `source`, `parameters`, `control`, `or_list`, `here_document` | A shell construct without translation. |
| `shell-invocation: PROGRAM` | The translation runs a shell. |
| `TAG: PROGRAM` | The statement is rejected for the reason `TAG` (the name in parentheses at the end of the problem of the report, or the error code) in the statement of `PROGRAM`. |
| `base: TAG` | The statement depends on the current directory (M3 only; M1 counts it as passing). |
| `interpreter-run: PROGRAM` | The translation of a script statement runs a shell interpreter (M3 only). |
| `migrate-failure` | `nurt migrate` gave no report. |

## M2

Calls are the entries of `bash` and `nurt` of a task; characters are the Unicode scalar values of those entries. The targets hold when the sum of the Nurt calls is not larger than the sum of the bash calls and the characters of the Nurt calls are at most 700 per thousand characters of the bash calls (`chars_permille`). `--check-tasks` reports every Nurt call that `nurt check -e` refuses.

## M3

A script is translated in whole when no statement is untranslated and no translation runs a shell interpreter. The groups are the first component of the script path (`repository`, `external`); the sets are the first two components of a path that has more than two (`external/rustup`, `repository/tools`).

## Report

The text report has one block for each measure, with the target in the first line of M1 and M2. The JSON report has the format `nurt-shell-replacement/1`:

| Member | Content |
|---|---|
| `format` | `nurt-shell-replacement/1` |
| `nurt_version` | Output of `nurt -V`. |
| `corpus` | `records`, `occurrences`, `scripts`, `tasks`. |
| `m1` | `total` and `by_source`, each with `unique` and `weighted` counts by class; `gaps`. |
| `m2` | `tasks`, `categories`, `total`, `calls_not_more_than_bash`, `tasks_with_more_calls`, `chars_permille`, `validation`. |
| `m3` | `groups`, `by_set`, `scripts`, `gaps`. |

`unique` counts every distinct command once; `weighted` counts it as often as it occurs. A gap has the members `key`, `occurrences`, `commands` and `example`; the example is the shortest blocked command or script, on one line of at most 160 characters.

## Limits

- The translation does not run the command. A command that `nurt migrate` translates is not proved to give the result of the original.
- Only the first problem of a statement is reported, so a statement with several gaps counts for the first one until it is fixed.
- A command of a multi-line form is measured without the working directory prefix; its relative paths count as `needs_base`.
- `nurt` is called once for each command and script with a state directory of its own, and a call has no time limit.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
