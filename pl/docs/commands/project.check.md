---
command: project.check
group: verify
summary: Formatuje, buduje, analizuje i testuje projekt w jednej procedurze i zwraca jeden werdykt.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/project.check.md -->
<!-- Responsibility:   Documents project.check.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# project.check

<a id="synopsis"></a>

## Składnia

```text
project.check [<path>] [name: value]...
```

<a id="description"></a>

## Opis

Sprawdza projekt po zmianie jednym poleceniem zamiast czterech. Polecenie
formatuje źródła, buduje projekt, uruchamia kontrole typów i analizatory oraz
uruchamia testy, i zwraca jeden werdykt: nagłówek `check_run` z wynikiem
każdego kroku oraz jeden rekord `check_step` na krok.

Projekt jest wykrywany z plików katalogu w kolejności `test.run`: projekt
skryptowy (`package.json`, `tsconfig.json`), projekt Pythona (`pyproject.toml`
albo ślady testów pytest), moduł Go (`go.mod`) i pakiet Cargo (`Cargo.toml`).
Pierwszy znaleziony jest projektem. Jego kroki pochodzą z tabeli reguł
dostarczanej z programem; ten sam katalog zawsze daje ten sam plan.

| Projekt | `format` | `build` | `lint` | `test` |
|---|---|---|---|---|
| `cargo` | formatery `analyze.format` | `cargo build --workspace --message-format=short` | `analyze.check checks: [types, lint]` | `test.run` |
| `go` | formatery `analyze.format` | `go build ./...` | `analyze.check checks: [types, lint]` | `test.run` |
| `node` | formatery `analyze.format` | `npm run build --silent`, gdy `package.json` ma skrypt `build` | `analyze.check checks: [types, lint]` | `test.run` |
| `python` | formatery `analyze.format` | brak | `analyze.check checks: [types, lint]` | `test.run` |

Kroki są wykonywane w kolejności `format`, `build`, `lint`, `test`, niezależnie
od kolejności w `steps`. `format` przepisuje pliki, które zmieniłyby dostępne
formatery; poprzednia zawartość jest zachowywana w koszu. `changed_only`
zawęża `format` i `lint` do plików zmienionych w repozytorium.

`commands` zastępuje krok poleceniem wywołania, według nazwy kroku. Polecenie
kroku `test` jest uruchamiane przez `test.run command:`; polecenie każdego innego
kroku jest uruchamiane jako program, a jego wyjście jest czytane pod kątem
diagnostyki czytnikiem projektu (formy Go, Rust i TypeScript
`file:line:column: message`) albo, dla katalogu bez rozpoznanego projektu,
wszystkimi czytnikami. Katalog bez rozpoznanego projektu jest sprawdzany podanymi
poleceniami i tylko nimi.

Nazwa w `commands`, która nie jest żadnym z czterech kroków, definiuje krok
wywołania, tak że ciąg dowolnych programów jest jednym sprawdzeniem: budowa,
potem krok wywołania, potem testy. Taki krok jest wykonywany po krokach tabeli, w
kolejności, w jakiej wywołanie zapisuje nazwy, jako program, którego wyjście jest
czytane czytnikami diagnostyki. Przy swoim błędzie zatrzymuje sprawdzenie jak
każdy inny krok, a `rerun` nieudanego kroku wywołania jest programem
`project.check commands: {name: [...]}` z jego poleceniem. `steps` nazywa tylko
cztery kroki tabeli; krok wywołania jest wykonywany zawsze, gdy `commands` go
nazywa.

Każdy krok ma własny limit czasu, `timeout`. Krok, którego program nie jest
zainstalowany, jest pomijany z przyczyną `tool_missing`; krok testowy projektu bez
frameworka testowego jest pomijany z przyczyną `no_framework`. Krok, którego nie
można wykonać albo który kończy się przez limit, ma stan `error` i nie
uniemożliwia werdyktu.

Z `stop_on: first_failure` kroki po nieudanym kroku są pomijane z przyczyną
`after_failure`; z `never` każdy krok jest wykonywany.

Werdykt ma trzy stany w polu `status` rekordu `check_run`: `passed` (każdy
zaplanowany krok został wykonany i żaden nie zawiódł), `failed` (krok zawiódł albo
zakończył się błędem) i `incomplete` (żaden krok nie zawiódł, ale któryś krok nie
został wykonany). Krok, który nie został wykonany, nie jest krokiem, który się
powiódł: jego `check_step` ma `passed: false`, więc
`project.check |> assert all: passed` kończy się niepowodzeniem, a kontrola ma
`passed: false`. Kroki, które nie zostały wykonane, są wymienione w `not_run`,
każdy w postaci `step: reason`, z przyczynami `tool_missing` (program kroku albo
narzędzie kroku `lint` nie jest zainstalowane), `no_framework` (projekt nie ma
frameworka testowego), `no_tests` (przebieg testów nie znalazł testów),
`not_planned` (krok zażądano w `steps`, a projekt nie ma dla niego reguły ani
polecenia), `no_script` (projekt `node` bez skryptu `build`) i `after_failure`.
`hint` mówi, jak sprawić, aby zostały wykonane: zainstalować program lub dodać go
do ścieżki wyszukiwania albo podać dla kroku polecenie w `commands:`. Kontrola, w
której krok zawiódł, ma stan `failed` niezależnie od tego, co jeszcze pominięto.

