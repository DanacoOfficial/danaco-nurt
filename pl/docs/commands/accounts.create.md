---
command: accounts.create
group: administration
summary: Tworzy konto użytkownika.
since: 0.1.1
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/accounts.create.md -->
<!-- Responsibility:   Documents accounts.create.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# accounts.create

<a id="synopsis"></a>

## Składnia

```text
accounts.create <name> [name: value]...
```

<a id="description"></a>

## Opis

`accounts.create` tworzy konto użytkownika za pomocą `useradd` w systemie Linux, `sysadminctl` w systemie macOS i `net user` w systemie Windows. Konto jest najpierw odczytywane: istniejąca nazwa daje błąd `E_EXISTS`. Parametr `groups` wymienia grupy inne niż podstawowa, a `create_home: false` lub `system: true` pomija katalog domowy. Raport zapisuje stan po zmianie (`uid`, `shell`, `home`, `groups`, `comment`, `locked`) jako `after` celu `account:<name>`. Stan jest odczytywany z systemu po wykonaniu programów, więc zawiera wartości wybrane przez system: identyfikator, domyślną powłokę, katalog domowy i blokadę (w systemie Linux konto bez hasła jest zablokowane). Podgląd pokazuje wyłącznie wartości żądane. Wartość `home_made: true` jest zapisywana, gdy utworzenie konta utworzyło katalog domowy: pod jego ścieżką nie było wcześniej żadnego wpisu, a po utworzeniu katalog domowy konta jest katalogiem pod tą ścieżką.

Uprawnienia: polecenie przyjmuje parametr `privilege`; należy podać `privilege: elevated`, gdy konto uruchamiające Nurt nie jest administratorem. Program, który kończy się niepowodzeniem z powodu braku uprawnień, kończy polecenie błędem `E_PERMISSION`, a `privilege: auto` powtarza je jednokrotnie z podwyższonymi uprawnieniami. Wpis z podwyższonymi uprawnieniami jest cofany przez ten sam proces z podwyższonymi uprawnieniami.

`undo` wykonuje `accounts.remove name: "<name>"` z `keep_home: false`, gdy utworzenie konta utworzyło katalog domowy (`home_made`): katalog jest usuwany przez kosz razem z kontem, więc nie zostaje katalog identyfikatora bez konta, a `redo` go przywraca. W pozostałych przypadkach `undo` wykonuje usunięcie z `keep_home: true`: katalog domowy istniejący przed utworzeniem konta oraz katalog, którego ścieżki Nurt nie mógł wskazać przed utworzeniem (bez parametru `home`, w systemie Linux, gdy `useradd -D` nie podaje katalogu katalogów domowych `HOME=`), zostaje zachowany. Domyślny katalog domowy to katalog o nazwie konta w katalogu `HOME=` z `useradd -D` w systemie Linux i w `/Users` w systemie macOS.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text` | wymagany | Nazwa konta. |
| `uid` | `int` | brak | Identyfikator liczbowy; system wybiera go, gdy zostanie pominięty. |
| `shell` | `text` | brak | Powłoka logowania. |
| `home` | `text` | brak | Katalog domowy. |
| `groups` | `list<text>` | brak | Grupy inne niż podstawowa. |
| `comment` | `text` | brak | Komentarz lub imię i nazwisko. |
| `system` | `bool` | `false` | Tworzy konto systemowe bez katalogu domowego. |
| `create_home` | `bool` | `true` | Tworzy katalog domowy. |
| `restore` | `bool` | `false` | Linux: przywraca hasło, grupę podstawową i podrzędne identyfikatory, które accounts.remove zachowało dla tej nazwy i tego uid; parametr wpisuje undo. |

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
| Warunki odwracalności | Cofnięcie usuwa konto oraz jego katalog domowy, gdy utworzyło go utworzenie konta; katalog domowy istniejący przed kontem zostaje zachowany. |
| External use | `system_program`: `useradd`, `sysadminctl`, `net`; Konta są tworzone za pomocą useradd w systemie Linux, sysadminctl w systemie macOS i net user w systemie Windows. |

<a id="examples"></a>

## Przykłady

Utworzenie konta z powłoką i grupą.

```nurt example
accounts.create "deploy" shell: "/bin/bash" groups: ["docker"] privilege: elevated
```

Utworzenie konta systemowego bez katalogu domowego.

```nurt example
accounts.create "svc-backup" system: true privilege: elevated
```

Utworzenie konta ze stałym identyfikatorem i komentarzem.

```nurt example
accounts.create "ann" uid: 2001 comment: "Ann Smith" privilege: elevated
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_EXISTS` | Konto istnieje. | Użyj `accounts.modify`. |
| `E_INVALID_VALUE` | Nazwa lub tekst zaczyna się od `-`, jest pusty albo zawiera znak sterujący, `:` lub `/`. | Podaj poprawną nazwę. |
| `E_PERMISSION` | Konto nie ma uprawnień administratora. | Dodaj `privilege: elevated`. |
| `E_EXTERNAL_MISSING` | Program systemowy polecenia nie jest zainstalowany. | Zainstaluj program wskazany w komunikacie. |
| `E_STAGE_FAILED` | Program systemowy zakończył się błędem. | Przeczytaj koniec wyjścia błędów w komunikacie. |

<a id="related"></a>

## Powiązane

`accounts.modify`, `accounts.remove`, `groups.create`, `accounts`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
