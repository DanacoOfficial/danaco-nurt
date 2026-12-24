---
command: schedule.remove
group: schedule
summary: Usuwa harmonogramy.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/schedule.remove.md -->
<!-- Responsibility:   Documents schedule.remove.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# schedule.remove

<a id="synopsis"></a>

## Składnia

```text
schedule.remove <id>... [name: value]...
```

<a id="description"></a>

## Opis

`schedule.remove` usuwa definicje wybranych harmonogramów w jednej operacji kosza i zwraca jeden rekord `effect` dla każdego harmonogramu. Harmonogramy wybiera `id` albo `all: true`; każdy identyfikator musi istnieć.

Usunięcie harmonogramu zatrzymuje jego trwające uruchomienia: programy akcji otrzymują `terminate`, a po `run.kill_grace` sygnał `kill`. Uruchomienie oczekujące w kolejce `overlap: queue` jest odrzucane. Zatrzymane uruchomienia są wyświetlane w `after.stopped_jobs` rekordu skutku, a skutek jest oznaczany jako nieodwracalny przez `process_stopped`, ponieważ zatrzymanego programu nie można wznowić.

Historia uruchomień usuniętego harmonogramu pozostaje w stanie uruchomień i nadal jest widoczna w `schedule.history`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `id` | `list<text>` | none | Harmonogramy do usunięcia. |
| `all` | `bool` | `false` | Usuwa wszystkie harmonogramy. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| default | `none` | `effect` |

Rekord skutku ma `kind: schedule.remove`, `target: schedule:<id>`, `action: remove`, `before` ze stanem sprzed usunięcia i `after` ze `state: removed` oraz, gdy uruchomienia zostały zatrzymane, `stopped_jobs`.

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `local` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |

Po cofnięciu (`undo`) przywrócony harmonogram liczy swój następny termin uruchomienia od chwili przywrócenia, więc terminy uruchomienia, które upłynęły w czasie usunięcia, nie są nadrabiane.

<a id="examples"></a>

## Przykłady

Usunięcie jednego harmonogramu:

```nurt example
schedule.remove "s1"
```

Usunięcie dwóch harmonogramów w jednej operacji:

```nurt example
schedule.remove ["s1", "s2"]
```

Usunięcie każdego harmonogramu:

```nurt example
schedule.remove all: true
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Nie podano ani `id`, ani `all: true`. | Podaj identyfikatory lub `all: true`. |
| `E_PARAM_CONFLICT` | `id` i `all: true` podano razem. | Zachowaj jedno z nich. |
| `E_NOT_FOUND` | Niektóre identyfikatory nie istnieją; `actual` je wyświetla. Nic nie zostało usunięte. | Popraw identyfikatory; `schedule.list` pokazuje istniejące. |
| `E_INVALID_VALUE` | Identyfikator zawiera znaki inne niż litery, cyfry, `-` i `_`. | Podaj identyfikatory takie jak `s3`. |
| `E_IO` | Magazynu harmonogramów nie można zapisać. | Sprawdź uprawnienia katalogu stanu. |

<a id="related"></a>

## Powiązane

`schedule.pause` wstrzymuje harmonogram bez jego usuwania. `schedule.list` pokazuje harmonogramy, a `schedule.history` ich minione uruchomienia.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