W kroku `lint` rodzaj kontroli, dla którego projekt nie ma żadnego narzędzia, nie
dotyczy go i nie jest liczony (projekt Go nie ma własnego sprawdzania typów, więc
`types` jest pomijane); narzędzie, które projekt konfiguruje, a które nie jest
zainstalowane, jest kontrolą, która nie została wykonana, a krok jest pomijany z
przyczyną `tool_missing`.

`since: last` porównuje diagnostykę kroków `build` i `lint` z poprzednią kontrolą
tego samego katalogu. Kluczem diagnostyki są plik, kod i komunikat, bez wiersza i
kolumny, więc diagnostyka, która tylko się przesunęła, nie jest nowa. `new` liczy
diagnostykę, której poprzednia kontrola nie zgłosiła, a `fixed` tę, która
zniknęła. Krok testowy zgłasza regresje i naprawione testy `test.run` w tych
samych polach. Porównana kontrola jest polem `baseline` nagłówka.

Pełne wyjście kroku `build` jest zapisywane w pliku w katalogu stanu i wskazane w
`output_file`.

Gdy kroki nie kończą się w czasie `wait`, program, który działa, jest
kontynuowany jako zadanie w tle, a zadanie niesie resztę kontroli: gdy ten program
się kończy, wykonywane są kolejne kroki, kontrola jest zapisywana, a rekord
końcowy zadania jest tym samym werdyktem `check_run`. Odczytaj go przez
`jobs "<id>" view: result`. Krok `format` lub `lint`, który działa w chwili
upływu `wait`, nie jest przerywany; czas oczekiwania jest sprawdzany przed każdym
krokiem, który uruchamia program.

Werdykt jest zapisywany w katalogu stanu wraz ze swoimi krokami i kluczami swojej
diagnostyki.

### Postęp i szacowany czas

Kontrola pokazuje, w którym kroku się znajduje, bez wywołania `jobs`. Każdy krok,
który się rozpoczyna, jest zgłaszany jako zdarzenie postępu z jego miejscem w
planie, a program kroku, który działa dłużej niż 2 sekundy, dodaje zdarzenie
najwyżej raz na 2 sekundy (zob. `test.run`). Serwer MCP przekazuje zdarzenia jako
powiadomienia o postępie; czas jest czasem od początku kontroli:

```text
project.check step 2/4 build · elapsed 14s · est. 41s
project.check step 4/4 test · 41/118 tests · elapsed 31s · est. 41s
```

Krok testowy dodaje liczniki `test.run`. Oszacowanie `est.` jest medianą czasów
ostatnich 5 kontroli zakończonych powodzeniem z tym samym kluczem: poleceniem,
rodzajem projektu i katalogiem. Pierwsza kontrola klucza nie ma oszacowania, a
kontrola, która zakończyła się niepowodzeniem albo nie została wykonana w całości,
nie jest dodawana do historii. Historią jest plik `verify/progress.json` w
katalogu stanu; zawiera nazwy i czasy, i nigdy żadnego wyjścia.

Gdy kroki nie kończą się w czasie `wait`, rekord `job` niesie ten sam wiersz jako
`progress_line`, ze stanem na początku, a `jobs "<id>"` pokazuje go, gdy program
działa:

```text
running · project.check step 4/4 test · 41/118 tests · elapsed 31s · est. 41s
```

