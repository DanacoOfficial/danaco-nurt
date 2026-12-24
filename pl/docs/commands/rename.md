---
command: rename
group: core
summary: Zmienia nazwy wpisów według wzorca lub na nową nazwę.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/rename.md -->
<!-- Responsibility:   Documents rename.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# rename

<a id="synopsis"></a>

## Składnia

```text
rename [<pattern>] [<with>] path: <path> (with: <text> | to: <text>) [name: value]...
entry |> rename [<pattern>] [<with>] (with: <text> | to: <text>) [name: value]...
```

<a id="description"></a>

## Opis

`rename` zmienia nazwę wpisów w obrębie ich katalogu; `move` zmienia katalog. Nowa nazwa jest podawana przez `to`, obliczane dla każdego rekordu wejściowego, lub wyprowadzana ze starej nazwy: tekstowy `pattern` zastępuje każde wystąpienie tekstu wartością `with`, a `pattern` w postaci wyrażenia regularnego zastępuje każde dopasowanie szablonem `with`, w którym `$1`, `${name}` i `$$` oznaczają odpowiednio grupę numerowaną, grupę nazwaną i znak dolara; każdy inny `$` jest błędem, z wyjątkiem wzorca bez grup, w którym jest dosłownym znakiem `$` (np. `${HOME}`). `to` i `with` wzajemnie się wykluczają.

