<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/report.md -->
<!-- Responsibility:   Documents Effect report and request envelope. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="effect-report-and-request-envelope"></a>

# Raport skutków i koperta żądania

| Format | Schemat | Typy Rust |
|---|---|---|
| `nurt-report/1`, raport skutków jednego programu | `schemas/nurt-report-1.schema.json` | `nurt_contracts::report` |
| `nurt-request/1`, koperta żądania | `schemas/nurt-request-1.schema.json` | `nurt_contracts::envelope::Request` |
| `nurt-response/1`, odpowiedź na żądanie | `$defs/response` schematu żądania | `nurt_contracts::envelope::Response` |

Wszystkie trzy są dokumentami JSON w UTF-8; CBOR jest kodowaniem równoważnym.
Każdy niesie wersję `"nurt": "MAJOR.MINOR"`, obecnie `"1.0"`. W obrębie wersji
głównej 1 formaty zyskują wyłącznie pola opcjonalne i nowe wartości
wyliczeń kodów; czytnik ignoruje pola raportu, których nie zna. Nazwa produktu
nigdy nie pojawia się w wyjściu programu.

<a id="1-principles-of-the-report"></a>

## 1. Zasady raportu

1. Raport pokazuje skutek, a nie sam fakt, że coś się wykonało: cele, zmienione
   i usunięte pliki wraz z ich liczbą i łącznym rozmiarem, rozmiary i skróty
   przed i po, próbkę różnic, podsumowanie operacji zbiorczych oraz
   nietypowe skutki.
2. Raport niesie numer operacji `op` i nic więcej o koszu. Żadne pole,
   flaga ani zdanie raportu nie podaje, czy, jak ani do kiedy operację można
   cofnąć; nie ma stanu kosza ani wygaśnięcia. Pierwszy wiersz tekstu podaje ten numer jako `undo <op>`,
   operand polecenia `undo`, i nic więcej. Stan wpisów kosza pokazuje
   wyłącznie jawne zapytanie `history`. Raport `undo` i `redo` jest zwykłym
   raportem skutków.
3. `irreversible` jest obecne tylko wtedy, gdy skutek jest nieodwracalny. Jego
   brak nie niesie żadnej informacji o cofnięciu.
4. `notable` opisuje nietypowe skutki. Nigdy niczego nie blokuje; polityka
   należy do wywołującego.
5. Listy są pomijane, gdy są puste, a pola opcjonalne, gdy ich brak, tak aby
   raport zwykłego skutku pozostawał krótki.

<a id="2-report-fields"></a>

## 2. Pola raportu

| Pole | Typ | Znaczenie |
|---|---|---|
| `nurt` | tekst, wymagane | wersja formatu `1.<minor>` |
| `status` | kod, wymagane | wynik, sekcja 3 |
| `verdict` | `OK`, `ERROR`, `DECISION` | werdykt wyniku, sekcja 4.1; ustawiany, gdy raport jest redukowany do odpowiedzi, nieobecny w raporcie takim, jaki buduje wykonawca |
| `kind` | tekst, wymagane | polecenie zmieniające albo polecenie źródłowe programu odczytującego (`replace`, `remove`, `run`, `find`); `request` dla błędów koperty wykrytych, zanim znany jest jakikolwiek program |
| `op` | liczba całkowita od 1 | wpis logu operacji; nieobecne dla programów odczytujących, podglądów i programów zmieniających bez celów |
| `ran` | tekst | kanoniczny tekst programu, który się wykonał; obecne tylko wtedy, gdy zastosowano poprawki albo zamiast zapisanego tekstu wykonał się inny program: odczytanie zdania, przyjęty kandydat lub uzupełniony parametr |
| `elevated` | `true` | obecne tylko wtedy, gdy operacja wykonała się z podwyższonymi uprawnieniami |
| `backend` | `self`, `broker`, `sudo`, `doas`, `run0` | backend podwyższania uprawnień, który wykonał operację; obecne tylko z `elevated` |
| `as_user` | tekst | konto, jako które wykonała się operacja, gdy wywołanie podało `as_user` |
| `elevation_reason` | `permission_denied`, `elevated_entry`, `elevated_layer` | dlaczego operacja została wykonana z podwyższonymi uprawnieniami bez takiego żądania: `privilege: auto` powtórzyło etap po odmowie, `undo` lub `redo` wpisu z podwyższonymi uprawnieniami zostało wysłane do backendu albo wywołanie dotyczące warstwy uruchomienia podwyższonego (`sandbox.show`, `sandbox.changes`, `sandbox.commit`, `sandbox.discard`, `run … sandbox: "sb<N>"`) zostało wysłane do backendu warstwy |
| `verified` | `true` | występuje tylko wtedy, gdy `verify` wykonało się po zmianie i przeszło; pierwszy wiersz wyniku zawiera słowo `verified` |
| `ast_hash` | `sha256:<64 hex>` | skrót drzewa składni, patrz `syntax-tree.md` |
| `result_file` | ścieżka | plik zawierający pełny wynik (UTF-8), gdy wynik został zapisany do pliku (`save_to` lub `output.results_dir`) |
| `corrections` | lista | poprawki zastosowane do tekstu programu: `id`, `rule` (`L`, `T`, `V`, `B` lub `P` i dwie cyfry), `class` (`C`, `S`, `F`, `P`), `at` (`line`, `column`, `length`), `from`, `to`, `kind`, `alternatives` |
| `targets` | obiekt | `count` (wymagane), `files`, `directories`, `bytes`, `listed` (liczba wpisów `changes` na tej stronie) |
| `summary` | obiekt | `files_created`, `files_modified`, `files_deleted`, `files_renamed`, `directories_created`, `directories_deleted`, `replacements`, `lines_added`, `lines_removed`, `bytes_before`, `bytes_after`, `bytes_freed`, `lsp_edits`, `syntax_edits` (edycje, które wprowadził każdy silnik `code.rename`; pierwszy wiersz wyniku podaje `engine lsp`, `engine syntax` albo `engine lsp N + syntax M`) |
| `changes` | lista | zmienione cele na tej stronie, sekcja 5 |
| `diff` | lista | fragmenty różnic w formacie unified: `path`, `raw_path`, `old_start`, `old_len`, `new_start`, `new_len`, `lines` (prefiks `+`, `-` lub spacja albo wiersz znacznika `\ No newline at end of file`), `header` |
| `bulk` | obiekt | podsumowanie operacji zbiorczej: `by_directory` i `by_extension` (od największych, z `count` i `bytes`; katalog, który nie jest poprawnym Unicode, ma także `raw_directory`), `sample_head`, `sample_tail` (oraz `raw_sample_head`, `raw_sample_tail`, gdy próbkowany cel nie jest poprawnym Unicode) |
| `exec` | rekord `exec` | program, który się wykonał |
| `job` | rekord `job` | program, który kontynuuje w tle; obecne, gdy status to `running` |
| `sandbox` | rekord `sandbox` | warstwa z kopiowaniem przy zapisie, w której działał program (`run … sandbox: true`), z pierwszymi 20 zmianami jako rekordy `change` z `store: layer` w polu `changes`; zmiany warstwy nie są zmianami systemu i nigdy nie trafiają do `changes`, `@changed` ani do dziennika |
| `test` | rekord `test_run` | przebieg testów |
| `analysis` | rekord `analysis` | werdykt analizy |
| `git` | rekord `git_effect` | skutek dla repozytorium |
| `records` | obiekt | wynik programu odczytującego: `type` (typ rekordu), `matched`, `header` (rekord nagłówka strumienia), `rows` |
| `notable` | lista | nietypowe skutki w malejącej kolejności ważności, sekcja 6 |
| `irreversible` | niepusta lista | skutki nieodwracalne, sekcja 7 |
| `error` | obiekt | błąd języka, sekcja 8 |
| `exit` | liczba całkowita od 0 do 255 | kod instrukcji `exit`, która zakończyła program; `nurt` kończy się tym kodem; nieobecny, gdy program nie wywołał `exit` |
| `trace` | niepusta lista tekstów | wiersze śladu wykonania, sekcja 2.3; obecny tylko wtedy, gdy wywołanie podało `trace: true` albo program zawiera `with trace: true` |
| `next_cursor` | tekst | kursor następnej strony; nieobecny na ostatniej stronie |
| `continuation` | obiekt | co pomija skrócona odpowiedź i jak odczytuje to `next`, sekcja 2.1 |
| `timing` | obiekt | `parse_ms`, `read_ms`, `plan_ms`, `apply_ms` (szczegółowość `detailed`) |
| `parts` | lista | części konstrukcji sterującej w kolejności, sekcja 2.1 |
| `parts_total` | liczba całkowita | liczba części, gdy `parts` jest skrócone do pierwszych 200 |
| `background` | niepusta lista | wyniki wcześniejszych wywołań sesji, które zakończyły się w tle od poprzedniej odpowiedzi sesji, każdy podany raz, sekcja 2.4 |

