---
title: Pliki wsadowe (cmd)
order: 14
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/site/cmd.md -->
<!-- Responsibility:   Documents the cmd interpreter of Nurt. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-24 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Pliki wsadowe (cmd)

Osobowość `cmd` programu wykonuje pliki wsadowe (`.bat`, `.cmd`) i wiersze
poleceń według reguł `cmd.exe`, bez `cmd.exe` na komputerze. Osobowość wybiera
nazwa, pod którą program startuje (`cmd` albo `cmd.exe`), zmienna środowiska
`NURT_PERSONALITY=cmd` albo polecenie `nurt cmd`. Instalator dla Windows może ją
zarejestrować jako `cmd.exe` i jako polecenie typów plików `.bat` i `.cmd`.
Pełne zachowanie opisuje `spec/cmd.md`.

## Uruchamianie

| Postać | Skutek |
|---|---|
| `cmd /C polecenie` | wykonuje polecenie i kończy się jego kodem wyjścia |
| `cmd /K polecenie` | wykonuje polecenie i pozostaje w sesji interaktywnej |
| `cmd` | sesja interaktywna: znak zachęty i kolejne wiersze do końca wejścia albo `exit` |
| `cmd /C skrypt.cmd argumenty` | wykonuje plik wsadowy w tym samym procesie |

Przełączniki przed `/C` albo `/K` to `/S` (cudzysłowy polecenia są zawsze
usuwane), `/Q` (echo wyłączone), `/D` (bez poleceń AutoRun), `/E:ON` i `/E:OFF`
(rozszerzenia poleceń), `/V:ON` i `/V:OFF` (opóźnione rozwijanie z `!`) oraz
`/A`, `/U`, `/F:ON`, `/F:OFF`, `/T:fg`, które są przyjmowane. Po `/C` i `/K`
obowiązuje reguła cudzysłowów `cmd.exe`: cudzysłowy zostają, gdy tekst ma
dokładnie dwa, między nimi nie ma znaków specjalnych, jest odstęp, a tekst w
cudzysłowach jest nazwą pliku wykonywalnego; w przeciwnym razie pierwszy i
ostatni cudzysłów są usuwane. Wiersze poleceń, które piszą npm
(`/d /s /c "..."`), Rust `std::process::Command`, Python `subprocess` z
`shell=True`, MSBuild `Exec` (`/Q /D /C plik.cmd`) i `vcvarsall.bat`, działają
bez zmian.

## Język

Interpreter odtwarza fazy `cmd.exe`: rozwijanie procentów, znaki specjalne
`^ & && || | < > ( )`, opóźnione rozwijanie, zmienne `for`, wyświetlanie
poleceń przy włączonym echo, przekierowania i potoki. Instrukcje to `if` (z
`exist`, `defined`, `errorlevel`, porównaniami i `/i`), `for` we wszystkich
postaciach, `goto`, `call` (etykiety i pliki wsadowe), `exit`, `setlocal` i
`endlocal`, `shift` oraz `set` z `/a` i `/p`.

### for

| Postać | Wartości zmiennej |
|---|---|
| `for %i in (zbiór) do ...` | każdy element; element z `*` albo `?` oznacza pasujące pliki |
| `for /d %i in (zbiór)` | pasujące katalogi |
| `for /r [korzeń] %i in (zbiór)` | każdy element w korzeniu i w każdym katalogu poniżej, jako pełna ścieżka |
| `for /l %i in (start,krok,koniec)` | liczby od `start` do `koniec` co `krok` |
| `for /f ["opcje"] %i in (pliki)` | tokeny wierszy plików |
| `for /f ["opcje"] %i in ("tekst")` | tokeny tekstu |
| `for /f ["opcje"] %i in ('polecenie')` | tokeny wierszy, które wypisuje polecenie |

Opcje `for /f` to `eol=`, `skip=`, `delims=`, `tokens=` i `usebackq`. W pliku
wsadowym zmienną zapisuje się `%%i`. Działają na niej modyfikatory `%~f`,
`%~d`, `%~p`, `%~n`, `%~x`, `%~s`, `%~a`, `%~t`, `%~z` i `%~$PATH:`.

## Polecenia

