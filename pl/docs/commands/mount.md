---
command: mount
group: administration
summary: Montuje urządzenie lub wolumin.
since: 0.1.1
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/mount.md -->
<!-- Responsibility:   Documents mount.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# mount

<a id="synopsis"></a>

## Składnia

```text
mount <device> <target> [name: value]...
```

<a id="description"></a>

## Opis

`mount` montuje urządzenie lub wolumin: w systemie Linux przez `fsopen(2)`, `fsconfig(2)`, `fsmount(2)` i `move_mount(2)` albo przez `mount(2)`, gdy jądro nie ma tych wywołań, za pomocą `mount` w systemie macOS i `mountvol` w systemie Windows (litery dysków i montowanie w folderach). Montowanie, które wymaga wykrycia typu systemu plików, programu pomocniczego montowania (`mount.nfs`, `mount.cifs`, `mount.fuse`), urządzenia pętlowego albo opcji propagacji, jest w systemie Linux pozostawione programowi `mount`, a raport zawiera notę `native_fallback` z `fallback: program`. `UUID=`, `LABEL=`, `PARTUUID=` i `PARTLABEL=` wskazują urządzenie jak w `mount(8)`. Punkt montowania jest odczytywany najpierw: to samo urządzenie już zamontowane w tym miejscu daje wynik `unchanged`, a inne urządzenie daje `E_IN_USE`. Z `persistent: true` w systemie Linux wiersz pliku `/etc/fstab` dla punktu montowania jest zapisywany lub zastępowany; edycja jest zmianą pliku w koszu. macOS nie obsługuje `persistent`.

Uprawnienia: polecenie przyjmuje `privilege`; wpisz `privilege: elevated`, gdy konto uruchamiające Nurt nie jest administratorem. Program, który kończy się niepowodzeniem z braku uprawnień, kończy polecenie błędem `E_PERMISSION`, a `privilege: auto` powtarza je po podniesieniu uprawnień. Wpis z podniesionymi uprawnieniami jest cofany przez ten sam proces z podniesionymi uprawnieniami.

Cofnięcie (`undo`) uruchamia `unmount`; kosz przywraca `/etc/fstab`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `device` | `text` | wymagany | Urządzenie, wolumin lub źródło montowania. |
| `target` | `text` | wymagany | Punkt montowania: katalog albo litera dysku lub folder w systemie Windows. |
| `type` | `text` | brak | Typ systemu plików; wykrywany przez system, gdy pominięty. |
| `options` | `list<text>` | brak | Opcje montowania. |
| `persistent` | `bool` | `false` | Zapisuje montowanie także w /etc/fstab (Linux); plik jest rejestrowany w koszu. |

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
| Warunki odwracalności | Cofnięcie odmontowuje cel; edycja /etc/fstab jest przywracana przez kosz. |
| External use | `system_program`: `mount`, `mountvol`; W systemie Linux montowanie odbywa się przez fsopen(2) i mount(2), z programem mount jako ścieżką zapasową dla programów pomocniczych montowania, urządzeń pętlowych i typów systemów plików wykrywanych przez system; macOS używa mount, a Windows mountvol. |

<a id="examples"></a>

## Przykłady

Zamontowanie urządzenia.

```nurt example
mount "/dev/sdb1" "/srv/data" type: "ext4" privilege: elevated
```

Zamontowanie w trybie tylko do odczytu z zachowaniem montowania po ponownym uruchomieniu.

```nurt example
mount "/dev/sdb1" "/srv/data" type: "ext4" options: ["ro", "noatime"] persistent: true privilege: elevated
```

Zamontowanie nośnika USB dla jednego konta.

```nurt example
mount "/dev/sdc1" "/mnt/usb" type: "vfat" options: ["uid=1000"] privilege: elevated
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_IN_USE` | Inne urządzenie jest zamontowane w punkcie montowania. | Najpierw je odmontuj. |
| `E_UNSUPPORTED` | `persistent` w systemie macOS. | Pomiń `persistent`. |
| `E_PERMISSION` | Konto nie ma uprawnień administratora. | Dodaj `privilege: elevated`. |
| `E_EXTERNAL_MISSING` | Program systemowy polecenia nie jest zainstalowany. | Zainstaluj program wymieniony w komunikacie. |
| `E_STAGE_FAILED` | Program systemowy zakończył się błędem. | Przeczytaj koniec wyjścia błędów w komunikacie. |

<a id="related"></a>

## Powiązane

`unmount`, `disks`, `disks.format`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
