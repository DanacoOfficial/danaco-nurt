---
command: analyze.check
group: verify
summary: Sprawdza kod za pomocą kontrolerów typów, linterów, kontroli formatowania oraz analizy złożoności i duplikacji, a następnie zwraca werdykt.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/analyze.check.md -->
<!-- Responsibility:   Documents analyze.check.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# analyze.check

<a id="synopsis"></a>

## Składnia

```text
analyze.check <path>... [name: value]...
```

<a id="description"></a>

## Opis

Uruchamia analizatory skonfigurowane w projekcie oraz analizy wbudowane, łączy
ich ustalenia i zwraca werdykt w postaci nagłówka `analysis`, po którym
następują rekordy `finding`. Analiza jest zapisywana i można ją ponownie
odczytać za pomocą `analyze.show`.

Analizatory są wykrywane na podstawie plików konfiguracyjnych (`tsconfig.json`,
ESLint, Biome, Prettier, `pyproject.toml`, `ruff.toml`, `mypy.ini`, `go.mod`,
`Cargo.toml`) i uruchamiane z wyjściem czytelnym maszynowo. Program zainstalowany
w `node_modules/.bin` (albo w środowisku wirtualnym `.venv/bin` lub `venv/bin`
projektu Python) jest używany przed programem ze ścieżki wyszukiwania. Ścieżką
wyszukiwania jest `PATH` procesu, a po nim katalogi toolchainów: `$GOBIN`,
`$GOROOT/bin`, katalog `bin` każdego wpisu `$GOPATH`, `$CARGO_HOME/bin` oraz
`go/bin`, `.cargo/bin` i `.local/bin` w katalogu domowym, dzięki czemu proces
uruchomiony przez usługę bez toolchainu w `PATH` znajduje narzędzia. Kontrola,
której narzędzie nie jest zainstalowane albo której projekt nie konfiguruje, ma
stan `missing` i tworzy notatkę `tool_missing`; polecenie nie kończy się błędem,
ale werdykt nie jest `passed` (zob. niżej).

Gdy projekt ma narzędzia dla języka, a żadnego z nich nie znaleziono, nie ma
czego uruchomić dla tego języka i polecenie kończy się błędem
`E_EXTERNAL_MISSING` z komunikatem `no tool found for <language>`; błąd wymienia
programy, których szukano. Taki projekt nigdy nie dostaje wyniku
`0 errors` i `0 warnings`.

Złożoność i duplikacja są obliczane na podstawie danych usługi kodu. Bez tej
usługi obie kontrole mają stan `missing`.

Katalog projektu to parametr wywołania `base`. Bez `base` jest to najbliższy
przodek pierwszej ścieżki, który zawiera `pyproject.toml`, `Cargo.toml`,
`package.json` albo `.git`; bieżący katalog procesu służy tylko wtedy, gdy nie
podano żadnej ścieżki. Nieistniejąca ścieżka kończy się błędem `E_NOT_FOUND`;
ścieżka spoza jakiegokolwiek projektu albo bezwzględna ścieżka spoza katalogu
projektu kończy się błędem `E_INVALID_VALUE`, który wymienia ścieżkę i katalog.

Każdy wpis `checks` w nagłówku mówi w polu `message`, co zrobiła kontrola:
`checked 3 files` (z dopiskiem `, skipped 1`, gdy nie dało się zbadać części
plików zakresu; pola `files` i `skipped` zawierają liczby) albo `tool
unavailable: <powód>`, gdy narzędzie nie jest zainstalowane lub skonfigurowane.
Wbudowana kontrola, która nie zbadała żadnego pliku, ma stan `skipped` i
komunikat `no files in scope`, więc werdykt to `incomplete`, a nie `passed`.
Polecenie tylko czyta projekt i nigdy nie zgłasza `nothing_matched`.

Werdykt ma trzy stany w polu `status` nagłówka `analysis`:

| `status` | `passed` | Znaczenie |
|---|---|---|
| `passed` | `true` | Każda żądana kontrola została uruchomiona i żadne ustalenie nie ma poziomu ważności `fail_on` ani wyższego. |
| `failed` | `false` | Uruchomiona kontrola znalazła ustalenie o tym poziomie ważności. |
| `incomplete` | `false` | Żądana kontrola nie została uruchomiona: brakuje jej narzędzia, nie jest skonfigurowana albo została pominięta. Nic o niej nie wiadomo. |

Kontrola, która nie została uruchomiona, nigdy nie daje `passed: true`, więc bramka
jakości, która czyta `passed`, nie przepuszcza kodu niesprawdzonego. Przy
`status: incomplete` nagłówek wymienia kontrole w `not_run`, każdą w postaci
`check (tool): reason`, a `hint` mówi, co zrobić: zainstalować narzędzie lub dodać
je do ścieżki wyszukiwania, skonfigurować je w projekcie, uruchomić `analyze.tools`,
aby zobaczyć, co ma projekt, albo udostępnić usługę kodu dla złożoności i duplikacji.
Gdy nie uruchomiono żadnej kontroli, `not_run` zaczyna się od `no check ran`.
`failed` ma pierwszeństwo przed `incomplete`. Parametry `min_severity` i
`max_findings` ograniczają wyłącznie zwracane ustalenia; liczby i werdykt obejmują
wszystkie ustalenia.

### Postęp i szacowany czas

