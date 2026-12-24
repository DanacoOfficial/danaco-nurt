---
title: Nurt dla użytkowników PowerShell
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/cheatsheets/nurt-for-powershell-users.md -->
<!-- Responsibility:   Documents Nurt for PowerShell users. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
<a id="nurt-for-powershell-users"></a>

# Nurt dla użytkowników PowerShell

Każdy wiersz zestawia polecenie PowerShell z jego postacią w Nurt. Ostatnia kolumna podaje, czy Nurt poprawia nawyk automatycznie, odrzuca go błędem zawierającym poprawkę, czy odrzuca go błędem bez programu i prosi o program z danego wiersza.

Ścieżki pochodzą z hosta z systemem Windows, a parametr wywołania `base` ma wartość `C:/Users/user`.

<a id="files-and-directories"></a>

## Pliki i katalogi

| Reguła | PowerShell | Nurt | Wynik |
|---|---|---|---|
| P01 | `Get-ChildItem -Path C:\Users\user\app` | `list "C:/Users/user/app" hidden: false` | poprawiane automatycznie |
| P02 | `Get-ChildItem C:\Users\user\app -Recurse -Filter *.go` | `find "C:/Users/user/app" glob: "**/*.go" type: any hidden: false` | poprawiane automatycznie |
| P06 | `Copy-Item C:\Users\user\app C:\Users\user\backup -Recurse` | `copy "C:/Users/user/app" to: "C:/Users/user/backup"` | poprawiane automatycznie |
| P07 | `Move-Item C:\Users\user\a.txt C:\Users\user\archive` | `move "C:/Users/user/a.txt" to: "C:/Users/user/archive" on_conflict: error` | poprawiane automatycznie |
| P08 | `Remove-Item C:\Users\user\app\build -Recurse -Force` | `remove "C:/Users/user/app/build" on_missing: error` | poprawiane automatycznie |
| P09 | `New-Item -ItemType Directory -Path C:\Users\user\app\out` | `create "C:/Users/user/app/out" type: directory` | poprawiane automatycznie |
| P10 | `Rename-Item C:\Users\user\a.txt -NewName b.txt` | `rename path: "C:/Users/user/a.txt" to: "b.txt"` | poprawiane automatycznie |
| P11 | `Test-Path C:\Users\user\a.txt` | `info "C:/Users/user/a.txt"` | poprawiane automatycznie |

<a id="reading-and-searching-text"></a>

## Odczyt i wyszukiwanie tekstu

| Reguła | PowerShell | Nurt | Wynik |
|---|---|---|---|
| P03 | `Get-Content C:\Users\user\a.log -Tail 20` | `read "C:/Users/user/a.log" last: 20` | poprawiane automatycznie |
| P05 | `Select-String -Pattern todo -Path C:\Users\user\app\a.go` | `search /todo/ "C:/Users/user/app/a.go" case_sensitive: false` | poprawiane automatycznie: Select-String domyślnie ignoruje wielkość liter, więc wzorzec nie rozróżnia wielkości liter |
| P21 | `Get-FileHash C:\Users\user\a.zip -Algorithm SHA256` | `hash "C:/Users/user/a.zip" algorithm: sha256` | poprawiane automatycznie |
| P20 | `Compare-Object (Get-Content a.txt) (Get-Content b.txt)` | `diff "C:/Users/user/a.txt" "C:/Users/user/b.txt"` | poprawiane automatycznie: porównywane są tylko pliki; ścieżki względne są rozwiązywane względem parametru wywołania base |

<a id="writing-text"></a>

## Zapis tekstu

| Reguła | PowerShell | Nurt | Wynik |
|---|---|---|---|
| P04 | `Add-Content C:\Users\user\app\.gitignore -Value dist/` | `write "C:/Users/user/app/.gitignore" "dist/\n" mode: append` | poprawiane automatycznie |

<a id="registry"></a>

## Rejestr

| Reguła | PowerShell | Nurt | Wynik |
|---|---|---|---|
| P12 | `Get-ItemProperty -Path HKCU:\Software\Example -Name Mode` | `read "registry:/HKCU/Software/Example/Mode"` | poprawiane automatycznie |
| P13 | `Set-ItemProperty -Path HKCU:\Software\Example -Name Mode -Value 3 -Type DWord` | `write "registry:/HKCU/Software/Example/Mode" "3" value_type: dword mode: overwrite` | poprawiane automatycznie |

