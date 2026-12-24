---
command: convert
group: text
summary: Konwertuje kodowanie tekstu, zakończenia wierszy lub znacznik kolejności bajtów plików.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/convert.md -->
<!-- Responsibility:   Documents convert.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# convert

<a id="synopsis"></a>

## Składnia

```text
convert <path>... [name: value]...
```

<a id="description"></a>

## Opis

`convert` przepisuje pliki tekstowe w innym kodowaniu, z innymi zakończeniami
wierszy albo z dodanym lub usuniętym znacznikiem kolejności bajtów (BOM).
Należy podać co najmniej jeden z parametrów `encoding`, `line_ending` i `bom`.

Kodowanie i zakończenia wierszy każdego pliku są wykrywane tak jak w `read`;
kodowania inne niż UTF-8 i UTF-16 są rozpoznawane na podstawie listy z klucza
konfiguracji `text.legacy_encodings`. Cała konwersja jest sprawdzana przed
zmianą jakiegokolwiek pliku: znak, którego kodowanie docelowe nie potrafi
przedstawić, kończy się błędem `E_ENCODING` ze ścieżką, wierszem i kolumną
znaku, a żaden plik nie jest zapisywany. Plik, który ma już żądaną postać, nie
jest zapisywany i jest zgłaszany jako `unchanged`. Tak samo plik, którego bajty
są w żądanym kodowaniu takie same: tekst ze znaków ASCII jest tym samym plikiem
w UTF-8 i w `windows-1250`, więc nie powstaje dla niego żadna operacja.

`line_ending` konwertuje każde zakończenie wiersza, także w plikach z mieszanymi
zakończeniami; brakujące zakończenie wiersza na końcu pliku pozostaje
brakujące. Bez `bom` plik, który zachowuje kodowanie, zachowuje swój znacznik
kolejności bajtów, plik skonwertowany do UTF-16 go otrzymuje, a plik
skonwertowany do dowolnego innego kodowania jest zapisywany bez niego. Znacznik
kolejności bajtów istnieje tylko w UTF-8 i UTF-16.

W postaci źródła każda ścieżka musi wskazywać plik tekstowy. W postaci etapu
wejściowe rekordy `entry` wskazują pliki; rekordy katalogów i innych wpisów,
które nie są zwykłymi plikami, są pomijane, a pliki o zawartości binarnej są
pomijane i liczone w `binary_skipped`. Ścieżka podana dwa razy jest
konwertowana jeden raz.

Konwersja, która zmienia tekst, na przykład zakończenia wierszy, pokazuje różnicę
w rekordzie `change` tak jak `edit`: `diff` zawiera fragmenty, najwyżej
`report.diff_max_hunks`, a `added` i `removed` liczą wiersze całej różnicy.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `list<path>` | brak | Pliki do skonwertowania w postaci źródła. |
| `encoding` | `text` | brak | Kodowanie docelowe, na przykład utf-8 lub windows-1250. |
| `line_ending` | `enum(lf\|crlf\|cr\|keep)` | `keep` | Docelowe zakończenie wiersza albo keep, aby pozostawić zakończenia wierszy bez zmian. |
| `bom` | `bool` | brak | Dodaje lub usuwa znacznik kolejności bajtów. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none`, `entry` | `effect` |

Rekord `effect` ma jedną zmianę `change` na każdy skonwertowany plik z polami
`encoding_before`, `encoding_after`, `line_ending_before`, `line_ending_after`,
`bom_before`, `bom_after`, `size_before` i `size_after`.

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `local` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |

Wpisy szczególne: `encoding_changed` i `line_ending_changed` z wartościami
przed zmianą i po niej w `detail`, `bom_changed` z `added` lub `removed`,
`unchanged` dla plików już w żądanej postaci, `binary_skipped` oraz
`nothing_matched` dla pustego wejścia.

<a id="examples"></a>

## Przykłady

Konwersja pliku Windows-1250 z zakończeniami wierszy CRLF do UTF-8 z LF.

```nurt example
convert "/srv/legacy/notes.txt" encoding: "utf-8" line_ending: lf
```

```text expected
OK convert · 1 file · 412b → 398b · undo 31
  /srv/legacy/notes.txt    412b → 398b  a1b2c3d4 → e5f6a7b8
