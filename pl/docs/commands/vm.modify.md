---
command: vm.modify
group: hyperv
summary: Zmienia nazwę, pamięć startową lub liczbę procesorów maszyny wirtualnej.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/vm.modify.md -->
<!-- Responsibility:   Documents vm.modify.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# vm.modify

<a id="synopsis"></a>

## Składnia

```text
vm.modify <name> [name: value]...
```

<a id="description"></a>

## Opis

`vm.modify` zmienia nazwę, pamięć startową i liczbę procesorów wirtualnych jednej maszyny wirtualnej Hyper-V. Polecenie zastępuje `Rename-VM`, `Set-VMMemory` i `Set-VMProcessor`.

`new_name` zmienia nazwę maszyny w dowolnym stanie. `memory` (całkowita liczba mebibajtów, co najmniej 32) i `processors` (od 1 do 240) zmienia się, gdy maszyna jest wyłączona; maszyna w innym stanie kończy polecenie błędem `E_INVALID_VALUE` i podaje stan. Wartość, którą maszyna już ma, jest pomijana; gdy nic nie zostaje do zmiany, raport podaje `unchanged`.

Zmiana jest zmianą celu `vm:<GUID>` z ustawień przed na ustawienia po, zapisanych jako nazwa, pamięć w mebibajtach i procesory. `undo` uruchamia `vm.modify` z poprzednimi wartościami pól, które się zmieniły.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text` | wymagany | Nazwa lub GUID maszyny. |
| `new_name` | `text` | brak | Nowa nazwa maszyny. |
| `memory` | `size` | brak | Nowa pamięć startowa w całych mebibajtach. |
| `processors` | `int` | brak | Nowa liczba procesorów wirtualnych. |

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
| Warunki odwracalności | `undo` zapisuje poprzednią nazwę, pamięć i liczbę procesorów. |
| Systemy operacyjne | `windows` |

<a id="examples"></a>

## Przykłady

Przydzielenie maszynie 4 GiB pamięci i 4 procesorów.

```nurt example
vm.modify "web01" memory: 4gib processors: 4
```

Zmiana nazwy maszyny.

```nurt example
vm.modify "web01" new_name: "web01-old"
```

Ustaw dwa procesory maszyny.

```nurt example
vm.modify "web01" processors: 2
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_OS_ONLY` | System nie jest Windows. | Uruchom polecenie na hoście przez `remote.run` lub `remote.exec`. |
| `E_MISSING_PARAM` | Brakuje `name`. | Podaj parametr. |
| `E_NOT_FOUND` | Żadna maszyna nie ma tej nazwy. | Sprawdź nazwę za pomocą `vm.list`. |
| `E_INVALID_VALUE` | Nazwa pasuje do kilku maszyn, wartość jest poza zakresem albo maszyna nie jest wyłączona. | Użyj GUID; wyłącz maszynę za pomocą `vm.power`. |
| `E_STAGE_FAILED` | Dostawca lub jego zadanie nie powiodło się. | Odczytaj znaczenie w komunikacie. |
| `E_PERMISSION` | Użytkownik nie może zarządzać maszynami wirtualnymi. | Uruchom z podniesionymi uprawnieniami albo dołącz do grupy Administratorzy funkcji Hyper-V. |

<a id="related"></a>

## Powiązane

`vm.power` wyłącza i włącza maszynę, `vm.list kind: memory` i `kind: processor` odczytują bieżące ustawienia, `vm.checkpoint` zabezpiecza maszynę przed zmianą.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