<a id="21-parts-of-a-control-construct"></a>

### 2.1 Części konstrukcji sterującej

Program zawierający konstrukcję sterującą (`when`, `each`, `repeat`, `while`,
`steps`, wywołanie funkcji) jest jedną operacją i jednym wpisem kosza; `op`
jest numerem wpisu, a `kind` słowem konstrukcji. Raport wymienia części po
kolei w `parts`, każdą z:

| Człon | Znaczenie |
|---|---|
| `at` | miejsce części: `when`, `when.branch[2]`, `each.iteration[3]`, `steps.step[1]`, `call rotate.step[2]` |
| `kind` | `branch` (wybrana gałąź), `iteration`, `step`, `loop` (sumy pętli) |
| `condition` | wartość warunku wybranej gałęzi; `false`, gdy żadna gałąź się nie wykonała |
| `branch` | numer wybranej gałęzi od 1; gałąź `otherwise` jest o jeden za ostatnim warunkiem |
| `command` | polecenie, którego skutek raportuje krok |
| `targets` | liczba celów, które część zmieniła |
| `ok` | `false` dla części, która zawiodła |
| `rolled_back` | skutki części zostały wycofane (części, które zawiodły lub zostały cofnięte przez niepowodzenie późniejszej części) |
| `irreversible` | skutków części nie można wycofać; są wymienione w `irreversible` |
| `error` | kod błędu, który zakończył część |
| `iterations` | liczba iteracji części `loop` |
| `op` | wpis kosza części, która ma własny wpis; iteracje pętli z `atomic: false` go nie mają, pozostają we wpisie konstrukcji |
| `note` | uwaga: limit zakończył pętlę, podgląd planuje jedną iterację |

Gdy część zawodzi, cała konstrukcja jest wycofywana: status to `rolled_back`,
`error.details.restored` wymienia to, co przywrócono, a
`error.details.not_rolled_back` wymienia części, które katalog oznacza jako
nieodwracalne i które doszły do swojego skutku. Części, która zawiodła przed
skutkiem albo w ogóle nie działała, wykaz nie zawiera. Podgląd wymienia każdą
taką część planu. `parallel: N` w `each` odczytuje każdą iterację dwa razy, raz
aby znaleźć jej cele i raz aby ją wykonać, oraz porównuje ścieżki po
składnikach, z obydwoma separatorami i bez rozróżniania wielkości liter; w tym
samym czasie działa tylko odczyt i planowanie iteracji, a ich zmiany są
stosowane pojedynczo wewnątrz jednej transakcji. Iteracje uruchamia
jednocześnie tylko wtedy, gdy ich cele są rozłączne i żadna iteracja nie
przywraca własnych zmian po niepowodzeniu (`try`, łańcuch z `&&` lub `||`
albo pętla z `atomic: false`, także w funkcji, którą wywołuje), ponieważ
iteracje dzielą punkty zapisu jednej transakcji; ustala to przez
zaplanowanie każdej iteracji przed startem; w przeciwnym razie iteracje
wykonują się po kolei, a część `loop` mówi o tym w `note`. Z `preview: true`
`repeat` lub `while` planuje jedną iterację (liczba iteracji jest znana dopiero
po wykonaniu, `note` to podaje), a `each` planuje każdą iterację; status to
`planned`, `changes` wymienia skutki każdej części i nic nie jest zmieniane.
Pętla z `atomic: false` zachowuje iteracje ukończone przed niepowodzeniem w
jednym wpisie konstrukcji: przywracane są tylko zmiany iteracji, która
zawiodła, `changes` ich nie wymienia, jej części `step` mają status
`rolled_back`, a raport wskazuje iterację, która zawiodła. Nic po pętli w
konstrukcji się wtedy nie wykonuje. `repeat` z `atomic: false`, który
osiąga swój limit, zachowuje swoje iteracje i kończy się błędem `E_LIMIT`;
`repeat`, którego zmiany są wycofywane przy limicie, kończy się błędem
`E_ROLLED_BACK` z przyczyną `E_LIMIT`. Blok `try`, który zawodzi, jest
przywracany w ten sam sposób, zanim wykona się jego blok `on_error`.

Rekordy (`exec`, `job`, `test`, `analysis`, `git`, `records.header` i
`records.rows`) pojawiają się w swojej postaci JSON zdefiniowanej przez formaty
wartości i rekordów; schemat raportu nie ogranicza ich pól. Wyniki domenowe,
które nie mieszczą się we wspólnych polach, są niesione przez rekord w nazwanym
polu opcjonalnym; nowa domena dodaje nowe pole opcjonalne tego samego rodzaju.

Pola oznaczone w schemacie `x-nurt-volatile` (`op`, `result_file`,
`next_cursor`, `timing`) różnią się między przebiegami tego samego programu i
są ignorowane przy porównywaniu raportów.

<a id="23-trace-of-the-execution"></a>

### 2.3 ślad wykonania

Przy opcji wywołania `trace: true` albo wewnątrz bloku `with trace: true { … }`
egzekutor zapisuje w `trace` jeden wiersz dla każdej rozpoczętej instrukcji i dla
podejmowanych decyzji, w kolejności wykonania. Wiersz to `+`, powtórzony jeszcze raz
dla każdego obejmującego bloku, spacja, `L` i numer wiersza instrukcji w programie,
dwie spacje i treść:

| Wiersz | Treść |
|---|---|
| instrukcja | pierwszy wiersz instrukcji tak, jak został zapisany, bez wcięcia |
| `when` | `when: branch N`, `when: otherwise` albo `when: no branch holds`, po instrukcji |
| pętla | `iteration N`, przed instrukcjami iteracji |
| `let` | `let NAME = TEXT`, po instrukcji; `TEXT` to skalar jako tekst, `list of N` dla listy i nazwa typu dla każdej innej wartości, skrócone do 80 znaków |

Ślad pokazuje, co się wykonało, a nie co zawiodło: błąd jest w składniku `error`.
Sonda, która planuje iteracje `parallel` przed ich uruchomieniem, nie jest
śledzona, a sprzątania `on_exit` i `on_signal` są śledzone, gdy się wykonują.
Składnik nie jest częścią skutku i nie jest zapisywany w koszu. W wyniku
tekstowym wiersze następują po wierszu `defaulted …` i nie są skracane.

<a id="21-continuation-of-a-shortened-response"></a>

### 2.1 Kontynuacja skróconej odpowiedzi

Każda odpowiedź, która pomija wiersze, rekordy, bajty lub końce długich
wierszy, niesie pole `continuation`:

| Pole | Typ | Znaczenie |
|---|---|---|
| `id` | tekst | krótki identyfikator, `c1`, `c2`, … w obrębie sesji konsoli |
| `unit` | `lines`, `records`, `bytes` | jednostka części |
| `shown` | liczba całkowita | jednostki w dotąd udzielonych odpowiedziach |
| `remaining` | liczba całkowita | jednostki jeszcze niepodane; `-1`, gdy nie jest to znane z góry (zapytanie kontynuowane po kursorze, takie jak `logs`) |
| `cut_lines` | liczba całkowita | wiersze pokazanej części, które zostały skrócone przez `max_line` lub `max_chars` |

Pierwszy wiersz tekstu odpowiedzi kończy się `more: next`, gdy kontynuacja jest
najnowsza, a w przeciwnym razie `more: next c3`. Polecenie `next` zwraca
następną część i nigdy nie oblicza wyniku ponownie. Powiadomienia
`truncated_lines` i `limit_reached` pozostają i zyskują opcjonalne pole
`continuation`: identyfikator (`c3`) kontynuacji odpowiedzi, nieobecny, gdy nic
nie jest kontynuowane. Zdanie `read_hint` rekordu `exec` już nie istnieje:
plik buforowy przebiegu pozostaje, jego ścieżka pozostaje w rekordzie
(`output_file`, `stdout_file`, `stderr_file`), a kontynuacja odczytuje z tego
pliku pominięte wiersze. Wynik będący wyborem wierszy (`show: errors`) jest
kontynuowany od pierwszego wiersza pliku. Zachowane wyniki podlegają kluczom
`continuation.max_age`, `continuation.max_count` i `continuation.max_size`;
kontynuacja, która wygasła, kończy się błędem `E_CONTINUATION_EXPIRED`.

<a id="2-4-results-that-end-in-the-background"></a>

### 2.4 Wyniki kończące się w tle

Host obsługujący agentów (`nurt serve`, `nurt mcp`) nie trzyma wywołania dłużej niż 3,5 s.
Wywołanie, które do tego czasu się nie skończyło, odpowiada od razu statusem
`running` i rekordem `job`, którego `id` nazywa wywołanie (`c1`), a `delivery`
ma wartość `next_answer`; wywołanie trwa dalej w tle, także gdy zawiera potok,
przekierowanie, `steps` albo `verify`. Program `run`, który po `wait` polecenia
`run` przeszedł w zadanie (`j3`), jest śledzony tak samo. Gdy wywołanie albo
zadanie się skończy, jego wynik jest zachowywany dla sesji, a następna
odpowiedź sesji podaje go raz w `background`, z polami:

