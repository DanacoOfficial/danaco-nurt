<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/powershell.md -->
<!-- Responsibility:   Specifies the compatibility of the PowerShell interpreter with PowerShell 7.5. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-24 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="powershell-compatibility"></a>

# Zgodność z PowerShell

Interpreter osobowości `pwsh` wykonuje skrypty PowerShell 7.5 bez instalacji
PowerShell i bez środowiska uruchomieniowego .NET. Ten dokument określa język,
obiekty, polecenia, moduły i interfejs procesu, które udostępnia interpreter,
oraz korpus, względem którego mierzona jest zgodność. Zachowanie, którego
dokument nie wymienia, jest zachowaniem PowerShell 7.5 w tym samym systemie
operacyjnym.

<a id="identification"></a>

## Identyfikacja

| Element | Wartość |
|---|---|
| `$PSVersionTable.PSVersion` | `7.5.0`; stała znajduje się w jednym pliku źródłowym i zmienia się wyłącznie wraz z listą zmienionych zachowań |
| `$PSVersionTable.PSEdition` | `Core` |
| `$PSVersionTable.Platform` | `Win32NT` w Windows, `Unix` w Linuksie i macOS |
| `$PSVersionTable.OS` | opis systemu operacyjnego podany przez warstwę hosta |
| `$PSVersionTable.Nurt` | `Danaco Nurt 0.1.6 (PowerShell 7.5 compatible)` |
| `$PSVersionTable.PSCompatibleVersions` | `1.0`, `2.0`, `3.0`, `4.0`, `5.0`, `5.1`, `6.0`, `7.0`, `7.5` |
| `$IsWindows`, `$IsLinux`, `$IsMacOS` | dokładnie jedna ma wartość `$true` |
| `$IsCoreCLR` | `$true` |
| `$PSHOME` | `<directory of the executable>/share/powershell` |

Polecenie `pwsh -Version` wyświetla `PowerShell 7.5.0` i kończy się kodem 0.

<a id="language"></a>

## Język

Parser jest napisany w języku Rust na podstawie udokumentowanego zachowania
PowerShell. Nazwy węzłów drzewa składni są nazwami klas z
`System.Management.Automation.Language`, dzięki czemu drzewo można porównać z
drzewem, które PowerShell buduje dla tego samego tekstu.

