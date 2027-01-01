---
name: powershell-migration
description: Nawyki z PowerShell i sposób, w jaki Nurt je poprawia, tłumaczy lub odrzuca.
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
<!-- Version:          0.1.17, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="powershell-migration"></a>

# migracja z PowerShell

<a id="what-is-corrected"></a>

## Co jest poprawiane

Wiersz, który zaczyna się od cmdletu w postaci `Verb-Noun` lub od jego aliasu i którego argumenty mają postać `-Parameter value`, jest tłumaczony na program Nurt. Każdy tłumaczony cmdlet ma tabelę parametrów; parametr bez odpowiednika jest błędem, który wymienia parametry polecenia Nurt. Wynik pokazuje `corrected` i `ran`.

<a id="files-and-text"></a>

## Pliki i tekst

`Get-ChildItem -Path D` staje się `list "D"`. Z `-Recurse -Filter "*.go"` staje się `find "D" glob: "**/*.go"`. `Get-Content F -Tail N` staje się `read "F" last: N`. `Set-Content`, `Add-Content` i `Out-File` stają się `write` z `mode: overwrite` lub `mode: append`. `Tee-Object` na końcu potoku to `Out-File` (`-Append` to `mode: append`); w środku potoku albo z `-Variable` nie ma tłumaczenia, ponieważ `write` niczego nie przekazuje dalej. `Select-String` domyślnie ignoruje wielkość liter, więc tłumaczenie dodaje `case_sensitive: false`.

`Copy-Item`, `Move-Item`, `Remove-Item`, `Rename-Item` i `New-Item` stają się `copy`, `move`, `remove`, `rename` i `create`. `Test-Path P` staje się `info "P"`, którego rekord ma pole `exists`. `New-Item -ItemType SymbolicLink -Path L -Value T` (oraz `Junction`) staje się `create "L" type: link target: "T"`, ponieważ `-Value` dowiązania jest jego celem, a nie tekstem do zapisu.

`Get-Content F -Wait` nie ma tłumaczenia, ponieważ żadne polecenie nie śledzi pliku: należy ponownie odczytać koniec pliku przez `read "F" last: N`. `Set-Acl` przyjmuje obiekt kontroli dostępu, który nie ma postaci w Nurt; w systemie Linux wpisy zapisuje się przez `attributes acl:`, a w systemie Windows plik chroni się przez `attributes readonly: true`.

```nurt
find "/home/user/app" glob: "**/*.go" |> filter size > 1mb |> sort size order: desc |> first 5
```

<a id="filtering-objects"></a>

## Filtrowanie obiektów

`Where-Object { $_.Length -gt 1MB }` staje się `filter size > 1mb`. Tłumaczone są tylko porównania pól, `-and`, `-or` i `-not`, z polami `Length`, `LastWriteTime`, `Name`, `FullName` i `Extension` odwzorowanymi na `size`, `modified`, `name`, `path` i `extension`.

`ForEach-Object { … }` nie ma odpowiednika. Wyjątkiem są bloki odczytujące jedną właściwość, takie jak `{ $_.Name }`, które stają się `select name`, oraz `{ $_ -replace 'a', 'b' }` nad wierszami `Get-Content`, które staje się `replace /a/i "b"` (`-creplace` zachowuje wielkość liter). Pętlę po rekordach, które coś zmieniają, zapisuje się przez `each` (zob. niżej); wartość obliczaną zapisuje się jako `select total: size * 2`.

`Group-Object` i `Measure-Object` stają się `group by:` i `summarize`. `X | Get-Member` staje się `X |> describe`.

<a id="sockets"></a>

## Gniazda

`System.Net.Sockets.TcpClient` i `UdpClient` zapisuje się za pomocą `net.tcp` i `net.udp`:

| PowerShell | Nurt |
|---|---|
| `$c = [Net.Sockets.TcpClient]::new("H", P)` z zapisem i odczytem jego strumienia | `net.tcp "H" P send: "X\n" receive: line \|> select data` |
| `Test-NetConnection H -Port P` | `net.tcp "H" P receive: none \|> select peer` |
| `[Net.Sockets.UdpClient]::new().Send($bytes, $n, "H", P)` | `net.udp "H" P send: "X" receive: none` |

<a id="programs-output-and-redirections"></a>

## Programy, wyjście i przekierowania

Programy zewnętrzne połączone znakiem `|`, ich strumień błędów i pliki wyjściowe nie wymagają powłoki:

