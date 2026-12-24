---
command: git.resolve
group: git
summary: Wymienia konflikty zatrzymanego scalenia lub przebazowania wraz z zawartością każdej strony albo rozstrzyga plik w konflikcie według fragmentu, strony lub podanej zawartości.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/git.resolve.md -->
<!-- Responsibility:   Documents git.resolve.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# git.resolve

<a id="synopsis"></a>

## Składnia

```text
git.resolve <repo> action: <enum(list|resolve)> [name: value]...
```

<a id="description"></a>

## Opis

Rozstrzyga konflikty, które pozostawiło zatrzymane `git.merge` lub `git.rebase`,
bez ręcznej edycji znaczników konfliktu. Polecenie działa w dwóch krokach:
`action: list` odczytuje konflikty, `action: resolve` rozstrzyga jeden plik.

`action: list` zwraca jeden rekord `git_conflict` dla każdej ścieżki, która ma
etapy konfliktu w indeksie, w kolejności indeksu; `path` ogranicza listę do
jednego pliku. Rekord podaje `kind` konfliktu, identyfikatory obiektów trzech
etapów oraz, dla pliku tekstowego, którego kopia w drzewie roboczym zawiera
znaczniki konfliktu, `markers: true` i listę `hunks`. Każdy fragment ma swój
`number` wśród konfliktów pliku (od 1), wiersze `start` i `end` swoich
znaczników w pliku drzewa roboczego oraz tekst obu stron: `ours` (bieżąca
gałąź, strona etapu 2), `theirs` (scalana rewizja albo odtwarzana rewizja
podczas przebazowania) i, gdy znaczniki ją zawierają, `base` (wspólny przodek,
który Git zapisuje przy `merge.conflictStyle` równym `diff3` lub `zdiff3`).
Wiersze znaczników są rozpoznawane po długości: wiersz zamykający i rozdzielający
muszą być tak długie jak wiersz otwierający, aby wiersz ze znaków `=` wewnątrz
tekstu nie został wzięty za znacznik.

`action: resolve` rozstrzyga plik wskazany przez `path`:

- `take` zachowuje jedną stronę w każdym fragmencie: `ours`, `theirs`, `both`
  (bieżąca strona, a po niej druga strona) lub `base`.
- `hunks` wybiera stronę dla każdego fragmentu, jako mapę numeru fragmentu na
  stronę; fragment wymieniony tutaj przesłania `take`.
- `hunk` i `content` zastępują jeden fragment podanym tekstem; tekst otrzymuje
  zakończenie wiersza, gdy go nie ma. Fragment można wybrać tylko raz.

Fragmenty, które nie zostały wybrane, zachowują swoje znaczniki, więc plik można
rozstrzygnąć w kilku wywołaniach. Wiersze poza fragmentami pozostają takie, jak
zostawiło je scalanie. Gdy nie zostaje żaden fragment, plik jest dodawany do
poczekalni: jego etapy konfliktu są zastępowane jednym wpisem z nową zawartością
(przekonwertowaną tak, jak konwertuje ją `git add`, i zapisaną w danych
resolve-undo tak, jak zapisuje je `git add`). Dopóki zostaje fragment, zmienia
się tylko plik drzewa roboczego, a ścieżka pozostaje nierozwiązana.

Plik bez znaczników konfliktu jest rozstrzygany w całości przez `take`: plik
binarny, ścieżka dodana po obu stronach, ścieżka, którą jedna strona usunęła, a
druga zmieniła. Plik przyjmuje zawartość wybranej strony; gdy ta strona usunęła
ścieżkę, plik jest usuwany, a jego wpisy opuszczają indeks. `both` nie ma
znaczenia dla takiego pliku, a fragmentów nie można wybierać.

Plik i indeks zmieniają się w jednej operacji kosza, więc jedno `undo`
przywraca znaczniki, plik i etapy konfliktu. Polecenie nie tworzy rewizji, nie
przesuwa gałęzi i nie kontynuuje operacji. Zmiana pliku liczy rozstrzygnięte
fragmenty jako zamiany (`2 repl` dla dwóch fragmentów); plik rozstrzygnięty
w całości nie ma takiego licznika.

Rekord `effect` rozstrzygnięcia zgłasza, co zostało: `conflicts` zawiera ścieżki,
które nadal mają etapy konfliktu, `conflicts_left` ich liczbę, `in_progress`
operację (`merge` lub `rebase`), a `next_step` wywołanie, które następuje:
`git.resolve ... action: list`, dopóki zostają konflikty, a gdy nie zostaje
żaden, `git.merge ... action: continue` lub `git.rebase ... action: continue`.

