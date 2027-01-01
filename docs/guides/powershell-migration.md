---
name: powershell-migration
description: Habits from PowerShell and how Nurt corrects, translates or rejects them.
commands: [list, find, read, write, search, copy, move, remove, create, rename, info, filter, select, sort, first, group, summarize, run, services, evaluate, describe, windows.cim]
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz | Danaco. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/powershell-migration.md -->
<!-- Responsibility:   Guide: habits from PowerShell and how Nurt corrects, translates or rejects them. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.17, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# powershell-migration

## What is corrected

A line that starts with a cmdlet in the form `Verb-Noun`, or with an alias of one, and whose arguments have the form `-Parameter value` is translated to a Nurt program. Every translated cmdlet has a table of parameters; a parameter without a counterpart is an error that lists the parameters of the Nurt command. The result shows `corrected` and `ran`.

## Files and text

`Get-ChildItem -Path D` becomes `list "D"`. With `-Recurse -Filter "*.go"` it becomes `find "D" glob: "**/*.go"`. `Get-Content F -Tail N` becomes `read "F" last: N`. `Set-Content`, `Add-Content` and `Out-File` become `write` with `mode: overwrite` or `mode: append`. `Tee-Object` at the end of a pipeline is `Out-File` (`-Append` is `mode: append`); in the middle of a pipeline, or with `-Variable`, it has no translation, because `write` passes nothing on. `Select-String` ignores case by default, so the translation adds `case_sensitive: false`.

`Copy-Item`, `Move-Item`, `Remove-Item`, `Rename-Item` and `New-Item` become `copy`, `move`, `remove`, `rename` and `create`. `Test-Path P` becomes `info "P"`, whose record has the field `exists`. `New-Item -ItemType SymbolicLink -Path L -Value T` (and `Junction`) becomes `create "L" type: link target: "T"`, because the `-Value` of a link is its target, not text to write.

`Get-Content F -Wait` has no translation, because no command follows a file: read the end again with `read "F" last: N`. `Set-Acl` takes an access control object, which has no Nurt form; on Linux write the entries with `attributes acl:`, and on Windows protect a file with `attributes readonly: true`.

```nurt
find "/home/user/app" glob: "**/*.go" |> filter size > 1mb |> sort size order: desc |> first 5
```

## Filtering objects

`Where-Object { $_.Length -gt 1MB }` becomes `filter size > 1mb`. Only comparisons of fields, `-and`, `-or` and `-not` are translated, with the fields `Length`, `LastWriteTime`, `Name`, `FullName` and `Extension` mapped to `size`, `modified`, `name`, `path` and `extension`.

`ForEach-Object { … }` has no counterpart. The exceptions are blocks that read one property, such as `{ $_.Name }`, which become `select name`, and `{ $_ -replace 'a', 'b' }` over the lines of `Get-Content`, which becomes `replace /a/i "b"` (`-creplace` keeps the case). A loop over records that change something is written with `each` (see below); a computed value is written as `select total: size * 2`.

`Group-Object` and `Measure-Object` become `group by:` and `summarize`. `X | Get-Member` becomes `X |> describe`.

## Sockets

`System.Net.Sockets.TcpClient` and `UdpClient` are written with `net.tcp` and `net.udp`:

| PowerShell | Nurt |
|---|---|
| `$c = [Net.Sockets.TcpClient]::new("H", P)` with a write and a read of its stream | `net.tcp "H" P send: "X\n" receive: line \|> select data` |
| `Test-NetConnection H -Port P` | `net.tcp "H" P receive: none \|> select peer` |
| `[Net.Sockets.UdpClient]::new().Send($bytes, $n, "H", P)` | `net.udp "H" P send: "X" receive: none` |

## Programs, output and redirections

External programs connected with `|`, their error stream and their output files need no shell:

| PowerShell | Nurt |
|---|---|
| `a \| b` (programs) | `run ["a"] \|> run ["b"] input: stdin`, or `run [["a"], ["b"]]` |
| `$LASTEXITCODE` of the stages | the fields `pipe_status` and `stages` of the result |
| `a 2>&1`, `a *>&1` | `run ["a"] merge_stderr: true` or `stderr: stdout` |
| `a > F`, `a >> F` | `run ["a"] stdout: "F"`, `run ["a"] stdout: "F" mode: append` |
| `a 2> F` | `run ["a"] stderr: "F"` |
| `a *> F` | `run ["a"] stdout: "F" stderr: stdout` |
| `a \| Tee-Object F`, `a \| Tee-Object -Append F` | `run ["a"] tee: ["F"]`, with `mode: append` |
| `a \| Out-File -Append F` | `run ["a"] stdout: "F" mode: append` |
| `Start-Process a -RedirectStandardOutput F -Wait` | `run ["a"] stdout: "F"` |
| `Start-Process a -RedirectStandardError F -RedirectStandardInput G` | `run ["a"] stderr: "F" stdin_file: "G"` |
| `New-Object Net.Sockets.TcpClient("h", 80)` | `net.tcp "h" 80 receive: none`; `UdpClient` is `net.udp` |
| `$(a)` | `run ["a"] \|> lines` |

## Forms that the translator writes

The translator writes these forms for a program (`& a`, `a.exe`). After records, `Tee-Object` and the redirections of the other streams (`3>` to `6>`) have no form and are refused. The TcpClient is not kept as an object: the translation is one exchange, and the text to send is given with `send:`.

The files of a redirection are changes of the run: `undo` restores their previous content.

## Registry, services and processes

A registry path such as `HKLM:\Software\X` becomes the path `"registry:/HKLM/Software/X"` and works in `list`, `read` and `write`. `Get-Service`, `Start-Service` and `Stop-Service` become `services name: "N"` followed by `|> start` or `|> stop`. `Get-Process` and `Stop-Process` become `processes` and `|> stop`.

`Wait-Process -Name N` has no command of its own; the error gives the loop that does the same: `while (processes name: "N" |> count) > 0 limit: 1h { sleep 1s }` (for `-Id`, `processes pid: N`). `ForEach-Object -Parallel { … } -ThrottleLimit N` is `each (RECORDS) as item { … } parallel: N`; the block must be written by hand, and the error names the form.

## Control of processes

`Suspend-Process` and `Resume-Process` become `processes pid: N |> suspend` and `|> resume`. `Start-Process -Priority Idle` becomes `run [...] priority: low`: `Idle` and `BelowNormal` are `low`, `AboveNormal`, `High` and `RealTime` are `high`. The assignment `$p.PriorityClass = 'Idle'` of a process that already runs becomes `@p |> renice low`, where `p` is the result `$p = Get-Process ...` was translated to; the class names map as for `Start-Process`. `Get-Process -Name N | Stop-Process` becomes `processes name: "N" |> stop`, and `-Force` adds `signal: kill`. `[Environment]::Exit(N)` becomes `exit N`, which ends the program with the code N after the cleanups of `on_exit`; `exec` replaces the process by a program. A signal has no meaning on Windows, and `signal` maps the names that have an equivalent: `int` to `CTRL_C_EVENT`, `quit` and `break` to `CTRL_BREAK_EVENT`, `term`, `hup` and `kill` to `TerminateProcess`, `stop` and `cont` to the suspension and the resumption of the threads; `signals` lists them, and any other signal fails with `E_OS_ONLY` and the fix `signals`. Limits of a process on Windows are the limits of a job object: `run` takes `max_processes`, `max_cpu` and `max_memory`, and `limits` reads them.

## Jobs and programs on a terminal

`Get-Job`, `Wait-Job`, `Receive-Job`, `Stop-Job` and `Remove-Job` become `jobs`, `jobs id: "jN" wait: 1h` (with `-Timeout`, the given time), `jobs id: "jN" view: output`, `jobs id: "jN" |> stop` and `jobs id: "jN" |> remove`; the number of `-Id N` is the identifier `jN`. `Start-Job -FilePath P -ArgumentList A` becomes `run ["P", "A"] background: true`; a script block (`Start-Job { … }`) has no translation, write the program itself with `run [...] background: true`. A program that needs a terminal (`vim`, `less`, `ssh`, `python`) is a `run`, which gets the terminal of the user in an interactive session and ends with `E_INTERACTIVE` outside one; `terminal: true` and `answers:` run it on a captured terminal. The key `Ctrl-Z` of the session suspends the processes of the program on Windows as `SIGTSTP` does on Unix, and `fg` and `bg` of the session continue it.

## Scheduled tasks

