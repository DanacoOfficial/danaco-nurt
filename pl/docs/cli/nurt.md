<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/cli/nurt.md -->
<!-- Responsibility:   Reference of the `nurt` executable: invocation, interactive session and the protocol servers that it hosts. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="nurt"></a>

# nurt

Plik wykonywalny `nurt` uruchamia programy języka, oferuje sesję interaktywną i hostuje serwery protokołów.

<a id="invocation"></a>

## Wywołanie

```
nurt [OPTIONS] <program>
nurt <subcommand> [arguments]
nurt <subcommand> -h | --help
nurt -V | --version | -h | --help
nurt -c <program> [name: value ...]
nurt [-l | --login] [-i]
nurt - | nurt <file.nurt> [name: value | flag ...]
```

Pierwszy argument wybiera podpolecenie tylko wtedy, gdy jest dokładnie równy nazwie podpolecenia. Każdy inny pierwszy argument rozpoczyna program języka, a wszystkie argumenty są łączone pojedynczymi spacjami w tekst programu. `nurt exec` jest zawsze jednoznaczne. Nazwy rozróżniają wielkość liter; argument w cudzysłowie lub z otaczającym białym znakiem jest programem.

Bez argumentów plik wykonywalny uruchamia sesję interaktywną.

Pierwszy argument będący `-c`, `-l`, `--login`, `-i`, `--posix`, `-` albo grupą liter `l`, `i` i `c` po jednym myślniku (`-lc`) wywołuje plik wykonywalny jako powłokę; zob. [Wejście powłoki](#shell-entry). Pierwszy argument będący istniejącym plikiem z rozszerzeniem `.nurt` uruchamia ten plik, a pozostałe argumenty są jego parametrami, tak jak w `nurt run`, więc plik wykonywalny zaczynający się od `#!/usr/bin/env nurt` działa, gdy uruchamia go jądro.

Plik wykonywalny jest także interpreterem zgodności dla `sh`, `bash`, `cmd`, `pwsh`, `node`, `npm` i `npx`; zob. [Interpretery zgodności](#compatibility-interpreters). Gdy uruchamia się pod jedną z tych nazw albo gdy zmienna `NURT_PERSONALITY` ma jedną z nich za wartość, uruchamia ten interpreter zamiast języka. Nazwy `sh`, `dash`, `ash` i `bash` uruchamiają interpreter, gdy kompilacja go zawiera (funkcja `sh`); kompilacja bez niego odpowiada na nie wejściem powłoki opisanym wyżej.

Powłoka usuwa własne cudzysłowy, zanim uruchomi program, więc tekst języka wymaga cudzysłowów, które dotrą do programu. W PowerShellu napisz `nurt find '"C:/logs"'`. Windows PowerShell 5.1 usuwa też wewnętrzne cudzysłowy argumentu programu; tam zapisz je z ukośnikiem odwrotnym, `nurt find '\"C:/logs\"'`, albo umieść program w pliku i uruchom go przez `nurt run` lub `nurt script`. Teksty języka przyjmują `/` jako separator ścieżek w każdym systemie, bez znaków ucieczki.

| Opcja | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `-V` | flaga | | Wypisz `nurt <version>`. |
| `--version` | flaga | | Wypisz wersję wraz z danymi kompilacji, prawami autorskimi i licencją. |
| `-h`, `--help` | flaga | | Wypisz sposób użycia. Jako pierwszy argument po nazwie podpolecenia wypisuje sposób użycia tego podpolecenia i kończy działanie z kodem wyjścia 0, bez jego uruchamiania. |

Opcje programu (`--variant`, `--preview`, `--approve`, `--trace`, `--answer`, `--json`, `--format`, `--limit`, `--cursor`, `--verbosity`, `--privilege`, `--as-user`) są przyjmowane przed pierwszym słowem programu, więc `nurt --preview remove ...` jest równoważne `nurt exec --preview remove ...`. Słowa po pierwszym słowie programu należą do programu. Język nie ma opcji z myślnikiem, więc opcja zapisana po programie, jak w `nurt 'evaluate 1' --format=json`, jest odrzucana jako część programu; wiersz poleceń wskazuje wtedy tę opcję na standardowym wyjściu błędów i podaje, że jej miejsce jest przed programem.

<a id="output-and-colour"></a>

## Wyjście i kolor

Wynik jest zapisywany na standardowe wyjście w żądanym formacie. Błędy wiersza poleceń są zapisywane na standardowe wyjście błędów. Błąd języka w `check`, `fmt`, `ast` i `schema` jest zapisywany na standardowe wyjście błędów jako tekst, z wyjątkiem jawnego `--format json` lub `--json`: wtedy jest to dokument JSON na standardowym wyjściu (`{"error": {...}}` oraz `{"diagnostics": [], "error": {...}}` dla `check`, jak w `docs/reference/c-abi.md`), standardowe wyjście błędów pozostaje puste, a kod wyjścia jest taki, jaki błąd ma w postaci tekstowej. Błędy niebędące błędami języka, takie jak nieprawidłowa opcja lub nieczytelny plik, są zawsze zapisywane na standardowe wyjście błędów jako tekst. Kolory podlegają `output.color` (`NURT_COLOR`): przy `auto` kolorowany jest tylko terminal, a zmienna `NO_COLOR` wyłącza kolory. Baner sesji interaktywnej jest zapisywany tylko na terminal interaktywny.

<a id="compatibility-interpreters"></a>

## Interpretery zgodności

Po zainstalowaniu Nurt programy `pwsh`, `cmd` i `node`, a w systemach Linux i macOS także `bash` i `sh`, można usunąć z maszyny: Nurt wykonuje skrypty i polecenia napisane dla nich. Kompilacja dla systemu Windows nie ma interpretera `sh` i `bash`. Jeden plik wykonywalny zawiera wszystkie interpretery; interpreter jest osobowością procesu. Osobowość jest wybierana w tej kolejności:

1. Pierwszy argument, gdy proces startuje jako `nurt`, a argument jest dokładnie równy `sh`, `bash`, `cmd`, `pwsh`, `node`, `npm` lub `npx`: `nurt bash -c "echo hi"` jest równoznaczne z `bash -c "echo hi"`.
2. Zmienna `NURT_PERSONALITY`, gdy jej wartość jest równa jednej z nazw `nurt`, `sh`, `bash`, `cmd`, `pwsh`, `node`, `npm` lub `npx`. Wartość pusta lub nieznana jest pomijana. Zmienna ma pierwszeństwo przed nazwą pliku; Nurt usuwa ją z własnego środowiska, więc programy uruchamiane przez interpreter jej nie dziedziczą.
3. Nazwa pliku argv[0] bez katalogu i bez rozszerzenia, małymi literami: `sh`, `dash` i `ash` wybierają `sh`; `bash` wybiera `bash`; `cmd` wybiera `cmd`; `pwsh`, `powershell` i `pwsh-preview` wybierają `pwsh`; `node` i `nodejs` wybierają `node`; `npm` i `npx` wybierają siebie. Każda inna nazwa, w tym `nurt`, wybiera język. Nazwa jest porównywana z `\` i `/` jako separatorami oraz bez rozróżniania wielkości liter, więc `C:\Windows\System32\CMD.EXE` wybiera `cmd`.

Kod wyjścia procesu jest kodem wyjścia interpretera (`ERRORLEVEL`, `$LASTEXITCODE`, `process.exitCode`, `$?`), bez odwzorowania na kody Nurt. W systemie Windows interpreter otrzymuje także surowy wiersz polecenia procesu (`GetCommandLineW` bez nazwy programu), więc `cmd` i `pwsh` widzą cudzysłowy tak, jak zapisał je wywołujący.

Instalatory rejestrują te nazwy. Archiwa Linux i macOS zawierają dowiązania `sh`, `bash`, `pwsh`, `node`, `npm` i `npx` do `nurt`; instalator Windows, z opcją „Use nurt in place of cmd, PowerShell and Node.js” (domyślnie wyłączoną), tworzy w katalogu Nurt pliki `cmd.exe`, `pwsh.exe`, `powershell.exe`, `node.exe`, `npm.exe` i `npx.exe` (dowiązania twarde albo kopie, gdy katalog leży na innym woluminie), dopisuje katalog na początek `PATH` maszyny i ustawia `ComSpec`. Zob. [Instalacja](../site/installation.md).

`run` korzysta z tych samych interpreterów jako rozwiązania zastępczego (dla `bash`, `sh`, `dash` i `ash` tylko wtedy, gdy `run.denied_shells` ich nie wymienia; domyślnie wymienia): `run ["bash", "-c", "echo hi"]` uruchamia program `bash` z `PATH`, a gdy `PATH` go nie ma, plik wykonywalny Nurt z `NURT_PERSONALITY=bash`. To samo dotyczy `sh`, `cmd`, `pwsh`, `powershell` (interpreter `pwsh`), `node`, `npm` i `npx`. Przy `NURT_PREFER_INTERNAL=1` w środowisku programu kolejność jest odwrócona: interpreter Nurt jest uruchamiany nawet wtedy, gdy `PATH` ma ten program. Nazwa z katalogiem (`./sh`, `/usr/bin/bash`) zawsze uruchamia wskazany plik. Szczegóły opisuje dokumentacja polecenia `run`.

W systemie Windows istnieje też ukryte wejście `nurt cmd-ifeo <image> [arguments]`: wartość debuggera z opcji instalatora „Zastąp cmd.exe wszędzie” sprawia, że Windows uruchamia je zamiast `cmd.exe`; uruchamia ono interpreter `cmd` z `[arguments]`, bez ścieżki obrazu.

<a id="build-features"></a>

## Funkcje kompilacji

Podpolecenia `mcp`, `lsp`, `migrate`, `service` i `log` oraz interpretery zgodności są implementowane przez opcjonalne komponenty. Każdy komponent jest dołączany przez funkcję Cargo modułu `nurt-cli`; kompilacja domyślna dołącza je wszystkie (funkcje domyślne `nurt-cli`); kompilacja z `--no-default-features` nie dołącza żadnego. Podpolecenie, którego komponent nie wchodzi w skład kompilacji, zapisuje na standardowe wyjście błędów `nurt: <subcommand> is not available in this build` i kończy działanie z kodem wyjścia 3. `nurt doctor` wymienia te podpolecenia wraz z funkcją, której każde z nich potrzebuje.

| Funkcja | Dołącza | Podpolecenie |
|---|---|---|
| `mcp` | `nurt-mcp` | `mcp --stdio` |
| `mcp-http` | `nurt-mcp` z transportem HTTP | `mcp --http` |
| `lsp` | `nurt-langserver` | `lsp` |
| `migrate` | `nurt-migrate` | `migrate` |
| `service` | `nurt-service` | `service` |
| `trash` | `nurt-trash` | `trash salvage` |
| `sh` | `nurt-shcompat` | `sh`, `bash` |
| `cmd` | `nurt-cmd` | `cmd` |
| `pwsh` | `nurt-ps` | `pwsh` |
| `node` | `nurt-nodehost`, `nurt-npm` | `node`, `npm`, `npx` |
| `stub` | `nurt-ffi` z zarejestrowanymi odpowiedziami | `serve` (tylko do testów) |
| `native` | ładowanie bibliotek natywnych rozszerzeń, domyślnie wyłączone | brak; polecenia rozszerzeń zainstalowanych z `ext.native = true` |

<a id="shell-entry"></a>

## Wejście powłoki

Inne programy (`login`, `su -`, `sshd`, `make`, `npm`, haki `git`, edytory) wywołują powłokę konta z opcjami `-c`, `-l` i podobnymi. `nurt` je przyjmuje.

| Wywołanie | Znaczenie |
|---|---|
| `nurt -c <program> [name: value ...]` | Wykonuje jeden program i kończy działanie. Ścieżki względne są rozwiązywane względem katalogu procesu (parametr wywołania `base`). Argumenty po programie są wartościami `params` programu. |
| `nurt -l`, `nurt --login` | Powłoka logowania. Na terminalu sesja wczytuje `profile.nurt` systemu i konta przed plikami startowymi. |
| `nurt -i` | Sesja interaktywna, także gdy wejście nie jest terminalem. |
| `nurt -` | Czyta program ze standardowego wejścia i wykonuje go tak jak `nurt script -`. Bez terminala i bez argumentów plik wykonywalny robi to samo. |
| `nurt --posix` | Oznacza plik wykonywalny jako zastępnik powłoki systemu: plik niebędący programem języka jest tekstem powłoki. |

Opcje można grupować (`-lc`). Nazwa, pod którą uruchomiono plik wykonywalny, również wybiera tryb: nazwa zaczynająca się od `-` (`-nurt`, czyli nazwa, jaką `login`, `su -` i `sshd` nadają powłoce konta) dodaje `--login`, a nazwa `sh`, `bash`, `dash` lub `ash` dodaje `--posix`. Jest to wyjątek od reguły, że język nie ma opcji z myślnikiem: opcje powłoki są przyjmowane wyłącznie jako pierwsze argumenty.

`-c` wykonuje wiersz w tej kolejności. Polecenie protokołu (`git-upload-pack`, `git-receive-pack`, `git-upload-archive`, `scp -t`, `scp -f`, `rsync --server`, `sftp-server`) uruchamia swój program ze standardowymi strumieniami powłoki. Wiersz, który silnik przyjmuje, czyli program języka albo tekst w notacji bash tłumaczony przez korektę, jest wykonywany i raportowany. Proste polecenie, którego silnik nie zna, uruchamia swój program bez powłoki ze standardowymi strumieniami. Pozostały tekst powłoki, który nie ma tłumaczenia, wykonuje interpreter basha w tym samym programie, tak jak `nurt bash -c`, a kodem wyjścia jest kod tego wiersza; słowa po wierszu to `$0`, `$1` i kolejne. Program języka z pomyłką zachowuje własny błąd i nigdy nie trafia do tego interpretera. Żaden krok nie uruchamia `/bin/sh`. Przewodnik `login-shell` opisuje ustawienie konta, pliki profilu, pakiety wpisujące `nurt` do `/etc/shells`, powrót do bash i scenariusze kontroli odbiorczej.

Kod wyjścia: kod programu, który się wykonał; dla programu języka zob. `exit-codes.md`.

`cd`, `export`, `unset`, `alias`, `unalias` i `source` zmieniają stan sesji. Z nazwą sesji (`session.id`, zmienna `NURT_SESSION`) zmiany są zachowywane między wywołaniami `-c`: katalog bazowy, zmienne, aliasy i funkcje są zapisywane w pliku konta w katalogu stanu (`shell-sessions/<nazwa>.json`, odczyt tylko dla konta) i wczytywane przez następne wywołanie, które rozwiązuje ścieżki względne względem katalogu ustawionego przez `cd` oraz uruchamia programy startowane bez silnika w tym katalogu i z tymi zmiennymi. Sesja nieużywana przez `session.ttl` (24 godziny) jest zapominana. Bez nazwy sesji wywołanie kończy się uwagą `the change lasts only for this call`.

Przykład:

```
nurt -c 'cd /srv/app && ls'
nurt -lc 'list "/etc" depth: 1'
ssh ann@host 'git-upload-pack /srv/repo.git'
```

<a id="exec"></a>

## `exec`

Uruchamia program podany jako argumenty.

Składnia:

```
nurt exec [--variant a|b|c] [--preview] [--approve] [--trace] [--answer] [--json | --format F] [--limit N]
          [--cursor C] [--verbosity V] [--privilege P] [--as-user NAME] <program>
```

| Parametr | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `--variant` | `a`, `b`, `c` | skonfigurowany wariant | Notacja tekstu programu. |
| `--preview` | flaga | wyłączone | Oblicz skutek bez jego zastosowania. |
| `--approve` | flaga | wyłączone | Zatwierdź polecenie krytyczne albo uruchomienie z podniesionymi uprawnieniami; bez tego zwracany jest plan i błąd `E_APPROVAL_REQUIRED`. Ustawia opcję wywołania `approve: true`; polecenie `erase` jest poleceniem krytycznym i jej wymaga. |
| `--trace` | flaga | wyłączone | Zapisz w wyniku ślad wykonania: wiersz dla każdej instrukcji, gałęzi i iteracji, z numerem wiersza programu (`spec/report.md`, sekcja 2.3). Ustawia opcję wywołania `trace: true`; odpowiednik `set -x` i `Set-PSDebug -Trace 1`. |
| `--answer` | flaga | wyłączone | Umieść na początku tekstu wyniku krótką odpowiedź zdaniami wraz z uruchomionym programem (najwyżej 300 znaków). Ustawia opcję wywołania `answer: true`; program podany jako zdanie w języku naturalnym dostaje odpowiedź bez tej opcji. |
| `--json` | flaga | wyłączone | To samo co `--format json`. |
| `--format` | `text`, `json`, `markdown`, `compact` | `text` | Format wyniku. |
| `--limit` | liczba całkowita od 1 do 5000 | 50 | Rekordy na stronę. |
| `--cursor` | tekst | brak | Odczytaj kolejną stronę wcześniejszego wyniku; nie podaje się programu. |
| `--verbosity` | `quiet`, `normal`, `detailed` | `normal` | Poziom szczegółowości. Wartość `verbose` jest przyjmowana jako `detailed`. |
| `--privilege` | `account`, `elevated`, `auto` | `privilege.default` | Uprawnienia operacji. |
| `--as-user` | nazwa konta | brak | Konto wykonujące operację (Linux i macOS). |

Wynik: wyrenderowany wynik programu; z `--json` dokument odpowiedzi. Kod wyjścia: zob. `exit-codes.md`.

Błędy: błąd języka jest częścią wyniku i ustawia kod wyjścia; nieprawidłowa opcja jest błędem użycia (2).

Przykład:

```
nurt exec --preview remove "/tmp/build/old.log"
```

<a id="program-files-nurt-run"></a>

## Pliki programów: `nurt run`

Uruchamia plik programu z wartościami jego parametrów. Plik jest jednym programem: dozwolonych jest kilka instrukcji, `when`, pętle, `steps` i funkcje; kilka potoków, które zmieniają, zapisuje się za pomocą `steps`. Pierwszy wiersz zaczynający się od `#!` jest ignorowany.

```text
nurt run <file> [name: value | flag ...] [--variant a|b|c] [--preview] [--approve] [--trace] [--answer] [--json | --format F] [--limit N] [--verbosity V] [--privilege P] [--as-user NAME]
nurt run <file> --help
```

Plik deklaruje swoje parametry za pomocą `params { … }` jako pierwszą instrukcję. `name: value` nadaje wartość (dwa argumenty albo `name:value` w jednym); sama nazwa jest flagą typu `bool` i oznacza `true`, a `name: false` oznacza `false`. Wiersz poleceń przekazuje każdą wartość jako tekst, a zadeklarowany typ ją odczytuje (`7` dla `int`, `10mb` dla `size`, `/srv/app` dla `path`). Zanim cokolwiek zostanie uruchomione, silnik sprawdza, czy każdy wymagany parametr ma wartość (`E_MISSING_PARAM`), czy każda nazwa jest zadeklarowana (`E_UNKNOWN_PARAM`, z najbliższą nazwą) i czy każda wartość pasuje do swojego typu (`E_TYPE`); błąd wymienia deklarację. Plik bez `params` nie przyjmuje wartości.

Opcje mogą stać przed `run`, przed plikiem albo po nim: `nurt --approve run f.nurt`, `nurt run --approve f.nurt` i `nurt run f.nurt --approve` to to samo wywołanie. Słowo po `nazwa:` jest zawsze wartością tego parametru, a słowa po `--` nigdy nie są opcjami.

`nurt run <file> --help` wypisuje deklarację z typami i wartościami domyślnymi oraz wiersz użycia:

```text
$ nurt run cleanup.nurt --help
Usage: nurt run cleanup.nurt dir: <path> [days: <int>] [dry: <bool>]

Parameters of cleanup.nurt:
  dir: path
  days: int = 30
  dry: bool = false
```

Kody wyjścia są takie same jak w `exec`. `nurt run` z następującą po nim nazwą kończącą się na `.nurt` uruchamia plik; każde inne `nurt run …` jest programem polecenia `run`.

Przykłady:

```text
nurt run cleanup.nurt dir: /srv/app days: 7 dry
nurt run cleanup.nurt dir: /srv/app --preview
```

<a id="script"></a>

## `script`

Uruchamia plik skryptu. Każdy potok pliku jest osobną operacją. Pierwszy wiersz zaczynający się od `#!` jest ignorowany, więc plik może zaczynać się od `#!/usr/bin/env nurt`.

Składnia:

```
nurt script <file | -> [--preview] [--approve] [--trace] [--answer] [--json | --format F] [--limit N] [--verbosity V] [--privilege P] [--as-user NAME]
```

Plik `-` jest standardowym wejściem. Opcje są takie same jak w `exec`.

Błędy: nieczytelny plik kończy się kodem wyjścia 1.

Przykład:

```
nurt script clean.nurt --preview
```

<a id="test"></a>

## `test`

Uruchamia testy skryptów Nurt i raportuje ich wynik: odpowiednik `node --test`, Pester i bats. Testem jest każda funkcja `define test_NAME() { … }` bez parametrów w pliku. Plik bez takiej funkcji jest jednym testem, który przechodzi, gdy program kończy się bez błędu.

Składnia:

```
nurt test [--filter TEXT] [--timeout T] [--bail] [--list] [--json | --format F] [--verbosity V] [PATH...]
```

| Opcja | Typ | Domyślnie | Znaczenie |
|---|---|---|---|
| `PATH` | plik lub katalog | `.` | Plik jest brany bez zmian. Katalog jest przeszukiwany na dowolnej głębokości w poszukiwaniu plików o nazwie `*.test.nurt`, w kolejności ich nazw; katalogi zaczynające się od `.` oraz katalogi `node_modules` i `target` są pomijane. |
| `--filter` | tekst | brak | Uruchamia tylko testy, których nazwa `FILE::test_NAME` zawiera ten tekst. |
| `--timeout` | czas trwania | `120s` | Limit czasu jednego testu, jak opcja wywołania `timeout`. |
| `--bail` | flaga | wyłączona | Zatrzymuje po pierwszym nieudanym teście. |
| `--list` | flaga | wyłączona | Wypisuje nazwy testów i nie uruchamia żadnego. |
| `--json`, `--format` | | `text` | `json` zapisuje jeden dokument z licznikami i każdym testem. |
| `--verbosity` | `quiet`, `normal`, `detailed` | `normal` | `detailed` wypisuje także testy zaliczone. |

Test działa jako program swojego pliku z wywołaniem funkcji na końcu, tak jak `nurt run` uruchamia plik, więc treść zmieniająca więcej niż jedną rzecz jest blokiem `steps`. Każdy test ma katalog testu: nowy katalog jest opcją wywołania `base`, więc ścieżka względna testu prowadzi do niego; sesja testu jest cofana przez `undo session: true`, a katalog jest usuwany po zakończeniu testu, niezależnie od wyniku. Asercjami są etapy `assert` i `verify`: test kończy się niepowodzeniem z błędem pierwszej asercji, która nie zachodzi, a raport podaje jego kod i komunikat.

Wynik: tekst wypisuje każdy nieudany test z jego błędem i kończy się wierszem `tests: P passed, F failed (N total, T ms)`; format `json` zawiera `passed`, `failed`, `total`, `elapsed_ms` i `tests`, czyli listę z `name`, `status` (`passed` lub `failed`), `elapsed_ms` oraz, dla nieudanego testu, `error`.

Kody wyjścia: 0, gdy każdy test przeszedł, 1, gdy test się nie powiódł albo nie znaleziono testu, 2 dla błędnej opcji.

Przykład:

```
nurt test tests --filter rotate
```

<a id="repl"></a>

## `repl`

Uruchamia sesję interaktywną.

Składnia:

```
nurt repl
```

Na terminalu sesja oferuje historię przechowywaną w katalogu stanu, uzupełnianie nazw poleceń i parametrów z katalogu poleceń, podświetlanie oraz baner: znak produktu, srebrny szewron i złoty szewron, narysowane półblokami (znakami 7-bitowego ASCII na terminalu bez UTF-8), z nazwą, zdaniem kanonicznym, wersją, wskazówką i wierszem praw autorskich obok. Baner stoi trzy kolumny od lewej krawędzi, z jednym pustym wierszem nad nim i pod nim. Na terminalu zbyt wąskim dla obu tekst znajduje się pod rysunkiem, a na terminalu węższym niż rysunek baner jest samym tekstem. Kursor jest migającym podkreślnikiem podczas wpisywania wiersza. Baner, znak zachęty i podświetlanie wiersza używają kolorów produktu: srebra i złota znaku oraz cyjanu jego błękitu. Terminal zgłaszający kolor 24-bitowy (`COLORTERM=truecolor`, Windows Terminal) pokazuje dokładnie te kolory, każdy inny terminal najbliższe kolory palety 256 kolorów; `NO_COLOR` i `output.color` je wyłączają. Wejście niebędące terminalem jest czytane wiersz po wierszu bez banera. Wiersz jest programem albo jednym z tych słów sesji:

| Słowo | Znaczenie |
|---|---|
| `help [topic]` | Pokaż wprowadzenie lub temat. |
| `bg <program>` | Uruchom program w tle jako numerowane zadanie. |
| `bg [id]` | Pozwól zatrzymanemu programowi na terminalu działać bez terminala; bez `id` bieżące zadanie. |
| `jobs` | Wymień zadania: uruchomione przez `bg` i programy na terminalu, wraz z ich stanem (`running`, `stopped`, `done`). |
| `fg [id]` | Poczekaj na zadanie i pokaż jego wynik; najnowsze zadanie bez `id`. Zatrzymany program na terminalu odzyskuje terminal i jest kontynuowany; bieżącym zadaniem jest najnowsze zatrzymane. |
| `wait [id]` | Poczekaj na zadanie albo, bez `id`, na każde zadanie sesji i pokaż wyniki. |
| `kill [id]` | Anuluj zadanie albo poproś program na terminalu o zakończenie; najnowsze zadanie bez `id`. |

Zadanie jest wskazywane numerem, z poprzedzającym `%` lub bez niego: `fg %1` to `fg 1`.
| `cd [directory]` | Ustaw katalog jako katalog bazowy sesji; bez katalogu wypisz katalog bazowy. |
| `alias NAME = "text"`, `unalias NAME`, `alias` | Zdefiniuj, usuń i wypisz aliasy pierwszego słowa etapu. |
| `prompt "format"`, `prompt right "format"`, `prompt function`, `prompt default` | Ustaw lewy i prawy znak zachęty; format używa `{dir}`, `{git}`, `{code}`, `{time}`, `{user}`, `{host}` i kolorów. |
| `edit_mode emacs\|vi`, `bind "key" action` | Wybierz tryb edycji i przypisz klawisze. |
| `source "file"` | Wykonaj instrukcje pliku; plik inny niż `.nurt`, taki jak `~/.bashrc`, jest tłumaczony. |
| `shell_history [count]`, `fc ...` | Wypisz wiersze sesji; edytuj je, wypisuj i powtarzaj. |
| `complete ...` | Zadeklaruj, zaimportuj i wypisz uzupełnianie argumentów innych programów. |
| `exit`, `quit` | Zakończ sesję. |

Sesja interaktywna wczytuje przed pierwszym znakiem zachęty `init.nurt` systemu i konta, rozwija odwołania `!!`, `!$`, `!n`, `!prefix` i `^old^new` do wcześniejszych wierszy oraz edytuje instrukcję wielowierszową jako całość. Wiersz w notacji bash albo PowerShell, który konfiguruje powłokę (`alias ll='ls -l'`, `PS1=...`, `set -o vi`, `Set-Alias`), jest tłumaczony na te słowa, a tłumaczenie jest wypisywane. Przewodnik `interactive-shell` opisuje plik startowy, znak zachęty, przypisania klawiszy, historię i uzupełnianie.

Na terminalu sesja ma katalog bazowy: katalog, z którego uruchomiono program. Znak zachęty go pokazuje, `nurt /srv/app>`, a każdy program wpisany w sesji jest uruchamiany z nim jako parametrem wywołania `base`, więc ścieżka względna, taka jak `list "."` lub `read "src/main.rs"`, jest rozwiązywana względem niego. Tekst odpowiedzi nie wymienia tych rozwiązań jako poprawek; jego rekordy podają ścieżki bezwzględne. `cd` go zmienia; katalog względny jest brany poniżej bieżącego, a `.` i `..` są rozwiązywane. Katalog bazowy jest wyłącznie stanem sesji: język nie ma katalogu bieżącego, kosz zapisuje ścieżki bezwzględne, a wywołanie poza sesją (`nurt 'list "."'`, skrypt, serwer MCP) nadal wymaga ścieżki bezwzględnej lub `base`. Wejście niebędące terminalem nie ma katalogu bazowego, dopóki `cd` go nie ustawi.

Ctrl-C w trakcie działania programu anuluje go i wraca do znaku zachęty; program zgłasza `E_CANCELLED`, a sesja trwa dalej. Ctrl-C przy znaku zachęty odrzuca wiersz; Ctrl-D kończy sesję. Kodem wyjścia jest kod ostatnio uruchomionego programu.

Program, który wymaga terminala (edytor, taki jak `vim`, pager, taki jak `less` lub `man`, `top`, `ssh` bez polecenia, `sudo` pytające o hasło, `git commit` bez komunikatu, `git rebase -i`, `python` lub `mysql` bez skryptu), otrzymuje terminal użytkownika, jak opisano w `run`, bez parametru. Dopóki działa, Ctrl-C i pozostałe klawisze trafiają do programu, a nie do sesji, a do programu dociera też zmiana rozmiaru okna. Ctrl-Z zatrzymuje program i wraca do znaku zachęty, który zgłasza `[1]+ Stopped  vim notes`; `jobs` wymienia go jako `stopped`, `fg` oddaje mu terminal i kontynuuje go, a `bg` kontynuuje go bez terminala. Terminal wraca do stanu sprzed programu, także po zatrzymaniu programu pełnoekranowego. W systemie Windows sesja wstrzymuje procesy programu po Ctrl-Z, co daje ten sam skutek. Program uruchomiony przez `bg <program>` nie ma terminala.

Przykład:

```
printf 'find "/srv"\nexit\n' | nurt repl
```

<a id="check"></a>

## `check`

Parsuje, poprawia i wiąże program oraz zgłasza, czego by dotknął, bez jego uruchamiania.

Składnia:

```
nurt check <file | -e program> [--variant a|b|c] [--json | --format F]
```

| Parametr | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `file` | ścieżka lub `-` | brak | Plik programu; `-` jest standardowym wejściem. |
| `-e` | tekst | brak | Tekst programu podany w wierszu poleceń. |

Wynik: `ok`, liczba poprawek i podsumowanie kontroli; z `--json` dokument kontroli. Błędy: błąd języka jest zapisywany na standardowe wyjście błędów; z `--json` lub `--format json` jest to dokument `{"diagnostics": [], "error": {...}}` na standardowym wyjściu, z tym samym kodem wyjścia. Kontrola zgłasza błędy programu, które uruchomienie zgłosiłoby przy wiązaniu jego etapów, w tym `E_INVALID_VALUE` i `E_TYPE` dla literału porównywanego z polem znanego typu (`filter size > "abc"`), na pozycji literału.

Przykład:

```
nurt check -e 'remove "/tmp/build/old.log"'
```

<a id="fmt"></a>

## `fmt`

Wypisuje program w postaci kanonicznej.

Składnia:

```
nurt fmt <file | -> [--variant a|b|c] [--json | --format F]
```

Wynik: tekst programu w podanym wariancie, domyślnie w skonfigurowanym wariancie. Błędy: błąd języka jest zapisywany tak, jak opisano w sekcji „Wyjście i kolor”; udany wynik jest tekstem programu w każdym formacie. Komentarze są zachowywane: komentarz w osobnym wierszu pozostaje przed instrukcją lub etapem, który po nim następuje, a komentarz na końcu wiersza pozostaje na końcu wiersza etapu, który tam się skończył; puste wiersze są usuwane.

Przykład:

```
nurt fmt clean.nurt --variant b
```

<a id="ast"></a>

## `ast`

Konwertuje drzewo składni między notacjami.

Składnia:

```
nurt ast [--from a|b|c|json] [--to json|cbor|a|b|c] [--json | --format F] <input | ->
```

| Parametr | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `--from` | `a`, `b`, `c`, `json` | `json` | Notacja wejścia. |
| `--to` | `json`, `cbor`, `a`, `b`, `c` | `json` | Notacja wyjścia. |
| `--json`, `--format` | flaga, `text`, `json`, `markdown`, `compact` | `text` | Z `json` błąd języka jest dokumentem JSON. |
| `input` | tekst lub `-` | brak | Samo wejście (tekst programu albo drzewo JSON), nie ścieżka pliku; `-` jest standardowym wejściem. |

W odróżnieniu od `check`, `fmt` i `run`, które czytają plik, `ast` przyjmuje tekst programu jako argument. Plik przekształca się przez standardowe wejście: `nurt ast --from a - < clean.nurt`.

Wynik: drzewo w żądanej notacji; `cbor` jest binarny. Format wybiera tylko postać błędu języka, jak opisano w sekcji „Wyjście i kolor”; notację udanego wyniku wybiera `--to`.

Przykład:

```
nurt ast --from a --to json 'find "/srv"'
```

<a id="schema"></a>

## `schema`

Wypisuje opublikowany schemat JSON albo definicję narzędzia `nurt` dla platformy AI.

Składnia:

```
nurt schema ast|bound|report|request|config|tool [--json | --format json|text]
nurt schema tool [--format <format>] [--language en|pl] [--groups core|all|<group>,<group>...]
```

`nurt schema tool` bez opcji wypisuje opublikowany schemat `nurt-tool/1`, schemat neutralnej definicji. Z co najmniej jedną opcją inną niż `--json`, `--format json` lub `--format text` wypisuje definicję narzędzia, wyrenderowaną z tekstów opisów i rewizji katalogu poleceń zainstalowanego silnika: `--format` wybiera platformę (`anthropic`, `openai`, `openai-strict`, `openai-responses`, `openai-responses-strict`, `gemini`, `mcp` lub `json-schema`; domyślnie `json-schema`), `--language` język opisu (domyślnie `en`), a `--groups` grupy poleceń opisane oprócz grupy rdzenia (domyślnie `core`). Formaty, argumenty narzędzia i reguły dla poszczególnych platform znajdują się w [Definicji narzędzia](../integrators/tool-definition.md).

Błędy: nieznana nazwa, format, język lub grupa to `E_UNKNOWN_VALUE` ze znanymi wartościami; nieznana opcja lub brakująca wartość jest błędem użycia. Z `--json` lub `--format json` nieznana nazwa jest zapisywana jako dokument JSON na standardowym wyjściu, jak opisano w sekcji „Wyjście i kolor”.

Przykłady:

```
nurt schema report
nurt schema tool --format anthropic
```

<a id="catalog"></a>

## `catalog`

Opisuje katalog poleceń, grupę lub polecenie.

Składnia:

```
nurt catalog [command | group]
```

Bez argumentu polecenie wypisuje podsumowanie katalogu.

Przykład:

```
nurt catalog remove
```

<a id="help"></a>

## `help`

Pokazuje wbudowaną pomoc.

Składnia:

```
nurt help [topic]
```

Bez tematu polecenie wypisuje wprowadzenie; pierwszy wiersz nazywa produkt i jego wersję. Tematem jest polecenie, grupa lub `core`.

Przykład:

```
nurt help remove
```

<a id="history"></a>

## `history`

Wymienia zapisane operacje. Polecenie jest skrótem programu `history` z podanymi argumentami.

Składnia:

```
nurt history [arguments of the history command]
```

Opcje `exec` są przyjmowane przed argumentami.

Przykład:

```
nurt history limit: 5
```

<a id="undo"></a>

## `undo`

Cofa zapisane operacje. Polecenie jest skrótem programu `undo` z podanymi argumentami.

Składnia:

```
nurt undo [arguments of the undo command]
```

Przykład:

```
nurt undo
```

<a id="redo"></a>

## `redo`

Ponawia cofnięte operacje. Polecenie jest skrótem programu `redo` z podanymi argumentami.

Składnia:

```
nurt redo [arguments of the redo command]
```

Przykład:

```
nurt redo
```

<a id="serve"></a>

## `serve`

Obsługuje protokół żądań dla procesu klienta.

Składnia:

```
nurt serve --stdio | --socket <path> [--framing ndjson|content-length] [--stub <directory>]
```

| Parametr | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `--stdio` | flaga | brak | Obsługuje jednego klienta na standardowym wejściu i wyjściu. |
| `--socket <path>` | ścieżka | brak | Obsługuje dowolną liczbę klientów konta przez gniazdo domeny Unix pod `<path>`, a w systemie Windows przez potok nazwany `\\.\pipe\<name>`. |
| `--framing` | `ndjson` lub `content-length` | `ndjson` | Ramkowanie komunikatów. |
| `--stub <directory>` | ścieżka | brak | Odpowiada na żądania z zarejestrowanych przypadków zamiast z silnika. Wymaga funkcji `stub`; bez niej polecenie kończy działanie z kodem wyjścia 3. |

Wymagane jest dokładnie jedno przyłączenie. Na standardowe wyjście nie jest zapisywane nic poza komunikatami protokołu i nie jest wypisywany żaden baner. Kod wyjścia to 0 po `shutdown` lub na końcu wejścia oraz 1, gdy nie można odczytać wejścia lub zapisać wyjścia. Nieprawidłowe argumenty kończą się kodem wyjścia 2.

Z `--socket` każde połączenie ma własną sesję, tak jak proces uruchomiony z `--stdio`, a koniec jednego połączenia nie kończy pozostałych. Połączyć może się tylko konto, które uruchomiło serwer: gniazdo ma tryb 0600, a potok dopuszcza konto i `SYSTEM` oraz odrzuca klientów z innych komputerów. Plik gniazda, którego nie obsługuje żaden proces, jest zastępowany; ścieżka obsługiwana przez inny proces albo będąca innym plikiem kończy polecenie kodem wyjścia 1. Serwer działa do sygnału `SIGTERM`, `SIGINT` albo `SIGHUP`, po czym zamyka połączenia, usuwa gniazdo i kończy się kodem wyjścia 0; w systemie Windows potok kończy się razem z procesem.

Przykłady:

```
nurt serve --stdio
nurt serve --socket /run/user/1000/nurt.sock
nurt serve --socket \\.\pipe\nurt-editor
```

<a id="mcp"></a>

## `mcp`

Obsługuje interfejs narzędzi protokołu Model Context Protocol.

Składnia:

```
nurt mcp [--stdio | --http <address>]
```

Bez komponentu w kompilacji polecenie kończy działanie z kodem wyjścia 3.

Przykład:

```
nurt mcp --stdio
```

<a id="lsp"></a>

## `lsp`

Obsługuje protokół języka dla plików `.nurt`.

Składnia:

```
nurt lsp
```

Bez komponentu w kompilacji polecenie kończy działanie z kodem wyjścia 3.

Przykład:

```
nurt lsp
```

<a id="migrate"></a>

## `migrate`

Tłumaczy skrypt powłoki na skrypt Nurt.

Składnia:

```
nurt migrate <file.sh | file.ps1 | file.bat | file.cmd> [--base DIR] [--language bash|powershell|cmd]
```

Język skryptu wynika z rozszerzenia (`.sh` i `.bash` to bash, `.ps1` to PowerShell, `.bat` i `.cmd` to `cmd`), z wiersza `#!` albo z `--language`.

Plik wsadowy jest dzielony na instrukcje czytnikiem i parserem `nurt-cmd`, parserem plików wsadowych Nurta; `nurt migrate` nie ma drugiego parsera plików wsadowych. Wiersze `rem` i `::` stają się komentarzami programu; etykiety, `goto`, `exit`, `if`, `for` i bloki w nawiasach nie mają odpowiednika i są zgłaszane jako instrukcje bez tłumaczenia. Reguły instrukcji mają identyfikatory od `C01`:

| Reguła | Instrukcja | Program |
|---|---|---|
| `C01` | `echo tekst` | `evaluate "tekst"` |
| `C02` | `echo on`, `echo off`, `setlocal`, `endlocal` | brak programu |
| `C03` | `cls`, `title`, `color`, `prompt`, `chcp` | brak programu, z założeniem |
| `C04` | `mkdir`, `md` | `create <ścieżki> type: directory` |
| `C05` | `rmdir`, `rd` | `remove <ścieżki> on_missing: error`; bez `/s` z założeniem, że katalog jest pusty |
| `C06` | `copy` | `copy "a" to: "b" preserve: false` albo `into:` dla celu zakończonego znakiem `\` |
| `C07` | `move` | `move "a" to: "b"` albo `into:` |
| `C08` | `del`, `erase` | `remove <ścieżki>` |
| `C09` | `ren`, `rename` | `move "a" to: "<katalog a>/<nowa nazwa>"` |
| `C10` | `type` | `read <ścieżki>` |
| `C11` | `echo tekst > plik`, `echo tekst >> plik` | `write "plik" "tekst\n" mode: overwrite` albo `mode: append` |
| `C12` | `dir` | `list "ścieżka"` albo `find` z `glob:` dla wzorca |

Ścieżka jest w programie zapisana z `/`. Wzorzec w ostatniej części ścieżki źródłowej staje się poleceniem `find` z `glob:`, którego wynik trafia do `copy`, `move` albo `remove`. `&&` łączy dwie instrukcje; `&` łączy je z założeniem, że skrypt zatrzymuje się przy pierwszym błędzie; `||` i `|` nie mają tłumaczenia. Przekierowanie, które tylko odrzuca wyjście (`>nul`, `2>&1`), jest pomijane z założeniem. Zmienna lub parametr pliku wsadowego (`%x%`, `%1`, `!x!`) i każde polecenie bez reguły są zgłaszane jako `E_UNCORRECTABLE` z przyczyną.

Program nie ma katalogu bieżącego, więc jego ścieżki są bezwzględne. `--base DIR` wskazuje katalog, w którym działa skrypt: ścieżki względne skryptu są z nim łączone. Bez tej opcji ścieżka względna jest zgłaszana jako `E_PATH_RELATIVE`, a polecenie zmiany katalogu (`cd`, `pushd`, `Set-Location`) z literalnym katalogiem sprawia, że raport proponuje ten katalog jako wartość `--base`.

Instrukcja bez tłumaczenia pozostaje w programie jako komentarz z kodem błędu, problemem i poprawką. Nagłówek programu i pole `untranslated` raportu nazywają miejsca tych instrukcji (`line 7`, `lines 7, 12`). `nurt migrate` nigdy nie proponuje powłoki (`bash`, `pwsh`) jako sposobu uruchomienia tego, czego nie udało się przetłumaczyć.

Polecenie basha, którego znaczenie jest znane dopiero w trakcie pracy skryptu (`eval` tekstu budowanego przez skrypt, `source` pliku wskazanego dopiero wtedy, `getopts`, `read` z terminala, `${!name}`, polecenie w tle z przekierowaniami), jest tłumaczone fragmentem: samo to polecenie uruchamia wbudowany interpreter Nurta (`run ["nurt", "bash", "-c", ...]`, nigdy powłoka systemu, więc obowiązują go `run.denied_shells` i dziennik zmian). Fragment dostaje zmienne, które wymienia jego tekst (przy `eval` i `source` wszystkie, do 256), funkcje, które może wywołać, argumenty, opcje powłoki i katalog programu, a to, co z nich zmienia, wraca do programu. Raport nadaje takiej instrukcji status `interpreted`, wylicza każdy fragment (`fragments` pozycji, wiersze `# interpreted:` programu) i liczy je w podsumowaniu (`interpreted`, `fragments`). Instrukcja `interpreted` ma program, więc nie jest nieprzetłumaczona. Funkcja bez formy w Nurt pozostaje tekstem powłoki, a każde jej wywołanie jest fragmentem. Instrukcja, która zmienia powłokę dla następnych (`ulimit`, `trap` w funkcji, tablica asocjacyjna, `kill $!`), zaczyna ostatni fragment z resztą skryptu; raport oznacza każdą jego instrukcję jako `interpreted`. Cały skrypt nigdy nie trafia do interpretera. `eval` tekstu, który skrypt nadaje zmiennej jeden raz, jest tłumaczony na miejscu, tak samo `source` pliku, który istnieje w chwili tłumaczenia skryptu.

Bez komponentu w kompilacji polecenie kończy działanie z kodem wyjścia 3.

Przykład:

```
nurt migrate deploy.sh --base /srv/app
```

<a id="service"></a>

## `service`

Zarządza usługą działającą w tle.

Składnia:

```
nurt service install | uninstall | status | run
nurt service install --elevation [--account <name>]... | uninstall --elevation
```

Bez komponentu w kompilacji polecenie kończy działanie z kodem wyjścia 3.

Przykład:

```
nurt service status
```

<a id="log"></a>

## `log`

Utrzymuje kosz.

Składnia:

```
nurt trash salvage <volume>
```

`salvage` naprawia wpisy oznaczone jako uszkodzone na woluminie. Bez komponentu w kompilacji polecenie kończy działanie z kodem wyjścia 3.

Przykład:

```
nurt trash salvage /
```

<a id="ext"></a>

## `ext`

Zarządza rozszerzeniami: instalacją katalogu, archiwum, adresu, repozytorium Git lub wpisu rejestru, aktualizacją pakietów z pliku blokady `.nurt.ext.lock`, usuwaniem, listowaniem oraz kluczami, które mogą podpisywać rozszerzenia. Postaci, plik blokady i weryfikację pakietów opisuje [Rozszerzenia](../reference/extensions.md).

Składnia:

```
nurt ext install [SOURCE] [--replace] [--sha256 HEX] [--signature FILE] [--registry URL] [--no-lock]
nurt ext update [NAME] [--registry URL]
nurt ext remove NAME [--no-lock]
nurt ext list [--format text|json]
nurt ext trust KEY | FILE | --list
```

| Operacja | Wynik |
|---|---|
| `install SOURCE` | Pobiera, weryfikuje i instaluje pakiet oraz zapisuje go w `.nurt.ext.lock` bieżącego katalogu. |
| `install` | Instaluje pakiety z pliku blokady; każde archiwum musi mieć skrót, który podaje plik blokady. |
| `update [NAME]` | Instaluje nowsze wersje, na które pozwalają wymagania pakietów z rejestru zapisanych w pliku blokady. |
| `remove NAME` | Usuwa rozszerzenie i jego wpis w pliku blokady. |
| `list` | Jeden wiersz na rozszerzenie: nazwa, wersja, wersja interfejsu i polecenia. |
| `trust` | Dodaje klucz publiczny, podany jako tekst lub plik kluczy, do `trusted-keys` albo wypisuje klucze z odciskami. |

Rejestrem jest `--registry URL` albo zmienna środowiskowa `NURT_EXT_REGISTRY`. Kody wyjścia są takie jak w `exec`.

Przykład:

```
nurt ext install acme@^1.2 --registry https://example.org/ext
```

<a id="sh"></a>

## `sh`

Uruchamia interpreter POSIX `sh` Nurt. Każdy argument po nazwie należy do interpretera, także `-h` i `--help`.

Składnia:

```
nurt sh [arguments of sh]
```

Bez komponentu w kompilacji polecenie kończy działanie z kodem wyjścia 3. Kod wyjścia jest kodem wyjścia skryptu. Domyślnie plik skryptu albo wiersz `-c` jest jedną operacją dziennika: `nurt undo` przywraca pliki, które skrypt zmienił w katalogu roboczym, w katalogach zmiennej `NURT_SHELL_WATCH` i w plikach, które skrypt sam nazywa. Powłoka działa w procesie, który uruchomił wywołujący, z jego terminalem i sygnałami. `NURT_SHELL_TRASH=off` albo klucz `run.shell_undo = false` uruchamia powłokę bez dziennika.

Przykład:

```
nurt sh -c "test -d /tmp && echo yes"
```

<a id="bash"></a>

## `bash`

Uruchamia interpreter `bash` Nurt. Każdy argument po nazwie należy do interpretera. Jest dołączany tą samą funkcją co `sh` i zapisuje zmiany skryptu w ten sam sposób.

Składnia:

```
nurt bash [arguments of bash]
```

Przykład:

```
nurt bash ./deploy.sh --dry-run
```

<a id="cmd"></a>

## `cmd`

Uruchamia interpreter `cmd.exe` Nurt: wiersze poleceń i pliki `.bat` oraz `.cmd`. Każdy argument po nazwie należy do interpretera.

Składnia:

```
nurt cmd [arguments of cmd]
```

Przykład:

```
nurt cmd /c build.cmd release
```

<a id="pwsh"></a>

## `pwsh`

Uruchamia interpreter PowerShell Nurt: polecenia i pliki `.ps1`. Nazwa `powershell` wybiera ten sam interpreter, gdy plik wykonywalny startuje pod tą nazwą. Każdy argument po nazwie należy do interpretera.

Składnia:

```
nurt pwsh [arguments of pwsh]
```

Przykład:

```
nurt pwsh -NoProfile -Command "Get-ChildItem | Measure-Object"
```

<a id="node"></a>

## `node`

Uruchamia interpreter JavaScript Nurt z modułami Node.js. Każdy argument po nazwie należy do interpretera. W systemach Linux i macOS program jest domyślnie jedną operacją dziennika: `nurt undo` przywraca pliki, które zmienił sam, i te, które zmienił program, na którego koniec czekał. `NURT_NODE_UNDO=off` albo klucz `run.shell_undo = false` uruchamia go bez dziennika.

Składnia:

```
nurt node [arguments of node]
```

Przykład:

```
nurt node -e "console.log(process.version)"
```

<a id="npm"></a>

## `npm`

Uruchamia menedżer pakietów `npm` Nurt. Każdy argument po nazwie należy do programu. Jest dołączany tą samą funkcją co `node`.

Składnia:

```
nurt npm [arguments of npm]
```

Przykład:

```
nurt npm run build
```

<a id="npx"></a>

## `npx`

Uruchamia program `npx` Nurt do uruchamiania pakietów. Każdy argument po nazwie należy do programu. Jest dołączany tą samą funkcją co `node`.

Składnia:

```
nurt npx [arguments of npx]
```

Przykład:

```
nurt npx prettier --check .
```

<a id="doctor"></a>

## `doctor`

Sprawdza instalację i wypisuje tabelę kontroli: wersja, platforma, formaty, funkcje, katalog stanu (utworzony i usunięty plik próbny), pliki konfiguracji (systemowy, użytkownika i plik ze zmiennej `NURT_CONFIG`; kontrola nie przechodzi, gdy zmienna wskazuje brakujący plik lub ścieżkę względną; pusta zmienna nie wskazuje żadnego pliku), klucze konfiguracji (kontrola nie przechodzi i wymienia każdy klucz, którego format nie definiuje, wraz z plikiem, bo silnik taki klucz pomija), usługi (usługi współdzielone zarejestrowane przez silnik, według nazwy), kosz, komponenty języka oraz podpolecenia, które nie są dostępne. Część, której kompilacja nie może zbadać, jest wymieniana jako `unavailable`. Kod wyjścia to 1, gdy kontrola się nie powiodła, w przeciwnym razie 0. Gdy silnika nie da się otworzyć, na przykład dlatego, że plik konfiguracji nie jest poprawnym plikiem TOML albo `NURT_CONFIG` wskazuje brakujący plik, tabela zawiera wersję, kontrole plików konfiguracji i nieudaną kontrolę `engine` z błędem, błąd jest zapisywany na standardowe wyjście błędów, a kod wyjścia jest kodem tego błędu.

Składnia:

```
nurt doctor
```

Przykład:

```
nurt doctor
```

<a id="setup"></a>

## `setup`

Przygotowuje katalogi systemowe dziennika w Linuksie; administrator uruchamia je jednorazowo. Zakłada katalogi główne `/var/lib/nurt.log` (kosz poleceń), `/var/lib/nurt.trash` (kosz woluminu systemowego) i `<punkt montowania>/.nurt.trash` (kosz każdego innego woluminu) z użytkownikiem i grupą `0` oraz trybem `0711`, a w każdym z nich katalog konta, które wywołało `sudo` (`SUDO_UID`, `SUDO_GID`), z trybem `0700`. Bez argumentów woluminami są lokalne punkty montowania z `/proc/self/mounts` (ext4, ext3, xfs, btrfs, f2fs, zfs, bcachefs) poza `/boot`, `/snap`, `/proc`, `/sys`, `/dev` i `/run`; punkty montowania podane jako argumenty je zastępują. Każdy wiersz wyniku nazywa katalog jako `created` (utworzony) albo `kept` (zachowany). Ponowne uruchomienie nie zmienia niczego, co jest już poprawne. Kosz konta używa tych katalogów przy następnej operacji i przenosi do nich wcześniejsze wpisy. Uruchomione przez konto inne niż administrator polecenie kończy się kodem wyjścia 2; w macOS i Windows informuje, że kosz przechowuje `.nurt/nurt.log` i `.nurt/nurt.trash` na każdym woluminie.

Składnia:

```
sudo nurt setup [MOUNT...]
```

Przykład:

```
sudo nurt setup /srv
```

<a id="version"></a>

## `version`

Wypisuje pełną wersję, ten sam tekst co `nurt --version`.

Składnia:

```
nurt version
```

Wynik: trzy wiersze. Pierwszy to `nurt <version> (<commit> <date>)`; kompilacja bez danych repozytorium pomija nawias. Drugi to wiersz praw autorskich, trzeci `License: Danaco Nurt License 1.0`. Kod wyjścia 0.

Przykład:

```
nurt version
```

<a id="hidden-subcommand-job-host"></a>

## Ukryte podpolecenie `job-host`

`nurt job-host` nie jest wymienione w `--help` i nie jest przeznaczone do wpisywania. Wiersz poleceń uruchamia je sam, z własnego pliku wykonywalnego, gdy uruchomienie trwa dłużej niż jego `wait` (`run.supervisor: auto`): proces działa jako odłączony nadzorca zadań w katalogu stanu wywołującego, który odczytuje z tego samego środowiska i tej samej konfiguracji co wywołujący. Startuje we własnej sesji (`setsid` w systemach Unix, odłączona grupa procesów bez okna w systemie Windows) z zamkniętymi standardowymi strumieniami, dzięki czemu powłoka wywołującego na niego nie czeka. Kończy działanie samodzielnie po minucie bez zadania i bez żądania oraz wraca natychmiast, gdy katalog obsługuje już inny nadzorca. Przy `run.supervisor: none` wiersz poleceń nie uruchamia żadnego nadzorcy i czeka na zakończenie każdego uruchomienia. `nurt serve` i `nurt mcp` nadzorują uruchomienia wątkami własnego procesu.

<a id="hidden-subcommand-sandbox-init"></a>

## Ukryte podpolecenie `sandbox-init`

`nurt sandbox-init` nie jest wymienione w `--help` i nie jest przeznaczone do wpisywania. Silnik uruchamia je zamiast programu `run` z `sandbox: true`, ze zmienną `NURT_SANDBOX_SPEC` wskazującą opis uruchomienia, plik `spec.json` z prawami 0600 w katalogu warstwy `<state>/sandbox/sb<N>/`. Pomocnik odczytuje opis i usuwa go, uruchamia program w warstwie kopiowanej przy zapisie nad systemami plików hosta i zapisuje zmiany warstwy do `entries.jsonl` i `files/` tego samego katalogu. Kończy się kodem wyjścia programu albo sygnałem, który program zakończył; nieudany krok pomocnika kończy go kodem 125, a warstwa przechodzi w stan `failed`. Podpolecenie jest rozpoznawane przed każdym innym argumentem i tylko jako jedyny argument, ponieważ pomocnik musi startować z jednym wątkiem. W systemie innym niż Linux i w kompilacji bez grupy `sandbox` kończy się kodem 125.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
