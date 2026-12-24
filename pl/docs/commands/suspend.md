---
command: suspend
group: system
summary: Wstrzymuje zadania lub procesy wejściowe do czasu ich wznowienia.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/suspend.md -->
<!-- Responsibility:   Documents suspend.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# suspend

<a id="synopsis"></a>

## Składnia

```text
job|process |> suspend
```

<a id="description"></a>

## Opis

Wstrzymuje całe drzewo procesów każdego zadania wejściowego: `SIGSTOP` do
grupy procesów w systemach Linux i macOS, wstrzymanie wątków obiektu zadania
w systemie Windows. Stan zadania zmienia się na `suspended`. Czas spędzony
we wstrzymaniu nie jest wliczany do limitu czasu zadania i jest zgłaszany w
`suspended_total` rekordu końcowego.

Wstrzymać można tylko uruchomione zadania. Rekordy zadań i procesów obsługuje
ta implementacja.

<a id="parameters"></a>

## Parametry

Polecenie nie ma parametrów.

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `job`, `process` | `effect` |

Wejściem są rekordy `job` lub `process`. Daje jeden rekord `effect` na każdy
rekord wejściowy; jego pole `job` zawiera rekord zadania po zmianie.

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

Wstrzymanie zadania `j7`.

```nurt example
jobs "j7" |> suspend
```

```text expected
suspended  job:j7
```

Wstrzymanie wszystkich uruchomionych zadań.

```nurt example
jobs state: running |> suspend
```

Wstrzymanie zadania `j3` i odczyt jego stanu.

```nurt example
jobs "j3" |> suspend |> select job.state
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_JOB_STATE` | Zadanie nie jest uruchomione, na przykład jest już wstrzymane. | Wznów je: `jobs "j7" \|> resume`. |
| `E_UNKNOWN_JOB` | Żadne zadanie nie ma tego identyfikatora. | Użyj jednego z identyfikatorów w `candidates`. |

<a id="related"></a>

## Powiązane

`resume`, `stop`, `jobs`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
