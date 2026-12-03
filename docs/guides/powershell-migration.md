---
name: powershell-migration
description: Habits from PowerShell and how Nurt corrects, translates or rejects them.
commands: [list, find, read, write, search, copy, move, remove, create, rename, info, filter, select, sort, first, group, summarize, run, services, evaluate, describe, windows.cim]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/powershell-migration.md -->
<!-- Responsibility:   Documents powershell-migration. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.5, 2026-11-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# powershell-migration

## What is corrected

A line that starts with a cmdlet in the form `Verb-Noun`, or with an alias of one, and whose arguments have the form `-Parameter value` is translated to a Nurt program. Every translated cmdlet has a table of parameters; a parameter without a counterpart is an error that lists the parameters of the Nurt command. The result shows `corrected` and `ran`.

## Files and text

`Get-ChildItem -Path D` becomes `list "D"`. With `-Recurse -Filter "*.go"` it becomes `find "D" glob: "**/*.go"`. `Get-Content F -Tail N` becomes `read "F" last: N`. `Set-Content`, `Add-Content` and `Out-File` become `write` with `mode: overwrite` or `mode: append`. `Select-String` ignores case by default, so the translation adds `case_sensitive: false`.

`Copy-Item`, `Move-Item`, `Remove-Item`, `Rename-Item` and `New-Item` become `copy`, `move`, `remove`, `rename` and `create`. `Test-Path P` becomes `info "P"`, whose record has the field `exists`.

```nurt
find "/home/user/app" glob: "**/*.go" |> filter size > 1mb |> sort size order: desc |> first 5
```

## Filtering objects

`Where-Object { $_.Length -gt 1MB }` becomes `filter size > 1mb`. Only comparisons of fields, `-and`, `-or` and `-not` are translated, with the fields `Length`, `LastWriteTime`, `Name`, `FullName` and `Extension` mapped to `size`, `modified`, `name`, `path` and `extension`.

`ForEach-Object { … }` has no counterpart. The exceptions are blocks that read one property, such as `{ $_.Name }`, which become `select name`. A loop over records that change something is written with `each` (see below); a computed value is written as `select total: size * 2`.

`Group-Object` and `Measure-Object` become `group by:` and `summarize`. `X | Get-Member` becomes `X |> describe`.

## Registry, services and processes

A registry path such as `HKLM:\Software\X` becomes the path `"registry:/HKLM/Software/X"` and works in `list`, `read` and `write`. `Get-Service`, `Start-Service` and `Stop-Service` become `services name: "N"` followed by `|> start` or `|> stop`. `Get-Process` and `Stop-Process` become `processes` and `|> stop`.

## Jobs and programs on a terminal

`Get-Job`, `Wait-Job`, `Receive-Job`, `Stop-Job` and `Remove-Job` become `jobs`, `jobs id: "jN" wait: 1h` (with `-Timeout`, the given time), `jobs id: "jN" view: output`, `jobs id: "jN" |> stop` and `jobs id: "jN" |> remove`; the number of `-Id N` is the identifier `jN`. `Start-Job -FilePath P -ArgumentList A` becomes `run ["P", "A"] background: true`; a script block (`Start-Job { … }`) has no translation, write the program itself with `run [...] background: true`. A program that needs a terminal (`vim`, `less`, `ssh`, `python`) is a `run`, which gets the terminal of the user in an interactive session and ends with `E_INTERACTIVE` outside one; `terminal: true` and `answers:` run it on a captured terminal. The key `Ctrl-Z` of the session suspends the processes of the program on Windows as `SIGTSTP` does on Unix, and `fg` and `bg` of the session continue it.

## Elevation

`Start-Process -Verb RunAs`, `sudo`-like wrappers and running the console as the administrator have no text translation. Give the call parameter `privilege: elevated` (or `as_user` on Linux and macOS) on the stage that needs the rights; on Windows the backend `self` runs in the same process when the console is elevated. The elevation service (backend `broker`) is not part of release 0.1.3, so a console that is not elevated cannot run a stage with `privilege: elevated` on Windows and the call ends with `E_PRIVILEGE`.

## Common parameters

`-WhatIf` becomes the call parameter `preview: true`. `-Confirm` is removed with a note, because Nurt does not ask for confirmation. `-ErrorAction SilentlyContinue` becomes `on_missing: skip` where the command has the parameter.

## Conditions, loops, functions and parameters

A script translates statement by statement. The cmdlets of a statement are translated by the corrections, and the control statements around them (`if`, `foreach`, `for`, `while`, `do`, `switch`, `try`, `trap`, `function`, `return`, `exit`, dot sourcing and `Import-Module`) by the rules of this section, so `nurt migrate` needs no `run ["pwsh", …]` for them. A condition is translated from its text: variables, numbers with `KB`, `MB` and `GB`, strings, `Test-Path`, `$LASTEXITCODE`, `$?` and the operators `-eq -ne -gt -ge -lt -le -and -or -not -match -notmatch -in`; a member (`$x.Length`), a method and a command other than `Test-Path` in a condition have no translation, and the error names the part. `for` is translated for whole numbers (`for ($i = 1; $i -le 10; $i += 2)`). In a `catch`, `$_` and `$_.Exception.Message` are the variable `e` and `e.message`. Each construct is one journal entry and all or nothing, which `try`/`catch` and `$ErrorActionPreference = "Stop"` do not give.