Nowa nazwa jest pojedynczą nazwą: nazwa zawierająca `/`, `\`, nazwa pusta, `.` i `..` są odrzucane. Wpis, którego nowa nazwa jest równa starej, jest liczony jako `unchanged`.

`on_conflict` rozstrzyga, co dzieje się, gdy wpis o nowej nazwie istnieje: `error` kończy się błędem przed jakąkolwiek zmianą, `skip` zachowuje oba wpisy, `overwrite` zastępuje istniejący plik lub dowiązanie. Istniejący katalog nigdy nie jest zastępowany. Gdy nowa nazwa jest starą nazwą innego wpisu zmienianego w tym samym wywołaniu, ten wpis jest zmieniany najpierw; zmiany nazw tworzące cykl są odrzucane.

Na woluminie, który nie rozróżnia wielkości liter, zmiana nazwy zmieniająca tylko wielkość liter zmienia nazwę samego wpisu, a nowa nazwa różniąca się od innej istniejącej nazwy tylko wielkością liter jest konfliktem zgłaszanym jako `case_collision`.

`check_references: true` zgłasza wystąpienia całych słów starych nazw w innych plikach jako `references_left`, według tych samych reguł co `remove`; odczytywane są także pliki, którym zmieniono nazwę, pod kątem starych nazw pozostałych takich plików.

Wzorzec tekstowy, który jest całą nazwą jednego z wpisów, zmienia tylko wpisy o tej nazwie: `rename "calc.py" "kalk.py"` na katalogu zmienia nazwę `calc.py` i zostawia `test_calc.py`, które wymienia uwaga `unchanged`. Każdy inny wzorzec tekstowy zastępuje każde wystąpienie w każdej nazwie: `rename "calc" "kalk"` zmienia nazwy obu plików.

Rekord wpisu z `etag` musi nadal mieć ten znacznik jednostki; zmieniony wpis kończy się błędem `E_STALE` przed jakąkolwiek zmianą.

Wywołanie, które nie pasuje do żadnego celu, kończy się błędem `E_NO_MATCH` z komunikatem `matched 0 targets` i niczego nie zmienia. Celu nie ma, gdy wejście jest puste albo gdy `path` jest katalogiem, który nie zawiera żadnego pliku wybranego przez `glob` i `file_type`; celów nie ma też wtedy, gdy wzorzec nie występuje w żadnej nazwie. Nazwa, która nie zawiera wzorca, jest tylko liczona jako `unchanged`, dopóki inna nazwa go zawiera. Z `on_missing: skip` takie wywołanie kończy się powodzeniem, niczego nie zmienia i zgłasza `nothing_matched`. `to`, które nadaje wpisowi jego własną nazwę, jest `unchanged` i zgłasza `nothing_matched`; nie jest to błąd.

W postaci źródłowej nazwa wyprowadzona (`pattern` z `with`) zastosowana do katalogu w `path` zmienia nazwy plików, które katalog zawiera, znajdowanych tak, jak `replace` znajduje pliki swojego `in`: wybierają je `glob`, `file_type`, `hidden` i `gitignore`, domyślnie wszystkie pliki wszystkich poziomów z wyjątkiem wpisów ukrytych i katalogów systemów kontroli wersji, takich jak `.git`: przechodzi przez nie tylko `hidden: true`. Każdy plik zachowuje swój katalog; sam katalog zachowuje nazwę. Aby zmienić nazwę katalogu, nadaj mu nową nazwę za pomocą `to` albo przekaż jego rekord `entry` do postaci etapu.

| Godny uwagi kod | Znaczenie |
|---|---|
| `case_collision` | nowa nazwa różni się od istniejącej nazwy tylko wielkością liter na woluminie, który nie rozróżnia wielkości liter |
| `references_left` | inne pliki nadal wymieniają zmieniony wpis pod jego starą nazwą |
| `nothing_matched` | nic nie zostało przemianowane |

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `path` | wymagany | Wpis do zmiany nazwy w postaci źródłowej; z pattern i with katalog oznacza pliki, które zawiera. |
| `pattern` | `text \| regex` | none | Część nazwy do zastąpienia; używana z with. |
| `with` | `text` | jeden z `replacement` | Zastępnik wzorca w nazwie. |
| `to` | `text` | jeden z `replacement` | Nowa nazwa. |
| `on_conflict` | `enum(overwrite\|skip\|error)` | `error` | Zachowanie, gdy wpis o nowej nazwie istnieje. |
| `check_references` | `bool` | `false` | Zgłasza odwołania do starych nazw pozostałe po zmianie. |
| `on_missing` | `enum(skip\|error)` | `error` | Zachowanie, gdy żaden cel nie pasuje: błąd E_NO_MATCH albo zgłoszenie nothing_matched. |
| `glob` | `glob \| list<glob>` | `"**"` | Wzorce nazw plików w katalogu path. |
| `file_type` | `list<text>` | `[]` | Typy plików według rozszerzenia plików w katalogu path, takie jak go lub ts. |
| `hidden` | `bool` | `false` | Uwzględnia pliki ukryte i katalogi systemów kontroli wersji katalogu path. |
| `gitignore` | `bool` | `false` | Stosuje reguły plików .gitignore w katalogu path. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| `source` | `none` | `effect` |
| `stage` | `entry` | `effect` |

Rekord `effect` ma jedną zmianę `change` z akcją `rename` dla każdego przemianowanego wpisu, z `path` ustawionym na starą ścieżkę i `to` na nową ścieżkę, w kolejności wykonywania zmian nazw. Jego podsumowanie `summary` zlicza `renamed`, `overwritten`, `skipped` i `unchanged`.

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

Zmiana nazwy pliku:

```nurt example
rename path: "/home/user/draft.md" to: "final.md"
```

```text expected
rename: 1 target, renamed 1
```

Zastąpienie rozszerzenia w każdej wyświetlonej nazwie:

```nurt example
find "/home/user/photos" glob: "*.jpeg" |> rename ".jpeg" ".jpg"
```

Przepisanie dat w nazwach za pomocą szablonu wyrażenia regularnego:

```nurt example
list "/home/user/logs" |> rename /(\d{4})-(\d{2})-(\d{2})/ "$3.$2.$1"
```

Zastąpienie rozszerzenia we wszystkich plikach katalogu, na każdym poziomie:

```nurt example
rename ".jpeg" ".jpg" path: "/home/user/photos"
```

```json fs-before
{ "format": "nurt-fs-snapshot/1", "entries": [
  { "path": "/home/user/photos/a.jpeg", "type": "file", "content_utf8": "a" },
  { "path": "/home/user/photos/trip/b.jpeg", "type": "file", "content_utf8": "b" }
] }
```

Zmiana tylko wielkości liter w nazwie:

```nurt example
rename path: "/Volumes/data/readme.md" to: "README.md"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | brak nowej nazwy: ani `to`, ani `pattern` z `with` | podaj `to` albo `pattern` i `with` |
| `E_PARAM_CONFLICT` | jednocześnie `to` i `with` albo `pattern` z `to` | podaj jedną postać nowej nazwy |
| `E_INVALID_VALUE` | nowa nazwa zawiera katalog, jest pusta, `.` lub `..` albo `pattern` jest pusty | użyj `move`, aby zmienić katalog |
| `E_EXISTS` | wpis o nowej nazwie istnieje przy `on_conflict: error`, jest katalogiem albo zmiany nazw tworzą cykl | wybierz inną nazwę lub wartość `on_conflict` |
| `E_REGEX` | wzorzec wyrażenia regularnego jest niepoprawny albo szablon wskazuje grupę, której wzorzec nie ma | popraw wzorzec lub szablon |
| `E_NO_MATCH` | brak celu: puste wejście, katalog bez pasujących plików albo wzorzec, który nie występuje w żadnej nazwie | sprawdź `path`, `glob` i wzorzec albo przekaż `on_missing: skip` |
| `E_NOT_FOUND` | wpis nie istnieje | sprawdź ścieżkę |
| `E_STALE` | wpis wejściowy zmienił się od odczytu | odczytaj wpisy ponownie |
| `E_IN_USE` | Windows: wpis jest otwarty w innym procesie; błąd wyświetla procesy | zamknij wpis w tym procesie |

<a id="related"></a>

## Powiązane

`move`, `copy`, `remove`, `replace`, `list`, `find`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