| PowerShell | Nurt |
|---|---|
| `a \| b` (programy) | `run ["a"] \|> run ["b"] input: stdin` albo `run [["a"], ["b"]]` |
| `$LASTEXITCODE` etapów | pola `pipe_status` i `stages` wyniku |
| `a 2>&1`, `a *>&1` | `run ["a"] merge_stderr: true` albo `stderr: stdout` |
| `a > F`, `a >> F` | `run ["a"] stdout: "F"`, `run ["a"] stdout: "F" mode: append` |
| `a 2> F` | `run ["a"] stderr: "F"` |
| `a *> F` | `run ["a"] stdout: "F" stderr: stdout` |
| `a \| Tee-Object F`, `a \| Tee-Object -Append F` | `run ["a"] tee: ["F"]`, z `mode: append` |
| `a \| Out-File -Append F` | `run ["a"] stdout: "F" mode: append` |
| `Start-Process a -RedirectStandardOutput F -Wait` | `run ["a"] stdout: "F"` |
| `Start-Process a -RedirectStandardError F -RedirectStandardInput G` | `run ["a"] stderr: "F" stdin_file: "G"` |
| `New-Object Net.Sockets.TcpClient("h", 80)` | `net.tcp "h" 80 receive: none`; `UdpClient` to `net.udp` |
| `$(a)` | `run ["a"] \|> lines` |

<a id="forms-that-the-translator-writes"></a>

## Formy zapisywane przez tłumacza

Tłumacz zapisuje te formy dla programu (`& a`, `a.exe`). Po rekordach `Tee-Object` i przekierowania pozostałych strumieni (`3>` do `6>`) nie mają formy i są odrzucane. TcpClient nie jest zachowywany jako obiekt: tłumaczenie to jedna wymiana, a tekst do wysłania podaje się przez `send:`.

Pliki przekierowania są zmianami uruchomienia: `undo` przywraca ich poprzednią zawartość.

<a id="registry-services-and-processes"></a>

## Rejestr, usługi i procesy

Ścieżka rejestru, taka jak `HKLM:\Software\X`, staje się ścieżką `"registry:/HKLM/Software/X"` i działa w `list`, `read` i `write`. `Get-Service`, `Start-Service` i `Stop-Service` stają się `services name: "N"` z następującym po nim `|> start` lub `|> stop`. `Get-Process` i `Stop-Process` stają się `processes` i `|> stop`.

`Wait-Process -Name N` nie ma własnego polecenia; błąd podaje pętlę, która robi to samo: `while (processes name: "N" |> count) > 0 limit: 1h { sleep 1s }` (dla `-Id` jest to `processes pid: N`). `ForEach-Object -Parallel { … } -ThrottleLimit N` to `each (REKORDY) as item { … } parallel: N`; blok należy napisać ręcznie, a błąd podaje tę postać.

<a id="control-of-processes"></a>

## Sterowanie procesami

`Suspend-Process` i `Resume-Process` stają się `processes pid: N |> suspend` oraz `|> resume`. `Start-Process -Priority Idle` staje się `run [...] priority: low`: `Idle` i `BelowNormal` to `low`, a `AboveNormal`, `High` i `RealTime` to `high`. Przypisanie `$p.PriorityClass = 'Idle'` dla procesu, który już działa, staje się `@p |> renice low`, gdzie `p` jest wynikiem, na który przetłumaczono `$p = Get-Process ...`; nazwy klas odwzorowuje się jak w `Start-Process`. `Get-Process -Name N | Stop-Process` staje się `processes name: "N" |> stop`, a `-Force` dodaje `signal: kill`. `[Environment]::Exit(N)` staje się `exit N`, co kończy program kodem N po wykonaniu porządków `on_exit`; `exec` zastępuje proces programem. Sygnał nie ma znaczenia w systemie Windows, a `signal` odwzorowuje nazwy, które mają odpowiednik: `int` na `CTRL_C_EVENT`, `quit` i `break` na `CTRL_BREAK_EVENT`, `term`, `hup` i `kill` na `TerminateProcess`, `stop` i `cont` na wstrzymanie i wznowienie wątków; `signals` je wypisuje, a każdy inny sygnał kończy się błędem `E_OS_ONLY` z poprawką `signals`. Limity procesu w systemie Windows są limitami obiektu zadania: `run` przyjmuje `max_processes`, `max_cpu` i `max_memory`, a `limits` je odczytuje.

<a id="jobs-and-programs-on-a-terminal"></a>

## Zadania i programy na terminalu

`Get-Job`, `Wait-Job`, `Receive-Job`, `Stop-Job` i `Remove-Job` stają się `jobs`, `jobs id: "jN" wait: 1h` (z `-Timeout` podany czas), `jobs id: "jN" view: output`, `jobs id: "jN" |> stop` i `jobs id: "jN" |> remove`; numer z `-Id N` jest identyfikatorem `jN`. `Start-Job -FilePath P -ArgumentList A` staje się `run ["P", "A"] background: true`; blok skryptu (`Start-Job { … }`) nie ma tłumaczenia, zapisz sam program jako `run [...] background: true`. Program, który wymaga terminala (`vim`, `less`, `ssh`, `python`), jest `run`, który w sesji interaktywnej otrzymuje terminal użytkownika, a poza nią kończy się błędem `E_INTERACTIVE`; `terminal: true` i `answers:` uruchamiają go na przechwyconym terminalu. Klawisz `Ctrl-Z` sesji wstrzymuje w systemie Windows procesy programu tak, jak `SIGTSTP` w systemach Unix, a `fg` i `bg` sesji go kontynuują.