Podmoduły, katalogi i pliki z błędnymi znacznikami (fragment otwarty wewnątrz
fragmentu albo nigdy niezamknięty) nie są rozstrzygane: wywołanie kończy się
błędem `E_GIT_UNSUPPORTED` i wskazuje wywołanie, które dodaje plik do poczekalni
po ręcznej edycji.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `repo` | `path` | wymagany | Repozytorium lub ścieżka wewnątrz niego. |
| `action` | `enum(list\|resolve)` | wymagany | Wymienia konflikty z ich fragmentami albo rozstrzyga jeden plik. |
| `path` | `path \| list<path>` | brak | Plik lub pliki w konflikcie, jako ścieżki bezwzględne albo ścieżki względne wobec repozytorium (postać, którą wypisuje `list`) lub wobec `base`; wymagane do rozstrzygnięcia, ogranicza listę do tych plików. `hunks`, `hunk` i `content` wymagają jednego pliku; przy kilku plikach `take` dotyczy każdego, a pliki są rozstrzygane w jednej operacji. |
| `take` | `enum(ours\|theirs\|both\|base)` | brak | Strona zachowywana w każdym fragmencie pliku albo w całym pliku, gdy nie ma znaczników. |
| `hunks` | `map<enum(ours\|theirs\|both\|base)>` | brak | Strona zachowywana dla każdego fragmentu, według numeru fragmentu, na przykład {"1": "ours", "2": "theirs"}; przesłania take. |
| `hunk` | `int` | brak | Z content: numer fragmentu do zastąpienia. |
| `content` | `text` | brak | Tekst, który zastępuje fragment wskazany przez hunk. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `effect`, `git_conflict` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `local` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Poprzednia zawartość pliku i indeksu jest przechowywana w koszu. |

| Działanie | Skutek | Odwracalność | Uwaga |
|---|---|---|---|
| `list` | `read` | `read` |  |

<a id="examples"></a>

## Przykłady

Scalanie zatrzymane z konfliktami. Wymień je: plik `src/lib.rs` ma dwa
fragmenty, z wierszami ich znaczników i obiema stronami.

```nurt example
git.resolve "/home/user/project" action: list
```

```text expected
git_conflict path: src/lib.rs kind: both_modified markers: true hunks: [{number: 1 start: 12 end: 18 ours: "let limit = 10;\n" theirs: "let limit = 20;\n"} {number: 2 start: 31 end: 37 ours: "retry(3)\n" theirs: "retry(5)\n"}]
```

Zachowaj bieżącą stronę w pierwszym fragmencie i drugą stronę w drugim. Nic nie
zostaje, więc raport wskazuje wywołanie, które kończy scalanie.

```nurt example
git.resolve "/home/user/project" action: resolve path: "/home/user/project/src/lib.rs" hunks: {"1": ours, "2": theirs}
```

```text expected
effect.git state: completed conflicts_left: 0 in_progress: merge next_step: "git.merge \"/home/user/project\" action: continue"
```

Weź drugą stronę w całym pliku.

```nurt example
git.resolve "/home/user/project" action: resolve path: "/home/user/project/src/lib.rs" take: theirs
```

Zastąp drugi fragment własnym tekstem i zachowaj bieżącą stronę pierwszego
fragmentu.

```nurt example
git.resolve "/home/user/project" action: resolve path: "/home/user/project/src/lib.rs" take: ours hunk: 2 content: "retry(4)"
```

Rozstrzygnij plik binarny wersją scalanej gałęzi, w przebazowaniu.

```nurt example
git.resolve "/home/user/project" action: resolve path: "/home/user/project/assets/logo.png" take: theirs
git.rebase "/home/user/project" action: continue
```

Cofnij rozstrzygnięcie: znaczniki i etapy konfliktu wracają.

```nurt example
undo
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_NOT_FOUND` | `path` nie ma etapów konfliktu (`not_conflicted`). | Wymień konflikty: `git.resolve "<repo>" action: list`. |
| `E_MISSING_PARAM` | Brakuje `path`, nic nie wybrano (`nothing_selected`) albo `hunk` i `content` nie zostały podane razem (`hunk_and_content`). | Podaj `take`, `hunks` albo `hunk` z `content`. |
| `E_INVALID_VALUE` | Numer fragmentu, którego plik nie ma (`unknown_hunk`), `base` fragmentu bez bazy (`base_unavailable`), fragmenty wybrane dla pliku bez znaczników (`no_hunks`), fragment wybrany dwa razy (`duplicate_hunk`) albo nieznana strona (`unknown_side`). | Wymień fragmenty albo wybierz `ours`, `theirs` lub `both`. |
| `E_GIT_UNSUPPORTED` | Podmoduł, katalog lub błędne znaczniki (`unsupported_conflict`, `malformed_markers`), `both` dla pliku bez znaczników (`both_unsupported`) albo repozytorium typu bare (`bare`). | Rozstrzygnij plik ręcznie i dodaj go do poczekalni przez `git.stage` albo wybierz stronę przez `take`. |
| `E_ARG` | `path` nie jest plikiem wewnątrz drzewa roboczego (`invalid_path`). | Podaj bezwzględną ścieżkę pliku w konflikcie wewnątrz drzewa roboczego. |
| `E_GIT_LOCKED` | Istnieje `index.lock`. | Poczekaj na inny proces Git albo usuń plik blokady. |
| `E_STALE` | Plik lub indeks zmienił się po zaplanowaniu wywołania. | Powtórz wywołanie. |

<a id="related"></a>

## Powiązane

`git.merge`, `git.rebase`, `git.stage`, `git.status`, `git.diff`, `undo`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
