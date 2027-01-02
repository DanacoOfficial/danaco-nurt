---
command: run
group: core
summary: Uruchamia program bez powłoki; po upływie wait jest kontynuowany jako zadanie w tle.
since: 0.1.0
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/run.md -->
<!-- Responsibility:   Documents run.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# run

<a id="synopsis"></a>

## Składnia

```text
run [<command>] [name: value]...
```

<a id="description"></a>

## Opis

`run` uruchamia program z argumentami z `command` jako listą. Powłoka nie bierze udziału: argumenty trafiają do programu dokładnie tak, jak zapisano, a składnia powłoki, taka jak `|`, `>`, `*` lub `$NAME`, nie ma znaczenia. To, co robi wiersz powłoki, ma postać w Nurt: potok to `|>`, `2>&1` to `merge_stderr: true`, `tail -20` to `tail: 20`, lista połączona przez `&&` to `steps`, a program systemu to wiersz `make test -j4`.

Wiersz programu. Słowa `command` można zapisać jako słowa wiersza powłoki, bez `run` i bez listy: wiersz, który zaczyna się od nazwy programu znalezionego w `PATH` (w systemie Windows z rozszerzeniami z `PATHEXT`), a nie od nazwy polecenia, jest `run` tego programu. `make test -j4` to `run ["make", "test", "-j4"]`, a `make test cwd: "/srv/app" timeout: 10m` to `run ["make", "test"] cwd: "/srv/app" timeout: 10m`. Słowa zachowują cytowanie powłok POSIX (`"…"`, `'…'`, `\`); żadne słowo nie jest dzielone, rozwijane ani dopasowywane do nazw plików, a niecytowany wzorzec to `E_UNCORRECTABLE` (należy go ująć w cudzysłów, aby przekazać go bez zmian). Polecenie Nurt ma pierwszeństwo przed programem o tej samej nazwie (`find`, `sort`, `list`); przedrostek `^` uruchamia program: `^sort -u` to `run ["sort", "-u"]`. Raport podaje korektę `B60` i uruchomiony program, a wywołanie kosztuje jedno wywołanie, tak samo jak polecenie. Kolejność pierwszeństwa opisuje [gramatyka](../../spec/grammar.md).

`cwd` jest katalogiem roboczym programu. Bez `cwd` program działa w katalogu z parametru wywołania `base`, a bez `base` w bieżącym katalogu procesu konsoli; niepowodzeniem, z `E_MISSING_PARAM`, kończy się tylko proces bez użytecznego bieżącego katalogu. Względny `cwd` jest traktowany względem `base`, a bez `base` kończy się błędem `E_PATH_RELATIVE`. Konsola nie ma własnego katalogu bieżącego: komunikaty `run` nazywają katalog roboczy programu (`cwd`) i mówią o tym wprost. W systemie Windows katalog zapisany z przedrostkiem `\\?\` jest przekazywany programowi jako ścieżka dysku, ponieważ `cmd` opuszcza katalog z tym przedrostkiem; długa ścieżka go zachowuje.

Pierwszy element `command` wskazuje program. Nazwa z katalogiem, taka jak `./tool` lub `/usr/bin/tool`, jest traktowana względem `cwd`. Każda inna nazwa jest wyszukiwana w `PATH` środowiska otrzymywanego przez program, więc `PATH` podane w `env` zaczyna obowiązywać; puste wpisy `PATH` są pomijane. W systemie Windows rozszerzenia z `PATHEXT` są próbowane po kolei po nazwie w podanej postaci, a nazwy zmiennych są porównywane bez uwzględniania wielkości liter.

W systemie Windows pliki wsadowe (`.bat`, `.cmd`) są uruchamiane przez `%SystemRoot%\System32\cmd.exe /e:ON /v:OFF /d /c`, z każdym argumentem ujętym w cudzysłów dla interpretera poleceń: argumenty ze spacjami lub metaznakami (`& | < > ^ ( ) ! "`) są ujmowane w cudzysłowy, `"` jest podwajany, a `%` jest zapisywany tak, aby `%NAME%` nie było rozwijane. Interpreter nigdy nie jest wyszukiwany w `PATH`. Kontrola statyczna wyświetla argumenty z metaznakami w `metacharacter_arguments`.

Nazwy `sh`, `bash`, `cmd`, `pwsh`, `powershell`, `node`, `npm` i `npx` są także nazwami interpreterów zgodności Nurt. Gdy `PATH` nie ma programu o takiej nazwie, `run` uruchamia sam plik wykonywalny Nurt ze zmienną `NURT_PERSONALITY` ustawioną na `sh`, `bash`, `cmd`, `pwsh` (także dla `powershell`), `node`, `npm` lub `npx` i z tymi samymi argumentami, więc `run ["bash", "-c", "make"]` działa na maszynie bez bash, gdy `run.denied_shells` nie wymienia `bash` (domyślnie wymienia `bash`, `sh`, `dash` i `ash`). Przy `NURT_PREFER_INTERNAL=1` w środowisku otrzymywanym przez program kolejność jest odwrócona: interpreter Nurt uruchamia się nawet wtedy, gdy `PATH` ma ten program. Gdy zmiany są wykrywane, a poprzednia treść każdego obserwowanego pliku została zachowana (automatyczne wykrywanie nie zostało pominięte, `run.preimage` nie jest `off` i żaden limit poprzedniej treści nie został osiągnięty), program otrzymuje zmienną `NURT_RUN_WATCH` z obserwowanymi katalogami, połączonymi tak jak w `PATH`; npm Nurt uruchomiony w ramach `run` zostawia zmiany projektu leżącego w tych katalogach wpisowi tego `run`. Razem z nią program otrzymuje zmienną `NURT_RUN_MARKER` ze ścieżką pliku znacznika w katalogu stanu, który `run` trzyma zablokowany do swojego końca; npm Nurt zostawia zmiany `run` tylko wtedy, gdy `run` trzyma tę blokadę. Proces, który program zostawia uruchomiony po końcu `run`, zachowuje zmienne, ale pliku znacznika już nie ma albo nie jest zablokowany (po awarii `run`): npm Nurt uruchomiony przez niego później zapisuje zmiany we własnym wpisie, a znacznik, którego nie trzyma żaden `run`, zostaje usunięty. Znacznikiem jest tylko ścieżka w postaci, którą nadaje `run` (`…/run-markers/<pid>-<n>.run`, zwykły plik); innej wartości npm nie blokuje ani nie usuwa. npm, który zostawia zmiany `run`, podczas pracy trzyma blokadę współdzieloną na pliku użytkowników obok znacznika (`<pid>-<n>.users`), a `run` przed ostatnim skanem bierze wyłączną blokadę tego pliku, więc czeka na taki npm, także na npm zostawiony przez program, do 10 minut. `run` trzyma tę blokadę do usunięcia pliku znacznika, więc npm, który startuje od ostatniego skanu, tworzy własny wpis. Gdy `run` przestaje czekać, od razu usuwa znacznik i podaje uwagę `detection_scope`, a npm pisze ostrzeżenie na standardowe wyjście błędów, bo jego zmiany po ostatnim skanie `run` nie trafiły do żadnego wpisu. Poprzednia treść ścieżek z `run.preimage_exclude` (domyślnie `node_modules`) nie jest zachowywana, a ich zmiany nie są pozycjami dziennika. Usunięcie albo zmiana w katalogu `node_modules` oznacza wpis jako nieodwracalny, jednym powodem na katalog z liczbą ścieżek: `undo` po `npm uninstall` przywraca `package.json` i `package-lock.json`, a `npm install` instaluje pakiety ponownie. Nazwa z katalogiem, taka jak `./sh`, zawsze uruchamia wskazany plik. W systemie Windows plik wsadowy uruchamia się w interpreterze `cmd` Nurt, gdy `%SystemRoot%\System32\cmd.exe` nie istnieje albo ustawiono `NURT_PREFER_INTERNAL=1`. Wynik wskazuje plik wykonywalny Nurt jako program. Proces, który nie jest plikiem wykonywalnym Nurt, na przykład biblioteka interfejsu C załadowana przez inny program, nie ma interpretera do uruchomienia i kończy się jak dotąd błędem `E_PROGRAM_NOT_FOUND`.

Środowisko jest budowane warstwami, z których każda nadpisuje wcześniejsze: środowisko konsoli (`inherit_env: all`), tabela `run.env_defaults`, zmienne sesji (`session env:`) i `env`. Zmienna z `env` o wartości `null` jest usuwana; pusty tekst ustawia pustą wartość. Z `inherit_env: none` program otrzymuje tylko `run.env_defaults` i `env`; w systemie Windows zachowywane są także `SystemRoot`, `ComSpec` i `PATHEXT`, ponieważ bez nich programy nie uruchamiają się. Program podany nazwą jest wyszukiwany w `PATH` tego środowiska, więc w systemie Unix wymaga `PATH` w `env` (lub w `run.env_defaults`) przy `inherit_env: none`, w przeciwnym razie wynikiem jest `E_PROGRAM_NOT_FOUND`. Wynik wyświetla nazwy podane w `env` w `env_keys`; wartości nigdy nie pojawiają się w wyniku ani w koszu. Kontrola statyczna zgłasza zmienne z `run.env_defaults` w `env_defaults`.

`PATH` podlega tym samym warstwom. Środowisko wirtualne sesji (`session venv:`) ustawia `VIRTUAL_ENV` i umieszcza swój katalog `bin` (`Scripts` w systemie Windows) na początku `PATH`, które program otrzymałby bez niego; `PATH` podane w `env` nadal ma pierwszeństwo. Program uruchamiany z podniesionymi uprawnieniami (`privilege: elevated`, `as_user` albo podniesione uruchomienie przy `privilege: auto`) startuje ze środowiska, które z konta zachowuje tylko ustawienia języka i `TERM`, a w systemie Unix także `HOME`, `USER` i `LOGNAME` konta docelowego; jego `PATH` to wtedy `/usr/sbin:/usr/bin:/sbin:/bin`, więc program spoza tych katalogów wymaga pełnej ścieżki albo `PATH` w `env`.

Bez terminala standardowe wejście jest puste (`/dev/null`, `NUL`), chyba że `stdin` podaje tekst, zapisywany do programu i następnie zamykany, lub ścieżkę, otwieraną jako wejście programu. Gdy program zamknie wejście przed zapisaniem całego tekstu, reszta jest odrzucana, a raport zawiera `stdin_closed_early`. Program działa we własnej grupie procesów (Windows: obiekt zadania); `timeout`, `idle_timeout`, `max_cpu` i `max_memory` dotyczą całego drzewa procesów.

Terminal. `terminal: true` uruchamia program na pseudoterminalu (Linux i macOS: `posix_openpt`; Windows: ConPTY), dzięki czemu program widzi terminal na standardowym wejściu, wyjściu i wyjściu błędów oraz na `/dev/tty`: `isatty` zwraca prawdę, program jest przywódcą własnej sesji, a pseudoterminal jest jego terminalem sterującym, więc działają pytania o hasło `sudo` i `ssh`, edytory, pagery i programy pełnoekranowe. Pseudoterminal łączy standardowe wyjście błędów ze standardowym wyjściem. `terminal: false` nigdy nie daje terminala.

* W sesji interaktywnej (`nurt repl` albo wiersz poleceń uruchomiony z terminala) program otrzymuje terminal użytkownika: terminal przechodzi w tryb surowy, rozmiar okna jest przekazywany dalej (program otrzymuje `SIGWINCH` w systemach Unix, a rozmiar pseudokonsoli zmienia się w systemie Windows), `Ctrl-C` i pozostałe klawisze sterujące trafiają do programu, a stan terminala jest przywracany, gdy program się kończy albo zatrzymuje. Zatrzymany program pełnoekranowy najpierw opuszcza ekran alternatywny i odzyskuje go po `fg`. Wyjście programu pozostaje na ekranie; wynik zachowuje liczniki i zmiany plików. `Ctrl-Z` zatrzymuje program i wraca do znaku zachęty; program pozostaje na liście zadań sesji, które kontynuują `fg` i `bg` (zob. `nurt repl`). W systemie Windows konsola sama zatrzymuje program po klawiszu `Ctrl-Z`: wstrzymuje każdy proces obiektu zadania, co odpowiada sygnałowi `SIGTSTP`; program, który czyta `Ctrl-Z` jako koniec wejścia, otrzymuje koniec wejścia z `stdin`.
* Poza terminalem (serwery protokołów, skrypt, wiersz poleceń, którego wejście lub wyjście nie jest terminalem) pseudoterminal jest przechwytywany: wyjście jest odczytywane jako wyjście programu, rozmiar to 50 wierszy na 200 kolumn, `TERM` ma wartość `dumb`, o ile `env` jej nie podaje, wejście nie jest odbijane, a `stdin` jest zapisywane do programu, po czym następuje koniec wejścia. W ten sposób działają programy, które wymagają terminala, na przykład pytające o potwierdzenie na `/dev/tty`. Sekwencje sterujące w wyjściu są usuwane jak w każdym uruchomieniu.

`answers` podaje odpowiedzi przechwyconego uruchomienia: listę `{prompt: /regex/, text: "odpowiedź"}`. Każda odpowiedź jest zapisywana wraz z końcem wiersza, gdy wyjście po poprzedniej odpowiedzi pasuje do jej `prompt`, więc `answers: [{prompt: /Password: ?$/, text: "…"}]` odpowiada na pytanie o hasło. Program, który przestaje pisać w środku wiersza kończącego się jak pytanie (`:`, `?`, `>`, `]`, `)`) i przez sekundę nie zużywa czasu procesora, a żadna odpowiedź nie pasuje, kończy uruchomienie: wywołanie kończy się błędem `E_INTERACTIVE`, który nazywa pytanie i podaje wywołanie z wpisem `answers` dla niego.

Bez `terminal` konsola decyduje na podstawie wiersza poleceń. Program z listy programów interaktywnych (edytory, takie jak `vim` i `nano`, pagery, takie jak `less` i `man`, `top` i `htop`, `ssh` bez polecenia, `git commit` bez komunikatu, `git rebase -i`, `git add -p`, interpretery i klienty baz danych bez skryptu lub instrukcji) otrzymuje terminal użytkownika w sesji interaktywnej; tak samo `sudo`, gdy może zapytać o hasło. Gdy nie ma terminala do przekazania, wywołanie kończy się przed uruchomieniem programu błędem `E_INTERACTIVE`: komunikat wskazuje postać działającą bez terminala (dla edytora polecenia `edit`, `replace` i `write`, dla `top` postać `top -b -n 1` albo polecenie `processes`, dla `ssh` polecenie po nazwie hosta, dla `git commit` opcję `-m`), a `fix` jest wywołaniem z `terminal: true`. Pagery, `sudo` i klienty kontenerów działają bez terminala jak dotąd. Program, któremu podano wejście (`stdin`) lub polecenie (`python -c`, `mysql -e`), nie jest interaktywny. `GIT_EDITOR`, `GIT_SEQUENCE_EDITOR`, `EDITOR` lub `VISUAL` w `env` pozwala uruchomić `git` bez terminala.

Uruchomienie z terminalem użytkownika nie ma `wait` ani `idle_timeout`: użytkownik widzi program. `track_changes`, `watch`, `timeout` i kosz działają jak przy uruchomieniu bez terminala.

Przetwarzanie wyjścia. Pełne wyjście jest przechowywane w plikach buforowych; poniższe parametry kształtują tylko odpowiedź, która domyślnie jest krótka. Każdy wiersz jest dekodowany (`output_encoding`), czyszczony (usuwane są sekwencje sterujące terminala, przerysowania przez powrót karetki, które zachowują tylko ostatni stan wiersza, oraz białe znaki na końcu), sprawdzany względem `summary` i `progress`, zwijany z powtórzeniami zgodnie z `dedupe` (domyślnie `identical`: kolejne wiersze identyczne znak w znak stają się pierwszym z nich, a po nim ` (×N)`; `numbers` grupuje także kolejne wiersze różniące się tylko liczbami, wersjami albo nazwami po słowie kroku, takim jak `Compiling`, i zapisuje grupę jako jej pierwszy wiersz, ` … `, jej ostatni wiersz i ` (×N)`, na przykład `item 1 … item 3 (×3)`; `off` zachowuje każdy wiersz; `true` i `false` są odczytywane jako `identical` i `off`), wybierany przez `filter` z `context` wierszami wokół każdego dopasowania (albo, dla `show: errors`, przez wbudowane wzorce wierszy błędów z 2 wierszami kontekstu), ograniczany do pierwszych `head` i ostatnich `tail` wierszy, gdy podaje je wywołanie, oraz obcinany do 4000 znaków na wiersz (reszta staje się `… [+N characters]`). Bez `head` i `tail` zachowywany jest każdy wiersz, a jedynym limitem tekstu jest budżet odpowiedzi (`output.budget_chars`, domyślnie 4000 znaków; zob. `next`): wyjście, które się w nim mieści, jest pokazywane w całości, a dłuższe kończy się `more: next`. Rekord zachowuje najwyżej `max_bytes` bajtów tekstu wszystkich strumieni razem (domyślnie 1048576, klucz `output.max_bytes`, `0` oznacza brak limitu), wypełnianych w tej kolejności: błędy znalezione w wyjściu znanego narzędzia, koniec standardowego wyjścia błędów, koniec standardowego wyjścia, początek wyjścia; koniec ma pierwszeństwo przed początkiem. Całe wyjście jest w pliku, który podaje wynik. `quiet_on_success` i `show: none` nie zwracają tekstu, ale zachowują liczniki, `summary_lines` i `progress`. `shown` zgłasza dla każdego strumienia wiersze zachowane od początku i od końca, wiersze pominięte między nimi oraz wiersze usunięte przez filtry.

Standardowe wyjście błędów jest pokazywane obok standardowego wyjścia w każdym trybie `show` poza `stdout` i `none`, także po uruchomieniu zakończonym kodem 0, ponieważ diagnostyka programu jest zapisywana właśnie tam; `shown.stderr` podaje, ile jego wierszy zawiera tekst, a `stderr_file` zawiera wszystkie.

Z `show: auto` i bez `head`, `tail` i `filter` uruchomienie kończące się kodem 0 zwraca ostatnie 5 wierszy każdego strumienia i pole `digest`, jeden wiersz z kodem zakończenia, czasem oraz liczbą wierszy i bajtów wyjścia (dla znanego narzędzia także jego liczniki, na przykład `cargo: 0 errors, 3 warnings`). Nieudane uruchomienie zwraca pełny budżet.

Znane formaty. Po niepowodzeniu przy wyjściu dłuższym niż 20 wierszy `show: auto` rozpoznaje wyjście `cargo` i `rustc` (`error[E0308]` z `--> file:line:col`) oraz `pytest` (`FAILED file::test - message` z wierszem śladu stosu), `tsc` (`file(line,col): error TS2322: message` i wiersz końcowy `Found N errors`) oraz `go` (`file.go:line:col: message` kompilatora i `go vet` oraz `--- FAIL: TestName` testów). Pole `diagnostics` zawiera wtedy `tool`, `errors` i `warnings` (liczby wszystkich), dla `pytest` i `go` także `failed` (z błędów: testy zakończone niepowodzeniem) oraz `first`, czyli pierwszych 10 różnych błędów, każdy z jednowierszowymi polami `file`, `line`, `col`, `code`, `message` i `severity` (oraz `count`, gdy ten sam błąd zgłoszono w kilku miejscach). Błędy o tym samym kodzie, których komunikaty różnią się tylko liczbami, ścieżkami i adresami (`0x…`), są jednym błędem: wymieniony jest pierwszy, z oryginalnym komunikatem i `count`. Tekst między odwrotnymi apostrofami jest identyfikatorem i jest porównywany bez zmian. Gdy błędy mają więcej odrębnych przyczyn, niż wymienia `first`, pole `distinct_errors` podaje ich liczbę; tekst zachowuje tylko ostatnie 10 wierszy wyjścia zamiast setek ostrzeżeń. Krótsze wyjście jest zwracane w całości i nie ma `diagnostics`, z wyjątkiem `show: summary`, które pokazuje tylko ostatnie 5 wierszy i dlatego zachowuje `diagnostics` nieudanego uruchomienia o dowolnej długości. Wiersz `error: message` bez kodu i lokalizacji jest liczony jako błąd `cargo` tylko wtedy, gdy wyjście pokazuje inny jego znak.

Werdykt w tekście. Rekord z `diagnostics` jest zapisywany najpierw jako werdykt: wiersz z licznikami (`cargo: 40 errors, 40 warnings`, albo `cargo: 40 errors (12 distinct), 40 warnings`, gdy podano `distinct_errors`; dla `pytest` testy zakończone niepowodzeniem są liczone osobno od błędów poza testem: `pytest: 2 failed, 1 error, 0 warnings`), a następnie po jednym wierszu dla każdego z pierwszych najwyżej 10 błędów w postaci `file:line:col  code  message`, z `(×N)`, gdy błąd zgłoszono w kilku miejscach, oraz wiersz `… N more errors` dla błędów, które nie są wymienione (`… 30 more errors (2 more distinct)`, gdy podano `distinct_errors`). Pod werdyktem tekst zachowuje tylko ostatnie 5 wierszy każdego strumienia (podpis `stdout tail 5`) wraz z plikiem zawierającym całe wyjście. Rekord bez `diagnostics` jest zapisywany jak dotąd: pierwsze 10 i ostatnie 10 wierszy wyjścia dłuższego niż 20 wierszy. Przy poziomie szczegółowości `detailed` nic nie jest obcinane. Rekord uruchomienia kończącego się kodem 0, które ma `digest`, zawiera ostatnie 5 wierszy każdego strumienia, a tekst zapisuje je pod pierwszym wierszem, tak jak zapisuje każde wyjście; wiersz `digest <text>` następuje po nich tylko wtedy, gdy wiersze są pomijane, a strumień ma wtedy podpis `stdout last N of M lines (full: <file>; next page: cursor <c>)`. Plik i kursor są wskazywane tylko wtedy, gdy wiersze są pomijane. Wiersz z `cwd`, `command`, `decoded` i `pid` oraz wiersz z rozmiarami strumieni należą do szczegółowości `detailed`; przy `normal` rozmiary są zapisywane tylko wtedy, gdy wiersze są pomijane i nie ma `digest`. Formaty `markdown` i `compact` zapisują ten sam werdykt; `compact` ma po wierszu rekordu wiersze `diagnostics` i `diagnostic`. `jobs "jN" view: result` zapisuje werdykt zakończonego zadania w ten sam sposób, gdy rekord `job` zawiera `diagnostics` i `digest`; zadanie bez nich jest zapisywane jak dotąd.

Poziom szczegółowości `quiet` zapisuje uruchomienie jako jeden wiersz, na przykład `OK run · exit_code 0 · 3.2s · cargo: 0 errors, 3 warnings · full: /spool/j2-stdout.txt`: bez `cwd` i `command`, bez wiersza `targets 0`, bez wyjścia. Uruchomienie, które nie zakończyło się powodzeniem, dodaje pod wierszem pierwsze 3 błędy znanego narzędzia, a w przeciwnym razie ostatnie 5 wierszy wyjścia.

Opcja wywołania `budget_chars` ogranicza tekst całej odpowiedzi; dłuższy tekst jest obcinany po ostatnim mieszczącym się wierszu i kończy się wierszem `[cut to N of M chars; full: <file>; more: next]`.

Gdy odpowiedź pomija wiersze lub obcina wiersze, raport zawiera pole `continuation` (`id`, `unit: lines`, `shown`, `remaining`, `cut_lines`), a pierwszy wiersz tekstu kończy się wskazówką „more: next”. `next` zwraca pominięte wiersze z pliku wyjściowego w częściach wielkości pierwszej odpowiedzi, `next 200` zwraca 200 wierszy, `next all` wszystko, co pozostało, a `next full` wiersze obcięte przez odpowiedź, w całości; program nie jest uruchamiany ponownie. Numery wierszy są numerami pliku, więc wiersze zwinięte przez `dedupe` liczą się jako wiersze, które zastępują. Odpowiedź pokazująca wybór wierszy (`show: errors`) jest kontynuowana od pierwszego wiersza pliku. Plik wyjściowy pozostaje w rekordzie (`output_file`, `stdout_file`, `stderr_file`) i nadal można go odczytać poleceniami `read` i `search`.

`run` czeka na program do `wait`. Program, który kończy się w czasie `wait`, daje rekord `exec`. Program nadal działający po `wait` jest kontynuowany jako zadanie w tle, a wynikiem jest rekord `job` ze `state: running`; etapy po skutku są wtedy pomijane, a raport zawiera `post_stages_deferred`. `background: true` jest tym samym co `wait: 0s`, z tą różnicą, że program ma 75 ms na wykazanie, że wystartował: program, który kończy się w tym czasie, na przykład taki, który zawodzi przy starcie, daje swój rekord `exec` z kodem zakończenia, a jego zadanie jest końcowe w `jobs`, gdy wywołanie wraca; `wait: forever` czeka do `timeout`. `run`, od którego zależą inne etapy programu, nie przechodzi w tło po domyślnym `wait`: `run` w `steps`, `each`, `when`, `repeat`, `while` lub funkcji, sprawdzenie `verify`, `run` po którym następuje etap jego własnego potoku (`|> assert exit_code: 0`) oraz `run` po którym następuje inna instrukcja programu są czekane do końca programu albo do upływu `timeout` wywołania. `wait` lub `background` zapisane w wywołaniu pozostają w mocy. Gdy `timeout` wywołania upłynie, procesy programu są kończone, zanim wywołanie pójdzie dalej, wywołanie kończy się błędem `E_TIMEOUT`, a `steps` wycofuje swoje zmiany. Pliki, które program zmienia wewnątrz `steps` albo w potoku z dalszymi etapami, trafiają do wpisu kosza tego wywołania, więc jedno `undo` przywraca je razem z pozostałymi zmianami. Parametry, których program nie podaje, przyjmują wartości z kluczy konfiguracji `run.timeout`, `run.wait`, `run.idle_timeout`, `run.track_changes`, `run.parallel`, `output.head`, `output.tail` i `output.max_bytes`.

Parametr `shell` (`sh`, `bash`, `powershell` lub `cmd`; domyślnie `none`) jest trybem zgodności, który pozostaje dla wiersza powłoki bez postaci w Nurt; żadne tłumaczenie, błąd ani raport go nie proponuje. Jest przestarzały, podobnie jak wywołania `run ["bash", "-c", …]`, `run ["sh", "-c", …]`, `run ["pwsh", "-Command", …]` i `run ["cmd", "/C", …]`: uruchomienie działa jak dotąd, o ile powłoka nie jest zabroniona, a raport zawiera notatkę `deprecated_shell` (waga `warning`), której `detail` ma postać `deprecated: shell; use: <program>` z programem Nurt, który korektor podaje dla wiersza, albo ``deprecated: shell; use: run ["program", "argument"] or a command of Nurt; see `help skill: "bash-migration"` ``, gdy wiersz nie ma tłumaczenia (zamiennik ogólny: program uruchomiony bez powłoki albo polecenie Nurt); gdy program Nurt nie mieści się w jednym wierszu do 120 znaków, `detail` wskazuje `help skill: "bash-migration"`. Notatka jest podawana raz dla sesji (w pierwszym raporcie z uruchomieniem powłoki), w jednym wierszu, także gdy program ma kilka takich uruchomień. Potok to `|>`, `2>&1` to `merge_stderr: true`, a lista połączona przez `&&` to `steps`. Z powłoką `command` jest jednym tekstem, wierszem powłoki, a program jest uruchamiany jako `sh -c "line"` (`bash -c`, `pwsh -NoProfile -NonInteractive -Command` albo `powershell`, gdy `pwsh` nie jest zainstalowane, `cmd /C`). Uruchomienie ma zadania, werdykt, limity, `cwd`, `env` i stan sesji jak każde inne `run`; rekord pokazuje wiersz poleceń, który został uruchomiony. Skutek jest klasyfikowany jak dla programu nieznanego poleceniu nurt: zmiany plików są wykrywane i zachowywane, inne skutki nie są znane. Niezainstalowana powłoka kończy się błędem `E_PROGRAM_NOT_FOUND` z `fix` wskazującym powłokę, która jest zainstalowana; `shell` z rekordami wejściowymi jest odrzucane z `E_INVALID_VALUE`.

**Zabronione powłoki.** Klucz konfiguracji `run.denied_shells` (domyślnie `["bash", "sh", "dash", "ash"]`, powłoki, które zastępuje Nurt) wymienia powłoki, których `run` nie uruchamia. Uruchomienie, którego lista polecenia zaczyna się od jednej z nich, także za `env`, `sudo`, `doas`, `nice`, `nohup`, `timeout`, `stdbuf`, `setsid` albo `time`, uruchomienie z `shell: sh` albo `shell: bash` oraz `line`, którego część uruchamia jedną z nich, są odrzucane błędem `E_SHELL_DENIED`, zanim cokolwiek z programu się wykona; `found` wskazuje powłokę, a `fix` zawiera program Nurt, który korekta podaje dla wiersza `-c`. Potok programów zapisuje się bez powłoki jako `run line: "git log | grep fix"`, a wyjście programu czyta się jako wiersze przez `run ["git", "diff"] |> lines |> filter text ~ /x/ |> first 20`. Lista jest porównywana z nazwą programu bez katalogu, `.exe` i wielkości liter; `run.denied_shells = []` dopuszcza każdą powłokę, a lista taka jak `["bash"]` zabrania tylko wymienionych powłok.

**Potoki i przekierowania bez powłoki.** Kilka programów tworzy potok: standardowe wyjście każdego jest standardowym wejściem następnego, programy działają jednocześnie, a bajty płyną kanałami o pojemności kilku porcji, więc wolny odbiorca zatrzymuje nadawcę, żaden plik nie przechowuje strumienia, a jego rozmiar nie ma ograniczenia. Potok zapisuje się jako łańcuch, `run ["a"] |> run ["b"] input: stdin`, albo jako listę poleceń, `run [["a"], ["b"]]`; w łańcuchu późniejsze `run` może podać `cwd`, `env`, `inherit_env`, `timeout`, `idle_timeout`, `max_cpu`, `max_memory`, `priority` i `merge_stderr`, a w liście każdy program przyjmuje parametry wywołania. Parametry wyniku (`show`, `head`, `tail`, `filter`, `watch`, `track_changes`, `stdout`, `stderr`, `tee`, `mode` i inne) należą do pierwszego `run`; zapisane w późniejszym `run` łańcucha przechodzą do pierwszego, więc `run [\"a\"] |> run [\"b\"] input: stdin stdout: \"/x/out.txt\"` zapisuje wyjście programu `b`. `merge_stderr` w programie, który nie jest ostatni, łączy jego standardowy błąd ze strumieniem płynącym dalej, tak jak `2>&1 |`; w liście poleceń łączy standardowy błąd każdego programu z przechwyconym wyjściem. Potok działa na pierwszym planie, aż jego programy się zakończą; `wait`, `background`, `retry`, `batch`, `shell`, `parallel` i `bail` są odrzucane.

Wynikiem jest jeden rekord `exec` programu, którego zakończenie jest zakończeniem potoku. `stages` wymienia każdy program z `command`, `pid`, `exit_code`, `status`, czasem działania, bajtami obu strumieni oraz, dla programu, który przestał czytać przed zakończeniem poprzedniego, `input_closed_early`; `pipe_status` jest listą statusów w postaci, w jakiej powłoka podaje je w `PIPESTATUS` (kod zakończenia albo 128 plus numer sygnału). `exit_code` jest kodem ostatniego programu; z `pipefail: true` jest kodem ostatniego programu, który zawiódł. Program, który zawiódł i nie rozstrzyga, jest wskazany w uwadze `exit_nonzero`. Program, który przestaje czytać (`head`), kończy kanał: poprzedni program jest odcięty od swojego wyjścia i kończy się błędem zapisu, jak w powłoce.

Rekordy wejściowe można zapisać na standardowe wejście zamiast przekazywać je jako argumenty: `input: stdin` zapisuje jeden wiersz na rekord (pole `text` lub `path` albo jedyne pole) na standardowe wejście pierwszego programu. `run` z `input: stdin` po innym `run` jest następnym programem potoku; po każdym innym poleceniu otrzymuje rekordy.

`stdout` i `stderr` wskazują pliki, które otrzymują wyjście zamiast odpowiedzi: `mode: overwrite` (domyślnie) zastępuje plik, `append` dopisuje na jego końcu, a `create` kończy się błędem `E_EXISTS`, gdy plik istnieje. `stderr: stdout` kieruje standardowy błąd tam, dokąd idzie standardowe wyjście, w kolejności zdarzeń, gdy oba trafiają do tego samego pliku albo do odpowiedzi (do odpowiedzi to `merge_stderr: true`). `tee: ["a.log", "b.log"]` zapisuje kopię standardowego wyjścia ostatniego programu do plików, gdy płynie ono dalej. Ścieżki względne są liczone od `cwd`. Pliki są zmianami uruchomienia: ich poprzednia zawartość jest zachowywana przed startem programu, a wpis kosza przywraca ją poleceniem `undo`; `exec.stdout_file` i `exec.stderr_file` je wskazują, więc `run ... stdout: "/tmp/out.txt" |> lines` odczytuje plik.

`as_file` jest podstawieniem procesu znanym z powłoki: `as_file: {a: ["sort", "x.txt"]}` uruchamia najpierw `sort x.txt`, zapisuje jego standardowe wyjście do pliku tymczasowego i zastępuje `<a>` w argumentach `command` ścieżką tego pliku, więc `run ["diff", "<a>", "<b>"] as_file: {a: ["sort", "x.txt"], b: ["sort", "y.txt"]}` jest odpowiednikiem `diff <(sort x.txt) <(sort y.txt)`. Pliki tymczasowe są zwykłymi plikami w katalogu tymczasowym hosta, w każdym systemie, i są usuwane po zakończeniu uruchomienia, także po niepowodzeniu. Programy z `as_file` działają w katalogu roboczym i środowisku wywołania, jeden po drugim, przed programem głównym; ich kody zakończenia nie wchodzą do werdyktu. Nazwa, której nie używa żaden argument, jest błędem `E_ARG`; `as_file` z potokiem, przekierowaniem w postaci potoku, rekordami wejściowymi lub plikiem wsadowym jest odrzucane.

Etapy `lines`, `parse` i `split` mogą występować po `run`: `lines` czyta plik standardowego wyjścia zakończonego uruchomienia (`stdout_file`, a przy połączonych strumieniach `output_file`), więc `run ["git", "rev-parse", "HEAD"] |> lines |> first 1` daje wiersze wyjścia jako rekordy.

Program, który działa dłużej niż `wait`, nie jest kończony: jest kontynuowany jako zadanie w tle. Bez `timeout` wywołania program nie ma limitu czasu (`run.timeout` wynosi `0s`, a `timeout: 0s` oznacza to samo); `timeout` kończy program błędem `E_TIMEOUT`, jak dotąd. Wynikiem przejścia w tło jest rekord `job` z identyfikatorem, początkiem i końcem dotychczasowego wyjścia w budżecie uruchomienia (`head`, `tail`, `max_bytes`) oraz plikami pełnego wyjścia (`output_file` albo `stdout_file` i `stderr_file`).

Priorytet i limity programu. `priority` to `low`, `normal`, `high` albo wartość `nice` od -20 do 19, tak jak podaje ją `nice -n` (w systemach uniksowych `low` to 10, a `high` to -5; Windows odwzorowuje wartość na najbliższą klasę priorytetu). Wartość niższa od bieżącej wymaga uprawnień i bez nich program zachowuje odziedziczony priorytet. `io_priority` (`idle`, `low`, `normal`, `high`) jest priorytetem wejścia i wyjścia dysku, `ionice`; tylko Linux. `max_open_files` (`ulimit -n`), `max_processes` (`ulimit -u`), `max_file_size` (`ulimit -f`), `max_stack` (`ulimit -s`) i `core_dump: false` (`ulimit -c 0`) ustawiają limity systemu dla programu, razem z `max_cpu` (`ulimit -t`) i `max_memory` (`ulimit -v`); w systemie Windows istnieją tylko `max_processes`, `max_cpu` i `max_memory`, przez obiekt zadania, a pozostałe kończą się błędem `E_OS_ONLY`. `umask` jest maską tworzenia plików w cyfrach ósemkowych, zapisywaną `umask: "022"`; istnieje tylko w systemach uniksowych, ponieważ Windows tworzy pliki z domyślną listą kontroli dostępu ich katalogu (ustawia się ją przez `attributes acl:`). Limity dotyczą programu i wszystkiego, co uruchamia, tak jak po `ulimit` w powłoce, która go uruchamia. Sesja może przechowywać te same wartości dla każdego programu (zob. `session`); parametry wywołania mają pierwszeństwo. `limits` wypisuje to, co program dziedziczy.

Sesja wywołania może ustawić katalog, zmienne i środowisko wirtualne każdego `run` (zob. `session`): kolejność pierwszeństwa katalogu roboczego to `cwd`, parametr wywołania `base`, `base` sesji, bieżący katalog procesu; zmienne sesji mają pierwszeństwo przed `env` wywołania, a wynik `run` ich nie powtarza.

Uruchomienie, które kończy się niepowodzeniem z przyczyny przejściowej, może się powtórzyć: `retry: N` (od 0 do 3, domyślnie 0, co zachowuje działanie uruchomienia bez tego parametru) dopuszcza do `N` powtórzonych prób. Próby są jednym logicznym uruchomieniem: wynikiem jest rekord `exec` ostatniej próby z `attempts` (liczba prób) i `retried` (przyczyna każdego powtórzenia, po kolei, na przykład `["ETIMEDOUT", "ETIMEDOUT"]`); `retried` nie występuje, gdy żadna próba nie została powtórzona. Pliki wyjściowe każdej próby pozostają w katalogu stanu. Po próbie zakończonej kodem innym niż 0 ostatnie 200 wierszy jej wyjścia jest dopasowywane do tabeli `nurt-transient-rules/1`, która zawiera przyczyny `ETIMEDOUT`, `ECONNRESET`, `EAI_AGAIN` (`Temporary failure in name resolution`), `registry_5xx` (odpowiedzi 502, 503 i 504 rejestrów pakietów), `file_lock` (`Blocking waiting for file lock`), `text_file_busy` i `database_locked`. `retry_on: transient` (wartość domyślna) powtarza próbę pasującą do jednej z nich; `retry_on: codes` powtarza próbę, której kod zakończenia znajduje się w `retry_codes`, i wymaga tego parametru (`retry_codes` z `retry_on: transient` jest odrzucane). Przerwa przed pierwszym powtórzeniem to `retry_delay` (domyślnie `2s`); przy każdym kolejnym powtórzeniu podwaja się i wynosi najwyżej `30s`.

Próba jest powtarzana tylko wtedy, gdy spełnione są wszystkie warunki: zakończyła się kodem innym niż 0 samodzielnie (uruchomienie zakończone przez `timeout`, `idle_timeout`, limit zasobów lub anulowanie nie jest powtarzane); jej wyjście nie zawiera błędu kompilatora (`error[E0308]`, `error TS2322`, `file.c:3:5: error:`, `SyntaxError`) ani nieudanego testu (`test result: FAILED`, `--- FAIL:`, `FAILED tests/x.py::t`), nawet gdy w tym samym wyjściu występuje przyczyna przejściowa; nie znaleziono w nim błędu rozpoznanego narzędzia; oraz nie zmieniła żadnego pliku albo wiersz poleceń jest w tabeli sklasyfikowany jako idempotentny (`cargo fetch`, `npm ci`, `git fetch`, `pip install` i podobne, także za opakowaniami takimi jak `sudo` lub `timeout`). Próba uruchomienia, którego zmiany nie są wykrywane (`track_changes: none` lub `watch: []`), liczy się jako taka, która mogła zmienić pliki. Ta sama reguła dotyczy uruchomienia, po którym stoi etap, i uruchomienia w `steps`: zmiany każdej próby są wykrywane, zanim zostanie powtórzona. Powtórzenie, które ta reguła wstrzymuje, jest podane w wyniku: notatka `exit_nonzero` uruchomienia zawiera po kodzie zakończenia powód i liczbę powtórzonych prób, które nie zostały wykonane (``exit code 1; `retry` did not repeat the run: the attempt changed files and the command is not idempotent, so a repetition could do its effects twice; 2 repeated attempts not made``). Uruchomienie z rekordami wejściowymi (`batch`) nie jest powtarzane, a `retry` z rekordami wejściowymi jest odrzucane. Wywołanie z `retry` większym niż 0 liczy się jako oczekiwanie na kontrolę statyczną, ponieważ może zasypiać między próbami. Uruchomienie, które po `wait` przechodzi w tło, nie jest powtarzane.

Zmiany wprowadzone przez program są wykrywane za pomocą `track_changes`. Tryb `auto` jest ograniczony tak, aby nigdy nie zatrzymał uruchomienia: nie skanuje korzenia systemu plików, nie wchodzi do katalogów innych systemów plików i rezygnuje, gdy obserwowane katalogi zawierają więcej niż 200 000 wpisów lub jedno skanowanie trwa dłużej niż 3 s. Program działa wtedy bez wykrywania, a raport zawiera notatkę `detection_scope` podającą przyczynę i wskazującą, co zrobić: wskazać w `watch` katalogi, które program zmienia, lub użyć `track_changes: scan`. Sesja pokazuje tę notatkę raz dla tych samych katalogów; późniejsze raporty zachowują ją dla szczegółowości `detailed`. `watch: []` wyłącza wykrywanie tak jak `track_changes: none`: żaden katalog nie jest skanowany ani obserwowany, a wynik nie ma listy zmian ani notatki `detection_scope`. Uruchomienie ze śledzeniem zawiera notatkę `detection_scope` wymieniającą obserwowane katalogi, katalogi innych systemów plików, do których nie wchodzono, oraz liczbę katalogów, których nie można było odczytać z braku uprawnień; liczba jest częścią tej notatki, a skanowanie katalogu takiego jak `/tmp` nie dodaje własnego ostrzeżenia. Skanowania przed programem i po nim kończą się przy anulowaniu i przy `timeout`; skanowanie przed programem, które osiągnie `timeout`, kończy uruchomienie błędem `E_TIMEOUT`, a anulowane błędem `E_CANCELLED`. Skanowanie po programie może przekroczyć `timeout` o najwyżej 5 s, aby zmiany programu zakończonego przez limit zostały nadal zapisane; skanowanie przerwane wcześniej nie zapisuje zmian i informuje o tym w notatce. `run`, które nie zmienia żadnego pliku, nie zgłasza `nothing_matched`, ponieważ program nie jest etapem wybierającym cele. Z `quiet_on_success: true` i kodem zakończenia 0 raport nie dodaje do wyniku notatek o ważności informacyjnej (`detection_scope`, `ignored`); notatki o wyższej ważności oraz wszystkie notatki uruchomienia z innym kodem zakończenia pozostają.

Tekst raportu wymienia wykryte zmiany po jednym pliku w wierszu, z wyjątkiem plików pod jednym katalogiem, które są zgłaszane w jednym wierszu z liczbą plików, ich działaniem i sumą ich rozmiarów, na przykład `+ .git/ 42 files created  4.1kib`; nagłówek liczy każdy plik. Katalog jest zwijany w dwóch przypadkach: jest wewnętrznym katalogiem narzędzia (`.git`, `.hg` lub `.svn`), niezależnie od liczby jego plików, albo leży pod nim co najmniej 8 zmienionych plików. Liczba 8 jest stałą `FOLD_THRESHOLD` raportu. Katalogiem jest pierwszy katalog pod katalogiem roboczym programu; dla pliku poza katalogiem roboczym jest to katalog, który zawiera plik, a plik bezpośrednio w katalogu roboczym nigdy nie jest zwijany. Format `json` i poziom szczegółowości `detailed` wymieniają każdy plik.

`watch` obserwuje katalogi, a nie proces: mechanizm śledzenia zmian porównuje obserwowane katalogi przed programem i po nim i bez uprawnienia `CAP_SYS_ADMIN` w Linuksie, a w innych systemach zawsze, nie potrafi stwierdzić, który proces zapisał plik; z tym uprawnieniem pomija zmianę, którą zapisały wyłącznie procesy spoza drzewa procesów Nurta. Tekst raportu mówi więc `changes observed in <directory> while the program ran`, a rekord `exec` zawiera `changes_scope`: `directory` dla zmian zaobserwowanych w obserwowanych katalogach, `shared`, gdy obserwowany katalog jest współdzielony z innymi procesami, czyli jest katalogiem tymczasowym systemu (`/tmp`, `/var/tmp` lub katalogiem zgłoszonym przez hosta) albo katalogiem, w którym inne sesje zmieniały pliki w czasie działania programu. Zmiana pod ścieżką, którą kosz zapisuje z operacją zatwierdzoną w czasie działania programu, czy to innej sesji, czy innego wywołania tej samej sesji (`write`, polecenie `git`, inne zadanie w tle), jest pomijana na liście i nie trafia do wpisu uruchomienia; raport liczy je w `other_sessions` i zapisuje jeden wiersz `N changes by other sessions not shown`. Operacje samego uruchomienia nie są liczone. Raport z `changes_scope: shared` zawiera notatkę ostrzegawczą `detection_scope`, gdy pominięto zmiany: podaje ich liczbę i zaleca zawężenie `watch` do katalogu programu, na przykład `watch: ["/home/user/project"]`. W katalogu tymczasowym systemu i w katalogu, do którego może pisać każde konto (tryb `1777`), zmiana jest zmianą programu tylko wtedy, gdy coś to pokazuje: system wskazuje proces uruchomienia jako piszący albo wiersz poleceń lub `watch` wymienia ścieżkę lub katalog nad nią. Każda inna zmiana w takim miejscu nie trafia na listę ani do dziennika, więc `undo` nigdy nie rusza plików innego procesu. Zmian innych procesów, których kosz nie zapisuje, takich jak zmiany programu uruchomionego poza Nurt, nie można odróżnić i pozostają na liście.

Nazwy z klucza konfiguracji `run.track_ignore` (domyślnie `.git`) nie są skanowane. Wpis o takiej nazwie, który program tworzy, na przykład przez `git init`, trafia do kosza jako utworzony wraz z całą zawartością, więc `undo` go usuwa. Zmiany pod wpisem o takiej nazwie, który istniał przed uruchomieniem programu, nie są zapisywane i `undo` ich nie cofa; gdy mechanizm śledzenia zmian zobaczył takie zmiany, raport zawiera notatkę `ignored`, która to mówi.

Kod zakończenia różny od zera w ostatnim albo jedynym wierszu programu jest wynikiem, a nie błędem: stan to `ok`, `exec.exit_code` zawiera kod, a raport zawiera `exit_nonzero`. W wierszu, po którym są następne, zatrzymuje program: następne wiersze się nie wykonują, a błąd `E_ASSERT` podaje polecenie, jego kod zakończenia, koniec jego wyjścia (`details.exec`) i wiersze, które się nie wykonały (`details.skipped_lines`). Program idzie dalej, gdy wiersz podaje przyjmowane kody, `|> assert exit_code: 0..1` albo `..` dla każdego kodu i zakończenia sygnałem, oraz gdy późniejszy wiersz czyta `exit_code`, zanim uruchomi się inny program, jak `when exit_code != 0 { … }`; `A || B` wykonuje `B` po niepowodzeniu `A`. Wyszukiwanie, które nic nie znalazło, nie jest niepowodzeniem: kod 1 programów `rg`, `grep`, `egrep`, `fgrep`, `zgrep`, `ag`, `ack`, `findstr` i `git grep` nie zatrzymuje programu. Użyj `|> assert exit_code: 0`, aby zakończyć się niepowodzeniem także na kodzie w ostatnim wierszu; wewnątrz `steps`, `each` i pozostałych konstrukcji ta sama asercja kończy krok niepowodzeniem i wycofuje wcześniejsze kroki, a bez niej blok i wiersze po bloku idą dalej. Program, który konsola kończy z powodu `timeout` lub `idle_timeout`, kończy się błędem `E_TIMEOUT`, program zakończony przez `max_cpu` lub `max_memory` błędem `E_LIMIT`, a program zakończony przez anulowanie błędem `E_CANCELLED`. Błąd jest krótki i ustrukturyzowany: `effect_applied: true`, ponieważ zmiany wprowadzone do tego czasu pozostają, oraz płaskie szczegóły bez zagnieżdżonego rekordu i bez tekstu wyjścia: `reason` (`timeout`, `idle`, `memory`, `cpu` lub `cancel`), `command`, `cwd`, `pid`, `exit_code` (`-1`), `elapsed` (milisekundy), `timed_out`, `stalled`, `stdout_bytes`, `stderr_bytes`, `stdout_lines` i `stderr_lines`; dla uruchomienia z rekordami wejściowymi także `batches`, liczba partii. Wyjście programu pozostaje w plikach buforowych uruchomienia.

Z rekordami wejściowymi `path` każdego rekordu `entry` lub `match` staje się argumentem po `command`. Bez `batch` dla każdego rekordu działa jeden proces; z `batch: n` argumenty są dzielone na partie po najwyżej `n`. `parallel` uruchamia tyle partii naraz; wyniki zachowują kolejność partii. Wszystkie partie działają do końca, zanim wywołanie wróci, niezależnie od `wait`. Wynikiem jest jeden rekord `exec`: jego `exit_code` wynosi 0, gdy każda partia zakończyła się kodem 0, w przeciwnym razie jest kodem pierwszej nieudanej partii w kolejności partii; `stdout` i `stderr` zawierają wyjście partii w kolejności partii, a wyjście niekończące się znakiem nowego wiersza jest od następnego oddzielone znakiem nowego wiersza, więc ostatni wiersz jednego procesu i pierwszy wiersz następnego nigdy nie leżą w jednym wierszu (wyjście jednego procesu nigdy się nie zmienia, a `stdout_bytes` liczy dodane znaki nowego wiersza); `batches` wyświetla numer, argumenty, kod zakończenia i czas działania każdej partii, a `failed_batches` liczy niepowodzenia. Po niepowodzeniu pozostałe partie nadal działają, chyba że ustawiono `bail: true`, które nie uruchamia kolejnych partii. Puste wejście nie uruchamia żadnego procesu. Gdy `command` używa pól rekordu wejściowego, polecenie jest obliczane dla każdego rekordu, a `batch` nie jest przyjmowane.

Podgląd (`preview: true`) rozwiązuje program i zwraca program, argumenty w postaci otrzymywanej przez program (`argv`; dla plików wsadowych wiersz poleceń interpretera), katalog roboczy, `launcher`, `env_keys`, `stdin`, `timeout`, `wait`, `watch` i `track_changes`, bez uruchamiania czegokolwiek.

Wiersz poleceń pliku wsadowego nie może zawierać przerwania wiersza: interpreter w tym miejscu kończy polecenie. Argument z `\r` lub `\n` dla pliku wsadowego oraz argument ze znakiem NUL dla dowolnego programu kończy się błędem `E_ARG`; `details.index` podaje pozycję w `command`, a `fix` przekazuje tekst zamiast tego na standardowe wejście.

Każde zadanie uruchomienia, partii lub `retry` emituje `job.started`, następnie `job.output` i `job.progress`, a potem jedno `job.finished`, także gdy zadanie jest kontynuowane w tle. Polecenie nie emituje `exec.started` ani `exec.finished`: te zdarzenia obejmują cały program i pochodzą z silnika.

**Uprawnienia.** `privilege: elevated` uruchamia program z uprawnieniami administratora, `as_user: "NAME"` jako inne konto; `sudo`, `doas` i `run0` nie są zapisywane na liście argumentów (lista zaczynająca się od `sudo` jest poprawiana na to samo `run` z `privilege: elevated`). Pliki zmieniane przez program są zgłaszane, ale nie są zachowywane: wpis jest nieodwracalny, a raport informuje o tym przed zmianą.

```nurt
run ["systemctl", "daemon-reload"] cwd: "/" privilege: elevated
```

**Warstwa kopiowana przy zapisie.** `sandbox: true` uruchamia program w nowej warstwie `sb<N>` nad systemami plików hosta (Linux, `sandbox.enabled = true`). Program widzi każdy plik hosta, ale każdy zapis, usunięcie i zmiana atrybutów trafia do warstwy: prawdziwe pliki się nie zmieniają, uruchomienie nie tworzy wpisu kosza, a rekord `exec` podaje warstwę w polu `sandbox`. Zapisy są przechowywane w pamięciowym systemie plików o rozmiarze `sandbox_limit` bajtów (domyślnie `sandbox.max_size`, 2 GiB); powyżej program dostaje `ENOSPC`, a warstwa notatkę `sandbox_limit`. Przy `sandbox.store = "disk"` zapisy leżą na dysku, dopóki program działa, w `<sandbox.store_dir>/sb<N>` albo w katalogu warstwy, a host, którego jądro nie montuje systemu plików nakładek w przestrzeni nazw użytkownika, buduje warstwę programem `fuse-overlayfs` (tryb `rootless_fuse`). `sandbox_net: block` (domyślnie `sandbox.net`) daje programowi własną sieć z samym interfejsem pętli zwrotnej, `allow` sieć rzeczywistą; `sandbox_identity: root` nadaje programowi w warstwie identyfikator 0 z uprawnieniami tylko do plików konta; `sandbox_exit: discard` usuwa zmiany warstwy po zakończeniu programu. Z `privilege: elevated` (albo przy uruchomieniu przez administratora) warstwa powstaje w trybie `identity`: każdy identyfikator hosta jest odwzorowany, więc program zapisuje w `/usr` lub `/etc` i nadaje plikom inne konta w warstwie, `sandbox_identity: user` uruchamia go jako konto, a `root` jako administratora, a każde kolejne wywołanie dotyczące warstwy (`sandbox.show`, `sandbox.changes`, `sandbox.commit`, `sandbox.discard`, następne uruchomienie) trafia do tego samego backendu. `sandbox: "sb<N>"` uruchamia program w istniejącej warstwie sesji czekającej na zatwierdzenie: program widzi zapisy wcześniejszych uruchomień, a warstwa zachowuje nowszy stan każdego wpisu, więc `./configure`, `make` i `make install` budują jedną warstwę. Katalog stanu Nurta, katalog uruchomieniowy konta, katalog agenta SSH i ścieżki `sandbox.mask` są w warstwie ukryte. `sandbox.list` i `sandbox.show sb<N>` pokazują warstwę, `sandbox.changes sb<N> diff: true` wymienia jej zmiany, `sandbox.commit "sb<N>"` przenosi je do systemu jako jeden wpis dziennika, który cofa `undo`, a `sandbox.discard "sb<N>"` usuwa warstwę.

| Odmowa | Kod | Przyczyna |
|---|---|---|
| `watch`, `track_changes`, `batch`, `input`, `as_file`, `as_sink`, `retry` lub `coproc` z `sandbox` | `E_PARAM_CONFLICT` | warstwa sama przechowuje zmiany i uruchamia swoje programy jeden raz |
| `env`, `inherit_env`, `timeout`, `idle_timeout`, `max_cpu`, `max_memory`, `priority` lub `fds` w dalszym `run` łańcucha w warstwie | `E_PARAM_CONFLICT` | każdy program potoku ma środowisko i limity pierwszego programu |
| `sandbox_net`, `sandbox_exit`, `sandbox_limit` lub `sandbox_identity` bez `sandbox` | `E_PARAM_CONFLICT` | parametr dotyczy tylko warstwy |
| warstwy wyłączone, inny system, wywołanie wewnątrz warstwy, wyłączone przestrzenie użytkowników | `E_UNSUPPORTED` | `details.reason`: `disabled`, `os`, `nested`, `userns_disabled` i pozostałe przyczyny `sandbox.check` |
| magazyn na dysku, którego nakładki nie mogą wyłączyć ze swoich warstw dolnych, albo `sandbox.store_dir` zawierające `,`, `:` lub `\` | `E_UNSUPPORTED` | `details.reason`: `store_dir` |
| `sandbox: "sb<N>"` warstwy, która nie istnieje, należy do innej sesji albo na nic nie czeka | `E_NOT_FOUND` | `problem = "sandbox"` |
| `sandbox: "sb<N>"` warstwy uruchomionej albo takiej, której zatwierdzenie czeka na wpis dziennika | `E_IN_USE` | poczekaj na zakończenie programu albo zatwierdzenia |
| `sandbox: "sb<N>"` z innymi prawami niż przy utworzeniu warstwy albo z innym `sandbox_identity` | `E_UNSUPPORTED`, `E_PARAM_CONFLICT` | `details.reason`: `mode`; warstwa zachowuje swój tryb i tożsamość |
| `sandbox.max_layers` warstw lub `sandbox.store_max_size` bajtów w magazynie | `E_LIMIT` | `sandbox.discard` zwalnia magazyn |

```nurt
run ["make", "install"] cwd: "/srv/app" sandbox: true
```

Potok programów działa w jednej warstwie: trafiają do niej zapisy każdego programu oraz pliki `stdout`, `stderr`, `tee` i przekierowań `line`. Rekord `exec` podaje status każdego programu w `pipe_status` i nie ma listy `stages`. Plik przekierowania, którego nie można otworzyć, kończy uruchomienie kodem 127, zanim wystartuje program.

```nurt
run line: "cat config.toml | tee /etc/app/config.toml" cwd: "/srv/app" sandbox: true
```

```nurt
run ["make", "install"] cwd: "/srv/app" sandbox: "sb3"
```

<a id="output-of-a-program-as-a-value"></a>

### Wyjście programu jako wartość

Potok w nawiasach, zapisany tam, gdzie argument przyjmuje tekst lub ścieżkę, jest wartością tego argumentu, tak jak `$(…)` w powłoce:

```
run ["git", "tag", "release", (run ["git", "rev-parse", "HEAD"])]
run ["echo", format("{}/bin", (run ["git", "rev-parse", "--show-toplevel"]))]
lines (run ["git", "rev-parse", "--show-toplevel"])
```

* Wartością wewnętrznego `run` jest jego standardowe wyjście jako jeden tekst, bez znaków końca wiersza na końcu. Tekst jest jednym słowem polecenia zewnętrznego: nigdy nie jest dzielony na spacjach ani odczytywany jako wzorzec, co odróżnia go od `$(…)` bez cudzysłowów w powłoce.
* Program wewnętrzny, który kończy się kodem innym niż 0, kończy podstawienie błędem `E_STAGE_FAILED`, a etap zewnętrzny nie startuje. Bash kontynuuje z pustym słowem; Nurt zatrzymuje się, bo wartość pobrana z nieudanego programu nie jest wartością, którą program miał dać.
* Wyjście jest czytane z pliku, który zawiera całe standardowe wyjście wewnętrznego `run`, do 16 MiB; większe wyjście kończy się błędem `E_LIMIT`.
* Potokiem wewnętrznym może być `run` albo potok odczytu (`find`, `git.branch`, `lines` …); jego wartością jest jedyne pole jedynego rekordu. Potok zmieniający pliki jest odrzucany przy wiązaniu programu: `E_TYPE`.
* Potoki wewnętrzne działają przed powiązaniem etapu zewnętrznego, w kolejności zapisu. W podglądzie wewnętrzny `run` nie jest uruchamiany, a jego wartością jest pusty tekst.
* Forma jest dostępna dla parametrów typu `text` i `path`, dla elementu listy takich parametrów (`command`) oraz dla argumentu `format`. W warunku `when`, `while` i `verify` wartościami są tylko potoki odczytu.

<a id="descriptors-above-2"></a>

### Deskryptory powyżej 2

`fds` przekazuje programowi pliki jako deskryptory powyżej 2, tak jak w powłoce `3>file`, `3>>file`, `3<file` i `3<>file`:

```
run ["tool", "--status-fd=3"] fds: {"3": ">status.log"}
run ["tool", "--key-fd=4"] fds: {"4": "<key.bin"}
```

* Kluczem jest numer deskryptora, od 3 do 255; 0, 1 i 2 przekazują `stdin`, `stdout` i `stderr`.
* Wartość to operator i plik: `>file` tworzy plik i opróżnia go, `>>file` tworzy go i zapisuje na jego końcu, `<file` otwiera istniejący plik do odczytu, `<>file` otwiera go do odczytu i zapisu i zachowuje jego zawartość. Plik względny jest liczony od `cwd`.
* Pliki są otwierane przed startem programu; plik, którego nie da się otworzyć, kończy się błędem `E_SPAWN`, a program nie startuje. Program, który nie używa deskryptora, nie zauważa go, a deskryptor, który nie został podany, jest w programie zamknięty.
* Plik zapisywany przez deskryptor jest zmianą uruchomienia: `undo` przywraca jego poprzednią zawartość.
* W potoku programów `fds` należy do programu, dla którego jest zapisane: do pierwszego w `run [["a"], ["b"]]` i do programu własnego `run` w łańcuchu.
* W Linuksie i macOS deskryptory są kopiowane przez `dup2` między `fork` a `exec`. W Windows są podawane w tablicy dziedziczonych deskryptorów biblioteki uruchomieniowej C (`lpReserved2` informacji o starcie) i na liście uchwytów `STARTUPINFOEX` (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`); widzą je tylko programy zbudowane z biblioteką uruchomieniową C firmy Microsoft, inne programy je pomijają.

