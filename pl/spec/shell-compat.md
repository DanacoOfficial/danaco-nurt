<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/shell-compat.md -->
<!-- Responsibility:   Documents the POSIX sh and bash compatibility interpreter. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-24 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="shell-compatibility-interpreter"></a>

# Interpreter zgodności z powłokami

Moduł `nurt-shcompat` jest interpreterem języka powłoki POSIX i języka bash,
wbudowanym w Nurt. Wykonuje skrypty i wiersze poleceń, których tłumacz z
modułu `nurt-correct` nie przekłada na programy Nurt, oraz każdy istniejący
skrypt napisany dla `sh` lub `bash`. Gdy Nurt jest zainstalowany jako `/bin/sh`
i `/bin/bash`, programy `sh` i `bash` można usunąć z systemu, a skrypty systemu,
pakietów i narzędzi nadal działają.

Interpreter wykonuje każdą konstrukcję sam. Nie uruchamia innej powłoki.
Programy zewnętrzne uruchamia bezpośrednio (`fork` i `execve` w systemach Unix).

<a id="1-dialects-and-invocation"></a>

## 1. Dialekty i wywołanie

| Dialekt | Nazwa w raportach | Wybierany przez |
|---|---|---|
| `Sh` | `sh` | osobowość `Sh` hosta interpreterów: `argv[0]` równe `sh`, `dash` lub `ash`, `NURT_PERSONALITY=sh` albo podpolecenie `nurt sh` |
| `Bash` | `bash` | osobowość `Bash` hosta interpreterów: `argv[0]` równe `bash`, `NURT_PERSONALITY=bash` albo podpolecenie `nurt bash` |

Wybór osobowości należy do modułu `nurt-interp-host` i do `nurt-cli`. Moduł
`nurt-shcompat` otrzymuje osobowość w wywołaniu (sekcja 2). Nazwą programu jest
ostatni człon `argv[0]` bez katalogu i bez przyrostka `.exe`. Nazwa zaczynająca
się od `-` oznacza powłokę logowania: pliki profilu są czytane tak, jak
przewiduje dialekt.

`Sh` implementuje język poleceń powłoki POSIX.1-2024 z rozszerzeniami, które
zapewnia `dash`, między innymi `local` i `echo -n`. `Bash` implementuje język
bash 5.2 opisany w jego podręczniku. Zachowania różniące `bash` od `bash --posix`
zależą od opcji `posix` polecenia `set -o`; `Sh` startuje z tą opcją włączoną.

<a id="11-command-line"></a>

### 1.1 Wiersz poleceń

Wiersz poleceń powłoki odpowiada powłoce, którą zastępuje:

| Postać | Znaczenie |
|---|---|
| `-c POLECENIE [NAZWA [ARG...]]` | wykonuje `POLECENIE`; `NAZWA` staje się `$0`, a słowa `ARG` stają się `$1`, `$2`, ... |
| `-s [ARG...]` | czyta polecenia ze standardowego wejścia; słowa są parametrami pozycyjnymi |
| `SKRYPT [ARG...]` | czyta polecenia z pliku `SKRYPT`; `$0` to `SKRYPT` |
| `-i`, `-l`, `--login` | powłoka interaktywna, powłoka logowania |
| `-e -u -x -n -f -v -C -a -b -h -m -o NAZWA +o NAZWA` | opcje polecenia `set` |
| `-O SHOPT`, `+O SHOPT` | ustawia i czyści opcję `shopt` |
| `--norc`, `--noprofile`, `--posix`, `--rcfile PLIK` | opcje startowe bash |
| `--version`, `--help` | wypisuje tekst i kończy ze statusem 0 |
| `--` | koniec opcji |

Nieznana opcja kończy powłokę ze statusem 2 i komunikatem
`NAZWA: -X: invalid option`, po którym następuje wiersz użycia; `NAZWA` jest
nazwą programu dialektu.

<a id="2-interface-of-the-crate"></a>

## 2. Interfejs modułu

Interfejs jest jedyną częścią modułu, której używają inne moduły. Nie zależy
od innych modułów obszaru roboczego.

