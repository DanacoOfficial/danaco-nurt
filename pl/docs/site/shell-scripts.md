---
title: Skrypty powłoki
order: 16
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/site/shell-scripts.md -->
<!-- Responsibility:   Documents the measure of shell scripts that run unchanged through nurt bash and nurt sh, its method, its result and the known differences. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-31 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Skrypty powłoki

`nurt bash skrypt.sh` i `nurt sh skrypt.sh` uruchamiają skrypt powłoki tak, jak uruchamiają go bash i dash: z tym samym kodem wyjścia, tym samym standardowym wyjściem i standardowym wyjściem błędów oraz tymi samymi plikami. Główną miarą tej zgodności jest odsetek prawdziwych skryptów, które działają **bez zmian**.

## Wynik

Pomiar z 30 grudnia 2026 r. w systemie Debian 13 (x86-64), z bash 5.2 i dash 0.5.12 jako wzorcem. Skrypt działa bez zmian tylko wtedy, gdy kod wyjścia, oba wyjścia i pliki są takie same.

| Powłoka | Skrypty działające we wzorcu | Działają bez zmian w Nurcie | Udział |
|---|---|---|---|
| bash | 90 | 89 | 98,9% |
| sh | 13 | 13 | 100% |
| razem | 103 | 102 | 99,0% |

Zestaw ma 379 skryptów. 36 jest wyłączonych, bo ich wynik we wzorcu zmienia się między przebiegami. Kolejne 240 kończy się błędem także we wzorcu, ponieważ na maszynie testowej brakuje programu, pliku albo argumentu; 235 z nich kończy się w Nurcie tym samym błędem. Nie wchodzą do udziału.

## Metoda

Zbiorem jest manifest `tests/compat/shell/manifest.tsv`: skrypty z `tests/corpus/scripts` (skrypty tego repozytorium, skrypty instalacyjne powszechnie używanych narzędzi i skrypty rozwiązań Terminal-Bench) oraz skrypty publiczne, które narzędzie pobiera po rewizji i sumie SHA-256 (`fetch.lock.tsv`) i nie przechowuje w repozytorium. Każdy wiersz podaje źródło, rewizję, licencję i sposób uruchomienia: argumenty, dialekty, a dla biblioteki wczytywanej poleceniem `source` krótki skrypt, który ją wczytuje.

Dla każdego skryptu i dialektu `tests/compat/shell/compat.py` uruchamia skrypt na maszynie Linux:

1. w nowym katalogu, ze stałym, czystym środowiskiem, bez sieci i z limitem czasu, dwa razy w prawdziwej powłoce (`bash` 5.2, `dash` 0.5.12) i raz w `nurt bash` albo `nurt sh`;
2. oba przebiegi prawdziwej powłoki muszą się zgadzać; skrypt, który przekracza limit czasu, kończy się sygnałem, nie daje się sparsować albo daje dwa różne wyniki, jest **wyłączony** z mianownika, a wynik wymienia go z powodem;
3. kod wyjścia, standardowe wyjście, standardowe wyjście błędów (katalog uruchomienia, czasy i czasy trwania zastąpione znacznikami) i drzewo plików (typ, uprawnienia, rozmiar i skrót treści każdego pliku) przebiegu Nurt muszą być równe tym z prawdziwej powłoki.

Odsetek to skrypty uruchomione bez zmian podzielone przez skrypty, które działają w prawdziwej powłoce (kod wyjścia 0). Odsetek szeroki liczy także skrypty, które w prawdziwej powłoce kończą się błędem i w Nurt kończą się tak samo.

Jedno polecenie powtarza całość: `tests/compat/shell/run.sh`.

## Cofanie

Plik skryptu albo wiersz `-c` uruchomiony przez `nurt bash` albo `nurt sh`, a także przez dowiązania `bash` i `sh` tworzone przy instalacji, jest domyślnie jedną operacją dziennika, a jedno `nurt undo` przywraca pliki, które zmienił. Powłoka działa w procesie, który uruchomił wywołujący, z jego terminalem, grupą procesów, sygnałami i kodem wyjścia, więc `test -t 1`, kolory, pytania o hasło, szerokość okna i `Ctrl-C` w `trap` zachowują się tak jak bez dziennika. Wpis prowadzi proces rejestrujący: interpreter pyta go przed każdym przekierowaniem otwierającym plik, przed każdym programem, który może pisać, i przed każdym `fork`, a idzie dalej dopiero wtedy, gdy rejestrujący zachował to, czego wymaga krok.

