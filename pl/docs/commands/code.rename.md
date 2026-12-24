---
command: code.rename
group: code
summary: Zmienia nazwę symbolu i jego odwołań w wielu plikach w jednej operacji.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/code.rename.md -->
<!-- Responsibility:   Documents code.rename.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# code.rename

<a id="synopsis"></a>

## Składnia

```text
symbol |> code.rename <to> [name: value]...
code.rename <to> path: <path> [name: value]...
```

<a id="description"></a>

## Opis

Zmienia nazwę jednego symbolu i każdego odwołania do niego. Postać źródła
wskazuje symbol za pomocą `path` z `line` i `column` albo za pomocą `symbol`,
czyli nazwy lub nazwy kwalifikowanej, takiej jak `Parser.parse`. Bez `column`
używany jest pierwszy identyfikator wiersza `line`. Postać etapu zmienia nazwę
symbolu każdego wejściowego rekordu `symbol` w `path` i `line` rekordu, z tym
samym wyborem serwera języka co postać źródła. Rekordy wskazujące ten sam
symbol więcej niż raz, jak powtórzony rekord, są zmieniane raz: rekord, którego
nazwa leży w edycji zaplanowanej dla wcześniejszego rekordu, jest pomijany.

Nowa nazwa jest pierwszym argumentem pozycyjnym, tak jak w `rename`, a ścieżka
jest nazwana: `code.rename "newName" path: "/src" symbol: "oldName"`. Ścieżka
podana jako pierwsza także trafia do `path`: `code.rename "/src" "newName"`
i `code.rename "/src" to: "newName"` oznaczają to samo wywołanie. Dwie nazwy
pozycyjne, które nie są ścieżkami, są odrzucane z `E_ARITY`.

Edycje pochodzą z serwera języka (`source: lsp`) albo z analizy składniowej
(`source: syntax`), która zastępuje cały identyfikator w kodzie plików tej samej
rodziny języków (TypeScript i JavaScript tworzą jedną rodzinę, C i C++ drugą).
`source: auto` używa serwera, gdy jest dostępny, a w przeciwnym razie analizy
składniowej; serwer, który zawodzi, przekracza czas albo nie zwraca edycji, jest
zgłaszany jako `semantic_fallback`. Wystąpienia w komentarzach i literałach
tekstowych są zmieniane wyłącznie z `include_comments` i `include_strings`.

Analiza składniowa nie zmienia parametrów ani zmiennych funkcji, które mają
tylko tę samą nazwę co symbol, ani w jego pliku, ani w innych. Zmiana nazwy
takiego parametru lub zmiennej obejmuje jego funkcję i nic poza nią; nazwa
argumentu w wywołaniu (`f(size=1)`) pozostaje bez zmian i jest zgłaszana jako
`rename_incomplete`. Analiza zna zmienne funkcji w językach C, C++, C#, Go, Java,
JavaScript, Kotlin, PHP, Python, Rust, Swift i TypeScript.

Silnik jest podany w wyniku. Podgląd ma `source` (`lsp` lub `syntax`), `server` i
`confidence` w rekordzie `map`, a rekord `effect` zlicza edycje w `lsp_edits` albo
w `syntax_edits`, a pierwszy wiersz wyniku zmiany nazwy podaje silnik, który
wprowadził zmiany, z tych samych liczników `summary` raportu:

```text
OK code.rename · 7 repl · 3 files · engine lsp · undo 5
OK code.rename · 7 repl · 3 files · engine syntax · undo 6
```

Gdy edycje wprowadziły oba silniki, wiersz podaje liczbę dla każdego z nich:
`engine lsp 4 + syntax 3`. Zmiana nazwy, która poszła przez analizę składniową, chociaż
`source: auto` dopuszcza serwer, zawiera uwagę `semantic_fallback` z przyczyną i
wskazówką, co zrobić: serwera nie znaleziono w `PATH` silnika (zainstaluj go albo
ustaw `code.servers.<language>.command` i sprawdź `code.servers_allow`), nie
odpowiedział w czasie (podnieś `code.timeout`) albo zawiódł (uruchom wywołanie
ponownie z `source: lsp`, aby poznać jego błąd). Silnik otwarty bez serwerów
językowych mówi o tym w tej samej uwadze.