| Obszar | Elementy |
|---|---|
| Zmienne i zakresy | `$global:`, `$script:`, `$local:`, `$private:`, `$using:`; zmienne automatyczne (`$_`, `$PSItem`, `$args`, `$input`, `$?`, `$LASTEXITCODE`, `$PSScriptRoot`, `$PSCommandPath`, `$MyInvocation`, `$PSBoundParameters`, `$PSCmdlet`, `$PSVersionTable`, `$Error`, `$matches`, `$env:`, `$HOME`, `$PWD`, `$PID`, `$Host`, `$ExecutionContext`); zmienne preferencji (`$ErrorActionPreference`, `$ProgressPreference`, `$VerbosePreference`, `$WarningPreference`, `$InformationPreference`, `$ConfirmPreference`, `$WhatIfPreference`, `$OutputEncoding`, `$PSNativeCommandArgumentPassing`); zmienne tylko do odczytu i stałe; `Set-StrictMode -Version 1`, `2`, `3` i `Latest` |
| Literały | teksty w apostrofach i w cudzysłowach z rozwijaniem `$name`, `${name with spaces}` i `$(expression)`; sekwencje `` `n ``, `` `t ``, `` `0 ``, `` `a ``, `` `e ``, `` `u{1F600} ``; teksty wielowierszowe (here-string); liczby `0x1F`, `0b101`, `1e3` z przyrostkami `kb mb gb tb pb`, `d`, `l`, `u`, `ul`, `y`, `s`, `uy`, `us`; tablice `@()`, `1,2,3`, `,$x`; tablice skrótów `@{}` i `[ordered]@{}`; `[pscustomobject]@{}` |
| Arytmetyka | `+ - * / % ++ --`; przejście z `int` przez `long` do `double` przy przepełnieniu; `/` zwraca `int` tylko wtedy, gdy wynik jest całkowity; zaokrąglanie do parzystej w `[math]::Round`; `+` i `*` dla tekstów i tablic |
| Porównania | `-eq -ne -gt -ge -lt -le -like -notlike -match -notmatch -replace -split -join -contains -notcontains -in -notin -is -isnot -as` z odmianami `i` oraz `c`; kolekcja po lewej stronie jest filtrowana; `$matches` |
| Logika i bity | `-and -or -xor -not !`, `-band -bor -bxor -bnot -shl -shr` |
| Operatory specjalne | `-f` z formatami złożonymi .NET (`{0:N2}`, `{0:yyyy-MM-dd}`, `{0,10}`), `..`, `?:`, `??`, `??=`, `?.`, `?[]`, `&&`, `\|\|`, `&`, `.`, `::`, przekazywanie parametrów z kolekcji `@`, rzutowanie `[type]`, `[ref]` |
| Przekierowania | `> >> 2> 2>> 3> 4> 5> 6> *> >&1 2>&1 *>&1`; `<` jest odrzucane z komunikatem PowerShell |
| Sterowanie | `if`, `switch` (`-Regex -Wildcard -Exact -CaseSensitive -File`, `default`), `for`, `foreach`, `while`, `do while`, `do until`, `break` i `continue` z etykietą, `return`, `exit`, `throw`, `trap`, `try`, `catch [Type]`, `finally` |
| Funkcje | `function`, `filter`, `param()` z typami i wartościami domyślnymi, `[switch]`, `[Parameter()]` ze wszystkimi właściwościami, `[Alias()]`, atrybuty walidacji (`ValidateSet`, `ValidateRange`, `ValidatePattern`, `ValidateScript`, `ValidateNotNull`, `ValidateNotNullOrEmpty`, `ValidateCount`, `ValidateLength`, `ArgumentCompleter`), `[CmdletBinding()]` z `SupportsShouldProcess`, `ConfirmImpact` i `DefaultParameterSetName`, `[OutputType()]`, `begin`, `process`, `end`, `clean`, `dynamicparam` w postaci prostej, parametry wspólne, `$PSCmdlet.ShouldProcess()`, `ShouldContinue`, `ThrowTerminatingError`, `Write-Progress` |
| Klasy i wyliczenia | `class` z właściwościami typowanymi, wartościami domyślnymi, metodami, konstruktorami z `: base()` i `: this()`, `static`, `hidden`, dziedziczeniem oraz interfejsami `IComparable`, `IEquatable`, `IDisposable`; `enum` z `[Flags()]` i typem bazowym; `using namespace`, `using module`; `using assembly` kończy się błędem dla zestawu, który nie jest emulowany |
| Skrypty | `#requires -Version`, `-Modules`, `-PSEdition`, `-RunAsAdministrator`; wiersz interpretera `#!/usr/bin/env pwsh`; pomoc w komentarzach; `param()` na poziomie skryptu; `$MyInvocation.MyCommand.Path` |
| Zadania | `Start-Job` (proces potomny interpretera), `Start-ThreadJob`, `ForEach-Object -Parallel -ThrottleLimit`, `Receive-Job`, `Wait-Job`, `Get-Job`, `Remove-Job`, `[runspacefactory]::CreateRunspace`, `[powershell]::Create` z `AddScript` i `Invoke` |

<a id="net-types"></a>

## Typy .NET

Skrypty widzą podzbiór biblioteki klas bazowych .NET, emulowany w języku Rust
pod nazwami .NET. Typ lub składowa spoza podzbioru wywołuje błąd kończący
`E_DOTNET_UNAVAILABLE`, który podaje nazwę typu lub składowej. `Add-Type` z
kodem źródłowym C# albo z zestawem, Windows Forms, WPF i klasy COM inne niż
emulowane działają w procesie pomocniczym na platformie .NET systemu:
zainstalowanym .NET SDK albo, w Windows, .NET Framework 4. Interpreter
uruchamia ten proces przy pierwszym użyciu i przekazuje mu wywołania,
właściwości i zdarzenia. Podzbiór jest dobierany na podstawie statystyki użycia
w korpusie (`tools/ps-usage/scan.ps1`): co najmniej 95 procent odwołań do typów
w warstwie T3 jest rozwiązywanych bez tego błędu. Interfejs `TypeProvider`
środowiska uruchomieniowego dopuszcza drugiego dostawcę, na przykład most do
zainstalowanego środowiska .NET, bez zmiany warstwy języka.

