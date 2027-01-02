---
name: running-programs
description: Uruchamianie programów zewnętrznych, oczekiwanie na nie, odczyt ich wyjścia i rejestrowanie ich zmian.
commands: [run, jobs, stop, retry, assert, sleep, project.check]
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/running-programs.md -->
<!-- Responsibility:   Guide: running external programs, waiting for them, reading their output and recording their changes. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="running-programs"></a>

# uruchamianie programów

<a id="starting-a-program"></a>

## Uruchomienie programu

`run` uruchamia program bez powłoki. Pierwszy argument jest listą: program, po którym następują jego argumenty, więc nie obowiązują żadne reguły cytowania powłoki. `cwd` ustawia katalog roboczy, `env` dodaje zmienne, a `inherit_env: none` uruchamia program z pustym środowiskiem. Program, który nie istnieje, kończy się błędem `E_PROGRAM_NOT_FOUND`.

```nurt
run ["go", "test", "./..."] cwd: "/srv/app" |> assert exit_code: 0
```

<a id="waiting-limits-and-background-jobs"></a>

## Oczekiwanie, limity i zadania w tle

Wartością domyślną jest, że `run` czeka na program. `timeout` zatrzymuje program, który działa dłużej, a `idle_timeout` zatrzymuje program, który przez podany czas niczego nie zapisuje. Z `background: true` wywołanie od razu zwraca zadanie, a `jobs` odczytuje później jego stan, wyjście lub wynik. `stop` kończy zadanie, a `retry` uruchamia je ponownie z tym samym katalogiem i środowiskiem.

```nurt
run ["make", "all"] cwd: "/srv/app" background: true
jobs state: running
```

<a id="output"></a>

## Wyjście

`show` wybiera, co zawiera wynik: `stdout`, `stderr`, `both`, `errors`, `summary` lub `none`. `head` i `tail` zachowują pierwsze lub ostatnie wiersze, `filter` zachowuje wiersze pasujące do wzorca, a `dedupe` zwija kolejne identyczne wiersze (`identical`, wartość domyślna); `dedupe: numbers` zwija także wiersze różniące się tylko liczbami i zachowuje pierwszy i ostatni wiersz każdej grupy. Bez `head` i `tail` zachowywane są wszystkie wiersze, a jedynym limitem tekstu jest budżet odpowiedzi (`output.budget_chars`, domyślnie 4000 znaków); rekord przechowuje najwyżej `max_bytes` bajtów wszystkich strumieni razem (domyślnie 1048576, `0` oznacza brak limitu), a wiersz dłuższy niż 4000 znaków jest obcinany. `show: summary` zwraca ostatnie 5 wierszy każdego strumienia i pole `digest`; po niepowodzeniu `cargo` lub `pytest` pole `diagnostics` wymienia pierwsze błędy wraz z plikiem i wierszem, a pierwszy wiersz odpowiedzi, która pomija wiersze, kończy się wskazówką "more: next": `next` zwraca pominięte wiersze z pliku wyjścia bez ponownego uruchamiania programu. Rekord `exec` zawiera `exit_code`, `signal` i `timed_out`.

```nurt
run ["npm", "run", "build"] cwd: "/srv/app" show: errors tail: 40
```

<a id="long-calls-of-an-agent"></a>

## Długie wywołania agenta

`nurt serve` (serwer bibliotek i narzędzia Nurt w Danaco Code CLI) i `nurt mcp` nie trzymają wywołania agenta dłużej niż 3,5 s; na podgląd i anulowane wywołanie czekają do końca. Wywołanie, które do tego czasu się nie skończyło, także `run` z potokiem albo przekierowaniem, blok `steps` czy `verify`, odpowiada od razu statusem `running` i identyfikatorem wywołania (`c1`), a dalej trwa w tle. Zwykły `run` po swoim `wait` (domyślnie 3 s) staje się zadaniem (`j3`) i jest śledzony tak samo. Wynik wywołania albo zadania przychodzi raz z następną odpowiedzią tej samej sesji, przed wynikiem tej odpowiedzi:

```text
finished in the background: c1 · 41.2s · run ["cargo", "test"] cwd: "/srv/app" show: errors
  OK run · exit_code 0 · 41.2s
OK read · matched 1
```

Agent może więc zająć się inną pracą i nie musi odpytywać `jobs`; raport JSON niesie ten sam wynik w `background`. Takie wyniki niesie tylko odpowiedź oddana klientowi, więc wynik wywołania, które samo przeszło w tło, nigdy nie zawiera innego. Wyniki są przechowywane w pamięci serwera: serwer, który się kończy, traci te jeszcze nieoddane.

<a id="exit-codes"></a>

## Kody zakończenia

Program, który kończy się kodem niezerowym w ostatnim albo jedynym wierszu programu, nie jest błędem `run`: kod jest polem wyniku. W wierszu, po którym są następne, zatrzymuje program, chyba że wiersz kończy się `|> assert exit_code: ..` albo późniejszy wiersz czyta `exit_code`. `assert exit_code: 0` zamienia nieoczekiwany kod w `E_ASSERT`, a `E_TIMEOUT` zgłasza program zatrzymany przez swój limit.

