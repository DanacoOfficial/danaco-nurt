---
command: test.run
group: verify
summary: Uruchamia testy projektu i zwraca typowane wyniki wraz z odciskiem stanu kodu.
since: 0.1.0
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/test.run.md -->
<!-- Responsibility:   Documents test.run.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# test.run

<a id="synopsis"></a>

## Składnia

```text
test.run [<path>] [name: value]...
```

<a id="description"></a>

## Opis

Uruchamia framework testowy projektu w `path` i zwraca jeden nagłówek
`test_run` oraz jeden rekord `test_result` na każdy test. Framework jest
uruchamiany jako program bez powłoki. Jego raport czytelny maszynowo jest
zapisywany w katalogu stanu, a nie w projekcie.

Nieudane testy są wynikiem o stanie `ok`. W wierszu, po którym są następne,
zatrzymują program błędem `E_ASSERT`, tak jak nieudany `run`; wiersz zakończony
własnym `assert` rozstrzyga sam. To samo dotyczy `test.failed`,
`project.check` i `task`.

Przy `framework: auto` framework jest wykrywany z plików projektu w tej
kolejności: `bun` (`bunfig.toml`, `bun.lock`, skrypt `test`, który uruchamia
`bun test`), `vitest`, `jest`, `npm` (skrypt `test` inny niż symbol zastępczy
zapisany przez `npm init`), `pytest`, `go` (`go.mod`) i `cargo`
(`Cargo.toml`). Katalog zawierający pliki `*.test.*` lub `*.spec.*` i żaden
inny znacznik jest uruchamiany za pomocą `bun`. `command` zastępuje polecenie
frameworka; bez `framework` jego wyjście jest czytane jako TAP i jako wiersze
oznaczone `(pass)`, `(fail)`, `(skip)` lub `(todo)`.

`targets` i `filter` są tłumaczone na opcje frameworka, a `bail` na jego opcję
przerwania przy pierwszym niepowodzeniu. Cel zaczynający się od `-` jest
odrzucany; opcje frameworka podaje się przez `command`. Framework `npm` jest
zapisywany jako `custom` w `test_run`.

Identyfikator testu jest stały między przebiegami: plik, zestaw i nazwa
połączone przez `::`. Powtórzony identyfikator otrzymuje przyrostek `#2`,
`#3`. Przebieg jest porównywany z wcześniejszymi przebiegami tego samego
katalogu. Nagłówek zawiera wtedy `baseline` (przebieg z największą liczbą
wspólnych testów), `regressions` (testy, które przechodziły, a teraz zawodzą)
i `fixed` (testy, które zawodziły, a teraz przechodzą), każde tylko wtedy, gdy
ma zastosowanie. Przy `slowest: n` nagłówek zawiera `slowest`, czyli `n`
najwolniejszych testów jako `id: <time>ms`.

`failures` ogranicza, ile testów zakończonych niepowodzeniem zachowuje w
wyjściu swoje `message`, `stack`, `stdout` i `stderr`; `message_lines` przycina
każdy z tych tekstów do tej liczby wierszy. Zapisany przebieg zachowuje pełne
teksty. Gdy testów zakończonych niepowodzeniem lub błędem było więcej niż
`failures`, nagłówek zawiera `causes`: przyczyny wszystkich tych testów,
najczęstsza pierwsza, każda jako `{cause, count, example}`, gdzie `cause` to
pierwszy wiersz komunikatu pierwszego testu z tą przyczyną, `count` to liczba
testów, a `example` to identyfikator pierwszego testu. Testy, których pierwsze
wiersze różnią się tylko liczbami, ścieżkami i adresami, mają jedną przyczynę.
Wymieniono najwyżej 20 przyczyn; `causes_more` to liczba pominiętych.

Przy `coverage: true` framework mierzy pokrycie: `--coverage` dla bun, vitest
i jest, `pytest-cov` dla pytest, `-coverprofile` dla go oraz `cargo llvm-cov`
zamiast `cargo test` dla cargo. `coverage_file` wskazuje raport, który testy
tworzą same; jest on odczytywany po przebiegu, a jego format (LCOV, Cobertura,
Istanbul, Go, LLVM) jest wykrywany z jego zawartości. Wynikiem jest pole
`coverage` rekordu `test_run`.