Katalog roboczy i katalogi zmiennej `NURT_SHELL_WATCH` są skanowane raz, przed pierwszym programem, który może pisać; skrypt, który uruchamia tylko programy niemogące pisać (`echo`, `cat`, `grep`, `wc` i podobne), niczego nie skanuje i nie uruchamia procesu rejestrującego. Plik, który skrypt nazywa poza skanowanymi katalogami albo pod nazwą `.git`, `node_modules`, `target`, `build`, `dist`, `.venv` lub `__pycache__`, przez przekierowanie, `rm`, `mv`, `cp`, `sed -i`, `touch`, `mkdir`, `chmod`, `tee` albo `dd of=`, jest zachowywany w chwili zmiany. Przed poleceniem `git`, które może pisać, i przed `fork` wewnątrz repozytorium zachowywany jest także stan repozytorium: gałęzie i tagi, wybrany commit, indeks (przed poleceniem `git`), ustawienia, schowki i operacja w toku. Jedno `undo` cofa wtedy `git reset --hard`, `git commit` albo `git checkout` razem z plikami; commit zdjęty w ten sposób z gałęzi pozostaje w repozytorium i w `git reflog`. Katalog z ponad 200 000 wpisów albo skan dłuższy niż 3 s zawęża zapis do takich nazwanych plików, a jeden wiersz na standardowym wyjściu błędów o tym mówi. Po zakończeniu skryptu zapis czeka do `NURT_SHELL_SETTLE_MS` (domyślnie 2000 ms) na programy, które skrypt zostawił w tle. `NURT_SHELL_TRASH=off` albo klucz `run.shell_undo = false` uruchamia powłokę bez dziennika. Pomiar cofania to `tests/compat/shell/undo_measure.py`; jego wynik podaje opis pull requestu.

## Szybkość

Start skryptu trwa 9 ms w Nurcie i 5 ms w bash (4 ms w dash). Dla 102 skryptów działających bez zmian mediana czasu wynosi 1,03 czasu wzorca, średnia geometryczna 1,20, a żaden skrypt nie jest ponad trzy razy wolniejszy.

## Znane różnice

| Obszar | Różnica |
|---|---|
| Wersja | `--version` i `BASH_VERSION` podają wersję basha, za którą idzie interpreter (5.3); wzorzec pomiaru to bash 5.2. Skrypt, który wypisuje wersję, różni się. |
| Środowisko | Skrypt zapisywany w dzienniku widzi środowisko wywołującego. Programy, które uruchamia, dostają ponadto `NURT_RUN_WATCH` z zapisywanymi katalogami. |
| Procesy | Zapisywana powłoka jest procesem, który uruchomił wywołujący: `$$` to jej numer procesu, a `$PPID` numer wywołującego. Skrypt, który zapisuje pliki, ma jeden proces więcej, `nurt shell-recorder-serve`, we własnej grupie, do zamknięcia wpisu. |
| Cofanie | Domyślnie włączone. Zmiany programu pod nazwą pomijaną przez skan albo poza skanowanymi katalogami są przywracane tylko wtedy, gdy skrypt sam nazywa plik (przekierowanie, `rm`, `mv`, `cp`, `sed -i` i podobne); zmiany innych programów tam nie. Katalog z ponad 200 000 wpisów albo skan dłuższy niż 3 s zawęża zapis do plików, które skrypt nazywa. Powłoka interaktywna (`-i`, `-s` albo bez skryptu), `--version` i `--help` działają bez dziennika, podobnie jak powłoka systemu: gdy samo `/bin/sh` albo `/bin/bash` to `nurt`, skrypt uruchomiony inaczej niż przez `nurt` jest zapisywany tylko przy `NURT_SHELL_TRASH=on`. |
| Komunikaty `sh` | Komunikaty interpretera w dialekcie `sh` odpowiadają dash w przypadkach z pliku `tools/shcompat/cases/dasherrors.cases`; pozostałe komunikaty mają brzmienie basha. |
| Numery wierszy | Polecenie wewnątrz `$( )` jest zgłaszane w swoim wierszu; bash podaje wiersz polecenia, które zawiera podstawienie. `declare -f` wypisuje przekierowanie podstawienia polecenia przed słowami polecenia. |
| Sieć | Pomiar uruchamia skrypty bez sieci. Skrypt, który pobiera pliki, rozwiązuje nazwy albo czeka na serwer, jest mierzony przez swoją porażkę, która musi być taka sama. |
| Czas | Skrypt, który zapisuje czas, numer procesu albo losową nazwę, różni się między dwoma przebiegami prawdziwej powłoki i jest wyłączony z mianownika. |

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
