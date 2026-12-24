---
command: network.dns_set
group: administration
summary: Ustawia serwery DNS i domeny wyszukiwania interfejsu; pusta lista serwerów przywraca serwery automatyczne.
since: 0.1.1
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/network.dns_set.md -->
<!-- Responsibility:   Documents network.dns_set.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# network.dns_set

<a id="synopsis"></a>

## Składnia

```text
network.dns_set <servers> [name: value]...
```

<a id="description"></a>

## Opis

`network.dns_set` ustawia serwery nazw oraz, z `search`, domeny wyszukiwania interfejsu. Pusta lista `servers` przywraca interfejsowi serwery automatyczne. Pominięte `search` zachowuje domeny wyszukiwania.

| System | Mechanizm |
|---|---|
| Linux z systemd-resolved | wywołania `SetLinkDNS`, `SetLinkDomains` i `RevertLink` usługi `org.freedesktop.resolve1` na magistrali systemowej; `resolvectl dns`, `resolvectl domain` i `resolvectl revert`, gdy magistrala nie odpowiada (nota `native_fallback`); `interface` domyślnie wskazuje interfejs trasy domyślnej |
| Linux w pozostałych przypadkach | plik `/etc/resolv.conf`, przepisywany przez kosz, aby `undo` przywracało plik; pozostałe wiersze pliku są zachowywane; dowiązanie jest odrzucane błędem `E_UNSUPPORTED` |
| macOS | `networksetup -setdnsservers` i `-setsearchdomains`; `interface` jest nazwą usługi sieciowej |
| Windows | `Set-DnsClientServerAddress` dla aliasu interfejsu, `Set-DnsClientGlobalSetting` dla domen wyszukiwania |

Gdy serwery i domeny już mają te wartości, nic nie jest zmieniane. Cofnięcie (`undo`) ustawia poprzednie serwery i domeny za pomocą `network.dns_set`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `servers` | `list<text>` | wymagany | Adresy IP serwerów nazw, w kolejności; pusta lista oznacza automatyczne. |
| `search` | `list<text>` | brak | Domeny wyszukiwania; bez zmian, gdy pominięte. |
| `interface` | `text` | brak | Interfejs lub usługa sieciowa; w systemie Linux interfejs trasy domyślnej, gdy pominięty. |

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
| Warunki odwracalności | `undo` ustawia poprzednie serwery i domeny; zmiany /etc/resolv.conf są przywracane przez kosz. |
| External use | `system_program`: `ip`, `route`, `netstat`, `resolvectl`, `networksetup`, `netsh`, `reg`, `ipconfig`; W systemie Linux trasy obsługuje rtnetlink, a DNS usługa systemd-resolved na magistrali systemowej, z programami ip i resolvectl jako ścieżką zapasową; w pozostałych systemach trasy i DNS są odczytywane i zmieniane za pomocą route, netstat i networksetup, a w systemie Windows za pomocą netsh, z listą domen wyszukiwania DNS w rejestrze (reg) i pamięcią podręczną resolwera opróżnianą przez ipconfig. |

<a id="examples"></a>

## Przykłady

Użycie dwóch publicznych serwerów nazw na interfejsie.

```nurt example
network.dns_set ["1.1.1.1", "8.8.8.8"] interface: "eth0" privilege: elevated
```

Ustawienie serwerów i domen wyszukiwania.

```nurt example
network.dns_set ["198.51.100.2"] search: ["corp.example.com"] interface: "eth0" privilege: elevated
```

Przywrócenie interfejsowi serwerów automatycznych.

```nurt example
network.dns_set [] interface: "eth0" privilege: elevated
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_INVALID_VALUE` | Serwer nie jest adresem IP albo domena nie jest nazwą domeny. | Popraw wartość. |
| `E_MISSING_PARAM` | `interface` jest potrzebny i nie został podany. | Podaj nazwę interfejsu. |
| `E_UNSUPPORTED` | `/etc/resolv.conf` jest dowiązaniem zarządzanym przez inną usługę. | Ustaw DNS w tej usłudze albo włącz systemd-resolved. |
| `E_PRIVILEGE` | Program systemu odmówił zmiany z braku uprawnień. | Powtórz wywołanie z `privilege: elevated`. |

<a id="related"></a>

## Powiązane

`network.route_add`, `network.route_remove`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