Przy `affected: true` projekt `cargo` uruchamia tylko testy pakietów, których
dotyczą zmienione pliki. Zmienione pliki to pliki różniące się od `HEAD` albo od
rewizji `affected_since` oraz pliki nieśledzone. Plik należy do pakietu o
najdłuższym katalogu, który go zawiera; pakiety dotknięte zmianą to pakiety
z zmienionymi plikami oraz każdy pakiet obszaru roboczego, który od nich zależy,
bezpośrednio lub pośrednio, przez dowolny rodzaj zależności. Pliki dokumentacji
(`*.md`) i `LICENSE*` nie są liczone. Zmieniony plik poza każdym pakietem
(`Cargo.lock`, manifest obszaru roboczego, `catalog/`, `docs/`) może być
odczytany przez dowolny test, więc uruchamiane są wszystkie testy. Wszystkie
testy są uruchamiane także wtedy, gdy framework nie jest `cargo`, gdy podano
`command` albo `coverage`, gdy projekt nie leży w repozytorium, gdy `cargo
metadata --no-deps --offline` zawiedzie i gdy żaden zmieniony plik nie może być
odczytany przez test. Polecenie to `cargo test -p <package>` dla każdego pakietu.
Nagłówek zawiera `selection`: `mode` (`affected` albo `all`), `packages`
(pakiety, które uruchomiono), `skipped_packages` (liczba pakietów, których nie
uruchomiono) oraz, dla `all`, `reason`: `framework_unsupported`,
`not_a_repository`, `outside_package:<path>`, `metadata_failed` albo
`no_changes`. Podgląd pokazuje dobór i polecenie i nie uruchamia żadnego testu.
`affected_since`, które nie jest rewizją, kończy się błędem `E_INVALID_VALUE`.

Przy `cache: true` zapisany przebieg odpowiada na wywołanie bez uruchamiania
testów, gdy zakończył się powodzeniem dla tego samego kodu i tego samego
polecenia: jego `fingerprint`, katalog, polecenie, `targets` i `filter` są równe
wartościom wywołania. Odpowiedzią jest nagłówek zapisanego przebiegu z polem
`reused_from` (identyfikator tego przebiegu) i jego wyniki, ukształtowane przez
`failures` i `message_lines`; nic nie jest zapisywane ponownie, a historia
czasów się nie zmienia. Nigdy nie jest używany przebieg, który nie zakończył się
powodzeniem, przebieg z `coverage`, powtórzenie nieudanych testów, przebieg
powtórzony więcej niż raz ani przebieg, którego odcisk obejmuje tylko część
plików. Środowisko i wersje narzędzi nie należą do klucza, więc `cache` służy
testom zależnym wyłącznie od plików śledzonych. Bez dopasowania testy działają
jak bez `cache`. Podgląd pokazuje `reused_from` i niczego nie uruchamia, gdy
przebieg pasuje.

Przy `repetitions: n` (od 1 do 100) polecenie działa `n` razy, jedno po drugim,
aby znaleźć testy o różnych wynikach. `timeout` ogranicza każdy przebieg, a
`wait` całe wywołanie; gdy `wait` upłynie, trwający przebieg jest kontynuowany
jako zadanie, które wykonuje pozostałe powtórzenia i zapisuje wynik. Przebiegi
są zapisywane jako jeden przebieg. Jego wyniki to wyniki powtórzeń scalone
według identyfikatora testu, każdy z pierwszego przebiegu, w którym test nie
przeszedł (z pierwszego przebiegu, gdy zawsze przechodził); `status` to status
pierwszego przebiegu, który nie zakończył się powodzeniem. Nagłówek zawiera
`repetitions` (liczbę przebiegów) oraz, gdy test przechodził w niektórych
przebiegach, a w innych nie, `unstable`, listę `{id, passed, failed}` z
liczbami przebiegów, i `flaky`, liczbę takich testów. `coverage: true` nie może
występować z `repetitions` większym niż 1 (`E_PARAM_CONFLICT`), a wywołanie z
`repetitions` większym niż 1 nigdy nie używa zapisanego przebiegu przez `cache`.

`fingerprint` nagłówka to `sha256:` i skrót posortowanej listy ścieżek plików
i skrótów ich zawartości. W repozytorium git plikami są pliki śledzone i
zmienione pliki niezśledzone; w przeciwnym razie są to pliki znalezione według
reguł ignorowania katalogu. Nazwy w `run.preimage_exclude` są pomijane.
Obejmowanych jest co najwyżej 20 000 plików.