Korzeń projektu rozstrzyga, które pliki zna serwer i które pliki zmiana nazwy
przeszukuje i zmienia: odwołanie w katalogu poza nim nie jest ani znajdowane przez
serwer, ani zmieniane. Korzeniem jest `root`, gdy podano. W przeciwnym razie jest
to najbliższy katalog nad plikiem, który zawiera `.git`, `pyproject.toml`,
`setup.py`, `setup.cfg`, `pyrightconfig.json`, `Pipfile`, `package.json`,
`tsconfig.json`, `jsconfig.json`, `deno.json`, `go.work`, `go.mod`, `Cargo.toml`,
`compile_commands.json`, `compile_flags.txt`, `.clangd`, `pom.xml`,
`build.gradle`, `build.gradle.kts`, `settings.gradle`, `settings.gradle.kts`,
`composer.json`, `Gemfile` lub `Package.swift`. Bez znacznika korzeniem pakietu
Pythona jest katalog nad jego najbardziej zewnętrznym pakietem (katalogami z
`__init__.py`), następnie katalog bazowy wywołania, gdy plik leży pod nim, a na
końcu katalog pliku. W tym ostatnim przypadku plan zawiera uwagę
`rename_incomplete`, która nazywa katalog, ponieważ pliki w innych katalogach nie
zostały przeszukane; podaj `root` lub `paths`, aby je objąć. Analiza składniowa
czyta najwyżej `code.index_max_files` plików; w większym projekcie najpierw
czytane są pliki w otoczeniu symbolu, a uwaga podaje, że pozostałe pominięto.

Plan jest sprawdzany przed zapisaniem czegokolwiek:

- edycja poza zakresem nie jest stosowana i jest zgłaszana jako
  `outside_project` (poza `root` i `paths`) lub `rename_incomplete` (inny plik
  przy `scope: file`);
- zmieniany plik, który już używa nowej nazwy w kodzie, kończy się błędem
  `E_RENAME_CONFLICT`;
- analiza składniowa, która znajdzie więcej niż jedną definicję nazwy, kończy
  się błędem `E_SYMBOL_AMBIGUOUS`, ponieważ zmieniona zostałaby każda
  definicja;
- edycje serwera, które robią więcej niż zastąpienie starej nazwy, są
  wymieniane w polu `alarms` podsumowania planu.

Wynik zawiera jeden rekord `rename_edit` na edycję oraz rekord `map`
z podsumowaniem planu: `plan` (identyfikator), `from`, `to`, `source`, `server`,
`confidence` (`semantic` dla edycji serwera, `identifier` dla analizy
składniowej), `root`, `files`, `total`, `alarms` i `leftovers`.

Wykonanie zapisuje każdy plik w jednej operacji kosza, razem z tworzeniem,
zmianą nazwy i usuwaniem plików żądanymi przez serwer. Plik zmieniony po
odczytaniu kończy się błędem `E_STALE` przed zapisaniem czegokolwiek, a plik,
którego plan nie odczytał, nigdy nie jest zmieniany bez tego sprawdzenia.
Wszystkie problemy znalezione przed pierwszą zmianą (nieprawidłowa lub zbyt
długa ścieżka, istniejący cel, brakujący plik lub plik tylko do odczytu,
brakujący katalog lub katalog bez prawa zapisu) są zgłaszane razem w jednym
błędzie, którego pole `problems` je wymienia. Po
zmianie błędy składni i błędy serwera języka w każdym zapisanym pliku są
porównywane z błędami sprzed zmiany; nowy błąd przywraca każdy plik i kończy się
błędem `E_ROLLED_BACK`. Przy `check_references` wystąpienia starej nazwy
pozostałe w kodzie, komentarzach, ciągach znaków, dokumentacji, konfiguracji
i nazwach plików są zgłaszane jako `references_left`; wystąpienia pozostałe
w kodzie tej samej rodziny języków są zgłaszane także jako `rename_incomplete`.
Wyszukiwanie pomija pliki wykluczone przez pliki ignorowania projektu oraz katalogi
kontroli wersji, zależności i budowania (`.git`, `node_modules`, `venv`, `target`,
`build`, `dist`).

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `to` | `text` | wymagany | Nowa nazwa symbolu. |
| `path` | `path` | brak | Plik źródłowy symbolu albo, przy podanym `symbol`, katalog: używany jest plik w tym katalogu, który definiuje symbol. |
| `line` | `int` | brak | Wiersz symbolu w postaci źródła, liczony od 1. |
| `column` | `int` | brak | Kolumna symbolu w postaci źródła, liczona od 1. |
| `symbol` | `text` | brak | Nazwa symbolu, opcjonalnie kwalifikowana jako Container.name, zamiast położenia. |
| `scope` | `enum(project\|file)` | `project` | Zmienia nazwę w całym projekcie albo tylko w pliku. |
| `paths` | `list<path>` | projekt | Pliki i katalogi, w których zmieniana jest nazwa. |
| `include_comments` | `bool` | `false` | Zmienia także wystąpienia w komentarzach. |
| `include_strings` | `bool` | `false` | Zmienia także wystąpienia w literałach tekstowych. |
| `source` | `enum(auto\|lsp\|syntax)` | `auto` | Serwer języka, analiza składniowa z poziomem pewności albo serwer, gdy jest dostępny. |
| `check_references` | `bool` | `true` | Zgłasza odwołania do starej nazwy pozostałe po zmianie. |
| `language` | `text` | `"auto"` | Język programowania; auto wykrywa go na podstawie rozszerzenia pliku. |
| `root` | `path` | wykrywany na podstawie położenia pliku | Katalog główny projektu dla serwera języka. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| `stage` | `symbol` | `effect` |
| `source` | `none` | `effect` |

