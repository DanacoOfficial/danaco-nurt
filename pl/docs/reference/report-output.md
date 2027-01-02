<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/reference/report-output.md -->
<!-- Responsibility:   Documents Report output. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="report-output"></a>

# Wyjście raportu

Wynikiem programu jest raport `nurt-report/1`. Moduł `nurt-report` redukuje
raport do żądanego poziomu szczegółowości i renderuje go w jednym z czterech
formatów. Koperta odpowiedzi `nurt-response/1` zawiera zredukowany raport i
wyrenderowany tekst.

<a id="call-options"></a>

## Opcje wywołania

| Opcja | Typ | Wartość domyślna | Skutek |
|---|---|---|---|
| `format` | `text`, `json`, `markdown`, `compact` | `text` | Format wyrenderowanego wyniku. |
| `verbosity` | `quiet`, `normal`, `detailed` | `normal` | Poziom szczegółowości raportu. |
| `limit` | liczba całkowita, od 1 do 5000 | `50` | Liczba zmian lub rekordów na stronę. |
| `diff` | `none`, `stat`, `unified` | `unified` | Postać różnic. |
| `diff_context` | liczba całkowita | `3` | Wiersze kontekstu różnicy; ustalane przy tworzeniu fragmentów, renderer ich nie zmienia. |
| `max_chars` | liczba całkowita | `0` | Największa liczba znaków jednego pola tekstowego; `0` oznacza brak limitu. |
| `budget_chars` | liczba całkowita | `0` | Największa liczba znaków całego wyrenderowanego tekstu; `0` oznacza brak limitu. |
| `fields` | lista nazw | wszystkie pola | Pola zachowane w wierszach programu odczytu. |
| `save_to` | ścieżka bezwzględna | brak | Plik, który otrzymuje pełny wynik; raport podaje `result_file`. |

Klucze konfiguracji `report.diff_max_hunks` (domyślnie `20`) i
`report.diff_max_lines` (domyślnie `200`) ograniczają różnice przy szczegółowości
`normal`.

Szerokość terminala i kolory dotyczą wyłącznie formatu `text` wiersza poleceń.
Tekst odpowiedzi nie zawiera sekwencji ANSI i nie jest skracany do szerokości
terminala.

<a id="verbosity"></a>

## Szczegółowość

| Poziom | Zachowane | Usunięte |
|---|---|---|
| `quiet` | pierwszy wiersz (zob. Pierwszy wiersz), `notable`, `irreversible`, `error`, `result_file`, rekordy programu odczytu | zmiany, różnice, `bulk`, `timing`, `cwd` i `command` uruchomienia, wiersz `targets` |
| `normal` | wszystko z `quiet`, zmiany do `limit`, różnice do `report.diff_max_hunks` fragmentów i `report.diff_max_lines` wierszy, `bulk`, `cwd` i `command` uruchomienia | `timing`, wiersz `targets`, testy przebiegu testowego, które przeszły |
| `detailed` | wszystko z `normal`, wszystkie różnice, wiersz `targets`, każdy test przebiegu testowego, `timing` | brak |

Liczba pominiętych zmian jest zapisywana jako wiersz `… N more changes`;
nagłówek różnic podaje łączną liczbę fragmentów. Tryb różnic inny niż `unified`
usuwa różnice; liczby dodanych i usuniętych wierszy pozostają w zmianach.

W formacie `text` na poziomach `quiet` i `normal` tabela rekordów pokazuje
krótki widok swojego typu rekordu (na przykład `pid name user cpu memory` dla
`process`). Wiersz pod tabelą wymienia pominięte pola i sposób ich
pokazania:

```text
+2 fields hidden: threads, command (select)
```

`select threads command` albo opcja wywołania `fields` pokazuje wskazane pola,
a `verbosity: verbose` (to samo co `detailed`) pokazuje wszystkie pola. Format
`json` zawsze ma wszystkie pola. Pola `etag`, `start`, `end`, `encoding`,
`line_ending`, `file_id`, `regex_engine`, `groups` i `others` służą późniejszym
wywołaniom i programom; wiersz ich nie wymienia.

<a id="limits"></a>

## Limity