<a id="native-programs"></a>

## Programy natywne

| Element | Zachowanie |
|---|---|
| Wyszukiwanie | katalogi z `$env:PATH`; w Windows rozszerzenia z `$env:PATHEXT`; program w katalogu bieżącym wymaga przedrostka `./` |
| Argumenty | `$PSNativeCommandArgumentPassing` ma wartość `Standard` w Linuksie i macOS oraz `Windows` w Windows; przy wartości `Windows` argumenty dla `.bat`, `.cmd`, `.js`, `.vbs`, `.wsf`, `cmd.exe`, `cscript.exe`, `wscript.exe` i `msiexec.exe` są przekazywane dosłownie; `--%` zatrzymuje analizę |
| Wyjście | standardowe wyjście jest dzielone na wiersze i zapisywane do strumienia powodzenia jako teksty; standardowe wyjście błędów staje się rekordami błędów tylko przy `2>&1`; przekierowanie do pliku i potok do innego programu przenoszą bajty bez zmian |
| Kod wyjścia | `$LASTEXITCODE` przechowuje kod; `$?` ma wartość `$true`, gdy kod jest równy 0; `$PSNativeCommandUseErrorActionPreference` zamienia kod różny od zera na błąd |
| Kodowanie | `[Console]::OutputEncoding` i `$OutputEncoding` to w każdym systemie UTF-8 bez znacznika kolejności bajtów; `Out-File` i `Set-Content` zapisują `utf8NoBOM` |
| Skrypty jako programy | `./script.ps1` uruchamia skrypt w nowym zakresie |

<a id="streams-errors-and-exit-codes"></a>

## Strumienie, błędy i kody wyjścia

| Zdarzenie | Wynik |
|---|---|
| Błąd kończący (`throw`, błąd składni, wyjątek emulowanego typu) | kończy instrukcję; w `try` trafia do `catch`; w pozostałych przypadkach jest zapisywany w widoku zwięzłym, a przy `-File` lub `-Command` proces kończy się kodem 1 |
| Błąd niekończący (`Write-Error`, `WriteError` polecenia cmdlet) | jest dodawany do `$Error` i zapisywany do strumienia 2, a wykonanie trwa dalej; `-ErrorAction Stop` zmienia go w błąd kończący |
| `exit N` | przy `-File` proces kończy się kodem N |
| `-Command` | kod 0, gdy `$?` ostatniej instrukcji ma wartość `$true`, w przeciwnym razie kod 1; wartość `$LASTEXITCODE` staje się kodem tylko po jawnym `exit` albo gdy ostatnią instrukcją jest program natywny |
| Funkcja nieobsługiwana | błąd kończący z kodem Nurt (poniżej); komunikat podaje typ lub plik i wskazuje rozwiązanie zastępcze |

Istnieje sześć strumieni (powodzenie, błąd, ostrzeżenie, szczegóły, debugowanie,
informacje) oraz strumień postępu. Zmienne preferencji i parametry wspólne
określają działanie każdego strumienia.

<a id="modules"></a>

## Moduły