W wierszu zadania `step 4/4` jest numerem kroku, który działa jako zadanie;
kroki, które po nim następują, są wykonywane, gdy jego program się kończy.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `path` | `path` | brak | Katalog projektu. |
| `steps` | `list<enum(format\|build\|lint\|test)>` | brak | Kroki do wykonania, zawsze w kolejności format, build, lint, test; wszystkie kroki projektu, gdy pominięto. |
| `changed_only` | `bool` | `false` | Formatuje i analizuje tylko pliki zmienione w repozytorium. |
| `stop_on` | `enum(first_failure\|never)` | `first_failure` | first_failure pomija kroki po nieudanym kroku; never wykonuje każdy krok. |
| `since` | `enum(none\|last)` | `last` | last porównuje diagnostykę z poprzednią kontrolą katalogu i zgłasza nową oraz naprawioną. |
| `commands` | `map<list<text>>` | brak | Polecenie kroku, które zastępuje krok projektu, według nazwy kroku; jedyny plan katalogu bez rozpoznanego projektu. |
| `timeout` | `duration` | `30m` | Limit czasu każdego kroku. |
| `wait` | `duration \| enum(forever)` | `120s` | Czas oczekiwania, zanim reszta kontroli będzie kontynuowana jako jedno zadanie; forever czeka, aż zakończy się każdy krok. |
| `failures` | `int` | `10` | Maksymalna liczba diagnostyk nieudanego kroku wymienionych w werdykcie. |
| `message_lines` | `int` | `5` | Maksymalna liczba wierszy komunikatu na test zakończony niepowodzeniem. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `check_run`, `check_step`, `job` |

Polecenie nie przyjmuje wejścia. Daje nagłówek `check_run`, po którym następuje
jeden rekord `check_step` na każdy zaplanowany krok, albo rekord `job`, gdy
kontrola jest kontynuowana w tle.

`check_run` zawiera `passed`, `project`, wynik każdego kroku w `steps`, `duration`
oraz, dla nieudanej kontroli, `failed_step`, jego pierwsze diagnostyki w `first`
jako `file:line:column  code  message`, `more` (diagnostyki, które `failures`
pominęło) i `rerun`, program, który uruchamia tylko ten krok ponownie.
`check_step` zawiera `name`, `status` (`passed`, `failed`, `skipped` lub `error`),
`passed` (prawda, chyba że stan to `failed` lub `error`), `duration`, `errors`,
`warnings`, `new`, `fixed`, `detail`, `reason`, `first`, `command` i
`output_file`. `passed` czyni `project.check |> assert all: passed` kontrolą
każdego kroku.

Postać tekstowa kontroli zakończonej powodzeniem to dwa wiersze:

```text
project.check passed  cargo  14.2s
format ok · build ok 6.1s · lint ok (2 warnings) · test ok 118 passed
```

Postać tekstowa kontroli zakończonej niepowodzeniem podaje nieudany krok z jego
licznikami, pierwsze diagnostyki, pominięte kroki, plik z pełnym wyjściem i
program, który uruchamia krok ponownie:

```text
project.check failed at build  cargo  6.2s
build: 3 errors (2 new, 1 unchanged since ck-4)
  src/a.rs:12:5  E0308  mismatched types
  src/b.rs:40:9  E0425  cannot find value `x`
skipped: lint, test   full: /state/verify/checks/ck-5-build.txt   rerun: project.check steps: [build]
```

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `run` |
| Skutek | `process` |
| Odwracalność | `reversible_if_preserved` |
| Implementacja | `user_program` |
| Warunki odwracalności | Pliki zmienione przez formatery i przez programy kroków są odwracalne, gdy ich poprzednia zawartość została zachowana; skutki poza systemem plików są nieodwracalne. |

<a id="examples"></a>

## Przykłady

Sprawdzenie projektu bieżącego katalogu.

```nurt example
project.check
```

Sprawdzenie tylko budowania i testów, z uruchomieniem testów nawet wtedy, gdy budowanie zawodzi.

```nurt example
project.check steps: [build, test] stop_on: never
```

Sprawdzenie katalogu bez rozpoznanego projektu poleceniami jego pliku makefile.

```nurt example
project.check "/home/user/app" commands: {build: ["make", "all"], test: ["make", "test"]}
```

Zmiana plików i zachowanie zmiany tylko wtedy, gdy przechodzi cała kontrola.
Kontrola czeka na swoje kroki (`wait: forever`), ponieważ kontrola kontynuowana
jako zadanie zwróciłaby rekord `job`, który nie ma pola `passed`.

```nurt example
replace /oldName/ "newName" in: ["/home/user/app/src/main.go"] |> verify (project.check wait: forever |> assert all: passed)
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | W katalogu nie rozpoznano żadnego projektu i nie podano żadnego polecenia. | Podaj `commands: {build: ["<program>", "<argument>"]}`. |
| `E_UNKNOWN_VALUE` | Nazwa kroku w `steps` lub `commands` albo wartość `stop_on` lub `since` jest nieznana. | Użyj `format`, `build`, `lint` lub `test`. |
| `E_INVALID_VALUE` | Polecenie w `commands` jest puste. | Podaj program i jego argumenty. |
| `E_TIMEOUT` | Nie jest zgłaszany: krok, który kończy się przez `timeout`, ma stan `error` i przyczynę `timeout`. | Podnieś `timeout` albo uruchom krok osobno przez `steps:`. |

<a id="related"></a>

## Powiązane

`test.run`, `analyze.check`, `analyze.format`, `verify`, `jobs`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
