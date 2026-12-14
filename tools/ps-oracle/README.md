<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tools/ps-oracle/README.md -->
<!-- Responsibility:   Documents the recording tool of PowerShell 7 results. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# PowerShell oracle tools

`record-output.ps1` runs scripts in a genuine PowerShell 7.5 and writes the
result to a `.golden` file. The interpreter of Nurt is tested against these
files (`tests/ps/README.md`).

## Usage

```text
pwsh -NoProfile -File tools/ps-oracle/record-output.ps1 \
    -Path tests/ps/t2 -Root tests/ps/t2 -OutputDirectory tests/ps/t2 -Platform auto
```

| Parameter | Default | Meaning |
|---|---|---|
| `-Path` | required | script files, or directories searched for `*.ps1` |
| `-OutputDirectory` | required | directory that receives the recordings |
| `-Root` | current directory | base of the relative path of a recording |
| `-Platform` | `none` | `none`, `linux`, `macos`, `windows` or `auto`; adds the suffix to the file name |
| `-TimeoutSeconds` | `120` | time limit of one child process |
| `-PwshPath` | the running `pwsh` | program that runs the scripts |

The recording of `t2/operators/add.ps1` is `t2/operators/add.golden`, or
`t2/operators/add.linux.golden` with `-Platform linux`.

## Recording format

The file is UTF-8 without a byte order mark, with line feed line endings.

```text
[meta]
script=operators/add.ps1
pwsh=7.5.0
edition=Core
platform=linux
timed_out=false
[stdout]
<standard output of the process>
[stderr]
<standard error of the process>
[streams]
<tag><TAB><line>
[exit]
<exit code>
```

| Section | Content |
|---|---|
| `[meta]` | `key=value` lines: the script, the PowerShell version, the edition, the system, whether a time limit was reached |
| `[stdout]` | standard output of `pwsh -NoProfile -NonInteractive -File <script>` |
| `[stderr]` | standard error of the same run |
| `[streams]` | a second run with all streams merged; each line is `<tag><TAB><line>` with the tag `output`, `error`, `warning`, `verbose`, `debug` or `information` |
| `[exit]` | the exit code of the first run; `-1` after a time limit |

The script runs in its own directory. Scripts of the corpus must not depend on
the time, the user name, absolute paths or random values.

## Syntax tree recordings

The syntax tree of a script is recorded by the test of the crate `nurt-ps-syntax`
that calls `[System.Management.Automation.Language.Parser]::ParseInput` in the
same workflow; this tool records only the behaviour of the execution.

## Usage statistics

`tools/ps-usage/scan.ps1` counts the .NET types and members used by scripts.
The result orders the types to emulate.

```text
pwsh -NoProfile -File tools/ps-usage/scan.ps1 -Path tests/ps -OutputFile usage.json
```

## Workflow

`.github/workflows/ps-oracle.yml` runs the tool on Linux, macOS and Windows
runners and uploads the recordings of each system as an artifact. The workflow
starts on request only.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
