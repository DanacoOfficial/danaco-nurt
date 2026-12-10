<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tests/acceptance/README.md -->
<!-- Responsibility:   Documents the clean-machine acceptance of the compatibility interpreters. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-07 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Clean-machine acceptance

Scripts that check the compatibility interpreters of a release on machines where the original programs are absent: cmd on Windows 11 with `cmd.exe` replaced through Image File Execution Options, PowerShell without PowerShell 7 and .NET, and Node.js without Node.js. Each scenario has the identifier of the criteria of its design: A1 to A9 for cmd, B1 to B13 for PowerShell and C1 to C18 for Node.js.

The machines are disposable. `prepare.sh` removes packages and `prepare.ps1` hides Node.js and PowerShell 7 and redirects `cmd.exe` of the system, so neither runs on a machine that is kept.

## Layout

| File | Purpose |
|---|---|
| `linux/prepare.sh <archive.tar.gz>` | As root on Debian 13: removes Node.js, npm and PowerShell, unpacks the archive to `/opt/nurt` and links `nurt`, `pwsh`, `powershell`, `node`, `npm` and `npx` into `/usr/local/bin`. |
| `linux/ps.sh <results-dir>` | Scenarios B1 to B13; B12 is skipped (Windows only). |
| `linux/node.sh <results-dir>` | Scenarios C1 to C18; C15 is skipped (Windows only). C18 records the size of `nurt` without a limit. |
| `linux/lib.sh` | Result recording and process helpers. |
| `windows/prepare.ps1 -Setup <setup.exe> -ResultsDirectory <dir>` | Hides Node.js and PowerShell 7, installs Nurt with `/S --scope machine --replace-cmd`, enables the audit of process creation (event 4688) with the command line and writes the start time to `start.txt`. `cmd.exe` in `System32` and `SysWOW64` stays in place, because MSBuild checks that the file exists before its `Exec` task starts it; A8 checks that no process with the image `cmd.exe` starts. |
| `windows/cmd.ps1 -ResultsDirectory <dir>` | Scenarios A1 to A9. |
| `windows/ps.ps1 -ResultsDirectory <dir> -Corpus <scripts>` | Scenarios B1 to B13; `-Corpus` is `crates\nurt-ps\tests\data\scripts`. |
| `windows/node.ps1 -ResultsDirectory <dir>` | Scenarios C1 to C18; C18 records the size of `nurt.exe` without a limit. |
| `windows/common.ps1` | Result recording and process helpers. |

The Windows scripts run in Windows PowerShell 5.1 started by its full path, `C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe -NoProfile -File <script>`, because after the installation the names `pwsh` and `powershell` in `PATH` lead to Nurt.

## Results

Every script writes `<results-dir>/<name>.tsv` (`cmd`, `ps` or `node`) with one line per scenario: the identifier, `PASS`, `FAIL` or `SKIP`, and the detail, separated by tabs. The same lines are printed. The exit code is 1 when any scenario failed and 0 otherwise. A scenario is skipped only when a program it calls is not installed or when it belongs to the other system; the detail gives the reason.

## Order of a run

Linux:

```sh
sudo tests/acceptance/linux/prepare.sh nurt-X.Y.Z-x86_64-unknown-linux-gnu.tar.gz
tests/acceptance/linux/ps.sh results
tests/acceptance/linux/node.sh results
```

Windows:

```powershell
$ps = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
& $ps -NoProfile -File tests\acceptance\windows\prepare.ps1 -Setup nurt-X.Y.Z-x86_64-pc-windows-msvc-setup.exe -ResultsDirectory results
& $ps -NoProfile -File tests\acceptance\windows\cmd.ps1 -ResultsDirectory results
& $ps -NoProfile -File tests\acceptance\windows\ps.ps1 -ResultsDirectory results -Corpus crates\nurt-ps\tests\data\scripts
& $ps -NoProfile -File tests\acceptance\windows\node.ps1 -ResultsDirectory results
```

`cmd.ps1` reads `start.txt` of `prepare.ps1` for A8, which looks for events 4688 with the image `cmd.exe` since the start; it runs A8 after the other scenarios, so their processes are covered.

The scenarios C8, C9, C11, C12 and C16 install packages from the npm registry and need network access. The times of C12 are recorded without a comparison with Node.js, which is absent from the machine.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
