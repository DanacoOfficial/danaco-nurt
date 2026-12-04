<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/cmd.md -->
<!-- Responsibility:   Documents Batch interpreter (cmd). -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.7, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Interpreter wsadowy (cmd) {#cmd}

Ta specyfikacja określa zachowanie interpretera wsadowego Nurt: programu, który
wykonuje pliki `.bat` i `.cmd` oraz wiersze poleceń w postaci `cmd /C`,
`cmd /K` i `cmd /R`. Zachowaniem wzorcowym jest zachowanie `cmd.exe` systemu
Windows 11. Specyfikację implementuje skrzynka `nurt-cmd`. Korpus testowy
rozstrzygający o zgodności opisuje `tests/cmd/README.md`; nagrywanie jego
oczekiwanych wyników opisuje `tools/cmd-oracle/README.md`.

## 1. Zakres i konwencje {#1-scope-and-conventions}

1. Interpreter jest wybierany po nazwie pliku wykonywalnego (`cmd`, `cmd.exe`),
   przez podpolecenie `nurt cmd` albo przez zmienną `NURT_PERSONALITY=cmd`. Kodem
   wyjścia procesu jest wartość `ERRORLEVEL` na końcu wykonania, bez mapowania na
   kody wyjścia Nurt.
2. Poniższe reguły są normatywne. Stwierdzenie oznaczone **[oracle]** jest
   oczekiwanym zachowaniem `cmd.exe`, które potwierdza lub poprawia nagranie
   `tools/cmd-oracle`; do czasu zatwierdzenia nagrania stwierdzenie jest
   najlepiej znanym zachowaniem, a plik korpusu, który je obejmuje, ma
   `source = "hand-written"`.
3. Komunikaty interpretera są angielskie i nie zależą od ustawień regionalnych
   systemu. Komunikaty błędów trafiają na standardowe wyjście błędów z tekstem
   `cmd.exe` i ustawiają `ERRORLEVEL`.
4. Ścieżki są ścieżkami Windows: separatory `\`, litery dysków, `\\serwer\udział`
   i prefiks `\\?\`. Konwencja ścieżek Nurt (`/`) nie obowiązuje wewnątrz
   interpretera; `/` w argumencie polecenia jest znakiem opcji, jak w `cmd.exe`.
5. Kod i tekst Wine oraz ReactOS nie są źródłem. Zachowanie pochodzi z dokumentacji
   poleceń (`cmd /?`, `<polecenie> /?`) i z nagrań prawdziwego programu.
6. Nazwy poleceń, opcji i zmiennych nie rozróżniają wielkości liter, o ile reguła
   nie stanowi inaczej.

## 2. Wiersz poleceń {#2-command-line}

### 2.1 Opcje {#21-options}

Opcje nie rozróżniają wielkości liter. Prefiks `-` nie jest przyjmowany (`-c` nie
jest opcją). Opcje są czytane od lewej do `/C`, `/K` albo `/R`; reszta wiersza po
tej opcji jest tekstem polecenia i nie jest dzielona na opcje.

| Opcja | Typ | Wartość domyślna | Skutek |
|---|---|---|---|
| `/C tekst` | opcja i reszta wiersza | brak | wykonuje tekst i kończy; kodem wyjścia jest `ERRORLEVEL` |
| `/K tekst` | opcja i reszta wiersza | brak | wykonuje tekst i pozostaje w sesji interaktywnej |
| `/R tekst` | opcja i reszta wiersza | brak | synonim `/C` |
| `/S` | flaga | wyłączona | zmienia przetwarzanie cudzysłowów po `/C` albo `/K` (punkt 2.2) |
| `/Q` | flaga | wyłączona | start z `echo off` |
| `/D` | flaga | wyłączona | pomija wpisy `AutoRun` rejestru; Nurt nigdy nie wykonuje `AutoRun` |
| `/A` | flaga | włączona | wyjście poleceń wewnętrznych w stronie kodowej konsoli |
| `/U` | flaga | wyłączona | wyjście poleceń wewnętrznych do plików i potoków w UTF-16LE |
| `/T:fg` | kod koloru | brak | ustawia kolory konsoli jak polecenie `color` |
| `/E:ON`, `/E:OFF` | przełącznik | `ON` | rozszerzenia poleceń |
| `/F:ON`, `/F:OFF` | przełącznik | `OFF` | uzupełnianie nazw plików w sesji interaktywnej |
| `/V:ON`, `/V:OFF` | przełącznik | `OFF` | rozwijanie opóźnione |
| `/X`, `/Y` | flaga | brak | synonimy `/E:ON` i `/E:OFF` |
| `/?` | flaga | brak | wypisuje tekst pomocy `cmd /?` i kończy z kodem wyjścia 0 |

Bez `/C`, `/K` i `/R` interpreter uruchamia sesję interaktywną. Nieznana opcja
przed tekstem polecenia jest ignorowana, jak w `cmd.exe`. Przełączniki `/E`, `/F`
i `/V` mają postacie `/E:ON`, `/E:OFF` (brak wartości oznacza `ON`) i działają
w całym wykonaniu, dopóki `setlocal` nie zmieni ich dla zakresu.

### 2.2 Przetwarzanie cudzysłowów po /C i /K {#22-quote-processing-after-c-and-k}

Niech `tekst` oznacza tekst polecenia po `/C` albo `/K`, a `s` obecność flagi
`/S`. Interpreter usuwa cudzysłowy z `tekst` w następujący sposób.

1. Jeżeli `s` nie występuje i spełnione są wszystkie warunki, `tekst` pozostaje
   bez zmian: (a) `tekst` zawiera dokładnie dwa znaki `"`; (b) między nimi nie ma
   żadnego ze znaków `& < > ( ) @ ^ |`; (c) tekst między nimi zawiera znak
   odstępu; (d) tekst między nimi jest nazwą istniejącego pliku wykonywalnego.
2. W przeciwnym razie, jeżeli pierwszym znakiem `tekst` jest `"`, ten pierwszy
   znak jest usuwany i ostatni `"` w `tekst` jest usuwany; tekst po ostatnim
   cudzysłowie jest zachowany. Jeżeli pierwszy znak nie jest `"`, `tekst`
   pozostaje bez zmian.
3. Z `s` obowiązuje wyłącznie reguła 2, niezależnie od tego, czy warunki reguły 1
   są spełnione.

Warunek (d) ocenia funkcja stosująca reguły, na podstawie systemu plików: nazwa
ze ścieżką jest szukana tak, jak zapisano, nazwa bez ścieżki w katalogu bieżącym,
a następnie w katalogach z `PATH`, z rozszerzeniami z `PATHEXT` (punkt 7). Odstęp
na początku `tekst` jest częścią `tekst` **[oracle]**. Tabela
`tests/cmd/cases/strip_quotes.toml` zawiera przypadki tej reguły; przypadek
wymienia pliki istniejące w katalogu roboczym oceny.

### 2.3 Wywołanie przez inne programy {#23-invocation-by-other-programs}

Następujące wywołania muszą działać bez zmiany programu wywołującego:

| Wywołujący | Wiersz poleceń |
|---|---|
| Rust `std::process::Command` dla pliku wsadowego | `cmd.exe /e:ON /v:OFF /d /c "plik.bat" argumenty` |
| Node.js `child_process.exec` i skrypty npm | `%COMSPEC% /d /s /c "polecenie"` |
| Python `subprocess` z `shell=True` | `%COMSPEC% /c "polecenie"` |
| Visual Studio Developer Command Prompt | `%comspec% /k "...\VsDevCmd.bat" argumenty` |
| zadanie MSBuild `Exec` | tymczasowy plik `.cmd` uruchamiany przez interpreter |
| CMake, make, Gradle, Maven, Java `Runtime.exec` | `cmd /c polecenie` i `cmd.exe /c polecenie` |

Argumenty docierają do interpretera jako surowy wiersz poleceń procesu, a nie
jako rozebrany wektor argumentów, aby reguły z punktu 2.2 widziały cudzysłowy
tak, jak zapisał je wywołujący.

## 3. Przetwarzanie wiersza {#3-processing-of-a-line}

### 3.1 Fazy {#31-phases}

Wiersz jest przetwarzany w poniższych fazach. Numery identyfikują fazy w
strukturze skrzynki; punkt 3.9 podaje obserwowalną kolejność faz 3 i 4.

| Faza | Zadanie |
|---|---|
| 0 | wczytanie wiersza logicznego, łączenie wierszy kontynuowanych i bloków |
| 1 | rozwijanie procentowe |
| 2 | analiza znaków specjalnych i cudzysłowów, rozpoznanie instrukcji |
| 3 | rozwijanie opóźnione |
| 4 | podstawienie zmiennej pętli `for` |
| 5 | wyświetlenie wiersza przy włączonym echo |
| 6 | otwarcie przekierowań i potoków |
| 7 | wykonanie polecenia wewnętrznego, pliku wsadowego albo programu zewnętrznego |

### 3.2 Faza 0: wczytanie {#32-phase-0-reading}

1. Bajty pliku są dekodowane aktywną stroną kodową (punkt 8). Wiersze kończą się
   LF albo CRLF. Wiersz kończący się w środku bloku należy do wiersza logicznego
   bloku.
2. Znak `^` jako ostatni znak wiersza (przed końcem wiersza) dołącza następny
   wiersz do bieżącego; `^` i koniec wiersza są usuwane, a pierwszy znak
   następnego wiersza jest brany dosłownie.
3. Wiersz logiczny, który otwiera blok `(`, trwa do pasującego `)`. Interpreter
   czyta i rozwija procentowo każdy wiersz fizyczny bloku, zanim wykona pierwsze
   polecenie bloku.
4. Wiersz zaczynający się od `:` (po opcjonalnych odstępach) jest etykietą. Nazwą
   etykiety jest tekst do pierwszego odstępu, `=`, `,` lub `;`; etykiety nie
   rozróżniają wielkości liter. Wiersz zaczynający się od `::` jest komentarzem.
   Etykieta występująca dwukrotnie wskazuje pierwsze wystąpienie.
5. Indeks etykiet powstaje przed wykonaniem pierwszego polecenia, lecz `goto`,
   które szuka etykiety w pliku niemożliwym do ponownego odczytu, kończy się tak,
   jak w `cmd.exe`.
6. Wiersz dłuższy niż 8191 znaków po fazie 1 jest odrzucany (punkt 9).

### 3.3 Faza 1: rozwijanie procentowe {#33-phase-1-percent-expansion}

Reguły dotyczą tekstu jednego wiersza fizycznego, od lewej do prawej, w plikach
wsadowych. Sesja interaktywna różni się tylko tam, gdzie zaznaczono.

| Postać | Wynik |
|---|---|
| `%%` | jeden znak `%` (w sesji interaktywnej `%%` pozostaje bez zmian) |
| `%0` do `%9` | argument o tym indeksie; pusty, gdy brak; `%0` to nazwa użyta do uruchomienia pliku |
| `%*` | wszystkie argumenty od pierwszego, tak jak zapisano; `shift` go nie zmienia |
| `%~modyfikatory` z `0`-`9` lub zmienną pętli | modyfikatory ścieżek z punktu 4.4 |
| `%nazwa%` | wartość zmiennej; brakująca zmienna daje pusty tekst w pliku wsadowym, a w sesji interaktywnej pozostaje bez zmian |
| `%nazwa:stare=nowe%` | wartość z każdym wystąpieniem `stare` zastąpionym przez `nowe` (bez rozróżniania wielkości liter); puste `nowe` usuwa `stare` |
| `%nazwa:*stare=nowe%` | tekst do pierwszego `stare` włącznie jest zastąpiony przez `nowe` |
| `%nazwa:~n,m%` | podciąg zaczynający się w `n` o długości `m`; ujemne `n` liczy od końca; ujemne `m` pomija tyle znaków z końca; `%nazwa:~n%` sięga do końca |

Dalsze reguły:

1. Cyfra po `%` jest zawsze odwołaniem do argumentu; `%1abc` to pierwszy argument
   z doklejonym `abc`.
2. Pojedynczy `%`, który nie tworzy poprawnego odwołania, jest usuwany w pliku
   wsadowym **[oracle]**.
3. Rozwijanie nie zależy od cudzysłowów ani od `^`; dotyczy także tekstu `rem`
   i etykiet.
4. Nazwa zmiennej kończy się na następnym `%`; znaki między dwoma `%` są nazwą,
   z opcjonalną postacią z `:` po niej. Nazwa, która nie oznacza zmiennej ani
   poprawnej postaci, daje pusty tekst.
5. Wynik jednego rozwinięcia nie jest ponownie przeglądany w tej fazie.
6. Modyfikatory `%~` na `%0` używają nazwy pliku wsadowego, którą `call :etykieta`
   zachowuje dla ramki z etykietą.

### 3.4 Faza 2: znaki specjalne i instrukcje {#34-phase-2-special-characters-and-statements}

1. Poza cudzysłowami znaki `& | < > ( ) ^` są specjalne; wewnątrz pary `"` są
   dosłowne. Znak `"` przełącza stan cudzysłowu; niesparowany `"` rozciąga stan
   cudzysłowu do końca wiersza.
2. Znak `^` poza cudzysłowami czyni następny znak dosłownym. `^` jako ostatni znak
   wiersza jest obsługiwany w fazie 0. Wewnątrz cudzysłowów `^` jest dosłowny.
3. Ogranicznikami między nazwą polecenia a argumentami są spacja, tabulator, `,`,
   `;` i `=`.
4. Słowa kluczowe `if`, `for` i `rem` są rozpoznawane tylko na początku polecenia:
   na początku wiersza, po `&`, `&&`, `||`, `|`, po `(` oraz po `@`, który
   rozpoczyna polecenie. Nazwa polecenia z początkowym `@` wyłącza wyświetlenie
   tego polecenia (faza 5).
5. Operatory i ich siła wiązania, od najsilniejszej: przekierowania jednego
   polecenia, `|`, następnie `&&` i `||` o równej sile, od lewej do prawej,
   następnie `&` **[oracle]**. `a & b && c` to `a & (b && c)`.
6. `&&` wykonuje prawą stronę, gdy lewa kończy się z `ERRORLEVEL` 0; `||` gdy
   kończy się wartością niezerową.
7. Tekst po `rem` do końca wiersza logicznego jest komentarzem: operatory `& | < >`
   w nim nie są analizowane **[oracle]**.
8. Blok `( ... )` zawiera polecenia rozdzielone końcami wierszy albo `&`; znak `)`
   zamyka blok tylko tam, gdzie polecenie może się zacząć lub po poleceniu
   (bez cudzysłowu i bez ucieczki).
9. Wiersz logiczny, którego nie można przeanalizować, daje komunikat `The syntax
   of the command is incorrect.` i `ERRORLEVEL` 255 **[oracle]**.

### 3.5 Faza 3: rozwijanie opóźnione {#35-phase-3-delayed-expansion}

Rozwijanie opóźnione jest włączone po `setlocal EnableDelayedExpansion` albo
`cmd /V:ON` i domyślnie wyłączone.

1. `!nazwa!`, `!nazwa:stare=nowe!` i `!nazwa:~n,m!` są rozwijane tymi samymi
   regułami co w fazie 1, lecz w chwili wykonania polecenia, więc widzą
   przypisania dokonane wcześniej w tym samym bloku lub wierszu logicznym.
2. `^!` daje dosłowny `!`; daszek jest usuwany w tym samym kroku. W tekście w
   cudzysłowie `^` jest dosłowny, a `!` nadal jest specjalny.
3. Znak `!` bez zamykającego `!` w wierszu jest usuwany. Nieznana zmienna daje
   pusty tekst.
4. Rozwijanie opóźnione jest stosowane do tekstu polecenia po podziale wiersza w
   fazie 2, więc znaki pochodzące z wartości zmiennej nie są specjalne dla fazy 2.
5. Przy wyłączonym rozwijaniu opóźnionym `!` jest zwykłym znakiem.

### 3.6 Faza 4: zmienna pętli for {#36-phase-4-variable-of-a-for-loop}

W treści `for` odwołania `%%v` i `%%~modyfikatoryv` (w pliku; `%v` w sesji
interaktywnej) są zastępowane bieżącą wartością zmiennej pętli. Nazwa zmiennej
jest jednym znakiem i rozróżnia wielkość liter. Odwołanie poza pętlą o tej nazwie
pozostaje takie, jak zapisano po usunięciu jednego `%` w fazie 1.

### 3.7 Faza 5: wyświetlenie {#37-phase-5-display}

Przy włączonym echo interpreter przed każdym poleceniem niezaczynającym się od
`@` wypisuje znak zachęty, tekst polecenia i koniec wiersza. W bloku każde
polecenie jest wyświetlane w chwili wykonania, a nie wczytania bloku. Wyświetlany
tekst to tekst po fazach 1 i 4, przed rozwinięciem opóźnionym **[oracle]**. Znakiem
zachęty jest rozwinięcie zmiennej `PROMPT` (domyślnie `$P$G`), na przykład
`C:\work>`.

### 3.8 Fazy 6 i 7: przekierowania, potoki, wykonanie {#38-phases-6-and-7-redirections-pipes-execution}

1. Przekierowania `<`, `>`, `>>`, `n>`, `n>>`, `n<`, `>&n`, `<&n` z uchwytami 0–9
   są otwierane od lewej do prawej przed wykonaniem polecenia. Nazwy `nul`, `con`,
   `aux`, `prn`, `com1` do `com9` i `lpt1` do `lpt9` są nazwami urządzeń w każdym
   katalogu i z każdym rozszerzeniem.
2. Przekierowanie, którego nie można otworzyć, wypisuje komunikat systemu (`The
   system cannot find the path specified.`, `Access is denied.` albo `The process
   cannot access the file because it is being used by another process.`),
   pomija polecenie i ustawia `ERRORLEVEL` 1.
3. Przekierowanie może stać w dowolnym miejscu polecenia, także przed nazwą
   polecenia. `echo a>plik` zapisuje `a` i koniec wiersza; cyfra bezpośrednio
   przed operatorem jest numerem uchwytu, gdy jest ostatnim znakiem poprzedniego
   słowa.
4. Potok `a | b` łączy standardowe wyjście `a` ze standardowym wejściem `b`.
   Każda strona działa we własnym kontekście: polecenie wewnętrzne w wątku
   interpretera z kopią środowiska i katalogu bieżącego, program w procesie.
   Skutki uboczne poleceń wewnętrznych dla środowiska nie przeżywają potoku.
   `ERRORLEVEL` potoku to wartość jego ostatniego polecenia.
5. Faza 7 rozstrzyga nazwę polecenia w kolejności: polecenie wewnętrzne; plik w
   katalogu bieżącym; katalogi z `PATH`; rozszerzenia z `PATHEXT` (punkt 7).

### 3.9 Obserwowalna kolejność faz 3 i 4 {#39-observable-order-of-phases-3-and-4}

Dla jednego polecenia podstawienie zmiennej pętli (faza 4) jest stosowane przed
rozwinięciem opóźnionym (faza 3). Znak `!` pochodzący z wartości zmiennej pętli
podlega więc rozwinięciu opóźnionemu **[oracle]**. Numeracja faz odpowiada
strukturze skrzynki (`expand/delayed.rs` i `for_loop`) i nie określa kolejności
stosowania.

## 4. Zmienne {#4-variables}

### 4.1 Środowisko {#41-environment}

| Element | Zachowanie |
|---|---|
| nazwy | bez rozróżniania wielkości liter; zachowana jest pisownia pierwszego przypisania; `set` bez argumentów wypisuje zmienne alfabetycznie bez względu na wielkość liter |
| blok środowiska procesu potomnego | posortowany tak, jak sortuje system, wraz z ukrytymi zmiennymi katalogów bieżących (`=C:`) |
| `set x=wartość` | wszystko po pierwszym `=` jest wartością, także odstępy na początku i na końcu; odstępy przed `=` należą do nazwy |
| `set "x=wartość"` | tekst po ostatnim `"` wiersza jest ignorowany |
| `set x=` | usuwa zmienną |
| `set prefiks` | wypisuje zmienne, których nazwa zaczyna się od `prefiks`; `ERRORLEVEL` 1, gdy brak |
| `set /p x=zachęta` | wypisuje zachętę i czyta jeden wiersz ze standardowego wejścia; przy końcu wejścia zmienna nie zmienia się, a `ERRORLEVEL` wynosi 1 |
| długość wartości | do 32767 znaków; dłuższa wartość jest błędem jak w `cmd.exe` |

### 4.2 Zmienne dynamiczne {#42-dynamic-variables}

Zmienna dynamiczna jest obliczana przy każdym odczycie, o ile użytkownik nie
zdefiniował zmiennej o tej nazwie.

| Nazwa | Wartość |
|---|---|
| `CD` | katalog bieżący bez końcowego `\`, z wyjątkiem katalogu głównego |
| `DATE` | bieżąca data w formacie ustawień regionalnych systemu |
| `TIME` | bieżący czas `H:MM:SS,cc` w formacie ustawień regionalnych |
| `RANDOM` | liczba całkowita od 0 do 32767 |
| `ERRORLEVEL` | bieżący kod wyjścia jako tekst dziesiętny |
| `CMDEXTVERSION` | `2` |
| `CMDCMDLINE` | oryginalny wiersz poleceń interpretera |
| `HIGHESTNUMANSIVERSION` | wartość nagrana przez oracle dla Windows 11 (`windows_build` pliku wzorcowego) |

Ukryte zmienne `=C:` (po jednej na dysk), `=ExitCode` i `=ExitCodeAscii`
przechowują katalog bieżący każdego dysku i ostatni kod `exit`.

### 4.3 Arytmetyka: set /a {#43-arithmetic-set-a}

1. Arytmetyka działa na 32-bitowych liczbach całkowitych ze znakiem. Operatory, od
   najsilniejszego do najsłabszego: `( )`; `! ~ -` (jednoargumentowe); `* / %`;
   `+ -`; `<< >>`; `&`; `^`; `|`; `= += -= *= /= %= &= ^= |= <<= >>=`; `,`.
2. Liczby są dziesiętne, ósemkowe (wiodące `0`) lub szesnastkowe (`0x`). Nazwa w
   wyrażeniu jest zmienną; niezdefiniowana zmienna to 0; tekst zmiennej jest
   czytany jako liczba. W pliku wsadowym operator `%` zapisuje się jako `%%`.
3. Przepełnienie zawija wartość. `/` i `%` obcinają w stronę zera.
4. `Invalid number. Numbers are limited to 32-bits of precision.`,
   `Division by zero error.`, `Missing operator.`, `Missing operand.` i
   `Unbalanced parenthesis.` trafiają na standardowe wyjście błędów, a polecenie
   kończy się niezerowym `ERRORLEVEL` **[oracle]**.
5. Bez `/a` tekst nie jest obliczany. Przy `set /a` w sesji interaktywnej
   wypisywana jest wartość końcowa. W pliku wsadowym wartość końcowa przypisania
   nie jest wypisywana; czy wartość końcowa wyrażenia bez przypisania jest
   wypisywana w pliku wsadowym, rozstrzyga oracle **[oracle]**.
6. Wynik ostatniego obliczonego wyrażenia jest wartością `set /a`.

Przypadki tabeli `tests/cmd/cases/set_arith.toml` określają oczekiwane wyniki.

### 4.4 Modyfikatory ścieżek {#44-path-modifiers}

Modyfikatory dotyczą `%0` do `%9`, zmiennych pętli i postaci `%~$NAZWA:n`. Można je
łączyć; kolejność części wyniku odpowiada kolejności wierszy poniżej (najpierw
`a`, `t`, `z` jako pola atrybutów, czasu i rozmiaru, potem części ścieżki), tak jak
nagrywa oracle **[oracle]**.

| Modyfikator | Wynik |
|---|---|
| samo `~` | wartość bez otaczających cudzysłowów |
| `f` | pełna ścieżka |
| `d` | litera dysku i dwukropek |
| `p` | ścieżka bez dysku i bez nazwy pliku, z końcowym `\` |
| `n` | nazwa pliku bez rozszerzenia |
| `x` | rozszerzenie z początkową kropką |
| `s` | krótka (8.3) postać ścieżki; dotyczy `f`, `d`, `p`, `n`, `x` |
| `a` | atrybuty w postaci `d--a--------` |
| `t` | czas ostatniego zapisu |
| `z` | rozmiar w bajtach |
| `$NAZWA:` | pierwsze trafienie argumentu w katalogach zmiennej `NAZWA`, jako pełna ścieżka; pusty, gdy brak |

Modyfikator wymagający systemu plików (`a`, `t`, `z`, `s`, `$NAZWA:`) daje pusty
tekst dla brakującego pliku. Modyfikatory `f`, `d`, `p`, `n`, `x` są obliczane z
tekstu i nie wymagają pliku. Przypadki `tests/cmd/cases/modifiers.toml`
określają oczekiwane wyniki.

### 4.5 Argumenty i shift {#45-arguments-and-shift}

`shift` przesuwa `%1` do `%9` o jedną pozycję w lewo, a `%0` pozostaje. `shift /n`
przesuwa wyłącznie argumenty od pozycji `n` (0 do 9). `%*` nie zmienia się.

### 4.6 setlocal i endlocal {#46-setlocal-and-endlocal}

1. `setlocal` odkłada migawkę środowiska, katalogów bieżących wszystkich dysków
   oraz przełączników rozszerzeń poleceń i rozwijania opóźnionego. `endlocal`
   zdejmuje ją i przywraca stan.
2. Opcje to `EnableExtensions`, `DisableExtensions`, `EnableDelayedExpansion` i
   `DisableDelayedExpansion`.
3. Koniec pliku wsadowego albo powrót z ramki `call :etykieta` wykonuje niejawny
   `endlocal` dla każdego `setlocal` wykonanego w tym pliku lub ramce.
4. `endlocal & set x=%y%` pobiera wartość `y` w chwili czytania wiersza, więc
   wartość przeżywa przywrócenie (faza 1 poprzedza `endlocal`).
5. `setlocal` zagnieżdżony głębiej niż 32 poziomy kończy się błędem tak, jak w
   `cmd.exe`.

## 5. Instrukcje {#5-statements}

### 5.1 if {#51-if}

| Postać | Warunek |
|---|---|
| `if [/I] [not] a==b` | teksty są równe, z cudzysłowami jako częścią tekstu; `/I` pomija wielkość liter |
| `if [/I] [not] a OP b` | z `OP` równym `EQU NEQ LSS LEQ GTR GEQ`; porównanie liczbowe, gdy oba operandy są liczbami dziesiętnymi, ósemkowymi lub szesnastkowymi, w przeciwnym razie porównanie tekstowe |
| `if [not] exist ścieżka` | ścieżka istnieje; dozwolone są wzorce |
| `if [not] defined nazwa` | zmienna jest zdefiniowana |
| `if [not] errorlevel n` | `ERRORLEVEL` jest większy lub równy `n` |
| `if [not] cmdextversion n` | wersja rozszerzeń jest większa lub równa `n` |

`else` należy do `if`, gdy następuje po `)` gałęzi prawdziwej w tym samym wierszu
logicznym (`) else (`) albo po pojedynczym poleceniu gałęzi prawdziwej w tym samym
wierszu. `else` w nowym wierszu nie jest rozpoznawane i jest wykonywane jako
polecenie.

### 5.2 for {#52-for}

| Postać | Elementy |
|---|---|
| `for %v in (zbiór) do polecenie` | słowa zbioru, ze wzorcami rozwiniętymi do istniejących nazw plików |
| `for /d %v in (zbiór)` | nazwy katalogów pasujące do wzorców |
| `for /r [ścieżka] %v in (zbiór)` | pliki pasujące do zbioru w drzewie pod ścieżką (domyślnie katalog bieżący); element zbioru bez wzorców jest zwracany dla każdego katalogu |
| `for /l %v in (start,krok,koniec)` | liczby całkowite od `start` do `koniec` włącznie |
| `for /f ["opcje"] %v in (zbiór-plików)` | wiersze plików |
| `for /f ["opcje"] %v in ("tekst")` | wiersze tekstu |
| `for /f ["opcje"] %v in ('polecenie')` | wiersze wyjścia polecenia uruchomionego jako `cmd /C polecenie` w procesie potomnym z przechwyconym standardowym wyjściem |

Opcje `for /f` to `eol=c`, `skip=n`, `delims=znaki`, `tokens=x,y,m-n,*` i
`usebackq`. Z `usebackq` polecenie jest w odwrotnych apostrofach, nazwa pliku
może być w cudzysłowach, a tekst w apostrofach. Pierwszy token trafia do
nazwanej zmiennej; kolejne tokeny trafiają do następnych liter alfabetu. Pusty
wiersz jest pomijany. Domyślnymi ogranicznikami są spacja i tabulator. Tabela
`tests/cmd/cases/for_f.toml` określa wyniki.

### 5.3 goto i call {#53-goto-and-call}

1. `goto etykieta` kontynuuje od pierwszego wiersza pliku, który jest etykietą;
   etykieta z dalszym tekstem po spacji jest dopasowywana po pierwszym słowie.
   `goto :eof` kończy bieżący plik wsadowy albo ramkę `call`.
2. Brakująca etykieta wypisuje `The system cannot find the batch label specified -
   etykieta` i kończy bieżący plik wsadowy z `ERRORLEVEL` 1.
3. `call :etykieta args` wykonuje etykietę w nowej ramce z własnymi `%0` do `%9`;
   `exit /b` albo koniec pliku wraca do wywołującego. `call plik args` wykonuje
   plik wsadowy w nowej ramce w tym samym procesie. `call polecenie` wykonuje
   polecenie po drugim rozwinięciu procentowym.
4. Plik wsadowy wskazany bez `call` zastępuje resztę bieżącego pliku: bieżący plik
   nie jest kontynuowany po zakończeniu wskazanego.
5. Głębokość zagnieżdżonych ramek `call` jest ograniczona (punkt 9).

### 5.4 exit {#54-exit}

`exit [/b] [kod]` kończy interpreter. `exit /b` kończy bieżący plik wsadowy albo
ramkę `call` i ustawia `ERRORLEVEL` na `kod` (bieżąca wartość, gdy pominięto).
`exit` bez `/b` kończy proces z `kod`, a przy pominięciu `kod` z bieżącą wartością.

### 5.5 ERRORLEVEL {#55-errorlevel}

`ERRORLEVEL` jest kodem wyjścia ostatniego polecenia. `%ERRORLEVEL%` jest zmienną
dynamiczną (o ile użytkownik nie zdefiniował zmiennej o tej nazwie), a
`if errorlevel n` sprawdza wartość większą lub równą `n`. Kodem programu
zewnętrznego jest jego kod wyjścia jako 32-bitowa liczba ze znakiem.

## 6. Polecenia {#6-commands}

### 6.1 Polecenia wewnętrzne {#61-internal-commands}

Interpreter wykonuje te polecenia sam:

`assoc break call cd chcp chdir cls color copy date del dir echo endlocal erase
exit for ftype goto if md mkdir mklink move path pause popd prompt pushd rd rem
ren rename rmdir set setlocal shift start time title type ver verify vol`

| Polecenie | Elementy wymagane |
|---|---|
| `dir` | `/A[:atrybuty] /B /C /D /L /N /O[:kolejność] /P /Q /R /S /T[:pole] /W /X /4`; format daty i separator tysięcy z ustawień regionalnych; nagłówek (`Volume in drive`, `Volume Serial Number`, `Directory of`), podsumowanie (`File(s)`, `Dir(s)`, `bytes free`); `ERRORLEVEL` 1 z komunikatem `File Not Found` |
| `copy` | `/A /B /D /V /N /Y /-Y /Z`; łączenie przez `a+b cel`; `copy con plik`; pytanie `Overwrite ... (Yes/No/All)?`; komunikat `1 file(s) copied.` |
| `move` | `/Y /-Y`; pliki i katalogi; komunikat `1 file(s) moved.` |
| `del`, `erase` | `/P /F /S /Q /A[:atrybuty]`; wzorce dopasowujące nazwy krótkie (8.3) |
| `mkdir`, `md`, `rmdir`, `rd` | tworzenie wielu poziomów; `rd /s /q` |
| `type` | wiele plików i wzorce; bez konwersji kodowania |
| `echo` | `echo`, `echo.`, `echo(`, `echo:`, `echo on`, `echo off`, `echo tekst` |
| `cd`, `chdir`, `pushd`, `popd` | `/d`; zmiana dysku z `/d`; `pushd \\serwer\udział` mapuje literę dysku; samo `cd` wypisuje katalog |
| `start` | `"tytuł" /D katalog /I /MIN /MAX /WAIT /B /LOW /NORMAL /HIGH /REALTIME /ABOVENORMAL /BELOWNORMAL /AFFINITY /NODE /SEPARATE /SHARED`; program konsolowy, program z oknem, dokument (czasownik ze skojarzenia), adres URL; kod wyjścia tylko z `/WAIT` |
| `ver` | `Microsoft Windows [Version 10.0.kompilacja.rewizja]` |
| `title color cls pause prompt path date time vol verify break chcp` | zachowanie z `cmd /?` dla danego polecenia |
| `assoc`, `ftype` | odczyt i zapis skojarzeń w `HKCU\Software\Classes` albo w `HKLM`, gdy pozwalają na to uprawnienia |
| `mklink` | `/D /H /J`; dowiązanie symboliczne, twarde albo złącze |

### 6.2 Natywne zamienniki programów zewnętrznych {#62-native-replacements-of-external-programs}

Interpreter udostępnia następujące programy Windows, aby skrypty nie zależały od
plików w `System32`. Każdy z nich implementuje opcje i kody wyjścia programu o tej
samej nazwie.

| Nazwa | Opcje i zachowanie | Kod wyjścia |
|---|---|---|
| `where` | `/R katalog`, `/Q`, `/F`, `/T`, wzorce, `$ENV:wzorzec` | 0 znaleziono, 1 nie znaleziono, 2 błąd |
| `find` | `/V /C /N /I /OFF`, ciąg w cudzysłowach, pliki lub standardowe wejście | 0 znaleziono, 1 nie znaleziono, 2 błąd |
| `findstr` | `/B /E /L /R /S /I /X /V /N /M /O /P /F:plik /C:ciąg /G:plik /D:katalogi /A:atrybut /OFF /C` | 0 trafienie, 1 brak trafień, 2 błąd |
| `sort` | `/R /+n /M /L /REC /T /O` | 0 |
| `more` | `/E /C /P /S /Tn +n`; czyta standardowe wejście lub pliki | 0 |
| `timeout` | `/T n /NOBREAK`; odliczanie na konsoli | 0 |
| `choice` | `/C /N /CS /T /D /M`; kodem wyjścia jest pozycja wybranej litery, licząc od 1 | pozycja, 255 przy błędzie |
| `clip` | kopiuje standardowe wejście do schowka | 0 |

Podane kody wyjścia pochodzą z dokumentacji programów i potwierdza je nagranie
**[oracle]**. Rozstrzyganie nazw poleceń (punkt 7) używa tych implementacji przed
przeszukaniem `PATH`.

### 6.3 ERRORLEVEL po poleceniach wewnętrznych {#63-errorlevel-after-internal-commands}

Tabela podaje wpływ polecenia wewnętrznego na `ERRORLEVEL`. Kolumny „Po
powodzeniu” i „Po niepowodzeniu” są najlepiej znanym zachowaniem; nagranie
`tools/cmd-oracle` w obszarze korpusu `interpreter` (przypadki `errorlevel-*`)
potwierdza lub poprawia każdy wiersz, a poprawiona wartość zastępuje oczekiwaną w
tej tabeli. „Bez zmian” oznacza, że polecenie nie zmienia `ERRORLEVEL`.

| Polecenie | Po powodzeniu | Po niepowodzeniu | Stan |
|---|---|---|---|
| `rem`, `echo`, `title`, `cls`, `color`, `prompt`, `verify` | bez zmian | nie dotyczy | [oracle] |
| `set x=v` | bez zmian | nie dotyczy | [oracle] |
| `set prefiks` (brak trafień) | nie dotyczy | 1 | [oracle] |
| `set /a` | bez zmian | niezerowy (tekst błędu) | [oracle] |
| `cd`, `chdir` | bez zmian | 1 | [oracle] |
| `pushd`, `popd` | bez zmian | 1 | [oracle] |
| `dir` | 0 | 1 (`File Not Found`) | [oracle] |
| `copy`, `move`, `ren`, `rename` | 0 | 1 | [oracle] |
| `del`, `erase` | bez zmian | 1 przy błędzie dostępu; `Could Not Find` go nie ustawia | [oracle] |
| `mkdir`, `md` | bez zmian | 1 | [oracle] |
| `rmdir`, `rd` | bez zmian | 1 | [oracle] |
| `type` | bez zmian | 1 | [oracle] |
| `if`, `for`, `goto`, `shift`, `setlocal`, `endlocal` | bez zmian | `goto` do brakującej etykiety 1 | [oracle] |
| `call :etykieta` | wartość w chwili powrotu | nie dotyczy | [oracle] |
| `exit /b n` | `n` | nie dotyczy | [oracle] |
| `start` bez `/WAIT` | 0 | wartość nagrana przez oracle dla programu, którego nie można uruchomić | [oracle] |
| `assoc`, `ftype` | 0 | 1 | [oracle] |
| `ver`, `vol`, `date`, `time`, `path`, `pause`, `break`, `chcp` | bez zmian | 1 przy błędzie | [oracle] |
| polecenie, którego nie znaleziono | nie dotyczy | 9009 | [oracle] |

Komunikat dla polecenia, którego nie znaleziono, to `'nazwa' is not recognized as
an internal or external command,` po którym następują koniec wiersza i `operable
program or batch file.`; trafia na standardowe wyjście błędów.

## 7. Uruchamianie programów {#7-running-programs}

1. Rozstrzyganie nazwy polecenia: polecenie wewnętrzne; natywny zamiennik (punkt
   6.2); plik w katalogu bieżącym; katalogi z `PATH`. Nazwa z separatorem ścieżki
   nie jest szukana w `PATH`. Dla nazwy bez rozszerzenia próbowane są kolejno
   rozszerzenia z `PATHEXT` (domyślnie `.COM;.EXE;.BAT;.CMD;.VBS;.VBE;.JS;.JSE;.WSF;.WSH;.MSC`);
   wyszukiwanie kończy się na pierwszym istniejącym pliku.
2. Plik `.bat` lub `.cmd` jest wykonywany w tym samym procesie, w nowej ramce, bez
   nowego procesu. Uruchomiony z pliku wsadowego bez `call` zastępuje bieżący plik
   po swoim zakończeniu (punkt 5.3).
3. Program jest uruchamiany z dosłownym wierszem poleceń wywołania (bez ponownego
   cytowania), ze standardowymi uchwytami i katalogiem bieżącym interpretera, a
   interpreter czeka na jego zakończenie, z wyjątkiem polecenia `start` bez
   `/WAIT`.
4. Program z oknem uruchomiony bez `start` nie blokuje sesji interaktywnej, a
   blokuje plik wsadowy.
5. Ctrl+C jest ignorowany przez interpreter, gdy działa program potomny. W pliku
   wsadowym, bez programu potomnego, interpreter wypisuje `Terminate batch job
   (Y/N)?` i czyta odpowiedź; `Y` kończy plik z `ERRORLEVEL` -1073741510.
6. Środowisko procesu potomnego to bieżące środowisko, posortowane tak, jak
   sortuje system.

## 8. Kodowanie {#8-encoding}

| Element | Zachowanie |
|---|---|
| odczyt pliku wsadowego | bajty są dekodowane aktywną stroną kodową konsoli (domyślnie strona OEM, na przykład 437 lub 852); po `chcp 65001` jako UTF-8; znacznik kolejności bajtów UTF-8 na początku jest pomijany tylko przy stronie 65001 |
| wyjście poleceń wewnętrznych | w tej samej stronie kodowej; UTF-16LE z `/U` |
| `chcp` | ustawia stronę kodową wejścia i wyjścia konsoli oraz interpretera; samo `chcp` wypisuje `Active code page: n` |
| końce wierszy | przyjmowane są CRLF i LF; błędy `cmd.exe` w wyszukiwaniu etykiet w plikach LF na granicach 512 bajtów nie są odtwarzane |
| ścieżki | ścieżki Windows; nazwy mogą zawierać dowolny znak aktywnej strony kodowej |

Obsługiwane strony kodowe obejmują 437, 850, 852, 1250, 1252 i 65001.

## 9. Limity {#9-limits}

| Limit | Wartość domyślna | Zachowanie przy limicie |
|---|---|---|
| długość wiersza po rozwinięciu | 8191 znaków | `The input line is too long.` i `ERRORLEVEL` 1 |
| długość wartości zmiennej | 32767 znaków | błąd jak w `cmd.exe` |
| głębokość ramek `call` | 10000 | `Out of memory` i `ERRORLEVEL` 1 |
| głębokość `setlocal` | 32 | błąd jak w `cmd.exe` |

## 10. Dziennik i cofanie {#10-journal-and-undo}

Każde polecenie zmieniające pliki lub katalogi przechodzi przez warstwę plików
Nurt (`nurt-fs`) i dziennik (`nurt-journal`), więc zmianę można cofnąć poleceniem
`nurt undo` po zakończeniu procesu. Są to polecenia `del`, `erase`, `copy`, `move`,
`ren`, `rename`, `md`, `mkdir`, `rd`, `rmdir` i `mklink` oraz przekierowania `>` i
`>>`, które tworzą, obcinają lub rozszerzają plik.

1. Jeden wiersz poleceń zmieniający pliki jest jedną operacją dziennika.
2. Dziennik nigdy nie odmawia operacji z braku miejsca: gdy nie może zachować
   poprzedniej zawartości, operacja jest wykonywana, a dziennik oznacza cel jako
   niecofalny (zasada pierwszeństwa miejsca w [journal.md](journal.md)).
3. Zmienna `NURT_CMD_JOURNAL` o wartości `off` wyłącza dziennik dla procesu i dla
   procesów, które uruchamia jako instancje interpretera; każda inna wartość albo
   brak zmiennej pozostawia dziennik włączony.
4. Program uruchomiony przez interpreter zmienia pliki własnymi środkami; te
   zmiany nie są zapisywane.

## 11. Zmienne interpretera {#11-variables-of-the-interpreter}

| Zmienna | Wartości | Domyślnie | Skutek |
|---|---|---|---|
| `NURT_CMD_JOURNAL` | `off` albo `on` | `on` | wyłącza lub włącza dziennik zmian plików dla procesu |
| `NURT_CMD_TRACE` | `1` | nieustawiona | zapisuje każde polecenie na standardowe wyjście błędów przed jego wykonaniem, w postaci `+<głębokość> <tekst>`, gdzie `<głębokość>` to liczba aktywnych ramek (1 dla najbardziej zewnętrznego pliku), a `<tekst>` to polecenie po fazach 1, 3 i 4 |
| `NURT_PERSONALITY` | `cmd`, `nurt` | nieustawiona | nadpisuje wybór interpretera po nazwie pliku wykonywalnego |

## 12. Zgodność {#12-conformance}

Zgodność oznacza równość standardowego wyjścia, standardowego wyjścia błędów,
kodu wyjścia, wybranych zmiennych i końcowego katalogu bieżącego między
wykonaniem przez Nurt a nagraniem `cmd.exe` dla każdego przypadku korpusu. Układ
korpusu, format oczekiwanych wyników i normalizację ścieżek określa
`tests/cmd/README.md`. Obszary korpusu to `expansion`, `parser`, `interpreter`,
`for`, `processes`, `files`, `system`, `front-end` i `callers`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
