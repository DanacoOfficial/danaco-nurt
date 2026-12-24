---
command: power.cancel
group: administration
summary: Anuluje zaplanowane ponowne uruchomienie lub wyłączenie.
since: 0.1.1
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/power.cancel.md -->
<!-- Responsibility:   Documents power.cancel.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# power.cancel

<a id="synopsis"></a>

## Składnia

```text
power.cancel
```

<a id="description"></a>

## Opis

`power.cancel` anuluje zaplanowane ponowne uruchomienie lub wyłączenie przez `CancelScheduledShutdown` usługi systemd-logind w systemie Linux (`shutdown -c`, gdy magistrala nie odpowiada, z notą `native_fallback`), `shutdown /a` w systemie Windows oraz przez zatrzymanie `shutdown` w systemie macOS. W systemie Linux harmonogram jest odczytywany z `/run/systemd/shutdown/scheduled`; bez niego polecenie zgłasza `unchanged`. Anulowany harmonogram nie jest przywracany przez `undo`.

Uprawnienia: polecenie przyjmuje `privilege`; wpisz `privilege: elevated`, gdy konto uruchamiające Nurt nie jest administratorem. Program, który kończy się niepowodzeniem z braku uprawnień, kończy polecenie błędem `E_PERMISSION`, a `privilege: auto` powtarza je po podniesieniu uprawnień. Wpis z podniesionymi uprawnieniami jest cofany przez ten sam proces z podniesionymi uprawnieniami.

Cofnięcie (`undo`) zgłasza, że anulowany harmonogram nie jest przywracany.

<a id="parameters"></a>

## Parametry

Polecenie nie ma parametrów.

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
| Implementacja | `system_program` |
| Warunki odwracalności | Anulowany harmonogram nie jest przywracany. |
| External use | `system_program`: `shutdown`, `pkill`; W systemie Linux harmonogram jest anulowany przez systemd-logind, z programem shutdown -c jako ścieżką zapasową; Windows używa shutdown /a, a macOS zatrzymuje shutdown. |

<a id="examples"></a>

## Przykłady

Anulowanie harmonogramu.

```nurt example
power.cancel privilege: elevated
```

Uruchomienie anulowania z podniesionymi uprawnieniami; dodanie parametru wywołania `preview: true` najpierw pokazuje skutek.

```nurt example
power.cancel privilege: elevated
```

Anulowanie i pokazanie skutku.

```nurt example
power.cancel privilege: elevated |> select target
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_STAGE_FAILED` | Nic nie jest zaplanowane (Windows). | Nie jest potrzebne żadne działanie. |
| `E_PERMISSION` | Konto nie ma uprawnień administratora. | Dodaj `privilege: elevated`. |
| `E_EXTERNAL_MISSING` | Program systemowy polecenia nie jest zainstalowany. | Zainstaluj program wymieniony w komunikacie. |
| `E_STAGE_FAILED` | Program systemowy zakończył się błędem. | Przeczytaj koniec wyjścia błędów w komunikacie. |

<a id="related"></a>

## Powiązane

`power.restart`, `power.shutdown`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
