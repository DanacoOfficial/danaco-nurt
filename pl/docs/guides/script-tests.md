---
name: script-tests
description: Pisanie i uruchamianie testów skryptów Nurt poleceniem nurt test: funkcje testowe, asercje, katalog testu, raport i kod wyjścia.
commands: [assert, verify, find, create, write, undo]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/guides/script-tests.md -->
<!-- Responsibility:   Documents script-tests.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# script-tests

`nurt test` uruchamia testy napisane w Nurt, raportuje je i kończy się kodem wyjścia, który może odczytać kompilacja lub hak. Jest odpowiednikiem `node --test`, Pester i bats.

<a id="a-test-file"></a>

## Plik testów

Plik testów jest programem języka o nazwie `NAME.test.nurt`. Testem jest każda funkcja bez parametrów, której nazwa zaczyna się od `test_`; pozostałe funkcje są pomocnicze i wywołują je testy.

```nurt
define test_the_log_is_found() {
    steps {
        create "out" type: directory
        create "out/a.log" type: file
    }
    find "out" glob: "*.log" |> assert count: 1
}

define test_nothing_else_is_found() {
    create "out" type: directory
    find "out" glob: "*.tmp" |> assert count: 0
}
```

Każdy test działa we własnym katalogu testu, więc drugi test tworzy katalog, który przeszukuje: nie widzi plików utworzonych przez pierwszy.

Plik bez funkcji `test_` jest jednym testem: przechodzi, gdy program kończy się bez błędu. Test jest programem pliku z wywołaniem funkcji na końcu, więc instrukcje poza funkcjami wykonują się przed każdym testem i pełnią rolę jego przygotowania. Treść zmieniająca więcej niż jedną rzecz jest blokiem `steps`, jak w każdym innym programie.

<a id="assertions"></a>

## Asercje

Asercjami są etapy języka. `assert` stwierdza jeden warunek dotyczący rekordów przed nim (`count`, `paths`, `exit_code`, `all`, `any`, `empty`, `contains`, `if_match`) i kończy test błędem `E_ASSERT` z dowodem, gdy warunek nie zachodzi. `verify` sprawdza zmianę po jej zastosowaniu. Pierwsza asercja, która nie zachodzi, kończy test niepowodzeniem; raport podaje jej kod i komunikat.

| node:test, bats, Pester | Nurt |
|---|---|
| `assert.strictEqual(files.length, 2)` | `find "out" glob: "*.log" \|> assert count: 2` |
| `run ./tool; [ "$status" -eq 0 ]` | `run ["./tool"] \|> assert exit_code: 0` |
| `$out \| Should -Match 'ok'` | `run ["./tool"] \|> assert contains: "ok"` |

<a id="test-directory-and-undo"></a>

## Katalog testu i cofanie

Każdy test ma katalog testu. Nowy katalog jest opcją wywołania `base` testu, więc ścieżka względna, taka jak `"out/a.log"`, prowadzi do niego, a katalog jest usuwany po zakończeniu testu, niezależnie od wyniku. Sesja kosza testu jest cofana przez `undo session: true`, więc zmiana, którą test wykonał pod ścieżką bezwzględną, także jest cofana, w granicach kosza; skutek, którego nie można cofnąć, jak żądanie zmieniające zdalny system, nie jest. Test, który zapisuje poza katalogiem testu, powinien to mówić w swojej nazwie. Katalog testu nie jest warstwą kopiowania przy zapisie wywołania `run … sandbox: true`: zmiana poza nim trafia do prawdziwych plików.

<a id="running"></a>

## Uruchamianie

```text
nurt test
nurt test tests
nurt test tests/rotate.test.nurt --filter keeps
nurt test --list
nurt test --bail --timeout 30s
nurt test --json
```

Bez ścieżki `nurt test` przeszukuje bieżący katalog. Wynik wypisuje testy, które się nie powiodły, i kończy się licznikami:

```text
FAIL tests/rotate.test.nurt::test_keeps_seven (41 ms)
     E_ASSERT: the assertion count does not hold
tests: 5 passed, 1 failed (6 total, 233 ms)
```

Kod wyjścia to 0, gdy każdy test przeszedł, 1, gdy test się nie powiódł albo nie znaleziono żadnego, oraz 2 dla błędnej opcji. W potoku ciągłej integracji wiersz `nurt test --json` daje dokument z `passed`, `failed`, `total`, `elapsed_ms` i listą `tests`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
