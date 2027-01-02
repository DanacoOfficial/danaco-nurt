---
title: Shell scripts
order: 16
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/shell-scripts.md -->
<!-- Responsibility:   Documents the measure of shell scripts that run unchanged through nurt bash and nurt sh, its method, its result and the known differences. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-31 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Shell scripts

`nurt bash script.sh` and `nurt sh script.sh` run a shell script as bash and dash run it: the same exit status, the same standard output and standard error, the same files. The main measure of this compatibility is the share of real scripts that run **unchanged**.

## Result

Measured on 30 December 2026 on Debian 13 (x86-64) with bash 5.2 and dash 0.5.12 as the reference. A script counts as unchanged only when the exit status, both outputs and the files are equal.

| Shell | Scripts that work in the reference | Work unchanged in Nurt | Share |
|---|---|---|---|
| bash | 90 | 89 | 98.9 % |
| sh | 13 | 13 | 100 % |
| together | 103 | 102 | 99.0 % |

The set has 379 scripts. 36 are excluded, because their reference result differs from run to run. A further 240 end with an error in the reference as well, because a program, a file or an argument is missing on the test machine; 235 of them end in Nurt with the same error. They are not counted in the share.

## Method

The corpus is the manifest `tests/compat/shell/manifest.tsv`: the scripts of `tests/corpus/scripts` (the scripts of this repository, the installation scripts of widely used tools and the solution scripts of Terminal-Bench) and public scripts that the tool downloads by commit and SHA-256 (`fetch.lock.tsv`) and does not store in the repository. Every row names the source, the revision, the license and the way the script is run: its arguments, its dialects, and for a library that is sourced, the short script that sources it.

For every script and dialect `tests/compat/shell/compat.py` runs the script on a Linux machine:

1. in a fresh directory with a fixed, clean environment, no network and a time limit, twice in the real shell (`bash` 5.2, `dash` 0.5.12) and once in `nurt bash` or `nurt sh`;
2. the two runs of the real shell must agree; a script that times out, ends with a signal, does not parse, or gives different results twice is **excluded** from the denominator, and the result lists it with the reason;
3. the exit status, the standard output, the standard error (the run directory, times and durations replaced by placeholders) and the file tree (type, mode, size and content hash of every file) of the Nurt run must equal those of the real shell.

The rate is the scripts that run unchanged divided by the scripts that work in the real shell (exit status 0). The broad rate counts also the scripts that fail in the real shell and fail the same way in Nurt.

One command repeats everything: `tests/compat/shell/run.sh`.

## Undo

A script file or a `-c` line run by `nurt bash` or `nurt sh`, or by the links `bash` and `sh` that the installation creates, is by default one operation of the log, and one `nurt undo` restores the files it changed. The shell runs in the process that the caller started, with its terminal, process group, signals and exit status, so `test -t 1`, colours, password prompts, the width of the window and `Ctrl-C` in a `trap` behave as without the log. A recorder process keeps the log entry: the interpreter asks it before every redirection that opens a file, before every program that may write and before every fork, and goes on only after the recorder has kept what the step needs.

The working directory and the directories of `NURT_SHELL_WATCH` are scanned once, before the first program that may write; a script that starts only programs that cannot write (`echo`, `cat`, `grep`, `wc` and the like) scans nothing and starts no recorder. A file that the script names outside the scanned directories, or below `.git`, `node_modules`, `target`, `build`, `dist`, `.venv` or `__pycache__`, by a redirection, `rm`, `mv`, `cp`, `sed -i`, `touch`, `mkdir`, `chmod`, `tee` or `dd of=`, is kept at the moment of the change. Before a command of `git` that may write, and before a fork inside a repository, the state of the repository is kept too: the branches and tags, the commit that is checked out, the index (before a command of `git`), the settings, the stashes and an operation in progress. One `undo` then takes back `git reset --hard`, `git commit` or `git checkout` together with the files; a commit that it takes off a branch stays in the repository and in `git reflog`. A directory of more than 200 000 entries, or a scan of more than 3 s, narrows the record to such named files, and one line on the standard error says so. When the script ends the record waits up to `NURT_SHELL_SETTLE_MS` (default 2000 ms) for programs that the script left in the background. `NURT_SHELL_TRASH=off` or the key `run.shell_undo = false` runs the shell without the log. The measure of the undo is `tests/compat/shell/undo_measure.py`; its result is stated in the description of the pull request.

## Speed

The start of a script takes 9 ms with Nurt and 5 ms with bash (4 ms with dash). Over the 102 scripts that work unchanged the median run takes 1.03 times the time of the reference, the geometric mean is 1.20, and no script is more than three times slower.

## Known differences

| Area | Difference |
|---|---|
| Version | `--version` and `BASH_VERSION` report the version of bash that the interpreter follows (5.3); the reference of the measure is bash 5.2. A script that prints the version differs. |
| Environment | A recorded script sees the environment of the caller. The programs that it starts also receive `NURT_RUN_WATCH` with the recorded directories. |
| Processes | A recorded shell is the process that the caller started: `$$` is its process number and `$PPID` that of the caller. A script that writes files has one more process, `nurt shell-recorder-serve`, in a group of its own, until the entry is closed. |
| Undo | On by default. The changes that a program makes below a name that the scan leaves out, or outside the scanned directories, are restored only when the script names the file itself (a redirection, `rm`, `mv`, `cp`, `sed -i` and the like); the changes of other programs there are not. A directory of more than 200 000 entries, or a scan of more than 3 s, narrows the record to the files that the script names. An interactive shell (`-i`, `-s` or no script), `--version` and `--help` run without the log, and so does the shell of the system: when `/bin/sh` or `/bin/bash` itself is `nurt`, a script that was not started through `nurt` is recorded only with `NURT_SHELL_TRASH=on`. |
| Messages of `sh` | The messages that the interpreter writes in the dialect `sh` follow dash for the cases of `tools/shcompat/cases/dasherrors.cases`; the other messages keep the wording of bash. |
| Line numbers | A command inside `$( )` is reported at its own line; bash names the line of the command that holds the substitution. `declare -f` lists a redirection of a command substitution before the words of the command. |
| Network | The measure runs the scripts without a network. A script that downloads, resolves names or waits for a server is measured by its failure, which must be identical. |
| Time | A script that writes the time, a process number or a random name differs between two runs of the real shell and is excluded from the denominator. |

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
