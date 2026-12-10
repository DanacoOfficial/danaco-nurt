<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           crates/nurt-shcompat/progress.md -->
<!-- Responsibility:   Documents progress.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# nurt-shcompat: progress of the conformance corpus

Reference shells: `/usr/bin/bash` 5.3.9 (locale C) for the dialect `bash`;
`/usr/bin/dash` for the dialect `sh`. Generator and comparator:
`tools/shcompat/conformance.py` (`generate`, `compare`). Test:
`crates/nurt-shcompat/tests/conformance.rs`. Cases: `tools/shcompat/cases/<module>.cases`;
stored expectations: `crates/nurt-shcompat/tests/corpus/<module>/`.

Columns: module; cases in the corpus; cases that give the same standard
output, status and (for bash cases) standard error as the reference; known
differences.

| Module | Cases | Same as bash | Known differences |
|---|---|---|---|
| errors | 335 | 335 | 5 cases compare stdout and status only: line numbers in the messages of multi-line `$( )` and backquotes; `[[ abc =~ ( ]]`; the token in `$((++))` |
| expansion | 113 | 113 | none |
| arrays | 60 | 60 | none |
| arithmetic | 47 | 47 | 1 case compares stdout and status only (`$((++))` message) |
| redirects | 58 | 58 | none |
| functions | 56 | 56 | none |
| control | 135 | 135 | 1 case compares stdout and status only (message of a subshell killed by a signal) |
| posix (dialect sh) | 85 | 85 | none |
| edge | 315 | 315 | none |
| programs | 52 | 52 | none |
| strict (`set -e`, `-u`, `pipefail`) | 71 | 71 | none |
| realworld | 68 | 68 | none |
| shscripts (dialect sh) | 45 | 45 | `$LINENO` is not in the corpus: this dash leaves it empty, the interpreter gives the line number as POSIX requires |
| features | 76 | 76 | none |
| cli (options, `-c`, standard input) | 45 | 45 | none |
| deep (parsing, redirects, builtins, hash order of `declare -A`) | 65 | 65 | none |
| signals (reports of processes killed by signals, `kill`, `wait`) | 15 | 15 | cases with a process number in the message are not in the corpus; `(core dumped)` is not reproduced |
| listing (`declare -f`, `set`, `shopt`, `ulimit`, `umask`, `jobs`) | 44 | 44 | none |
| programs2 (algorithms and scripts) | 36 | 36 | none |
| bind (`bind`, key maps, `INPUTRC`) | 25 | 25 | none |
| complete (`complete`, `compgen`, `compopt`) | 61 | 61 | none |
| help (`help`, patterns, `-d -m -s`) | 24 | 24 | none |
| history (`history`, `fc`, `!` expansion, `HISTCONTROL`, `HISTIGNORE`) | 45 | 45 | none |
| invocation (options, names `bash`, `sh`, `rbash`, startup files, `SHELLOPTS`, `exec`) | 30 | 30 | the text of `--version` names Danaco as the copyright holder, so the cases read its first and last line only |
| prompt (`PS1`, `PS2`, `PROMPT_COMMAND`, escapes) | 21 | 21 | none |
| restricted (`rbash`, `set -r`) | 24 | 24 | none |
| **Total** | **1951** | **1951** | 7 cases compare stdout and status only (see above) |

The example program `shell` is a multi-call binary: the conformance runs start
it through links named `bash`, `rbash` and `sh`, so `$0`, `$BASH`, the prefix
of the messages and the login and restricted modes follow the invoked name as
in the reference shells.

Final run: `cargo fmt -p nurt-shcompat`, `cargo clippy -p nurt-shcompat
--all-targets -j 6 -- -D warnings` (no warnings) and `cargo test -p
nurt-shcompat -j 6` (all unit, behaviour, conformance and doc tests) pass.

## Differences that cannot be reproduced

* Strings are UTF-8 text. In the C locale bash cuts a multibyte character
  into bytes (`${x:0:1}` of `é`, `printf '%.1s'`); the interpreter cannot hold
  half of a character in a variable.
* `BASH_VERSION` is 5.3.9(1)-release, the version of the reference shell.
* A message about a process that a signal killed shows `(core dumped)` only
  when the system dumped a core; the corpus avoids such signals.
* Process numbers and times differ per run; the corpus filters them.
* `bash --version` prints `Copyright (C) 2026 Danaco Holding Group Sp. z o.o.`
  in place of the line of the Free Software Foundation; the rest of the text,
  `--help` and the usage after an invalid option equal those of bash.
* The values of the computed variables in `declare -p` without names
  (`RANDOM`, `SECONDS`, `BASHPID`, `LINENO` and others) are not printed, as in
  bash; their order and attributes equal those of bash.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