<a id="pipelines"></a>

## Potoki

| Reguła | PowerShell | Nurt | Wynik |
|---|---|---|---|
| P15 | `Get-ChildItem C:\Users\user\app -Recurse \| Where-Object { $_.Length -gt 1MB }` | `find "C:/Users/user/app" type: any hidden: false \|> filter size > 1mib` | poprawiane automatycznie |
| P16 | `Get-Process \| Select-Object -First 5` | `processes \|> first 5` | poprawiane automatycznie |
| P17 | `Get-Process \| Sort-Object WorkingSet -Descending` | `processes \|> sort memory order: desc` | poprawiane automatycznie |
| P18 | `Get-Process \| Measure-Object` | `processes \|> count` | poprawiane automatycznie |
| P19 | `Get-Process \| ForEach-Object { Write-Host $_.Name }` | `processes \|> select name` | błąd bez poprawki: pętle są zastępowane potokami; należy zapisać potok wybierający pole |

<a id="processes-and-services"></a>

## Procesy i usługi

| Reguła | PowerShell | Nurt | Wynik |
|---|---|---|---|
| P22 | `Stop-Process -Id 8120 -Force` | `processes pid: 8120 \|> stop signal: kill` | poprawiane automatycznie |
| P22b | `Suspend-Process -Id 8120` | `processes pid: 8120 \|> suspend` | poprawiane automatycznie |
| P22c | `Resume-Process -Id 8120` | `processes pid: 8120 \|> resume` | poprawiane automatycznie |
| P22d | `Get-Process -Name nginx \| Stop-Process` | `processes name: "nginx" \|> stop` | poprawiane automatycznie |
| P22f | `[Environment]::Exit(3)` | `exit 3` | poprawiane automatycznie |
| P23 | `Start-Process npm -ArgumentList 'test' -WorkingDirectory C:\Users\user\app -Wait` | `run ["npm", "test"] cwd: "C:/Users/user/app" wait: forever` | poprawiane automatycznie |
| P24 | `Restart-Service nginx` | `services name: "nginx" \|> restart` | poprawiane automatycznie |
| P31 | `$env:PATH` | `environment name: "PATH"` | poprawiane automatycznie |
| P40 | `Get-Volume` | `disks` | poprawiane automatycznie |
| P37 | `Get-WinEvent -LogName System -MaxEvents 50` | `logs source: "System" limit: 50` | poprawiane automatycznie |
| P39 | `Get-CimInstance -ClassName Win32_OperatingSystem` | `windows.cim "Win32_OperatingSystem"` | poprawiane automatycznie |

<a id="network"></a>

## Sieć

| Reguła | PowerShell | Nurt | Wynik |
|---|---|---|---|
| P25 | `Invoke-WebRequest https://example.com/a.zip -OutFile C:\Users\user\a.zip` | `http.download "https://example.com/a.zip" "C:/Users/user/a.zip"` | poprawiane automatycznie |
| P38 | `Test-Connection example.com` | `network.ping "example.com"` | poprawiane automatycznie |
| P09b | `New-Item -ItemType SymbolicLink -Path C:\Users\user\current -Value C:/Users/user/app/v2` | `create "C:/Users/user/current" type: link target: "C:/Users/user/app/v2"` | poprawiane automatycznie: -Value dowiązania jest jego celem |
| P22g | `Wait-Process -Name nginx` | `while (processes name: "nginx" \|> count) > 0 limit: 1h { sleep 1s }` | błąd z poprawką: żadne polecenie nie czeka na proces; poprawką jest pętla sprawdzająca listę procesów |
| P38b | `Resolve-DnsName example.com` | `network.resolve "example.com"` | poprawiane automatycznie |

<a id="archives"></a>

## Archiwa

| Reguła | PowerShell | Nurt | Wynik |
|---|---|---|---|
| P29 | `Expand-Archive -Path C:\Users\user\a.zip -DestinationPath C:\Users\user\data` | `archive.extract "C:/Users/user/a.zip" into: "C:/Users/user/data" on_conflict: error` | poprawiane automatycznie |

<a id="control-flow"></a>

## Przepływ sterowania

