---
command: git.branch
group: git
summary: Wyświetla gałęzie albo tworzy je, zmienia ich nazwy, przełącza się na nie lub je usuwa.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/git.branch.md -->
<!-- Responsibility:   Documents git.branch.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# git.branch

<a id="synopsis"></a>

## Składnia

```text
git.branch <repo> [name: value]...
```

<a id="description"></a>

## Opis

`action` wybiera operację: `list` (domyślnie), `create`, `rename`, `delete` albo
`purge`. `name` jest gałęzią, do której odnosi się działanie: gałęzią do utworzenia
lub zmiany nazwy, jedną albo kilkoma gałęziami do usunięcia albo zachowanymi
kopiami do usunięcia trwałego (`name: "all"` dla każdej kopii). `new_name` jest
nową nazwą gałęzi, której nazwę zmieniono.

Poprzednia postać wybiera działanie parametrem nazwanym tak jak ono, który niesie
cel: `create: "x"`, `rename: "x"`, `delete: "x"` i `purge: "x"`. Nadal jest
przyjmowana i działa jak dotąd, a `action: create name: "x"` i `create: "x"` są
tym samym wywołaniem. Wywołanie podające obie postaci jest przyjmowane, gdy znaczą
to samo, a kończy się błędem `E_ARG` z problemem `param_conflict`, gdy wybierają
różne działania albo wskazują różne gałęzie. `name` bez `action` oraz `action: list`
z `name` kończą się również błędem `param_conflict`. `switch` i `checkpoint` są
flagami `action: create`.

Z `action: list` polecenie odczytuje repozytorium i
wyświetla gałęzie lokalne w kolejności `git branch --list` albo gałęzie
śledzące repozytorium zdalne z `remote: true`. Symboliczne odwołania do
repozytorium zdalnego, takie jak `origin/HEAD`, nie są wyświetlane. Każda
gałąź lokalna zawiera swój upstream, liczby rewizji przed nim i za nim,
`upstream_gone`, gdy skonfigurowany upstream już nie istnieje, oraz drzewo
robocze, w którym jest wyewidencjonowana.

`action: create` zapisuje `refs/heads/<name>` w rewizji `from` oraz wpis reflogu
`branch: Created from <from>`. Gdy `from` wskazuje gałąź śledzącą skonfigurowanego
repozytorium zdalnego, a `branch.autoSetupMerge` nie ma wartości `false`,
konfiguracja otrzymuje `branch.<name>.remote` i `branch.<name>.merge`, tak jak
zapisuje je `git branch`. Z `switch: true` drzewo robocze, indeks i `HEAD`
przechodzą na nową gałąź według reguł `git switch -c`: zmiany lokalne, które
nie powodują konfliktu, są przenoszone, a reflog `HEAD` otrzymuje
`checkout: moving from <old> to <name>`. `checkpoint: true` zapisuje drzewo
robocze i indeks jako punkt kontrolny (`git.checkpoint`) w tej samej operacji,
przed przełączeniem.

`action: rename` przenosi odwołanie, jego reflog i sekcję `branch.<name>` konfiguracji
oraz przenosi `HEAD` każdego drzewa roboczego wskazującego na gałąź, zapisując
w reflogach `Branch: renamed <old> to <new>`, tak jak `git branch -m`.

`action: delete` usuwa gałęzie i ich reflogi, także z `packed-refs`. Gałąź jest
scalona, gdy jej rewizja jest osiągalna z jej upstreamu, albo z `HEAD`, gdy nie
ma upstreamu; gałąź, która nie jest scalona, jest usuwana tylko z
`force: true` i jest zgłaszana jako `branch_deleted_unmerged`. Gałąź
wyewidencjonowana w tym lub innym drzewie roboczym nigdy nie jest usuwana. Gdy
klucz konfiguracji `git.trash_refs` ma wartość `true`, wartość każdej usuniętej
gałęzi jest zachowywana jako `refs/nurt/trash/<name>-<seconds>`; `trash: true`
wyświetla zachowane kopie, a `action: purge` je usuwa, wszystkie za pomocą
`name: "all"`. Nazwa w `purge` wybiera kopię według jej odwołania, według
ostatniego składnika odwołania (`<name>-<seconds>`) albo każdą kopię usuniętej
gałęzi według nazwy gałęzi. Nazwa, która jest zarazem ostatnim składnikiem
jednej kopii i nazwą gałęzi innych kopii, taka jak `a-1` dla kopii `a-1` i kopii
`a-1-<seconds>`, jest odrzucana z problemem `ambiguous`; wskaż wtedy odwołania.

Z `check_references` polecenie zgłasza odwołania, które nadal wskazują gałąź o
zmienionej nazwie lub usuniętą: odwołania symboliczne do niej oraz wpisy
`branch.<name>.merge` gałęzi, które ją śledzą z `remote = .`.

`expect_state` przyjmuje `state_token` wcześniejszego skutku `git.branch`.
Token obejmuje `HEAD`, `packed-refs` i gałęzie lokalne; gdy się różni, nic się
nie zmienia, a polecenie kończy się błędem `E_STALE`.