<a id="a-pipe-written-as-one-text"></a>

### Potok zapisany jako jeden tekst

`line` zapisuje programy, potoki i przekierowania wywołania jako jeden tekst, który czyta Nurt i którego nie uruchamia żadna powłoka:

```
run line: "git log --oneline | grep fix | wc -l"
run line: "sort data.txt | uniq -c > counts.txt 2>&1" cwd: "/srv/app"
run line: "gzip -dc a.tar.gz | tar -t"
```

* Słowa oddziela biały znak. `'…'` zachowuje każdy znak; `"…"` zachowuje każdy znak poza `\"` i `\\`; ukośnik wsteczny poza cudzysłowami czyni następny znak częścią słowa.
* Niecytowany `|` kończy program. `> F`, `>> F`, `2> F` i `2>&1` to parametry `stdout`, `mode`, `stderr` i `merge_stderr` całego potoku, a `< F` to `stdin_file` pierwszego programu; wywołanie, które podaje też taki parametr, kończy się błędem `E_INVALID_VALUE`.
* Nic nie jest rozwijane. Znak, który powłoka by rozwinęła lub wykonała, czyli niecytowany `$`, `` ` ``, `;`, `&`, `(`, `)`, `*`, `?`, `[`, `]`, `{`, `}`, `~` lub `#`, oraz `$` lub `` ` `` wewnątrz `"…"`, kończy się błędem `E_INVALID_VALUE`, żeby wiersz nigdy nie znaczył czegoś innego, niż się czyta. `'$HOME'` to pięć znaków.
* Jeden program to `run ["git", "log"]`; dwa lub więcej to potok `run [["git", "log"], ["wc", "-l"]]`, z tym samym `pipefail`, `pipe_status` i plikami co ta forma. `line` razem z `command` to `E_ARG`.