<a id="scheduled-tasks"></a>

## Zadania harmonogramu

Zadanie harmonogramu jest harmonogramem Nurt (polecenia `schedule`). `Start-ScheduledTask -TaskName N` staje się `schedule.run "N"`, `Unregister-ScheduledTask` staje się `schedule.remove`, `Disable-ScheduledTask` staje się `schedule.pause`, a `Enable-ScheduledTask` staje się `schedule.resume`; parametr `-TaskPath` jest pomijany, a nazwa zadania jest nazwą harmonogramu. `schtasks` jest tłumaczony tak samo: `/delete /tn N` to `schedule.remove "N"`, `/run /tn N` to `schedule.run "N"`, `/change /tn N /disable` i `/enable` to `schedule.pause` i `schedule.resume`, `/query [/tn N]` to `schedule.list`, a `/create /tn N /tr PROGRAM /sc daily|hourly|minute [/st HH:MM] [/mo N]` to `schedule.create "N" cron: … action: (run [PROGRAM])` (`every: Nm` dla `minute`). Program z `/tr` jest dzielony na białych znakach, a ścieżka systemu Windows jest zapisywana ze ukośnikami. `Register-ScheduledTask` przyjmuje akcję i wyzwalacz jako obiekty i nie ma tłumaczenia; należy napisać `schedule.create`. `Get-ScheduledTask` wypisuje zadania systemu przez `windows.cim`.

<a id="elevation"></a>

## Podwyższanie uprawnień

`Start-Process -Verb RunAs`, opakowania podobne do `sudo` oraz uruchamianie konsoli jako administrator nie mają tłumaczenia tekstowego. Należy podać parametr wywołania `privilege: elevated` (lub `as_user` w systemach Linux i macOS) na etapie, który wymaga uprawnień; w systemie Windows backend `self` działa w tym samym procesie, gdy konsola ma podwyższone uprawnienia. Usługa podwyższania uprawnień (backend `broker`) nie jest zaimplementowana w tym wydaniu: kod zgłasza ten backend jako `not_installed` (tak jak `nurt service status`), więc konsola bez podwyższonych uprawnień nie może uruchomić w systemie Windows etapu z `privilege: elevated`, a wywołanie kończy się błędem `E_PRIVILEGE`.

<a id="common-parameters"></a>

## Parametry wspólne

`-WhatIf` staje się parametrem wywołania `preview: true`. `-Confirm` jest usuwany z adnotacją, ponieważ Nurt nie prosi o potwierdzenie. `-ErrorAction SilentlyContinue` staje się `on_missing: skip` tam, gdzie polecenie ma ten parametr.

<a id="conditions-loops-functions-and-parameters"></a>

## Warunki, pętle, funkcje i parametry

Skrypt jest tłumaczony instrukcja po instrukcji. Cmdlety instrukcji tłumaczą poprawki, a instrukcje sterujące wokół nich (`if`, `foreach`, `for`, `while`, `do`, `switch`, `try`, `trap`, `function`, `return`, `exit`, wczytanie kropką i `Import-Module`) reguły tej sekcji, więc `nurt migrate` nie potrzebuje dla nich `run ["pwsh", …]`. Warunek jest tłumaczony z jego tekstu: zmienne, liczby z `KB`, `MB` i `GB`, napisy, `Test-Path`, `$LASTEXITCODE`, `$?` oraz operatory `-eq -ne -gt -ge -lt -le -and -or -not -match -notmatch -in`; składowa (`$x.Length`), metoda i polecenie inne niż `Test-Path` w warunku nie mają tłumaczenia, a błąd wskazuje daną część. `for` jest tłumaczone dla liczb całkowitych (`for ($i = 1; $i -le 10; $i += 2)`). W `catch` zmienne `$_` i `$_.Exception.Message` są zmienną `e` i `e.message`. Każda konstrukcja jest jednym wpisem kosza i działa w trybie wszystko albo nic, czego nie dają `try`/`catch` ani `$ErrorActionPreference = "Stop"`.

<a id="conditions-and-loops"></a>

## Warunki i pętle

| PowerShell | Nurt |
|---|---|
| `if (…) { … } elseif (…) { … } else { … }` | `when … { … } otherwise when … { … } otherwise { … }` |
| `Test-Path P` w warunku | `exists "P"` |
| `foreach ($f in Get-ChildItem …) { … }`, `… \| ForEach-Object { … }` ze zmianą | `each (find …) as f { … }`; rekord to `f`, pole to `f.path` |
| `while (…) { … }` | `while … limit: 20 { … }` |
| `do { … } until (…)` | `repeat until: … every: 5s limit: 2m { … }` |
| `break`, `continue` | `break`, `continue` wewnątrz pętli |
| `A; B; C` ze zmianami, które muszą się powieść albo zawieść razem | `steps { A  B  C }` |

