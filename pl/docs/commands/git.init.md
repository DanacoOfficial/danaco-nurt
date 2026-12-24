---
command: git.init
group: git
summary: Tworzy repozytorium w nowym katalogu albo w istniejącym katalogu bez repozytorium.
since: 0.1.8
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/git.init.md -->
<!-- Responsibility:   Documents git.init.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# git.init

<a id="synopsis"></a>

## Składnia

```text
git.init <path> [name: value]...
```

<a id="description"></a>

## Opis

Tworzy repozytorium Git w `path`, tak jak robi to `git init`, w układzie
zapisywanym przez Git: `HEAD`, `config`, `description`, `info/exclude`,
`hooks` z przykładowymi hakami, `objects` i `refs`. Repozytorium nie ma
rewizji; `HEAD` wskazuje nienarodzoną gałąź `initial_branch`.

`path` może być katalogiem, który nie istnieje, jeśli istnieje jego katalog
nadrzędny, albo istniejącym katalogiem bez repozytorium. Pliki istniejącego
katalogu pozostają bez zmian; powstaje w nim tylko `.git`. Repozytorium z
drzewem roboczym powstaje, chyba że podano `bare: true`. Repozytorium bare
wymaga ścieżki, która nie istnieje, bo jego pliki trafiają bezpośrednio do
katalogu.

Bez `initial_branch` gałęzią jest `init.defaultBranch` z konfiguracji
systemowej i użytkownika Git, a gdy ustawienia brak — `main`. Nazwa musi być poprawną nazwą gałęzi; `HEAD` i nazwa zaczynająca
się od `-` są odrzucane.

W odróżnieniu od `git init` polecenie nie inicjuje ponownie: katalog, który
zawiera repozytorium, z drzewem roboczym lub bare, jest odrzucany z
`already_repository` i nic nie jest zapisywane.

Undo usuwa to, co wywołanie utworzyło: nowy katalog z repozytorium albo `.git`
istniejącego katalogu.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `path` | wymagany | Katalog repozytorium; repozytorium bare wymaga ścieżki, która nie istnieje. |
| `initial_branch` | `text` | brak | Nazwa gałęzi, na którą wskazuje HEAD; gdy nie podano, init.defaultBranch z konfiguracji użytkownika, w przeciwnym razie main. |
| `bare` | `bool` | `false` | Tworzy repozytorium bez drzewa roboczego. |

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
| Skutek | `local` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Undo usuwa nowy katalog albo tylko .git, gdy katalog istniał; pliki istniejącego katalogu nie są ruszane. |

<a id="examples"></a>

## Przykłady

Utworzenie repozytorium w nowym katalogu.

```nurt example
git.init "/home/user/app"
```

Utworzenie repozytorium, którego pierwsza gałąź to `main`.

```nurt example
git.init "/home/user/app" initial_branch: "main"
```

Utworzenie repozytorium bare.

```nurt example
git.init "/srv/git/app.git" bare: true
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_EXISTS` | `path` zawiera repozytorium (`already_repository`), nie jest katalogiem (`destination_not_directory`) albo istnieje przy `bare` równym true (`destination_exists`). | Użyj innej ścieżki albo pracuj w istniejącym repozytorium. |
| `E_NOT_FOUND` | Katalog nadrzędny `path` nie istnieje (`parent_missing`). | Najpierw utwórz katalog nadrzędny. |
| `E_INVALID_VALUE` | `initial_branch` nie jest poprawną nazwą gałęzi (`invalid_branch_name`). | Przekaż nazwę, na przykład `main`. |

<a id="related"></a>

## Powiązane

`git.clone`, `git.status`, `git.commit`, `git.branch`, `undo`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
