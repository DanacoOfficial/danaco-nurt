---
name: running-programs
description: Uruchamianie programów zewnętrznych, oczekiwanie na nie, odczyt ich wyjścia i rejestrowanie ich zmian.
commands: [run, jobs, stop, retry, assert, sleep, project.check]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/running-programs.md -->
<!-- Responsibility:   Guide: running external programs, waiting for them, reading their output and recording their changes. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.12, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# uruchamianie programów {#running-programs}

## Uruchomienie programu {#starting-a-program}

`run` uruchamia program bez powłoki. Pierwszy argument jest listą: program, po którym następują jego argumenty, więc nie obowiązują żadne reguły cytowania powłoki. `cwd` ustawia katalog roboczy, `env` dodaje zmienne, a `inherit_env: none` uruchamia program z pustym środowiskiem. Program, który nie istnieje, kończy się błędem `E_PROGRAM_NOT_FOUND`.

```nurt
run ["go", "test", "./..."] cwd: "/srv/app" |> assert exit_code: 0
```

## Oczekiwanie, limity i zadania w tle {#waiting-limits-and-background-jobs}

Wartością domyślną jest, że `run` czeka na program. `timeout` zatrzymuje program, który działa dłużej, a `idle_timeout` zatrzymuje program, który przez podany czas niczego nie zapisuje. Z `background: true` wywołanie od razu zwraca zadanie, a `jobs` odczytuje później jego stan, wyjście lub wynik. `stop` kończy zadanie, a `retry` uruchamia je ponownie z tym samym katalogiem i środowiskiem.

```nurt
run ["make", "all"] cwd: "/srv/app" background: true
jobs state: running
```

## Wyjście {#output}

`show` wybiera, co zawiera wynik: `stdout`, `stderr`, `both`, `errors`, `summary` lub `none`. `head` i `tail` zachowują pierwsze lub ostatnie wiersze, `filter` zachowuje wiersze pasujące do wzorca, a `dedupe` zwija kolejne identyczne wiersze (`identical`, wartość domyślna); `dedupe: numbers` zwija także wiersze różniące się tylko liczbami i zachowuje pierwszy i ostatni wiersz każdej grupy. Tekst wszystkich strumieni razem nigdy nie przekracza `max_bytes` (domyślnie 4096, `0` oznacza brak limitu), a wiersz dłuższy niż 400 znaków jest obcinany. Po kodzie zakończenia 0 wynik zawiera ostatnie 5 wierszy i pole `digest`; po niepowodzeniu `cargo` lub `pytest` pole `diagnostics` wymienia pierwsze błędy wraz z plikiem i wierszem, a pierwszy wiersz odpowiedzi, która pomija wiersze, kończy się wskazówką "more: next": `next` zwraca pominięte wiersze z pliku wyjścia bez ponownego uruchamiania programu. Rekord `exec` zawiera `exit_code`, `signal` i `timed_out`.

```nurt
run ["npm", "run", "build"] cwd: "/srv/app" show: errors tail: 40
```

## Długie wywołania agenta {#long-calls-of-an-agent}

`nurt serve` (serwer bibliotek i narzędzia Nurt w Danaco Code CLI) i `nurt mcp` nie trzymają wywołania agenta dłużej niż 3,5 s; na podgląd i anulowane wywołanie czekają do końca. Wywołanie, które do tego czasu się nie skończyło, także `run` z potokiem albo przekierowaniem, blok `steps` czy `verify`, odpowiada od razu statusem `running` i identyfikatorem wywołania (`c1`), a dalej trwa w tle. Zwykły `run` po swoim `wait` (domyślnie 3 s) staje się zadaniem (`j3`) i jest śledzony tak samo. Wynik wywołania albo zadania przychodzi raz z następną odpowiedzią tej samej sesji, przed wynikiem tej odpowiedzi:

```text
finished in the background: c1 · 41.2s · run ["cargo", "test"] cwd: "/srv/app" show: errors
  OK run · exit_code 0 · 41.2s
OK read · matched 1 · shown 1
```

Agent może więc zająć się inną pracą i nie musi odpytywać `jobs`; raport JSON niesie ten sam wynik w `background`. Takie wyniki niesie tylko odpowiedź oddana klientowi, więc wynik wywołania, które samo przeszło w tło, nigdy nie zawiera innego. Wyniki są przechowywane w pamięci serwera: serwer, który się kończy, traci te jeszcze nieoddane.

## Kody zakończenia {#exit-codes}

