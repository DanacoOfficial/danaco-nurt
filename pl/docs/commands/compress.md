---
command: compress
group: archive
summary: Kompresuje pliki osobno za pomocą gzip, zstd, xz, bzip2 lub lz4.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/compress.md -->
<!-- Responsibility:   Documents compress.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# compress

<a id="synopsis"></a>

## Składnia

```text
compress <path>... [name: value]...
```

<a id="description"></a>

## Opis

`compress` zapisuje skompresowaną postać każdego pliku obok niego. Nazwa wyniku
jest nazwą pliku z dopisanym rozszerzeniem algorytmu: `.gz`, `.zst`, `.xz`,
`.bz2` lub `.lz4`. Nazwa, która ma już to rozszerzenie, jest rozszerzana ponownie,
więc `data.tar` staje się `data.tar.gz`.

Każdy plik jest osobnym strumieniem; aby spakować kilka plików do jednego
archiwum, należy użyć `archive.create`. Zawartość jest przesyłana strumieniowo
do pliku pośredniego transakcji, więc zużycie pamięci nie zależy od rozmiaru
pliku. Strumienie zstd i lz4 zawierają sumę kontrolną zawartości.

Przy `keep: false` źródła są usuwane w tej samej transakcji, po zapisaniu
każdego wyniku. Niepowodzenie pozostawia źródła na miejscu.

Istniejący wynik kończy się błędem `E_EXISTS` przed wprowadzeniem jakiejkolwiek
zmiany; polecenie nigdy nie nadpisuje pliku. W postaci etapu rekordy katalogów
i innych wpisów, które nie są zwykłymi plikami, są pomijane. Ścieżka podana
dwa razy jest kompresowana jeden raz.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `list<path>` | brak | Pliki do skompresowania w postaci źródła. |
| `format` | `enum(gzip\|zstd\|xz\|bzip2\|lz4)` | `gzip` | Format kompresji; algorithm jest przyjmowany jako synonim. |
| `keep` | `bool` | `true` | Zachowuje oryginalne pliki. |
| `level` | `int` | brak | Poziom kompresji algorytmu. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none`, `entry` | `effect` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `local` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |

Wpisy szczególne: `nothing_matched` dla pustego wejścia.

<a id="examples"></a>

## Przykłady

Skompresowanie pliku dziennika za pomocą gzip z jego zachowaniem.

```nurt example
compress "/srv/app/app.log"
```

```text expected
OK compress · 1 file · created 1 · undo 41
  /srv/app/app.log.gz  create  0 → 3.1kib  914de846
```

Skompresowanie dwóch plików za pomocą zstd na poziomie 19 i usunięcie oryginałów.

```nurt example
compress "/srv/app/a.csv" "/srv/app/b.csv" format: zstd level: 19 keep: false
```

```text expected
OK compress · 4 files · created 2 · deleted 2 · undo 42
  /srv/app/a.csv.zst  create  0 → 6.0kib  1c2d3e4f
  /srv/app/b.csv.zst  create  0 → 9.3kib  5a6b7c8d
  /srv/app/a.csv  delete  41.2kib → 0  9e8d7c6b
  /srv/app/b.csv  delete  63.8kib → 0  0a1b2c3d
```

Skompresowanie starych koszy katalogu za pomocą xz.

```nurt example
find "/srv/app/logs" glob: "*.log" type: file |> compress format: xz
```

```text expected
OK compress · 1 file · created 1 · undo 43
  /srv/app/logs/2026-01.log.xz  create  0 → 12.4kib  4e5f6a7b
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Postać źródła nie ma `path`. | Podaj pliki do skompresowania albo przekaż rekordy `entry`. |
| `E_PARAM_CONFLICT` | `path` podano w postaci etapu. | Usuń `path` albo rozpocznij potok od `compress`. |
| `E_UNKNOWN_VALUE` | `format` nie nazywa żadnego obsługiwanego formatu. | Użyj jednego z `gzip`, `zstd`, `xz`, `bzip2`, `lz4`. |
| `E_INVALID_VALUE` | `level` jest poza zakresem algorytmu (`problem: level_out_of_range`) albo ścieżka postaci źródła nie jest zwykłym plikiem (`problem: not_a_file`). | Użyj poziomu z zakresu wskazanego w tabeli; pliki katalogu skompresuj za pomocą `find ... type: file \|> compress`. |
| `E_EXISTS` | Plik wyniku istnieje (`problem: output_exists`). | Usuń istniejący plik lub zmień jego nazwę. |
| `E_NOT_FOUND` | Plik nie istnieje. | Sprawdź ścieżkę. |
| `E_STALE` | Źródło zmieniło się po sporządzeniu planu. | Powtórz wywołanie. |
| `E_PERMISSION` | Pliku nie można odczytać albo wyniku nie można zapisać. | Sprawdź uprawnienia i wolne miejsce. |
| `E_IO` | Pliku nie można odczytać albo wyniku nie można zapisać. | Sprawdź uprawnienia i wolne miejsce. |
| `E_NO_SPACE` | Pliku nie można odczytać albo wyniku nie można zapisać. | Sprawdź uprawnienia i wolne miejsce. |
| `E_CANCELLED` | Wywołanie zostało anulowane albo osiągnęło limit czasu. | Powtórz wywołanie z dłuższym `timeout`. |
| `E_TIMEOUT` | Wywołanie zostało anulowane albo osiągnęło limit czasu. | Powtórz wywołanie z dłuższym `timeout`. |

<a id="related"></a>

## Powiązane

`decompress` odwraca działanie polecenia. `archive.create` pakuje kilka plików
do jednego archiwum. `read ... decompress: auto` odczytuje skompresowany plik
bez zapisywania jego zdekompresowanej postaci.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
