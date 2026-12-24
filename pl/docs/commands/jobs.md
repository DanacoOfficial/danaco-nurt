---
command: jobs
group: core
summary: Odczytuje stan, wyjście lub wynik zadań w tle.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/jobs.md -->
<!-- Responsibility:   Documents jobs.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# jobs

<a id="synopsis"></a>

## Składnia

```text
jobs [<id>] [name: value]...
```

<a id="description"></a>

## Opis

Każdy program uruchomiony przez `run`, `retry`, `test.*` i `analyze.*` jest
zadaniem od chwili uruchomienia i ma identyfikator `j1`, `j2`, …, który nigdy
nie jest ponownie używany w katalogu stanu. Program, który nadal działa po
`wait` swojego polecenia, kontynuuje w tle; `jobs` odczytuje jego stan, wyjście
i wynik końcowy.

Bez `id` polecenie wyświetla zadania sesji, która wykonuje wywołanie: najpierw
zadania uruchomione i zawieszone, potem zakończone, każda grupa w kolejności
identyfikatorów. `state` wybiera zadania w jednym stanie.

Tablica zadań jest wspólna dla wszystkich sesji konta, a wiersz poleceń zadania
może zawierać wrażliwy tekst, więc zadania innych sesji nie są domyślnie
pokazywane. `all_sessions: true` wyświetla zadania każdej sesji. Pole `session`
każdego rekordu wskazuje sesję, która uruchomiła zadanie; zadanie uruchomione
bez sesji jest pokazywane tylko z `all_sessions: true`. Wywołanie z `id` zadania
innej sesji kończy się błędem `E_UNKNOWN_JOB` i nie ujawnia zadania; aby je
odczytać, dodaj `all_sessions: true`. Żądanie, które nie niesie identyfikatora
sesji, nie ma według czego wybierać i wyświetla każde zadanie, tak jak
`history`.

Pole `label` występuje w rekordzie zadania uruchomionego z etykietą i jest
pomijane dla zadania uruchomionego bez niej.

Z `id` polecenie zwraca jeden rekord zadania, wypełniony zgodnie z `view`:

* `status`: werdykt i wyjście w budżecie znaków. Dla zakończonego zadania
  rekord zawiera `state`, `exit_code`, błędy i ostrzeżenia rozpoznanego
  narzędzia w `diagnostics`, po powodzeniu `digest` oraz koniec wyjścia w
  postaci, w jakiej pokazało go uruchomienie: obowiązują `head`, `tail`, `show`
  i `max_bytes` uruchomienia, a `head` i `tail` tego wywołania je zastępują. Dla
  zadania uruchomionego rekord zawiera jego stan i ostatnie 5 wierszy każdego
  strumienia wyjścia. Tekstem zakończonego zadania jest jego pierwszy wiersz
  (`OK jobs · job j6 · exit_code 0 · 4s`) i wyjście pod nim, wraz z plikiem, który
  zawiera całe wyjście, gdy wiersze są pomijane, bez tabeli pól rekordu, którą daje
  szczegółowość `detailed`. Tabela listy zadań ma kolumny `id`, `state`, `exit_code`,
  `elapsed` i `label`;
* `output`: kompletne wiersze zapisane po kursorze `since` albo całe wyjście
  bez `since`; `output_cursor` wyniku jest kursorem do następnego odczytu.
  `stream`, `head`, `tail`, `filter`, `context` i `dedupe` wybierają wiersze;
  kursor strumienia pominiętego przez `stream` pozostaje tam, gdzie był, więc
  późniejszy odczyt tego strumienia nie pomija żadnego wiersza;
* `result`: końcowy rekord zakończonego zadania (`exit_code`, `signal`,
  `elapsed`, `changes`, `op`, pliki wyjścia) z zachowanym wyjściem wybranym tymi
  samymi parametrami. Dla zadania `test.*` lub `analyze.*` nagłówek strumienia
  zawiera końcowy rekord narzędzia, czyli `test_run` lub `analysis`.

Werdyktem wyniku jest werdykt odczytu zadania, `OK`, także dla zadania
zakończonego kodem innym niż 0, sygnałem, limitem czasu albo zastojem: pierwszy
wiersz podaje wynik zadania, jego stan i kod zakończenia
(`OK jobs · job j6 · failed · exit_code 1 · 4s`), a wyjście i błędy
rozpoznanego narzędzia są wypisane pod nim. Raport ma status `ok`, a proces
`nurt` kończy się kodem 0. Program uruchomiony na pierwszym planie zachowuje
przy takim zakończeniu werdykt `ERROR`. Program, który ma zakończyć się błędem
przy porażce zadania, dodaje sprawdzenie:
`jobs "j6" wait: 5m |> assert exit_code: 0` kończy się błędem `E_ASSERT` dla
każdego innego kodu zakończenia, a także wtedy, gdy zadanie po 5 minutach
nadal działa (jego `exit_code` ma wtedy wartość `null`).

