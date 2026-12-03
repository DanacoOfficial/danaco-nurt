---
title: Programy Node.js
order: 13
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/node.md -->
<!-- Responsibility:   Documents Node.js programs. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.6, 2026-12-03 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Programy Node.js {#nodejs-programs}

Osobowość `node` programu wykonywalnego uruchamia JavaScript z interfejsem API
Node.js na wbudowanym silniku (QuickJS-ng), bez zainstalowanego `node`.
Osobowość jest wybierana przez nazwę, pod którą uruchomiono program (`node` lub
`nodejs`), przez zmienną środowiska `NURT_PERSONALITY=node` albo przez
podpolecenie `nurt node`.

Strona opisuje rdzeń osobowości: uruchamianie programu, zgłaszaną wersję, kody
wyjścia i działanie pętli zdarzeń. Ładowarki modułów, biblioteka modułów Node
oraz opcje wiersza poleceń spoza poniższej listy są dodawane kolejnymi
zmianami.

## Uruchamianie programu {#running-a-program}

| Postać | Skutek |
|---|---|
| `node plik.js [argumenty]` | Wykonuje plik jako skrypt. `process.argv` zawiera program, bezwzględną ścieżkę pliku i argumenty |
| `node -e "kod"` | Wykonuje kod; `process.argv` zawiera program i argumenty |
| `node -p "wyrażenie"` | Wykonuje kod i wypisuje wartość ostatniego wyrażenia |
| `node -` | Czyta kod ze standardowego wejścia |
| `node -c plik.js` | Sprawdza składnię pliku i kończy z kodem 0 albo 1 |
| `node -v`, `node --version` | Wypisuje wersję |
| `node -h`, `node --help` | Wypisuje opcje |

Pierwszy wiersz zaczynający się od `#!` jest pomijany. Kod z `-e`, `-p` i ze
standardowego wejścia jest CommonJS, o ile nie podano `--input-type=module`.

## Opcje {#options}

| Opcja | Wartość | Domyślnie | Skutek |
|---|---|---|---|
| `--stack-size=n` | KiB | 984 | Limit stosu skryptu |
| `--max-old-space-size=n` | MiB | 2048 | Limit pamięci silnika |
| `--unhandled-rejections=tryb` | `throw`, `strict`, `warn`, `none`, `warn-with-error-code` | `throw` | Obsługa obietnicy odrzuconej bez obsługi |
| `--env-file=plik` | ścieżka | brak | Ustawia zmienne z pliku, których środowisko nie definiuje; można powtarzać |
| `--input-type=typ` | `commonjs`, `module` | `commonjs` | Typ kodu z `-e` i ze standardowego wejścia |
| `--no-warnings`, `--no-deprecation`, `--trace-warnings`, `--trace-deprecation`, `--throw-deprecation` | brak | wyłączone | Sterowanie ostrzeżeniami procesu |
| `--title=tekst` | tekst | `node` | Początkowa wartość `process.title` |

Opcja, której Node nie definiuje, kończy program komunikatem
`node: bad option: --nazwa` i kodem wyjścia 9. Opcja wymagająca wartości, której
nie podano, również kończy program kodem 9.

## Wersja {#version}

`process.version` ma wartość `v26.14.0`, czyli najnowszej linii wydań ze
wsparciem długoterminowym w chwili wydania. `process.versions` zawiera `node`,
`nurt`, `quickjs`, `modules` i `uv`. `process.platform` to `linux`, `darwin`
albo `win32`, a `process.arch` to `x64` albo `arm64`. `process.release.name` to
`node`.

## Kody wyjścia {#exit-codes}

| Kod | Przyczyna |
|---|---|
| 0 | Program zakończył się normalnie, a `process.exitCode` nie jest ustawione |
| 1 | Nieprzechwycony wyjątek albo obietnica odrzucona bez obsługi w trybie `throw` |
| 7 | Nasłuchiwacz `uncaughtException` zgłosił wyjątek |
| 9 | Nieprawidłowa opcja albo wartość opcji |
| `n` | `process.exit(n)` albo `process.exitCode = n`, gdy program kończy się samoczynnie |

Kod wyjścia jest ograniczany do ośmiu bitów w systemach Linux i macOS.

## Pętla zdarzeń {#event-loop}

Program działa w jednym wątku z pętlą zdarzeń. W każdej iteracji praca jest
wykonywana w tej kolejności:

1. Liczniki czasu (`setTimeout`, `setInterval`), których czas nadszedł.
2. Oczekujące wywołania operacji, które zakończyły się synchronicznie.
3. Uchwyty bezczynności i przygotowania.
4. Odpytywanie: gotowość wejścia i wyjścia, ukończona praca puli wątków, zadania
   z innych wątków i sygnały. Odpytywanie czeka nie dłużej niż do następnego
   licznika czasu.
5. Sprawdzanie: wywołania `setImmediate`.
6. Wywołania zamknięcia.

Po każdym wywołaniu i przed następnym działa kolejka `process.nextTick`, potem
mikrozadania obietnic, a na końcu kontrola odrzuceń. Wywołanie tick działa więc
przed reakcją obietnicy zakolejkowaną w tym samym czasie.

Pętla kończy się, gdy nie pozostaje żaden uchwyt z referencją ani żadne
oczekujące żądanie. `timer.unref()` i `immediate.unref()` usuwają licznik czasu
albo wywołanie natychmiastowe z tego rachunku, a `ref()` przywraca je. Pula
wątków ma 4 wątki; zmienna środowiska `UV_THREADPOOL_SIZE` ustawia inną liczbę
od 1 do 1024.

Gdy pętla się kończy, `process` emituje `beforeExit`. Nasłuchiwacz, który
rozpoczyna nową pracę, na przykład licznik czasu, utrzymuje program przy życiu,
a zdarzenie powtarza się po zakończeniu tej pracy. Gdy nic nie zostaje,
`process` emituje `exit`, a program kończy się wartością `process.exitCode`
albo 0. `process.exit(n)` emituje `exit` jeden raz i natychmiast kończy program;
pętla nie działa już dalej.

### Nieprzechwycone wyjątki i odrzucone obietnice {#uncaught-exceptions-and-rejected-promises}

Wyjątek, którego nie przechwycił żaden kod, uruchamia nasłuchiwacze
`uncaughtException`. Bez nasłuchiwacza program wypisuje stos błędu na
standardowe wyjście błędów, emituje `exit` z kodem 1 i kończy się kodem 1.

Obietnica odrzucona bez obsługi, która nadal jej nie ma po wykonaniu
mikrozadań, emituje `unhandledRejection`. Bez nasłuchiwacza tryb `throw`
zgłasza powód jako nieprzechwycony wyjątek. W trybie `strict` powód jest
zgłaszany także wtedy, gdy nasłuchiwacz istnieje. W trybie `warn` wypisywane
jest ostrzeżenie, w `warn-with-error-code` kod wyjścia dodatkowo staje się 1,
a w `none` odrzucenie jest pomijane.

### Sygnały {#signals}

`process.on('SIGINT', procedura)` oraz to samo wywołanie dla `SIGTERM`,
`SIGHUP` i pozostałych sygnałów systemu instaluje procedurę wykonywaną w pętli.
Zainstalowana procedura nie utrzymuje programu przy życiu. W systemie Windows
można obserwować tylko `SIGINT`.

## Ograniczenia tego wydania {#limits-of-this-release}

Ładowarki modułów (`require`, `import`), moduły biblioteki Node oraz opcje `-r`
i `--import` nie należą do rdzenia; program, który ich potrzebuje, kończy się
komunikatem o błędzie. Tryb interaktywny nie jest jeszcze dostępny.
