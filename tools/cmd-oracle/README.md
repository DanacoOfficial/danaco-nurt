<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tools/cmd-oracle/README.md -->
<!-- Responsibility:   Documents the recording of the expected results of the batch interpreter corpus. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# cmd oracle

The oracle is the real `cmd.exe` of Windows 11. `record.cmd` runs every case of
the corpus [tests/cmd/corpus](../../tests/cmd/README.md) through it and writes
the expected result of the case as a `.golden` file with `source = "oracle"`. The
files are the reference that the tests of the crate `nurt-cmd` compare with; the
interpreter of Nurt is never used for the recording.

## Files

| File | Role |
|---|---|
| `record.cmd` | the driver: finds the cases, prepares a fresh run directory for each, starts `%SystemRoot%\System32\cmd.exe /d /c` through a generated launcher, and calls `record.ps1` before and after the run |
| `record.ps1` | helper in Windows PowerShell 5.1: `-Mode Prepare` writes the wrapper and the launcher of a case; `-Mode Finish` reads the captured output and writes the `.golden` file |

## Running

On a Windows 11 machine, with Windows PowerShell 5.1 (part of the system), from
any directory:

```bat
tools\cmd-oracle\record.cmd
tools\cmd-oracle\record.cmd corpus\expansion
```

The optional argument is a text that the full path of a case must contain,
without regard to case, and does not end with a backslash; the example records
the area `expansion`. The variable
`NURT_ORACLE_WORK` sets the work directory (default `%SystemDrive%\nurt-oracle`);
the directory must have a short path without spaces and is emptied at the end.

| Exit code | Meaning |
|---|---|
| 0 | every selected case was recorded |
| 1 | at least one case failed; the lines `record.cmd: failed: <path>` on the standard error name them, and no `.golden` file is written for a failed case |
| 2 | the corpus, Windows PowerShell or the work directory is missing |

## What a run does

For every file `tests/cmd/corpus/**/<case>.cmd` (the files below a directory
`<case>.files` are fixtures, not cases):

1. `record.cmd` creates the directory `run` in the work directory with the
   subdirectories `case` and `meta`, copies `<case>.files/` and `<case>.cmd` into
   `case`.
2. `record.ps1 -Mode Prepare` reads `<case>.run.json` and writes
   `meta\wrap.cmd`, `meta\launch.cmd` and `meta\stdin.txt`. The layout and the
   content of the wrapper are defined in section 2.3 of the corpus description.
3. `record.cmd` calls `meta\launch.cmd`. The launcher changes to `case`, starts
   `cmd.exe /d /c "meta\wrap.cmd"` (or the command line of the case) with the
   standard input from `meta\stdin.txt`, the standard output in
   `meta\stdout.bin`, the standard error in `meta\stderr.bin`, and writes the exit
   code of the process to `meta\proc_exit.txt`. The wrapper writes the current
   directory and the environment after the script to `meta\cwd.txt` and
   `meta\env.txt`.
4. `record.ps1 -Mode Finish` decodes the captured bytes with the OEM code page,
   replaces the path of `case` by `{CASE_DIR}`, writes `<case>.golden` next to the
   case and exits with 1 when a value cannot be written (bytes that the code page
   cannot decode, or the marker `{CASE_DIR}` in the output).

The recorded `windows_build` is the version printed by `ver`; the `codepage` is
the OEM code page of the runner at the start of the case.

## Workflow

The workflow `.github/workflows/cmd-oracle.yml` runs the recording on a
`windows-latest` runner, on manual dispatch only. Its input `filter` is the
argument of `record.cmd`. The job uploads the files `tests/cmd/corpus/**/*.golden`
as the artifact `cmd-oracle-golden` and does not push. Recording a corpus goes:

1. Add or change the case files `<case>.cmd` and `<case>.run.json`.
2. Run the workflow, download the artifact and copy the files into
   `tests/cmd/corpus`.
3. Read the diff of every file whose previous `source` was `"hand-written"`: a
   value that differs is a finding about `spec/cmd.md` (section 3.3 of the corpus
   description).
4. Commit the golden files with the change of the specification that the
   findings require.

The recording is repeated when the build of Windows of the runner changes in a
way that changes a result; the `windows_build` of the file shows which build
produced it. Results that depend on the locale (`dir`, `date`, `time`) are
recorded on the `en-US` runner, and the cases that need another locale name it in
their description.

## Limits

- A case that reads the console (a prompt that waits for a key) does not end;
  the job stops it after the 90 minute limit of the workflow. The cases take the
  input from `stdin` of the run settings.
- A case that ends the process with `exit` (without `/b`) has no `cwd` and no
  `[env]` in its golden file.
- A command line of a case with `command_line` holds the characters `^ & | < >`
  only inside double quotes, and a `%` in it is doubled by the recorder; a line
  that the launcher would parse differently from `cmd.exe` is not a valid case.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
