---
command: test.show
group: verify
summary: Pokazuje wyniki wcześniejszego przebiegu testów.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/test.show.md -->
<!-- Responsibility:   Documents test.show.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# test.show

<a id="synopsis"></a>

## Składnia

```text
test.show [<run_id>] [name: value]...
```

<a id="description"></a>

## Opis

Odczytuje zapisany przebieg i zwraca jego nagłówek `test_run` oraz rekordy
`test_result` pasujące do filtrów. Bez `status` zwracany jest każdy wynik.
`failed` wybiera wyniki ze statusem `failed` i `error`; `skipped` wybiera
wyniki ze statusem `skipped` i `todo`. Odczyt przebiegu zakończonego
porażką nie jest błędem: wynik ma status `OK`, a nagłówek zachowuje liczniki
i status przebiegu.

`test` zachowuje wyniki, których identyfikator lub nazwa zawiera dany tekst,
bez rozróżniania wielkości liter. `failures` ogranicza, ile wyników
zakończonych niepowodzeniem zachowuje komunikat, ślad stosu i wyjście, a
`message_lines` przycina każdy z tych tekstów do tej liczby wierszy.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `run_id` | `text` | najnowszy przebieg | Wcześniejszy przebieg testów. |
| `test` | `text` | brak | Tylko test o tym identyfikatorze lub nazwie. |
| `status` | `enum(failed\|passed\|skipped)` | brak | Tylko testy o tym statusie. |
| `failures` | `int` | `10` | Maksymalna liczba testów zakończonych niepowodzeniem zgłaszanych ze szczegółami. |
| `message_lines` | `int` | `5` | Maksymalna liczba wierszy komunikatu na test zakończony niepowodzeniem. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `test_result` |

Polecenie nie przyjmuje wejścia. Daje nagłówek `test_run` przebiegu i jego
rekordy `test_result` w kolejności przebiegu.

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |

<a id="examples"></a>

## Przykłady

Pokazanie niepowodzeń najnowszego przebiegu, po trzy wiersze komunikatu.

```nurt example
test.show status: failed message_lines: 3
```

Pokazanie wyników jednego przebiegu, którego identyfikator zawiera nazwę.

```nurt example
test.show "run-2" test: "parse"
```

Pokazanie tylko testów zakończonych powodzeniem w najnowszym przebiegu.

```nurt example
test.show status: passed
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_UNKNOWN_RUN` | Przebieg nie istnieje; błąd wylicza znane przebiegi. | Użyj jednego z wymienionych przebiegów lub uruchom `test.run`. |

<a id="related"></a>

## Powiązane

`test.run`, `test.failed`, `test.list`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