| Pole | Znaczenie |
|---|---|
| `id` | identyfikator wywołania (`c1`) albo zadania (`j3`) |
| `program` | program wywołania |
| `kind`, `status` | rodzaj i status raportu zakończonego wywołania |
| `elapsed_ms` | milisekundy od początku wywołania do jego końca |
| `op` | wpis dziennika zmiany, dla `undo` |
| `text` | wynik w postaci tekstowej, taki jak odpowiedź wywołania |

Postaci tekstowe zapisują każdy wynik przed wynikiem odpowiedzi jako wiersz
`finished in the background: c1 · 41.2s · <program>`, a pod nim jego tekst
wcięty o dwie spacje; te wiersze nie wliczają się do `budget_chars`. Podgląd i
anulowane wywołanie nigdy nie przechodzą w tło, a wiersz poleceń, którego
proces kończy się z wywołaniem, czeka na wywołanie.

<a id="3-status"></a>

## 3. Status

| Status | Znaczenie | Reguły |
|---|---|---|
| `ok` | program zakończył się; program zmieniający zastosował swój skutek | może nieść `error` dla sprawdzenia, które zawiodło po zastosowaniu skutku; skutek pozostaje |
| `planned` | podgląd (`preview: true`): cele i skutek obliczone, nic nie zmieniono; także polecenie krytyczne albo uruchomienie z podniesionymi uprawnieniami bez zatwierdzenia, które zawiera `error` `E_APPROVAL_REQUIRED` z problemem `approval_required` | brak `op`; werdykt to `DECISION` |
| `running` | program uruchomiony w tle nadal działa | wymagane `job` |
| `partial` | skutek zastosowano do części celów, na przykład cofnięcie wpisu zbiorczego, którego zachowana zawartość została częściowo zwolniona dla miejsca na dysku | wymagane `op`; `irreversible` lub `error` wymienia resztę |
| `rolled_back` | skutek zastosowano i cofnięto, ponieważ późniejsze sprawdzenie zawiodło | wymagane `error` (`E_ROLLED_BACK` z `cause`) |
| `failed` | program zatrzymał się z błędem | wymagane `error` |

Program zatrzymany przez swój limit czasu, limit zasobów lub anulowanie kończy
się `failed` i błędem `E_TIMEOUT`, `E_LIMIT` lub `E_CANCELLED`.

<a id="4-verbosity"></a>

## 4. Szczegółowość

| Poziom | Zawartość |
|---|---|
| `quiet` | pierwszy wiersz, sekcja 4.1, i nic poza notatkami: uruchomienie (`exec`) to `OK run · exit_code 0 · 3.2s · cargo: 0 errors, 3 warnings · full: <file>`, udana zmiana to `OK replace · 2 repl · 1 file · undo 19775`; bez `cwd` i `command` uruchomienia, co najwyżej 3 notatki jednego kodu (pozostałe są jedną notatką `+N`), identyczna notatka raz, bez notatki `exit_nonzero` dla uruchomienia (jego wiersz podaje kod zakończenia), bez wpisów o ważności `info`; bez zmian i bez różnic. Uruchomienie, które nie zakończyło się powodzeniem, dodaje pod swoim wierszem pierwsze 3 błędy znanego narzędzia albo ostatnie 5 wierszy wyjścia |
| `normal` (domyślny) | pierwszy wiersz, przyczyna lub zawartość, zmiany do `limit` (domyślnie 50), próbka różnic do `report.diff_max_hunks` (20) fragmentów i `report.diff_max_lines` (200) wierszy, `bulk` dla operacji zbiorczych, a następnie fakty o wywołaniu, sekcja 4.2 |
| `detailed` | wszystkie zmiany i różnice, stronicowane przez kursor, wiersz `targets`, każdy test przebiegu testowego oraz `timing` |

Operacja jest operacją zbiorczą od `report.mass_threshold` (200) celów. Na
poziomie `normal` pokazuje sumy, dziesięć największych katalogów i
rozszerzeń, pięć celów od początku i dwa od końca oraz `notable`. Pełna lista
celów jest zawsze dostępna przez kursor; nic nie jest ukrywane.

<a id="41-first-line-and-verdict"></a>

### 4.1 Pierwszy wiersz i werdykt

Pierwszy wiersz każdego wyniku tekstowego (`text`, `markdown` i `compact`) jest
werdyktem, jednym z trzech wzajemnie wykluczających się słów, po którym następują
polecenie, skutek w skrócie oraz, gdy jest coś do zrobienia, następny krok jako
gotowy program albo opcja wywołania. Części są oddzielone ` · `. Słowa `OK`,
`ERROR` i `DECISION` są takie same w każdym języku tekstu. Postać JSON niesie to
same słowo w polu `verdict`.

| Werdykt | Kiedy |
|---|---|
| `ERROR` | raport zawiera błąd, który nie prosi o decyzję; uruchomienie, które nie zakończyło się kodem 0 (albo zakończyło się sygnałem, limitem czasu lub zablokowaniem), z wyjątkiem wyszukiwania, które nic nie znalazło (kod 1 programów `rg`, `grep`, `git grep` i podobnych), przebieg testów, który zawiódł albo się nie odbył, analiza, która nie przeszła, i kontrola projektu, która zawiodła, chociaż sam program się zakończył (odczyt zadania przez `jobs` albo zapisanego przebiegu testów przez `test.show` nie jest takim uruchomieniem: werdykt to `OK`, a pierwszy wiersz podaje stan i kod zakończenia zadania); lista ustaleń (`git.review`), która zawiera ustalenie o wadze `error` |
| `DECISION` | wynik czeka na zatwierdzenie lub wybór: status `planned`; błąd `E_CONFIRM`, `E_APPROVAL_REQUIRED` lub `E_AMBIGUOUS`; `E_LIMIT` z problemem `approval_required`; operacja repozytorium (`git.merge`, `git.rebase`, `git.pull`), która zatrzymała się z konfliktami do rozstrzygnięcia, błąd `E_GIT_CONFLICT` z zastosowanym skutkiem |
| `OK` | każdy inny wynik |

Pętla, której warunek czyta `exit_code`, podaje kod zakończenia, na który
czeka. Gdy ten warunek kończy pętlę (`repeat until: exit_code == 1` albo
`while exit_code == 0`, którego warunek przestaje być spełniony), ostatni
program jest wierszem rekordów, raport nie ma pola `exec`, a kod zakończenia
tego programu nie jest wynikiem programu: werdykt to `OK`, a proces `nurt`
kończy się kodem 0. Dotyczy to wyłącznie kodu zakończenia różnego od 0: pętla
zakończona programem, który zakończył się kodem 0 (`repeat until: exit_code ==
0`), zachowuje ten program w `exec`. Pętla zakończona innym warunkiem, przez
`break` albo przez limit podlega regule powyżej.

Reszta wiersza to, w tej kolejności, to, co wynik zawiera:

- dla błędu: kod, położenie w programie (`at 1:50`, wiersz i kolumna; krok wykonania jest tylko polem raportu JSON), komunikat, następnie
  pierwszy `fix` błędu, w przeciwnym razie jego pierwszy następny krok, w przeciwnym
  razie jego problem, liczniki znanego narzędzia w dowodach uruchomienia oraz
  `effect applied`. Wiersze pod pierwszym wierszem zawierają tylko pozostałe fakty
  błędu (`found`, `expected`, `sample`, `candidate`, `detail`, przyczyny); nie ma
  drugiego wiersza `error <code> ...`, który powtarza kod i komunikat. Błąd
  `DECISION` zachowuje swój wiersz `error <code> ...`, ponieważ pierwszy wiersz
  decyzji niesie ilość i sposób podjęcia decyzji, a nie komunikat;
- dla prośby o decyzję: kod błędu, stawka (cele, pliki, bajty), dla zatwierdzenia
  przyczyna, dla której jest potrzebne, i sposób podjęcia decyzji: `confirm:
  "<token>"` dla `E_CONFIRM`, `next: approve: true` dla odmowy czekającej na
  zatwierdzenie, `accept: <ref>` dla kandydatów `E_AMBIGUOUS`, `next: preview: false`
  dla planu. Tekst zatwierdzenia lub potwierdzenia nie ma pod pierwszym wierszem
  wiersza błędu (strefa, limity i powtórzony komunikat są faktami szczegółowości
  `detailed`); potwierdzenie wymienia próbkę ścieżek, które by usunęło;
- dla zmiany: liczniki skutku (`2 repl`, `1 file`, `lines +7 −7`,
  `41.2kib → 41.3kib`, `3.4gib freed`) albo `nothing matched`, gdy program nie
  miał celów;
- dla uruchomienia: `exit_code`, czas i liczniki znanego narzędzia; przy
  szczegółowości `quiet` także `full: <file>`; dla zakończonego zadania
  (`jobs "<id>"`) najpierw słowo `job` i jego identyfikator;
