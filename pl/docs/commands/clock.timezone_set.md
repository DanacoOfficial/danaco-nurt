---
command: clock.timezone_set
group: administration
summary: Ustawia strefę czasową systemu.
since: 0.1.1
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/clock.timezone_set.md -->
<!-- Responsibility:   Documents clock.timezone_set.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# clock.timezone_set

<a id="synopsis"></a>

## Składnia

```text
clock.timezone_set <zone>
```

<a id="description"></a>

## Opis

`clock.timezone_set` ustawia strefę czasową systemu: `SetTimezone` usługi `org.freedesktop.timedate1` w systemie Linux (`timedatectl set-timezone`, gdy magistrala nie odpowiada, z notą `native_fallback`), `systemsetup -settimezone` w systemie macOS i `tzutil /s` w systemie Windows, gdzie `zone` jest identyfikatorem systemu Windows, takim jak `W. Europe Standard Time`. Strefa, którą system już ma, niczego nie zmienia. `undo` ustawia poprzednią strefę.

Poprzednia wartość jest odczytywana przed zmianą i zapisywana jako cel `clock:timezone`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `zone` | `text` | wymagany | Nazwa strefy czasowej, na przykład Europe/Warsaw; w systemie Windows identyfikator, taki jak W. Europe Standard Time. |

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
| Odwracalność | `reversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | `undo` ustawia poprzednią strefę czasową. |
| External use | `system_program`: `timedatectl`, `systemsetup`, `tzutil`, `date`, `reg`, `sc`, `cmd`; W systemie Linux strefę czasową i czas sieciowy obsługuje usługa systemd-timedated na magistrali systemowej, a zegar wywołanie clock_settime(2), z programami timedatectl i date jako ścieżką zapasową; w pozostałych systemach zegar jest odczytywany i ustawiany za pomocą systemsetup i tzutil; w systemie Windows zegar jest ustawiany wywołaniem SetSystemTime, z programem cmd (date i time) jako ścieżką zapasową, a usługa czasu jest odczytywana z rejestru (reg) i przełączana za pomocą sc oraz net start lub net stop uruchamianych przez cmd. |

<a id="examples"></a>

## Przykłady

Ustawienie strefy czasowej systemu.

```nurt example
clock.timezone_set "Europe/Warsaw" privilege: elevated
```

Użycie UTC.

```nurt example
clock.timezone_set "UTC" privilege: elevated
```

Ustawienie strefy czasowej systemu Windows.

```nurt example
clock.timezone_set "W. Europe Standard Time" privilege: elevated
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_INVALID_VALUE` | `zone` nie jest nazwą strefy czasowej. | Wpisz nazwę z bazy stref czasowych. |
| `E_PRIVILEGE` | Program systemowy odmówił zmiany z powodu braku uprawnień. | Powtórz wywołanie z `privilege: elevated`. |
| `E_STAGE_FAILED` | System nie zna tej strefy. | Wyświetl strefy za pomocą `timedatectl list-timezones`. |

<a id="related"></a>

## Powiązane

`clock.ntp`, `clock.set`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