`wait` blokuje wywołanie do zakończenia zadania albo upływu czasu, zależnie od
tego, co nastąpi wcześniej; rekord zadania jest wtedy zwracany w stanie, w jakim
jest. Bez `wait` wywołanie zwraca stan zadania od razu, także wewnątrz skryptu,
`steps`, `each` i `repeat`: zadania czeka tylko `wait`.

Rekord zadania, które się zakończyło, zawiera te same `diagnostics` i `digest`
co rekord `exec` uruchomienia, na które czekano, więc liczbę błędów kompilacji w
tle odczytuje się z zadania bez czytania jego wyjścia.

`run`, które działa dłużej niż jego `wait`, zwraca rekord zadania z początkiem i
końcem dotychczasowego wyjścia, w budżecie uruchomienia, oraz plikami pełnego
wyjścia; resztę odczytuje `jobs "jN"`.

Zadanie, którego proces nadzorujący zakończył się bez jego ukończenia, ma stan
`lost`: jego program może nadal działać, ale nic nie zapisuje jego wyjścia ani
zmian. Stan jest ustalany przy każdym odczycie: każde nadzorowane zadanie
trzyma blokadę, którą system operacyjny zwalnia, gdy proces nadzorujący się
kończy, niezależnie od sposobu zakończenia.

Zakończone zadania, których koniec jest starszy niż `output.spool_ttl`, są
usuwane wraz z wyjściem przy wyświetlaniu zadań i przy uruchomieniu
nadzorcy. Zadania uruchomione nigdy nie są usuwane.

`remove` na rekordach `job` usuwa zakończone zadania: wpis każdego zadania w
tablicy zadań i jego zachowane wyjście w katalogu stanu. Wpisy zadań i ich
wyjście są wewnętrznym stanem konsoli, a nie plikami użytkownika, więc usunięcie
nie dodaje wpisu kosza, nie może zostać cofnięte i nie jest oznaczane jako
nieodwracalne. Można usunąć zadania w stanach `exited`, `failed`, `stopped`,
`timed_out`, `stalled`, `limit` i `lost`; dla zadania `lost` usuwane są tylko
wpis i wyjście, a program, który nadal działa, nie otrzymuje sygnału. Zadanie w
stanie `running` lub `suspended` jest odrzucane z `E_JOB_STATE`; `stop` kończy je
najpierw. Wejście jest sprawdzane w całości przed usunięciem pierwszego zadania.
Każde usunięte zadanie daje jeden rekord `effect` z `kind` i `action` równymi
`remove`, `target` równym `job:<id>` oraz ostatnim rekordem `job`. Usunięty
identyfikator nie jest używany ponownie, a późniejsze odwołanie do niego kończy
się błędem `E_UNKNOWN_JOB`.

`stop`, `suspend` i `resume` na rekordach `job` zgłaszają każde zadanie, na którym
zadziałały, jako jeden cel ze zmianą działania `state`, `path` `job:<id>` oraz
`before` i `after` zawierającymi stan zadania, na przykład `running` i
`stopped`. Raport `jobs "j7" |> stop` podaje więc `targets 1` i nie zgłasza
`nothing_matched`.

Oczekiwanie na kilka zadań. Bez `id` `wait` czeka na zadania sesji, które działały
w chwili rozpoczęcia wywołania; `state` je zawęża. `until` określa, co kończy
oczekiwanie:

* `any_finished`: kończy się jedno z zadań. Jest to wartość domyślna, gdy podano
  `wait`;
* `all_finished`: kończy się każde z zadań;
* `any_failed`: jedno z zadań kończy się w stanie innym niż `exited` albo kończą
  się wszystkie. Zadanie, które kończy się z `exit_code` 0, ma stan `exited`;
  każde inne zakończenie (`failed`, `stopped`, `timed_out`, `stalled`, `limit`,
  `lost`) jest niepowodzeniem;
* `output`: wiersz wyjścia jednego z zadań pasuje do wyrażenia regularnego
  `match`, którego `until: output` wymaga. Wiersze zapisane przed wywołaniem są
  liczone. Rekord każdego zadania z dopasowaniem zawiera w `stdout` pierwsze 3
  pasujące wiersze.