- Zmiany ponad `limit` są liczone, a nie wymieniane. `targets.listed` jest
  ustawiane na liczbę wymienionych zmian.
- Wiersze programu odczytu ponad `limit` są liczone, a nie wymieniane. Kursorem
  następnej strony jest `next_cursor`, ustawiany przez silnik. Pole
  `continuation` (`id`, `unit`, `shown`, `remaining`, `cut_lines`) nazywa
  zachowaną resztę, a pierwszy wiersz tekstu kończy się `more: next`; polecenie `next`
  odczytuje z niego następną część.
- Różnice są ograniczane tak, jak podano w sekcji Szczegółowość.

<a id="first-line"></a>

## Pierwszy wiersz

Każdy wynik tekstowy (`text`, `markdown` i `compact`) otwiera jeden wiersz:
werdykt, polecenie, skutek w skrócie oraz, gdy jest coś do zrobienia, następny
krok jako gotowy program albo opcja wywołania. Części są oddzielone ` · `.

| Werdykt | Znaczenie |
|---|---|
| `OK` | program się zakończył; nic nie czeka na wywołującego |
| `ERROR` | odpowiedź zawiera błąd, który nie prosi o decyzję, uruchomienie nie zakończyło się kodem 0, przebieg testów zawiódł albo się nie odbył, analiza nie przeszła, kontrola projektu zawiodła albo przegląd zawiera ustalenie o wadze `error` |
| `DECISION` | plan (`preview: true`), odmowa czekająca na zatwierdzenie (`E_CONFIRM`, `E_APPROVAL_REQUIRED`, `E_LIMIT` z `approval_required`), wybór między kandydatami (`E_AMBIGUOUS`) albo repozytorium z konfliktami do rozstrzygnięcia |

Te trzy słowa nigdy nie są tłumaczone. Raport JSON ma to samo słowo w polu
`verdict`. Wiersz niesie też to, co bloki `notable` i `irreversible` oraz liczniki
skutku, aby żadnego z nich nie trzeba było szukać w tekście:

```text
OK replace · 2 repl · 1 file · undo 19775
OK remove · nothing matched
OK git.push · irreversible: remote_ref_updated
OK remove · 18 402 files · 3.4gib freed · warn: mass_delete · undo 19
DECISION erase · E_CONFIRM · 30 000 files · confirm: "<token>"
DECISION git.push · E_APPROVAL_REQUIRED · critical command `git.push` · next: approve: true
DECISION replace · 7 repl · 3 files · next: preview: false
ERROR git.review · 2 errors · 1 warning
OK git.commit · 4a2da36 "feat: add files" · master · 2 files · lines +6 −0 · undo 5
ERROR write · E_EXISTS · `/home/user/a.txt` already exists: add `mode: overwrite` or `mode: append` · fix: write "/home/user/a.txt" "x" mode: overwrite
ERROR run · exit_code 101 · cargo: 40 errors, 40 warnings
ERROR test.run · 2 failed · 116 passed · 12.4s · run-7
```

`warn:` wymienia kody notatek o ważności `warning` i `alert`, `irreversible:`
przyczyny bloku `irreversible`, `undo <op>` numer operacji; wynik, którego nie można
cofnąć (zatrzymane zadanie, zmieniony zasób zdalny), go nie ma. Program odczytu
zapisuje `matched` i `shown` oraz wywołanie, które czyta dalej (`more: next`, tylko gdy kontynuacja istnieje;
kursor strony jest polem raportu JSON). Zakończone zadanie zaczyna się od `job <id>`; lista ustaleń zapisuje
swoje liczby błędów i ostrzeżeń; analiza, która nie przeszła bez błędu, nazywa
kontrole, które nie zakończyły się stanem `ok`.

Pierwszy wiersz `ERROR` podaje kod, miejsce w programie, komunikat i wyjście z błędu,
więc wiersze pod nim zawierają tylko pozostałe fakty błędu i jego przyczyny i nie
powtarzają kodu ani komunikatu. Pierwszy wiersz zatwierdzenia lub potwierdzenia
podaje kod, ilość, przyczynę i opcję wywołania, która daje decyzję, a po nim nie
następuje nic poza próbką ścieżek `erase` i planem; strefa, limity i pozostałe
szczegóły odmowy należą do szczegółowości `detailed`, podobnie jak szczegóły błędu,
które powtarzają pola uruchomienia.

