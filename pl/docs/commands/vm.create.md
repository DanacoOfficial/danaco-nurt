---
command: vm.create
group: hyperv
summary: Definiuje maszynę wirtualną albo tworzy wirtualny dysk twardy.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/vm.create.md -->
<!-- Responsibility:   Documents vm.create.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# vm.create

<a id="synopsis"></a>

## Składnia

```text
vm.create <kind> [<name>] [name: value]...
```

<a id="description"></a>

## Opis

`vm.create` definiuje maszynę wirtualną Hyper-V albo tworzy wirtualny dysk twardy. Polecenie zastępuje `New-VM` i `New-VHD`.

`kind: machine` definiuje pustą maszynę generacji 1 lub 2 z pamięcią startową `memory` i `processors` procesorami wirtualnymi. Maszyna nie ma dysku ani karty sieciowej i pozostaje wyłączona. Zmiana jest zmianą celu `vm:<name>` z braku na `off`, a `undo` uruchamia na niej `vm.remove`. Istnienie maszyny o tej nazwie kończy polecenie błędem `E_EXISTS`. `memory` to całkowita liczba mebibajtów, co najmniej 32, na przykład `2gib` lub `512mib`.

`kind: disk` tworzy plik `path` (`.vhd` lub `.vhdx`, ścieżka bezwzględna; ukośnik jest czytany jako ukośnik odwrotny) o maksymalnym rozmiarze `size`, dynamicznie rozszerzany, chyba że `dynamic` ma wartość false. Zmiana jest zmianą celu `vhd:<path>`, a `undo` usuwa plik. Istniejący już plik kończy polecenie błędem `E_EXISTS`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `kind` | `enum(machine\|disk)` | wymagany | Co utworzyć. |
| `name` | `text` | brak | Nazwa nowej maszyny; wymagana dla maszyny. |
| `generation` | `int` | `2` | Generacja maszyny: 1 lub 2. |
| `memory` | `size` | brak | Pamięć startowa maszyny w całych mebibajtach; 1gib, gdy pominięte. |
| `processors` | `int` | `1` | Liczba procesorów wirtualnych. |
| `path` | `text` | brak | Pełna ścieżka wirtualnego dysku twardego, zakończona .vhd lub .vhdx; wymagana dla dysku. |
| `size` | `size` | brak | Maksymalny rozmiar wirtualnego dysku twardego; wymagany dla dysku. |
| `dynamic` | `bool` | `true` | Tworzy dysk dynamicznie rozszerzany; dysk o stałym rozmiarze, gdy false. |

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
| Warunki odwracalności | `undo` usuwa zdefiniowaną maszynę albo plik utworzonego dysku. |
| Systemy operacyjne | `windows` |

<a id="examples"></a>

## Przykłady

Zdefiniowanie maszyny generacji 2.

```nurt example
vm.create machine "web02" memory: 2gib processors: 2
```

Utworzenie dynamicznie rozszerzanego dysku o rozmiarze 40 GiB.

```nurt example
vm.create disk path: "D:/vm/web02.vhdx" size: 40gib
```

Utworzenie dysku o stałym rozmiarze.

```nurt example
vm.create disk path: "D:/vm/data.vhdx" size: 100gib dynamic: false
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_OS_ONLY` | System nie jest Windows. | Uruchom polecenie na hoście przez `remote.run` lub `remote.exec`. |
| `E_MISSING_PARAM` | Brakuje `name` maszyny albo `path` lub `size` dysku. | Podaj parametr. |
| `E_INVALID_VALUE` | Nazwa, generacja, pamięć, procesory lub ścieżka są nieprawidłowe. | Odczytaj komunikat; wymienia on granice. |
| `E_EXISTS` | Maszyna lub plik już istnieje. | Wybierz inną nazwę lub ścieżkę. |
| `E_STAGE_FAILED` | Dostawca lub jego zadanie nie powiodło się. | Odczytaj znaczenie w komunikacie. |
| `E_PERMISSION` | Użytkownik nie może zarządzać maszynami wirtualnymi. | Uruchom z podniesionymi uprawnieniami albo dołącz do grupy Administratorzy funkcji Hyper-V. |

<a id="related"></a>

## Powiązane

`vm.modify` zmienia pamięć i procesory, `vm.remove` niszczy maszynę, `vm.list kind: disk` wylistowuje dyski maszyny.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
