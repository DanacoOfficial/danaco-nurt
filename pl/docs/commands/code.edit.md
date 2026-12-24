---
command: code.edit
group: code
summary: Zmienia, wstawia lub usuwa definicję symbolu w jednym pliku.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/code.edit.md -->
<!-- Responsibility:   Documents code.edit.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# code.edit

<a id="synopsis"></a>

## Składnia

```text
code.edit <path> <symbol> action: <enum(replace_body|replace|insert_before|insert_after|add_member|remove)> [name: value]...
```

<a id="description"></a>

## Opis

Zmienia definicję wskazaną przez jej symbol, bez numerów wierszy i bez starego
tekstu definicji. Symbol wskazuje dokładnie jedną definicję w pliku: nazwę
(`push`) albo nazwę kwalifikowaną, której części są oddzielone `.` lub `::`
(`Stack.push`, `shapes::area`); `kind` i `line` odróżniają definicje jednej
nazwy. Kilka definicji kończy się błędem `E_AMBIGUOUS`: `candidates` są tym samym
wywołaniem z `line` każdej definicji, gotowym do uruchomienia, a `fix` jest
pierwszym z nich. Nazwa bez definicji kończy się błędem `E_SYMBOL_NOT_FOUND` i
wymienia najbliższe nazwy. Plik, którego język nie ma gramatyki, kończy się błędem
`E_UNSUPPORTED_LANGUAGE` i wymienia języki, które zgłasza `code.languages`.

`action` wybiera zmianę; `with` jest jej tekstem, który jest wcinany tak jak
otoczenie definicji, jednostką wcięcia pliku, i zachowuje własne wcięcie
względne:

| Działanie | Rezultat |
|---|---|
| `replace_body` | ciało funkcji lub metody jest zastępowane, a sygnatura zachowana; ciało w nawiasach klamrowych otrzymuje nowe wiersze między nawiasami, ciało z wcięciem (Python) otrzymuje je we wcięciu starego ciała |
| `replace` | cała definicja jest zastępowana przez `with`; pierwszy wiersz zajmuje miejsce początku definicji |
| `insert_before` | `with` jest wstawiane przed definicją oraz przed atrybutami i komentarzami dokumentacyjnymi nad nią, a pusty wiersz oddziela je od nich |
| `insert_after` | `with` jest wstawiane po definicji, a pusty wiersz oddziela je od definicji |
| `add_member` | `with` jest dodawane na końcu ciała klasy, struktury, wyliczenia, interfejsu lub modułu; pusty wiersz oddziela składową z kilku wierszy od poprzedniej składowej. W Rust funkcja podana dla `struct` lub `enum` trafia na koniec bloku `impl` typu, który zawiera jego pozostałe metody |
| `remove` | definicja, atrybuty i komentarze dokumentacyjne nad nią oraz jeden pusty wiersz wokół niej są usuwane; `with` nie jest podawane |

Plik jest zapisywany tak, jak zapisuje go `edit`, przez transakcję wykonawcy:
podgląd pokazuje zmianę, jedna operacja kosza ją przechowuje, a jedno `undo`
przywraca plik; plik jest zadeklarowany ze znacznikiem jednostki, z którym go
odczytano, a `if_match` lub zmiana wprowadzona w międzyczasie kończy się błędem
`E_STALE`. Zakończenia wierszy pliku są zachowywane: w pliku, którego wszystkie
wiersze kończą się `\r\n`, nowe wiersze też. Plik, który nie jest tekstem UTF-8,
kończy się błędem `E_ENCODING`; zmień go za pomocą `edit`. Ponieważ zmiana bierze
udział w transakcji, kilka wywołań, także innych poleceń, zapisanych w `steps` jest
zapisywanych i cofanych razem.

Po zmianie plik jest sprawdzany tak, jak sprawdza go `edit` (`validate`): zmiana,
która dodaje błąd składni, nie jest zapisywana. Wywołanie kończy się błędem
`E_ROLLED_BACK`, `cause` zawiera pozycję pierwszego nowego błędu, a plik pozostaje
bez zmian; błędy, które plik miał przed zmianą, nie są liczone.

Podgląd zawiera rekord `map` z `symbol`, `action`, `language`, `before`, czyli
wierszami definicji przed zmianą, oraz `after`, czyli wierszami zmienionej
definicji albo wstawionego tekstu po niej. Rekord `effect` ma te same wiersze w
`summary` jako `before_first`, `before_last`, `after_first` i `after_last`; usunięcie
nie ma `after_first` ani `after_last`, a `diff` zmiany pokazuje każdy fragment z jego
numerami wierszy.