| Element | Zachowanie |
|---|---|
| Ścieżka wyszukiwania | `$env:PSModulePath`, z separatorem `;` w Windows i `:` w pozostałych systemach; wartość domyślna obejmuje katalog użytkownika (`~/.local/share/powershell/Modules` w Linuksie i macOS, `Documents\PowerShell\Modules` w Windows), katalog współdzielony (`/usr/local/share/powershell/Modules`, `C:\Program Files\PowerShell\Modules`) oraz `$PSHOME/Modules`, który zawiera moduły wbudowane w Nurt |
| Układ | `<Name>/<Version>/<Name>.psd1` i `<Name>/<Name>.psd1`, `<Name>/<Name>.psm1`; wybierana jest najnowsza wersja, tak jak wybiera ją `Import-Module` |
| `Import-Module` | nazwa, ścieżka do pliku `.psd1` lub `.psm1` albo katalog; `-Force -Prefix -Function -Cmdlet -Variable -Alias -PassThru -Global -MinimumVersion -MaximumVersion -RequiredVersion -DisableNameChecking` |
| Manifest | plik danych `.psd1` z jedną tablicą skrótów; klucze `RootModule ModuleVersion GUID Author CompanyName Copyright Description PowerShellVersion CompatiblePSEditions RequiredModules NestedModules ScriptsToProcess TypesToProcess FormatsToProcess FunctionsToExport CmdletsToExport VariablesToExport AliasesToExport FileList PrivateData`; dozwolone są wyłącznie literały (teksty, liczby, `$true`, `$false`, `$null`, tablice, tablice skrótów); inne wyrażenia są błędami, tak jak w `Test-ModuleManifest` |
| Moduł skryptowy | plik `.psm1` działa w zakresie modułu; `Export-ModuleMember` wybiera eksporty; bez niego i bez manifestu eksportowana jest każda funkcja |
| Zakres | funkcje prywatne są niewidoczne po imporcie; zmienne `$script:` należą do modułu; `$PSScriptRoot` jest katalogiem modułu |
| Polecenia | `Get-Module -ListAvailable`, `Remove-Module`, `Get-Command -Module`, `using module`, `#requires -Modules` |
| Galeria | `Find-Module`, `Install-Module` i `Save-Module` używają API PowerShell Gallery w wersji 2 (`https://www.powershellgallery.com/api/v2/`); pakiet jest archiwum `.nupkg` rozpakowywanym do katalogu modułu |
| Moduły binarne | moduł z plikiem `.dll` jako modułem głównym lub zagnieżdżonym kończy się błędem `E_BINARY_MODULE` |
| Wbudowane w Nurt | `Microsoft.PowerShell.Management`, `Microsoft.PowerShell.Utility`, `Microsoft.PowerShell.Security` (podzbiór), `Microsoft.PowerShell.Host`, `Microsoft.PowerShell.Diagnostics`, `Microsoft.PowerShell.Archive`, `Microsoft.PowerShell.LocalAccounts`, `PSReadLine` (obiekty opcji bez skutku), `ThreadJob`, `CimCmdlets` (Windows) oraz moduły administracyjne |

<a id="execution-policy-and-privileges"></a>

## Zasady wykonywania i uprawnienia

`Get-ExecutionPolicy` zwraca `Bypass` w każdym systemie. `Set-ExecutionPolicy`
jest przyjmowane i nie ma skutku; `-ExecutionPolicy` w wierszu poleceń jest
przyjmowane i pomijane. Skrypt działa z uprawnieniami konta.
`Start-Process -Verb RunAs` używa mechanizmu uprawnień Nurt.

<a id="command-line"></a>

## Wiersz poleceń

| Opcja | Wartość | Skutek |
|---|---|---|
| `-Command`, `-c` | tekst lub `-` | uruchamia tekst; pozostała część wiersza jest łączona spacjami; `-` odczytuje standardowe wejście |
| `-File`, `-f` | ścieżka i argumenty | uruchamia skrypt i wiąże argumenty z jego `param()`; bez `-File` ścieżką skryptu jest pierwszy argument, który nie jest opcją |
| `-EncodedCommand`, `-e`, `-ec` | Base64 tekstu UTF-16LE | dekoduje i uruchamia |
| `-NoProfile`, `-NoLogo`, `-NonInteractive`, `-NoExit` | brak | jak w `pwsh`; profil jest odczytywany tylko w sesji interaktywnej bez `-NoProfile` |
| `-ExecutionPolicy`, `-ep` | zasada | przyjmowana i pomijana |
| `-WorkingDirectory`, `-wd` | ścieżka | ustawia katalog roboczy |
| `-InputFormat`, `-OutputFormat` | `Text`, `XML` | `XML` odczytuje i zapisuje CLIXML |
| `-Version`, `-v` | brak | wyświetla `PowerShell 7.5.0` |
| `-Interactive`, `-STA`, `-MTA`, `-ConfigurationName`, `-SettingsFile`, `-WindowStyle`, `-CustomPipeName` | wartość | przyjmowane; opcja bez skutku zapisuje ostrzeżenie do strumienia 3 |
| `-SSHServerMode`, `-ServerMode` | brak | obsługuje protokół zdalny PowerShell na standardowym wejściu i wyjściu |
| `-?` | brak | wyświetla tekst pomocy `pwsh` |

