---
command: disks.format
group: administration
summary: Tworzy system plików na urządzeniu.
since: 0.1.1
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/disks.format.md -->
<!-- Responsibility:   Documents disks.format.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# disks.format

<a id="synopsis"></a>

## Składnia

```text
disks.format <device> fs: <enum(ext4|xfs|btrfs|vfat|ntfs|exfat)> [name: value]...
```

<a id="description"></a>

## Opis

`disks.format` tworzy system plików za pomocą `mkfs.<type>` w systemie Linux, `diskutil eraseVolume` w systemie macOS i `format` w systemie Windows. Zmiana jest nieodwracalna. Podgląd i raport wymieniają urządzenie, jego partycje, systemy plików, punkty montowania oraz rozmiar danych, które zostaną utracone; urządzenie z zamontowaną partycją jest odrzucane z kodem `E_IN_USE`. `fs` przyjmuje wartości `ext4`, `xfs`, `btrfs`, `vfat`, `ntfs` lub `exfat` (macOS akceptuje `vfat` i `exfat`).

Uprawnienia: polecenie przyjmuje `privilege`; zapisz `privilege: elevated`, gdy konto uruchamiające Nurt nie jest administratorem. Program, który kończy się niepowodzeniem z powodu braku uprawnień, kończy polecenie błędem `E_PERMISSION`, a `privilege: auto` powtarza je jednokrotnie z podwyższonymi uprawnieniami. Wpis z podwyższonymi uprawnieniami jest cofany przez ten sam proces z podwyższonymi uprawnieniami.

Formatowanie jest nieodwracalne: jedynym zabezpieczeniem jest podgląd.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `device` | `text` | wymagany | Partycja lub dysk, na przykład /dev/sdb1, albo litera dysku, na przykład D: w systemie Windows. |
| `fs` | `enum(ext4\|xfs\|btrfs\|vfat\|ntfs\|exfat)` | wymagany | System plików. |
| `label` | `text` | brak | Etykieta systemu plików. |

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
| Warunki odwracalności | Nieodwracalne; podgląd wymienia urządzenie, jego partycje, systemy plików, punkty montowania oraz rozmiar danych, które zostaną utracone. |
| External use | `system_program`: `mkfs`, `lsblk`, `diskutil`, `format`; Systemy plików są tworzone za pomocą mkfs w systemie Linux, diskutil w systemie macOS i format w systemie Windows. |

<a id="examples"></a>

## Przykłady

Uruchomienie formatowania z podwyższonymi uprawnieniami; dodanie parametru wywołania `preview: true` najpierw pokazuje skutek.

```nurt example
disks.format "/dev/sdb1" fs: ext4 label: "data" privilege: elevated
```

Formatowanie partycji.

```nurt example
disks.format "/dev/sdb1" fs: xfs label: "backup" privilege: elevated
```

Formatowanie dysku w systemie Windows.

```nurt example
disks.format "D:" fs: ntfs label: "Data" privilege: elevated
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_IN_USE` | Partycja urządzenia jest zamontowana. | Najpierw ją odmontuj. |
| `E_INVALID_VALUE` | Urządzenie nie jest urządzeniem blokowym albo system plików jest nieznany. | Sprawdź urządzenie poleceniem `disks`. |
| `E_PERMISSION` | Konto nie ma uprawnień administratora. | Dodaj `privilege: elevated`. |
| `E_EXTERNAL_MISSING` | Program systemowy polecenia nie jest zainstalowany. | Zainstaluj program wskazany w komunikacie. |
| `E_STAGE_FAILED` | Program systemowy zakończył się błędem. | Przeczytaj koniec wyjścia błędów w komunikacie. |

<a id="related"></a>

## Powiązane

`disks`, `disks.partition`, `unmount`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