Gdy przebieg trwa nadal po `wait`, jest kontynuowany jako zadanie, a
polecenie zwraca rekord `job`. Przebieg testów jest zapisywany po zakończeniu
zadania.

### Postęp i szacowany czas

Długi przebieg pokazuje, co zrobił, bez wywołania `jobs` i bez surowego wyjścia.
Gdy framework działa, polecenie czyta jego wyjście i liczy testy, które się
zakończyły. Licznik jest emitowany jako zdarzenie postępu, najwyżej raz na 2
sekundy i tylko gdy ukończony udział zmienił się o 5 procent lub więcej (albo,
gdy udział nie jest znany, gdy zmienił się licznik). Serwer MCP przekazuje
zdarzenie jako powiadomienie o postępie, którego komunikatem jest jeden wiersz:

```text
41/118 tests · 2 failed · elapsed 12s · est. 30s
```

Części, których nie można ustalić, są pomijane, więc pierwszy przebieg projektu
ma postać `41 tests · elapsed 12s`. Liczniki pochodzą z wyjścia, które framework
zapisuje w czasie działania:

| Framework | Źródło liczników |
|---|---|
| `cargo` | wiersze wyników `test name ... ok`, `FAILED` i `ignored` programu testowego |
| `go` | strumień zdarzeń `go test -json`; test z podtestami liczy swoje podtesty, a nie siebie |
| `custom`, `npm` | punkty Test Anything Protocol na najpłytszym poziomie oraz wiersze oznaczone `(pass)`, `(fail)`, `(skip)` i `(todo)` |
| `bun`, `vitest`, `jest`, `pytest` | brak: framework zapisuje raport po zakończeniu, więc wiersz zawiera tylko upłynięty czas i oszacowanie |

Żaden program uruchamiający testy nie ogłasza liczby wszystkich testów przed
startem. Sumą jest liczba testów ostatniego przebiegu tego samego klucza, który
zakończył się powodzeniem; jest pomijana, gdy przebieg zakończył już więcej testów.

Oszacowanie `est.` jest oczekiwanym całkowitym czasem przebiegu, wziętym z historii
wcześniejszych przebiegów: medianą czasów ostatnich 5 przebiegów zakończonych
powodzeniem z tym samym kluczem. Kluczem są polecenie (`test.run`), framework,
katalog projektu i zakres: cały zestaw, albo skrót `targets` i `filter`, albo
`rerun` dla `test.failed`, albo skrót polecenia z `command`. Pierwszy przebieg
klucza nie ma oszacowania. Przebieg, który nie zakończył się powodzeniem, nie jest
dodawany do historii. Historią jest plik `verify/progress.json` w katalogu stanu.
Zawiera nazwy, czasy w milisekundach i liczbę testów ostatniego przebiegu, najwyżej
64 klucze po 5 czasów każdy, i nigdy żadnego wyjścia; klucz używany najdawniej jest
usuwany jako pierwszy.

Rekord `job`, który polecenie zwraca po upływie `wait`, zawiera postęp: `progress`
(`done`, `total`, `passed`, `failed`, `percent`, `estimate`) oraz `progress_line`,
ten sam wiersz ze stanem na początku:

```text
running · 41/118 tests · elapsed 12s · est. 30s
```