| Element | Przeznaczenie |
|---|---|
| `Dialect` | `Sh` lub `Bash`; `as_str()` zwraca `sh` lub `bash`; `from_program_name(&str)` wybiera dialekt z `argv[0]`; `compat_label()` zwraca `compat: sh` lub `compat: bash` |
| `Source` | tekst do wykonania: `Command(String)` dla `-c`, `Script(PathBuf)` dla pliku, `Stdin` dla `-s` |
| `Request` | `dialect`, `source`, `arg0`, `args`, `cwd`, `env`, `stdin`, `options` |
| `Outcome` | `status` (status wyjścia), `stdout`, `stderr` (przechwycone bajty), `dialect` |
| `ShellOptions` | początkowy stan `set -e -u -x -f -C -o pipefail` i `shopt` |
| `ParseError` | błąd składni z wierszem, kolumną i komunikatem dialektu |
| `parse(source, dialect)` | parsuje kompletny tekst do drzewa składni bez wykonania; używane przez `-n` |
| `execute(request)` | wykonuje żądanie w rozwidlonym procesie, z katalogiem roboczym i środowiskiem żądania, i przechwytuje wyjście |
| `execute_in_process(request)` | wykonuje żądanie w bieżącym procesie na jego standardowych deskryptorach; zwraca status wyjścia |
| `run(invocation)` | punkt wejścia kontraktu interpreterów: przyjmuje `nurt_interp_host::Invocation`, czyta wiersz poleceń powłoki z sekcji 1.1 z `invocation.args`, wybiera dialekt według `invocation.personality`, używa `invocation.program` dla `$0` i powłoki logowania i zwraca status wyjścia procesu |

`execute` izoluje wywołującego: katalog roboczy, środowisko, zmienne, pułapki i
`exit` skryptu nie docierają do procesu wywołującego. Wywołujący nie może
trzymać blokady, której mógłby potrzebować proces potomny; wiersz poleceń Nurt
wywołuje `run` w stanie jednowątkowym.

<a id="21-parser-and-syntax-tree"></a>

### 2.1 Parser i drzewo składni

`parse(source, dialect)` czyta kompletny tekst. `Parser::new(source, dialect)`
czyta przyrostowo: `next_line()` zwraca elementy jednego wiersza poleceń albo
całego polecenia złożonego, które wiersz rozpoczyna, a na końcu tekstu zwraca
`None`. Interpreter definiuje alias lub funkcję z jednego wiersza, zanim zażąda
następnego, dzięki czemu definicja obowiązuje w kolejnych wierszach tak jak w
bash. `Parser::set_aliases` podaje aliasy, które parser rozwija w miejscu nazwy
polecenia; nazwa nie jest rozwijana ponownie wewnątrz własnego rozwinięcia.

Drzewem składni jest publiczny moduł `ast`. Słowo jest listą części, z których
każda jest tekstem niecytowanym, tekstem w apostrofach, znakiem poprzedzonym
ukośnikiem, tekstem `$'...'`, częściami w cudzysłowach, rozwinięciem parametru,
podstawieniem polecenia, rozwinięciem arytmetycznym, podstawieniem procesu albo
przedrostkiem tyldy. Parser nie oblicza rozwinięć. Treść dokumentu wbudowanego
jest przechowywana w przekierowaniu i uzupełniana po przeczytaniu wierszy
następujących po wierszu polecenia. Głębokość zagnieżdżonych konstrukcji jest
ograniczona do 256; głębszy tekst jest błędem składni.