To, co rozstrzyga o następnym kroku, stoi bezpośrednio pod wierszem: fakty błędu,
pierwsze błędy znanego narzędzia, testy przebiegu testowego, które nie przeszły
(`path:line:column test: assertion`, a dla nieudanego budowania `path:line:column
E0308 text`, pozostałe wiersze komunikatu pod spodem), a następnie rekordy, zmiany i
wyjście uruchomienia. Tabela zadań ma kolumny `id`, `state`, `exit_code`, `elapsed` i
`label`, tabela procesów `pid`, `name`, `user` i `memory`, tabela dysków `mount`,
`total`, `free` i `type`, tabela ustaleń `path`, `line`, `severity`, `rule` i
`message`; pozostałe kolumny należą do `detailed` albo do `fields`. Komórki `parse` i
`split` są kolumnami. Fakty o wywołaniu (`corrected`, `ran`, `defaulted`, `notable`,
`irreversible`, `result file`, `timing`) stoją na końcu; `cwd`, `command`, `decoded`,
`pid` i rozmiary strumieni należą do szczegółowości `detailed`. Testy, które przeszły
lub zostały pominięte, są w licznikach wiersza; szczegółowość `detailed` albo strona,
która wymienia tylko część testów, pokazuje je wszystkie.

Blok `notable` nie powtarza wpisu, który pierwszy wiersz mówi w całości: wpisu bez
ścieżki, liczby i szczegółu, którego kod wiersz nazywa po `warn:`, oraz
`nothing_matched`, gdy wiersz mówi `nothing matched`. Uwagi o ważności `info`,
które tylko podają kontekst uruchomienia, `detection_scope` i `post_stages_deferred`,
są zapisywane tylko przy `detailed`; uwaga `detection_scope`, która wymaga działania
(wykrywanie pominięto, ważność `notice`, albo skan przerwano, ważność `warning`),
jest zapisywana przy każdej szczegółowości.

<a id="paths-relative-to-base"></a>

## Ścieżki względne wobec `base`

Gdy wywołanie podaje `base`, ścieżki formatu tekstowego leżące pod nim są
zapisywane względem niego, sam katalog jako `.`, a wiersz `under <directory>`
tabeli, której ścieżki mają wspólny katalog, nie jest zapisywany, gdy ten katalog
leży pod `base`. Ścieżka poza `base` pozostaje bezwzględna. Postać JSON zachowuje
ścieżki bezwzględne.

<a id="verdict-of-a-run"></a>

## Werdykt uruchomienia

Uruchomienie i zakończone zadanie, których rekord zawiera `diagnostics` (błędy
znanego narzędzia), jest zapisywane z werdyktem na początku: liczniki (`cargo: 40
errors, 40 warnings`, z `(12 distinct)` po błędach, gdy podano pole
`distinct_errors`), do 10 wierszy `file:line:col  code  message`, wiersz `… N more
errors` oraz ostatnie 5 wierszy wyjścia wraz z plikiem, który zawiera całe wyjście.
Wyjście uruchomienia jest zawsze zapisywane tak, jak zawiera je rekord: uruchomienie,
które zakończyło się kodem 0 i ma liczniki znanego narzędzia, zawiera ostatnie 5
wierszy każdego strumienia, a tekst je zapisuje; strumień z pominiętymi wierszami ma
podpis `stdout last N of M lines (full: <file>)`, a plik jest wskazywany tylko wtedy;
zadanie, które nadal działa, dodaje `next page: cursor <c>`, a uruchomienie, które się
zakończyło, nie ma strony po swoim końcu. Wiersz `digest <text>` następuje po wyjściu
tylko wtedy, gdy wiersze są pomijane. `jobs "<id>"` zakończonego zadania zapisuje jego
wyjście pod jego pierwszym wierszem i nie zapisuje tabeli jego pól, które należą do
`detailed`. Rekord bez tych pól jest zapisywany jak dotąd; `markdown` i `compact`
zapisują ten sam werdykt.