A scheduled task is a schedule of Nurt (the commands of `schedule`). `Start-ScheduledTask -TaskName N` becomes `schedule.run "N"`, `Unregister-ScheduledTask` becomes `schedule.remove`, `Disable-ScheduledTask` becomes `schedule.pause` and `Enable-ScheduledTask` becomes `schedule.resume`; the parameter `-TaskPath` is dropped, and the task name is the name of the schedule. `schtasks` is translated the same way: `/delete /tn N` is `schedule.remove "N"`, `/run /tn N` is `schedule.run "N"`, `/change /tn N /disable` and `/enable` are `schedule.pause` and `schedule.resume`, `/query [/tn N]` is `schedule.list`, and `/create /tn N /tr PROGRAM /sc daily|hourly|minute [/st HH:MM] [/mo N]` is `schedule.create "N" cron: … action: (run [PROGRAM])` (`every: Nm` for `minute`). The program of `/tr` is split at white space, and a path of Windows is written with slashes. `Register-ScheduledTask` takes the action and the trigger as objects and has no translation; write `schedule.create`. `Get-ScheduledTask` lists the tasks of the system with `windows.cim`.

## Elevation

`Start-Process -Verb RunAs`, `sudo`-like wrappers and running the console as the administrator have no text translation. Give the call parameter `privilege: elevated` (or `as_user` on Linux and macOS) on the stage that needs the rights; on Windows the backend `self` runs in the same process when the console is elevated. The elevation service (backend `broker`) is not implemented in this release: the code reports the backend as `not_installed` (as `nurt service status` does), so a console that is not elevated cannot run a stage with `privilege: elevated` on Windows and the call ends with `E_PRIVILEGE`.

## Common parameters

`-WhatIf` becomes the call parameter `preview: true`. `-Confirm` is removed with a note, because Nurt does not ask for confirmation. `-ErrorAction SilentlyContinue` becomes `on_missing: skip` where the command has the parameter.

## Conditions, loops, functions and parameters

A script translates statement by statement. The cmdlets of a statement are translated by the corrections, and the control statements around them (`if`, `foreach`, `for`, `while`, `do`, `switch`, `try`, `trap`, `function`, `return`, `exit`, dot sourcing and `Import-Module`) by the rules of this section, so `nurt migrate` needs no `run ["pwsh", …]` for them. A condition is translated from its text: variables, numbers with `KB`, `MB` and `GB`, strings, `Test-Path`, `$LASTEXITCODE`, `$?` and the operators `-eq -ne -gt -ge -lt -le -and -or -not -match -notmatch -in`; a member (`$x.Length`), a method and a command other than `Test-Path` in a condition have no translation, and the error names the part. `for` is translated for whole numbers (`for ($i = 1; $i -le 10; $i += 2)`). In a `catch`, `$_` and `$_.Exception.Message` are the variable `e` and `e.message`. Each construct is one trash entry and all or nothing, which `try`/`catch` and `$ErrorActionPreference = "Stop"` do not give.

## Conditions and loops

| PowerShell | Nurt |
|---|---|
| `if (…) { … } elseif (…) { … } else { … }` | `when … { … } otherwise when … { … } otherwise { … }` |
| `Test-Path P` in a condition | `exists "P"` |
| `foreach ($f in Get-ChildItem …) { … }`, `… \| ForEach-Object { … }` with a change | `each (find …) as f { … }`; the record is `f`, a field is `f.path` |
| `while (…) { … }` | `while … limit: 20 { … }` |
| `do { … } until (…)` | `repeat until: … every: 5s limit: 2m { … }` |
| `break`, `continue` | `break`, `continue` inside a loop |
| `A; B; C` with changes that must stand or fall together | `steps { A  B  C }` |

## Errors, cleanups and exit codes

| PowerShell | Nurt |
|---|---|
| `try { A } catch { B } finally { C }`, `$_.Exception.Message` | `try { A } on_error as e { B } finally { C }`; `e.message`, `e.code` |
| `trap { … }`, a `finally` that removes a lock file | `on_exit { … }`, `on_signal interrupt { … }` at the top of the program |
| `A; if ($?) { B }`, `A; if (-not $?) { B }` | `A && B`, `A \|\| B` |
| `return $x` in a function | `return @x`; the function declares its result type with `define F(…): int { … }` |
| `exit 3` | `exit 3` |

