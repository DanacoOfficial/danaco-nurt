---
command: unmount
group: administration
summary: Odmontowuje punkt montowania.
since: 0.1.1
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/unmount.md -->
<!-- Responsibility:   Documents unmount.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# unmount

<a id="synopsis"></a>

## Składnia

```text
unmount <target> [name: value]...
```

<a id="description"></a>

## Opis

`unmount` odmontowuje punkt montowania za pomocą `umount2(2)` w systemie Linux (programem `umount`, gdy wywołanie jest niedostępne, z notą `native_fallback`), za pomocą `umount` w systemie macOS i `mountvol /D` w systemie Windows. W systemie Linux montowanie jest odczytywane z `/proc/self/mountinfo`. Urządzenie, typ i opcje są odczytywane najpierw. Przy `persistent: true` w systemie Linux wiersz punktu montowania jest usuwany z `/etc/fstab` przez kosz.

Uprawnienia: polecenie przyjmuje `privilege`; zapisz `privilege: elevated`, gdy konto uruchamiające Nurt nie jest administratorem. Program, który zawodzi z braku uprawnień, kończy polecenie błędem `E_PERMISSION`, a `privilege: auto` powtarza je jednokrotnie z podwyższonymi uprawnieniami. Wpis z podwyższonymi uprawnieniami jest cofany przez ten sam proces z podwyższonymi uprawnieniami.

`undo` uruchamia `mount` z zapisanym urządzeniem, typem i opcjami.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `target` | `text` | wymagany | Punkt montowania. |
| `persistent` | `bool` | `false` | Usuwa montowanie także z /etc/fstab (Linux); plik jest rejestrowany w koszu. |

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
| Odwracalność | `reversible_if_preserved` |
| Implementacja | `system_program` |
| Warunki odwracalności | Cofnięcie montuje zapisane urządzenie z jego typem i opcjami. |
| External use | `system_program`: `umount`, `mountvol`; W systemie Linux odmontowanie odbywa się przez umount2(2), z programem umount jako ścieżką zapasową; macOS używa umount, a Windows mountvol. |

<a id="examples"></a>

## Przykłady

Odmontowanie katalogu.

```nurt example
unmount "/srv/data" privilege: elevated
```

Odmontowanie i usunięcie wiersza z `/etc/fstab`.

```nurt example
unmount "/srv/data" persistent: true privilege: elevated
```

Wykonanie odmontowania z podwyższonymi uprawnieniami; dodanie parametru wywołania `preview: true` najpierw pokazuje skutek.

```nurt example
unmount "/srv/data" privilege: elevated
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_NOT_FOUND` | W punkcie montowania nic nie jest zamontowane. | Sprawdź punkt montowania za pomocą `disks`. |
| `E_IN_USE` | Proces używa montowania. | Zatrzymaj procesy wymienione przez `open_files`. |
| `E_PERMISSION` | Konto nie ma uprawnień administratora. | Dodaj `privilege: elevated`. |
| `E_EXTERNAL_MISSING` | Program systemowy polecenia nie jest zainstalowany. | Zainstaluj program wskazany w komunikacie. |
| `E_STAGE_FAILED` | Program systemowy zakończył się błędem. | Przeczytaj koniec wyjścia błędów w komunikacie. |

<a id="related"></a>

## Powiązane

`mount`, `disks`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