Przy szczegółowości `quiet` werdyktem jest sam pierwszy wiersz, dla uruchomienia z
`full: <file>`:

```text
OK run · exit_code 0 · cargo: 0 errors, 3 warnings · full: /spool/j2-stderr.txt
OK replace · 2 repl · 1 file · undo 19775
```

Uruchomienie, które nie zakończyło się powodzeniem, dodaje pod swoim wierszem
pierwsze 3 błędy albo ostatnie 5 wierszy wyjścia. Przy `quiet` identyczna
notatka jest zapisywana raz, zachowywane są co najwyżej 3 notatki jednego kodu
(reszta jest jedną notatką `+N`), a notatka `exit_nonzero` jest pomijana dla
uruchomienia. Nieudane `assert exit_code` na uruchomieniu zawiera te same dowody w
`details.exec`, a `E_ROLLED_BACK` przekazuje je w `cause`.

<a id="character-budget"></a>

## Budżet znaków

`budget_chars: N` ogranicza cały wyrenderowany tekst. Dłuższy tekst jest obcinany
po ostatnim wierszu, który się mieści, i kończy się wierszem
`[cut to N of M chars; full: <file>; more: next]`; bez pliku z pełnym wynikiem
wiersz radzi podnieść budżet. Format `json` nigdy nie jest obcinany.

<a id="field-shortening"></a>

## Skracanie pól

Pole tekstowe dłuższe niż `max_chars` znaków jest obcinane na granicy znaku.
Rekord zawierający to pole otrzymuje `truncated: true`. Reguła dotyczy rekordów
`exec`, `job`, `test`, `analysis`, `git` oraz nagłówka i wierszy programu
odczytu, w tym zagnieżdżonych list, map i rekordów.

<a id="field-selection"></a>

## Wybór pól

`fields` zachowuje w każdym wierszu programu odczytu wyłącznie wymienione pola,
w kolejności z opcji. Nieznane nazwy są ignorowane. Rekord nagłówka i pozostałe
rekordy raportu nie są dotknięte.

<a id="formats"></a>

## Formaty

<a id="text"></a>

### text

Pierwszy wiersz (zob. Pierwszy wiersz), a następnie jeden blok na część raportu, w
stałej kolejności: błąd, blok zadania, rekordy, zmiany, różnice, podsumowanie
masowe, wyjście uruchomienia, miejsce uruchomienia, poprawki i `ran`, `targets`
(szczegółowość `detailed`), rekordy `test`, `analysis` (szczegółowość `detailed`)
i `git`, `notable`, `irreversible`, plik wyniku, pomiar czasu. Liczby są
grupowane spacją co trzy cyfry. Rozmiary używają jednostek binarnych (`b`, `kib`,
`mib`, `gib`, `tib`).

```
OK replace · 7 repl · 3 files · lines +7 −7 · 41.2kib → 41.3kib · undo 18
  /srv/app/src/a.go    3 repl  1.1kib → 1.1kib    1a2b3c4d → 9f8e7d6c
diff (3 hunks)
  /srv/app/src/a.go:12
    - func oldName(x int) {
    + func newName(x int) {
notable
  ! many_per_file  /srv/app/src/c/d.go  2  many replacements in one file
```

Wiersz `notable` zawiera kod, cel, liczbę i szczegół wpisu. Wpis bez szczegółu
pokazuje standardowy komunikat swojego kodu.
Przy szczegółowości `quiet` i `normal` każdy kod jest jednym wierszem w każdym
wywołaniu: kod, pierwszy cel, liczba i krótki skutek (pierwsze zdanie
szczegółu, z listy kilku przypadków tylko pierwszy, najwyżej 100 znaków, a
człon `next: …` w całości). Kolejne wpisy tego samego kodu i wagi są liczone w
tym wierszu jako `+N more`. Gdy wiersz mówi mniej niż pełny tekst, blok kończy
wiersz `full text: verbosity: verbose · help "<kod>"`; szczegółowość
`detailed` i format `json` zachowują każdy wpis w całości, a `help "<kod>"`
podaje pełne znaczenie i domyślną wagę kodu (na przykład
`help "sandbox_conflict"`).

