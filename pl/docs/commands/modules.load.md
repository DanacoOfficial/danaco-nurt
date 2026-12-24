---
command: modules.load
group: administration
summary: Ładuje moduł jądra.
since: 0.1.1
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/modules.load.md -->
<!-- Responsibility:   Documents modules.load.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# modules.load

<a id="synopsis"></a>

## Składnia

```text
modules.load <name> [name: value]...
```

<a id="description"></a>

## Opis

`modules.load` ładuje moduł jądra w systemie Linux za pomocą `finit_module(2)` po modułach, których potrzebuje, w kolejności z `modules.dep`; `params` są przekazywane jako `name=value`. Moduł wymieniony w konfiguracji `modprobe` (`install`, `remove`, `softdep`, `alias`, `options`), alias oraz system bez `modules.dep` trafiają do `modprobe`, a raport zawiera notę `native_fallback`. Moduł, który jest już załadowany, ma wynik `unchanged`. O tym rozstrzyga `/proc/modules` (`lsmod` na ścieżce zapasowej); znaki `-` i `_` w nazwie modułu są tym samym znakiem.

Uprawnienia: polecenie przyjmuje `privilege`; wpisz `privilege: elevated`, gdy konto uruchamiające Nurt nie jest administratorem. Program, który kończy się niepowodzeniem z braku uprawnień, kończy polecenie błędem `E_PERMISSION`, a `privilege: auto` powtarza je po podniesieniu uprawnień. Wpis z podniesionymi uprawnieniami jest cofany przez ten sam proces z podniesionymi uprawnieniami.

Cofnięcie (`undo`) uruchamia `modules.unload`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text` | wymagany | Nazwa modułu. |
| `params` | `list<text>` | brak | Parametry modułu jako name=value. |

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
| Odwracalność | `reversible_if_preserved` |
| Implementacja | `system_program` |
| Warunki odwracalności | Cofnięcie wyładowuje moduł. |
| Systemy operacyjne | `linux` |
| External use | `system_program`: `modprobe`, `lsmod`; W systemie Linux moduły są wyświetlane z /proc/modules i ładowane przez finit_module(2), z programami lsmod i modprobe jako ścieżką zapasową dla modułów, które wymienia konfiguracja modprobe. |

<a id="examples"></a>

## Przykłady

Załadowanie modułu.

```nurt example
modules.load "br_netfilter" privilege: elevated
```

Załadowanie modułu z parametrem.

```nurt example
modules.load "nf_conntrack" params: ["hashsize=65536"] privilege: elevated
```

Uruchomienie ładowania z podniesionymi uprawnieniami; dodanie parametru wywołania `preview: true` najpierw pokazuje skutek.

```nurt example
modules.load "overlay" privilege: elevated
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_OS_ONLY` | System nie jest systemem Linux. | Użyj narzędzi systemu. |
| `E_STAGE_FAILED` | Moduł nie istnieje. | Sprawdź nazwę. |
| `E_PERMISSION` | Konto nie ma uprawnień administratora. | Dodaj `privilege: elevated`. |
| `E_EXTERNAL_MISSING` | Program systemowy polecenia nie jest zainstalowany. | Zainstaluj program wymieniony w komunikacie. |
| `E_STAGE_FAILED` | Program systemowy zakończył się błędem. | Przeczytaj koniec wyjścia błędów w komunikacie. |

<a id="related"></a>

## Powiązane

`modules.unload`, `sysctl.set`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
