---
command: disown
group: system
summary: Odłącza zadania od ich sesji, tak aby każda sesja je wypisywała.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/disown.md -->
<!-- Responsibility:   Documents disown.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# disown

<a id="synopsis"></a>

## Składnia

```text
job |> disown
```

<a id="description"></a>

## Opis

Odłącza każde zadanie wejściowe od sesji, która je uruchomiła: `disown`
powłoki. Zadanie należy do sesji wywołania, które je uruchomiło, a `jobs`
wypisuje zadania własnej sesji. Odłączone zadanie nie należy do żadnej
konkretnej sesji: każda sesja je wypisuje, czeka na nie i nim steruje, a sesja,
która je uruchomiła, może się zakończyć bez pozostawiania zadania, którego nikt
nie potrafi znaleźć.

Zadanie, które trwa w tle, jest nadzorowane przez własny proces, odłączonego
nadzorcę, który przeżywa wiersz poleceń, konsolę i sesję.
To jest odpowiednik `nohup`: przebieg uruchomiony z `background: true` albo
taki, który przekroczył swoje `wait`, przeżywa koniec sesji bez żadnego
dalszego kroku, a `disown` zmienia tylko to, kto może go widzieć. Przebieg
nadzorowany przez wątki serwera (`nurt serve`, `nurt mcp`) trwa tak długo, jak
ten serwer.

Uruchomione zadanie zmienia jego nadzorca, zakończone zadanie zmienia się w
swoim rekordzie. Stan zadania, jego proces i wyjście nie zmieniają się.

<a id="parameters"></a>

## Parametry

Polecenie nie ma parametrów.

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `job` | `effect` |

Wejściem są rekordy `job`. Daje jeden rekord `effect` na każdy rekord
wejściowy; jego pole `job` zawiera rekord zadania po zmianie.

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

Odłączenie zadania `j7` od sesji.

```nurt example
jobs "j7" |> disown
```

Odłączenie wszystkich uruchomionych zadań sesji.

```nurt example
jobs state: running |> disown
```

Odłączenie zadania `j3` i odczyt jego stanu.

```nurt example
jobs "j3" |> disown |> select job.state
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_UNKNOWN_JOB` | Żadne zadanie nie ma tego identyfikatora. | Użyj jednego z identyfikatorów w `candidates`. |
| `E_TIMEOUT` | Nadzorca zadania nie odpowiedział. | Odczytaj stan za pomocą `jobs "j7"`. |

<a id="related"></a>

## Powiązane

`jobs`, `run`, `stop`, `signal`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
