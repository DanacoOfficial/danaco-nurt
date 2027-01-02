---
command: edit
group: core
summary: Stosuje listę zmian do jednego pliku, wszystkie albo żadną.
since: 0.1.0
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/edit.md -->
<!-- Responsibility:   Documents edit.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# edit

<a id="synopsis"></a>

## Składnia

```text
edit <path> <changes> [name: value]...
```

<a id="description"></a>

## Opis

`edit` stosuje listę zmian do jednego pliku tekstowego jako jedną operację:
albo każda zmiana zostaje zastosowana, albo plik nie zostaje zmieniony. Zmiana
jest mapą jednego z trzech rodzajów:

| Zmiana | Klucze | Skutek |
|---|---|---|
| zastąpienie | `replace` (tekst lub wyrażenie regularne), `with` oraz opcjonalnie `occurrence`, `whole_word`, `whitespace`, `on_missing`, `expect` | zastępuje dopasowania wzorca, tak jak `replace` |
| wstawienie | `insert` (tekst) oraz opcjonalnie `line` i `position` | wstawia wiersze przed `line` lub po nim, albo na początku (`start`) lub na końcu (`end`) pliku, tak jak `insert` |
| usunięcie | `delete_lines` (zakres lub numer wiersza) | usuwa wiersze zakresu |

Przyjmowane są nazwy, których inne narzędzia używają dla obu tekstów
zastąpienia: `old`, `old_string`, `old_str`, `old_text`, `search` i `find`
zamiast `replace` oraz `new`, `new_string`, `new_str`, `new_text`
i `replacement` zamiast `with`, także we własnej mapie pod
`replace`. Obok nazwy tekstu szukanego `replace` jest nowym tekstem:
`{find: "a", replace: "b"}`. Listę można zapisać bez nazwy, jako drugi argument.

Każda zmiana jest lokalizowana w pliku w postaci sprzed edycji: numery wierszy
i dopasowania zmiany odnoszą się do oryginalnego tekstu, a nigdy do tekstu
pozostawionego przez zmiany wymienione wcześniej. Wstawienia w tym samym
miejscu zachowują kolejność listy, a wstawienie w wierszu, w którym zaczyna się
usunięcie, poprzedza to usunięcie, więc `{delete_lines: a..b}` razem z
`{insert: …, line: a, position: before}` zastępuje wiersze od `a` do `b`.
Zmiany o nakładających się zakresach są odrzucane, zanim cokolwiek zostanie
zapisane.

`whitespace` i `on_missing` polecenia dotyczą zastąpień bez własnej wartości.
`expect` polecenia dotyczy każdego zastąpienia bez własnego `expect`.

Zastąpienie, które nie ma własnego `expect`, żadnego z polecenia ani
`occurrence`, wymaga dokładnie jednego dopasowania, tak jak `expect: 1`. Gdy
wzorzec dopasowuje się kilka razy, wywołanie kończy się błędem `E_ASSERT`,
niczego nie zmienia i wymienia miejsca dopasowań oraz dwie gotowe poprawki:
to samo zastąpienie z `expect: N`, gdzie N jest liczbą znalezionych
dopasowań, i to samo zastąpienie z `occurrence: 1`. `expect: N` zastępuje N
dopasowań, a `occurrence` zastępuje to jedno dopasowanie, które wskazuje. Przy
`on_missing: skip` zastąpienie bez dopasowań jest nadal akceptowane.

Zastąpienie, które z `on_missing: skip` niczego nie dopasowuje, jest
zgłaszane jako `nothing_matched` wraz ze swoim numerem. Lista zmian, która
pozostawia tekst bez zmian, niczego nie zapisuje i jest zgłaszana jako
`unchanged`.