`until` bez `wait` czeka do `run.max_wait`; `wait: 0s` sprawdza raz i nie czeka.
`wait` większe niż `run.max_wait` (domyślnie `10m`) jest skracane do tej wartości.
Wynikiem są zadania, które się zakończyły, po jednym rekordzie `job` z `state`,
`exit_code` i `diagnostics`, oraz nagłówek z `until`, `waited`, `finished` i
`running`. Gdy limit kończy oczekiwanie, zanim warunek jest spełniony, wynik nie
jest błędem: nagłówek zawiera `timed_out_wait: true` i `note`, a rekordy wymieniają
także zadania, które nadal działają. Wywołanie bez zadań, na które można czekać,
wraca od razu z notatką. `until` i `match` z `id` są odrzucane
(`E_INVALID_VALUE`); `match` bez `until: output` jest odrzucane z
`E_INVALID_VALUE`, a `until: output` bez `match` z `E_MISSING_PARAM`.

### Kilka zadań wskazanych identyfikatorami

`id` przyjmuje także listę identyfikatorów. Wywołanie zwraca wtedy jeden rekord
`job` dla każdego wskazanego zadania, w kolejności listy bez `id` (najpierw
zadania uruchomione i zawieszone, potem zakończone, każda grupa według
identyfikatorów), a pozostałe parametry listy dotyczą wyłącznie tych zadań:
`state` je zawęża, a `wait` i `until` czekają na nie łącznie. Jest to zebranie
wyników zadań uruchomionych w tle w jednym kroku, odpowiednik `Promise.all`,
`wait` z kilkoma identyfikatorami procesów w bash i `Wait-Job` z kilkoma
zadaniami w PowerShell. Każdy identyfikator musi wskazywać zadanie sesji;
nieznany identyfikator kończy całe wywołanie błędem `E_UNKNOWN_JOB`, zanim
cokolwiek zostanie oczekiwane. Lista jest odrzucana z `view: output` i
`view: result` (`E_INVALID_VALUE`), które odczytują jedno zadanie.

Z listą `wait` bez `until` kończy się, gdy skończy się jedno z zadań, tak jak bez
`id`. `until: all_finished` czeka na każde zadanie, `until: any_failed` kończy
oczekiwanie przy pierwszym niepowodzeniu, aby wywołujący mógł zatrzymać
pozostałe zadania, a `until: any_finished` zwraca pierwsze zadanie, które się
zakończy, czyli odpowiednik `Promise.race`. Gdy limit czasu kończy oczekiwanie
jako pierwszy, wynik nie jest błędem: nagłówek zawiera `timed_out_wait: true`, a
rekordy wymieniają zadania, które nadal działają i które kolejna instrukcja
programu może zatrzymać poleceniem `stop`.

Rekordy zadań, które uruchomiła inna sesja, wyświetlane z `all_sessions: true`, nie
podają nazw swoich plików wyjściowych: wynik podaje tylko pliki zadań sesji, która
je odczytuje.

### Postęp zadań weryfikacji

Zadanie uruchomione przez `test.run`, `test.failed` lub `project.check` zgłasza
postęp w czasie działania, więc stan długiej kontroli odczytuje się bez surowego
wyjścia. Rekord zadania ma dla niego dwa pola:

* `progress`: ostatni raport, z `line` (liczniki bez czasów, na przykład
  `41/118 tests`), `done`, `total`, `passed`, `failed`, `percent`, `estimate`
  (oczekiwany całkowity czas, z historii wcześniejszych uruchomień) oraz, dla
  kroku `project.check`, `begun` (początek całej kontroli);
* `progress_line`: wiersz dla czytelnika, który `jobs` buduje przy każdym odczycie
  z `progress` i zegara, więc czas jest czasem odczytu:

```text
running · 41/118 tests · elapsed 12s · est. 30s
```

Wiersz zawiera najpierw stan zadania, a potem liczniki, upłynięty czas i
oszacowanie. Część nieznana jest pomijana: pierwsze uruchomienie projektu nie ma
oszacowania, a framework, który zapisuje raport dopiero po zakończeniu (`bun`,
`vitest`, `jest`, `pytest`), nie ma liczników. Upłynięty czas kroku
`project.check` jest liczony od początku kontroli. Liczniki pochodzą z ostatniego
zdarzenia postępu, które zadanie emituje najwyżej raz na 2 sekundy oraz gdy
ukończony udział zmienił się o 5 procent lub więcej; `jobs "<id>"` nigdy więc nie
pokazuje liczników starszych niż kilka sekund. Zadanie zakończone, zadanie
`run` i zadanie bez czytelnika swojego wyjścia nie mają `progress_line`.