<a id="errors-cleanups-and-exit-codes"></a>

## Błędy, sprzątanie i kody wyjścia

| PowerShell | Nurt |
|---|---|
| `try { A } catch { B } finally { C }`, `$_.Exception.Message` | `try { A } on_error as e { B } finally { C }`; `e.message`, `e.code` |
| `trap { … }`, `finally` usuwające plik blokady | `on_exit { … }`, `on_signal interrupt { … }` na początku programu |
| `A; if ($?) { B }`, `A; if (-not $?) { B }` | `A && B`, `A \|\| B` |
| `return $x` w funkcji | `return @x`; funkcja deklaruje typ wyniku przez `define F(…): int { … }` |
| `exit 3` | `exit 3` |

<a id="libraries-counted-loops-and-with-blocks"></a>

## Biblioteki, pętle liczone i bloki `with`

| PowerShell | Nurt |
|---|---|
| `. .\lib.ps1`, `Import-Module .\lib.psm1` | `import "/srv/lib/lib.nurt"`; biblioteka jest plikiem z rozszerzeniem `.nurt`, który zapisuje `nurt migrate` |
| `Invoke-Expression 'Remove-Item C:\a -Recurse'` | tłumaczenie tego tekstu: `remove "C:/a"`; tekst zbudowany w czasie działania jest odrzucany, a tekst języka uruchamia `eval` |
| `for ($i = 1; $i -le 10; $i += 2) { … }`, `1..10 \| ForEach-Object { … }` | `each 1..10 as i step: 2 { … }` |
| `Push-Location D; …; Pop-Location`, `$env:CI = "1"` dla bloku | `with cwd: "D" env: {"CI": "1"} { … }` |
| `Set-PSDebug -Trace 1` … `Set-PSDebug -Off` | `with trace: true { … }`; dla całego programu opcja `--trace` |

<a id="variables-and-expressions"></a>

## Zmienne i wyrażenia

`$name = value` staje się `let name = evaluate value`, a późniejsze `$name` staje się `@name`. Wyrażenie po prawej stronie jest tłumaczone według kolejności działań PowerShell, a nie kolejności zapisu: `$i = $i + 1` staje się `let i = evaluate @i + 1`, a `$x = 1 + 2 * 3` zachowuje iloczyn jako pierwszy.

| PowerShell | Nurt |
|---|---|
| `+ - * /`, `%` | `+ - * /`, `mod(a, b)` |
| `-eq -ne -lt -le -gt -ge`, `-and -or` | `== != < <= > >=`, `and or` |
| `-band -bor -bxor -shl -shr` | `bit_and bit_or bit_xor shift_left shift_right` |
| `-match 're'`, `-notmatch` | `~ /re/i`, `!~ /re/i` (PowerShell nie rozróżnia wielkości liter) |
| `-contains`, `-in` | `in` (lista jest po prawej stronie) |
| `"$dir/app"` | `"{@dir}/app"` |
| `'{0}/{1}' -f $a, $b` | `"{@a}/{@b}"`; pozostałe miejsca zostają wywołaniem `format` |
| `$s -replace 're', 'x'` | `regex_replace(@s, /re/i, "x")` |
| `$s -split ','`, `$l -join '-'` | `split(@s, ",")`, `join(@l, "-")` |
| `-like '*.txt'`, `-notlike` | `~ /^.*\.txt$/i`, `!~ …` (wzorzec z symbolami wieloznacznymi staje się zakotwiczonym wzorcem bez rozróżniania wielkości liter) |

<a id="text-numbers-and-methods"></a>

## Tekst, liczby i metody

| PowerShell | Nurt |
|---|---|
| `$i += 2`, `-=`, `*=`, `/=`, `%=` | `let i = evaluate @i + 2` i pozostałe operatory; `%=` to `mod(@i, …)` |
| `-split $text` | `split(trim(@text), /\s+/)` |
| `$s.Length`, `.ToUpper()`, `.ToLower()`, `.Trim()` | `len(@s)`, `upper(@s)`, `lower(@s)`, `trim(@s)` |
| `.Substring(a, b)`, `.Replace(a, b)`, `.IndexOf(x)` | `substring(@s, a, b)`, `replace_text(@s, a, b)`, `index_of(@s, x)` |
| `.StartsWith(x)`, `.EndsWith(x)`, `.Contains(x)` | `starts_with(@s, x)`, `ends_with(@s, x)`, `contains(@s, x)` |
| `.PadLeft(w, c)`, `.PadRight(w, c)`, `.Split(c)`, `.ToString()` | `pad_left(@s, w, c)`, `pad_right(@s, w, c)`, `split(@s, c)`, `to_text(@s)` |
| `[math]::Pow`, `Abs`, `Min`, `Max`, `Round` | `pow`, `abs`, `min`, `max`, `round` |
| `[string]::Join(sep, list)`, `[regex]::Escape(x)` | `join(list, sep)`, `regex_escape(x)` |
| `1..10` | `1..10` |