## Libraries, counted loops and `with` blocks

| PowerShell | Nurt |
|---|---|
| `. .\lib.ps1`, `Import-Module .\lib.psm1` | `import "/srv/lib/lib.nurt"`; the library is the file with the extension `.nurt` that `nurt migrate` writes |
| `Invoke-Expression 'Remove-Item C:\a -Recurse'` | the translation of the text: `remove "C:/a"`; a text built at run time is rejected, and a text of the language is run by `eval` |
| `for ($i = 1; $i -le 10; $i += 2) { … }`, `1..10 \| ForEach-Object { … }` | `each 1..10 as i step: 2 { … }` |
| `Push-Location D; …; Pop-Location`, `$env:CI = "1"` for a block | `with cwd: "D" env: {"CI": "1"} { … }` |
| `Set-PSDebug -Trace 1` … `Set-PSDebug -Off` | `with trace: true { … }`; for the whole program the option `--trace` |

## Variables and expressions

`$name = value` is `let name = evaluate value`, and a later `$name` is `@name`. The expression on the right side is translated by the precedence of PowerShell, which is not the order of writing: `$i = $i + 1` is `let i = evaluate @i + 1` and `$x = 1 + 2 * 3` keeps the product first.

| PowerShell | Nurt |
|---|---|
| `+ - * /`, `%` | `+ - * /`, `mod(a, b)` |
| `-eq -ne -lt -le -gt -ge`, `-and -or` | `== != < <= > >=`, `and or` |
| `-band -bor -bxor -shl -shr` | `bit_and bit_or bit_xor shift_left shift_right` |
| `-match 're'`, `-notmatch` | `~ /re/i`, `!~ /re/i` (PowerShell ignores case) |
| `-contains`, `-in` | `in` (the list is on the right) |
| `"$dir/app"` | `"{@dir}/app"` |
| `'{0}/{1}' -f $a, $b` | `"{@a}/{@b}"`; other placeholders stay a call of `format` |
| `$s -replace 're', 'x'` | `regex_replace(@s, /re/i, "x")` |
| `$s -split ','`, `$l -join '-'` | `split(@s, ",")`, `join(@l, "-")` |
| `-like '*.txt'`, `-notlike` | `~ /^.*\.txt$/i`, `!~ …` (the wildcard pattern becomes an anchored pattern that ignores case) |

## Text, numbers and methods

| PowerShell | Nurt |
|---|---|
| `$i += 2`, `-=`, `*=`, `/=`, `%=` | `let i = evaluate @i + 2` and the other operators; `%=` is `mod(@i, …)` |
| `-split $text` | `split(trim(@text), /\s+/)` |
| `$s.Length`, `.ToUpper()`, `.ToLower()`, `.Trim()` | `len(@s)`, `upper(@s)`, `lower(@s)`, `trim(@s)` |
| `.Substring(a, b)`, `.Replace(a, b)`, `.IndexOf(x)` | `substring(@s, a, b)`, `replace_text(@s, a, b)`, `index_of(@s, x)` |
| `.StartsWith(x)`, `.EndsWith(x)`, `.Contains(x)` | `starts_with(@s, x)`, `ends_with(@s, x)`, `contains(@s, x)` |
| `.PadLeft(w, c)`, `.PadRight(w, c)`, `.Split(c)`, `.ToString()` | `pad_left(@s, w, c)`, `pad_right(@s, w, c)`, `split(@s, c)`, `to_text(@s)` |
| `[math]::Pow`, `Abs`, `Min`, `Max`, `Round` | `pow`, `abs`, `min`, `max`, `round` |
| `[string]::Join(sep, list)`, `[regex]::Escape(x)` | `join(list, sep)`, `regex_escape(x)` |
| `1..10` | `1..10` |

## Environment variables and other values

`$env:X = 'v'` is `session env: {"X": "v"}`: the session keeps the variable, and every later `run` of the session gets it. `$env:X = $null` and `Remove-Item Env:X` give `null` and remove it. Persistent variables of the account or of the machine (`setx`, `[Environment]::SetEnvironmentVariable`) are not translated; on Windows they are written with `write "registry:/HKCU/Environment/X"`.