Ten sam wiersz jest komunikatem powiadomień o postępie serwera MCP dla tych
poleceń (zob. `test.run`, `analyze.check` i `project.check`).

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `id` | `text \| list<text>` | brak | Identyfikator zadania, taki jak j7, albo lista identyfikatorów wybierająca te zadania; z listą wywołanie zwraca jeden rekord na zadanie i czeka na nie łącznie. |
| `state` | `enum(any\|running\|suspended\|exited\|failed\|stopped\|timed_out\|stalled\|limit\|lost)` | `any` | Stan zadań do wyświetlenia. |
| `head` | `int` | brak | Liczba zwracanych pierwszych wierszy wyjścia. |
| `tail` | `int` | brak | Liczba zwracanych ostatnich wierszy wyjścia. |
| `stream` | `enum(both\|stdout\|stderr)` | `both` | Strumień wyjścia do odczytu. |
| `since` | `text` | brak | Kursor wcześniejszego odczytu; zwracane jest tylko nowsze wyjście. |
| `wait` | `duration` | `0s` | Czas oczekiwania na zakończenie zadania; bez id na zadania z until, do run.max_wait. |
| `until` | `enum(any_finished\|all_finished\|any_failed\|output)` | any_finished, gdy podano wait; tylko bez id albo z listą identyfikatorów | Warunek kończący oczekiwanie na uruchomione zadania: zakończyło się jedno, zakończyły się wszystkie, jedno zakończyło się bez powodzenia (albo zakończyły się wszystkie) albo pasuje wiersz wyjścia. |
| `match` | `regex` | brak | Wzorzec wiersza wyjścia, na który czeka until: output. |
| `view` | `enum(status\|output\|result)` | `status` | Stan, wyjście lub wynik końcowy zadania. |
| `filter` | `regex` | brak | Zwraca tylko pasujące wiersze wyjścia. |
| `context` | `int` | `0` | Wiersze kontekstu wokół wierszy pasujących do filter. |
| `dedupe` | `bool \| enum(off\|identical\|numbers)` | `off` | Zwija kolejne identyczne wiersze wyjścia; numbers zwija także wiersze różniące się tylko liczbami. |
| `all_sessions` | `bool` | `false` | Wyświetla zadania każdej sesji; domyślnie wyświetlane są tylko zadania bieżącej sesji. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `job` |

Tylko źródło. Tworzy rekordy `job`.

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

Wyświetl uruchomione zadania.

```nurt example
jobs state: running
```

```text expected
j7  running  cargo build
```

Wyświetl zadania każdej sesji wraz z ich etykietami.

```nurt example
jobs all_sessions: true |> select label
```

Odczytaj wyjście zadania `j7` zapisane po wcześniejszym odczycie.

```nurt example
jobs "j7" view: output since: "120.4"
```

Poczekaj do jednej minuty na zadanie `j7` i zwróć jego rekord końcowy.

```nurt example
jobs "j7" view: result wait: 60s
```

Poczekaj na zakończenie pierwszego z uruchomionych zadań; wynikiem jest jeden rekord
na zadanie, które się zakończyło.

```nurt example
jobs wait: 10m
```

Poczekaj, aż zakończy się każde uruchomione zadanie.

```nurt example
jobs until: all_finished wait: 30m
```

Zbierz wyniki trzech zadań w tle w jednym kroku.

```nurt example
jobs ["j1", "j2", "j3"] until: all_finished wait: 5m
```

Zakończ oczekiwanie przy pierwszym niepowodzeniu spośród dwóch zadań.

```nurt example
jobs ["j1", "j2"] until: any_failed wait: 5m
```

Poczekaj, aż serwer w tle zgłosi gotowość.

```nurt example
jobs until: output match: /listening on port \d+/ wait: 2m
```

Usuń wszystkie zadania, które zakończyły się kodem 0, wraz z ich wyjściem.

```nurt example
jobs state: exited |> remove
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_UNKNOWN_JOB` | Żadne zadanie nie ma tego identyfikatora. | Użyj jednego z identyfikatorów w `candidates`. |
| `E_UNKNOWN_JOB` | Zadanie należy do innej sesji. | Dodaj `all_sessions: true`. |
| `E_INVALID_VALUE` | `match` bez `until: output` albo `until` z `id`. | Dodaj `until: output` albo usuń parametr. |
| `E_MISSING_PARAM` | `until: output` bez `match`. | Dodaj `match` ze wzorcem wiersza. |
| `E_JOB_STATE` | `view: result` dla zadania, które nadal działa. | Dodaj `wait:` albo odczytaj `view: status`. |
| `E_JOB_STATE` | `remove` dla zadania uruchomionego lub zawieszonego. | Zakończ zadanie poleceniem `stop`, a następnie usuń je. |
| `E_CONFIG` | Silnik nie ma katalogu stanu. | Skonfiguruj katalog stanu silnika. |

<a id="related"></a>

## Powiązane

`run`, `retry`, `stop`, `suspend`, `resume`, `remove`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