Polecenia wewnętrzne to `assoc`, `break`, `call`, `cd`, `chdir`, `chcp`,
`cls`, `color`, `copy`, `date`, `del`, `dir`, `echo`, `endlocal`, `erase`,
`exit`, `for`, `ftype`, `goto`, `if`, `md`, `mkdir`, `mklink`, `move`, `path`,
`pause`, `popd`, `prompt`, `pushd`, `rd`, `rem`, `ren`, `rename`, `rmdir`,
`set`, `setlocal`, `shift`, `start`, `time`, `title`, `type`, `ver`, `verify` i
`vol`. Programy `where`, `find`, `findstr`, `sort`, `more`, `timeout`, `choice`
i `clip` są wbudowane i działają bez plików `System32`.

| Polecenie | Przełączniki |
|---|---|
| `dir` | `/A[:atrybuty]`, `/B`, `/S`, `/O[:kolejność]`, `/W`, `/D`, `/L`, `/X`, `/T[:pole]`, `/-C`, `/-N`, `/P`, `/Q`, `/R`; zmienna `DIRCMD` |
| `copy` | `/Y`, `/-Y`; `a+b cel` łączy pliki; zmienna `COPYCMD`; cel `con` oznacza konsolę także wtedy, gdy wyjście jest przekierowane (`copy a.txt con > out.txt` wypisuje plik w konsoli, a do `out.txt` zapisuje tylko liczbę skopiowanych plików) |
| `move` | `/Y`, `/-Y` |
| `del`, `erase` | `/P`, `/F`, `/S`, `/Q`, `/A[:atrybuty]` |
| `md`, `mkdir` | kilka poziomów naraz |
| `rd`, `rmdir` | `/S`, `/Q` |
| `ren`, `rename` | symbole wieloznaczne w nowej nazwie (`ren *.txt *.bak`) |
| `mklink` | `/D`, `/H`, `/J`; przy kilku przełącznikach `/J` ma pierwszeństwo przed `/H`, a `/H` przed `/D`; inny przełącznik daje komunikat `Invalid switch - "x".`; polecenie bez dwóch argumentów wypisuje na standardowe wyjście błędów `The syntax of the command is incorrect.` i swój opis |
| `color` | `color bf`, `color f`, `color`; argument, który nie jest kolorem, wypisuje opis polecenia i nie zmienia `ERRORLEVEL` |
| `cd`, `chdir` | `/D` |

Każde polecenie wewnętrzne i każdy wbudowany program opisuje swoje postacie po
przełączniku `/?` (`dir /?`, `copy /?`, `where /?`); `cd`, `chdir`, `color`,
`echo` i `mklink` wypisują opis w układzie `cmd.exe`.

Polecenie, które nie jest wewnętrzne, jest szukane w bieżącym katalogu i w
`PATH` z rozszerzeniami z `PATHEXT`. Plik wsadowy działa w tym samym procesie;
program dostaje dosłowny wiersz polecenia, standardowe uchwyty i bieżący katalog
interpretera.

## Kosz i cofanie

Zmiany plików przez `del`, `erase`, `copy`, `move`, `ren`, `rename`, `md`,
`mkdir`, `rd`, `rmdir` i `mklink` przechodzą przez warstwę plików i kosz
Nurt, więc `nurt undo` cofa je po zakończeniu pliku wsadowego. Każda zmiana to
jedna operacja kosza. Zmienna `NURT_CMD_TRASH=off` wyłącza kosz dla
procesu. Przekierowania `>` i `>>` oraz zmiany wykonane przez uruchomione
programy nie są zapisywane.

## Kody wyjścia

| Kod | Znaczenie |
|---|---|
| kod z `exit` | `exit [kod]` zakończył interpreter |
| ERRORLEVEL | polecenie albo plik wsadowy zakończył się bez `exit` |
| 9009 | ostatniego polecenia nie znaleziono |
| 255 | wiersz, którego nie da się przetworzyć, zakończył plik wsadowy |

## Zmienne

| Zmienna | Skutek |
|---|---|
| `NURT_CMD_TRASH` | `off` wyłącza kosz zmian plików |
| `NURT_CMD_TRACE` | `1` wypisuje każde wykonane polecenie na standardowe wyjście błędów jako `+<głębokość> <tekst>` |
| `DIRCMD`, `COPYCMD` | domyślne przełączniki `dir` oraz `copy` i `move` |
| `PROMPT`, `PATH`, `PATHEXT` | jak w `cmd.exe` |

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
