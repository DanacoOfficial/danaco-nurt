---
command: groups.remove_member
group: administration
summary: Usuwa konto z grupy.
since: 0.1.1
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/groups.remove_member.md -->
<!-- Responsibility:   Documents groups.remove_member.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# groups.remove_member

<a id="synopsis"></a>

## Składnia

```text
groups.remove_member <name> <member>
```

<a id="description"></a>

## Opis

`groups.remove_member` usuwa konto z grupy poleceniem `gpasswd -d` w systemie Linux, `dseditgroup` w systemie macOS i `net localgroup /delete` w systemie Windows. Konto, które nie jest członkiem, jest raportowane jako `unchanged`.

Uprawnienia: polecenie akceptuje `privilege`; zapisz `privilege: elevated`, gdy konto uruchamiające Nurt nie jest administratorem. Program, który kończy się niepowodzeniem z powodu braku uprawnień, kończy polecenie błędem `E_PERMISSION`, a `privilege: auto` powtarza je jednokrotnie z podwyższonymi uprawnieniami. Wpis wykonany z podwyższonymi uprawnieniami jest cofany przez ten sam proces z podwyższonymi uprawnieniami.

`undo` uruchamia `groups.add_member`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text` | wymagany | Nazwa grupy. |
| `member` | `text` | wymagany | Konto do usunięcia. |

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
| External use | `system_program`: `gpasswd`, `dseditgroup`, `net`; Członkowie są usuwani przez gpasswd w systemie Linux, dseditgroup w systemie macOS i net localgroup w systemie Windows. |

<a id="examples"></a>

## Przykłady

Usuń konto z grupy.

```nurt example
groups.remove_member "docker" "deploy" privilege: elevated
```

Usuń konto wskazane parametrem.

```nurt example
groups.remove_member name: "ops" member: "ann" privilege: elevated
```

Wykonaj zmianę z podwyższonymi uprawnieniami; dodanie parametru wywołania `preview: true` najpierw pokazuje skutek.

```nurt example
groups.remove_member "ops" "ann" privilege: elevated
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_NOT_FOUND` | Grupa nie istnieje. | Sprawdź nazwę poleceniem `accounts kind: group`. |
| `E_PERMISSION` | Konto nie ma uprawnień administratora. | Dodaj `privilege: elevated`. |
| `E_EXTERNAL_MISSING` | Program systemowy polecenia nie jest zainstalowany. | Zainstaluj program wskazany w komunikacie. |
| `E_STAGE_FAILED` | Program systemowy zakończył się błędem. | Przeczytaj koniec wyjścia błędów w komunikacie. |

<a id="related"></a>

## Powiązane

`groups.add_member`, `groups.remove`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
