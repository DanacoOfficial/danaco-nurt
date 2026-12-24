---
command: renice
group: system
summary: Zmienia priorytet szeregowania uruchomionych zadań lub procesów.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/renice.md -->
<!-- Responsibility:   Documents renice.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# renice

<a id="synopsis"></a>

## Składnia

```text
job|process |> renice [<priority>] [name: value]...
```

<a id="description"></a>

## Opis

Zmienia priorytet szeregowania programów, które już działają: `renice` i
`ionice -p` powłoki, `setpriority` systemów uniksowych oraz
`SetPriorityClass` systemu Windows. `run` ustawia ten sam priorytet przy
uruchamianiu programu, za pomocą parametrów `priority` i `io_priority`.

`priority` to `low`, `normal`, `high` albo wartość `nice` od -20 do 19, tak jak
podaje ją `nice -n`; niższa liczba oznacza wyższy priorytet. W systemach
uniksowych `low` to 10, `normal` to 0, a `high` to -5. Wartość niższa od
bieżącej wymaga uprawnień administratora i bez nich kończy się błędem
`E_PERMISSION`. W systemie Windows wartość wybiera najbliższą klasę
priorytetu: od 15 do 19 to klasa bezczynna, od 1 do 14 poniżej normalnej, 0
normalna, od -1 do -14 powyżej normalnej, a od -15 do -20 wysoka.

`io_priority` to priorytet wejścia i wyjścia dysku: `idle` działa tylko wtedy,
gdy żaden inny program nie używa dysku (`ionice -c 3`), a `low`, `normal` i
`high` to poziomy 7, 4 i 0 klasy najlepszego wysiłku (`ionice -c 2 -n`).
Parametr istnieje tylko w systemie Linux i w innych kończy się błędem
`E_OS_ONLY`.

Zadanie jest zmieniane w całym drzewie procesów przez swojego nadzorcę; rekord
procesu jest zmieniany osobno, po porównaniu czasu uruchomienia z czasem
zapisanym w rekordzie. Polecenie wymaga `priority` lub `io_priority`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `priority` | `enum(low\|normal\|high) \| int` | none | Priorytet szeregowania: low, normal, high albo wartość nice od -20 do 19; wartość niższa od bieżącej wymaga uprawnień. |
| `io_priority` | `enum(idle\|low\|normal\|high)` | none | Priorytet wejścia i wyjścia dysku (ionice); tylko Linux. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `job`, `process` | `effect` |

Wejściem są rekordy `job` lub `process`. Daje jeden rekord `effect` na każdy
rekord wejściowy.

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `run` |
| Skutek | `external` |
| Odwracalność | `irreversible` |
| Implementacja | `builtin` |

<a id="examples"></a>

## Przykłady

Obniżenie priorytetu zadania `j7`, tak jak robi to `renice -n 10`.

```nurt example
jobs "j7" |> renice 10
```

Nadanie procesowi najniższego priorytetu dysku, tak jak robi to `ionice -c 3 -p`.

```nurt example
processes pid: 4132 |> renice io_priority: idle
```

Obniżenie priorytetu wszystkich uruchomionych zadań.

```nurt example
jobs state: running |> renice low
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Nie podano ani `priority`, ani `io_priority`. | Zapisz `renice 10`. |
| `E_INVALID_VALUE` | Wartość nice jest poza zakresem od -20 do 19 albo nazwa jest nieznana. | Użyj low, normal, high albo wartości nice od -20 do 19. |
| `E_PERMISSION` | Konto nie może nadać tego priorytetu. | Uruchom polecenie z uprawnieniami administratora. |
| `E_OS_ONLY` | `io_priority` w systemie innym niż Linux. | Pomiń `io_priority`. |
| `E_JOB_STATE` | Zadanie już się zakończyło albo utraciło nadzorcę. | Odczytaj zadanie za pomocą `jobs "j7"`. |
| `E_NOT_FOUND` | Proces już się zakończył albo jego identyfikator należy teraz do innego procesu. | Wypisz procesy ponownie. |

<a id="related"></a>

## Powiązane

`run`, `session`, `signal`, `jobs`, `processes`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