Blok poprawek składa się z wiersza `corrected: N`, jednego wiersza na poprawkę
(`C1 L01  1:1  remvoe → remove`) i wiersza `ran: <program>` z programem, który
został uruchomiony. Poniżej szczegółowości `detailed` poprawki, które zmieniły
tylko formę programu (cudzysłowy `L07` `L21` `L25`, separatory
`L13` `L15` `L16`, wielkość liter i styl nazw `L03` `L04`, odstępy `L17`), są
pomijane, a razem z nimi `ran`, gdy nie ma innej poprawki, bo uruchomiony
program znaczy to, co zostało napisane. Poprawka ścieżki, nazwy polecenia albo
parametru zachowuje własny wiersz, a `ran` jest zapisywany. Poprawka, która rozwiązuje ścieżkę względną względem
parametru wywołania `base` (reguła `L23`), jest tym, o co poprosił wywołujący: przy
szczegółowości `normal` jej wiersz nie jest zapisywany, a `ran` nie jest
zapisywane, gdy program nie ma innej poprawki. Rekordy i cele zmiany podają w
każdym przypadku ścieżki bezwzględne, a drzewo jest względne wobec katalogu, który
wskazał wywołujący. Formaty `compact` i `markdown` zapisują dla wszystkich tych
ścieżek jedno zdanie `paths resolved against base <directory>` i pomijają `ran`,
gdy program nie ma innej poprawki; każdą inną poprawkę i `ran` pokazują.
Szczegółowość `detailed` i format `json` pokazują każdą poprawkę i `ran`.

Program zmieniający, który nie podaje parametru, którego wartość domyślna decyduje
o skutku, otrzymuje wiersz `defaulted <name>=<value>` (`defaulted mode=auto` dla
`write` bez `mode`, `defaulted cwd=/srv/app` dla `run` bez `cwd`). Katalog oznacza
takie parametry jako `report_default`. Wiersz jest zapisywany przy szczegółowości
`normal` i `detailed`, nie przy `quiet`, i nigdy dla programu, który tylko czyta.
Raport JSON wymienia je w `defaulted` jako obiekty z `command`, `param` i `value`.

Program odczytu zapisuje pierwszy wiersz `OK <kind> · matched N · shown N ·
more: next`, gdy kontynuacja istnieje, oraz tabelę wierszy. Tabela rekordów `operation` (`history`), `match`
(`search`) i `response` (`http.request`) zawiera wyłącznie kolumny podstawowe;
szczegółowość `detailed` lub opcja `fields` pokazuje pozostałe, a postać JSON
zawsze zawiera wszystkie pola. Tabela `content` (`read` kilku plików) ma kolumny
`path`, `text`, `lines` i `size`, tabela `line` (`lines`) kolumny `path`, `no` i
`text`, a tabela `item` (klucz dokumentu) kolumny `path`, `key`, `value`,
`value_type` i `line`, według tej samej reguły. Jeden rekord `content` z tekstem
(`read` jednego pliku) jest zapisywany jako wiersze tego tekstu, bez tabeli:
po zawartości, która nie kończy się zakończeniem wiersza, następuje wiersz `[no
line ending at the end]`, zawartość bez znaków jest wierszem `[empty]`, a wiersz
`path  <path>` stoi nad zawartością, gdy źródłem programu nie jest `read`. Ścieżka,
którą wspólnie mają wszystkie wiersze, jest zapisywana raz nad tabelą jako `path
<path>`. Kolumny są wyrównywane do 32 znaków szerokości; dłuższa komórka jest
zapisywana w całości. Jeden rekord z więcej niż ośmioma polami do pokazania, taki
jak wynik `info` dla jednego pliku, jest zapisywany jako jeden wiersz na pole,
`<name>  <value>`, aby pierwsza część skróconej odpowiedzi zawierała wartości, a
nie wiersz nazw. Wynik będący jedną wartością tekstową, taki jak odpowiedź
`help`, jest zapisywany jako wiersze tego tekstu. Nieudany program zapisuje pod swoim pierwszym wierszem
wiersz `error <code>` z komunikatem i faktami błędu; poprawka lub następny krok,
które podaje pierwszy wiersz, nie są powtarzane. Raport ze statusem `ok` i błędem
(niepowodzenie po skutku) zapisuje blok błędu z wierszem `effect applied` pod
pierwszym wierszem, a skutek po nim.