<a id="environment-variables-and-other-values"></a>

## Zmienne środowiska i inne wartości

`$env:X = 'v'` to `session env: {"X": "v"}`: sesja zachowuje zmienną, a każde późniejsze `run` sesji ją dostaje. `$env:X = $null` i `Remove-Item Env:X` dają `null` i usuwają zmienną. Trwałe zmienne konta lub maszyny (`setx`, `[Environment]::SetEnvironmentVariable`) nie są tłumaczone; w Windows zapisuje się je przez `write "registry:/HKCU/Environment/X"`.

W wyrażeniu `$env:X` to `env("X")`, `$env:COMPUTERNAME` i `[Environment]::MachineName` to `hostname()`, `$PID` i `[Environment]::ProcessId` to `pid()`, a `[Environment]::GetEnvironmentVariable('X')` to `env("X")`. `$LASTEXITCODE` jest nazwą `exit_code`, którą czyta warunek.

`$_` i zmienne innych zakresów nie są wartościami wyrażenia. `$x`, którego nie definiuje żadne wcześniejsze przypisanie, zachowuje swój błąd. Metoda lub typ bez funkcji (`[math]::Sqrt`, `.TrimStart()`) jest odrzucany z nazwą składowej.

```nurt example
let dir = "/home/user/app"
let log = "{@dir}/build.log"
let i = 0
let i = @i + 1
let words = evaluate split("a,b,c", ",")
```

<a id="script-parameters"></a>

## Parametry skryptu

Skrypt deklaruje swoje parametry przez `params`; `-WhatIf` staje się `preview`, jak w tym przykładzie.

| PowerShell | Nurt |
|---|---|
| `function F($Dir, $Keep = 7) { … }` | `define F(dir: path, keep: int = 7) { … }`; wywołanie to `F("/x", keep: 14)` |
| `param([string]$Dir, [int]$Days = 30, [switch]$Dry)` | `params { dir: path  days: int = 30  dry: bool = false }`; przełącznik jest `bool` zapisanym bez wartości (`dry`) |
| `$LASTEXITCODE`, `$?` | `exit_code` i pola `let` powiązanego z `run` |

```nurt
params {
    dir: path
    days: int = 30
    dry: bool = false
}
find @dir glob: "**/*.log" |> filter modified < ago(@days * 1d) |> remove preview: @dry
```

`nurt run cleanup.nurt dir: "D:/logs" days: 7 dry` przekazuje wartości, tak jak robi to `.\cleanup.ps1 -Dir D:\logs -Days 7 -Dry`. `-WhatIf` skryptu jest parametrem `preview` każdego etapu.

<a id="http-server-and-websocket"></a>

## Serwer HTTP i WebSocket

| PowerShell | Nurt |
|---|---|
| `[System.Net.HttpListener]` z prefiksem i pętlą odpowiadającą | `http.serve 8080 handler: (…)` |
| `python -m http.server 8080` | `http.serve 8080 root: "C:/Users/user/www"` |
| `ClientWebSocket`, który łączy się, wysyła i raz odbiera | `ws.connect "ws://localhost:8080/ws" send: "hello" receive: 1` |

Serwer zatrzymuje się po anulowaniu, po `duration` albo po `max_requests`
odpowiedziach i zwraca rekord ze swoimi licznikami.

<a id="file-events"></a>

## Zdarzenia plików

| PowerShell | Nurt |
|---|---|
| `New-Object System.IO.FileSystemWatcher` z `Register-ObjectEvent` | `watch "C:/Users/user/incoming" events: [create]` |
| `Wait-Event` na pierwszą zmianę | `watch "C:/Users/user/incoming" count: 1 duration: 10m` |

Polecenie tylko odczytuje i kończy się po `count` rekordach albo po `duration`.

<a id="administration"></a>

## Administracja

Natywne polecenia grupy administracyjnej zastępują moduły systemu. Pełna lista, systemy i operacja odwrotna każdego polecenia znajdują się w [administracji](administration.md).

| PowerShell | Nurt |
|---|---|
| `New-LocalUser`, `Set-LocalUser`, `Remove-LocalUser` | `accounts.create`, `accounts.modify`, `accounts.remove` |
| `New-LocalGroup`, `Add-LocalGroupMember`, `Remove-LocalGroupMember` | `groups.create`, `groups.add_member`, `groups.remove_member` |
| `New-NetFirewallRule`, `Remove-NetFirewallRule` | `firewall.allow` lub `firewall.deny`, `firewall.remove` |
| `Set-DnsClientServerAddress`, `New-NetRoute` | `network.dns_set`, `network.route_add` |
| `Set-TimeZone`, `Set-Date` | `clock.timezone_set`, `clock.set` |
| `Restart-Computer`, `Stop-Computer` | `power.restart`, `power.shutdown` |
| `New-Partition`, `Format-Volume` | `disks.partition`, `disks.format` |
| `Invoke-CimMethod` | `windows.cim` z `invoke: <method>` |