Rekord `effect` ma `kind: "code.rename"`, zmienione pliki w `changes`,
liczniki `files_modified`, `files_created`, `files_deleted`, `files_renamed`,
`replacements` i `lsp_edits` lub `syntax_edits` w `summary` oraz kody skutków
szczególnych w `notable`.

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `local` |
| Odwracalność | `reversible` |
| Implementacja | `language_server` |
| Warunki odwracalności | Wszystkie zmienione pliki są przywracane razem jednym cofnięciem. |
| Rozwiązanie zapasowe | `builtin` |

<a id="examples"></a>

## Przykłady

Zmiana nazwy funkcji `total` zdefiniowanej w `math.py`.

```nurt example
code.rename "sum_all" path: "/srv/app/src/math.py" symbol: "total"
```

Zmiana nazwy symbolu w wierszu 12, kolumnie 5, także w komentarzach.

```nurt example
code.rename "parse_header" path: "/srv/app/src/reader.py" line: 12 column: 5 include_comments: true
```

Zmiana nazwy metody znalezionej po nazwie, z analizą składniową ograniczoną do
jednego katalogu.

```nurt example
code.symbols "loadConfig" path: ["/srv/app/src"] kind: method match: exact |> code.rename "readConfig" source: syntax paths: ["/srv/app/src"]
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_INVALID_VALUE` | `to` nie jest identyfikatorem albo jest równe bieżącej nazwie. | Podaj inną nazwę. |
| `E_MISSING_PARAM` | Nie podano ani `symbol`, ani `line`. | Podaj `symbol` albo `line` i `column`. |
| `E_SYMBOL_NOT_FOUND` | Brak identyfikatora w tym położeniu, brak definicji `symbol` albo serwer nie znalazł niczego do zmiany. | Sprawdź położenie lub nazwę. |
| `E_SYMBOL_AMBIGUOUS` | `symbol` ma w pliku kilka definicji albo analiza składniowa znalazła kilka definicji nazwy; `candidates` wymienia jedno wywołanie dla każdej definicji. | Podaj `line` i `column`, zawęź `paths` albo użyj `source: lsp`. |
| `E_RENAME_CONFLICT` | Nowa nazwa jest już używana w zmienianym pliku. | Wybierz inną nazwę. |
| `E_UNSUPPORTED_LANGUAGE` | Brak gramatyki dla pliku i brak serwera. | Podaj `language` albo zainstaluj serwer. |
| `E_EXTERNAL_MISSING` | Przy `source: lsp` brak serwera dla języka. | Zainstaluj serwer albo użyj `source: syntax`. |
| `E_EXTERNAL_FAILED` | Przy `source: lsp` serwer zakończył się awarią. | Zobacz komunikat serwera. |
| `E_STALE` | Plik zmienił się po sporządzeniu planu albo plan nie odczytał pliku, który zmieniłby. | Uruchom zmianę nazwy ponownie. |
| `E_ROLLED_BACK` | Zmiana nazwy wprowadziła nowy błąd; każdy plik został przywrócony. | Przejrzyj zgłoszony błąd. |
| `E_LIMIT` | Zmieniłoby się więcej niż 500 plików albo plik przekracza `code.file_bytes_max`. | Zawęź `paths` albo zwiększ limit. |

<a id="related"></a>

## Powiązane

`code.references`, `code.symbols`, `code.diagnostics`, `undo`,
`help skill: "refactoring"`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