Wiersz `result file <path>` pojawia się, gdy wynik został zapisany do pliku.

Nagłówki i etykiety formatów `text`, `markdown` i `compact` są słowami
kluczowymi i pozostają angielskie niezależnie od parametru wywołania `language`;
`language` zmienia komunikaty, które producent raportu umieszcza w swoich danych.

Znak sterujący w wierszu różnicy, taki jak powrót karetki pliku z zakończeniami
wierszy CRLF, jest zapisywany jako sekwencja ucieczki (`\r`) w formatach `text` i
`compact`; tabulator pozostaje bez zmian.

<a id="json"></a>

### json

Zredukowany raport jako jeden wiersz JSON, który przechodzi walidację względem
`nurt-report/1`. Kolejność pól jest stała. Odpowiedź programu z jednego potoku
nie ma składnika `rendered` dla tego formatu, ponieważ wynikiem jest sam raport.
Dla programu z kilku potoków, którego rekordy są w `reports`, `rendered.text`
jest dokumentem JSON z polami `nurt`, `report` i `reports`; wiersz poleceń
wypisuje ten dokument jeden raz.

<a id="markdown"></a>

### markdown

Pierwszy wiersz formatu `text`, a następnie tabele z kreskami pionowymi i bloki
ogrodzone dla różnic i drzew. Części są te same co w formacie `text`. Plik wyniku
jest zapisywany jako
``result file `<path>` ``.

<a id="compact"></a>

### compact

Jeden rekord na wiersz, bez nagłówków. Pierwszy wiersz jest wierszem werdyktu
formatu `text`; drugi to `report kind=<kind> status=<status>` z `op` i `ran`, gdy
są obecne. Kolejne wiersze zaczynają się od nazwy części: `correction`, `targets`, `summary`,
wiersz zmiany, `diff <path>:<line> <text>`, `bulk`, `notable`, `irreversible`,
`error`, `next cursor=<cursor>`, `result file=<path>`, `timing`. Wartość jest
zapisywana jako `key=value`; wartość pusta lub zawierająca spację, cudzysłów
albo `=` jest zapisywana jako ciąg JSON.

Rekord `job` zawiera `id`, `state`, `exit_code`, `elapsed`, `label`, przyczynę
nietypowego zakończenia i wyjście; `stdout_file` i `stderr_file` są zapisywane, gdy
rekord zawiera tylko część strumienia. Wiersz
`hidden fields=<count> more="verbosity: verbose"` podaje liczbę pominiętych pól
(`command`, `cwd`, `pid`, `program`, czasy, liczniki i pliki). Pokazują je
szczegółowość `detailed`, `select` i opcja `fields`. Format `markdown` zapisuje te
same pola, a wyjście pojedynczego zadania w bloku kodu pod tabelą.

<a id="tree-view"></a>

## Widok drzewa

Wiersze rodzaju `entry`, które wszystkie zawierają całkowitą `depth`, są
rysowane jako drzewo w formatach `text` i `markdown`. Wiersz o głębokości 0 jest
korzeniem. Wiersz o głębokości `d` jest dzieckiem najbliższego poprzedzającego
wiersza o głębokości `d - 1`. Łączniki to `|-- `, `` `-- `` i `|   `. Katalog
jest zapisywany z końcowym `/`, plik z rozmiarem. Katalog nad wierszem, którego
nie ma na liście, jak wtedy, gdy `find` zwraca tylko dopasowania, jest
wyprowadzany ze ścieżki `path` wiersza i rysowany na swojej głębokości; wartość
z podziałem wiersza jest zapisywana w jednym wierszu, a podział jako `\n`.
Wiersze, których pliki są w kolejności, jaką drzewo by zmieniło, jak wtedy, gdy
po `find` następuje `sort size` w kilku katalogach, są zapisywane jako tabela,
tak aby kolejność `sort` pozostała widoczna, a `shown` liczyło tylko wiersze.

```
src/
|-- a.go  1.1kib
`-- b.go  8.0kib
```