In an expression `$env:X` is `env("X")`, `$env:COMPUTERNAME` and `[Environment]::MachineName` are `hostname()`, `$PID` and `[Environment]::ProcessId` are `pid()`, and `[Environment]::GetEnvironmentVariable('X')` is `env("X")`. `$LASTEXITCODE` is the name `exit_code` that a condition reads.

`$_` and the variables of other scopes are not values of an expression. A `$x` that no earlier assignment defines keeps its error. A method or a type that has no function (`[math]::Sqrt`, `.TrimStart()`) is refused with the name of the member.

```nurt example
let dir = "/home/user/app"
let log = "{@dir}/build.log"
let i = 0
let i = @i + 1
let words = evaluate split("a,b,c", ",")
```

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

## HTTP server and WebSocket

| PowerShell | Nurt |
|---|---|
| `[System.Net.HttpListener]` with a prefix and a loop that answers | `http.serve 8080 handler: (…)` |
| `python -m http.server 8080` | `http.serve 8080 root: "C:/Users/user/www"` |
| `ClientWebSocket` that connects, sends and receives once | `ws.connect "ws://localhost:8080/ws" send: "hello" receive: 1` |

The server stops on cancellation, after `duration` or after `max_requests`
responses, and returns a record with its counters.

## File events

| PowerShell | Nurt |
|---|---|
| `New-Object System.IO.FileSystemWatcher` with `Register-ObjectEvent` | `watch "C:/Users/user/incoming" events: [create]` |
| `Wait-Event` for the first change | `watch "C:/Users/user/incoming" count: 1 duration: 10m` |

The command only reads and ends after `count` records or `duration`.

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

## Background jobs and waiting

| PowerShell | Nurt |
|---|---|
| `Start-Job { CMD }` | `run ["CMD"] background: true`, which returns a job with an identifier |
| `Wait-Job` | `jobs until: all_finished wait: 10m` |
| `Wait-Job -Job $a, $b` | `jobs ["j1", "j2"] until: all_finished wait: 10m` |
| `Wait-Job -Any` | `jobs ["j1", "j2"] until: any_finished wait: 10m` |
| `Receive-Job` | `jobs "j1" view: output` or `jobs "j1" view: result` |
| `Stop-Job` | `jobs ["j1", "j2"] state: running \|> stop` |
| `ForEach-Object -Parallel { … } -ThrottleLimit 4` | `find … \|> run ["CMD"] batch: 1 parallel: 4` |

See [parallel-tasks](parallel-tasks.md).

## What is rejected

`Invoke-Expression` with a text built at run time is rejected: the text is PowerShell, and the command `eval` runs a text of the language. `Set-Location` and `Push-Location` are rejected with an explanation of the call parameter `base` and the parameter `cwd` of `run`. Output cmdlets such as `Write-Output X` become `evaluate "X"` and `Get-Date` becomes `evaluate now()`.