- dla przebiegu testów: liczniki (`2 failed`, `116 passed`), czas i identyfikator
  przebiegu; dla analizy liczniki jej ustaleń; dla operacji repozytorium przesunięcie
  głowy, gałąź i konflikty;
- dla analizy, która nie przeszła, chociaż nie znalazła błędu: kontrole, które nie
  zakończyły się stanem `ok`, każda jako jej nazwa i stan (`lint missing`);
- dla listy ustaleń (`git.review`): liczby błędów i ostrzeżeń (`2 errors · 1 warning`)
  albo `no findings`; dla rewizji krótki identyfikator, temat, gałąź i liczby plików i
  wierszy;
- dla odczytu: `matched` i `shown`;
- `warn: <codes>`: kody notatek o ważności `warning` lub `alert`, aby ostrzeżenie
  nie czekało na blok `notable`;
- `irreversible: <reasons>`: przyczyny wpisów `irreversible`;
- `undo <op>` dla wyniku, który ma numer operacji i nie jest prośbą o decyzję;
  uruchomienie, które nie zmieniło żadnego pliku, go nie ma, podobnie wynik,
  którego nieodwracalny skutek nie wskazuje żadnej ścieżki (zatrzymane zadanie,
  zmieniony zasób zdalny) albo wskazuje każdy cel;
- wywołanie, które czyta dalej: `more: next` (sekcja 2.1), zapisywane tylko gdy
  kontynuacja istnieje; kursor strony (`next_cursor`) jest polem raportu JSON, a
  nie częścią pierwszego wiersza.

Przykłady:

```text
OK replace · 2 repl · 1 file · undo 19775
OK remove · nothing matched
OK git.push · irreversible: remote_ref_updated
DECISION erase · E_APPROVAL_REQUIRED · critical command `erase` · next: approve: true
DECISION git.push · E_APPROVAL_REQUIRED · critical command `git.push` · next: approve: true
ERROR git.review · 2 errors · 1 warning
OK git.commit · 4a2da36 "feat: add files" · master · 2 files · lines +6 −0 · undo 5
ERROR write · E_EXISTS · `/home/user/a.txt` already exists: add `mode: overwrite` or `mode: append` · fix: write "/home/user/a.txt" "x" mode: overwrite
ERROR test.run · 2 failed · 116 passed · 12.4s · run-7
```

<a id="42-order-of-the-text"></a>

### 4.2 Kolejność tekstu

Dane, które rozstrzygają o następnym kroku, stoją bezpośrednio pod pierwszym
wierszem; liczniki i fakty o wywołaniu stoją na końcu:

1. pierwszy wiersz;
2. przyczyna niepowodzenia: fakty błędu, których nie mówi pierwszy wiersz, albo
   pierwsze błędy znanego narzędzia i koniec wyjścia uruchomienia, albo testy
   przebiegu testów, które nie przeszły, każdy jako `path:line:column test:
   assertion` (panika) lub `path:line:column E0308 text` (błąd kompilatora), pozostałe
   wiersze komunikatu we wcięciu pod spodem;
3. zawartość: rekordy odczytu, zmiany, różnice, podsumowanie zbiorcze i wyjście
   uruchomienia (`stdout`, a potem `stderr`, gdy nie jest puste), tak jak zawiera je
   rekord: ostatnie 5 wierszy uruchomienia, które zakończyło się kodem 0 i ma
   `diagnostics` albo liczniki znanego narzędzia w swoim `digest`, w przeciwnym razie
   pierwsze i ostatnie 10 wierszy wyjścia dłuższego niż 20 wierszy, zgodnie z
   opcjami `show`, `head`, `tail` i `filter`. Zakończone zadanie pokazuje swoje
   wyjście w ten sam sposób i nie pokazuje tabeli swoich metadanych, którą daje
   szczegółowość `detailed`. Strumień, który nie jest obcięty i jest jedynym z
   wyjściem, nie ma podpisu; strumień obcięty ma podpis `stdout last N of M lines
   (full: <file>)` z plikiem, który zawiera cały strumień, oraz `next page: cursor
   <c>` tylko dla zadania, które nadal działa, ponieważ wyjście uruchomienia, które
   się zakończyło, nie ma strony po swoim końcu;
4. fakty o wywołaniu: `corrected`, `ran`, `defaulted`, `targets` (przy
   szczegółowości `detailed`), `notable`, `irreversible`, `result file` i `timing`.
   Przy szczegółowości `detailed` także `cwd`, `command`, `decoded`, `pid` i rozmiary
   strumieni; przy `normal` rozmiary strumieni tylko wtedy, gdy wiersze wyjścia są
   pomijane. Wiersz `digest` jest zapisywany tylko wtedy, gdy wiersze są pomijane, i
   zastępuje rozmiary. Blok `notable` nie powtarza wpisu, który pierwszy wiersz mówi
   w całości (wpis nie ma ścieżki, liczby ani szczegółu, a wiersz nazywa jego kod po
   `warn:` albo mówi `nothing matched`), a uwagi o ważności `info`, które tylko podają
   kontekst uruchomienia, `detection_scope` i `post_stages_deferred`, są zapisywane
   tylko przy `detailed`; uwaga `detection_scope`, która wymaga działania (wykrywanie
   pominięto, ważność `notice`, albo skan przerwano, ważność `warning`), jest
   zapisywana przy każdej szczegółowości. Szczegółowość `quiet` pomija uwagi o ważności `info`. Wiersz `defaulted
   cwd=<directory>` jest zapisywany przy `detailed` tylko wtedy, gdy katalogiem jest
   `base`. Szczegóły błędu, które powtarzają pola uruchomienia (`command`, `pid`,
   `exit_code`, `elapsed` i podobne), są zapisywane tylko przy `detailed`.

Testy przebiegu testów, które przeszły lub zostały pominięte, są liczone w
pierwszym wierszu i wymieniane tylko przy szczegółowości `detailed` albo gdy
strona zawiera część testów przebiegu (filtr lub wybór pól).

Liczniki przebiegu znanego programu (`run` z `show: summary` albo `show: auto`)
są polem `diagnostics` rekordu: `tool`, `errors`, `warnings`, a dla programu,
który uruchamia testy, także `failed`, `passed` i `skipped` (testy
zakończone niepowodzeniem, powodzeniem oraz pominięte lub zignorowane). Wiersz
werdyktu zapisuje je w tej kolejności: `cargo: 2 failed, 116 passed, 3
skipped, 0 warnings`; `passed` jest zapisywane zawsze, gdy program podał testy,
`skipped` tylko gdy jest większe niż 0. Każdy z pierwszych błędów ma plik,
wiersz, kolumnę, kod i komunikat, a test, który nie przeszedł, ma miejsce
paniki albo asercji. `digest` przebiegu zakończonego kodem 0 zawiera te same
liczniki (`cargo: 0 errors, 116 passed, 0 warnings`). Całe wyjście pozostaje w
plikach `stdout_file` i `stderr_file`. Formaty, które czyta `run`, to formaty
`cargo` (budowa, `test`, `clippy`, `nextest`), `pytest`, `go`, `npm` (także
`jest`, `vitest`, `mocha`, `node --test`), `tsc`, `eslint`, `ruff`, `mypy`,
`make`, `gcc` i `clang` oraz `git`; nowe pola rekordu to `passed` i `skipped`
w `diagnostics`. Dla wyjścia programu, który nie jest żadnym z nich, `show:
summary` przebiegu zakończonego niepowodzeniem zwraca pierwsze 10 wierszy
błędów z 2 wierszami kontekstu, a potem ostatnie 5 wierszy; przebieg zakończony
kodem 0 zwraca ostatnie 5 wierszy, jak dotąd.

Nagłówek wyniku przebiegu testów, analizy lub operacji repozytorium (liczniki w
pierwszym wierszu) nie jest zapisywany ponownie pod nim przy `quiet` i `normal`;
odpowiedź, którą wytworzyła receptura, ma wiersz `recipe <name> (<scope>)`
bezpośrednio pod pierwszym wierszem. Tabela ma te kolumny przy `quiet` i `normal`,
a pozostałe pola przy `detailed` albo gdy wywołanie nazywa `fields`: `jobs` `id,
state, exit_code, elapsed, label`; `processes` `pid, name, user, memory`; `disks`
`mount, total, free, type`; ustalenia `path, line, severity, rule, message`;
konflikty `path, kind, markers, hunks` (fragmenty jako `1: 2-6`); symbole `name,
kind, path, line, end_line, container, signature, text`; odwołania `name, path,
line, column, role, container, text`; komórki notatnika `path, index, cell_type,
source, outputs_summary` (znacznik wersji pliku `etag` rekordów `code.*` zostaje
w postaci JSON, przy `fields` i przy `detailed`); `info` bez `name`,
`stem`, `extension`, `parent`, `created` i `accessed`. Komórki wiersza `parse` i
`split` są kolumnami tabeli.