Program, który kończy się kodem niezerowym, nie jest błędem `run`: kod jest polem wyniku. `assert exit_code: 0` zamienia nieoczekiwany kod w `E_ASSERT`, a `E_TIMEOUT` zgłasza program zatrzymany przez swój limit.

## Ciąg zadań zależnych {#a-chain-of-dependent-tasks}

Cel złożony z kroków zależnych (zbuduj, potem przetestuj, potem pierwsza przyczyna błędu) jest jednym poleceniem, które działa w tle i zwraca jeden wynik; kroki po nieudanym kroku nie są wykonywane.

`project.check` jest ciągiem projektu. Formatuje, buduje, sprawdza i testuje w tej kolejności i zatrzymuje się na pierwszym nieudanym kroku (`stop_on: first_failure`, wartość domyślna). Wynikiem jest jeden werdykt `check_run`: wynik każdego kroku, pierwsze diagnostyki nieudanego kroku z plikiem, wierszem i komunikatem, program powtarzający ten krok (`rerun`) oraz w `not_run` kroki, które się nie wykonały, z powodem (`tool_missing`, `no_framework`, `after_failure`). `commands` zastępuje krok poleceniem z wywołania. Gdy kroki nie kończą się w czasie `wait` (domyślnie 120 s), reszta sprawdzenia trwa dalej jako jedno zadanie w tle: serwer MCP ogłasza jego koniec powiadomieniem o zadaniu (`mcp.notify_jobs`), a `jobs "<id>" view: result` zwraca ten sam werdykt.

```nurt
project.check path: "/srv/app" steps: [build, test]
```

## Ciąg dowolnych programów {#a-chain-of-any-programs}

`steps` jest ciągiem dowolnych programów. Wykonuje kroki po kolei i zatrzymuje się na pierwszym kroku, który się nie udał; wcześniejsze zmiany plików są cofane, a błąd wskazuje nieudany krok i niesie polecenie, kod zakończenia, pierwsze błędy zapisane przez znane narzędzie (`diagnostics`) oraz ostatnie wiersze wyjścia. Skrypt (`script: true`) także zatrzymuje się na pierwszym potoku, który się nie udał, i wymienia potoki, które się nie wykonały.

```nurt
steps {
  run ["cargo", "build"] cwd: "/srv/app" |> assert exit_code: 0
  run ["cargo", "test"] cwd: "/srv/app" |> assert exit_code: 0
}
```

## Wykrywanie zmian {#detecting-changes}

Pliki, które program zmienia, są wykrywane tylko w ścieżkach wskazanych przez `watch`; wartością domyślną jest katalog roboczy programu. `track_changes` wybiera `scan`, `events`, `auto` lub `none`. Zmiana dokonana przez program jest rejestrowana w koszu, a gdy jej poprzedniego stanu nie udało się zachować, jest oznaczana jako nieodwracalna.

```nurt
run ["./build.sh"] cwd: "/srv/app" watch: ["/srv/app/dist"] track_changes: scan
```

## Procesy, które zapisały pliki {#the-processes-that-wrote-the-files}

`watch` obserwuje katalogi: moduł śledzenia zmian porównuje obserwowane katalogi przed programem i po nim. Gdy wywołanie może użyć systemowego mechanizmu do tego, moduł poznaje też proces, który zapisał każdy plik, i pomija zmianę, którą zapisały wyłącznie procesy spoza drzewa procesów programu. Mechanizmem jest fanotify w Linuksie (uprawnienie `CAP_SYS_ADMIN`), ślad zdarzeń dostawców plików i procesów w Windows (uprawnienia administratora) oraz `fs_usage` w macOS (root). Zapis procesu, którego nie da się rozpoznać, pozostaje przypisany programowi. Bez uprawnień żaden proces nie jest przypisywany: plik, który inny proces zmienia w obserwowanym katalogu w czasie działania programu, na przykład kompilacja uruchomiona gdzie indziej, jest zgłaszany jako zmiana tego uruchomienia, a uwaga `detection_scope` to mówi. Pomijana i liczona w `other_sessions` jest tylko zmiana, którą kosz zapisał w operacji innej sesji, zatwierdzonej w czasie działania programu. Gdy obserwowany katalog jest współdzielony (katalog tymczasowy systemu albo katalog, w którym zmieniały pliki inne sesje), raport zawiera `changes_scope: shared` i uwagę `detection_scope`; zawęź `watch` do katalogu, który program zmienia.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