notable
  ! encoding_changed  /srv/legacy/notes.txt  windows-1250 -> utf-8
  ! line_ending_changed  /srv/legacy/notes.txt  crlf -> lf
```

Konwersja zakończeń wierszy wymienionych skryptów na CRLF.

```nurt example
find "/srv/app/scripts" glob: "*.cmd" type: file |> convert line_ending: crlf
```

```text expected
OK convert · 1 file · 96b → 102b · undo 32
  /srv/app/scripts/build.cmd    96b → 102b  0f1e2d3c → 4b5a6978
notable
  ! line_ending_changed  /srv/app/scripts/build.cmd  lf -> crlf
  - unchanged  /srv/app/scripts/test.cmd  the written content is identical to the existing content
```

Usunięcie znacznika kolejności bajtów z pliku CSV.

```nurt example
convert "/srv/app/data.csv" bom: false
```

```text expected
OK convert · 1 file · 2.4kib → 2.4kib · undo 33
  /srv/app/data.csv    2.4kib → 2.4kib  5c6d7e8f → 9a0b1c2d
notable
  ! bom_changed  /srv/app/data.csv  removed
```

Konwersja pliku w stronie kodowej DOS 852, z `ibm852` w
`text.legacy_encodings`, do UTF-8.

```nurt example
convert "/srv/dos/menu.txt" encoding: "utf-8"
```

Znak, którego Latin-2 nie potrafi przedstawić, zatrzymuje konwersję.

```nurt example
convert "/srv/app/notes.txt" encoding: "iso-8859-2"
```

```text expected
ERROR convert · E_ENCODING · character `→` (U+2192) at line 2, column 8 cannot be represented in `iso-8859-2` · fix: convert "/srv/app/notes.txt" encoding: "utf-8"
  location /srv/app/notes.txt:2:8
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Brak `path` w postaci źródła albo brak każdego z `encoding`, `line_ending` i `bom`. | Podaj pliki i postać, do której mają zostać skonwertowane. |
| `E_PARAM_CONFLICT` | `path` podano w postaci etapu. | Usuń `path` albo rozpocznij potok od `convert`. |
| `E_UNKNOWN_VALUE` | `encoding` lub `line_ending` ma nieznaną wartość. | Użyj wymienionego kodowania lub zakończenia wiersza. |
| `E_INVALID_VALUE` | `bom: true` dla kodowania bez znacznika kolejności bajtów (`problem: bom_not_supported`) albo ścieżka, która nie jest zwykłym plikiem (`problem: not_a_file`). | Usuń `bom` albo skonwertuj pliki katalogu za pomocą `find ... type: file \|> convert`. |
| `E_ENCODING` | Plik jest niepoprawny w wykrytym kodowaniu albo znaku nie można przedstawić w kodowaniu docelowym; `details` podają `character`, `line`, `column` i `byte`. | Skonwertuj do `utf-8` albo usuń znak. |
| `E_BINARY` | Ścieżka postaci źródła ma zawartość binarną. | Podawaj wyłącznie pliki tekstowe. |
| `E_LIMIT` | Plik jest większy niż limit plików tekstowych. | Konwertuj mniejsze pliki. |
| `E_STALE` | Plik zmienił się po sporządzeniu planu. | Powtórz wywołanie. |
| `E_NOT_FOUND` | Pliku nie można odczytać ani zapisać. | Sprawdź ścieżkę i jej uprawnienia. |
| `E_PERMISSION` | Pliku nie można odczytać ani zapisać. | Sprawdź ścieżkę i jej uprawnienia. |
| `E_IO` | Pliku nie można odczytać ani zapisać. | Sprawdź ścieżkę i jej uprawnienia. |

<a id="related"></a>

## Powiązane

`read ... encoding:` odczytuje plik w podanym kodowaniu. `write`, `replace`,
`insert` i `edit` zachowują kodowanie i zakończenia wierszy pliku; `convert`
jest jawnym sposobem ich zmiany. `undo` przywraca poprzednią zawartość.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