Profilem jest `~/.config/powershell/Microsoft.PowerShell_profile.ps1` w Linuksie
i macOS oraz `Documents\PowerShell\Microsoft.PowerShell_profile.ps1` w Windows.
Kody wyjścia: 0 oznacza powodzenie; 1 błąd kończący albo `$?` o wartości
`$false` dla ostatniej instrukcji `-Command`; N po `exit N`; 64 nieprawidłową
opcję.

<a id="output-and-formatting"></a>

## Wyjście i formatowanie

1. `Out-Default` formatuje obiekty typów domyślnych za pomocą widoków:
   `FileInfo` i `DirectoryInfo` (`Mode LastWriteTime Length Name`),
   `Process`, `ServiceController`, `PSCustomObject`, `Hashtable` (`Name Value`),
   `DateTime` i `TimeSpan`.
2. Gdy żaden widok nie ma zastosowania, obiekty mające do czterech właściwości
   są zapisywane jako tabela, a obiekty mające pięć lub więcej jako lista.
3. Szerokością jest wartość `COLUMNS`, szerokość terminala albo 120 znaków, gdy
   wyjściem nie jest terminal.
4. Dostępne są `Format-Table` (`-AutoSize -Wrap -Property -GroupBy -HideTableHeaders`),
   `Format-List`, `Format-Wide`, `Format-Custom` (podzbiór) i `Out-String`
   (`-Stream -Width`).
5. Sekwencje ANSI z `$PSStyle` są zapisywane wyłącznie do terminala.

<a id="nurt-error-codes"></a>

## Kody błędów Nurt

Każdy kod jest przekazywany przez błąd kończący, którego komunikat podaje
przyczynę.

| Kod | Kiedy występuje |
|---|---|
| `E_DOTNET_UNAVAILABLE` | skrypt używa typu lub składowej .NET, która nie jest emulowana ani dostępna w .NET systemu |
| `E_BINARY_MODULE` | moduł ma plik `.dll` jako moduł główny lub zagnieżdżony |
| `E_ADD_TYPE_UNSUPPORTED` | `Add-Type` otrzymuje kod źródłowy, a system nie ma kompilatora C# |
| `E_PSRP_UNSUPPORTED` | polecenie cmdlet CIM lub Hyper-V wskazuje komputer zdalny, do którego dociera wyłącznie `Invoke-Command` |
| `E_PLATFORM` | polecenie lub składowa istnieje tylko w innym systemie operacyjnym |
| `E_NOT_IMPLEMENTED` | polecenie cmdlet jest zadeklarowane, ale jego natywne polecenie Nurt nie jest dostępne |
| `E_COM_UNSUPPORTED` | `New-Object -ComObject` wskazuje klasę, która nie jest emulowana ani zarejestrowana w systemie, albo skrypt wywołuje składową, której emulowana klasa nie ma |

<a id="exclusions"></a>

## Wyłączenia

| Element | Przyczyna |
|---|---|
| Windows PowerShell 5.1 jako osobny produkt | pozostaje składnikiem systemu Windows; nazwa `powershell` wybiera tryb PowerShell 7 |
| Moduły binarne (`.dll`) | wymagają środowiska uruchomieniowego .NET (`E_BINARY_MODULE`) |
| `Add-Type` z F# lub Visual Basic | kompilowany jest wyłącznie C# |
| `Add-Type` z C# w Linuksie i macOS bez .NET SDK | wymaga kompilatora z SDK (`E_ADD_TYPE_UNSUPPORTED`) |
| Windows Forms, WPF i obiekty COM poza Windows | części systemu Windows |
| Przepływy pracy z punktami kontrolnymi, wstrzymywaniem lub nazwą komputera; konfiguracje z zasobami innymi niż `File`, `Script`, `Log` i `Environment` | odrzucane z nazwą nieobsługiwanego elementu |
| Basic przez WSMan po zwykłym HTTP | Basic używa HTTPS (port 5986), ponieważ nie szyfruje komunikatów; NTLM, CredSSP i Kerberos je szyfrują i używają HTTP (port 5985), chyba że podano `-UseSSL` (statyczna kompilacja musl korzysta z Kerberos przez `curl` i HTTPS); `-HostName` używa SSH |
| PowerShell Editor Services | program .NET |
| `System.Reflection` poza `GetType()`, `Name`, `FullName` i `GetMembers` dla typów emulowanych, `System.Data`, `System.DirectoryServices`, `System.Management` | zastąpione poleceniami cmdlet o tym samym zadaniu |

