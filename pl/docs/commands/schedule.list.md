---
command: schedule.list
group: schedule
summary: Wyświetla harmonogramy wraz z ich następnym uruchomieniem i stanem.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/schedule.list.md -->
<!-- Responsibility:   Documents schedule.list.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# schedule.list

<a id="synopsis"></a>

## Składnia

```text
schedule.list [<id>] [name: value]...
```

<a id="description"></a>

## Opis

`schedule.list` zwraca jeden rekord `schedule` dla każdego harmonogramu, uporządkowany według identyfikatora. Bez parametrów wyświetla każdy harmonogram konta; `state` zachowuje harmonogramy w jednym stanie, a `id` zwraca jeden harmonogram.

Stanem harmonogramu jest `paused`, gdy jest wstrzymany, `completed` po `max_runs` uruchomieniach rozpoczętych w terminach uruchomienia, `expired` po upływie jego czasu wygaśnięcia lub po pominiętym pojedynczym czasie, a w pozostałych przypadkach `active`. `active` ma wartość `true` tylko dla aktywnego harmonogramu, gdy działa usługa w tle; w przeciwnym razie `reason` podaje przyczynę: `service_not_running`, `paused`, `completed` lub `expired`.

`next_run`, `last_run`, `runs` (uruchomienia rozpoczęte w terminach uruchomienia) i `last_result` pochodzą ze stanu uruchomień przechowywanego przez usługę w tle. Harmonogram, którego usługa jeszcze nie widziała, pokazuje następny termin uruchomienia obliczony z jego wyzwalacza. Czasy są chwilami; postać tekstowa pokazuje je z przesunięciem strefy czasowej harmonogramu.

Polecenie odczytuje magazyn harmonogramów i niczego nie zmienia.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `id` | `text` | none | Harmonogram do pokazania wraz z jego ostatnimi pięcioma uruchomieniami, wskazany identyfikatorem albo etykietą. |
| `state` | `enum(all\|active\|paused\|completed\|expired)` | `all` | Tylko harmonogramy w tym stanie. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| default | `none` | `schedule` |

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

Wyświetlenie wszystkich harmonogramów:

```nurt example
schedule.list
```

Wyświetlenie wstrzymanych harmonogramów:

```nurt example
schedule.list state: paused
```

Pokazanie jednego harmonogramu:

```nurt example
schedule.list "s3"
```

Wyświetlenie etykiet i następnych terminów uruchomienia aktywnych harmonogramów, które nie działają:

```nurt example
schedule.list state: active |> filter not active |> select label next_run reason
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_NOT_FOUND` | Żaden harmonogram nie ma identyfikatora `id`. `actual` wyświetla identyfikator. | Wyświetl harmonogramy poleceniem `schedule.list` i użyj jednego z ich identyfikatorów. |
| `E_INVALID_VALUE` | `id` nie jest identyfikatorem harmonogramu lub `state` jest nieznany. | Podaj identyfikator taki jak `s3` i jeden z wymienionych stanów. |
| `E_FORMAT` | `<state>/schedules/state.json` jest uszkodzony. | Uruchom ponownie usługę w tle; zapisze plik na nowo. |
| `E_IO` | Magazynu harmonogramów nie można odczytać. | Sprawdź uprawnienia katalogu stanu. |

<a id="related"></a>

## Powiązane

`schedule.history` wyświetla minione uruchomienia harmonogramów; `schedule.create`, `schedule.pause`, `schedule.resume` i `schedule.remove` je zmieniają.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