Atrybuty (`#[...]`), dekoratory (`@...`) i komentarze dokumentacyjne (`///`) w
wierszach bezpośrednio nad definicją należą do niej dla `insert_before` i `remove`.
`replace` zastępuje samą definicję i zostawia te wiersze tam, gdzie są;
`replace_body` i `add_member` ich nie dotykają.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `path` | wymagany | Plik źródłowy symbolu albo, przy podanym `symbol`, katalog: używany jest plik w tym katalogu, który definiuje symbol. |
| `symbol` | `text` | wymagany | Nazwa symbolu albo nazwa kwalifikowana, taka jak Class.method lub module::function; musi wskazywać jedną definicję. |
| `action` | `enum(replace_body\|replace\|insert_before\|insert_after\|add_member\|remove)` | wymagany | Co zrobić: zastąpić ciało i zachować sygnaturę, zastąpić lub usunąć definicję, wstawić tekst przed nią lub po niej albo dodać składową na końcu jej ciała. |
| `with` | `text` | brak | Nowy tekst działania; nie podaje się z remove. Jest wcinany tak jak jego otoczenie. |
| `kind` | `enum(function\|method\|class\|struct\|interface\|enum\|variable\|constant\|field\|module\|type\|macro\|any)` | `any` | Rodzaj symbolu, aby odróżnić definicje jednej nazwy. |
| `line` | `int` | brak | Wiersz definicji, liczony od 1, aby odróżnić definicje jednej nazwy. |
| `if_match` | `text` | brak | Oczekiwany etag pliku. |
| `validate` | `enum(off\|warn\|reject)` | `reject` | Nie zapisuje zmiany, która dodaje nowy błąd składni. |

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
| Warunki odwracalności | Plik jest przywracany jednym undo. |

<a id="examples"></a>

## Przykłady

Zastąpienie ciała metody z zachowaniem jej sygnatury.

```nurt example
code.edit "/home/user/app/src/stack.py" "Stack.push" action: replace_body with: "self.items.append(item)\nreturn len(self.items)"
```

Dodanie metody na końcu klasy.

```nurt example
code.edit "/home/user/app/src/stack.py" "Stack" action: add_member with: "def peek(self):\n    return self.items[-1]"
```

Wstawienie funkcji po innej i usunięcie trzeciej w jednej transakcji.

```nurt example
steps {
    code.edit "/home/user/app/src/lib.rs" "total" action: insert_after with: "pub fn average(a: u32, b: u32) -> u32 {\n    total(a, b) / 2\n}"
    code.edit "/home/user/app/src/lib.rs" "legacy_total" action: remove
}
```

Zmiana drugiej z dwóch definicji jednej nazwy.

```nurt example
code.edit "/home/user/app/src/shapes.py" "area" action: replace_body with: "return self.width * self.height" line: 14
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Nie podano `path`, `symbol` ani `action`, albo brakuje `with` dla działania, które wymaga tekstu. | Podaj parametr. |
| `E_UNKNOWN_VALUE` | `action` nie jest jednym z sześciu działań. | Użyj wymienionego działania. |
| `E_PARAM_CONFLICT` | `with` podano z `action: remove`. | Usuń `with` albo użyj `action: replace`. |
| `E_SYMBOL_NOT_FOUND` | Żadna definicja nie ma tej nazwy; błąd wymienia najbliższe nazwy. | Użyj jednej z wymienionych nazw. |
| `E_AMBIGUOUS` | Nazwa ma kilka definicji; `candidates` wymienia jedno wywołanie dla każdej, z jej `line`. | Uruchom jednego z kandydatów albo zakwalifikuj nazwę. |
| `E_UNSUPPORTED_LANGUAGE` | Plik nie ma gramatyki. | Użyj `edit` dla plików języków, których `code.languages` nie wymienia. |
| `E_INVALID_VALUE` | `replace_body` definicji bez ciała albo `line` nie jest dodatni. | Użyj `replace` albo podaj dodatni wiersz. |
| `E_NO_MATCH` | `add_member` funkcji do typu Rust bez bloku `impl`, który ma metody. | Dodaj blok `impl` przez `insert_after`. |
| `E_ROLLED_BACK` | Zmiana dodaje błąd składni; plik pozostaje bez zmian. | Popraw `with` albo przekaż `validate: warn`. |
| `E_STALE` | Plik zmienił się po odczytaniu albo `if_match` się nie zgadza. | Uruchom wywołanie ponownie. |
| `E_ENCODING` | Plik nie jest tekstem UTF-8. | Zmień go za pomocą `edit`. |
| `E_NOT_FOUND` | Plik nie istnieje. | Sprawdź ścieżkę. |

<a id="related"></a>

## Powiązane

`code.read`, `code.rename`, `code.outline`, `edit`, `replace`, `insert`,
`undo`, `steps`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