The rejections apply to a line typed as a Nurt program. A whole script that relies on these cmdlets runs unchanged in the PowerShell interpreter of Nurt, described in [Running existing scripts without PowerShell](#running-existing-scripts-without-powershell).

## Configuring the shell

The statements of a profile (`$PROFILE`) that configure PowerShell have a word of the shell of `nurt`. In a session or in `init.nurt` they are translated when they are written in PowerShell notation, and `source` of a file with the extension `.ps1` translates the profile statement by statement, keeps a `function prompt { … }` block whole and names the number of statements it could not translate. See [interactive-shell](interactive-shell.md).

| PowerShell | Nurt |
|---|---|
| `Set-Alias ll Get-ChildItem`, `New-Alias -Name ll -Value Get-ChildItem`, `sal ll Get-ChildItem` | `alias ll = "Get-ChildItem"`; the alias is expanded in the first word of a stage, and the line is then corrected as any PowerShell line |
| `Set-PSReadLineOption -EditMode Vi`, `-EditMode Emacs`, `-EditMode Windows` | `edit_mode vi`, `edit_mode emacs`, `edit_mode emacs` |
| `Set-PSReadLineKeyHandler -Key Ctrl+x -Function ClearScreen`, `-Chord UpArrow -Function PreviousHistory` | `bind "ctrl-x" clear-screen`, `bind "up" history-previous`; a handler with `-ScriptBlock` is not translated |
| `function prompt { "PS $PWD> " }` | `prompt "PS {dir}> "`; `$PWD`, `$(Get-Location)`, `$env:USERNAME`, `$env:COMPUTERNAME` and `` `n `` are translated, a prompt that runs other commands is not |
| `pwsh -Command "LINE"` | `nurt -c "LINE"`; the line is translated as any PowerShell line |

## Running existing scripts without PowerShell

Nurt contains an interpreter of the PowerShell 7.5 language. It runs `.ps1` scripts, modules and `pwsh` command lines without PowerShell, on Linux, macOS and Windows (x86_64 and aarch64). Only scripts that use C# code, Windows Forms, WPF or a COM class outside the emulation need the .NET of the system, which the installers add when the computer has none. PowerShell can be uninstalled after Nurt is installed. The interpreter starts when the executable is called under the name `pwsh`, `powershell` or `pwsh-preview`, when it is called as `nurt pwsh`, or when the variable `NURT_PERSONALITY` is `pwsh`. The installation creates the name `pwsh` next to `nurt` and associates `.ps1` files on Windows. The name `powershell` behaves as PowerShell 7.5, not as Windows PowerShell 5.1. A line given to `nurt -c` is still translated to a Nurt program; a line given to `pwsh -Command` runs in the interpreter.

## Calls of `pwsh`

| Call | Effect |
|---|---|
| `pwsh -File script.ps1 -Name x -Count 3` | runs the script; the arguments are bound to its `param()` block |
| `pwsh -Command "Get-ChildItem /tmp \| Measure-Object"`, `pwsh -c …` | runs the text; `-Command -` reads the text from standard input |
| `pwsh -EncodedCommand <Base64 of UTF-16LE text>` | decodes and runs the text |
| `pwsh script.ps1 args`, `#!/usr/bin/env pwsh` | the first argument that is not an option is the script |
| `pwsh` | interactive session; the profile `~/.config/powershell/Microsoft.PowerShell_profile.ps1` (Windows: `Documents\PowerShell\Microsoft.PowerShell_profile.ps1`) is read unless `-NoProfile` is given |
| `pwsh -NoProfile -NonInteractive -NoLogo -NoExit -WorkingDirectory D` | as in PowerShell |
| `pwsh -ExecutionPolicy Bypass` | accepted and ignored; `Get-ExecutionPolicy` returns `Bypass` |
| `pwsh -OutputFormat XML`, `-InputFormat XML` | objects are written and read as CLIXML |
| `pwsh -Version` | prints `PowerShell 7.5.0` |

The exit code is 0 on success, 1 after a terminating error or when the last statement of `-Command` sets `$?` to `$false`, N after `exit N`, and 64 for an invalid command line.

## What the interpreter covers

| Area | Coverage |
|---|---|
| language | variables and scopes, all operators (including `-f`, `-replace`, `-split`, `-like`, `-match`, `?:`, `??`, `?.`, `&&`, `\|\|`), `if`, `switch` with `-Regex -Wildcard -File`, loops with labels, `try`/`catch`/`finally`, `trap`, functions with `param()`, validation attributes, `[CmdletBinding()]`, common parameters, `begin`/`process`/`end`/`clean`, splatting, classes and enums, `using namespace` and `using module` |
| pipeline | streaming objects with binding by value and by property name, six output streams and redirections (`2>&1`, `*>`, `3>`), `$ErrorActionPreference` and `-ErrorAction` |
| cmdlets | `Microsoft.PowerShell.Utility`, `Management`, `Security` (subset), `Archive`, `LocalAccounts`, `ThreadJob`, providers `FileSystem`, `Env:`, `Variable:`, `Function:`, `Alias:`, `HKLM:`/`HKCU:` on Windows |
| administration | `ScheduledTasks`, `NetSecurity`, `Storage`, `NetTCPIP`, `NetAdapter`, `DnsClient`, `CimCmdlets`, `Get-WinEvent`, `ActiveDirectory`, `Hyper-V`, `IISAdministration`, `WebAdministration`; each cmdlet calls the native Nurt command of the same task |
| .NET types | an emulation of the frequently used types of `System`, `System.IO`, `System.Text`, `System.Collections`, `System.Net`, `System.Security.Cryptography`, `System.Xml`, `System.Diagnostics` and `System.Threading`, for example `[System.IO.File]::ReadAllText()`, `[Math]::Round()`, `[DateTime]::UtcNow`, `[Convert]::ToBase64String()` |
| .NET of the system | `Add-Type` with C# code or an assembly, Windows Forms and WPF, in a helper process on the installed .NET SDK or, on Windows, .NET Framework 4 |
| COM on Windows | `New-Object -ComObject` and `[Activator]::CreateInstance([type]::GetTypeFromProgID(…))`; `WScript.Shell`, `Scripting.FileSystemObject` and `Shell.Application` run on Nurt commands, so their changes can be undone; every other registered class runs through the .NET of the system |

## Numbers, dates and the language of the system

The interpreter writes numbers and dates as PowerShell does: in the current culture on the screen, in tables, with `-f`, `ToString()` and `-join` of an array, and in the files of `Export-Csv`, `Set-Content` and `Out-File`; in the invariant culture in `"$x"`, `[string]$x`, comparisons and JSON. On a Polish system `3.14` prints `3,14`, and `"$(3.14)"` gives `3.14`.

The culture comes from the regional settings of the account on Windows, with the changes made there by the user, and from `LC_ALL`, `LC_MESSAGES` and `LANG` on Linux and macOS. A script changes it with `[cultureinfo]::CurrentCulture = "de-DE"`. The variable `NURT_PWSH_CULTURE` (for example `en-US`) sets it for one run on every system, which gives a script the same output on every machine. The interpreter knows 235 cultures. `ar-SA`, `fa-IR`, `ps-AF` and `th-TH` have a calendar other than the Gregorian one; the interpreter writes their dates in the invariant culture.

## Modules, jobs and remote execution

| Area | Coverage |
|---|---|
| modules | `Import-Module`, `.psd1` manifests, `.psm1` scripts, `Export-ModuleMember`, `$env:PSModulePath`, `Install-Module` from the PowerShell Gallery |
| jobs | `Start-Job`, `Start-ThreadJob`, `ForEach-Object -Parallel`, `Receive-Job`, `Wait-Job` |
| remote execution | `Invoke-Command`, `New-PSSession` and `Enter-PSSession`: `-ComputerName` with the remoting protocol over WS-Management (NTLM or CredSSP over HTTP and HTTPS, Basic or the Kerberos ticket over HTTPS), `-HostName` and `-SSHTransport` through the native remote commands of Nurt over SSH |
| workflows | `workflow` with `parallel`, `sequence`, `InlineScript` and `foreach -Parallel` |
| desired state configuration | `configuration` with `Node`, `Import-DscResource` and the resources `File`, `Script`, `Log` and `Environment`; `Start-DscConfiguration`, `Test-DscConfiguration`, `Get-DscConfiguration`, `Get-DscResource` and `Invoke-DscResource` on this computer |

## The trash of a script

File, process and service cmdlets run through the Nurt engine. Every change of a script is recorded in the operation log, so `nurt undo` restores, for example, a file removed by `pwsh -Command "Remove-Item /tmp/x.txt"`, and `-WhatIf` computes the effect with `preview` without changing anything.

## Limits

| Situation | Result |
|---|---|
| a .NET type or member that neither the emulation nor the .NET of the system has | terminating error `E_DOTNET_UNAVAILABLE` that names the type |
| a binary module (`.dll`) | `E_BINARY_MODULE` with the file name |
| `Add-Type` with C# code on a system without a .NET SDK (Linux, macOS) | `E_ADD_TYPE_UNSUPPORTED` |
| `-ComputerName` of a remote computer in a CIM or Hyper-V cmdlet | `E_PSRP_UNSUPPORTED`; run the cmdlet with `Invoke-Command` |
| a COM class that is not registered in the system | `E_COM_UNSUPPORTED` with the ProgID |
| a Windows-only cmdlet or member on Linux or macOS | `E_PLATFORM` |
| an administration cmdlet whose native command is missing in the build | `E_NOT_IMPLEMENTED` with the name of the Nurt command |
| a workflow with checkpoints, suspension or a computer name, a configuration with a resource other than `File`, `Script`, `Log` and `Environment` | rejected with the name of the unsupported element |

## Moving a script to a Nurt program

The interpreter makes migration optional. `nurt migrate script.ps1` still translates a script to a Nurt program, which gives the shorter Nurt output and the transactions of `steps`, as described in the sections above.

<!-- Copyright (c) 2026 Dariusz Naharnowicz | Danaco. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