<a id="43-paths-relative-to-base"></a>

### 4.3 Ścieżki względne wobec `base`

Gdy wywołanie podaje `base`, ścieżka tekstu leżąca pod nim jest zapisywana względem
niego (sam katalog to `.`), a wiersz `under <directory>`, który nazywa wspólny
przedrostek tabeli, nie jest zapisywany, gdy przedrostek leży pod `base`. Ścieżka
poza `base` pozostaje bezwzględna. Bez `base` tekst zachowuje ścieżki bezwzględne i
wiersz `under <directory>` dla tabeli, której ścieżki mają wspólny katalog. Postać
JSON zachowuje ścieżki bezwzględne.

<a id="5-changes"></a>

## 5. Zmiany

| `action` | Znaczenie |
|---|---|
| `create` | cel utworzony |
| `modify` | zawartość zmieniona |
| `delete` | cel usunięty |
| `rename` | cel przemianowany lub przeniesiony; `path` to ścieżka po zmianie, `from` to poprzednia ścieżka (wymagane), a `to` powtarza `path` |
| `attributes` | zmieniono tryb, własność lub kontrolę dostępu |
| `link` | dowiązanie utworzone lub zmienione |
| `truncate` | cel obcięty |
| `state` | zmieniono stan celu poza systemem plików; `path` to `<provider>:<name>` (na przykład `service:nginx`), `before` i `after` zawierają stany |

`flags` niesie dodatkowe znaczniki zmiany, na przykład `crlf` lub
`keys_created`.

Ścieżka, która nie jest poprawnym Unicode, jest zapisywana z U+FFFD w `path`,
`from` i `to`; zmiana ma wtedy także natywne bajty w `raw_path`, `raw_from` i
`raw_to` (standardowy base64), jak opisano dla ścieżek w `records.md`.

<a id="6-unusual-effects-notable"></a>

## 6. Nietypowe skutki (`notable`)

Każdy wpis ma postać `{code, severity, path?, raw_path?, count?, detail?}`;
`raw_path` zawiera natywne bajty `path`, gdy nie jest ono poprawnym Unicode;
wpisy są sortowane według ważności, `alert` jako pierwszy. Ważności w
kolejności rosnącej: `info`, `notice`, `warning`, `alert`. Tabela podaje
domyślną ważność; progi konfiguruje się w `report.notable.*`. Kody ze źródłem
„report” są wyprowadzane przez konstruktor raportu ze zmian; wszystkie
pozostałe kody są emitowane przez polecenie, które zaobserwowało warunek.

