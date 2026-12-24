---
command: lines
group: core
summary: Produkuje wiersze pliku, zawartości wejścia lub wyjścia zakończonego uruchomienia.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/lines.md -->
<!-- Responsibility:   Documents lines.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# lines

<a id="synopsis"></a>

## Składnia

```text
lines <path> [<range>]
entry|content|exec |> lines [<range>]
```

<a id="description"></a>

## Opis

`lines` produkuje jeden rekord `line` na każdy wiersz pliku tekstowego. Postać
źródłowa odczytuje wskazany plik; kodowanie jest wykrywane, więc UTF-16 oraz
starsze kodowania, takie jak Windows-1250, są dekodowane. Postać etapu
odczytuje pliki z rekordów wejściowych `entry` oraz tekst z rekordów
wejściowych `content`; wpisy katalogów są pomijane, a pliki binarne są
pomijane i zliczane (uwaga `binary_skipped`). Rekord `exec`, wynik `run`, daje
wiersze pliku swojego standardowego wyjścia (`stdout_file`) albo wyjścia
połączonego (`output_file`), więc `run ["git", "log", "--oneline"] cwd:
"/srv/app" |> lines |> first 5` odczytuje wyjście programu jako rekordy. Po
`run` dozwolone są etapy `lines`, `parse` i `split` obok `assert`, `filter`,
`select`, `first`, `last`, `skip`, `count`, `sort` i `group`.

Tekst odpowiedzi ma kolumny `no` i `text`, a ścieżka pliku jest podana raz nad
tabelą (`path  /srv/app/notes.txt`); wiersze kilku plików zachowują kolumnę
`path`. Pozostałe pola rekordu `line` (`line_ending`, `etag`, `start`, `end`,
`encoding`) są częścią rekordu w formacie `json`, a w tekście pojawiają się przy
`verbosity: detailed` albo gdy parametr wywołania `fields` je wymienia.

Wiersz kończy się znakiem przesunięcia wiersza (line feed), który może być
poprzedzony znakiem powrotu karetki; tekst ze znakami powrotu karetki i bez
przesunięcia wiersza jest dzielony na znakach powrotu karetki. Ostatni wiersz
bez zakończenia jest wierszem, a końcowe zakończenie wiersza nie rozpoczyna
kolejnego wiersza, więc pusty plik nie ma wierszy.

`range` wybiera wiersze według numerów liczonych od 1; wiersze za końcem pliku
nie są produkowane. Wiersze rekordu `content` zachowują numery z pliku, więc
`read … lines: 10..20 |> lines` numeruje je od 10, a
`read … lines: [10..20, 1..2] |> lines` numeruje wiersze każdego zakresu od
jego pierwszego wiersza.

Gdy reszta programu używa tylko pierwszych rekordów `lines` (`first 5` albo
limit strony wywołania) i nie potrzebuje znacznika encji, `lines` pliku UTF-8
czyta tylko początek pliku, do używanych wierszy i jeszcze jednego, a odpowiedź
może zawierać więcej wierszy, niż jest używanych. Plik 50 MiB daje wtedy swoje
pierwsze wiersze od razu, jak `read … lines: 1..3`. Plik w innym kodowaniu,
program, po którym następuje zmiana, i plik, który kończy się w odczytanych
bajtach, są czytane w całości.

`start` i `end` są przesunięciami bajtowymi wiersza w pliku w postaci
zapisanej, bez zakończenia wiersza, także dla plików, które nie są w UTF-8.
Są pomijane w rekordach `content` zawierających jeden lub kilka zakresów
wierszy.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `path` | wymagany | Plik do odczytu w postaci źródłowej. |
| `range` | `range` | `all` | Zakres wierszy. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| `source` | `none` | `line` |
| `stage` | `entry`, `content`, `exec` | `line` |

Pola `line`: `path`, `no`, `text` (bez zakończenia wiersza),
`line_ending` (`lf`, `crlf`, `cr` lub `none`), `etag`, `start`, `end`,
`encoding`.

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |

<a id="examples"></a>

## Przykłady

Wyświetlenie drugiego i trzeciego wiersza pliku.

```nurt example
lines "/home/user/app/notes.txt" 2..3
```

```text expected
/home/user/app/notes.txt:2: beta
/home/user/app/notes.txt:3: gamma
```

Podział wierszy odczytanych przez `read` z zachowaniem numerów wierszy pliku.

```nurt example
read "/home/user/app/notes.txt" lines: 3..4 |> lines
```

```text expected
/home/user/app/notes.txt:3: gamma
/home/user/app/notes.txt:4: delta
```

Wyświetlenie pierwszego wiersza każdego znalezionego pliku tekstowego.

```nurt example
find "/home/user/app" glob: "*.txt" |> lines 1
```

Odpowiedź, która pomija wiersze, zawiera `more: next` w pierwszym wierszu oraz
pole `continuation`; polecenie `next` zwraca kolejną część bez ponownego
uruchamiania polecenia.

```text
OK lines · shown 50 · more: next
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Brak pliku w postaci źródłowej. | Podaj `path`. |
| `E_INVALID_VALUE` | Granica `range` jest mniejsza niż 1. | Numeruj wiersze od 1, jak w `1..20`. |
| `E_TYPE` | `range` nie jest zakresem albo rekord wejściowy nie jest ani `entry`, ani `content`. | Podaj zakres, taki jak `10..20`, albo przekaż rekordy plików. |
| `E_BINARY` | Plik postaci źródłowej ma zawartość binarną. | Dla plików binarnych użyj `read view: hex`. |
| `E_ENCODING` | Zawartość jest nieprawidłowa w wykrytym kodowaniu. | Odczytaj plik z `read encoding:` i przekonwertuj go poleceniem `convert`. |
| `E_LIMIT` | Plik jest większy niż limit tekstu. | Odczytaj zakres wierszy poleceniem `read lines:`. |
| `E_NOT_FOUND` | Plik nie istnieje. | Sprawdź ścieżkę. |
| `E_PATH_RELATIVE` | Podano ścieżkę względną bez katalogu bazowego. | Podaj ścieżkę bezwzględną albo ustaw opcję `base`. |

<a id="related"></a>

## Powiązane

`read`, `search`, `replace`, `insert`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