Plik zachowuje swoje kodowanie, znacznik kolejności bajtów i zakończenia
wierszy; wstawione i zastąpione wiersze przyjmują zakończenia wierszy pliku.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `path` | wymagany | Plik do zmiany. |
| `changes` | `list<map<any>>` | wymagany | Zmiany: replace i with (przyjmowane są też old i new), insert z line i position albo delete_lines. |
| `expect` | `range` | brak | Oczekiwana liczba zastąpień każdej zmiany; zmiana bez expect i occurrence wymaga dokładnie jednego dopasowania. |
| `if_match` | `text` | brak | Oczekiwany etag pliku. |
| `whitespace` | `enum(exact\|trailing\|indent\|normalize)` | `normalize` | Tolerancja różnic w białych znakach. |
| `on_missing` | `enum(skip\|error)` | `error` | Zachowanie, gdy zmiana niczego nie dopasowuje: błąd E_NO_MATCH albo pominięcie z uwagą nothing_matched. |
| `validate` | `enum(off\|warn\|reject)` | `reject` | Wycofuje zmiany, które dodają nowy błąd składni do znanego formatu. |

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

<a id="examples"></a>

## Przykłady

Zmiana wartości i dodanie wiersza po niej:

```nurt example
edit "/home/user/app/config.toml" changes: [{replace: "debug = true", with: "debug = false"}, {insert: "log = \"info\"", line: 2, position: after}]
```

```json fs-before
{ "format": "nurt-fs-snapshot/1", "entries": [
  { "path": "/home/user/app/config.toml", "type": "file", "content_utf8": "[server]\ndebug = true\nport = 8080\n" }
] }
```

Zastąpienie wierszy od 2 do 4 jednym wierszem:

```nurt example
edit "/home/user/app/util.py" changes: [{delete_lines: 2..4}, {insert: "    return a + b", line: 2, position: before}]
```

```json fs-before
{ "format": "nurt-fs-snapshot/1", "entries": [
  { "path": "/home/user/app/util.py", "type": "file", "content_utf8": "def add(a, b):\n    total = a + b\n    print(total)\n    return total\n" }
] }
```

Podniesienie wersji poprawki, gdy istnieje dokładnie jeden wiersz wersji:

```nurt example
edit "/home/user/app/Cargo.toml" changes: [{replace: /version = "(\d+)\.(\d+)\.\d+"/, with: "version = \"$1.${2}.3\"", occurrence: 1}] expect: 1
```

```json fs-before
{ "format": "nurt-fs-snapshot/1", "entries": [
  { "path": "/home/user/app/Cargo.toml", "type": "file", "content_utf8": "version = \"1.4.2\"\nedition = \"2024\"\n" }
] }
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_INVALID_VALUE` | zmiana nie ma rodzaju albo ma ich kilka, ma nieznany klucz lub nakłada się na inną zmianę | popraw zmianę albo połącz nakładające się zmiany |
| `E_OUT_OF_RANGE` | wiersz leży poza plikiem albo zastąpienie z `on_missing: error` wskazuje wystąpienie powyżej liczby swoich dopasowań | podaj wiersz od 1 do liczby wierszy albo mniejsze `occurrence` |
| `E_MISSING_PARAM` | zastąpienie nie ma `with` albo wstawienie przed wierszem lub po nim nie ma `line` | dodaj klucz albo użyj `position: start` lub `end` |
| `E_ASSERT` | liczba dopasowań zastąpienia jest poza `expect` albo nie jest równa jeden, gdy zastąpienie nie ma ani `expect`, ani `occurrence` | rozszerz wzorzec, ustaw `occurrence` albo ustaw `expect` na liczbę dopasowań, aby zastąpić je wszystkie |
| `E_NO_MATCH` | zastąpienie niczego nie dopasowuje, a `on_missing` ma wartość `error` | odczytaj bieżący tekst i podaj istniejący fragment |
| `E_REGEX` | wyrażenie regularne lub szablon jest nieprawidłowe | popraw wzorzec albo szablon |
| `E_STALE` | plik zmienił się od odczytu albo nie ma znacznika `if_match` | odczytaj plik ponownie i powtórz edycję |
| `E_ENCODING` | kodowanie pliku nie może przedstawić nowego tekstu | najpierw przekonwertuj plik poleceniem `convert` |
| `E_BINARY` | plik jest binarny | edytuj tylko pliki tekstowe |
| `E_ROLLED_BACK` | edycja dodała błąd składni, a `validate` ma wartość `reject` | popraw zmiany albo przekaż `validate: warn` |

<a id="related"></a>

## Powiązane

`replace`, `insert`, `write`, `patch`, `read`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
