---
command: vm.remove
group: hyperv
summary: Niszczy definicję maszyny wirtualnej; pliki jej dysków pozostają.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/vm.remove.md -->
<!-- Responsibility:   Documents vm.remove.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# vm.remove

<a id="synopsis"></a>

## Składnia

```text
vm.remove <name>
```

<a id="description"></a>

## Opis

`vm.remove` niszczy definicję jednej maszyny wirtualnej Hyper-V wraz z jej punktami kontrolnymi i ustawieniami. Pliki jej wirtualnych dysków twardych nie są usuwane; usuń je poleceniem `remove`, gdy nie są już potrzebne. Polecenie zastępuje `Remove-VM`.

Polecenie jest nieodwracalne: definicji nie można przywrócić, a `undo` zgłasza to jako nieodwracalne. Podgląd wskazuje maszynę i jej stan oraz informuje, że pliki dysków pozostają. Pliki dysków pozostają, więc dane maszyny nie przepadają, ale jej ustawienia i punkty kontrolne trzeba utworzyć od nowa.

Maszyna musi być wyłączona; maszyna w innym stanie kończy polecenie błędem `E_INVALID_VALUE` i podaje stan, a `vm.power action: stop` ją wyłącza.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text` | wymagany | Nazwa lub GUID maszyny. |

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
| Odwracalność | `irreversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Nieodwracalne: definicja maszyny, jej punkty kontrolne i ustawienia przepadają. Podgląd wskazuje maszynę i jej stan; wirtualne dyski twarde nie są usuwane. |
| Systemy operacyjne | `windows` |

<a id="examples"></a>

## Przykłady

Wyłączenie maszyny.

```nurt example
vm.power "web02" action: stop force: true
```

Zniszczenie definicji maszyny.

```nurt example
vm.remove "web02"
```

Pokaż, która definicja zostałaby usunięta.

```nurt example
vm.remove "web02" preview: true
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_OS_ONLY` | System nie jest Windows. | Uruchom polecenie na hoście przez `remote.run` lub `remote.exec`. |
| `E_MISSING_PARAM` | Brakuje `name`. | Podaj parametr. |
| `E_NOT_FOUND` | Żadna maszyna nie ma tej nazwy. | Sprawdź nazwę za pomocą `vm.list`. |
| `E_INVALID_VALUE` | Nazwa pasuje do kilku maszyn albo maszyna nie jest wyłączona. | Użyj GUID; wyłącz maszynę. |
| `E_STAGE_FAILED` | Dostawca lub jego zadanie nie powiodło się. | Odczytaj znaczenie w komunikacie. |
| `E_PERMISSION` | Użytkownik nie może zarządzać maszynami wirtualnymi. | Uruchom z podniesionymi uprawnieniami albo dołącz do grupy Administratorzy funkcji Hyper-V. |

<a id="related"></a>

## Powiązane

`vm.power` wyłącza maszynę, `vm.list` pokazuje maszyny, `vm.create` definiuje maszynę.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