Błędem parsera jest `ParseError` z wierszem, kolumną i komunikatem bash
(``syntax error near unexpected token `X'``, `syntax error: unexpected end of file`,
``unexpected EOF while looking for matching `"'``). Pole `incomplete` ma wartość
prawda, gdy dalszy tekst mógłby dokończyć konstrukcję.

<a id="22-report-marker"></a>

### 2.2 Oznaczenie w raporcie

Raport Nurt dla wykonania przez ten interpreter zawiera notatkę `compat: sh`
lub `compat: bash` (`Dialect::compat_label`). Wykonanie przez tłumacza z
modułu `nurt-correct` nie zawiera takiej notatki.

<a id="3-language"></a>

## 3. Język

<a id="31-lexical-rules"></a>

### 3.1 Reguły leksykalne

Znaki, cytowanie (`\`, `'...'`, `"..."`, a w bash `$'...'` i `$"..."`),
komentarze, łączenie wierszy, operatory i słowa zastrzeżone odpowiadają
sekcjom 2.3–2.5 normy POSIX. Dokumenty wbudowane (`<<`, `<<-`, ogranicznik
cytowany i niecytowany) są czytane po wierszu, który je wskazuje, także gdy jest
ich kilka w jednym wierszu i wewnątrz `$( ... )`. Rozwinięcie aliasów następuje
w chwili czytania polecenia: skrypt jest parsowany i wykonywany po jednym
kompletnym poleceniu, więc alias, funkcja lub `shopt -s extglob` zdefiniowane
w jednym wierszu obowiązują w kolejnych wierszach.

Błąd składni jest zgłaszany tak, jak zgłaszają go bash i dash
(``NAZWA: line N: syntax error near unexpected token `X'``) i kończy powłokę
nieinteraktywną ze statusem 2; polecenia poprzedzające błąd zostały już
wykonane.

<a id="32-commands"></a>

### 3.2 Polecenia

| Konstrukcja | Dialekty |
|---|---|
| polecenie proste z przypisaniami i przekierowaniami | oba |
| potok `a \| b`, negacja `! a`, `time` | oba |
| potok ze standardowym błędem `a \|& b` | bash |
| listy `;`, `&`, `&&`, `\|\|`, nowe wiersze | oba |
| grupa `{ ...; }`, podpowłoka `( ... )` | oba |
| `if`, `elif`, `else`, `while`, `until`, `for ... in`, `case` | oba |
| `for (( ; ; ))`, `select`, `[[ ... ]]`, `(( ... ))` | bash |
| zakończenia `case` `;;`, `;&`, `;;&` | `;;` w obu, `;&` i `;;&` w bash |
| funkcja `nazwa() polecenie_złożone` | oba |
| funkcja `function nazwa [()] polecenie_złożone` | bash |
| `coproc [NAZWA] polecenie` | bash |

<a id="33-words-and-expansions"></a>

### 3.3 Słowa i rozwinięcia

Kolejność jest taka, jak w sekcji 2.6 normy POSIX i w podręczniku bash:
rozwinięcie nawiasów klamrowych (bash), rozwinięcie tyldy, rozwinięcie
parametrów, podstawienie poleceń, rozwinięcie arytmetyczne i podstawienie
procesów (bash), dzielenie słów według `IFS`, rozwinięcie nazw plików, usunięcie
cudzysłowów.

| Rozwinięcie | Postacie |
|---|---|
| parametry | `$nazwa`, `${nazwa}`, `${#nazwa}`, `${nazwa:-w}`, `${nazwa-w}`, `${nazwa:=w}`, `${nazwa=w}`, `${nazwa:?w}`, `${nazwa?w}`, `${nazwa:+w}`, `${nazwa+w}`, `${nazwa#p}`, `${nazwa##p}`, `${nazwa%p}`, `${nazwa%%p}` |
| postacie parametrów bash | `${nazwa/p/r}`, `${nazwa//p/r}`, `${nazwa/#p/r}`, `${nazwa/%p/r}`, `${nazwa:o}`, `${nazwa:o:l}`, `${nazwa^}`, `${nazwa^^}`, `${nazwa,}`, `${nazwa,,}`, `${!nazwa}`, `${!prefiks*}`, `${!prefiks@}`, `${!nazwa[@]}`, `${nazwa@Q}`, `${nazwa@E}`, `${nazwa@P}`, `${nazwa@A}`, `${nazwa@a}`, `${nazwa@U}`, `${nazwa@L}`, `${nazwa@u}`, `${nazwa@K}`, `${nazwa@k}` |
| tablice (bash) | tablice indeksowane i asocjacyjne; `nazwa=(...)`, `nazwa+=(...)`, `nazwa[i]=v`, `${nazwa[i]}`, `${nazwa[@]}`, `${nazwa[*]}`, `${#nazwa[@]}`, `${!nazwa[@]}`, `${nazwa[@]:o:l}` |
| parametry specjalne | `$@ $* $# $? $- $$ $! $0 $_` i parametry pozycyjne `$1`..`${N}` |
| podstawienie poleceń | `$( ... )` i `` `...` ``; końcowe znaki nowego wiersza są usuwane |
| arytmetyka | `$(( ... ))` i `(( ... ))` z operatorami C, `**`, operatorami przypisania, `?:`, `,`, przedrostkowym i przyrostkowym `++` i `--`, stałymi `0x..`, `0..` i `podstawa#cyfry`, zmiennymi po nazwie z `$` i bez `$`, elementami tablic; 64-bitowe liczby ze znakiem z zawijaniem |
| rozwinięcie nawiasów klamrowych | `{a,b}`, `{1..10}`, `{a..e}`, `{01..10}`, `{1..10..2}`, zagnieżdżenia i przedrostki (bash) |
| tylda | `~`, `~użytkownik`, `~+`, `~-`, oraz po `:` i `=` w przypisaniach |
| podstawienie procesów | `<( ... )` i `>( ... )` przez potok i `/dev/fd/N` (bash) |
| rozwinięcie nazw plików | `*`, `?`, `[...]` z klasami, zakresami, negacją przez `!` i `^`; z `shopt -s extglob`: `?(p)`, `*(p)`, `+(p)`, `@(p)`, `!(p)`; `nullglob`, `failglob`, `dotglob`, `nocaseglob`, `globstar`, `GLOBIGNORE` |
| dzielenie słów | reguły `IFS` z sekcji 2.6.5 normy POSIX: białe znaki w `IFS` zlewają się, pozostałe znaki rozdzielają po jednym polu |

<a id="34-redirections"></a>

### 3.4 Przekierowania

`<`, `>`, `>|`, `>>`, `<>`, `n<&m`, `n>&m`, `n<&-`, `n>&-`, `n>&m-` (bash),
`&>`, `&>>`, `>&` słowo (bash), `<<`, `<<-`, `<<<` (bash). Numer deskryptora
przed operatorem albo `{nazwa}` przed operatorem (bash), które przydziela
deskryptor o numerze co najmniej 10. `/dev/stdin`, `/dev/stdout`, `/dev/stderr`,
`/dev/fd/N` są prawdziwymi plikami; `/dev/tcp/HOST/PORT` i `/dev/udp/HOST/PORT`
otwierają gniazdo (bash). Przy `set -C` (`noclobber`) `>` odmawia nadpisania
istniejącego pliku zwykłego.

<a id="35-builtin-commands"></a>

### 3.5 Polecenia wbudowane

Wbudowane polecenia specjalne POSIX: `: . break continue eval exec exit export
readonly return set shift times trap unset`.

Zwykłe polecenia wbudowane obu dialektów: `alias bg cd command false fc fg
getopts hash jobs kill pwd read true type ulimit umask unalias wait echo printf
test [ local`.

Polecenia wbudowane wyłącznie dialektu `Bash`: `builtin caller compgen complete
declare typeset dirs disown enable help history let logout mapfile readarray
popd pushd shopt source suspend bind`.

Każde polecenie wbudowane odtwarza opcje, format wyjścia, komunikaty
diagnostyczne i status wyjścia bash 5.2 (dash dla `Sh` tam, gdzie oba się
różnią). Polecenie wbudowane, które Nurt ma natywnie jako polecenie (`pwd`,
`echo`, `test`, operacje na plikach), korzysta z silnika Nurt tylko tam, gdzie
wynik jest identyczny.

<a id="36-variables"></a>

### 3.6 Zmienne

Zmienne skalarne, tablice indeksowane i tablice asocjacyjne z atrybutami
`export`, `readonly`, `integer` (`-i`), `lowercase` (`-l`), `uppercase` (`-u`),
`capitalize` (`-c`), `nameref` (`-n`), `trace` (`-t`). Funkcje mają zasięg
dynamiczny dla `local`. Przypisanie przedrostkowe (`ZMIENNA=wartość polecenie`)
jest widoczne tylko dla polecenia. Zmienne bash utrzymywane przez interpreter:
`BASH`, `BASHPID`, `BASH_ALIASES`, `BASH_ARGC`, `BASH_ARGV`, `BASH_CMDS`,
`BASH_COMMAND`, `BASH_LINENO`, `BASH_SOURCE`, `BASH_SUBSHELL`, `BASH_VERSINFO`,
`BASH_VERSION`, `COMP_WORDS`, `DIRSTACK`, `EPOCHREALTIME`, `EPOCHSECONDS`,
`EUID`, `FUNCNAME`, `GROUPS`, `HISTCMD`, `HOSTNAME`, `HOSTTYPE`, `LINENO`,
`MACHTYPE`, `OLDPWD`, `OPTARG`, `OPTIND`, `OPTERR`, `OSTYPE`, `PIPESTATUS`,
`PPID`, `PWD`, `RANDOM`, `SECONDS`, `SHELLOPTS`, `BASHOPTS`, `SHLVL`, `UID`,
`REPLY`, `IFS`, `PATH`, `HOME`, `PS1`..`PS4`, `PROMPT_COMMAND`, `TIMEFORMAT`,
`TMOUT`.

<a id="37-options"></a>

### 3.7 Opcje

`set -o`: `allexport`, `braceexpand`, `emacs`, `errexit`, `errtrace`,
`functrace`, `hashall`, `histexpand`, `history`, `ignoreeof`, `interactive-comments`,
`keyword`, `monitor`, `noclobber`, `noexec`, `noglob`, `nolog`, `notify`,
`nounset`, `onecmd`, `physical`, `pipefail`, `posix`, `privileged`, `verbose`,
`vi`, `xtrace`. `shopt`: `assoc_expand_once`, `autocd`, `cdable_vars`,
`cdspell`, `checkhash`, `checkjobs`, `checkwinsize`, `cmdhist`, `compat31` do
`compat52`, `dirspell`, `dotglob`, `execfail`, `expand_aliases`, `extdebug`,
`extglob`, `extquote`, `failglob`, `force_fignore`, `globasciiranges`,
`globskipdots`, `globstar`, `gnu_errfmt`, `histappend`, `histreedit`,
`histverify`, `hostcomplete`, `huponexit`, `inherit_errexit`,
`interactive_comments`, `lastpipe`, `lithist`, `localvar_inherit`,
`localvar_unset`, `login_shell`, `mailwarn`, `no_empty_cmd_completion`,
`nocaseglob`, `nocasematch`, `noexpand_translation`, `nullglob`, `patsub_replacement`,
`progcomp`, `progcomp_alias`, `promptvars`, `restricted_shell`, `shift_verbose`,
`sourcepath`, `varredir_close`, `xpg_echo`. Opcja, która nie ma skutku w
interpreterze nieinteraktywnym, jest przyjmowana, zapamiętywana i raportowana
przez `shopt -p`.

<a id="38-exit-statuses-and-traps"></a>

### 3.8 Statusy wyjścia i pułapki

`$?` odpowiada normie POSIX: 0 sukces; od 1 do 125 niepowodzenie polecenia;
126 znaleziony plik, którego nie można wykonać; 127 nie znaleziono polecenia;
128+N zakończenie sygnałem N; 2 błąd składni i niewłaściwe użycie polecenia
wbudowanego. `set -e` stosuje reguły POSIX (w bash także `inherit_errexit`).
`trap` obsługuje `EXIT`, `ERR`, `DEBUG`, `RETURN` i każdy sygnał; pułapka
sygnału jest wykonywana między dwoma poleceniami oraz po przerwanym poleceniu
pierwszoplanowym.

<a id="39-job-control"></a>

### 3.9 Sterowanie zadaniami

Przy `set -m` (domyślnie w powłoce interaktywnej) każdy potok działa we własnej
grupie procesów, terminal jest przekazywany grupie pierwszoplanowej, działają
`jobs`, `fg`, `bg`, `wait`, `kill %N`, `disown` i `suspend`, a powłoka wypisuje
status zakończonych zadań. Bez tej opcji polecenie w tle (`&`) działa w grupie
procesów powłoki, ze standardowym wejściem z `/dev/null`, a `wait` czeka na nie.

`wait %N` i `wait PID` usuwają tylko zadanie, które wskazują; inne zadanie, które
zakończyło się w tym czasie, pozostaje, a późniejsze `wait` zwraca jego status.
`wait PID` zwraca status zakończonego procesu ponownie, dopóki `wait` bez
argumentów nie usunie zapamiętanych statusów. Nowe zadanie otrzymuje numer
następny po numerze ostatniego zadania w tabeli. Gdy bieżące zadanie opuszcza
tabelę, jego miejsce zajmuje ostatnie zadanie zatrzymane, a gdy takiego nie ma,
ostatnie działające. `jobs` opisuje zadanie zakończone sygnałem słowami tego
sygnału, na przykład `Terminated`.

<a id="310-interactive-shell"></a>

### 3.10 Powłoka interaktywna

Powłoka jest interaktywna z opcją `-i` albo gdy czyta polecenia ze standardowego
wejścia, a standardowe wejście i standardowy strumień błędów są terminalami.
Powłoka interaktywna ignoruje `SIGINT`, `SIGQUIT`, `SIGTERM`, `SIGTSTP`,
`SIGTTIN` i `SIGTTOU`, zostaje liderem swojej grupy procesów, przejmuje terminal
i włącza `set -m`; uruchamiane przez nią procesy dostają domyślną obsługę tych
sygnałów. Pliki startowe czyta w kolejności właściwej dla dialektu:

| Powłoka | Powłoka logowania | Inna powłoka interaktywna | Powłoka nieinteraktywna |
| --- | --- | --- | --- |
| `bash` | `/etc/profile`, potem pierwszy z `~/.bash_profile`, `~/.bash_login`, `~/.profile` | `/etc/bash.bashrc`, `~/.bashrc` (albo plik z `--rcfile`) | plik wskazany przez `BASH_ENV` |
| `sh` | `/etc/profile`, `~/.profile` | plik wskazany przez `ENV` | brak |

`--noprofile` pomija pliki profilu powłoki logowania, a `--norc` pomija plik
startowy interaktywnego bash. `bash` włącza w powłoce interaktywnej
`expand_aliases` i `histexpand`.

Na terminalu edytor wiersza (reedline) czyta każdy wiersz w trybie edycji w
stylu Emacsa, z plikiem historii (`HISTFILE`, domyślnie `~/.bash_history` dla
bash i `~/.sh_history` dla sh, `HISTSIZE` wierszy, domyślnie 500) i
uzupełnianiem klawiszem `Tab` dla nazw poleceń (builtiny, funkcje, aliasy,
słowa kluczowe i pliki wykonywalne z `PATH`), zmiennych po `$`, słów
specyfikacji zapisanych przez `complete` oraz nazw plików. Bez terminala
zachęta jest zapisywana na standardowym strumieniu błędów, a wiersz jest czytany
bez edytora.

Przed każdą zachętą powłoka zgłasza zadania, które się zakończyły lub zostały
zatrzymane, uruchamia `PROMPT_COMMAND` i oczekujące pułapki oraz rozwija `PS1`
(sekwencje z ukośnikiem `\u \h \H \w \W \s \v \V \$ \! \# \j \l \t \T \@ \A \d
\D{format} \n \r \e \a \[ \] \nnn \\`, a potem rozwinięcia parametrów, poleceń i
arytmetyczne, gdy `promptvars` jest włączone). Wiersz niedokończony (otwarty
cudzysłów, polecenie złożone lub here-document, albo ukośnik na końcu) jest
kontynuowany po `PS2`. `Ctrl-C` porzuca wiersz ze statusem 130, `Ctrl-D` w
pustym wierszu kończy powłokę po wypisaniu `exit` (`logout` w powłoce logowania),
chyba że włączono `ignoreeof`. Przy włączonym `histexpand` odwołania `!!`, `!$`,
`!^`, `!*`, `!n`, `!-n`, `!prefix` i `^old^new` wskazują wiersze wpisane w
sesji; rozwinięty wiersz jest wypisywany przed wykonaniem.

<a id="4-process-model"></a>

## 4. Model procesów

Programy zewnętrzne są uruchamiane przez `fork` i `execve` w systemach Unix po
ustawieniu w procesie potomnym przekierowań polecenia. Program jest szukany
według `PATH` z tablicą skrótów; plik bez wiersza `#!`, odrzucony przez `execve`
z błędem `ENOEXEC`, jest wykonywany przez ten interpreter w podpowłoce z
dialektem wywołującego. Podpowłoka `( ... )`, podstawienie poleceń, element
potoku, podstawienie procesu i polecenie asynchroniczne działają w
rozwidlonej kopii interpretera. Polecenia wbudowane działają w procesie powłoki,
chyba że są elementem potoku. W podpowłoce, w elemencie potoku, w poleceniu
asynchronicznym i w treści funkcji `break` i `continue` nie widzą pętli
wywołującego i wypisują ``only meaningful in a `for', `while', or `until' loop``;
podstawienie poleceń i podstawienie procesu zachowują pętle powłoki, więc
`break` i `continue` kończą ich polecenia bez komunikatu.

Ciągi znaków są tekstem Unicode (UTF-8). Bajt, który nie należy do poprawnej
sekwencji UTF-8, liczy się jako jeden znak i zachowuje swoją wartość: skrypt,
słowo, zmienna, nazwa pliku, wejście `read` i `mapfile`, wyjście podstawienia
polecenia oraz środowisko i argumenty programów zewnętrznych opuszczają
interpreter z tymi samymi bajtami, z którymi do niego weszły. `printf %q`,
`${name@Q}` i `declare -p` zapisują taki bajt jako sekwencję ósemkową w `$'...'`.

Interpreter działa w systemach Unix. W systemie Windows moduł udostępnia
parser i `parse`; `execute`, `execute_in_process` i `run` zgłaszają, że
interpreter wymaga systemu Unix, i zwracają status 1, a `nurt -c` nadal tłumaczy
wiersze przez `nurt-correct`. Interpretery plików `.bat`, `.cmd` i `.ps1` są
odrębnymi pakietami wydania.

<a id="5-conformance"></a>

## 5. Zgodność

Zgodność jest mierzona testami specyfikacji projektu Oils
(`oils-for-unix/oils`, katalog `spec`, licencja Apache-2.0) oraz własnymi
przypadkami modułu. Uruchamiacz każdego przypadku wykonuje przypadek powłoką
wzorcową na maszynie (`bash` dla `Bash`, `dash` dla `Sh`) i programem `nurt` jako
ten sam dialekt, po czym porównuje standardowe wyjście, standardowy błąd i status
wyjścia. Wynikiem jest odsetek przypadków zaliczonych dla dialektu i dla grupy,
zapisany w pliku raportu programu uruchamiającego (`--report`; repozytorium nie przechowuje raportu). Źródła Oils nie są kopiowane do
repozytorium: `tools/shcompat/fetch-oils.sh` pobiera przypięte wydanie i
sprawdza jego sumę SHA-256. Liczby przypadków i odsetek z ostatniego uruchomienia
są podane w opisie żądania scalenia.

Uruchamiaczem jest `tools/shcompat/spec_runner.py`. Czyta pliki specyfikacji
(przypadki `####`, `## stdout:`, bloki `## STDOUT:`, formy `-json`,
`## status:` i wiersze z kwalifikatorem `OK`, `BUG` i `N-I` dla powłoki), podaje
każdy przypadek na standardowe wejście powłoki w nowym katalogu i stosuje
oczekiwania według etykiety powłoki: `bash` dla `nurt bash`, `dash` dla
`nurt sh`. Programy pomocnicze z `spec/bin` działają z `python3`. Plik liczy się
dla powłoki tylko wtedy, gdy jego wiersz `compare_shells` wymienia etykietę.
Raport podaje dla każdego dialektu trzy wskaźniki: przypadki zaliczone,
przypadki zaliczone wśród tych, które zalicza powłoka wzorcowa, oraz przypadki,
w których wyjście i status są takie same jak u powłoki wzorcowej.
`tools/shcompat/run-conformance.sh --nurt ŚCIEŻKA` pobiera wydanie, uruchamia
testy specyfikacji, zapisuje raport i uruchamia scenariusze integracyjne z
`tests/shcompat/integration`:

| Scenariusz | Sprawdzenie |
|---|---|
| `initramfs-tools.sh` | każdy skrypt initramfs-tools daje się wczytać (`-n`); jako root `mkinitramfs` buduje obraz, którego lista plików jest równa liście obrazu zbudowanego pod dash |
| `dpkg-scripts.sh` | każdy skrypt `preinst`, `postinst`, `prerm`, `postrm` i `config` w `/var/lib/dpkg/info` jest przyjęty z `-n` dokładnie wtedy, gdy przyjmuje go powłoka wzorcowa |
| `rustup-init.sh` | `rustup-init.sh --help` wypisuje ten sam tekst i status co pod dash |
| `configure.sh` | skrypt `configure` wygenerowany przez autoconf działa pod `sh` i `bash` (także jako `CONFIG_SHELL`), a program zbudowany przez `make` z jego wyniku działa |

Scenariuszem odbioru decyzji D2 i D8 jest skrypt
`tools/shcompat/debian-acceptance.sh`. Na maszynie Debian 13, którą można
zniszczyć, jego faza `install` buduje pakiet `nurt-shell-accept` (zapewnia
`bash` i `dash`, jest z nimi w konflikcie i dowiązuje `sh`, `bash`, `rbash` i
`dash` do `nurt`), tak że apt usuwa pakiety `bash` i `dash`; po restarcie faza
`verify` sprawdza dowiązania, język, logowanie przez `su` i `ssh`, instalację,
reinstalację i usunięcie przez apt, `systemctl restart`, jednostkę systemd i
zadanie crona uruchamiające `/bin/sh`, `make`, hooki `git` w sh i bash,
`update-initramfs -u`, powłokę interaktywną na terminalu oraz cztery scenariusze
integracyjne; faza `restore` instaluje `bash` i `dash` ponownie.

Celem jest pełna zgodność z `bash` dla konstrukcji używanych przez skrypty
systemu, skrypty opiekuna pakietów `dpkg` i `rpm`, `initramfs-tools`, `make`,
hooki `git`, pliki CI oraz instalatory `rustup-init.sh` i `nvm install.sh`.

<a id="6-differences-from-bash"></a>

## 6. Różnice względem bash

| Obszar | Zachowanie |
|---|---|
| `bind`, `complete`, `compgen` | `compgen -W`, `-A`, `-f`, `-d`, `-c`, `-v`, `-b`, `-k`, `-u`, `-g`, `-j`, `-s`, `-a`, `-e`, `-S`, `-P` oraz `complete -p`, `-r`, `-F` zapamiętują i raportują specyfikacje; programowalne uzupełnianie w edytorze interaktywnym korzysta z nich |
| `enable -f`, ładowalne polecenia wbudowane | biblioteki współdzielone zbudowane dla bash 5.3 są ładowane w systemach Linux i macOS; `enable -d` je usuwa; plik wykonywalny bez linkera dynamicznego zwraca status 1 z komunikatem `cannot open shared object` |
| powłoka z ograniczeniami `rbash`, `-r` | opcja ustawia `restricted_shell` i egzekwuje ograniczenia bash |
| tłumaczenia przez `$"..."` | ciąg jest używany bez zmian (brak katalogów komunikatów) |

<a id="7-log-and-undo"></a>

## 7. Dziennik i cofanie

Domyślnie `nurt sh` i `nurt bash` zapisują plik skryptu albo wiersz poleceń
(`-c`) jako jeden wpis dziennika, więc jedno `nurt undo` przywraca pliki, które
skrypt zmienił. Powłoka działa w procesie, który uruchomił wywołujący: jej
standardowe deskryptory, terminal, grupa procesów, sygnały i kod wyjścia są
takie jak u wywołującego, a powłoka zakończona sygnałem daje kod wyjścia 128 i
numer sygnału. Wpis prowadzi proces rejestrujący, ukryte uruchomienie pliku
wykonywalnego (`nurt shell-recorder`) we własnej grupie procesów, który trzyma
jeden koniec połączonego gniazda; interpreter trzyma drugi. Rozwidlona kopia
interpretera nie używa gniazda.

Interpreter wywołuje obserwatora hosta przed każdym krokiem, który może zmienić
plik, i idzie dalej dopiero po odpowiedzi rejestrującego:

| Krok | Co robi rejestrujący |
|---|---|
| przekierowanie otwiera plik do zapisu (`>`, `>|`, `>>`, `<>`, `&>`) | zachowuje poprzednią treść pliku, gdy leży poza skanowanymi katalogami albo pod nazwą pomijaną przez skan; wcześniej skanuje, jeśli jeszcze nie skanował |
| startuje program spoza listy programów, które nie mogą pisać (`echo`, `cat`, `grep`, `wc`, `head`, `tail`, `test` i podobne są na liście) | wcześniej skanuje, jeśli jeszcze nie skanował; dla `rm`, `rmdir`, `unlink`, `touch`, `mkdir`, `chmod`, `chown`, `chgrp`, `truncate`, `shred`, `tee`, `mv`, `ln`, `install`, `patch`, `cp` (jego ostatni operand), `sed -i` i `perl -i` (pliki) oraz `dd` (`of=`) zachowuje poprzednią treść nazwanych plików leżących poza skanowanymi katalogami albo pod nazwą pomijaną przez skan |
| rozwidlana jest kopia interpretera (podpowłoka, element potoku, podstawienie polecenia lub procesu, lista asynchroniczna) | wcześniej skanuje, jeśli jeszcze nie skanował, i zachowuje katalog roboczy, gdy leży poza skanowanymi katalogami |
| proces staje się programem w miejscu (`exec`) | to samo co dla programu; wpis jest zamykany, gdy ten proces się kończy |

Skan jest wykonywany raz, przed pierwszym krokiem, który go wymaga. Obejmuje
katalog roboczy i katalogi zmiennej `NURT_SHELL_WATCH` (łączone tak jak `PATH`;
istniejące katalogi bezwzględne), z ograniczeniami automatycznego wykrywania w
`run`: katalog z ponad 200 000 wpisów albo skan dłuższy niż 3 s pomija skan,
zawęża zapis do plików, które skrypt nazywa, i mówi o tym jednym wierszem na
standardowym wyjściu błędów. Skrypt, który uruchamia tylko programy niemogące
pisać, niczego nie skanuje i nie uruchamia procesu rejestrującego. Po
zakończeniu skryptu interpreter czeka do `NURT_SHELL_SETTLE_MS` (domyślnie
`2000`) na potomków zostawionych w tle, zanim poprosi rejestrującego o
zamknięcie wpisu.

Zapis jest wyłączony, gdy zmienna `NURT_SHELL_TRASH` ma wartość `off` albo klucz
`run.shell_undo` ma wartość `false`. Powłoka działa bez zapisu, gdy jest
interaktywna (`-i`, `-s` albo brak skryptu i `-c`), wypisuje wersję albo pomoc,
gdy przebieg programu Nurt albo zapisywany skrypt już obserwuje katalog roboczy
(`NURT_RUN_WATCH`) i gdy argument nie jest tekstem Unicode. Dowiązanie `sh`,
`bash`, `dash` albo `ash` do pliku wykonywalnego jest zapisywane tak jak
`nurt bash`. Wyjątkiem jest powłoka systemu: gdy samo `/bin/sh` albo `/bin/bash`
jest tym plikiem, przechodzi przez nie każdy wiersz poleceń każdego programu,
więc powłoka uruchomiona inaczej niż jako `nurt` jest wtedy zapisywana tylko przy
`NURT_SHELL_TRASH=on`. Programy uruchamiane przez zapisywany skrypt dostają
`NURT_RUN_WATCH` ze skanowanymi katalogami, dzięki czemu interpreter Nurta wśród
nich nie dodaje własnego wpisu. Proces
rejestrujący, który nie wystartuje albo się zakończy, nigdy nie zatrzymuje
skryptu: skrypt działa dalej, a jeden wiersz na standardowym wyjściu błędów
mówi, że `nurt undo` nie przywraca wszystkich jego zmian. Skrypt, który
powłoka zakończyła sygnałem albo który zastąpił `exec`, jest zamykany, gdy jego
proces zniknie.

Każdy interpreter uruchomiony przez `nurt` (`nurt bash`, `nurt sh`, `nurt cmd`,
`nurt pwsh`, `nurt node`, `nurt npm`, `nurt npx`) zapisuje w faktach sesji swój
wiersz polecenia i chwilę startu. Gdy skrypt nie zostawia wpisu w dzienniku, bo
niczego nie zmienił albo jego zmiany nie zostały zapisane, `nurt undo` bez
numeru kończy się `E_LOG_NOOP` i podaje numer wcześniejszej operacji, zamiast ją
cofnąć.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