| Kod | Domyślnie | Źródło | Warunek |
|---|---|---|---|
| `outside_project` | alert | report | cel poza każdym katalogiem `scope.project_roots` (gdy ustawione) |
| `system_path` | alert | report | cel w katalogu systemowym |
| `home_config` | warning | report | konfiguracja w katalogu domowym (`~/.ssh`, `~/.config`, profile powłoki) |
| `mass_delete` | warning, alert przy dziesięciokrotności progu | report | usunięte pliki od `mass_files` (100), bajty od `mass_bytes` (1 GiB) lub udział od `mass_ratio` (80%) |
| `delete_tree` | notice | report | rekurencyjne usunięcie niepustego katalogu; `count` to liczba wpisów usuniętych w drzewie, łącznie z samym katalogiem, tak jak liczą je liczniki podsumowania |
| `overwrote_existing` | warning | report | istniejące pliki zastąpione przez zapis, przeniesienie lub kopię |
| `file_emptied` | warning | report | plik z zawartością stał się pusty |
| `size_shrunk` | warning | report | rozmiar zmalał o `shrink_ratio` (50%, pliki od 1 KiB) lub więcej |
| `many_per_file` | notice | report | `per_file_repl` (100) lub więcej zamian w jednym pliku |
| `target_count_high` | notice | report | `targets_high` (500) lub więcej celów |
| `nothing_matched` | notice | report | etap zmieniający, który wybiera cele (ścieżki lub rekordy), nie otrzymał żadnego; nigdy dla `run`, które nie ma celów do wyboru, i nigdy dla polecenia, którego skutek nie jest wyborem, takiego jak `suspend`, `stop`, `trash.purge` lub `git.fetch` |
| `unchanged` | info | command | zapis dał identyczną zawartość |
| `binary_target` | warning | command | zmieniono plik binarny |
| `binary_skipped` | notice | command | pominięto pliki binarne (`count`) |
| `special_file` | warning | command | zapisano urządzenie, potok, gniazdo lub plik pseudo |
| `symlink_followed` | warning | command | zmiana przeszła przez dowiązanie symboliczne do celu poza jego katalogiem |
| `hardlink_broken` | notice | command | plik z wieloma twardymi dowiązaniami został zastąpiony, co rozdzieliło dowiązania |
| `hardlink_set_preserved` | info | command | plik z wieloma twardymi dowiązaniami został zapisany w miejscu, z zachowaniem dowiązań |
| `read_only_written` | warning | command | zastąpiono zawartość pliku, którego żadne konto nie może zapisywać; `detail` podaje jego tryb |
| `attributes_changed` | notice | command | zmieniono tryb, własność lub kontrolę dostępu |
| `encoding_preserved`, `line_ending_preserved` | info | command | plik zachował kodowanie inne niż UTF-8 lub końce wierszy inne niż `lf` |
| `line_ending_mixed` | notice | command | mieszane końce wierszy |
| `encoding_changed`, `line_ending_changed`, `bom_changed` | notice | command | kodowanie, końce wierszy lub znacznik kolejności bajtów zostały przekonwertowane |
| `truncated_lines` | notice | command | długie wiersze zostały skrócone w wyjściu |
| `regex_backtracking` | warning | command | wyrażenie regularne osiągnęło limit nawrotów |
| `decompressed` | info | command | skompresowana zawartość została rozpakowana w sposób przezroczysty |
| `cross_device` | notice | command | przeniesienie między woluminami, wykonane jako kopiowanie i usunięcie |
| `to_is_dir` | notice | command | miejsce docelowe przeniesienia lub kopii jest istniejącym katalogiem |
| `case_collision`, `case_alias`, `nfd_name` | notice | command | nazwy różniące się wielkością liter kolidują; nazwa dopasowana w innej wielkości liter lub formie normalizacji |
| `portability` | notice | command | nazwa nieprzenośna między systemami |
| `external_volume` | notice | command | cel na woluminie sieciowym lub wymiennym |
| `archive_path_escape` | warning | command | wpisy archiwum poza miejscem docelowym zostały pominięte |
| `permission_denied_skipped` | warning | command | pliki bez uprawnienia do odczytu zostały pominięte |
| `link_loop_skipped` | notice | command | dowiązanie symboliczne prowadzące z powrotem do jednego ze swoich katalogów nadrzędnych nie zostało prześledzone |
| `ignored` | info | command | zmiany w ścieżkach wyłączonych ze śledzenia (`run.track_ignore`) |
| `alias_shared` | warning | command | zmieniono węzeł, do którego odwołują się aliasy |
| `keys_created` | info | command | utworzono klucze pośrednie |
| `duplicate_key` | warning | command | powtórzony klucz; zmieniono ostatnie wystąpienie |
| `syntax_errors_added` | warning | command | zmiana zachowana przy `validate: warn` dodaje błędy składni do pliku znanego formatu; `count` podaje ich liczbę |
| `semantic_fallback` | notice | command | operacja na kodzie przeszła na analizę składniową |
| `references_left` | notice | command | tekstowe odwołania do starej nazwy pozostają |
| `rename_incomplete` | warning | command | zmiana nazwy nie dotarła do każdego odwołania |
| `detection_scope` | info | command | po `run`: zmiany poza `watch` nie są wykrywane; przy `track_changes: auto` uwaga wymienia też katalogi innych systemów plików, do których nie wchodzono, albo, gdy wykrywanie pominięto (korzeń systemu plików, ponad 200 000 wpisów, skan dłuższy niż 3 s), przyczynę i co zrobić; w Linuksie z uprawnieniem `CAP_SYS_ADMIN` pomijana jest zmiana, którą zapisały wyłącznie procesy spoza drzewa procesów Nurta; w przeciwnym razie uwaga nie przypisuje zmiany do procesu: moduł śledzenia porównuje obserwowane katalogi, więc zmiany innych procesów w nich zostają na liście (przy `changes_scope: shared` uwaga to mówi); w katalogu tymczasowym systemu i w katalogu o trybie `1777` zostaje tylko zmiana, którą system przypisuje procesowi przebiegu albo której ścieżkę podaje wiersz polecenia lub `watch`, a pomijane i liczone w `other_sessions` są tylko zmiany, które kosz zapisał w operacji innej sesji |
| `exit_nonzero` | notice | command | program zakończył się kodem innym niż zero; `count` zawiera kod; dla uruchomienia z `retry`, które nie zostało powtórzone, ponieważ próba zmieniła pliki albo jej zmiany nie są wykrywane, `detail` podaje także powód i liczbę powtórzonych prób, które nie zostały wykonane |
| `post_stages_deferred` | info | command | etapy po skutku zostały pominięte, ponieważ program przeszedł do tła |
| `rollback_partial` | warning | command | wycofanie przywróciło tylko część zmian |
| `output_binary` | notice | command | program zapisał wyjście binarne |
| `spool_limit` | warning | command | wyjście programu przekroczyło limit bufora |
| `stdin_closed_early` | info | command | program zamknął swoje wejście wcześniej |
| `job_lost` | warning | command | zadanie w tle utraciło swój nadzorca |
| `tool_missing` | notice | command | żądane narzędzie analizy nie jest zainstalowane |
| `tests_none` | notice | command | nie znaleziono ani nie uruchomiono żadnych testów |
| `trust_config_ignored` | warning | command | ustawienia zaufania w pliku konfiguracji projektu zostały zignorowane; projekt nie może sam uczynić się zaufanym |
| `project_config_ignored` | notice | command | klucze pliku konfiguracji projektu spoza kluczy dozwolonych dla projektów zostały zignorowane |
| `trash_config_ignored` | notice | command | ustawienia kosza niezaufanego projektu zostały zignorowane |
| `unknown_config_key` | warning | command | plik konfiguracji zawiera klucz, którego format nie definiuje (na przykład literówka); klucz jest pomijany; `detail` podaje klucz i plik; podawane raz na sesję |
| `trash_oversize` | warning | command | operacja przekracza limit rozmiaru kosza; pokazywane przez podgląd przed zmianą |
| `source_unavailable` | warning | command | źródło danych systemu operacyjnego było niedostępne; wyniki są niekompletne |
| `settings_broadcast` | notice | command | zmiana ustawień została rozesłana do działających programów |
| `hooks_skipped` | notice | command | haki repozytorium nie zostały uruchomione |
| `history_rewritten` | warning | command | historia repozytorium została przepisana |
| `force_push` | alert | command | zdalna gałąź została nadpisana |
| `detached_head` | notice | command | stan odłączonej głowy |
| `branch_deleted_unmerged` | warning | command | usunięto niescaloną gałąź |
| `fast_forward` | info | command | gałąź została zaktualizowana przez fast-forward |
| `conflicts` | warning | command | operacja zatrzymała się z konfliktami (`count`) |
| `untracked_removed` | warning | command | usunięto pliki nieśledzone |
| `local_changes_carried` | info | command | niezatwierdzone zmiany zostały przeniesione na inną gałąź |
| `filter_not_applied` | warning | command | filtr zawartości repozytorium nie został zastosowany |
| `credential_helper_ignored`, `ssh_command_ignored`, `fsmonitor_ignored`, `signing_program_ignored` | notice | command | program wskazany przez konfigurację repozytorium nie został uruchomiony |
| `submodules_not_updated` | notice | command | podmoduły nie zostały zaktualizowane |
| `sparse_checkout`, `shallow_repository` | info | command | repozytorium używa częściowego wyewidencjonowania lub płytkiej historii |
| `line_endings_converted` | info | command | końce wierszy przekonwertowane według ustawień repozytorium |
| `upstream_set` | info | command | ustawiono gałąź nadrzędną |
| `stash_kept` | notice | command | wpis schowka został zachowany po konflikcie |
| `signed` | info | command | zatwierdzenie lub znacznik został podpisany |
| `amend_published` | alert | command | poprawiane zatwierdzenie jest osiągalne z gałęzi śledzącej zdalnej |
| `amend_left_staged` | warning | command | poprawienie samego komunikatu pominęło zmiany z poczekalni (`count`, `detail` podaje pierwsze pliki) |
| `commit_detached_head` | warning | command | zatwierdzenie utworzono na odłączonej `HEAD` |
| `operation_in_progress` | warning | command | zatwierdzenie utworzono w trakcie rebase, cherry-pick, revert lub bisekcji |
| `excluded` | info | command | pliki dopasowane przez `exclude` zostały pominięte (`count`) |
| `review_skipped` | notice | command | pliki nie zostały przejrzane: pliki nieśledzone ponad limit rozmiaru, pliki binarne lub pliki ponad limit liczby |
| `checkpoint_without_index` | notice | command | punkt kontrolny utworzono bez indeksu, ponieważ indeks ma konflikty |
| `tls_verification_disabled` | warning | command | weryfikacja certyfikatów TLS jest wyłączona przez konfigurację repozytorium |
| `http_option_ignored` | notice | command | nieobsługiwane ustawienie HTTP konfiguracji repozytorium zostało zignorowane |
| `pack_without_deltas` | info | command | wypychanie wysłało obiekty bez nowej kompresji delta |
| `push_status_unknown` | warning | command | zdalne repozytorium nie zgłosiło wyniku aktualizacji referencji |
| `host_key_unverified` | warning | command | klucz hosta zdalnego repozytorium został zaakceptowany bez weryfikacji |
| `match_exec_ignored` | notice | command | warunek `Match exec` konfiguracji SSH nie został uruchomiony |
| `credentials_in_url` | warning | command | użyto poświadczeń zapisanych w adresie URL zdalnego repozytorium |
| `limit_reached` | info | command | wyjście zatrzymało się na liczbie wpisów podanej przez `limit` (`count` zawiera liczbę pominiętych wpisów) |
| `interactive_program` | notice | command | uruchomiono program sklasyfikowany jako interaktywny (edytor, pager, monitor terminala, interpreter bez skryptu); może czekać na wejście z terminala |
| `opaque_script` | notice | command | program uruchomił skrypt podany w swoich argumentach (`bash -c`, `python -c`); skutki skryptu nie są klasyfikowane |
| `low_space` | warning | command | zapis zostawia na swoim woluminie mniej wolnego miejsca niż `space.warn_below` (`path` wskazuje pierwszy cel na woluminie); zapis jest wykonywany, a nota pozostaje przy szczegółowości `quiet` |
| `native_fallback` | notice | command | polecenie administracyjne uruchomiło program systemu, ponieważ interfejs natywny (wywołanie systemowe, netlink albo D-Bus) nie jest dostępny w tym systemie (`path` wskazuje cel, `detail` ma postać `fallback: program` z przyczyną) |
| `approval_needed` | info | command | podgląd zmiany, którą wywołanie zastosuje tylko z opcją wywołania `approve: true`: polecenia krytycznego albo uruchomienia z podniesionymi uprawnieniami; `detail` podaje przyczynę, a pierwszy wiersz tekstu kończy się `next: preview: false approve: true` |
| `session_conclusion` | info | command | wniosek łączący wynik z faktami sesji (`detail` to jedno zdanie, a po `; next: ` program następnego kroku): przebieg `run`, test albo kontrola, który trwał co najmniej o 50% dłużej niż wcześniejszy tego samego rodzaju w sesji (i co najmniej 2 s), z programem `session.changes diff: true`, gdy między nimi zmieniły się pliki; raz w sesji, po trzech kolejnych wywołaniach zapisujących ścieżki bezwzględne w jednym katalogu, propozycja `session base` z tym katalogiem |
| `lock_skipped` | warning | command | nie wzięto blokady, która wyklucza równoczesne zmiany hosta, bo konto nie może utworzyć jej pliku: `firewall.allow`, `firewall.deny` i `firewall.remove` bez prawa zapisu w `/run` (w Windows: konto niebędące administratorem, które nie wejdzie do prywatnej przestrzeni nazw muteksu `NurtFirewall\Changes`) działają bez blokady hosta; `path` wskazuje plik blokady albo muteks, a `detail` przyczynę |
| `log_state_not_recorded` | warning | command | dziennik nie zapisał stanu, który operacja nadała wpisowi: `undo` programami odwrotnymi nie oznaczyło wpisu jako `undone` albo wpis bez niczego do przywrócenia nie wygasł jako nieodwracalny; `detail` podaje wpis i błąd, a `history` pokazuje wpis jako `available` do następnego cofnięcia albo przebiegu wygasania |
| `sandbox_pending` | info | command | uruchomienie w warstwie z kopiowaniem przy zapisie pozostawiło zmiany, których nie ma w systemie; `count` podaje ich liczbę, a `detail` następne kroki (`sandbox.changes <id> diff: true`, `sandbox.discard <id>`) |
| `sandbox_limit` | warning | command | warstwa osiągnęła `sandbox_limit`: program trafił na pełny system plików, a lista jego zmian może być niepełna; albo warstwa zachowała `sandbox.max_events` zdarzeń (notatka warstwy `events_limit`): zdarzenia ponad limit są tylko liczone |
| `partial_isolation` | warning | command | część systemu nie była odizolowana przez warstwę: montowanie pominięte (`mount_unreachable`), pokazane tylko do odczytu (`fs_readonly`) albo przekazane bez nakładki (`fs_passthrough`) albo `/proc` hosta (`proc_fallback`), albo katalog roboczy innej grupy lub położony pod takim katalogiem, którego tryb `rootless` nie zmieni (`foreign_owner`), albo sieć hosta przy `sandbox_net: log` lub `allow` (`net:log`, `net:allow`); `detail` wymienia pierwsze z nich |
| `special_permission` | warning | command | wpis warstwy ma bit setuid albo setgid albo jest plikiem specjalnym; `count` podaje ich liczbę, a `detail` pierwsze ścieżki |
| `sandbox_conflict` | warning | command | `sandbox.commit … on_conflict: skip` pominęło wpisy warstwy sprzeczne ze stanem systemu (`conflict:exists`, `conflict:missing`, `conflict:type_changed`, `conflict:changed_in_system`, `conflict:symlink_in_path`, `conflict:content_not_kept`); `count` podaje ich liczbę, a `detail` pierwsze ścieżki z przyczynami; wpisy pozostają w warstwie jako oczekujące |
| `network_attempt` | warning | command | programy warstwy próbowały połączyć się z adresami spoza jej interfejsu pętli zwrotnej (`connect`, `sendto`): przy `sandbox_net: block` próby się nie powiodły (`blocked`), przy `sandbox_net: log` dotarły do sieci (`observed`); `count` podaje liczbę prób, a `detail` pierwsze adresy z werdyktami; `sandbox.show <id> part: network` wymienia je wszystkie |
| `inverse_kept` | info | command | silnik zachował operację odwrotną skutku poza systemem plików, więc wpis nie jest nieodwracalny: odwrotność zmiany bazy danych (`db.sql`, `db.restore`), zmiany kontenera (`container`), wypchnięcia do zdalnego repozytorium albo program podany przez wywołującego w `inverse` polecenia `run` lub `http.request`; `detail` mówi, co robi `undo` i czego wymaga (`approve: true` przy wypchnięciu), a pierwszy wiersz tekstu kończy się `undo <wpis>` |
| `deprecated_shell` | warning | command | uruchomienie użyło powłoki: parametru `shell` albo wywołania `bash -c`, `sh -c`, `pwsh -Command` lub `cmd /C`; postać pozostaje dla zgodności, a `detail` zawiera `deprecated: shell` oraz zamiennik: gdy wiersz ma tłumaczenie, program Nurt, który go zastępuje, gdy mieści się w jednym wierszu do 120 znaków (w przeciwnym razie wskazanie `help skill: "bash-migration"`), a gdy go nie ma, zamiennik ogólny `use: run ["program", "argument"] or a command of Nurt`; nota jest podawana raz dla sesji, w jednym wierszu |

