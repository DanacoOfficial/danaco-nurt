---
name: parallel-tasks
description: Uruchamianie kilku programów lub zadań jednocześnie, zbieranie ich wyników, ograniczanie ich liczby i czasu oraz anulowanie.
commands: [run, jobs, stop]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/guides/parallel-tasks.md -->
<!-- Responsibility:   Documents parallel-tasks.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# parallel-tasks

W Nurt nie ma `async` ani `await`: zadaniem jest program uruchomiony w tle, a etapy jednego potoku wykonują się po kolei. Współbieżność wyrażają trzy formy, które działają tak samo w każdym systemie: uruchomienie nad rekordami wejściowymi z `batch` i `parallel`, zadania w tle zbierane przez `jobs` oraz pętla `each ... parallel:`. Każda forma ma limit współbieżności, limit czasu i sposób anulowania.

<a id="equivalents"></a>

## Odpowiedniki

Tabela podaje dla każdego zadania programu Node.js, bash lub PowerShell, które wykonuje pracę jednocześnie, formę Nurt wraz z limitem współbieżności, limitem czasu i sposobem anulowania, jakie ta forma ma.

| Zadanie | Node.js | bash | PowerShell | Nurt |
|---|---|---|---|---|
| Uruchom program dla każdego elementu, najwyżej 4 naraz | `Promise.all` z pulą | `xargs -P4 -n8` | `ForEach-Object -Parallel -ThrottleLimit 4` | `find ... \|> run [...] batch: 8 parallel: 4` |
| Uruchom zadania i poczekaj na wszystkie | `await Promise.all(tasks)` | `cmd1 & cmd2 & wait` | `Start-Job; Wait-Job` | `run ... background: true` dla każdego zadania, potem `jobs [...] until: all_finished wait: <czas>` |
| Pierwsze zadanie, które się zakończy | `Promise.race(tasks)` | `wait -n` | `Wait-Job -Any` | `jobs [...] until: any_finished wait: <czas>` |
| Zatrzymanie przy pierwszym niepowodzeniu | `Promise.all` odrzuca | `set -e` z `wait` | `-ErrorAction Stop` | `jobs [...] until: any_failed wait: <czas>`, potem `stop` |
| Limit czasu całej grupy | `AbortSignal.timeout` | `timeout 60 ...` | `Wait-Job -Timeout` | `wait:` w `jobs`, `timeout:` w każdym `run` |
| Anulowanie zadań, które jeszcze działają | `AbortController.abort()` | `kill %1 %2` | `Stop-Job` | `jobs [...] state: running \|> stop` |

<a id="many-programs-over-input-records"></a>

## Wiele programów nad rekordami wejściowymi

`run` po źródle rekordów uruchamia jeden proces na rekord albo jeden na `batch` rekordów i wykonuje `parallel` partii jednocześnie. Wyniki zachowują kolejność partii. Po niepowodzeniu pozostałe partie nadal się wykonują, chyba że `bail: true` wstrzyma uruchamianie kolejnych. Limit czasu dotyczy każdego procesu (`timeout`).

```nurt
find "/srv/app/images" glob: "**/*.png" |> run ["optipng", "-quiet"] batch: 8 parallel: 4 timeout: 5m bail: true
```

<a id="background-jobs-and-their-results"></a>

## Zadania w tle i ich wyniki

Program uruchomiony z `background: true` jest zadaniem z identyfikatorem. `jobs` z listą identyfikatorów zwraca jeden rekord na zadanie w jednym kroku, czeka na nie łącznie do `wait` (najwyżej `run.max_wait`) i kończy oczekiwanie warunkiem `until`.

```nurt
run ["make", "build-api"] cwd: "/srv/app" background: true
```

```nurt
run ["make", "build-web"] cwd: "/srv/app" background: true
```

```nurt
jobs ["j1", "j2"] until: all_finished wait: 10m
```

Rekordy zawierają `state`, `exit_code` i `diagnostics` każdego zadania, więc kolejny etap odczytuje werdykt grupy:

```nurt
jobs ["j1", "j2"] until: all_finished wait: 10m |> select id state
```

<a id="first-result-first-failure-and-cancellation"></a>

## Pierwszy wynik, pierwsze niepowodzenie i anulowanie

`until: any_finished` kończy oczekiwanie, gdy skończy się jedno zadanie, a `until: any_failed`, gdy jedno zadanie skończy się bez powodzenia. Oczekiwanie nie zatrzymuje pozostałych zadań, więc anulowanie jest jawną drugą instrukcją, a jego skutek trafia do raportu jak każde inne `stop`:

```nurt
jobs ["j1", "j2", "j3"] until: any_failed wait: 10m
```

```nurt
jobs ["j1", "j2", "j3"] state: running |> stop grace: 3s
```

Oczekiwanie, które osiągnie limit, nie jest błędem: nagłówek zawiera `timed_out_wait: true`, a rekordy wymieniają zadania, które nadal działają. `stop` wysyła najpierw sygnał `terminate` i kończy drzewo procesów po `grace`.

<a id="loops"></a>

## Pętle

`each <rekordy> as name parallel: <n> atomic: true { ... }` wykonuje iteracje pętli po najwyżej `n` naraz, gdy ich cele są rozłączne, a w przeciwnym razie po kolei; raport podaje, który przypadek zaszedł.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