<a id="background-jobs-and-waiting"></a>

## Zadania w tle i oczekiwanie

| PowerShell | Nurt |
|---|---|
| `Start-Job { CMD }` | `run ["CMD"] background: true`, co zwraca zadanie z identyfikatorem |
| `Wait-Job` | `jobs until: all_finished wait: 10m` |
| `Wait-Job -Job $a, $b` | `jobs ["j1", "j2"] until: all_finished wait: 10m` |
| `Wait-Job -Any` | `jobs ["j1", "j2"] until: any_finished wait: 10m` |
| `Receive-Job` | `jobs "j1" view: output` lub `jobs "j1" view: result` |
| `Stop-Job` | `jobs ["j1", "j2"] state: running \|> stop` |
| `ForEach-Object -Parallel { … } -ThrottleLimit 4` | `find … \|> run ["CMD"] batch: 1 parallel: 4` |

Zobacz [parallel-tasks](parallel-tasks.md).

<a id="what-is-rejected"></a>

## Co jest odrzucane

`Invoke-Expression` z tekstem zbudowanym w czasie działania jest odrzucane: tekst jest tekstem PowerShell, a polecenie `eval` uruchamia tekst języka. `Set-Location` i `Push-Location` są odrzucane z wyjaśnieniem parametru wywołania `base` i parametru `cwd` polecenia `run`. Cmdlety wyjścia, takie jak `Write-Output X`, stają się `evaluate "X"`, a `Get-Date` staje się `evaluate now()`.