`jobs "<id>"` pokazuje wiersz zadania, które nadal działa, z upłyniętym czasem z tej
chwili i licznikami ostatniego zdarzenia postępu. Zadanie zakończone nie ma
`progress_line`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `path` | brak | Katalog projektu. |
| `framework` | `enum(auto\|bun\|vitest\|jest\|npm\|pytest\|go\|cargo)` | `auto` | Framework testowy; auto wykrywa go z projektu. |
| `targets` | `list<text>` | brak | Pliki testowe, pakiety lub identyfikatory do uruchomienia. |
| `filter` | `text` | brak | Tylko testy, których nazwa pasuje do tego filtra. |
| `bail` | `bool` | `false` | Zatrzymuje się na pierwszym teście zakończonym niepowodzeniem. |
| `command` | `list<text>` | brak | Polecenie testowe uruchamiane zamiast wykrytego polecenia frameworka. |
| `coverage` | `bool` | `false` | Zbiera pokrycie kodu i zwraca je wraz z przebiegiem. |
| `coverage_file` | `path` | brak | Raport pokrycia w formacie LCOV, Cobertura lub Go tworzony przez testy; pominięty jest wykrywany z frameworka. |
| `affected` | `bool` | `false` | Uruchom tylko testy pakietów Cargo, których dotyczą pliki zmienione w repozytorium, oraz pakietów, które od nich zależą; gdy dobór nie jest pewny, uruchamiane są wszystkie testy. |
| `affected_since` | `text` | HEAD, z plikami nieśledzonymi | Rewizja, względem której liczone są zmienione pliki, razem z affected. |
| `repetitions` | `int` | `1` | Liczba uruchomień tego samego polecenia, od 1 do 100, jedno po drugim; testy o różnych wynikach w uruchomieniach są zgłaszane jako niestabilne. |
| `cache` | `bool` | `false` | Zwróć zapisany przebieg, który zakończył się powodzeniem dla tego samego kodu i polecenia, zamiast uruchamiać testy ponownie; dla testów zależnych wyłącznie od plików śledzonych. |
| `timeout` | `duration` | `30m` | Limit czasu przebiegu testów. |
| `wait` | `duration` | `3s` | Czas oczekiwania, zanim przebieg będzie kontynuowany w tle jako zadanie. |
| `slowest` | `int` | `0` | Liczba zgłaszanych najwolniejszych testów. |
| `failures` | `int` | `10` | Maksymalna liczba testów zakończonych niepowodzeniem zgłaszanych ze szczegółami. |
| `message_lines` | `int` | `5` | Maksymalna liczba wierszy komunikatu na test zakończony niepowodzeniem. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `test_run`, `test_result`, `job` |

Polecenie nie przyjmuje wejścia. Daje nagłówek `test_run`, po którym
następują rekordy `test_result`, albo rekord `job`, gdy przebieg jest
kontynuowany w tle.

Status przebiegu to `passed`, `failed`, `error` (framework nie wystartował
albo kod się nie skompilował), `timed_out` lub `no_tests`. Gdy przebieg kończy
się błędem i bez wyników testów, wynik z identyfikatorem `(run)` zawiera
koniec wyjścia. Plik testowy, którego nie można załadować, i pakiet Go, który
się nie buduje, są zgłaszane jako wyniki ze statusem `error`.

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `run` |
| Skutek | `process` |
| Odwracalność | `reversible_if_preserved` |
| Implementacja | `user_program` |
| Warunki odwracalności | Pliki zmienione przez programy testowe są odwracalne, gdy ich poprzednia zawartość została zachowana; skutki poza systemem plików są nieodwracalne. |

<a id="examples"></a>

## Przykłady

Uruchomienie testów bieżącego projektu i pokazanie tylko tych, które zawiodły.

```nurt example
test.run |> filter status == "failed"
```

Uruchomienie jednego pliku, przy czym pierwsze niepowodzenie zatrzymuje przebieg.

```nurt example
test.run framework: bun targets: ["src/sum.test.ts"] bail: true
```

Uruchomienie projektu Go z pokryciem i pokazanie pokrycia przebiegu.

```nurt example
test.run framework: go coverage: true |> select coverage
```

Uruchomienie testów pakietów Cargo, których dotyczą zmienione pliki, i pokazanie
uruchomionych pakietów.

```nurt example
test.run affected: true |> select id selection
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_TEST_NO_FRAMEWORK` | Nie rozpoznano żadnego frameworka. | Wskaż framework lub podaj `command:`. |
| `E_EXTERNAL_MISSING` | Program testowy nie jest zainstalowany. | Zainstaluj go lub podaj `command:`. |
| `E_OUTPUT_PARSE` | Nie można odczytać raportu ani wyjścia. | Uruchom z `command:`, aby zobaczyć wyjście; błąd zawiera rekord wykonania. |
| `E_INVALID_VALUE` | Cel wygląda jak opcja, `affected_since` nie jest rewizją repozytorium albo `repetitions` nie mieści się w zakresie od 1 do 100. | Przekaż opcje przez `command:`; podaj istniejącą rewizję; podaj liczbę od 1 do 100. |
| `E_PARAM_CONFLICT` | `coverage` połączono z `repetitions` większym niż 1. | Zmierz pokrycie w osobnym przebiegu. |

<a id="related"></a>

## Powiązane

`test.failed`, `test.show`, `test.list`, `project.check`, `run`, `jobs`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
