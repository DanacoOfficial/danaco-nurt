---
command: code.read
group: code
summary: Odczytuje definicję symbolu zamiast całego pliku.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/code.read.md -->
<!-- Responsibility:   Documents code.read.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# code.read

<a id="synopsis"></a>

## Składnia

```text
code.read <path> <symbol> [name: value]...
```

<a id="description"></a>

## Opis

Odczytuje definicję jednego nazwanego symbolu, funkcji, metody, klasy, struktury
lub stałej, zamiast całego pliku. Wynikiem są wiersze definicji, więc wywołanie
kosztuje rozmiar definicji, a nie rozmiar pliku.

`path` jest plikiem źródłowym albo katalogiem. Katalog jest przeszukiwany pod
kątem symbolu w plikach, które mają gramatykę, w kolejności ścieżek; `glob` i
`exclude` zawężają pliki, a katalogi zależności, kontroli wersji i pamięci
podręcznych są pomijane tak, jak pomija je `code.symbols`. `symbol` jest nazwą
(`push`) albo nazwą kwalifikowaną, której części są oddzielone `.` lub `::`
(`Stack.push`, `shapes::area`); nazwa kwalifikowana pasuje do definicji, której
kontener jest wskazanym kontenerem albo się nim kończy. `kind` zachowuje tylko
definicje jednego rodzaju.

Każda znaleziona definicja jest jednym rekordem `content`, zapisanym jak wynik
`read`: wiersze definicji z ich numerami, plik, zakres wierszy w `range`, liczba
wierszy pliku w `total_lines`, `etag` pliku, który przyjmuje `if_match` poleceń
zmieniających, oraz rekord `symbol` definicji w `symbols`. `context` dodaje tyle
wierszy przed definicją i po niej; `signature_only` daje wiersze sygnatury do
ciała, bez ciała.

Gdy nazwa ma kilka definicji, wszystkie są odczytywane, w kolejności ścieżek i
wierszy. Z `single: true` wywołanie wymienia je zamiast tego, jako rekordy
`symbol` z plikiem, wierszem, rodzajem i kontenerem, i niczego nie odczytuje;
lista jest wynikiem, a nie błędem, a jedną z definicji odczytuje się wtedy przez
jej nazwę kwalifikowaną albo przez plik jej rekordu.

Nazwa, która nie ma definicji, kończy się błędem `E_SYMBOL_NOT_FOUND`. Błąd
wymienia najbliższe nazwy, porównywane bez względu na wielkość liter, z odległością
edycyjną najwyżej 2, najbliższą najpierw, a potem w porządku alfabetycznym, a `fix`
jest wywołaniem z najbliższą nazwą.

Definicje są znajdowane przez analizę składniową, tak jak znajdują je
`code.symbols` i `code.outline`. Plik bez wbudowanej gramatyki jest przekazywany
do serwera języka, gdy `source` na to pozwala i serwer jest dostępny. Atrybuty,
dekoratory i komentarze dokumentacyjne nad definicją są jej częścią tylko wtedy,
gdy gramatyka języka czyni je jej częścią; użyj `context`, aby je odczytać.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `path` | wymagany | Plik źródłowy albo katalog, którego pliki są przeszukiwane pod kątem symbolu. |
| `symbol` | `text` | wymagany | Nazwa symbolu albo nazwa kwalifikowana, taka jak Class.method lub module::function. |
| `kind` | `enum(function\|method\|class\|struct\|interface\|enum\|variable\|constant\|field\|module\|type\|macro\|any)` | `any` | Rodzaj symbolu. |
| `context` | `int` | `0` | Wiersze odczytywane przed definicją i po niej. |
| `signature_only` | `bool` | `false` | Odczytuje sygnaturę definicji bez jej ciała. |
| `single` | `bool` | `false` | Gdy nazwa ma kilka definicji, wymienia je jako rekordy symbol zamiast odczytywać wszystkie. |
| `glob` | `glob` | `"**"` | Tylko pliki katalogu, których ścieżka pasuje do tego wzorca. |
| `exclude` | `list<glob>` | `[]` | Ścieżki katalogu do pominięcia, w składni gitignore. |
| `source` | `enum(auto\|lsp\|syntax)` | `auto` | Serwer języka, analiza składniowa albo serwer, gdy jest dostępny. |
| `language` | `text` | `"auto"` | Język programowania; auto wykrywa go z rozszerzeń plików. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `content`, `symbol` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |
| External use | `language_server`; Używa serwera języka dla plików bez gramatyki, gdy jest zainstalowany; analiza składniowa obsługuje każdy plik, który ma gramatykę. |

<a id="examples"></a>

## Przykłady

Odczytanie jednej metody według jej nazwy kwalifikowanej.

```nurt example
code.read "/home/user/app/src/stack.py" "Stack.push"
```

Odczytanie funkcji z dwoma wierszami wokół niej.

```nurt example
code.read "/home/user/app/src/lib.rs" "total" context: 2
```

Odczytanie sygnatury każdej funkcji o nazwie `parse` w katalogu, bez ciał.

```nurt example
code.read "/home/user/app/src" "parse" kind: function signature_only: true glob: "**/*.go"
```

Wymienienie definicji nazwy zamiast ich odczytywania.

```nurt example
code.read "/home/user/app/src" "run" single: true
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Nie podano `path` ani `symbol`. | Podaj oba. |
| `E_SYMBOL_NOT_FOUND` | Żadna definicja nie ma tej nazwy; błąd wymienia najbliższe nazwy. | Użyj jednej z wymienionych nazw albo wymień symbole za pomocą `code.outline` lub `code.symbols`. |
| `E_UNSUPPORTED_LANGUAGE` | Plik nie ma gramatyki, a żaden serwer języka nie odpowiedział. | Podaj `language` albo zainstaluj serwer. |
| `E_INVALID_VALUE` | `symbol` jest pusty, `kind` jest nieznany albo `context` jest ujemny. | Popraw wartość. |
| `E_NOT_FOUND` | Plik lub katalog nie istnieje. | Sprawdź ścieżkę. |
| `E_ENCODING` | Plik nie jest tekstem UTF-8. | Odczytaj jego wiersze za pomocą `read`. |
| `E_LIMIT` | Plik jest większy niż `code.file_bytes_max`. | Podnieś limit. |
| `E_EXTERNAL_MISSING` | `source: lsp`, a nie ma serwera dla języka. | Zainstaluj serwer albo użyj `source: syntax`. |

<a id="related"></a>

## Powiązane

`read symbol:`, `code.outline`, `code.symbols`, `code.definition`,
`code.edit`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
