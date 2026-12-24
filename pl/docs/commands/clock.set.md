---
command: clock.set
group: administration
summary: Ustawia datę i godzinę zegara.
since: 0.1.1
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/clock.set.md -->
<!-- Responsibility:   Documents clock.set.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# clock.set

<a id="synopsis"></a>

## Składnia

```text
clock.set <time>
```

<a id="description"></a>

## Opis

`clock.set` ustawia datę i godzinę zegara na moment w czasie UTC: `clock_settime(2)` w systemie Linux (`date -u -s`, gdy wywołanie jest niedostępne, z notą `native_fallback`), `date -u` w systemie macOS i `SetSystemTime` w systemie Windows (z poleceniami `date` i `time` programu `cmd` jako ścieżką zapasową). Ustawienie czasu jest nieodwracalne: poprzedni odczyt zostaje utracony, więc `undo` nie może go przywrócić, a raport wymienia zmianę jako nieodwracalną. System z włączonym czasem sieciowym ponownie koryguje zegar; należy go najpierw wyłączyć za pomocą `clock.ntp`.

Poprzednia wartość jest odczytywana przed zmianą i zapisywana jako cel `clock:time`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `time` | `instant` | wymagany | Nowy czas; moment w czasie UTC. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `effect` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `external` |
| Odwracalność | `irreversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Poprzedniego odczytu zegara nie można przywrócić. |
| External use | `system_program`: `timedatectl`, `systemsetup`, `tzutil`, `date`, `reg`, `sc`, `cmd`; W systemie Linux strefę czasową i czas sieciowy obsługuje usługa systemd-timedated na magistrali systemowej, a zegar wywołanie clock_settime(2), z programami timedatectl i date jako ścieżką zapasową; w pozostałych systemach zegar jest odczytywany i ustawiany za pomocą systemsetup i tzutil; w systemie Windows zegar jest ustawiany wywołaniem SetSystemTime, z programem cmd (date i time) jako ścieżką zapasową, a usługa czasu jest odczytywana z rejestru (reg) i przełączana za pomocą sc oraz net start lub net stop uruchamianych przez cmd. |

<a id="examples"></a>

## Przykłady

Ustawienie zegara.

```nurt example
clock.set "2026-11-21T09:12:00Z" privilege: elevated
```

Ustawienie zegara na północ UTC.

```nurt example
clock.set "2027-01-01T00:00:00Z" privilege: elevated
```

Ustawienie zegara na ostatnią minutę roku.

```nurt example
clock.set "2026-12-31T23:59:00Z" privilege: elevated
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_TYPE` | `time` nie jest momentem. | Wpisz moment, na przykład `2026-11-21T09:12:00Z`. |
| `E_PRIVILEGE` | Program systemowy odmówił zmiany z powodu braku uprawnień. | Powtórz wywołanie z `privilege: elevated`. |

<a id="related"></a>

## Powiązane

`clock.ntp`, `clock.timezone_set`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
