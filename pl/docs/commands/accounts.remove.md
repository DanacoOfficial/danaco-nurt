---
command: accounts.remove
group: administration
summary: Usuwa konto użytkownika.
since: 0.1.1
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/accounts.remove.md -->
<!-- Responsibility:   Documents accounts.remove.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# accounts.remove

<a id="synopsis"></a>

## Składnia

```text
accounts.remove <name> [name: value]...
```

<a id="description"></a>

## Opis

`accounts.remove` usuwa konto za pomocą `userdel` w systemie Linux, `sysadminctl` w systemie macOS i `net user` w systemie Windows. Katalog domowy nie jest usuwany przez program systemowy: jeżeli `keep_home` nie ma wartości true, zostaje usunięty za pośrednictwem kosza, więc `undo` przywraca go wraz z zawartością. Konto o identyfikatorze 0 nigdy nie jest usuwane. Raport zapisuje cały stan konta sprzed zmiany.

Uprawnienia: polecenie przyjmuje parametr `privilege`; należy podać `privilege: elevated`, gdy konto uruchamiające Nurt nie jest administratorem. Program, który kończy się niepowodzeniem z powodu braku uprawnień, kończy polecenie błędem `E_PERMISSION`, a `privilege: auto` powtarza je jednokrotnie z podwyższonymi uprawnieniami. Wpis z podwyższonymi uprawnieniami jest cofany przez ten sam proces z podwyższonymi uprawnieniami.

`undo` wykonuje `accounts.create` z zapisanymi identyfikatorem, powłoką, katalogiem domowym, grupami i komentarzem (`create_home: false`), a następnie `accounts.modify` dla konta zablokowanego; katalog domowy przywraca kosz.

W systemie Linux konto wraca w całości. Przed wykonaniem `userdel` skrót hasła wraz z datami, grupa podstawowa z identyfikatorem oraz zakresy z `/etc/subuid` i `/etc/subgid` są zapisywane w pliku `/var/lib/nurt/accounts/<name>-<uid>.json` o prawach 600, w katalogu o prawach 700; właścicielem obu jest administrator. Dziennik zapisuje wyłącznie `kept: true`, nigdy skrót. `undo` dodaje wtedy do `accounts.create` parametr `restore: true`: skrót trafia do programów systemowych przez ich standardowe wejście, a plik zostaje usunięty. Gdy pliku nie można odczytać, konto wraca bez hasła, a wynik zawiera uwagę `semantic_fallback`. W systemach macOS i Windows hasła nie można zachować; wynik wymienia je jako nieodwracalne.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text` | wymagany | Nazwa konta. |
| `keep_home` | `bool` | `false` | Zachowuje katalog domowy; w przeciwnym razie jest on usuwany za pośrednictwem kosza. |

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
| Warunki odwracalności | Cofnięcie tworzy konto ponownie z jego identyfikatorem, powłoką, grupami i komentarzem; katalog domowy wraca wraz z koszem. |
| External use | `system_program`: `userdel`, `sysadminctl`, `net`; Konta są usuwane za pomocą userdel w systemie Linux, sysadminctl w systemie macOS i net user w systemie Windows. |

<a id="examples"></a>

## Przykłady

Usunięcie konta wraz z jego katalogiem domowym.

```nurt example
accounts.remove "olduser" privilege: elevated
```

Usunięcie konta z zachowaniem katalogu domowego.

```nurt example
accounts.remove "olduser" keep_home: true privilege: elevated
```

Wykonanie usunięcia z podwyższonymi uprawnieniami; dodanie parametru wywołania `preview: true` najpierw pokazuje skutek.

```nurt example
accounts.remove "olduser" privilege: elevated
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_NOT_FOUND` | Konto nie istnieje. | Sprawdź nazwę za pomocą `accounts`. |
| `E_INVALID_VALUE` | Konto jest kontem administratora głównego. | Konta administratora głównego nie można usunąć. |
| `E_PERMISSION` | Konto nie ma uprawnień administratora. | Dodaj `privilege: elevated`. |
| `E_EXTERNAL_MISSING` | Program systemowy polecenia nie jest zainstalowany. | Zainstaluj program wskazany w komunikacie. |
| `E_STAGE_FAILED` | Program systemowy zakończył się błędem. | Przeczytaj koniec wyjścia błędów w komunikacie. |

<a id="related"></a>

## Powiązane

`accounts.create`, `accounts.modify`, `accounts`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