Każdy plik odwołania jest zapisywany zgodnie z protokołem `<file>.lock`
zgodnym z Git, przez kosz; istniejąca blokada kończy polecenie błędem
`E_GIT_LOCKED`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `repo` | `path` | wymagany | Repozytorium lub ścieżka wewnątrz niego. |
| `action` | `enum(list\|create\|rename\|delete\|purge)` | `list` | Operacja na gałęziach; list jest domyślna i odczytuje, pozostałe zmieniają repozytorium. |
| `name` | `text \| list<text>` | brak | Gałęzie, do których odnosi się działanie: gałąź do utworzenia lub zmiany nazwy, gałęzie do usunięcia albo zachowane kopie do usunięcia trwałego (all dla każdej kopii). |
| `remote` | `bool` | `false` | Wyświetla gałęzie śledzące repozytorium zdalne. |
| `create` | `text` | brak | Poprzednia postać action: create z name; nazwa gałęzi do utworzenia. |
| `from` | `text` | `"HEAD"` | Punkt początkowy nowej gałęzi. |
| `rename` | `text` | brak | Poprzednia postać action: rename z name; gałąź, której nazwa ma zostać zmieniona. |
| `new_name` | `text` | brak | Nowa nazwa gałęzi o zmienianej nazwie. |
| `switch` | `bool` | `false` | Flaga action: create: przełącza na gałąź po jej utworzeniu. |
| `checkpoint` | `bool` | `false` | Tworzy punkt kontrolny drzewa roboczego przed przełączeniem. |
| `delete` | `text \| list<text>` | brak | Poprzednia postać action: delete z name; gałęzie do usunięcia. |
| `force` | `bool` | `false` | Usuwa gałęzie, które nie są scalone. |
| `trash` | `bool` | `false` | Wyświetla zachowane kopie usuniętych gałęzi zamiast gałęzi. |
| `purge` | `list<text> \| enum(all)` | brak | Poprzednia postać action: purge z name; zachowane kopie usuniętych gałęzi do usunięcia. |
| `check_references` | `bool` | `true` | Po usunięciu lub zmianie nazwy zgłasza inne odwołania, które nadal wskazują starą gałąź. |
| `expect_state` | `text` | brak | Token stanu z wcześniejszego odczytu; nic się nie zmienia, gdy stan repozytorium jest inny. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `branch`, `effect`, `git_trash_entry` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |
| Warunki odwracalności | Zmiany gałęzi są odwracalne na podstawie kosza, który zachowuje poprzednią wartość każdego odwołania. |

| Działanie | Skutek | Odwracalność | Uwaga |
|---|---|---|---|
| `create` | `local` | `reversible` | Obowiązuje z action: create albo z poprzednią postacią create, z switch lub bez. |
| `rename` | `local` | `reversible` | Obowiązuje z action: rename albo z poprzednią postacią rename. |
| `delete` | `local` | `reversible` | Obowiązuje z action: delete albo z poprzednią postacią delete. |
| `purge` | `local` | `reversible` | Obowiązuje z action: purge albo z poprzednią postacią purge. |

<a id="examples"></a>

## Przykłady

Wyświetlenie gałęzi lokalnych wraz z ich upstreamami.

```nurt example
git.branch "/home/user/repo"
```

```text expected
branch name: main current: true upstream: origin/main ahead: 1 behind: 0
```

Utworzenie gałęzi na tagu i wyewidencjonowanie jej z uprzednim zachowaniem punktu kontrolnego.

```nurt example
git.branch "/home/user/repo" action: create name: "fix/1.2" from: "v1.2.0" switch: true checkpoint: true
```

Zmiana nazwy bieżącej gałęzi.

```nurt example
git.branch "/home/user/repo" action: rename name: "master" new_name: "main"
```

Usunięcie gałęzi, która nigdy nie została scalona.

```nurt example
git.branch "/home/user/repo" action: delete name: "spike" force: true
```

Poprzednia postać tego samego usunięcia, nadal przyjmowana.

```nurt example
git.branch "/home/user/repo" delete: "spike" force: true
```

Wyświetlenie zachowanych kopii usuniętych gałęzi.

```nurt example
git.branch "/home/user/repo" trash: true
```

```text expected
git_trash_entry name: spike kind: branch ref: refs/nurt/trash/spike-1767225600
```

Usunięcie wszystkich zachowanych kopii usuniętych gałęzi.

```nurt example
git.branch "/home/user/repo" action: purge name: "all"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_GIT_REF` | Nazwa jest nieprawidłowa (`invalid_name`), gałąź istnieje (`exists`), nie istnieje (`missing`), jest wyewidencjonowana (`current_branch`, `checked_out`) albo nie jest scalona (`not_merged`). | `git.branch "/home/user/repo" delete: "spike" force: true` |
| `E_GIT_REVISION` | `from` nie wskazuje rewizji. | `git.log "/home/user/repo"` |
| `E_GIT_DIRTY` | Z `switch` zmiany lokalne zostałyby nadpisane. | `git.stash "/home/user/repo" action: push` |
| `E_GIT_LOCKED` | Istnieje blokada odwołania. | Poczekaj na inny proces albo usuń nieaktualną blokadę |
| `E_STALE` | Odwołanie zmieniło się między planowaniem a zapisem albo `expect_state` jest inne. | Odczytaj gałęzie ponownie i powtórz wywołanie |
| `E_ARG` | Parametry wykluczają się wzajemnie albo nowa i poprzednia postać wybierają różne działania lub wskazują różne gałęzie (`param_conflict`). | Przekaż `action` z `name` albo jeden parametr poprzedniej postaci |
| `E_MISSING_PARAM` | `rename` bez `new_name` albo działanie bez `name` (`missing_name`). | Dodaj `new_name` albo `name` |

<a id="related"></a>

## Powiązane

`git.switch`, `git.tag`, `git.checkpoint`, `git.status`, `undo`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