| Reguła | PowerShell | Nurt | Wynik |
|---|---|---|---|
| P50a | `if (Test-Path C:\Users\user\app\build) { Remove-Item C:\Users\user\app\build -Recurse -Force }` | `when exists("C:/Users/user/app/build") {     remove "C:/Users/user/app/build" on_missing: error }` | poprawiane automatycznie |
| P50b | `try { Remove-Item C:\Users\user\app\build -Recurse -Force } catch { exit 2 }` | `try {     remove "C:/Users/user/app/build" on_missing: error } on_error as e {     exit 2 }` | poprawiane automatycznie: ciało jest wycofywane przed uruchomieniem procedury obsługi, czego PowerShell nie robi |
| P50c | `foreach ($i in 1..3) { Remove-Item C:\Users\user\app\build -Recurse -Force }` | `each 1..3 as i {     remove "C:/Users/user/app/build" on_missing: error }` | poprawiane automatycznie |
| P50d | `for ($i = 1; $i -le 9; $i += 2) { Remove-Item C:\Users\user\app\build -Recurse -Force }` | `each 1..9 as i step: 2 {     remove "C:/Users/user/app/build" on_missing: error }` | poprawiane automatycznie |

<a id="other"></a>

## Pozostałe

| Reguła | PowerShell | Nurt | Wynik |
|---|---|---|---|
| P26 | `Start-Sleep -Seconds 5` | `sleep 5s` | poprawiane automatycznie |
| P04b | `Get-Process \| Tee-Object C:\Users\user\p.txt -Append` | `processes \|> write "C:/Users/user/p.txt" mode: append` | poprawiane automatycznie: Tee-Object na końcu potoku to Out-File; w środku potoku nie ma tłumaczenia |
| P43 | `Add-MpPreference -ExclusionPath C:\Users\user\build` | `defender.exclusion "C:/Users/user/build"` | poprawiane automatycznie: cmdlety modułu Defender stają się grupą defender: Get-MpComputerStatus, Get-MpPreference, Get-MpThreat, Start-MpScan, Update-MpSignature i Remove-MpPreference |
| P41 | `Disable-ScheduledTask -TaskName Backup` | `schedule.pause "Backup"` | poprawiane automatycznie: zadanie harmonogramu jest harmonogramem; Start, Unregister i Enable dają schedule.run, schedule.remove i schedule.resume |
| P41b | `schtasks /create /tn Backup /tr C:\Users\user\backup.cmd /sc daily /st 03:00` | `schedule.create "Backup" cron: "0 3 * * *" action: (run ["C:/Users/user/backup.cmd"])` | poprawiane automatycznie: schtasks /create z harmonogramem daily, hourly lub minute staje się schedule.create; program z /tr jest dzielony na białych znakach |
| P19b | `Get-Content C:\Users\user\a.txt \| ForEach-Object { $_ -replace 'a', 'b' }` | `lines "C:/Users/user/a.txt" \|> replace /a/i "b"` | poprawiane automatycznie: -replace pomija wielkość liter, tak jak flaga i wzorca; -creplace zachowuje wielkość liter |
| P32 | `$total = 2 * 21 + 1` | `let total = evaluate 2 * 21 + 1` | poprawiane automatycznie: wyrażenie jest czytane według kolejności działań PowerShell; `-f`, `-replace`, `-split`, `-join`, metody tekstu i `[math]::` opisuje przewodnik powershell-migration |
| P32b | `$tag = "run-$PID"` | `let tag = evaluate format("run-{}", pid())` | poprawiane automatycznie: `$PID`, `$env:NAME` w wyrażeniu, `[Environment]::MachineName` i `GetEnvironmentVariable` to `pid()`, `env("NAME")`, `hostname()` i `env(name)` |
| P31b | `$env:CI = '1'` | `session env: {"CI": "1"}` | poprawiane automatycznie: zmienna jest ustawiana dla późniejszych uruchomień sesji; `$env:NAME = $null` i `Remove-Item Env:NAME` dają `null` |
| P30 | `Set-Location C:\Users\user\app` | `run ["make"] cwd: "C:/Users/user/app"` | błąd bez poprawki: nie ma katalogu bieżącego; należy przekazać katalog następnego programu jako cwd lub base |
| P42 | `Invoke-Expression $command` | `run ["git", "status"] cwd: "C:/Users/user"` | błąd bez poprawki: tekst jest tekstem PowerShell, którego nie uruchamia się jako programu; tekst języka uruchamia eval, a tekst zapisany wprost jest tłumaczony |

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