Wiersz jest najkrótszym tekstem potoku programów: dla `producer --all | filter -x | consumer -n 5` (42 znaki w powłoce) łańcuch `run [...] |> run [...] input: stdin` zajmuje 106 znaków, lista list 70, a wiersz 54; dla `tar -cf - src | gzip -9 | sha256sum` te same formy zajmują 35, 63 i 47. Żadna forma nie dojdzie do 70% tekstu powłoki, bo słowa programów są tekstem powłoki; wiersz dodaje `run line: ""` i odstępy potoku.

<a id="programs-that-read-a-file-the-program-writes"></a>

### Programy czytające plik zapisywany przez program

`as_sink` to `>(...)` powłoki. Program otrzymuje ścieżkę pliku tymczasowego tam, gdzie stoi `<name>`, a program odbiorcy czyta ten plik jako swoje standardowe wejście:

```
run ["tool", "--log", "<log>"] as_sink: {log: ["gzip", "-c"]}
run ["tool", "--log", "<log>"] as_sink: {log: {command: ["gzip", "-c"], stdout: "tool.log.gz"}}
```

* Powłoka uruchamia czytelnika od razu i przesyła mu dane strumieniem. Tutaj odbiorca startuje po zakończeniu programu i czyta cały plik, więc nie nadaje się program, który potrzebuje działającego czytelnika w czasie zapisu albo który zapisuje bez końca. Dla każdego innego programu wynik jest taki sam.
* Na program czeka się do jego końca, jak przy `wait: forever`; `background` z `as_sink` jest odrzucane.
* Wyjście odbiorcy jest odrzucane, chyba że odbiorca jest mapą z `stdout`: plik dostaje je wtedy, a `undo` przywraca jego poprzednią zawartość.
* Odbiorca, który kończy się kodem innym niż 0, kończy wywołanie błędem `E_STAGE_FAILED`, już po zakończeniu programu głównego.
* Nazwa, której nie używa żaden argument, to `E_ARG`. `as_sink` nie dotyczy potoku programów, uruchomienia na rekordach wejściowych ani pliku wsadowego.