Odrzucenia dotyczą wiersza wpisanego jako program Nurt. Cały skrypt korzystający z tych cmdletów działa bez zmian w interpreterze PowerShell w Nurt, opisanym w sekcji [Uruchamianie istniejących skryptów bez PowerShell](#running-existing-scripts-without-powershell).

<a id="configuring-the-shell"></a>

## Konfiguracja powłoki

Instrukcje profilu (`$PROFILE`), które konfigurują PowerShell, mają odpowiednie słowo powłoki `nurt`. W sesji albo w `init.nurt` są tłumaczone, gdy są zapisane w notacji PowerShell, a `source` pliku z rozszerzeniem `.ps1` tłumaczy profil instrukcja po instrukcji, zachowuje blok `function prompt { … }` w całości i podaje liczbę instrukcji, których nie udało się przetłumaczyć. Zob. [interactive-shell](interactive-shell.md).

| PowerShell | Nurt |
|---|---|
| `Set-Alias ll Get-ChildItem`, `New-Alias -Name ll -Value Get-ChildItem`, `sal ll Get-ChildItem` | `alias ll = "Get-ChildItem"`; alias jest rozwijany w pierwszym słowie etapu, a wiersz jest następnie poprawiany jak każdy wiersz PowerShell |
| `Set-PSReadLineOption -EditMode Vi`, `-EditMode Emacs`, `-EditMode Windows` | `edit_mode vi`, `edit_mode emacs`, `edit_mode emacs` |
| `Set-PSReadLineKeyHandler -Key Ctrl+x -Function ClearScreen`, `-Chord UpArrow -Function PreviousHistory` | `bind "ctrl-x" clear-screen`, `bind "up" history-previous`; procedura z `-ScriptBlock` nie jest tłumaczona |
| `function prompt { "PS $PWD> " }` | `prompt "PS {dir}> "`; `$PWD`, `$(Get-Location)`, `$env:USERNAME`, `$env:COMPUTERNAME` i `` `n `` są tłumaczone, znak zachęty uruchamiający inne polecenia nie jest |
| `pwsh -Command "LINE"` | `nurt -c "LINE"`; wiersz jest tłumaczony jak każdy wiersz PowerShell |

<a id="running-existing-scripts-without-powershell"></a>

## Uruchamianie istniejących skryptów bez PowerShell

Nurt zawiera interpreter języka PowerShell 7.5. Wykonuje skrypty `.ps1`, moduły i wiersze poleceń `pwsh` bez PowerShell, w systemach Linux, macOS i Windows (x86_64 i aarch64). .NET systemu jest potrzebny tylko skryptom, które używają kodu C#, Windows Forms, WPF albo klasy COM spoza emulacji; instalatory dodają go, gdy komputer go nie ma. Po zainstalowaniu Nurt można odinstalować PowerShell. Interpreter uruchamia się, gdy plik wykonywalny jest wywołany pod nazwą `pwsh`, `powershell` lub `pwsh-preview`, gdy jest wywołany jako `nurt pwsh` albo gdy zmienna `NURT_PERSONALITY` ma wartość `pwsh`. Instalacja tworzy nazwę `pwsh` obok `nurt` i w systemie Windows kojarzy pliki `.ps1`. Nazwa `powershell` działa jak PowerShell 7.5, a nie jak Windows PowerShell 5.1. Wiersz podany do `nurt -c` jest nadal tłumaczony na program Nurt; wiersz podany do `pwsh -Command` jest wykonywany przez interpreter.

<a id="calls-of-pwsh"></a>

## Wywołania `pwsh`

| Wywołanie | Skutek |
|---|---|
| `pwsh -File script.ps1 -Name x -Count 3` | wykonuje skrypt; argumenty są wiązane z jego blokiem `param()` |
| `pwsh -Command "Get-ChildItem /tmp \| Measure-Object"`, `pwsh -c …` | wykonuje tekst; `-Command -` czyta tekst ze standardowego wejścia |
| `pwsh -EncodedCommand <Base64 tekstu UTF-16LE>` | dekoduje i wykonuje tekst |
| `pwsh script.ps1 args`, `#!/usr/bin/env pwsh` | pierwszy argument niebędący opcją jest skryptem |
| `pwsh` | sesja interaktywna; profil `~/.config/powershell/Microsoft.PowerShell_profile.ps1` (Windows: `Documents\PowerShell\Microsoft.PowerShell_profile.ps1`) jest wczytywany, chyba że podano `-NoProfile` |
| `pwsh -NoProfile -NonInteractive -NoLogo -NoExit -WorkingDirectory D` | jak w PowerShell |
| `pwsh -ExecutionPolicy Bypass` | przyjmowane i pomijane; `Get-ExecutionPolicy` zwraca `Bypass` |
| `pwsh -OutputFormat XML`, `-InputFormat XML` | obiekty są zapisywane i odczytywane w formacie CLIXML |
| `pwsh -Version` | wypisuje `PowerShell 7.5.0` |

Kod wyjścia wynosi 0 po powodzeniu, 1 po błędzie kończącym albo gdy ostatnia instrukcja `-Command` ustawia `$?` na `$false`, N po `exit N` oraz 64 przy błędnym wierszu poleceń.

<a id="what-the-interpreter-covers"></a>

## Zakres interpretera

| Obszar | Zakres |
|---|---|
| język | zmienne i zakresy, wszystkie operatory (w tym `-f`, `-replace`, `-split`, `-like`, `-match`, `?:`, `??`, `?.`, `&&`, `\|\|`), `if`, `switch` z `-Regex -Wildcard -File`, pętle z etykietami, `try`/`catch`/`finally`, `trap`, funkcje z `param()`, atrybuty walidacji, `[CmdletBinding()]`, parametry wspólne, `begin`/`process`/`end`/`clean`, splatting, klasy i enumy, `using namespace` i `using module` |
| potok | strumieniowe przekazywanie obiektów z wiązaniem według wartości i według nazwy właściwości, sześć strumieni wyjścia i przekierowania (`2>&1`, `*>`, `3>`), `$ErrorActionPreference` i `-ErrorAction` |
| cmdlety | `Microsoft.PowerShell.Utility`, `Management`, `Security` (podzbiór), `Archive`, `LocalAccounts`, `ThreadJob`, dostawcy `FileSystem`, `Env:`, `Variable:`, `Function:`, `Alias:`, `HKLM:`/`HKCU:` w systemie Windows |
| administracja | `ScheduledTasks`, `NetSecurity`, `Storage`, `NetTCPIP`, `NetAdapter`, `DnsClient`, `CimCmdlets`, `Get-WinEvent`, `ActiveDirectory`, `Hyper-V`, `IISAdministration`, `WebAdministration`; każdy cmdlet wywołuje natywne polecenie Nurt realizujące to samo zadanie |
| typy .NET | emulacja często używanych typów z przestrzeni `System`, `System.IO`, `System.Text`, `System.Collections`, `System.Net`, `System.Security.Cryptography`, `System.Xml`, `System.Diagnostics` i `System.Threading`, na przykład `[System.IO.File]::ReadAllText()`, `[Math]::Round()`, `[DateTime]::UtcNow`, `[Convert]::ToBase64String()` |
| .NET systemu | `Add-Type` z kodem C# albo zestawem, Windows Forms i WPF, w procesie pomocniczym na zainstalowanym .NET SDK albo, w systemie Windows, na .NET Framework 4 |
| COM w systemie Windows | `New-Object -ComObject` i `[Activator]::CreateInstance([type]::GetTypeFromProgID(…))`; `WScript.Shell`, `Scripting.FileSystemObject` i `Shell.Application` działają na poleceniach Nurt, więc ich zmiany można cofnąć; każda inna zarejestrowana klasa działa przez .NET systemu |

<a id="numbers-dates-and-the-language-of-the-system"></a>

## Liczby, daty i język systemu

Interpreter zapisuje liczby i daty tak jak PowerShell: w bieżącej kulturze na ekranie, w tabelach, przez `-f`, `ToString()` i `-join` tablicy oraz w plikach `Export-Csv`, `Set-Content` i `Out-File`; w kulturze niezmiennej w `"$x"`, `[string]$x`, porównaniach i JSON. W polskim systemie `3.14` wypisuje `3,14`, a `"$(3.14)"` daje `3.14`.

Kultura pochodzi w systemie Windows z ustawień regionalnych konta wraz ze zmianami użytkownika, a w systemach Linux i macOS z `LC_ALL`, `LC_MESSAGES` i `LANG`. Skrypt zmienia ją przez `[cultureinfo]::CurrentCulture = "de-DE"`. Zmienna `NURT_PWSH_CULTURE` (na przykład `en-US`) ustawia ją dla jednego uruchomienia w każdym systemie, dzięki czemu skrypt daje ten sam wynik na każdym komputerze. Interpreter zna 235 kultur. `ar-SA`, `fa-IR`, `ps-AF` i `th-TH` mają kalendarz inny niż gregoriański; interpreter zapisuje ich daty w kulturze niezmiennej.

<a id="modules-jobs-and-remote-execution"></a>

## Moduły, zadania i zdalne wykonanie

| Obszar | Zakres |
|---|---|
| moduły | `Import-Module`, manifesty `.psd1`, skrypty `.psm1`, `Export-ModuleMember`, `$env:PSModulePath`, `Install-Module` z PowerShell Gallery |
| zadania | `Start-Job`, `Start-ThreadJob`, `ForEach-Object -Parallel`, `Receive-Job`, `Wait-Job` |
| zdalne wykonanie | `Invoke-Command`, `New-PSSession` i `Enter-PSSession`: `-ComputerName` z protokołem zdalnym przez WS-Management (NTLM lub CredSSP po HTTP i HTTPS, Basic albo bilet Kerberos po HTTPS), `-HostName` i `-SSHTransport` przez natywne polecenia zdalne Nurt po SSH |
| przepływy pracy | `workflow` z `parallel`, `sequence`, `InlineScript` i `foreach -Parallel` |
| konfiguracja żądanego stanu | `configuration` z `Node`, `Import-DscResource` i zasobami `File`, `Script`, `Log` i `Environment`; `Start-DscConfiguration`, `Test-DscConfiguration`, `Get-DscConfiguration`, `Get-DscResource` i `Invoke-DscResource` na tym komputerze |

<a id="the-trash-of-a-script"></a>

## Kosz skryptu

Cmdlety plików, procesów i usług działają przez silnik Nurt. Każda zmiana wprowadzona przez skrypt trafia do logu operacji, dlatego `nurt undo` przywraca na przykład plik usunięty przez `pwsh -Command "Remove-Item /tmp/x.txt"`, a `-WhatIf` oblicza skutek przez `preview` bez wprowadzania zmian.

<a id="limits"></a>

## Ograniczenia

| Sytuacja | Wynik |
|---|---|
| typ lub składowa .NET, których nie ma ani emulacja, ani .NET systemu | błąd kończący `E_DOTNET_UNAVAILABLE` z nazwą typu |
| moduł binarny (`.dll`) | `E_BINARY_MODULE` z nazwą pliku |
| `Add-Type` z kodem C# w systemie bez .NET SDK (Linux, macOS) | `E_ADD_TYPE_UNSUPPORTED` |
| `-ComputerName` zdalnego komputera w cmdlecie CIM albo Hyper-V | `E_PSRP_UNSUPPORTED`; cmdlet należy uruchomić przez `Invoke-Command` |
| klasa COM niezarejestrowana w systemie | `E_COM_UNSUPPORTED` z identyfikatorem ProgID |
| cmdlet lub składowa dostępne tylko w systemie Windows, użyte w systemie Linux lub macOS | `E_PLATFORM` |
| cmdlet administracyjny, którego natywnego polecenia brakuje w danej kompilacji | `E_NOT_IMPLEMENTED` z nazwą polecenia Nurt |
| przepływ pracy z punktami kontrolnymi, wstrzymaniem albo nazwą komputera, konfiguracja z zasobem innym niż `File`, `Script`, `Log` i `Environment` | odrzucane z nazwą nieobsługiwanego elementu |

<a id="moving-a-script-to-a-nurt-program"></a>

## Przeniesienie skryptu do programu Nurt

Interpreter sprawia, że migracja jest opcjonalna. `nurt migrate script.ps1` nadal tłumaczy skrypt na program Nurt, co daje krótsze wyjście Nurt i transakcje `steps`, jak opisują wcześniejsze sekcje.

<!-- Copyright (c) 2026 Dariusz Naharnowicz | Danaco. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
