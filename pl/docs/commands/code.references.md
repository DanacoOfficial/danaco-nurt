---
command: code.references
group: code
summary: Znajduje odwołania do symbolu w danym położeniu albo o nazwie podanej w symbol, w pliku lub katalogu projektu, albo do każdego symbolu z wejścia.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/code.references.md -->
<!-- Responsibility:   Documents code.references.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# code.references

<a id="synopsis"></a>

## Składnia

```text
code.references <path> [name: value]...
symbol |> code.references [name: value]...
```

<a id="description"></a>

## Opis

Znajduje odwołania do identyfikatora w danym położeniu pliku `path` (`line`
i `column`) albo do definicji wskazanej przez `symbol` w pliku `path` lub pod
katalogiem `path`. W postaci etapu każdy wejściowy rekord
`symbol` jest celem, w położeniu jego nazwy.

Najpierw odpowiada serwer języka. Przy `source: auto` bez użytecznego serwera
analiza składniowa znajduje wystąpienia nazwy w kodzie w plikach projektu
w tym samym języku; wystąpienia w komentarzach i ciągach znaków nie są
odwołaniami. Wynik zawiera wtedy notatkę `semantic_fallback` z przyczyną.

Każde odwołanie ma rolę:

| Rola | Znaczenie |
|---|---|
| `definition` | Definicja symbolu. |
| `import` | Wiersz importu lub dołączenia. |
| `test` | Użycie w pliku testowym (`tests/`, `test_*.py`, `*_test.go`, `*.spec.ts` i podobne). |
| `reference` | Każde inne użycie. |

Rekordy nie zawierają powtórzeń i są uporządkowane według ścieżki, wiersza
i kolumny; liczba rekordów każdej roli jest liczbą tej roli.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `path` | wymagany | Plik źródłowy w postaci źródła albo katalog projektu, gdy podano `symbol`: przy katalogu `symbol` jest wymagany, celem jest plik poniżej katalogu, który definiuje symbol, a katalog jest korzeniem projektu, chyba że podano `root`. Bez `language` przeszukiwany jest każdy plik, którego język wynika z rozszerzenia, w jego własnym języku. |
| `line` | `int` | brak | Wiersz symbolu, liczony od 1. |
| `column` | `int` | brak | Kolumna symbolu, liczona od 1. |
| `symbol` | `text` | brak | Nazwa symbolu, opcjonalnie kwalifikowana jako Container.name, zamiast położenia. |
| `include_definition` | `bool` | `true` | Uwzględnia definicję wśród odwołań. |
| `scope` | `enum(project\|file)` | `project` | Przeszukuje cały projekt albo tylko plik. |
| `language` | `text` | `"auto"` | Język programowania; auto wykrywa go na podstawie rozszerzenia pliku. |
| `root` | `path` | wykrywany na podstawie położenia pliku | Katalog główny projektu dla serwera języka. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| `source` | `none` | `reference` |
| `stage` | `symbol` | `reference` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `language_server` |
| Rozwiązanie zapasowe | `builtin` |

<a id="examples"></a>

## Przykłady

Znalezienie każdego odwołania do funkcji.

```nurt example
code.references "/srv/app/src/shapes.py" symbol: "scale"
```

Wyświetlenie użyć symbolu w plikach testowych.

```nurt example
code.references "/srv/app/src/shapes.py" symbol: "scale" include_definition: false |> filter role == "test"
```

Znalezienie odwołań do każdej eksportowanej klasy katalogu.

```nurt example
code.symbols path: ["/srv/app/src"] kind: class exported_only: true |> code.references scope: project
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | W postaci źródła nie podano ani `line`, ani `symbol`. | Podaj `line` lub `symbol`. |
| `E_INVALID_VALUE` | `scope`, `source` lub położenie jest niepoprawne. | Sprawdź parametry. |
| `E_TYPE` | Rekord wejściowy nie jest rekordem `symbol`. | Przekaż potokiem wynik `code.symbols` lub `code.definition`. |
| `E_SYMBOL_NOT_FOUND` | `symbol` nie ma definicji w pliku ani poniżej katalogu podanego w `path`. | Sprawdź nazwę za pomocą `code.symbols`. |
| `E_SYMBOL_AMBIGUOUS` | `symbol` ma w pliku kilka definicji albo jest zdefiniowany w kilku plikach poniżej katalogu podanego w `path`. | Zakwalifikuj nazwę jako `Container.name`, podaj `line` i `column` albo podaj ścieżkę pliku. |
| `E_UNSUPPORTED_LANGUAGE` | Potrzebna jest analiza składniowa, a dla pliku nie ma dostępnej gramatyki albo żaden plik poniżej katalogu podanego w `path` nie ma znanego języka. | Podaj `language`. |
| `E_EXTERNAL_MISSING` | Przy `source: lsp` dla języka nie ma dostępnego serwera. | Zainstaluj serwer wskazany w `fix`. |
| `E_EXTERNAL_FAILED` | Przy `source: lsp` serwer zakończył się awarią. | Zobacz komunikat serwera. |
| `E_TIMEOUT` | Przy `source: lsp` serwer nie odpowiedział w czasie `code.timeout`. | Zwiększ `code.timeout` albo użyj `source: auto`. |

<a id="related"></a>

## Powiązane

`code.definition`, `code.call_hierarchy`, `code.rename`, `code.symbols`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