<a id="a-program-that-stays-running"></a>

### Program, który działa między wywołaniami

`coproc` to koproces powłoki. Pierwsze wywołanie z nazwą uruchamia program; kolejne wywołania z tą samą nazwą i tym samym poleceniem rozmawiają z nim:

```
run ["bc", "-l"] coproc: "calc" send: "1/3" receive: 1
run ["bc", "-l"] coproc: "calc" send: ["2+2", "3*3"] receive: 2
run ["bc", "-l"] coproc: "calc" close: true
```

* `send` to wiersz albo lista wierszy; znak końca wiersza jest dodawany. `receive: N` czyta `N` wierszy; `until: /pattern/` czyta do pierwszego pasującego wiersza, razem z nim. Oba kończą się na `timeout`, a bez niego po 10 sekundach; tak zakończony odczyt nie jest błędem: `timed_out` ma wartość `true`, odczytane dotąd wiersze są zwracane, a następne wywołanie czyta resztę.
* `close: true` zamyka wejście, czyta resztę wyjścia i czeka na zakończenie programu do `timeout`; program, który się nie kończy, jest kończony.
* Wynikiem jest jeden rekord `map`: `coproc`, `pid`, `started` (wywołanie uruchomiło program), `sent`, `received`, `lines`, `matched`, `timed_out`, `exited` i `exit_code`.
* Program żyje w procesie, który wykonuje program Nurt: w skrypcie, sesji, programie z kilku instrukcji. Wywołanie `nurt` z jedną instrukcją kończy się razem z nią i zabiera program ze sobą.
* Standardowy strumień błędów programu jest odrzucany. Program nie jest zadaniem: nie ma innych ograniczeń niż `timeout` odczytu i nie jest wymieniany przez `jobs`.
* Nazwa uruchomiona z innym poleceniem to `E_ARG`. Nazwa składa się z liter, cyfr, `_` i `-`. `coproc` nie łączy się z `pipe`, `as_file`, `as_sink`, `input`, `batch` i `shell`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `command` | `list<text> \| list<list<text>>` | none | Program i argumenty; pierwszy element to program. Lista takich list jest potokiem programów. Z powłoką jeden tekst: wiersz powłoki. Wymagany, o ile nie podano line. |
| `line` | `text` | none | Programy, potoki i przekierowania zapisane jako jeden tekst i uruchamiane bez powłoki: `git log \| grep fix \| wc -l`. Słowa dzieli biały znak, '…' i "…" cytują, \| oddziela programy, > >> 2> 2>&1 < przekierowują; nic nie jest rozwijane, a znak, który powłoka by rozwinęła (`` $ ` ; & ( ) * ? [ ] { } ~ ``), jest błędem, chyba że ujęto go w '…'. |
| `cwd` | `path` | parametr wywołania base, w przeciwnym razie bieżący katalog procesu | Katalog roboczy programu. |
| `env` | `map<text>` | none | Zmienne środowiskowe do ustawienia; null usuwa zmienną. Program jest wyszukiwany w PATH powstałego środowiska, więc PATH podane tutaj zaczyna obowiązywać. |
| `inherit_env` | `enum(all\|none)` | `all` | Dziedziczy środowisko konsoli albo zaczyna tylko od run.env_defaults i env; przy none program podany nazwą wymaga PATH w env albo w run.env_defaults. |
| `stdin` | `text \| path` | none | Tekst lub plik podany na standardowe wejście; w przeciwnym razie wejście jest puste. |
| `terminal` | `bool` | brak | Uruchom program na pseudoterminalu: terminalu użytkownika w sesji interaktywnej, w przeciwnym razie przechwyconym. Gdy parametr pominięto, znany program interaktywny dostaje terminal w sesji. |
| `answers` | `list<map<any>>` | none | Odpowiedzi na pytania programu na przechwyconym terminalu: lista `{prompt: /regex/, text: "odpowiedź"}`; pytanie, do którego nie pasuje żadna odpowiedź, kończy uruchomienie błędem `E_INTERACTIVE`. |
| `timeout` | `duration` | `0s` | Limit czasu programu; 0s oznacza brak limitu. |
| `idle_timeout` | `duration` | `60s` | Limit czasu, w którym program nie wypisuje nic na wyjście, nie zużywa czasu procesora i nie czeka na blokadę pliku ani na dysk; 0s oznacza brak limitu. W systemie Linux program, który czeka na blokadę trzymaną przez inny proces (`flock`, `fcntl`) albo na nieprzerywalną operację dyskową, nie jest bezczynny i kończy go dopiero `timeout`. Zmiany uruchomienia zakończonego limitem są zapisywane w całości i `undo` je cofa; wewnątrz `steps` wycofywany jest cały wpis. |
| `wait` | `duration \| enum(forever)` | `3s` | Czas oczekiwania na program, zanim będzie kontynuowany jako zadanie; forever czeka do timeout. |
| `background` | `bool` | `false` | Uruchamia od razu jako zadanie, tak samo jak wait: 0s. |
| `merge_stderr` | `bool` | `false` | Scala standardowe wyjście błędów ze standardowym wyjściem. |
| `inverse` | `text` | brak | Program Nurt, który cofa skutki uruchomienia poza systemem plików. Silnik sprawdza go przed uruchomieniem i przechowuje w dzienniku razem z wpisem, a `undo` wpisu go wykonuje; bez niego te skutki pozostają nieodwracalne. Nie cofa zmian plików, które przywraca dziennik. |
| `show` | `enum(auto\|both\|stdout\|stderr\|errors\|summary\|none)` | `auto` | Wyjście zwracane w wyniku; pełne wyjście jest zawsze przechowywane w pliku. |
| `head` | `int` | brak | Liczba zwracanych pierwszych wierszy wyjścia; bez head i tail zwracany jest każdy wiersz, a tekst skraca budżet odpowiedzi. |
| `tail` | `int` | brak | Liczba zwracanych ostatnich wierszy wyjścia; bez head i tail zwracany jest każdy wiersz, a tekst skraca budżet odpowiedzi. |
| `max_bytes` | `int` | `1048576` | Liczba bajtów tekstu wyjścia przechowywanych we wszystkich strumieniach razem (całe wyjście jest w pliku); 0 oznacza brak limitu. |
| `filter` | `regex` | none | Zwraca tylko pasujące wiersze wyjścia. |
| `context` | `int` | `0` | Liczba wierszy kontekstu wokół wierszy pasujących do filter. |
| `dedupe` | `bool \| enum(off\|identical\|numbers)` | `identical` | Zwija kolejne identyczne wiersze wyjścia; numbers zwija także wiersze różniące się tylko liczbami. |
| `quiet_on_success` | `bool` | `false` | Nie zwraca wyjścia, gdy kod zakończenia wynosi 0. |
| `output_encoding` | `text` | `"auto"` | Kodowanie wyjścia programu; auto wykrywa je automatycznie. |
| `watch` | `list<path>` | none | Katalogi obserwowane pod kątem zmian w czasie działania programu; lista może zawierać zmiany innych procesów. |
| `track_changes` | `enum(auto\|scan\|events\|none)` | `auto` | Metoda wykrywania zmian wprowadzonych przez program. |
| `sandbox` | `bool \| text` | `false` | Uruchamia program w warstwie kopiowanej przy zapisie sb<N>: jego zapisy zostają w warstwie, a prawdziwe pliki się nie zmieniają; tylko Linux, włączane przez sandbox.enabled. |
| `sandbox_net` | `enum(block\|log\|allow)` | none | Sieć programu w warstwie: block daje mu tylko interfejs pętli zwrotnej, log sieć hosta z zapisem prób połączenia, allow sieć hosta; domyślnie sandbox.net. |
| `sandbox_exit` | `enum(keep\|discard)` | `keep` | Co dzieje się z warstwą po zakończeniu programu: keep czeka na zatwierdzenie albo odrzucenie, discard usuwa ją po zliczeniu zmian. |
| `sandbox_limit` | `size` | none | Największy rozmiar zapisów warstwy; powyżej program dostaje ENOSPC; domyślnie sandbox.max_size. |
| `sandbox_identity` | `enum(user\|root)` | none | Tożsamość programu w warstwie: user zachowuje identyfikator konta, root nadaje 0, z prawami tylko do plików konta w trybie rootless i do każdego pliku warstwy w trybie identity administratora; domyślnie sandbox.identity. |
| `max_cpu` | `duration` | none | Limit czasu procesora. |
| `max_memory` | `size` | none | Limit pamięci. |
| `priority` | `enum(low\|normal\|high) \| int` | `normal` | Priorytet szeregowania: low, normal, high albo wartość nice od -20 do 19, jak podaje ją nice -n; ujemna wartość wymaga uprawnień. |
| `io_priority` | `enum(idle\|low\|normal\|high)` | none | Priorytet wejścia i wyjścia dysku programu (ionice); tylko Linux. |
| `umask` | `text \| int` | none | Maska tworzenia plików programu w cyfrach ósemkowych, 022 lub "022"; tylko systemy uniksowe. |
| `max_open_files` | `int` | none | Limit otwartych plików programu (ulimit -n); tylko systemy uniksowe. |
| `max_processes` | `int` | none | Limit procesów: konta w systemach uniksowych (ulimit -u), całego drzewa w systemie Windows. |
| `max_file_size` | `size` | none | Limit rozmiaru pliku zapisywanego przez program (ulimit -f); tylko systemy uniksowe. |
| `max_stack` | `size` | none | Limit stosu programu (ulimit -s); tylko systemy uniksowe. |
| `core_dump` | `bool` | none | false zabrania plików core (ulimit -c 0). |
| `label` | `text` | none | Krótka nazwa zadania. |
| `description` | `text` | none | Opis zadania. |
| `progress` | `regex` | none | Wzorzec wierszy wyjścia zgłaszających postęp. |
| `summary` | `list<regex>` | none | Wzorce, których najnowsze dopasowania tworzą wiersz stanu. |
| `batch` | `int` | none | Uruchamia program raz dla każdej partii tylu argumentów wejściowych. |
| `parallel` | `int` | `1` | Liczba partii uruchamianych jednocześnie; wyniki zachowują kolejność partii. |
| `bail` | `bool` | `false` | Przestaje uruchamiać partie po pierwszej nieudanej partii. |
| `shell` | `enum(none\|sh\|bash\|powershell\|cmd)` | `none` | Przestarzałe. Uruchamia command, jeden tekst, jako wiersz tej powłoki, z potokami i przekierowaniami; none uruchamia program bez powłoki. Zamiennik: `run ["program", "argument"]` bez powłoki albo polecenie Nurt; raport zawiera notatkę `deprecated_shell`. Powłoka wymieniona w `run.denied_shells` (domyślnie `sh` i `bash`) jest odrzucana błędem `E_SHELL_DENIED`, zanim cokolwiek się uruchomi. |
| `stdin_file` | `path` | none | Plik, którego zawartość jest standardowym wejściem programu. |
| `fds` | `map<text>` | none | Pliki przekazane programowi jako deskryptory powyżej 2: kluczem jest numer, od 3 do 255, wartością `>file`, `>>file`, `<file` lub `<>file`, tak jak `3>file`, `3>>file`, `3<file` i `3<>file` w powłoce. W Windows deskryptory widzą tylko programy zbudowane z biblioteką uruchomieniową C firmy Microsoft. |
| `input` | `enum(args\|stdin)` | `args` | Sposób użycia rekordów wejściowych: args przekazuje ich ścieżki jako argumenty; stdin zapisuje jeden wiersz tekstu na rekord na standardowe wejście programu. |
| `pipe` | `list<map<any>>` | none | Programy po pierwszym w potoku, każdy jako mapa jego parametrów (command, cwd, env, timeout, merge_stderr); zapisywane jako `run [...] \|> run [...] input: stdin`. |
| `pipefail` | `bool` | `false` | Kodem zakończenia potoku jest kod ostatniego programu, który zawiódł, a nie ostatniego programu. |
| `as_file` | `map<list<text>>` | none | Programy, których standardowe wyjście jest zapisywane do plików tymczasowych; `<name>` w argumencie command jest zastępowane ścieżką pliku o danej nazwie, tak jak `<(...)` w powłoce. |
| `as_sink` | `map<any>` | none | Programy, które czytają plik zapisywany przez program, tak jak `>(...)` w powłoce: `<name>` w argumencie command jest zastępowane ścieżką pliku tymczasowego, a po zakończeniu programu program o danej nazwie czyta ten plik jako swoje standardowe wejście. Wartością jest polecenie albo mapa `command` i `stdout`, czyli pliku, który otrzymuje wyjście odbiorcy. |
| `coproc` | `text` | none | Nazwa programu, który działa między wywołaniami, tak jak `coproc` w powłoce: pierwsze wywołanie z tą nazwą uruchamia command, kolejne wywołania z tą nazwą i tym samym poleceniem rozmawiają z nim przez send, receive, until i close. Wynikiem jest jeden rekord map. |
| `send` | `text \| list<text>` | none | Z coproc: wiersze zapisywane na standardowe wejście programu; znak końca wiersza jest dodawany. |
| `receive` | `int` | none | Z coproc: liczba wierszy czytanych ze standardowego wyjścia programu, do timeout. |
| `until` | `regex` | none | Z coproc: czyta wiersze do pierwszego pasującego, razem z nim, do timeout. |
| `close` | `bool` | `false` | Z coproc: zamyka wejście, czyta resztę i czeka na zakończenie programu. |
| `stdout` | `path` | none | Plik, który otrzymuje standardowe wyjście; wyjście nie jest zwracane w wyniku. |
| `stderr` | `path \| enum(stdout)` | none | Plik, który otrzymuje standardowy błąd; stdout kieruje go tam, dokąd idzie standardowe wyjście. |
| `mode` | `enum(create\|overwrite\|append)` | `overwrite` | Sposób otwarcia plików stdout, stderr i tee: create kończy się błędem, gdy plik istnieje, overwrite go zastępuje, append dopisuje na jego końcu. |
| `tee` | `list<path>` | none | Pliki, które otrzymują kopię standardowego wyjścia, gdy płynie ono dalej. |
| `retry` | `int` | `0` | Liczba powtórzonych prób, od 0 do 3, po przejściowym niepowodzeniu; błędy kompilatora i nieudane testy nigdy nie są powtarzane, podobnie próba, która zmieniła pliki albo której zmiany nie są wykrywane (track_changes: none), chyba że polecenie jest idempotentne; notatka exit_nonzero podaje wtedy powód i liczbę prób, które nie zostały wykonane. |
| `retry_on` | `enum(transient\|codes)` | `transient` | Powtarzane niepowodzenie: wyjście ze znaną przyczyną przejściową albo kody zakończenia z retry_codes. |
| `retry_codes` | `list<int>` | none | Kody zakończenia powtarzane z retry_on: codes. |
| `retry_delay` | `duration` | `2s` | Przerwa przed pierwszą powtórzoną próbą; podwajana przy każdej kolejnej, najwyżej 30s. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| default | `none`, `any` | `exec`, `job`, `map` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `run` |
| Skutek | `process` |
| Odwracalność | `reversible_if_preserved` |
| Implementacja | `user_program` |
| Warunki odwracalności | Zmiany plików objętych watch są odwracalne, gdy ich poprzednia zawartość została zachowana; skutki poza systemem plików są nieodwracalne. |

Zmiany plików objętych `watch` są zapisywane w koszu i są odwracalne, gdy ich poprzednia zawartość została zachowana; skutki poza systemem plików są nieodwracalne. Uruchomienie, które nie zmienia żadnego pliku, nie tworzy wpisu kosza.

Wiersz poleceń pasujący do wbudowanej tabeli programów ze skutkami poza komputerem (na przykład `git push` lub `kubectl apply`, także za opakowaniami takimi jak `sudo` lub `env`) albo do wzorca z `run.irreversible_patterns` wyświetla dopasowane reguły w `exec.external_effect`, a raport oznacza wywołanie jako `irreversible: external_effect`.

Zatwierdzenie. Wiersz poleceń ze skutkiem zewnętrznym lub nieodwracalnym startuje bez zatwierdzenia; raport oznacza go jako nieodwracalny. Przy włączonej regule stref ryzyka (`scope.zones`, domyślnie `true`) `run` wymaga zatwierdzenia przed uruchomieniem programu tylko wtedy, gdy program działa z podniesionymi uprawnieniami (`privilege: elevated`, `as_user` albo podniesione uruchomienie przy `privilege: auto`). Bez zatwierdzenia program się nie uruchamia: operacja kończy się stanem `planned` i błędem `E_APPROVAL_REQUIRED`, którego `fix` powtarza ten sam program, a `details.approve` wskazuje zatwierdzenie. Zatwierdzeniem jest opcja wywołania `approve: true` albo zmienna `NURT_APPROVE` ustawiona na `1`, `true` lub `yes` w środowisku konsoli. Pliki zmieniane przez program nie są znane przed jego uruchomieniem, więc progi `scope.approve_targets` i `scope.approve_bytes` nie wstrzymują `run`. Przy `scope.zones = false` `run` nigdy nie czeka na zatwierdzenie.

<a id="what-undo-restores-after-a-run"></a>

### Co `undo` przywraca po uruchomieniu programu

Oprócz treści plików, które program zmienił albo usunął, `undo` przywraca to,
co skan sprzed uruchomienia zapisał bez treści:

* dowiązanie symboliczne, które program usunął albo skierował na inny cel,
  powstaje ponownie z poprzednim celem (Linux, macOS);
* nazwa pliku, którą program usunął, gdy plik zachował inną nazwę w
  obserwowanych katalogach, staje się znowu nazwą tego samego pliku
  (dowiązaniem twardym), a nie niezależną kopią; gdy program usunął wszystkie
  nazwy pliku, zachowana treść wraca pod jedną nazwą, a pozostałe nazwy są do
  niej dowiązywane, więc pozostają jednym plikiem;
* bity uprawnień pliku albo katalogu, które program zmienił, a dla katalogu
  także właściciel, atrybuty rozszerzone i lista ACL (Linux, macOS);
* katalog, który program usunął, z bitami uprawnień i czasem, a w systemach
  Linux i macOS także z właścicielem, atrybutami rozszerzonymi i listą ACL. Gdy
  części z nich nie zapisano albo nie można jej ustawić, `irreversible`
  cofnięcia podaje katalog i to, czego mu brakuje.

Zmiana, której poprzedni stan nie został zachowany, pozostaje w polu
`irreversible` uruchomienia. `undo` takiego uruchomienia przywraca resztę i
wymienia te ścieżki w uwadze `rollback_partial`, więc jego `OK` ich nie
obejmuje.

<a id="paths-outside-the-watched-directories"></a>

### Ścieżki poza obserwowanymi katalogami

Uruchomienie obserwuje swój katalog roboczy albo katalogi z `watch`. Zmiana, którą program wykonuje gdzie indziej, nie jest wykrywana ani zapisywana, więc `undo` nie może jej cofnąć; każde śledzone uruchomienie stwierdza to w uwadze `detection_scope`, a podgląd w polu `outside_watch`. Aby uruchomienie pozostało odwracalne tam, gdzie to możliwe, ścieżki wskazane w wierszu poleceń (`rm /var/tmp/a/old.log`, `sed -i s/a/b/ /srv/app/app.conf`, `dd of=/var/tmp/a/out`, słowa skryptu `sh -c`) są dodawane do obserwowanego zakresu, gdy leżą poza nim: ich poprzednia zawartość jest zachowywana przed uruchomieniem programu, a zmiany są zapisywane po jego zakończeniu. Podgląd wymienia je w `watch`. Ścieżka będąca katalogiem systemowym, katalogiem głównym albo drzewem o ponad 2000 wpisów nie jest dodawana. Program, który usuwa lub nadpisuje taką ścieżkę (`rm`, `rmdir`, `unlink`, `mv`, `shred`, `truncate`, `dd`, `sed`, `tee`), jest zapowiadany w planie jako `irreversible: previous_content_not_kept` i startuje bez zatwierdzenia, jak opisano wyżej.

Urządzenie, potok, gniazdo oraz ścieżka poniżej `/proc` lub `/sys` w ogóle nie należą do zakresu: `curl -o /dev/null` nie wskazuje pliku, którego zawartość można by zachować, więc `/dev/null` nie jest obserwowane ani zgłaszane jako pominięte. W systemie Windows słowo zaczynające się od ukośnika jest przełącznikiem programu (`ipconfig /all`, `cmd /c`, `dir /b`) i nie wskazuje ścieżki, chyba że nazywa wpis na dysku katalogu `cwd`.

Ścieżki, którą program oblicza sam, na przykład wewnątrz pliku skryptu, nie można znać z wyprzedzeniem: tylko uwaga `detection_scope` informuje, że zmiany w takim miejscu nie są zapisywane. Zapisanie każdej zmiany w systemie plików wymagałoby śledzenia każdego wywołania systemowego programu (`ptrace`, powiadomienia `seccomp`), które zatrzymuje program przy każdym wywołaniu; Nurt tego nie robi. Zapisywane są miejsca z `watch`, ścieżki wskazane w wierszu poleceń i pliki, które program zapisuje przez deskryptor. Wewnątrz `watch` wywołanie ustala, który proces zapisał plik, gdy ma do tego uprawnienia (fanotify w systemie Linux, śledzenie zdarzeń w systemie Windows, `fs_usage` w systemie macOS), i pomija zmianę procesu spoza drzewa procesów programu.

<a id="examples"></a>

## Przykłady

Uruchomienie testów projektu i wyświetlenie tylko wierszy błędów:

```nurt example
run ["cargo", "test"] cwd: "/home/user/app" show: errors head: 5 tail: 10
```

Uruchomienie kompilacji w tle z etykietą:

```nurt example
run ["npm", "run", "build"] cwd: "/home/user/app" background: true label: "build"
```

Otwarcie edytora na terminalu użytkownika w sesji (`terminal` jest domyślne dla `vim`, więc można je pominąć):

```nurt example
run ["vim", "notes.txt"] cwd: "/home/user/app" terminal: true
```

Uruchomienie instalatora, który zadaje pytanie, poza terminalem, wraz z odpowiedzią:

```nurt example
run ["./install.sh"] cwd: "/home/user/app" terminal: true answers: [{prompt: /Continue\?/, text: "y"}]
```

Sformatowanie plików Go znalezionych w projekcie, po 20 plików na proces, dwa procesy naraz:

```nurt example
find "/home/user/app" glob: "**/*.go" |> run ["gofmt", "-w"] batch: 20 parallel: 2 cwd: "/home/user/app"
```

Przekazanie tekstu na standardowe wejście, z własnym środowiskiem:

```nurt example
run ["sort"] cwd: "/home/user" stdin: "b\na\n" inherit_env: none env: {"LC_ALL": "C", "PATH": "/usr/bin:/bin"}
```

Pobranie zależności z powtórzeniem uruchomienia do dwóch razy, gdy sieć na chwilę zawiedzie:

```nurt example
run ["cargo", "fetch"] cwd: "/home/user/app" retry: 2 retry_delay: 5s
```

Powtórzenie uruchomienia, które kończy się kodem 75, używanym przez program dla zajętego zasobu:

```nurt example
run ["./sync.sh"] cwd: "/home/user/app" retry: 3 retry_on: codes retry_codes: [75]
```

Połączenie standardowego wyjścia błędów ze standardowym wyjściem i zachowanie ostatnich 20 wierszy, jak robi to wiersz powłoki `cargo test 2>&1 | tail -20`:

```nurt example
run ["cargo", "test"] cwd: "/home/user/app" merge_stderr: true tail: 20
```

Zliczenie plików archiwum bez pliku między programami; wynik wymienia status obu programów:

```nurt example
run ["gzip", "-dc", "/home/user/backup/app.tar.gz"] cwd: "/home/user" |> run ["tar", "-t"] input: stdin |> select pipe_status
```

Ten sam potok jako lista poleceń, z werdyktem ostatniego programu, który zawiódł:

```nurt example
run [["cat", "/home/user/app/app.log"], ["grep", "ERROR"], ["wc", "-l"]] cwd: "/home/user" pipefail: true
```

Zapis wyjścia i błędu kompilacji do plików, z dopisywaniem do kosza:

```nurt example
run ["make"] cwd: "/home/user/app" stdout: "/home/user/app/build.log" stderr: "/home/user/app/build.err" mode: append
```

Przekierowanie błędu tam, dokąd idzie wyjście, z zachowaniem kopii wyjścia:

```nurt example
run ["make"] cwd: "/home/user/app" stderr: stdout tee: ["/home/user/app/copy.log"]
```

Porównanie posortowanej zawartości dwóch plików, tak jak `diff <(sort x.txt) <(sort y.txt)`:

```nurt example
run ["diff", "<a>", "<b>"] cwd: "/home/user/app" as_file: {a: ["sort", "x.txt"], b: ["sort", "y.txt"]}
```

Odczyt wierszy wyjścia programu jako rekordów:

```nurt example
run ["git", "rev-parse", "HEAD"] cwd: "/home/user/app" |> lines |> first 1
```

Zakończenie niepowodzeniem, gdy program kończy się kodem innym niż zero:

```nurt example
run ["go", "build", "./..."] cwd: "/home/user/app" |> assert exit_code: 0
```

Odpowiedź, która pomija wiersze, zawiera `more: next` w pierwszym wierszu oraz pole `continuation`; polecenie `next` zwraca kolejną część bez ponownego uruchamiania polecenia.

```text
ERROR run · exit_code 1 · 41.2s · more: next
  stdout last 5 of 3000 lines (full: /home/user/.local/state/nurt/spool/j3-stdout.txt)
    ./internal/server/handler.go:88:2: undefined: Serve
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_PROGRAM_NOT_FOUND` | Programu nie ma w `PATH` lub wskazany plik nie istnieje; `candidates` wyświetla do pięciu podobnych nazw ze ścieżki wyszukiwania. | Zaakceptuj kandydata, podaj pełną ścieżkę lub dodaj katalog do `PATH` w `env`. |
| `E_SPAWN` | Nie udało się uruchomić programu: katalog roboczy nie istnieje lub nie jest katalogiem, plik jest katalogiem lub nie ma uprawnienia do wykonania albo format jest nieznany. | Podaj istniejący `cwd`; nadaj uprawnienie do wykonania lub uruchom plik przez jego interpreter. |
| `E_ARG` | Argumentu lub zmiennej nie można przekazać bez zmiany ich znaczenia: znak NUL, przerwanie wiersza w argumencie pliku wsadowego, `=` w nazwie zmiennej. | Użyj `fix`, które przekazuje tekst na standardowe wejście. |
| `E_MISSING_PARAM` | Nie podano ani `cwd`, ani `base`, a proces konsoli nie ma bieżącego katalogu. | Dodaj `cwd`. |
| `E_PATH_RELATIVE` | `cwd` jest względne, a `base` nie jest podane. | Podaj bezwzględne `cwd`. |
| `E_INVALID_VALUE` | `batch` lub `parallel` jest mniejsze niż 1 albo `batch` jest użyte z `command` obliczanym dla każdego rekordu. | Podaj liczbę 1 lub większą; usuń `batch`. |
| `E_INVALID_VALUE` | `retry` leży poza zakresem od 0 do 3, `retry_on` jest nieznane, `retry_on: codes` nie ma `retry_codes`, `retry_codes` podano z `retry_on: transient` albo `retry` użyto z rekordami wejściowymi. | Podaj `retry` od 0 do 3 oraz zgodne `retry_on` i `retry_codes`; usuń `retry` dla uruchomienia z rekordami wejściowymi. |
| `E_PROGRAM_NOT_FOUND` | Z `shell` nie jest zainstalowany żaden program powłoki; `fix` wskazuje zainstalowaną powłokę. | Wykonaj `fix`. |
| `E_INVALID_VALUE` | `shell` użyto z rekordami wejściowymi albo `command` nie jest jednym tekstem. | Usuń `shell` albo podaj jeden tekst. |
| `E_NOT_FOUND` | Plik `stdin` nie istnieje. | Podaj istniejący plik lub tekst. |
| `E_ARG` | Podano listę poleceń razem z `pipe`, późniejszy program łańcucha podaje parametr całego potoku (`show`, `stdout`, `tee`, …) albo taki, którego nie ma, albo `stdin` podano razem z `input: stdin`. | Zapisz potok w jednej postaci; parametry wyniku podaj w pierwszym `run`. |
| `E_TYPE` | `command` miesza teksty i listy albo rekord wejścia nie ma `text` ani `path` i ma więcej niż jedno pole. | Podaj listę tekstów dla jednego programu albo listę list dla potoku; wybierz pole do zapisu. |
| `E_INVALID_VALUE` | `wait`, `background`, `retry`, `batch`, `shell`, `parallel` lub `bail` podano dla potoku albo uruchomienia z przekierowaniem, albo `mode` jest nieznane. | Usuń parametr. |
| `E_EXISTS` | `mode: create`, a plik z `stdout`, `stderr` lub `tee` istnieje. | Użyj `mode: overwrite` albo `mode: append`. |
| `E_INTERACTIVE` | Znany program interaktywny uruchomiono tam, gdzie nie ma terminala do przekazania, albo program na przechwyconym terminalu zadał pytanie, do którego nie pasuje żaden wpis `answers`; szczegóły podają `prompt`. | Użyj postaci niewymagającej terminala albo wykonaj `fix`: `terminal: true` z wpisem `answers`. |
| `E_INVALID_VALUE` | `terminal: true` użyto z rekordami wejściowymi albo `prompt` w `answers` nie jest wyrażeniem regularnym. | Usuń `terminal` albo zapisz poprawne wyrażenie. |
| `E_TIMEOUT` | Program osiągnął `timeout` lub `idle_timeout`; szczegóły podają `reason`, `command`, `cwd`, `pid`, `elapsed`, `timed_out`, `stalled` i rozmiary wyjścia, bez zagnieżdżonego rekordu. | Podnieś limit lub uruchom program z `background: true`. |
| `E_LIMIT` | Program przekroczył `max_cpu` lub `max_memory`. | Podnieś limit. |
| `E_APPROVAL_REQUIRED` | Program działa z podniesionymi uprawnieniami, a wywołanie nie jest zatwierdzone; program nie został uruchomiony. | Powtórz wywołanie z `approve: true`. |
| `E_CANCELLED` | Wywołanie zostało anulowane w trakcie działania programu. | Uruchom wywołanie ponownie. |

<a id="related"></a>

## Powiązane

`jobs`, `stop`, `retry`, `suspend`, `resume`, `assert`, `verify`, `undo`, `test.run`, `analyze.check`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
