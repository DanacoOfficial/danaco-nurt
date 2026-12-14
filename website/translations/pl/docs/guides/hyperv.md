---
name: hyperv
description: Administracja Hyper-V bez modułu PowerShell: maszyny, stan zasilania, punkty kontrolne, dyski, pamięć i procesory.
commands: [vm.list, vm.power, vm.checkpoint, vm.create, vm.modify, vm.remove]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/guides/hyperv.md -->
<!-- Responsibility:   Documents hyperv.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# hyperv

## Granice {#boundaries}

Polecenia grupy `hyperv` zarządzają maszynami wirtualnymi hosta z systemem Windows, na którym działają i na którym zainstalowano rolę Hyper-V. Wywołują dostawcę CIM `root\virtualization\v2` usługi WMI bezpośrednio, więc nie jest potrzebny ani moduł Hyper-V programu PowerShell, ani `powershell.exe`. Użytkownik potrzebuje uprawnienia `administrator` albo członkostwa w lokalnej grupie Administratorzy funkcji Hyper-V. W systemach Linux i macOS każde polecenie kończy się `E_OS_ONLY`; aby zarządzać hostem z innego systemu, uruchom polecenie na hoście przez `remote.run` lub `remote.exec`.

Obiekty zwracane przez `vm.list` to rekordy `cim_object`: `class` to klasa CIM, `path` ścieżka obiektu, a `properties` właściwości dostawcy. Maszyna ma `Name` (GUID, stała tożsamość), `ElementName` (nazwa nadana przez użytkownika), `EnabledState` i słowo `State`.

## Wskazywanie maszyny {#naming-a-machine}

Każde polecenie przyjmuje maszynę jako `name`: nazwę nadaną przez użytkownika albo GUID. Nazwa, którą ma kilka maszyn, kończy się `E_INVALID_VALUE`; błąd wymienia ich GUID, a GUID wskazuje dokładnie jedną maszynę. Cele zapisywane w koszu używają GUID, więc `undo` trafia w tę samą maszynę także po zmianie nazwy.

## Od PowerShell do Nurt {#from-powershell-to-nurt}

| PowerShell | Nurt |
|---|---|
| `Get-VM` | `vm.list` |
| `Get-VM web*` | `vm.list "web*"` |
| `Get-VMSwitch` | `vm.list kind: switch` |
| `Get-VMSnapshot -VMName web01` | `vm.list "web01" kind: checkpoint` |
| `Get-VMMemory -VMName web01` | `vm.list "web01" kind: memory` |
| `Get-VMProcessor -VMName web01` | `vm.list "web01" kind: processor` |
| `Get-VMHardDiskDrive -VMName web01` | `vm.list "web01" kind: disk` |
| `Get-VMNetworkAdapter -VMName web01` | `vm.list "web01" kind: adapter` |
| `Start-VM web01` | `vm.power "web01" action: start` |
| `Stop-VM web01` | `vm.power "web01" action: stop` |
| `Stop-VM web01 -TurnOff` | `vm.power "web01" action: stop force: true` |
| `Save-VM web01` | `vm.power "web01" action: save` |
| `Suspend-VM web01` | `vm.power "web01" action: pause` |
| `Resume-VM web01` | `vm.power "web01" action: resume` |
| `Restart-VM web01 -Force` | `vm.power "web01" action: reset` |
| `Checkpoint-VM web01 -SnapshotName s1` | `vm.checkpoint "web01" checkpoint: "s1"` |
| `Restore-VMSnapshot -VMName web01 -Name s1` | `vm.checkpoint "web01" "s1" action: apply` |
| `Remove-VMSnapshot -VMName web01 -Name s1` | `vm.checkpoint "web01" "s1" action: remove` |
| `New-VM -Name web02 -MemoryStartupBytes 2GB -Generation 2` | `vm.create machine "web02" memory: 2gib` |
| `New-VHD -Path D:\vm\a.vhdx -SizeBytes 40GB -Dynamic` | `vm.create disk path: "D:/vm/a.vhdx" size: 40gib` |
| `Set-VMMemory web01 -StartupBytes 4GB` | `vm.modify "web01" memory: 4gib` |
| `Set-VMProcessor web01 -Count 4` | `vm.modify "web01" processors: 4` |
| `Rename-VM web01 -NewName web01-old` | `vm.modify "web01" new_name: "web01-old"` |
| `Remove-VM web02 -Force` | `vm.remove "web02"` |

## Cofanie {#undo}

| Polecenie | Cofnięcie |
|---|---|
| `vm.power` | Zmiana przeciwna: `stop` po `start`, `start` po `stop` lub `save`, `resume` po `pause`, `pause` po `resume`. Reset i zapisany stan, który odrzuca `stop` z `force`, są nieodwracalne. |
| `vm.checkpoint` | Utworzony punkt kontrolny jest usuwany. Zastosowanie i usunięcie punktu kontrolnego są nieodwracalne. |
| `vm.create` | Maszyna jest usuwana przez `vm.remove`, plik dysku przez `remove`. |
| `vm.modify` | Zapisywane są poprzednia nazwa, pamięć i procesory. |
| `vm.remove` | Nieodwracalne: definicja, punkty kontrolne i ustawienia przepadają; pliki dysków pozostają. |

Podgląd (`preview: true`) wskazuje każdy skutek nieodwracalny, zanim cokolwiek się wykona, a program, który zatrzymuje maszynę, a potem ją usuwa, pokazuje obie zmiany.

## Ograniczenia {#limits}

- `vm.create` definiuje maszynę bez dysku i karty sieciowej; poleceń dla dysków, kart i przełączników (podłączanie, łączenie, tworzenie przełącznika) nie ma w tym wydaniu, a `windows.cim` sięga do klas `root\virtualization\v2`, których by używały.
- `memory` to całkowita liczba mebibajtów, a `processors` liczba od 1 do 240; oba parametry zmienia się, gdy maszyna jest wyłączona.
- Zmiana maszyny na zdalnym hoście wymaga polecenia na tym hoście: `ssh` z Nurt po stronie zdalnej albo `remote`.

## Sprawdzenie na hoście {#checking-on-a-host}

Testy jednostkowe działają w każdym systemie na atrapie dostawcy. Scenariusz dla hosta Windows 11 lub Windows Server z rolą Hyper-V to `tools/windows/hyperv-check.nurt`, uruchamiany przez `nurt script` w sesji z podniesionymi uprawnieniami: definiuje maszynę, zmienia ją, tworzy i usuwa punkt kontrolny, tworzy dysk, uruchamia i zatrzymuje maszynę, cofa każdą zmianę i usuwa maszynę.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
