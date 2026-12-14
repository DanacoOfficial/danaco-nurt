<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/supervisor.md -->
<!-- Responsibility:   Documents Job supervisor protocol. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-07 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Protokół nadzorcy zadań {#job-supervisor-protocol}

Uruchomienie, które trwa w tle po zakończeniu wiersza poleceń, jest nadzorowane
przez proces, który przeżywa wiersz poleceń. Wiersz poleceń i nadzorca wymieniają
pliki w katalogu stanu; nie ma gniazda ani innego kanału. Implementacja w Rust
znajduje się w `crates/nurt-proc/src/jobs`. Wersja protokołu to `1` (`PROTOCOL`
w `crates/nurt-proc/src/jobs/table.rs`); każdy plik komunikatu zawiera ją w polu `protocol`, a plik
innej wersji jest odrzucany.

## 1. Pliki `<state>/jobs` {#1-files-of-statejobs}

| Plik | Zawartość |
|---|---|
| `sequence`, `sequence.lock` | numer ostatniego zadania; identyfikatory `j<number>` nigdy nie są używane ponownie |
| `<id>.json` | plik zadania: rekord publiczny, żądanie bez środowiska, wynik |
| `<id>.input.json` | środowisko i standardowe wejście; do odczytu wyłącznie dla konta silnika |
| `<id>.lock` | blokowany przez proces nadzorujący zadanie; zadanie zapisane jako działające, którego blokada jest wolna, utraciło nadzorcę |
| `<id>.control/` | żądania sterujące kierowane do procesu nadzorującego i odpowiedzi na nie |
| `host.lock` | blokowany przez odłączonego nadzorcę |
| `inbox/` | żądania uruchomienia, odpowiedzi na nie i powiadomienia o anulowaniu |

Pliki są zastępowane atomowo przez zmianę nazwy kompletnego pliku tymczasowego,
dzięki czemu czytelnik nigdy nie widzi pliku częściowego i nie zakłada blokady.

## 2. Początek uruchomienia {#2-start-of-a-run}

1. Klient zapisuje `inbox/<name>.request.json`, gdzie `<name>` to
   `<process id>-<counter>`; żądania są obsługiwane w kolejności liczników.
   Plik zawiera `protocol`, `command_name`, powiązany `program`, `request`
   (uruchomienie wraz ze środowiskiem i standardowym wejściem) oraz `wait`, czas,
   przez jaki uruchomienie może trwać, zanim zostanie przeniesione do tła.
2. Gdy `host.lock` jest wolny, klient uruchamia nadzorcę poleceniem
   zarejestrowanym przez aplikację hosta i uruchamia go ponownie, jeśli blokada
   jest nadal wolna po 3 s. Uruchomiony nadzorca próbuje założyć blokadę do
   10 razy w odstępach 10 ms, aby chwila, w której klient sprawdza blokadę, nie
   spowodowała jego rezygnacji.
3. Nadzorca przejmuje żądanie, usuwając jego plik. Kto usunie plik, ten jest
   właścicielem żądania: klient, który usunie go jako pierwszy, wycofał żądanie,
   a nadzorca go nie uruchamia.
4. Nadzorca wykonuje przygotowanie uruchomienia (transakcja kosza, wykrywanie
   zmian, bufor), uruchamia program, zapisuje proces w pliku zadania i zapisuje
   `inbox/<name>.reply.json`: `started` z identyfikatorem zadania albo `failed`
   z błędem. Klient czeka na odpowiedź do 30 s, usuwa ją i śledzi zadanie.

## 3. Anulowanie {#3-cancellation}

Anulowanie jest stanem wywołania, a nie zdarzeniem, które można pominąć. Jest
dostarczane na trzy sposoby, zależnie od tego, jak daleko uruchomienie
zaawansowało:

| Moment | Jak anulowanie dociera do uruchomienia |
|---|---|
| Nadzorca nie przejął żądania | klient usuwa plik żądania; wywołanie kończy się błędem `E_CANCELLED` i nic nie zostało uruchomione |
| Nadzorca przejął żądanie, a program się nie uruchomił | klient zapisuje `inbox/<name>.cancel.json` (`{"protocol": 1}`); nadzorca nadaje każdemu uruchomieniu własny token anulowania i anuluje go, gdy plik się pojawi; przygotowanie kończy się przy najbliższej kontroli, nadzorca sprawdza token ponownie bezpośrednio przed uruchomieniem programu, a żądanie otrzymuje odpowiedź `failed` (`E_CANCELLED`); wpis kosza jest wycofywany z przyczyną `cancelled` i żadne zadanie nie jest zapisywane |
| Program się uruchomił | klient zapisuje żądanie sterujące `cancel` do `<id>.control/`; nadzorca sprawdza anulowanie ponownie zaraz po zapisaniu procesu i, gdy jest ustawione, od razu kończy całe drzewo procesów |

Drzewo procesów jest kończone jako grupa: `kill(-pgid)` w systemach Unix, obiekt
zadania (job object) w systemie Windows, tymi samymi wywołaniami co przy limicie
czasu. Wynik uruchomionego programu, który został anulowany, ma `killed_by: cancel`.

Anulowanie zadania, które się zakończyło, lub dwukrotne anulowanie zadania nie
jest błędem: odpowiedzią jest rekord zadania w jego bieżącym stanie. Klient
usuwa swoje powiadomienie o anulowaniu po odczytaniu odpowiedzi; nadzorca usuwa
każde powiadomienie o anulowaniu znalezione przy swoim uruchomieniu.

## 4. Żądania sterujące {#4-control-requests}

Zgłaszający zapisuje `<id>.control/<name>.request.json` z działaniem `stop`
(z `signal` i `grace`), `signal` (z `signal`, numerem sygnału systemu
nadzorcy; zadanie trwa dalej), `set_priority` (z `priority` i `io_priority`,
obydwoma opcjonalnymi), `disown`, `suspend`, `resume` lub `cancel`. Wątek zadania procesu
nadzorującego odczytuje katalog przy każdym odpytaniu (co 50 ms), usuwa plik
żądania, wykonuje działanie i zapisuje `<name>.reply.json` z `done` (rekord
zadania) lub `failed` (błąd). `cancel` nie wymaga odpowiedzi. Zgłaszający, który
nie może już usunąć swojego żądania, czeka na odpowiedź, którą proces nadzorujący
zapisuje po końcowym stanie zatrzymanego zadania; czas oczekiwania to czas
`grace` plus 60 s dla `stop` i 10 s dla pozostałych działań.

## 5. Zgodność {#5-compatibility}

Powiadomienie o anulowaniu jest dodatkowym plikiem; wersja protokołu pozostaje `1`.

| Klient | Nadzorca | Zachowanie |
|---|---|---|
| starszy | nowszy | klient nigdy nie zapisuje działań `signal`, `set_priority` i `disown` ani powiadomienia o anulowaniu; anulowanie po przejęciu żądania przez nadzorcę dociera do programu jak dotychczas, przez żądanie sterujące po uruchomieniu programu, a nadzorca od razu kończy drzewo, gdy znajdzie żądanie po zapisaniu procesu |
| nowszy | starszy | starszy nadzorca ignoruje pliki `*.cancel.json` (odczytuje tylko `*.request.json`); klient usuwa powiadomienie po odpowiedzi, a anulowanie dociera do programu przez żądanie sterujące |

## 6. Wiersz poleceń jako klient {#6-the-command-line-as-a-client}

Plik wykonywalny `nurt` rejestruje `Supervision::Detached` z poleceniem
`<current executable> job-host`, czyli ukrytym podpoleceniem, które buduje swój
silnik ze środowiska i konfiguracji wywołującego, tak aby używało tego samego
katalogu stanu, i działa przez `run_supervisor`. Proces startuje we własnej
sesji (`setsid` w systemach Unix; `DETACHED_PROCESS`,
`CREATE_NEW_PROCESS_GROUP` i `CREATE_NO_WINDOW` w systemie Windows) z zamkniętym
standardowym wejściem, wyjściem i wyjściem błędów. `nurt serve` i `nurt mcp`
trwają dłużej niż ich polecenia i nie rejestrują nadzorcy: uruchomienia nadzorują
wątki procesu. Przy `run.supervisor = none` wiersz poleceń czeka na zakończenie
każdego uruchomienia.

## 7. Uruchomienia na terminalu {#7-runs-on-a-terminal}

Uruchomienie, które dostaje terminal użytkownika (`terminal: true` albo znany
program interaktywny w sesji interaktywnej), nigdy nie trafia do odłączonego
nadzorcy: terminal należy do procesu, który go trzyma, więc uruchomienie nadzoruje
wątek tego procesu i jest czekane do końca, bez `wait` i bez `idle_timeout`.
Uruchomienie na przechwyconym terminalu (`terminal: true` poza terminalem) nie ma
takiego powiązania i podlega sekcjom 2–4. Plik żądania uruchomienia zawiera
`terminal` (`none`, `capture` lub `attach`) oraz `answers`; plik bez nich jest
czytany jako uruchomienie bez terminala.

Proces, który trzyma terminal, prowadzi tabelę programów na nim, osobną od tabeli
zadań: każdy program ma numer, najniższy wolny, i stan `running`, `stopped` lub
`done`. Program zatrzymuje się, gdy dyscyplina linii jego pseudoterminala dostarcza
mu `SIGTSTP` (klawisz Ctrl-Z) albo gdy zatrzyma go `SIGSTOP`; w systemie Windows,
który nie ma takiego sygnału, pompa terminala wstrzymuje procesy obiektu zadania
po klawiszu Ctrl-Z, gdy sesja ma kontrolę zadań. Zatrzymanie zwraca terminal sesji,
która cofa tryby ekranu ustawione przez program (ekran alternatywny, kursor,
raporty myszy i wklejania) i zapisuje koniec wiersza. Wywołanie, które uruchomiło
program, kończy się rekordem zadania w stanie `suspended`; uruchomienie trwa dalej
pod nadzorem tego samego wątku. `fg` oddaje terminal (ponownie ustawia tryby
ekranu, przekazuje rozmiar okna i wysyła `SIGCONT`), `bg` wysyła `SIGCONT` i
zostawia terminal sesji, a wyjście programu jest zapisywane w buforze; `kill`
wysyła `SIGTERM`. Bez kontroli zadań (wiersz poleceń, który uruchamia jeden
program) zatrzymanie jest natychmiast odwoływane przez `SIGCONT`.

## 8. Przeżycie sesji: `nohup` i `disown` {#8-surviving-the-session-nohup-and-disown}

Uruchomienie, które trwa w tle, jest nadzorowane przez odłączonego nadzorcę
(punkt 6). Nie ma terminala sterującego i nie dociera do niego sygnał rozłączenia,
i nie kończy się ani z wierszem poleceń, ani z sesją, która je uruchomiła, więc
uruchomienie z `background: true` jest odpowiednikiem `nohup CMD &`. Sam program
działa we własnej sesji i grupie procesów (`setsid`, punkt 3).

Sesją zadania jest pole `session` jego pliku zadania, a `jobs` wypisuje zadania
własnej sesji. Działanie `disown` ustawia sesję zadania na `*`, której
`SessionId::new` odmawia dla każdego wywołania, więc każda sesja wypisuje
zadanie i nim steruje. Zmianę zapisuje proces nadzorujący, ponieważ
uruchomione zadanie trzyma swój plik w pamięci, a zgłaszający nigdy go nie
zapisuje; plik zakończonego zadania zapisuje zgłaszający. Zadanie nadzorowane
przez wątki `nurt serve` lub `nurt mcp` trwa tak długo, jak ten proces.

Działanie `signal` wysyła sygnał do grupy procesów (`kill(-pgid)`) w systemach
Unix. W systemie Windows zdarzenie konsoli trafia do grupy procesów procesu
głównego, `TerminateProcess` i zakończenie obiektu zadania kończą drzewo, a
wstrzymanie i wznowienie wątków to działania `suspend` i `resume`. Działanie
`set_priority` wywołuje `setpriority(PRIO_PGRP)` i `ioprio_set` dla grupy albo
`SetPriorityClass` dla każdego procesu obiektu zadania.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