<a id="7-irreversible-effects-irreversible"></a>

## 7. Skutki nieodwracalne (`irreversible`)

Każdy wpis ma postać `{reason, path?, raw_path?, count?, detail?}`; `raw_path`
zawiera natywne bajty `path`, gdy nie jest ono poprawnym Unicode.

Nieudana operacja, o której wiadomo, że niczego nie zmieniła, ma w błędzie
szczegół `started: false` i nie ma tu wpisu. Niepowodzenie o nieznanym skutku, na
przykład limit czasu, anulowanie albo utrata połączenia, zachowuje swój wpis.

| Przyczyna | Kiedy |
|---|---|
| `external_effect` | uruchomiono program ze skutkiem poza lokalnym systemem plików (publikowanie, wdrożenie, zdalne powłoki) |
| `remote_ref_updated` | referencje zdalnego repozytorium zostały zaktualizowane (`git.push`) |
| `remote_refs_fetched` | referencje zdalnego repozytorium zostały pobrane do lokalnego repozytorium wskazanego w `path`, z adresem zdalnego w `detail` (`git.clone`, `git.fetch`, `git.pull`) |
| `network` | wysłano żądanie sieciowe zmieniające stan zdalny |
| `database` | baza danych została zmieniona bez zachowanej kopii |
| `process_stopped` | proces lub zadanie zostało zatrzymane |
| `service_changed` | usługa systemowa została uruchomiona, zrestartowana, włączona, wyłączona lub zatrzymana |
| `package_changed` | pakiety systemowe zostały zainstalowane, usunięte lub zaktualizowane |
| `previous_content_not_kept` | program zmienił plik, którego poprzednia zawartość nie została zachowana; `detail` podaje przyczynę, na przykład budżet czasu lub system plików bez współdzielenia bloków |
| `no_space_for_copy` | brak miejsca na kopię poprzedniej zawartości; zmianę wykonano bezpośrednio |
| `trash_inactive` | kosz jest wyłączony lub jego usługa miejsca nie działa |
| `network_volume`, `removable_volume` | cel znajduje się na takim woluminie, który domyślnie nie ma kosza |
| `purged` | wpisy kosza zostały wyczyszczone |
| `special_file` | zapisano urządzenie, potok, gniazdo lub plik pseudo |
| `too_large_for_trash` | operacja jest większa niż limit dla jednego wpisu kosza |
| `released_for_space` | zachowana zawartość części operacji zbiorczej została zwolniona dla miejsca na dysku |
| `job_output_removed` | zarezerwowana: żadne polecenie tej wersji jej nie podaje; `remove` na rekordach zadań usuwa wewnętrzny stan konsoli i nie jest oznaczane jako nieodwracalne |
| `process_state_changed` | zmieniono stan działającego procesu: wstrzymany, wznowiony, zasygnalizowany lub z innym priorytetem |
| `trash_entries_expired` | wpisy kosza wcześniejszych operacji wygasły z powodu tej operacji, na przykład gdy obniżono limity kosza |
| `trash_error` | kosz zawiódł podczas zapisu operacji; zmianę wykonano bez zachowanej poprzedniej zawartości |

Cel jest wymieniony raz: wpis zmiany i wpis dziennika o tej samej przyczynie i
ścieżce są scalane w jeden, a wpis podający tylko liczbę celów (jak plan
`erase`) jest pomijany, gdy wpisy ze ścieżką nazywają już tyle celów. Plik
utworzony przez operację nie miał poprzedniej zawartości do utracenia i nie ma
wpisu. Zmiana ścieżki pod nazwą z `run.preimage_exclude`, pod katalogiem
pamięci podręcznej narzędzia (`__pycache__`, `.pytest_cache`, `.mypy_cache`,
`.ruff_cache`, `.tox`, `.hypothesis`) nie jest ogłaszana jako nieodwracalna,
gdy jej poprzednia zawartość nie została zachowana; zmiana zostaje w
`changes`. Ścieżka wymieniona tylko w pliku `.gitignore` jest ogłaszana jak
każda inna, bo takie pliki wymieniają też konfigurację i dane (`.env`,
`*.db`). Postać JSON i
szczegółowość `detailed` wymieniają każdy wpis z jego opisem. Pozostałe postaci
tekstowe i zwarta zapisują jeden wiersz na przyczynę:
`irreversible  <przyczyna>  <N> files  (first: <ścieżka>)`, samą ścieżkę przy
jednym pliku oraz `(under: <katalog>)`, gdy znany jest tylko wspólny katalog;
skutek bez ścieżki zachowuje opis, jeśli ma najwyżej 80 znaków.

<a id="8-errors"></a>

## 8. Błędy

`error` ma postać `{code, message, at?, location?, found?, problem?, fix?, help?,
expected?, actual?, sample?, candidates?, next_steps?, effect_applied?,
details?, cause?}`. `at` ma postać `{line?, column?, length?, stage?}`: `stage`
to etap wykonania jako tekst (`"0"` do `"7"`, `"5a"`), a `line`, `column` i
`length` podają miejsce w tekście programu, gdy błąd je ma. Lista kodów jest
częścią schematu (`$defs/error_code`); każdy kod zdefiniowany przez kontrakt
błędów jest tam wymieniony, a test utrzymuje oba w zgodności. Sama struktura
błędu jest określona razem z kodami błędów; schemat raportu dopuszcza
dodatkowe pola błędu.

Błędy przed jakimkolwiek skutkiem pozostawiają świat bez zmian i przychodzą z
gotową poprawką. Sprawdzenie, które zawodzi po zastosowaniu skutku, na
przykład `assert exit_code: 0` po `run`, jest raportowane ze statusem `ok` i
błędem; skutek pozostaje.

<a id="9-request-envelope-nurt-request1"></a>

## 9. Koperta żądania (`nurt-request/1`)

```json
{
  "nurt": "1.0",
  "program": "find \"/srv/app/src\" glob: \"**/*.go\"",
  "variant": "a",
  "options": { "limit": 20, "verbosity": "normal" }
}
```

Podawane jest dokładnie jedno wejście:

| Wejście | Znaczenie |
|---|---|
| `program`, z opcjonalnym `variant` | tekst programu w notacji `a`, `b` lub `c`; bez `variant` obowiązuje skonfigurowany wariant |
| `ast` | powierzchniowe drzewo składni `nurt-ast/1` |
| `cursor` | kursor dalszej strony wcześniejszego wyniku; odczyt strony nigdy nie uruchamia ponownie programu zmieniającego |
| `accept` | identyfikator kandydata z wcześniejszego błędu `E_AMBIGUOUS` |

