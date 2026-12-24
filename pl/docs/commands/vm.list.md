---
command: vm.list
group: hyperv
summary: Wylistowuje maszyny wirtualne, przełączniki, punkty kontrolne, pamięć, procesory, dyski i karty sieciowe Hyper-V.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/vm.list.md -->
<!-- Responsibility:   Documents vm.list.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# vm.list

<a id="synopsis"></a>

## Składnia

```text
vm.list [<name>] [name: value]...
```

<a id="description"></a>

## Opis

`vm.list` odczytuje obiekty Hyper-V z dostawcy `root\virtualization\v2` usługi WMI na lokalnym hoście z systemem Windows i zwraca po jednym rekordzie `cim_object` dla każdego. Polecenie zastępuje `Get-VM`, `Get-VMSnapshot`, `Get-VMSwitch`, `Get-VMMemory`, `Get-VMProcessor`, `Get-VMHardDiskDrive` i `Get-VMNetworkAdapter` i nie wymaga modułu PowerShell.

`kind` wybiera, co jest wylistowywane:

| `kind` | Obiekty | `name` |
|---|---|---|
| `machine` | Maszyny wirtualne z `Name` (GUID), `ElementName`, `EnabledState`, słowem `State` (`running`, `off`, `saved`, `paused` itd.), `HealthState`, czasem pracy i czasem ostatniej zmiany stanu | Nazwa lub wzorzec z `*` i `?`; wszystkie, gdy pominięte |
| `switch` | Przełączniki wirtualne | Nazwa lub wzorzec przełączników |
| `checkpoint` | Punkty kontrolne jednej maszyny | Maszyna według nazwy lub GUID, wymagana |
| `memory`, `processor`, `disk`, `adapter` | Ustawienia pamięci, procesorów, podłączonych dysków i kart sieciowych jednej maszyny | Maszyna według nazwy lub GUID, wymagana |

Wzorzec, który nie pasuje do żadnej maszyny ani przełącznika, daje pustą listę, a nie błąd; rodzaj dotyczący maszyny z nazwą, która nie pasuje do żadnej maszyny albo pasuje do kilku, kończy się `E_NOT_FOUND` lub `E_INVALID_VALUE`. `properties` zachowuje w każdym rekordzie tylko wymienione właściwości.

Polecenie tylko odczytuje. W systemie innym niż Windows kończy się `E_OS_ONLY`; program jest sprawdzany w każdym systemie. Odczyt przestrzeni nazw wymaga uprawnienia `administrator` albo członkostwa w lokalnej grupie Administratorzy funkcji Hyper-V.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text` | brak | Nazwa lub wzorzec; dla rodzajów dotyczących maszyny maszyna według nazwy lub GUID. |
| `kind` | `enum(machine\|switch\|checkpoint\|memory\|processor\|disk\|adapter)` | `machine` | Co wylistować. |
| `properties` | `list<text>` | brak | Właściwości do zwrócenia; zwykłe, gdy pominięte. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `cim_object` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |
| Systemy operacyjne | `windows` |

<a id="examples"></a>

## Przykłady

Lista maszyn hosta ze stanem.

```nurt example
vm.list
```

Wyszukanie maszyny według wzorca.

```nurt example
vm.list "web*"
```

Lista punktów kontrolnych maszyny.

```nurt example
vm.list "web01" kind: checkpoint
```

Lista przełączników wirtualnych.

```nurt example
vm.list kind: switch
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_OS_ONLY` | System nie jest Windows. | Uruchom polecenie na hoście przez `remote.run` lub `remote.exec`. |
| `E_MISSING_PARAM` | Rodzaj dotyczący maszyny nie ma `name`. | Wskaż maszynę. |
| `E_NOT_FOUND` | Żadna maszyna nie ma tej nazwy albo rola Hyper-V nie jest zainstalowana. | Sprawdź nazwę za pomocą `vm.list`; włącz rolę Hyper-V. |
| `E_INVALID_VALUE` | Nazwa pasuje do kilku maszyn. | Użyj GUID. |
| `E_PERMISSION` | Użytkownik nie może odczytać przestrzeni nazw. | Uruchom z podniesionymi uprawnieniami albo dołącz do grupy Administratorzy funkcji Hyper-V. |

<a id="related"></a>

## Powiązane

`vm.power` zmienia stan zasilania, `vm.checkpoint` tworzy i usuwa punkty kontrolne, `windows.cim` odczytuje każdą inną klasę CIM.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