| PowerShell | Nurt |
|---|---|
| `if (…) { … } elseif (…) { … } else { … }` | `when … { … } otherwise when … { … } otherwise { … }` |
| `Test-Path P` in a condition | `exists "P"` |
| `foreach ($f in Get-ChildItem …) { … }`, `… \| ForEach-Object { … }` with a change | `each (find …) as f { … }`; the record is `f`, a field is `f.path` |
| `while (…) { … }` | `while … limit: 20 { … }` |
| `do { … } until (…)` | `repeat until: … every: 5s limit: 2m { … }` |
| `break`, `continue` | `break`, `continue` inside a loop |
| `A; B; C` with changes that must stand or fall together | `steps { A  B  C }` |
| `try { A } catch { B } finally { C }`, `$_.Exception.Message` | `try { A } on_error as e { B } finally { C }`; `e.message`, `e.code` |
| `trap { … }`, a `finally` that removes a lock file | `on_exit { … }`, `on_signal interrupt { … }` at the top of the program |
| `A; if ($?) { B }`, `A; if (-not $?) { B }` | `A && B`, `A \|\| B` |
| `return $x` in a function | `return @x`; the function declares its result type with `define F(…): int { … }` |
| `exit 3` | `exit 3` |
| `. .\lib.ps1`, `Import-Module .\lib.psm1` | `import "/srv/lib/lib.nurt"`; the library is the file with the extension `.nurt` that `nurt migrate` writes |
| `Invoke-Expression 'Remove-Item C:\a -Recurse'` | the translation of the text: `remove "C:/a"`; a text built at run time is rejected, and a text of the language is run by `eval` |
| `for ($i = 1; $i -le 10; $i += 2) { … }`, `1..10 \| ForEach-Object { … }` | `each 1..10 as i step: 2 { … }` |
| `Push-Location D; …; Pop-Location`, `$env:CI = "1"` for a block | `with cwd: "D" env: {"CI": "1"} { … }` |
| `Set-PSDebug -Trace 1` … `Set-PSDebug -Off` | `with trace: true { … }`; for the whole program the option `--trace` |

## Script parameters

A script declares its parameters with `params`; `-WhatIf` becomes `preview`, as in this example.

| PowerShell | Nurt |
|---|---|
| `function F($Dir, $Keep = 7) { … }` | `define F(dir: path, keep: int = 7) { … }`; a call is `F("/x", keep: 14)` |
| `param([string]$Dir, [int]$Days = 30, [switch]$Dry)` | `params { dir: path  days: int = 30  dry: bool = false }`; a switch is a `bool` written without a value (`dry`) |
| `$LASTEXITCODE`, `$?` | `exit_code` and the fields of a `let` bound to `run` |

```nurt
params {
    dir: path
    days: int = 30
    dry: bool = false
}
find @dir glob: "**/*.log" |> filter modified < ago(@days * 1d) |> remove preview: @dry
```

`nurt run cleanup.nurt dir: "D:/logs" days: 7 dry` passes the values, as `.\cleanup.ps1 -Dir D:\logs -Days 7 -Dry` does. `-WhatIf` of a script is the parameter `preview` of every stage.

## Administration

The native commands of the administration group replace the modules of the system. The full list, the systems and the inverse operation of each command are in [administration](administration.md).

| PowerShell | Nurt |
|---|---|
| `New-LocalUser`, `Set-LocalUser`, `Remove-LocalUser` | `accounts.create`, `accounts.modify`, `accounts.remove` |
| `New-LocalGroup`, `Add-LocalGroupMember`, `Remove-LocalGroupMember` | `groups.create`, `groups.add_member`, `groups.remove_member` |
| `New-NetFirewallRule`, `Remove-NetFirewallRule` | `firewall.allow` or `firewall.deny`, `firewall.remove` |
| `Set-DnsClientServerAddress`, `New-NetRoute` | `network.dns_set`, `network.route_add` |
| `Set-TimeZone`, `Set-Date` | `clock.timezone_set`, `clock.set` |
| `Restart-Computer`, `Stop-Computer` | `power.restart`, `power.shutdown` |
| `New-Partition`, `Format-Volume` | `disks.partition`, `disks.format` |
| `Invoke-CimMethod` | `windows.cim` with `invoke: <method>` |

## What is rejected

`Invoke-Expression` with a text built at run time is rejected: the text is PowerShell, and the command `eval` runs a text of the language. `Set-Location` and `Push-Location` are rejected with an explanation of the call parameter `base` and the parameter `cwd` of `run`. Output cmdlets such as `Write-Output X` become `evaluate "X"` and `Get-Date` becomes `evaluate now()`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