Człon `params` towarzyszy `program` lub `ast`: obiekt z wartościami parametrów
zadeklarowanych przez program w `params { … }`. Wartość jest typowanym JSON
albo, tak jak przekazuje ją wiersz poleceń, tekstem, który odczytuje
zadeklarowany typ (`"7"` dla `int`, `"10mb"` dla `size`). Nazwa, która nie jest
zadeklarowana, to `E_UNKNOWN_PARAM` z najbliższymi nazwami, brakujący wymagany
parametr to `E_MISSING_PARAM`, a wartość nieprawidłowego typu to `E_TYPE`;
każdy błąd wymienia deklarację i nic się nie wykonało.

Warunek konstrukcji jest sprawdzany przy wiązaniu względem typów zadeklarowanych
przez rekord wyjściowy polecenia źródłowego: użycie pola, którego nie spełnia
żadna wartość jego typu, to `E_TYPE` z `effect_applied: false`. Pola typu `any`
lub `json` są jedynym wyjątkiem i są sprawdzane, gdy warunek jest obliczany.
Etap, który może zmienić świat (`may_affect`) i bierze swoją akcję z wartości,
która nie jest literałem, to `E_TYPE` przy wiązaniu w warunku.

Opcje (`options`) są wspólne dla każdego polecenia. Nieobecna opcja przyjmuje
wartość z konfiguracji, a bez skonfigurowanej wartości z poniższej wartości
domyślnej. Opcje wywołania mają pierwszeństwo przed konfiguracją.

| Opcja | Typ i wartość domyślna | Znaczenie |
|---|---|---|
| `preview` | bool, `false` | tylko obliczenie celów i skutku; nic nie zmienia |
| `base` | ścieżka bezwzględna | katalog, względem którego rozwiązywane są ścieżki względne; nie jest to katalog bieżący |
| `limit` | od 1 do 5000, `50` | rekordy lub zmiany na stronę |
| `fields` | lista tekstów | pola wyniku do zachowania |
| `format` | `text`, `json`, `markdown` lub `compact`, `text` | postać wyniku |
| `verbosity` | `quiet`, `normal` lub `detailed`, `normal` | poziom szczegółowości raportu |
| `diff` | `none`, `stat` lub `unified`, `unified` | postać różnic |
| `diff_context` | int, `3` | wiersze kontekstu różnic |
| `max_chars` | int, `0` | największa liczba znaków jednego pola tekstowego; `0` oznacza brak limitu; skrócone pola są oznaczane `truncated: true` |
| `budget_chars` | int, `0` | największa liczba znaków wyrenderowanego tekstu odpowiedzi; `0` oznacza brak limitu. Dłuższy tekst jest obcinany po ostatnim mieszczącym się wierszu i kończy się wierszem `[cut to N of M chars; full: <file>; more: next]`, który wskazuje plik z pełnym wynikiem (`result_file` albo plik wyjścia uruchomienia lub zadania) albo, gdy go nie ma, radzi podnieść budżet; format `json` nigdy nie jest obcinany |
| `save_to` | ścieżka bezwzględna | plik, który otrzymuje pełny wynik; raport podaje `result_file` |
| `timeout` | czas trwania, `120s` | limit czasu całego programu, na przykład `250ms`, `30s`, `5m`, `1h30m` lub `7d`; jest dłuższy niż 0, a `0s` jest odrzucane z `E_ARG` (`zero_timeout`), bo wywołanie zawsze ma limit |
| `session` | tekst | identyfikator sesji zapisywany w koszu |
| `language` | `en` lub `pl`, `en` | język komunikatów i pomocy; kody, pola i słowa kluczowe są zawsze angielskie |
| `script` | bool, `true` | kilka potoków w jednym programie, po jednym w wierszu, każdy jako osobna operacja z własnym `undo`; `false` przyjmuje jedną zmianę |
| `trace` | bool, `false` | zapisz ślad wykonania w składniku raportu `trace` (opcja `--trace` wiersza poleceń) |
| `answer` | bool, brak | zacznij tekst wyniku krótką odpowiedzią zdaniami, w języku wywołania, najwyżej 300 znaków; brak oznacza `true` dla polecenia zapisanego jako zdanie w języku naturalnym i `false` dla każdego innego programu |

Nieznane pola są odrzucane w kopercie i w `options`: błędnie napisana opcja
nigdy nie jest ignorowana. Ścieżki są bezwzględne w notacji kanonicznej:
`/srv/app`, `C:/proj`, `//server/share` lub ścieżka dostawcy, taka jak
`registry:/HKCU`.

Koperta, która nie jest poprawnym JSON lub nie zgadza się ze schematem, jest
błędem wywołania interfejsu (`NURT_E_ARG` interfejsu C). Koperta, która zgadza
się ze schematem, ale łamie regułę koperty, na przykład dwa wejścia naraz,
otrzymuje odpowiedź w postaci raportu ze statusem `failed` i błędem `E_ARG`.

<a id="10-response-nurt-response1"></a>

## 10. Odpowiedź (`nurt-response/1`)

```json
{
  "nurt": "1.0",
  "report": { "nurt": "1.0", "status": "ok", "verdict": "OK", "kind": "remove", "op": 21 },
  "rendered": { "format": "text", "text": "OK remove · undo 21" }
}
```

Raport jest zawsze obecny. `rendered` zawiera tekst w żądanym formacie dla
`text`, `markdown` i `compact`; jest nieobecne dla `json`, gdzie wynikiem jest
raport. Dalsza strona istnieje, gdy obecne jest `report.next_cursor`.
`nurt_run_json`, metody `run` i `page` programu `nurt serve` oraz narzędzie
`nurt` integracji zwracają ten dokument.

<a id="101-script-with-several-pipelines"></a>

### 10.1 Skrypt z kilkoma potokami

Skrypt (opcja `script`), którego wykonanie przeprowadziło więcej niż jedną
operację, zachowuje wynik każdego potoku. Odpowiedź zawiera wtedy `reports`,
tablicę z jednym raportem na wykonany potok, w kolejności programu:

```json
{
  "nurt": "1.0",
  "report": { "nurt": "1.0", "status": "ok", "kind": "remove",
              "targets": { "count": 1 } },
  "reports": [
    { "nurt": "1.0", "status": "ok", "kind": "find",
      "records": { "type": "row", "rows": [ { "value": 3 } ] } },
    { "nurt": "1.0", "status": "ok", "kind": "remove", "op": 21,
      "targets": { "count": 1 },
      "changes": [ { "path": "/srv/build/a.tmp", "action": "delete" } ] }
  ]
}
```

- Każdy raport z `reports` niesie `kind` własnego potoku (ostatnie polecenie
  skutkujące potoku, w przeciwnym razie jego polecenie źródłowe), status i błąd
  własnej operacji oraz własne zmiany, skutki nietypowe i nieodwracalne, `op` i
  rekordy.
- `report` jest raportem całego programu. Jego `kind` to ostatnie polecenie
  skutkujące programu, w przeciwnym razie polecenie źródłowe pierwszego
  potoku. Niesie skutki nietypowe i nieodwracalne oraz błąd każdej operacji,
  a w `targets.count` liczbę ich celów, więc podaje `nothing_matched` tylko
  wtedy, gdy żadna operacja nie wybrała celu; nie ma zmian, `op` ani
  rekordów, ponieważ należą one do raportu ich potoku.
- Skrypt zatrzymuje się na pierwszej operacji, która kończy się błędem;
  `reports` kończy się wtedy raportem tej operacji.
- `rendered` zawiera tekst każdego raportu z `reports`, każdy zaczynający się
  w nowym wierszu, a po nich wiersze `report` dotyczące programu jako całości
  (jego poprawki, wykonany program, parametry z wartościami domyślnymi i
  czas); wiersz werdyktu oraz skutki nietypowe i nieodwracalne `report` nie są
  powtarzane, ponieważ każdy potok podaje własne.
- Raporty z `reports` nie są stronicowane i nie niosą `next_cursor`;
  stronicowanie i plik wyniku (`save_to`) dotyczą `report`.
- Program z jedną operacją nie ma `reports`; jego `report` niesie rekordy jak
  dotąd.

<a id="11-conformance"></a>

## 11. Zgodność

Katalog `golden/report/` zawiera raporty dla każdego statusu, dla każdej grupy
kodów błędów, dla operacji zbiorczej oraz dla raportów ze skutkami nietypowymi
i nieodwracalnymi; `golden/request/` zawiera koperty dla każdego wejścia, a
`golden/request/response/` zawiera odpowiedzi. Każdy plik wzorcowy przechodzi
walidację względem opublikowanego schematu i względem schematu wygenerowanego z
typów Rust oraz przetrwa bez zmian przejścia w obie strony przez JSON i CBOR.
Wygenerowane schematy są przechowywane jako zatwierdzone migawki w
`golden/report/schema/` i `golden/request/schema/`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