Każda kontrola, która się kończy, jest zgłaszana jako zdarzenie postępu, więc długa
analiza pokazuje swoje miejsce bez wywołania `jobs`: jedno zdarzenie dla każdego
zewnętrznego narzędzia i każdej kontroli wbudowanej, z nazwą kontroli, liczbą
zakończonych kontroli i liczbą kontroli zaplanowanych, upłyniętym czasem i
oszacowaniem. Serwer MCP przekazuje każde zdarzenie jako powiadomienie o postępie:

```text
lint 2/4 checks · elapsed 9s · est. 24s
```

Oszacowanie `est.` jest medianą czasów ostatnich 5 analiz zakończonych powodzeniem
z tym samym kluczem: poleceniem, żądanymi kontrolami (`all`, gdy pominięto
`checks`) i katalogiem projektu. Pierwsza analiza klucza nie ma oszacowania, a
analiza, która zakończyła się niepowodzeniem albo nie została uruchomiona w całości,
nie jest dodawana do historii. Historią jest plik `verify/progress.json` w katalogu
stanu; zawiera nazwy i czasy, i nigdy żadnego wyjścia. Kontrole jednego wywołania
działają równolegle, więc kolejność wierszy odpowiada kolejności kończenia się
kontroli.

`analyze.format` zwraca skutek formatowania, a `analyze.tools` listę narzędzi
projektu z `found`; żaden z nich nie zwraca werdyktu, więc nie można ich wziąć za
powodzenie: gdy nie da się uruchomić żadnego formatera projektu, `analyze.format`
kończy się błędem `E_EXTERNAL_MISSING` (`nothing_matched` oznacza, że formatery
zadziałały i żaden plik nie wymaga formatowania), a niezainstalowane narzędzie ma
`found: false`.

Pole `duration` nagłówka `analysis` to czas całego polecenia, od jego początku do
zakończenia ostatniej kontroli; obejmuje wyszukanie plików. Narzędzia nie
obserwują katalogu projektu pod kątem zmian: kontrola tylko czyta projekt.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `list<path>` | brak | Pliki lub katalogi do sprawdzenia. |
| `changed_only` | `bool` | `false` | Tylko pliki zmienione w repozytorium. |
| `checks` | `list<enum(types\|lint\|format\|complexity\|duplication)>` | brak | Kontrole do uruchomienia; po pominięciu wszystkie dostępne kontrole. |
| `include_tests` | `bool` | `true` | Uwzględnia pliki testów. |
| `complexity_max` | `int` | `15` | Najwyższa akceptowana złożoność cyklomatyczna. |
| `fail_on` | `enum(error\|warning)` | `error` | Najniższy poziom ważności, który przekreśla werdykt. |
| `min_severity` | `enum(error\|warning\|info)` | `info` | Najniższy poziom ważności zwracanych ustaleń. |
| `max_findings` | `int` | `100` | Maksymalna liczba zwracanych ustaleń. |
| `sample_lines` | `int` | `5` | Maksymalna liczba wierszy kodu źródłowego pokazywanych przy każdym ustaleniu. |
| `wait` | `duration` | `3s` | Czas oczekiwania, po którym analiza jest kontynuowana w tle jako zadanie. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `analysis`, `finding`, `job` |

Brak wejścia. Wyjście: jeden rekord `analysis`, a następnie rekordy `finding`
uporządkowane według poziomu ważności, kontroli, pliku i wiersza. Rekord zadania
jest zwracany, gdy analiza jest kontynuowana w tle.

Pole `duplication_percent` rekordu `analysis` zawiera udział wierszy kodu
w analizowanych plikach, które należą do zduplikowanego bloku, w obu kopiach,
w procentach z jednym miejscem po przecinku. Wiersz jest liczony raz, niezależnie
od liczby bloków, które go obejmują. Pole jest puste, gdy kontrola duplikacji nie
została uruchomiona.

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `run` |
| Skutek | `process` |
| Odwracalność | `reversible_if_preserved` |
| Implementacja | `user_program` |
| Warunki odwracalności | Pliki zmienione przez programy analizy są odwracalne, gdy ich poprzednia zawartość została zachowana; skutki poza systemem plików są nieodwracalne. |

<a id="examples"></a>

## Przykłady

Sprawdzenie całego projektu.

```nurt example
analyze.check
```

Sprawdzenie zmienionych plików pod kątem błędów i ostrzeżeń.

```nurt example
analyze.check changed_only: true fail_on: warning
```

Uruchomienie wyłącznie kontroli złożoności z niższym progiem.

```nurt example
analyze.check checks: [complexity] complexity_max: 10
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_ARG` | Nieznana kontrola lub wartość `fail_on`. | Użyj wartości z tabeli parametrów. |
| `E_EXTERNAL_MISSING` | Podano `changed_only` bez usługi zapytań o repozytorium albo nie znaleziono żadnego narzędzia języka projektu (`no tool found for <language>`). | Uruchom z `changed_only: false`; zainstaluj narzędzie lub dodaj jego katalog do `PATH`, a następnie uruchom `analyze.tools`. |
| `E_PROGRAM_NOT_FOUND` | Nie udało się uruchomić programu analizatora. | Zainstaluj narzędzie lub popraw jego ścieżkę. |

<a id="related"></a>

## Powiązane

`analyze.show`, `analyze.format`, `analyze.tools`, `project.check`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