<a id="conformance-corpus"></a>

## Korpus zgodności

Korpus ma pięć warstw. Jego układ opisuje `tests/ps/README.md`.

| Warstwa | Źródło | Licencja | Użycie |
|---|---|---|---|
| T1 | testy `test/powershell` z `PowerShell/PowerShell` przy znaczniku `v7.5.0`: `Language/Parser`, `Language/Operators`, `Language/Scripting`, `Language/Classes`, `Language/Interop` (bez `DotNet`), `Modules/Microsoft.PowerShell.Utility`, `Modules/Microsoft.PowerShell.Management`, `Modules/Microsoft.PowerShell.Core`, `engine/Basic` | MIT | pobierane w ciągłej integracji, nigdy nie są kopiowane do repozytorium, uruchamiane bez zmian przez wbudowany podzbiór Pester; każdy pominięty test jest wymieniony z przyczyną w `tests/ps/xfail.toml` |
| T2 | skrypty projektu (ok. 1500 przypadków dotyczących analizy leksykalnej, operatorów, konwersji, formatowania i błędów) oraz każdy plik z T1 i T3 | Apache-2.0 | nagrania PowerShell 7.5 (drzewo składni jako JSON, wyjście, strumienie, kod wyjścia) przechowywane jako pliki `.golden` |
| T3 | skrypty otwartych projektów wymienionych w `tests/ps/t3-sources.toml` oraz skrypty PowerShell tego repozytorium | licencje podane w tym pliku | uruchamiane z `-File` i zaślepkami narzędzi zewnętrznych; wynik jest porównywany z nagraniem |
| T4 | projekt Pester | Apache-2.0, do potwierdzenia | etap opcjonalny: oryginalny moduł Pester 5 uruchomiony w interpreterze; nie jest warunkiem wydania, ponieważ Pester używa wewnętrznych interfejsów `ScriptBlock` i `SessionState` |
| T5 | przykłady z dokumentacji PowerShell | CC BY 4.0 | dane wejściowe wyłącznie w ciągłej integracji; nie są przechowywane w repozytorium |

Przed obliczeniem progów wyłączane są testy T1 z następującymi znacznikami:
`RequireAdminOnWindows`, `RequireSudoOnUnix`, `Slow`, a także testy używające
`Add-Type`, COM, `System.Reflection`, pracy zdalnej lub trybu Windows
PowerShell 5.1.

| Próg | Warunek |
|---|---|
| G1 | zaliczonych jest 70 procent testów z `Language/Parser`, `Language/Operators` i `Language/Scripting` |
| G2 | zaliczonych jest 90 procent testów T1 z wymienionych katalogów |
| G3 | zaliczonych jest 100 procent testów z `tests/ps/must-pass.toml`; każdy inny niezaliczony test jest wymieniony z przyczyną w `tests/ps/xfail.toml` |

Zmiana testu z `xfail` na zaliczony usuwa jego wpis z `tests/ps/xfail.toml` w
tym samym pull requeście.

<a id="oracle-tools"></a>

## Narzędzia wzorcowe

| Narzędzie | Zadanie |
|---|---|
| `tools/ps-oracle/record-output.ps1` | uruchamia skrypt w PowerShell 7.5 i zapisuje wyjście, strumienie i kod wyjścia do pliku `.golden` |
| `tools/ps-usage/scan.ps1` | przechodzi drzewa składni skryptów korpusu i zlicza używane typy i składowe .NET; wynikiem jest lista typów do emulacji uporządkowana według użycia |
| `.github/workflows/ps-oracle.yml` | uruchamia nagrywanie na maszynach Linux, macOS i Windows z zainstalowanym PowerShell i przesyła nagrania jako artefakt |

<a id="related-documents"></a>

## Dokumenty powiązane

`tests/ps/README.md` opisuje układ korpusu, a
`tools/ps-oracle/README.md` narzędzie
nagrywające.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
