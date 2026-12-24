---
command: vm.power
group: hyperv
summary: Uruchamia, zatrzymuje, zapisuje, wstrzymuje, wznawia lub resetuje maszynę wirtualną i czeka na nowy stan.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/vm.power.md -->
<!-- Responsibility:   Documents vm.power.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# vm.power

<a id="synopsis"></a>

## Składnia

```text
vm.power <name> <action> [name: value]...
```

<a id="description"></a>

## Opis

`vm.power` zmienia stan zasilania jednej maszyny wirtualnej Hyper-V przez dostawcę `root\virtualization\v2` usługi WMI i czeka, aż maszyna osiągnie nowy stan. Polecenie zastępuje `Start-VM`, `Stop-VM`, `Save-VM`, `Suspend-VM`, `Resume-VM` i `Restart-VM -Force`.

| `action` | Wynik | Dozwolone ze stanu |
|---|---|---|
| `start` | `running` | `off`, `saved`, `paused` |
| `stop` | `off` | `running`, `paused`; z `force` także `saved` |
| `save` | `saved` | `running`, `paused` |
| `pause` | `paused` | `running` |
| `resume` | `running` | `paused` |
| `reset` | `running` | `running` |

`stop` prosi system gościa o zamknięcie przez usługę integracji i czeka, aż maszyna się wyłączy; z `force` maszyna jest wyłączana od razu, jak po odcięciu zasilania. Maszyna, która ma już żądany stan, jest pomijana: raport podaje `unchanged`. Akcja, której bieżący stan nie dopuszcza, kończy się `E_INVALID_VALUE` i podaje stan.

Zmiana jest zmianą celu `vm:<GUID>` ze stanu przed na stan po. `undo` wykonuje zmianę przeciwną: `stop` po `start`, `start` po `stop` lub `save`, `resume` po `pause` i `pause` po `resume`. Reset odrzuca pamięć maszyny i nie można go cofnąć; zapisany stan, który odrzuca `stop` z `force`, przepada na zawsze. Katalog poleceń oznacza akcję `reset` jako nieodwracalną, a podgląd ją wskazuje.

`wait` ogranicza czas oczekiwania na nowy stan; gdy maszyna nie osiągnie go w czasie, polecenie kończy się `E_TIMEOUT`, a zmiana pozostaje w toku.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text` | wymagany | Nazwa lub GUID maszyny. |
| `action` | `enum(start\|stop\|save\|pause\|resume\|reset)` | wymagany | Zmiana stanu zasilania. |
| `force` | `bool` | `false` | Wyłącza maszynę bez prośby o zamknięcie systemu gościa. |
| `wait` | `duration` | `2m` | Czas oczekiwania, aż maszyna osiągnie nowy stan. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `effect` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `external` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | `undo` wykonuje zmianę przeciwną: stop po start, start po stop lub save, resume po pause. Reset odrzuca pamięć maszyny i nie można go cofnąć; zapisany stan, który odrzuca stop, przepada. |
| Systemy operacyjne | `windows` |

| Akcja | Skutek | Odwracalność | Uwaga |
|---|---|---|---|
| `reset` | `external` | `irreversible` | Dotyczy przypadku, gdy action to reset. |

<a id="examples"></a>

## Przykłady

Uruchomienie maszyny.

```nurt example
vm.power "web01" action: start
```

Zamknięcie maszyny przez system gościa z oczekiwaniem do pięciu minut.

```nurt example
vm.power "web01" action: stop wait: 5m
```

Natychmiastowe wyłączenie maszyny.

```nurt example
vm.power "web01" action: stop force: true
```

Zapisanie stanu maszyny na dysku przed pracami serwisowymi.

```nurt example
vm.power "web01" action: save
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_OS_ONLY` | System nie jest Windows. | Uruchom polecenie na hoście przez `remote.run` lub `remote.exec`. |
| `E_MISSING_PARAM` | Brakuje `name` lub `action`. | Podaj parametr. |
| `E_NOT_FOUND` | Żadna maszyna nie ma tej nazwy. | Sprawdź nazwę za pomocą `vm.list`. |
| `E_INVALID_VALUE` | Nazwa pasuje do kilku maszyn albo stan nie dopuszcza akcji. | Użyj GUID; odczytaj stan za pomocą `vm.list`. |
| `E_STAGE_FAILED` | Dostawca zwrócił kod błędu albo zadanie się nie powiodło; kod i jego znaczenie są w szczegółach. | Odczytaj znaczenie w komunikacie. |
| `E_TIMEOUT` | Maszyna nie osiągnęła stanu w czasie `wait`. | Zwiększ `wait`; sprawdź system gościa. |
| `E_PERMISSION` | Użytkownik nie może zarządzać maszynami wirtualnymi. | Uruchom z podniesionymi uprawnieniami albo dołącz do grupy Administratorzy funkcji Hyper-V. |

<a id="related"></a>

## Powiązane

`vm.list` odczytuje stan, `vm.checkpoint` zabezpiecza maszynę przed ryzykowną zmianą, `vm.modify` zmienia jej pamięć i procesory.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
