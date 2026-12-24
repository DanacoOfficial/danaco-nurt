---
command: program.find
group: program
summary: Lokalizuje programy w PATH w kolejności, w jakiej rozwiązuje je system.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/program.find.md -->
<!-- Responsibility:   Documents program.find.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# program.find

<a id="synopsis"></a>

## Składnia

```text
program.find <name>... [name: value]...
```

<a id="description"></a>

## Opis

`program.find` rozwiązuje każdą nazwę w katalogach `PATH` w kolejności używanej przez system operacyjny i wyświetla jeden rekord `program_location` dla każdej nazwy, w kolejności argumentów. Rozpoczyna potok i nie przyjmuje wejścia. Powtórzone nazwy są zgłaszane jeden raz.

Nazwa, która się rozwiązuje, daje `found: true`, pierwszy pasujący plik w `path` oraz, z `all`, każde dopasowanie w `all_paths`. Nazwa, która się nie rozwiązuje, daje rekord z `found: false` i bez ścieżki; polecenie nie kończy się błędem. W systemie Windows rozszerzenia z `PATHEXT` są próbowane po kolei, a nazwy są porównywane bez uwzględniania wielkości liter; w systemie macOS nazwy są porównywane bez uwzględniania wielkości liter; w systemie Linux i innych systemach Unix porównanie jest dokładne i dopasowywane są tylko pliki z uprawnieniem do wykonania. Dowiązanie symboliczne w `PATH` wskazujące na inny program w `PATH` jest zgłaszane z polem `alias_of`.

Nazwa zawierająca separator ścieżki, taka jak `./tool` lub `bin/tool`, nie jest wyszukiwana w `PATH`; plik jest sprawdzany w podanej postaci, a nazwa względna względem katalogu bazowego żądania.

`program.find` czyta tylko katalogi `PATH`; nie buduje indeksu programów, chyba że `versions` ma wartość `true`. Z `versions` wersja pochodzi z indeksu programów: z bazy pakietów, wpisu aplikacji lub katalogu, a `version_source` wskazuje, które z `package`, `app` lub `catalog` ją podało. Zlokalizowany program, któremu te źródła nie dają wersji, jest pytany jednorazowo: uruchamia się go bez powłoki z argumentem `--version` (potem `-V`), z pustym wejściem, w pustym katalogu roboczym, z `LC_ALL=C`, z limitem 2 sekund i 4 KiB wyjścia, a pierwszy numer wersji z pierwszych 5 wierszy wyjścia to `version`, z `version_source: probe`. Programy, których `program.describe` nie uruchamia (`shutdown`, `reboot`, `dd`, `mkfs*`, nazwy z `run.irreversible_patterns` i pliki poza ścieżką wyszukiwania), nie są uruchamiane, a program, który nie wypisuje wersji, jej nie ma. Bez `versions` żaden program nie jest uruchamiany.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `list<text>` | wymagany | Nazwy programów. |
| `versions` | `bool` | `false` | Odczytuje wersję każdego zlokalizowanego programu. |
| `all` | `bool` | `false` | Wyświetla każde dopasowanie w all_paths. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| default | `none` | `program_location` |

Pola `program_location`: `name`, `found`, `path`, `all_paths`, `version`, `source` oraz dodatkowe pola `alias_of` i `version_source`, gdy mają zastosowanie.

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

Zlokalizowanie dwóch programów.

```nurt example
program.find "git" "rg"
```

```text expected
name  found  path
git   true   /usr/bin/git
rg    true   /usr/local/bin/rg
```

Zgłoszenie nazw, które nie są zainstalowane.

```nurt example
program.find "ffmpeg" "gs" "magick" |> filter found == false |> select name
```

Wyświetlenie zainstalowanej wersji każdego programu wraz z jej źródłem.

```nurt example
program.find "python3" "node" versions: true |> select name version version_source
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Nie podano nazwy. | Podaj co najmniej jedną nazwę programu. |
| `E_CANCELLED` | Wykonanie zostało anulowane w trakcie rozwiązywania nazw. | Uruchom polecenie ponownie. |

<a id="related"></a>

## Powiązane

`program.search`, `program.describe`, `program.catalog`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