<a id="a-chain-of-dependent-tasks"></a>

## Ciąg zadań zależnych

Cel złożony z kroków zależnych (zbuduj, potem przetestuj, potem pierwsza przyczyna błędu) jest jednym poleceniem, które działa w tle i zwraca jeden wynik; kroki po nieudanym kroku nie są wykonywane.

`project.check` jest ciągiem projektu. Formatuje, buduje, sprawdza i testuje w tej kolejności i zatrzymuje się na pierwszym nieudanym kroku (`stop_on: first_failure`, wartość domyślna). Wynikiem jest jeden werdykt `check_run`: wynik każdego kroku, pierwsze diagnostyki nieudanego kroku z plikiem, wierszem i komunikatem, program powtarzający ten krok (`rerun`) oraz w `not_run` kroki, które się nie wykonały, z powodem (`tool_missing`, `no_framework`, `after_failure`). `commands` zastępuje krok poleceniem z wywołania. Gdy kroki nie kończą się w czasie `wait` (domyślnie 120 s), reszta sprawdzenia trwa dalej jako jedno zadanie w tle: serwer MCP ogłasza jego koniec powiadomieniem o zadaniu (`mcp.notify_jobs`), a `jobs "<id>" view: result` zwraca ten sam werdykt.

```nurt
project.check path: "/srv/app" steps: [build, test]
```

<a id="a-chain-of-any-programs"></a>

## Ciąg dowolnych programów

`steps` jest ciągiem dowolnych programów. Wykonuje kroki po kolei i zatrzymuje się na pierwszym kroku, który się nie udał; wcześniejsze zmiany plików są cofane, a błąd wskazuje nieudany krok i niesie polecenie, kod zakończenia, pierwsze błędy zapisane przez znane narzędzie (`diagnostics`) oraz ostatnie wiersze wyjścia. Program z kilku wierszy także zatrzymuje się na pierwszym potoku, który się nie udał, i wymienia potoki, które się nie wykonały.

```nurt
steps {
  run ["cargo", "build"] cwd: "/srv/app" |> assert exit_code: 0
  run ["cargo", "test"] cwd: "/srv/app" |> assert exit_code: 0
}
```

<a id="detecting-changes"></a>

## Wykrywanie zmian

Pliki, które program zmienia, są wykrywane tylko w ścieżkach wskazanych przez `watch`; wartością domyślną jest katalog roboczy programu. `track_changes` wybiera `scan`, `events`, `auto` lub `none`. Zmiana dokonana przez program jest rejestrowana w koszu, a gdy jej poprzedniego stanu nie udało się zachować, jest oznaczana jako nieodwracalna.

```nurt
run ["./build.sh"] cwd: "/srv/app" watch: ["/srv/app/dist"] track_changes: scan
```

<a id="the-processes-that-wrote-the-files"></a>

## Procesy, które zapisały pliki

`watch` obserwuje katalogi: moduł śledzenia zmian porównuje obserwowane katalogi przed programem i po nim. Gdy wywołanie może użyć systemowego mechanizmu do tego, moduł poznaje też proces, który zapisał każdy plik, i pomija zmianę, którą zapisały wyłącznie procesy spoza drzewa procesów programu. Mechanizmem jest fanotify w Linuksie (uprawnienie `CAP_SYS_ADMIN`), ślad zdarzeń dostawców plików i procesów w Windows (uprawnienia administratora) oraz `fs_usage` w macOS (root). Zapis procesu, którego nie da się rozpoznać, pozostaje przypisany programowi. Bez uprawnień żaden proces nie jest przypisywany: plik, który inny proces zmienia w obserwowanym katalogu w czasie działania programu, na przykład kompilacja uruchomiona gdzie indziej, jest zgłaszany jako zmiana tego uruchomienia, a uwaga `detection_scope` to mówi. Pomijana i liczona w `other_sessions` jest tylko zmiana, którą kosz zapisał w operacji zatwierdzonej w czasie działania programu, innej sesji albo innego wywołania tej samej sesji.

<a id="directories-shared-with-other-processes"></a>

## Katalogi wspólne z innymi procesami

W katalogu tymczasowym systemu i w katalogu, do którego może pisać każde konto, zmiana, której nic nie przypisuje programowi, nie trafia na listę ani do dziennika. Gdy system nie podaje procesu, który zapisał plik (patrz sekcja wyżej), automatyczne wykrywanie w ogóle nie przegląda takiego katalogu, bo wyniku nie dałoby się użyć; ścieżki podane w `watch` albo w poleceniu nadal są śledzone. Aby zmiany programu były zapisane, wskaż mu w `cwd` jego własny katalog. Gdy obserwowany katalog jest współdzielony (katalog tymczasowy systemu albo katalog, w którym zmieniały pliki inne sesje), raport zawiera `changes_scope: shared` i uwagę `detection_scope`; zawęź `watch` do katalogu, który program zmienia.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