Formaty `json` i `compact` zachowują płaską listę wierszy z ich `depth`.

<a id="line-breaks-and-control-characters"></a>

## Podziały wierszy i znaki sterujące

Raport jest wyświetlany wiersz po wierszu, więc wartość pochodząca spoza raportu
(nazwa pliku, ścieżka, komórka rekordu, komunikat) jest zapisywana w jednym
wierszu w formatach `text`, `markdown` i `compact`. Wysunięcie wiersza jest
zapisywane jako `\n`, powrót karetki jako `\r`, tabulator jako `\t`, a każdy
inny znak sterujący jako sekwencja ucieczki Rust, taka jak `\u{1}`. Odwrotny
ukośnik nie jest podwajany, więc nazwa z dwoma znakami `\n` i nazwa z wysunięciem
wiersza wyglądają tak samo; format `json` je rozróżnia.

| Miejsce | Reguła |
|---|---|
| komórka tabeli formatu `text` | zapisana z ucieczką jak wyżej |
| widok drzewa | etykieta wiersza jest zapisana z ucieczką; katalog wyprowadzony ze `path` jest zapisany z ucieczką tak samo |
| komórka tabeli formatu `markdown` | zapisana z ucieczką jak wyżej, następnie `\|` dla kreski pionowej |
| kod w wierszu i element listy formatu `markdown` | zapisane z ucieczką jak wyżej; ogranicznik kodu jest dłuższy niż każdy ciąg odwrotnych apostrofów w tekście |
| wartość formatu `compact` | wartość ze spacją, znakiem sterującym, cudzysłowem lub `=` jest zapisywana jako ciąg JSON |
| ścieżka wiersza `diff` formatu `compact` | zapisana z ucieczką jak wyżej |

Tekst pliku pokazywany przez `read` jest jedną wartością jak każda inna: w tabeli
jest zapisywany w jednym wierszu, z `\n` dla każdego podziału wiersza, a format
`json` zachowuje wiersze.

<a id="paths-that-are-not-valid-unicode"></a>

## Ścieżki niebędące prawidłowym Unicode

Ścieżka lub nazwa z bajtami, które nie są prawidłowym Unicode (w systemie Linux
na przykład bajt `0xFF`), jest pokazywana w każdym formacie z nieprawidłowymi
bajtami zastąpionymi przez U+FFFD. Format `json` dodaje postać surową obok
postaci wyświetlanej: pole `raw_<field>` typu `bytes` (standardowy base64),
które zawiera natywne bajty ścieżki, na przykład `raw_path` obok `path` w
`change`, `hunk`, `entry`, `match` i we wpisie `notable` lub `irreversible`,
`raw_directory` w katalogach podsumowania masowego oraz `raw_sample_head` i
`raw_sample_tail` w jego próbce. Pole surowe jest nieobecne, gdy ścieżka jest
prawidłowym Unicode. Postać surowa jest też tym, co polecenia odczytują z
otrzymanych rekordów, więc `find ... |> remove` działa na wpisie, który wymienił
`find`. Kosz przechowuje postać surową każdego celu, więc `undo` przywraca
wpis pod jego nazwą. W formatach `text`, `markdown` i `compact` rekord pokazuje
pole surowe jako liczbę jego bajtów, `<N bytes>`.

<a id="response-envelope"></a>

## Koperta odpowiedzi

| Składnik | Typ | Wartość |
|---|---|---|
| `nurt` | ciąg znaków | `nurt-response/1` |
| `report` | obiekt | raport po redukcji |
| `rendered` | obiekt | `format` i `text` wyrenderowanego raportu; dla formatu `json` obecny tylko dla programu z kilku potoków, z dokumentem `{nurt, report, reports}` jako tekstem |

`report.next_cursor` jest kursorem następnej strony.

<a id="errors"></a>

## Błędy

Błąd raportu jest zapisywany z polami `code`, `at`, `fix`, `help`, `expected`,
`actual`, `sample`, `candidates`, `next_steps` i `cause`. Każdy kod wyliczenia
błędów daje raport, który przechodzi walidację względem `nurt-report/1` i
renderuje się we wszystkich czterech formatach.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
