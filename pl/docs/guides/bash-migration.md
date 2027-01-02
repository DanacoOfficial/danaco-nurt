---
name: bash-migration
description: Nawyki z basha i sposób, w jaki Nurt je poprawia lub tłumaczy, w tym warunki, pętle, funkcje, parametry skryptu i polecenia administracyjne.
commands: [remove, move, copy, create, read, find, search, replace, write, run, list, lines, attributes]
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/bash-migration.md -->
<!-- Responsibility:   Guide: habits from bash and how Nurt corrects or translates them, including conditions, loops, functions, script parameters and administration commands. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="bash-migration"></a>

# migracja z basha

<a id="start"></a>

## Start

<!-- chapter: start -->

Wiersz, który zaczyna się od polecenia basha, jest poprawiany przed uruchomieniem; wynik pokazuje `corrected` i `ran`, czyli wykonany program. Tłumaczenie, które opiera się na założeniu i dotyka celu zmiany, nie jest stosowane: odpowiedzią jest `E_AMBIGUOUS` z gotowymi programami. Wiersz z `|>` lub z argumentem nazwanym, takim jak `glob:`, jest zawsze programem Nurt.

Nawyki powłoki, których Nurt nie ma: nie ma `cd`, więc ścieżka jest bezwzględna i w cudzysłowie albo względna wobec `session base: "/dir"`; nie ma `$NAME`, więc `let name = ...` i `@name`; nie ma flag, więc argument nazwany `name: value`; `A && B` i `A || B` uruchamiają `B` po powodzeniu albo po niepowodzeniu `A`; wiersz to jedno polecenie.

<a id="the-common-lines"></a>

## Najczęstsze wiersze

| Bash | Nurt |
|---|---|
| `rm -rf D` | `remove "D"` |
| `mv A B`, `cp -r A B` | `move "A" to: "B"`, `copy "A" to: "B"` |
| `mkdir -p D` | `create "D" type: directory` |
| `cat F`, `head -n 20 F` | `read "F"`, `read "F" lines: 1..20` |
| `ls D` | `list "D" hidden: false` |
| `find D -name '*.go'` | `find "D" glob: "**/*.go"` |
| `grep -rn re D` | `search /re/ "D"` |
| `sed -i 's/a/b/g' F` | `replace /a/ "b" in: "F"` |
| `echo x > F` | `write "F" "x\n"` |
| `make test \| tail -20` | `run ["make", "test"] tail: 20` |
| `sudo CMD` | `CMD` z parametrem wywołania `privilege: elevated` |

<a id="rules-that-surprise"></a>

## Reguły, które zaskakują

Jeden etap zmieniający na potok, umieszczony na końcu. Wywołanie przyjmuje całe zadanie, po jednym potoku w wierszu, a każdy wiersz ma własne `undo`; `steps { ... }` wykonuje swoje wiersze na zasadzie wszystko albo nic, z jednym `undo`. `preview: true` pokazuje cele i skutek, zanim cokolwiek się zmieni, `assert exit_code: 0` sprawdza program, a `history` z `undo ID` cofa zmianę. Program, dla którego Nurt nie ma polecenia, działa bez powłoki jako `run ["program", "argument"]`; `bash -c 'line'` nadal działa, a uwaga `deprecated_shell` podaje program, który zastępuje wiersz.

<a id="where-to-look"></a>

## Gdzie szukać

| Rozdział | Zawartość |
|---|---|
| `translation` | jak wiersz jest odczytywany, flagi, programy systemu, skracanie wyjścia |
| `text-tools` | `sed`, `tr`, `awk`, `cut`, `xargs`, daty, dyski, `ping`, `dig` |
| `privileges-jobs` | `sudo`, programy na terminalu, `jobs`, `fg`, `bg` |
| `redirection-variables` | `>`, `<`, deskryptory, gniazda, zmienne, arytmetyka |
| `pipes-processes` | potoki, listy, `kill`, `nice`, `ulimit`, programy odłączone |
| `control-flow` | `if`, `case`, pętle, funkcje, parametry skryptu |
| `servers-events-input` | serwer HTTP, zdarzenia plików, standardowe wejście |
| `administration` | konta, montowania, jądro, zapora, trasy, zegar, zadania w tle |
| `shell-scripts` | `exit`, `trap`, opcje powłoki, `nurt migrate`, historia |

<a id="what-is-corrected"></a>

## Co jest poprawiane

<!-- chapter: translation -->

Wiersz, który zaczyna się od polecenia basha, jest odczytywany według reguł powłoki POSIX i tłumaczony na program Nurt. Wynik pokazuje `corrected` i `ran`, czyli wykonany program. Tłumaczenie, które opiera się na założeniu i dotyka celu zmiany, nie jest stosowane: odpowiedzią jest E_AMBIGUOUS z gotowymi programami.

Wiersz jest poleceniem basha, gdy jego pierwsze słowo jest poleceniem basha i występuje w nim zapis właściwy wyłącznie powłoce: flaga, taka jak `-rf`, operator, taki jak `&&` lub `>`, cytowany `'text'`, `$NAME`, przypisanie przed programem (`CI=1 npm test`) lub niecytowany wzorzec. Pierwsze słowo, którego Nurt w ogóle nie zna (`touch`, `gzip`, `sha256sum`), nie wymaga żadnego z nich, a słowo, które Nurt odczytuje jako synonim (`cat`, `ps`, `which`), jest poleceniem basha, gdy jego argumentem jest samo słowo, którego Nurt nie może przyjąć (`ps aux`, `which git`). Wiersz z zapisem Nurt, potokiem `|>` lub argumentem nazwanym, takim jak `glob:`, jest zawsze programem Nurt.

```text
rm -rf /srv/app/build
```

Wiersz jest poprawiany do `remove "/srv/app/build"`. Postać do bezpośredniego zapisu używa wzorca, a konsola wymienia obliczone przez siebie cele:

```nurt
find "/srv/app" glob: "**/*.tmp" |> remove
```

<a id="commands-and-flags"></a>

## Polecenia i flagi

`mv A B` staje się `move "A" to: "B"`, `cp -r A B` staje się `copy "A" to: "B"`, `mkdir -p D` staje się `create "D" type: directory`, `touch F` staje się `create "F" type: file on_exists: touch`, `cat F` staje się `read "F"`, a `ls D` staje się `list "D" hidden: false` (`ls` ukrywa nazwy zaczynające się od kropki). Rekurencja i tworzenie brakujących katalogów nadrzędnych są wartością domyślną, więc `-r` i `-p` nie potrzebują odpowiednika.

Flaga długa lub krótka staje się parametrem nazwanym polecenia o tym samym znaczeniu: `grep -i` staje się `case_sensitive: false`, `grep -v` staje się `invert: true`, `grep -l` staje się `output: files`.

<a id="flags-without-a-counterpart"></a>

## Flagi bez odpowiednika

Flaga bez odpowiednika nie kończy wywołania, gdy system ma ten program: program jest uruchamiany tak, jak zapisano, bez powłoki, jako `run ["grep", "--null-data", "a", "/srv/app/a.txt"]`, a raport podaje korektę `B61` i założenie `fallback: run: external program, not translated`. To samo dotyczy postaci z brakującym lub nadmiarowym operandem (`du -h`, `date +%F`) oraz predykatu `find` bez odpowiednika (`find . -type f -perm 600`). Potok z takim poleceniem (`ls /srv | sort -V`, `cat F | cut -c1-3`) jest uruchamiany w całości jako jeden potok programów, `run line: "ls /srv | sort -V"`, ponieważ program nie może przyjąć rekordów etapu Nurt. Wywołanie jest błędem wymieniającym parametry polecenia tylko wtedy, gdy programu nie ma w `PATH`, gdy któreś słowo jest niecytowanym wzorcem albo gdy polecenie potoku ma przekierowanie, zmienia pliki lub procesy albo uruchamia inne programy (`rm`, `tee`, `xargs`, `find … -delete`, `sed -i`).

<a id="programs-of-the-system"></a>

## Programy systemu

Program, dla którego Nurt nie ma polecenia, nie wymaga ani `run`, ani listy. Wiersz, który zaczyna się od nazwy programu znalezionego w `PATH` (w systemie Windows z rozszerzeniami z `PATHEXT`), uruchamia ten program bez powłoki, w tym samym wywołaniu: `make test -j4` to `run ["make", "test", "-j4"]`, `cargo build --release` to `run ["cargo", "build", "--release"]`, a `node build.js cwd: "/srv/app"` to `run ["node", "build.js"] cwd: "/srv/app"`. Słowa zachowują cytowanie powłoki i nigdy nie są dzielone, rozwijane ani dopasowywane do nazw plików; niecytowany wzorzec jest błędem, a słowo w cudzysłowie jest przekazywane bez zmian. Korekta to `B60`.

Kolejność pierwszeństwa to przedrostek `^`, polecenie Nurt, nawyk, który tłumaczy tabela, program w `PATH`. Dlatego `find /a -name x` jest tłumaczone na polecenie `find`, a `^find /a -name x` to `run ["find", "/a", "-name", "x"]`. Program, którego nie ma w `PATH`, nie jest uruchamiany: wiersz otrzymuje zwykłą korektę nazwy.

<a id="programs-that-the-table-runs-as-written"></a>

## Programy uruchamiane tak, jak są zapisane

Tabela zna następujące programy i uruchamia je tak, jak zapisano (`B62`), więc nie potrzebują one ani `PATH`, ani katalogu roboczego w skrypcie tłumaczonym przez `nurt migrate`: `tee`, `seq`, `ssh`, `scp`, `rsync`, `jq`, `yq`, `watch`, `yes`, `nl`, `column`, `paste`, `join`, `comm`, `split`, `fold`, `rev`, `shuf`, `tac`, `base64`, `xxd`, `od`, `hexdump`, `bc`, `expr`, `realpath`, `readlink`, `mktemp`, `install`, `truncate`, `sync`, `flock`, `envsubst`, `getent`, `id`, `groups`, `who`, `w`, `last`, `free`, `vmstat`, `lscpu`, `lsblk`, `findmnt`, `dmesg`, `nc`, `traceroute`, `7z`, `rg`, `fd`, `fzf`, `host`, `make`, `cmake`, `npm`, `npx`, `pnpm`, `yarn`, `node`, `python`, `python3`, `pip`, `pip3`, `cargo`, `go`, `dotnet`, `java`, `mvn`, `gradle`, `docker`, `kubectl` i `gh`. Każda flaga jest przekazywana programowi. Program z tej listy po potoku nie ma tłumaczenia, ponieważ rekordy poprzedniego etapu nie są jego wejściem. Polecenia `git`, dla których Nurt nie ma polecenia, są uruchamiane jako `run ["git", …]` w repozytorium.

<a id="shortening-the-output-of-a-program"></a>

## Skracanie wyjścia programu

`head`, `tail` i `grep` po programie skracają jego wynik parametrami `run` (`B24`): `make test | tail -20` to `run ["make", "test"] tail: 20`, `docker ps | head -n 5` to `head: 5`, a `docker ps | grep -i web` to `filter: /web/i`. Postacie to `-n N`, `-N`, brak liczby (10), `-i` i `-E`; wzorzec musi być zwykłym wyrażeniem regularnym (takim samym w notacji podstawowej i rozszerzonej, jeśli nie podano `-E`), a parametr, który program już ma, nie jest powtarzany. Składane są tylko filtry na końcu potoku, ponieważ parametry skracają tekst wyniku, a nie wejście późniejszego programu: `a | grep x | b` nie jest tłumaczone w ten sposób. Każda inna postać (`tail -f`, `tail -n +5`, `grep -v`, operand będący plikiem, przekierowanie etapu) jest błędem.

<a id="sed-over-lines"></a>

## `sed` na wierszach

<!-- chapter: text-tools -->

`sed` po poleceniu, które daje wiersze (`cat F | sed …`), jest etapem nad wierszami (`B16`, `B17`): `s/a/b/g` to `replace /a/ "b"` (bez `g` wzorzec jest zakotwiczony do pierwszego dopasowania w każdym wierszu), `-n '5p'` to `filter no == 5`, `-n '2,4p'` to `filter no >= 2 and no <= 4`, `-n '$p'` to `last 1`, `-n '/re/p'` to `filter text ~ /re/`, `5d`, `2,4d` i `3,$d` to filtry pozostałych wierszy, a `/re/d` to `filter text !~ /re/`. Skrypt z kilkoma poleceniami, `-i`, operand będący plikiem i `$d` nie mają postaci etapu. `find DIR -type f -empty` to `find "DIR" type: file |> filter size == 0`; `-empty` bez `-type f` nie ma tłumaczenia, ponieważ rozmiar katalogu nic nie mówi o jego wpisach, i jest uruchamiane jako program, gdy system go ma (`B61`).

<a id="programs-with-a-command-of-nurt"></a>

## Programy z poleceniem Nurt

Dla niektórych programów Nurt ma polecenie, a tabela tłumaczy ich zwykłe flagi (`B63`):

| Bash | Nurt |
|---|---|
| `ping -c N HOST` | `network.ping "HOST" count: N` |
| `dig HOST`, `nslookup HOST` | `network.resolve "HOST"` |
| `journalctl -u UNIT -n N` | `logs unit: "UNIT" limit: N` |
| `cut -d, -f1,3 F` | `lines "F"`, potem `split "," names: ["f1", "f2", "f3"]` i `select cells.f1 cells.f3`; po etapie, który daje wiersze (`cat F \| cut …`), bez `lines` |
| `zstd F`, `xz F`, `bzip2 F` | `compress "F" format: zstd` (`xz`, `bzip2`); `-d` daje `decompress`; `xz` i `bzip2` usuwają źródło, jeśli nie podano `-k` |

<a id="tr-over-lines"></a>

## `tr` na wierszach

`tr` po poleceniu, które daje wiersze (`cat F | tr …`), jest etapem (`B63`): `tr -d SET` to `replace /[SET]/ ""`, `tr -s C` dla jednego znaku to `replace /C+/ "C"`, a `tr A B` dla pojedynczych znaków albo dwóch list tej samej długości bez wspólnych znaków to jedno `replace` na parę. Zakres na pierwszej liście jest klasą znaków wzorca (`a-c_` to `[a-c_]`, `[:digit:]` to `[0-9]`). Zmiana wielkości liter to `select text: upper_ascii(text)` dla `tr a-z A-Z` i `tr '[:lower:]' '[:upper:]'` oraz `select text: lower_ascii(text)` w drugą stronę; tak jak `tr` zmieniają tylko litery `a-z`, a literę taką jak `ż` zostawiają bez zmian. Inny zakres na drugiej liście, `-c`, zbiór z nowym wierszem i `tr` na początku potoku nie mają tłumaczenia.

<a id="dates-disks-and-sizes"></a>

## Daty, dyski i rozmiary

`date` bez formatu to `evaluate now()`. `df -h PATH` to `disks "PATH"`, czyli wolumin zawierający ścieżkę. Format (`date +%F`) oraz `du -h` bez katalogu nie mają postaci w Nurt, ponieważ język nie ma funkcji formatującej chwilę, a Nurt nie ma katalogu bieżącego; wiersz jest uruchamiany jako program, gdy system go ma (`B61`). `du -h DIR` bez `-s` to `list "DIR" depth: 1 type: directory view: sizes`, czyli podkatalogi pierwszego poziomu z łącznym rozmiarem każdego; `du -sh DIR` jest uruchamiane jako program: podaje miejsce zajęte przez pliki na dysku, a `summarize size` sumuje długości ich treści. `wc -l`, `sort -u` i `uniq -c` są tłumaczone (`count`, `sort` z `distinct` oraz `group by: text`).

## `awk`

`awk '{print $2}' F` to `lines "F" |> select text: default(at(split(text), 1), "")`: wiersz jest dzielony na białych znakach bez pustych pól na początku, a brakujące pole jest pustym tekstem, tak jak w `awk`. `-F` z jednym znakiem to separator funkcji `split`, kilka pól jest łączonych spacją, `/re/` to `filter text ~ /re/`, a `$1 == "x"` porównuje pole jako tekst. Porównanie z liczbą, inny program i dłuższy separator są uruchamiane jako program, gdy system go ma (`B61`).

<a id="cut-and-xargs"></a>

## `cut` i `xargs`

`cut` tłumaczy ogranicznik jednego znaku (tabulator bez `-d`) oraz listę liczb, przecinków i zamkniętych zakresów (`-f1`, `-f1,3`, `-f2-4`). Postacie ze znakami lub bajtami (`-c`, `-b`), zakres otwarty (`-f2-`), `-s` i dłuższy ogranicznik nie mają tłumaczenia i są uruchamiane jako program, gdy system go ma. Postać z większą liczbą operandów lub inną flagą, niż ma tłumaczenie (`dig +short A HOST`, `ping -W 2 HOST`), jest uruchamiana jako program, gdy system go ma (`B61`).

`A | xargs CMD` staje się uruchomieniem po rekordach `A`. `-n N` to `batch: N`, a `-P M` to `parallel: M` polecenia `run`: `find "/srv/app" glob: "**/*.go" |> run ["gofmt", "-w"] cwd: "/srv/app" batch: 20 parallel: 2` odpowiada `find /srv/app -name '*.go' | xargs -n 20 -P 2 gofmt -w` (katalog programu jest jego `cwd`). Bez `-n` `run` uruchamia jeden proces na rekord, co raport podaje jako założenie (`xargs_one_process_per_entry`).

<a id="privilege-elevation"></a>

## Podwyższanie uprawnień

<!-- chapter: privileges-jobs -->

`sudo CMD`, `doas CMD` i `run0 CMD` stają się tłumaczeniem `CMD` z parametrem wywołania `privilege: elevated`, a `sudo -u NAME CMD` (także `--user NAME`, `--user=NAME`) staje się tłumaczeniem `CMD` z `as_user: "NAME"`. Opcje `-n`, `-H`, `-E`, `-k`, `-b` i `--` są pomijane. `sudo systemctl restart nginx` staje się `services name: "nginx" |> restart` z `privilege: elevated`; `sudo PROGRAM ARGS`, gdzie `PROGRAM` nie ma odpowiednika, staje się `run ["PROGRAM", ARGS...] cwd: "..."` z `privilege: elevated`. `sudo -i`, `sudo -s`, `su` i `su -` otwierają sesję z podwyższonymi uprawnieniami, która nie jest poleceniem: kończą się błędem `E_AMBIGUOUS` i następnym krokiem podającym polecenie z `privilege: elevated`. Grupa (`sudo -g`) i inne opcje bez odpowiednika są zgłaszane wraz z opcją. Poprawka `run ["sudo", ...]` zapisanego w Nurt jest zastępowana tym samym `run` bez `sudo` i z `privilege: elevated`.

<a id="terminal-programs-and-jobs"></a>

## Programy na terminalu i zadania

Program, który wymaga terminala, jest zwykłym `run`: `vim notes.txt`, `less app.log`, `top`, `ssh host`, `python3` i `mysql` stają się `run ["vim", "notes.txt"] cwd: "..."` i tak dalej, a w sesji interaktywnej (`nurt repl`) program otrzymuje terminal użytkownika bez parametru: działają tryb surowy, rozmiar okna, Ctrl-C, Ctrl-Z, pytania o hasło `sudo` i `ssh` oraz edytor otwierany przez `git commit`. Poza terminalem to samo wywołanie kończy się błędem `E_INTERACTIVE` i postacią działającą bez terminala; `terminal: true` z `answers:` uruchamia program na przechwyconym terminalu i odpowiada na jego pytania.

<a id="jobs-of-the-shell"></a>

## Zadania powłoki

Zadania powłoki mają w sesji te same słowa, a w skrypcie stają się poleceniami zadań Nurt, które nazywają się `j1`, `j2` i tak dalej:

| Bash | Nurt |
|---|---|
| `jobs` | `jobs` |
| `fg %1`, `fg 1` | w sesji `fg 1`; w skrypcie `jobs "j1" wait: 1h` |
| `wait`, `wait %1` | `jobs wait: 1h until: all_finished`, `jobs "j1" wait: 1h` |
| `bg`, `bg %1` | `jobs state: suspended \|> resume`, `jobs "j1" \|> resume` |
| `kill %1`, `kill -9 %1` | `jobs "j1" \|> stop`, `jobs "j1" \|> stop signal: kill` |
| Ctrl-Z | zatrzymuje program na terminalu i wraca do znaku zachęty; `fg` i `bg` go kontynuują |

`wait PID` i `kill PID` wskazują proces, a nie zadanie, i zachowują tłumaczenie przez `processes`. `wait 1234` nie ma zadania i kończy się błędem.

<a id="redirection-and-variables"></a>

## Przekierowania i zmienne

<!-- chapter: redirection-variables -->

`echo "x" > F` staje się `write "F" "x\n" mode: overwrite`, a `>>` staje się `mode: append`. Dokument here zapisany do pliku staje się `write` z tekstem surowym.

`$NAME` staje się `@NAME`, gdy program ma pasujące `let`.

```nurt
let files = find "/srv/app" glob: "**/*.go"
run ["wc", "-l", ...@files.path] cwd: "/srv/app"
```

<a id="sockets"></a>

## Gniazda

`/dev/tcp/HOST/PORT` i `/dev/udp/HOST/PORT` zapisuje się za pomocą `net.tcp` i `net.udp`, które wysyłają, odczytują i kończą w jednym wywołaniu:

| Bash | Nurt |
|---|---|
| `exec 3<>/dev/tcp/H/P; echo X >&3; head -1 <&3` | `net.tcp "H" P send: "X\n" receive: line \|> select data` |
| `cat < /dev/tcp/H/P` | `net.tcp "H" P` |
| `echo X > /dev/udp/H/P` | `net.udp "H" P send: "X\n" receive: none` |
| `nc -l P` (jedno połączenie) | `net.tcp port: P listen: true \|> select data` |

<a id="bytes-between-programs-and-redirections"></a>

## Bajty między programami i przekierowania

Potok między programami, których Nurt nie uruchamia jako poleceń, oraz przekierowania ich wyjścia zapisuje się za pomocą `run` i nie wymagają one powłoki:

| Bash | Nurt |
|---|---|
| `A \| B \| C` | `run ["A"] \|> run ["B"] input: stdin \|> run ["C"] input: stdin` albo `run [["A"], ["B"], ["C"]]` |
| `set -o pipefail; A \| B` | to samo z `pipefail: true` |
| `${PIPESTATUS[@]}` | pole `pipe_status` wyniku oraz `stages` z kodem zakończenia każdego programu |
| `A 2>&1 \| B` | `run ["A"] merge_stderr: true \|> run ["B"] input: stdin` |
| `A 2>&1` | `run ["A"] merge_stderr: true` albo `stderr: stdout` |
| `A > F`, `A >> F` | `run ["A"] stdout: "F"`, `run ["A"] stdout: "F" mode: append` |
| `A 2> F`, `A 2>> F` | `run ["A"] stderr: "F"`, `run ["A"] stderr: "F" mode: append` |
| `A &> F` | `run ["A"] stdout: "F" stderr: stdout` |
| `A < F` | `run ["A"] stdin_file: "F"` |
| `A 3> F`, `A 3>> F`, `A 3< F`, `A 3<> F` | `run ["A"] fds: {"3": ">F"}`, `{"3": ">>F"}`, `{"3": "<F"}`, `{"3": "<>F"}` |

<a id="copies-process-substitution-and-coprocesses"></a>

## Kopie, podstawienie procesów i koprocesy

| Bash | Nurt |
|---|---|
| `A \| tee F` | `run ["A"] tee: ["F"]` |
| `A \| tee -a F1 F2` | `run ["A"] tee: ["F1", "F2"] mode: append` |
| `set -C; A > F` | `run ["A"] stdout: "F" mode: create` |
| `$(A)` dla wierszy wyjścia | `run ["A"] \|> lines` |
| `P <(A) <(B)` | `run ["P", "<a>", "<b>"] as_file: {a: ["A"], b: ["B"]}` |
| `P >(A)` | `run ["P", "<a>"] as_sink: {a: ["A"]}`; odbiorca startuje po zakończeniu `P` |
| `coproc C { A; }`, `echo x >&${C[1]}; read y <&${C[0]}` | `run ["A"] coproc: "C" send: "x" receive: 1`; `close: true` kończy program |

Pliki przekierowania są zmianami uruchomienia: `undo` przywraca ich poprzednią zawartość.

<a id="assignments-text-and-arithmetic"></a>

## Przypisania, tekst i arytmetyka

`NAME=value` w osobnym wierszu staje się `let name = evaluate "value"`; nazwą jest zmienna zapisana małymi literami. Wartość złożona z samych cyfr jest liczbą (`i=0` staje się `let i = evaluate 0`), każda inna wartość jest tekstem. Inna zmienna wewnątrz wartości lub słowa jest miejscem na swoją wartość, zapisanym jako `"{@name}"`: `DIR="$BASE/app"` staje się `let dir = evaluate "{@base}/app"`. Wartość jest jednym kawałkiem tekstu, więc nie ma dzielenia na słowa ani rozwijania wzorców, tak jak w słowie powłoki z cudzysłowami. Zmienna, której nie definiuje żadne wcześniejsze `let` ani przypisanie, zachowuje swój błąd. `FOO=1 program` w jednym wierszu jest parametrem `env:` polecenia `run`.

`export NAME=value` i `unset NAME` bez programu po sobie to `session env: {"NAME": "value"}` i `session env: {"NAME": null}`: sesja zachowuje zmienną, a każde późniejsze `run` sesji ją dostaje. Przed programem zmienna zostaje w tym uruchomieniu (`env:`), tak jak przy `FOO=1 program`. `export NAME` bez wartości nie ma tłumaczenia. Trwałych zmiennych konta ani maszyny polecenie `session` nie zmienia; w Windows zapisuje się je przez `write "registry:/HKCU/Environment/NAME"`.

<a id="arithmetic-and-parameter-expansions"></a>

## Arytmetyka i rozwinięcia parametrów

`$(( … ))` jest wyrażeniem: tłumaczone są `+ - * % **`, porównania, `&& || !`, `<< >> & | ^ ~` oraz `a ? b : c`, a dzielenie całkowite `/` staje się `quotient(a, b)`, ponieważ `/` w Nurt daje liczbę. `i=$((i + 1))` staje się `let i = evaluate @i + 1`. Literały ósemkowe i szesnastkowe, przypisania wewnątrz wyrażenia oraz `$1` nie są tłumaczone.

Rozwinięcia parametrów są tłumaczone na funkcje języka wyrażeń:

| Bash | Nurt |
|---|---|
| `${v#p}`, `${v##p}` | `strip_prefix(@v, "p")`, `strip_prefix(@v, glob("p"), true)` |
| `${v%p}`, `${v%%p}` | `strip_suffix(@v, "p")`, `strip_suffix(@v, glob("p"), true)` |
| `${v/a/b}`, `${v//a/b}` | `replace_first(@v, "a", "b")`, `replace_text(@v, "a", "b")` |
| `${v:0:5}`, `${v: -3}` | `substring(@v, 0, 5)`, `substring(@v, -3)` |
| `${#v}` | `len(@v)` |
| `${v^^}`, `${v,,}`, `${v^}`, `${v,}` | `upper(@v)`, `lower(@v)`, `upper_first(@v)`, `lower_first(@v)` |
| `${v:-x}`, `${v:?msg}`, `${v:+x}` | `default(@v, "x")`, `require(@v, "msg")`, `choose(default(@v, "") != "", "x", "")` |

<a id="variables-set-by-the-shell"></a>

## Zmienne ustawiane przez powłokę

Zmienne, które powłoka ustawia sama, są faktami o działającym programie: `$$` to `pid()`, `$PPID` to `parent_pid()`, `$HOSTNAME` to `hostname()`, `$RANDOM` to `random(0..32767)` i w skrypcie `$#` to `len(@args)`. Zmienna skryptu o tej samej nazwie ma pierwszeństwo. `$HOME`, `$USER`, `$PWD` i `$TMPDIR` zachowują błąd ze wskazówką do `host` i `base`, `$?` jest nazwą `exit_code`, którą czyta warunek `when` i `while`, a `$SECONDS` to `to_int(elapsed() / 1s)`, czyli pełne sekundy działania, w wartości, w arytmetyce i w warunku. `${PIPESTATUS[n]}` nie jest tłumaczone; błąd wskazuje pole `pipe_status` wyniku `run` (`let r = run […]`, potem `@r.pipe_status`).

<a id="assignment-while-reading"></a>

## Przypisanie podczas odczytu

`${v:=x}` przypisuje podczas odczytu: staje się instrukcją `let v = evaluate default(@v, "x")` przed poleceniem, a rozwinięcie czyta `@v`; `: ${v:=x}` to tylko ta instrukcja. Przypisanie wewnątrz arytmetyki działa tak samo: `$((i += 2))` staje się `let i = evaluate @i + 2` i czyta `@i`, `$((++i))` i `$((i++))` zmieniają wartość o krok i czytają ją po kroku lub przed nim, a odczytywane są operatory `=`, `+=`, `-=`, `*=`, `/=`, `%=`, `<<=`, `>>=`, `&=`, `|=`, `^=` i `**=`. Wzorzec z `*`, `?` lub `[` jest dla `#` i `%` wzorcem glob, a dla `/` jest odrzucany.

```nurt example
let base = "/home/user/app"
let dir = "{@base}/build"
let i = 0
let i = @i + 1
let name = evaluate strip_suffix("report.txt", ".txt")
```

<a id="descriptors-and-connections"></a>

## Deskryptory i połączenia

Tłumaczenie zapisuje formy z tej tabeli oraz dwie dalsze:

| Bash | Nurt |
|---|---|
| `exec 3<>/dev/tcp/H/80; printf 'GET /\r\n' >&3; cat <&3` | `net.tcp "H" 80 send: "GET /\r\n" \|> select data` |
| `exec 3<>/dev/tcp/H/80; echo ping >&3; exec 3>&-` | `net.tcp "H" 80 send: "ping\n" receive: none` |

Połączenie, które otwarto i z którego nigdy nie czytano, wysyła zapisany do niego tekst i nie czeka na odpowiedź; `/dev/udp/` to `net.udp`. Podstawienie procesu z potokiem lub listą w środku, grupa koprocesu z kilkoma poleceniami i czytanie koprocesu do końca są odrzucane z podaniem powodu, bo każde z nich wymaga osobnego programu albo liczby wierszy (`receive: N`, `until: /pattern/`).

<a id="pipes-lists-and-sequences"></a>

## Potoki, listy i sekwencje

<!-- chapter: pipes-processes -->

Potok `A | B` staje się `A |> B`, gdy obie strony się tłumaczą. `find D -name P -delete` staje się `find "D" glob: "**/P" |> remove`. `xargs` i `find -exec` stają się etapem zmieniającym po `find` albo `run`, które otrzymuje `...@files.path`.

Podstawienie polecenia `$(CMD)` w argumencie jest potokiem w nawiasach: `git tag v1 "$(git rev-parse HEAD)"` to `run ["git", "tag", "v1", (run ["git", "rev-parse", "HEAD"])]`. Wyjście jest jednym słowem bez znaków końca wiersza na końcu, jak w `"$(…)"`, i nigdy nie jest dzielone na spacjach; program wewnętrzny, który zawodzi, zatrzymuje zewnętrzny, podczas gdy bash kontynuowałby z pustym słowem. Tłumacz nie zapisuje jeszcze tej formy.

`grep -o P F | sort | uniq -c`, z `| sort -rn` i `| head -N` na końcu, zlicza trafienia: staje się `search /P/ "F" only_matching: true |> sort text |> group by: text`, a następnie `|> sort count order: desc` i `|> first N`. `sort -n` bez `-r` kończy się `sort count`.

<a id="lists-as-one-block-of-steps"></a>

## Listy jako jeden blok kroków

Lista `A && B && C` lub `A ; B` z kilkoma poleceniami zmieniającymi staje się jednym blokiem `steps`: kroki są wykonywane po kolei, blok jest jednym wpisem kosza, a niepowodzenie dowolnego kroku wycofuje wcześniejsze (krok `run` jest wymieniany jako nieodwracalny). Dla dwóch poleceń zmieniających w jednym potoku odpowiedzią jest `E_ONE_EFFECT`; `candidates` ma blok `steps` jako pierwszy program, a `next_steps` ma osobne wywołania.

```text
mkdir -p /srv/out && cp -a /srv/in/data.csv /srv/out/
```

```nurt
steps {
    create "/srv/out" type: directory
    copy "/srv/in/data.csv" into: "/srv/out"
}
```

Lista z jednym poleceniem zmieniającym pozostaje tym poleceniem. `cd D && make && make install` staje się blokiem `steps` z dwóch kroków `run` z `cwd: "D"`.

<a id="processes-signals-and-limits"></a>

## Procesy, sygnały i limity

Polecenia sterujące procesami są tłumaczone na polecenia Nurt, a nie na powłokę:

| Bash | Nurt |
|---|---|
| `kill -9 4132`, `kill -KILL 4132` | `processes pid: 4132 \|> stop signal: kill` |
| `kill -USR1 4132`, `kill -s USR1 4132`, `kill -n 10 4132` | `processes pid: 4132 \|> signal usr1` (numer jest odczytywany tak, jak robi to `kill`, według działającego systemu) |
| `kill -l` | `signals` |
| `killall -HUP nginx`, `pkill -USR1 nginx` | `processes name: "nginx" \|> stop signal: hangup`, `processes name: "nginx" \|> signal usr1` (`pkill` dopasowuje nazwę, a nie cały wiersz poleceń, i jest tłumaczeniem prawdopodobnym) |

<a id="limits-and-priorities"></a>

## Limity i priorytety

| Bash | Nurt |
|---|---|
| `ulimit -n 4096`, `-u`, `-c 0`, `-t`, `-v`, `-s`, `-f` | `session max_open_files: 4096`, `max_processes:`, `core_dump: false`, `max_cpu:`, `max_memory:`, `max_stack:`, `max_file_size:` (kibibajty i sekundy są przeliczane); `ulimit -a` to `limits` |
| `umask 022` | `session umask: "022"`; samo `umask` to `limits` |
| `nice -n 10 CMD`, `nice -10 CMD` | `run [...] priority: 10` (tłumaczenie `CMD` z parametrem `priority`; `CMD` musi być programem) |
| `ionice -c 3 CMD`, `ionice -c 2 -n 7 CMD` | `run [...] io_priority: idle`, `io_priority: low` |
| `renice -n 10 -p 4132`, `renice 10 4132` | `processes pid: 4132 \|> renice 10` |
| `ionice -c 3 -p 4132` | `processes pid: 4132 \|> renice io_priority: idle` |

`ulimit` i `umask` wpisane osobno zmieniają powłokę, więc stają się stanem
sesji; `limits` odczytuje to, co dziedziczą programy. Limit w kibibajtach jest
przeliczany na rozmiar, a `unlimited` nie ma tłumaczenia. Flaga, która nie ma
parametru, taka jak `ulimit -l`, kończy się błędem `E_UNCORRECTABLE` z listą
parametrów.

<a id="detached-programs-jobs-and-exec"></a>

## Programy odłączone, zadania i `exec`

| Bash | Nurt |
|---|---|
| `nohup CMD`, `nohup CMD &` | `run [...] background: true`; nadzorca zadania jest odłączony od terminala i od sesji, więc sygnał rozłączenia nie dociera do programu; `CMD`, które nie jest programem, tłumaczy się bez przedrostka |
| `disown`, `disown %1` | `jobs state: running \|> disown`, `jobs "j1" \|> disown` |
| `wait`, `wait %1` | `jobs wait: 1h until: all_finished`, `jobs "j1" wait: 1h`; rekordy zawierają kody zakończenia |
| `exec CMD ARGS` | `exec [...] cwd: "D"`: proces jest zastępowany po zakończeniu programu (zob. `exec`) |

<a id="conditions"></a>

## Warunki

<!-- chapter: control-flow -->

`if`, `elif` i `else` stają się `when`, `otherwise when` i `otherwise`. Testy `[ … ]`, `[[ … ]]` i `test` stają się wyrażeniem `bool`: `-e`, `-f`, `-d`, `-L`, `-s` (testy plików, sprawdzane przez `exists` i `info`), `-z`, `-n`, `=`, `==`, `!=`, `=~` (wyrażenie regularne), `-eq`, `-ne`, `-gt`, `-ge`, `-lt`, `-le`, z `!`, `-a`, `-o`, `&&` i `||` jako `not`, `and` i `or`. Polecenie użyte jako warunek (`if systemctl is-active x`) ma tłumaczenie tylko wtedy, gdy jest `run`; jego kodem zakończenia jest `@r.exit_code == 0` po `let r = run …`, a tłumaczenie umieszcza oba w bloku `steps`, ponieważ `let` wiążące `run` jest dozwolone tylko wewnątrz `steps { … }`; na najwyższym poziomie to samo `let` daje `E_ONE_EFFECT`.

```text
if [ -f /srv/a ]; then rm /srv/a; fi
```

```nurt
when exists("/srv/a") and ((info "/srv/a" |> first 1)).type == "file" {
    remove "/srv/a" on_missing: error
}
```

<a id="case-and-conditional-lists"></a>

## `case` i listy warunkowe

`case` staje się tym samym łańcuchem: każdy wzorzec to `==` dla literału i `~` dla wzorca z `*`, `?` lub `[…]`, `a|b)` to `or`, a `*)` to `otherwise`.

`test -f F || CMD` i `[ … ] || CMD` stają się `when not (…) { CMD }`. `CMD || true` to `CMD` z założeniem, że jego niepowodzenie nie jest już ignorowane. Każde inne `A || B` oraz lista mieszająca `&&` i `||` staje się łańcuchem języka, `A || B` albo `A && B || C`, gdy każdy składnik tłumaczy się na jeden wiersz: `make || exit 2` to `run ["make"] cwd: "/srv/app" || exit 2`. Składnik będący polecenie złożonym nie ma tłumaczenia: błąd wymienia składniki jako osobne programy. `[ … ] && CMD` to `when … { CMD }`.

<a id="loops"></a>

## Pętle

`for x in PATTERN; do … done` staje się `each (find … ) as x { … }`: zmienna jest rekordem, a `$x` staje się `@x.path`. `for x in $(CMD)` to `each (CMD) as x`, gdy `CMD` odczytuje rekordy. `for x in a b c` to `each ["a", "b", "c"] as x`. `for x in "$@"` to `each @args as x` z parametrem skryptu `args`. `while [ … ]; do … done` staje się `while … { … }`, a `until [ … ]; do …; sleep N; done` staje się `repeat until: … every: Ns { … }` (treść wykonuje się raz przed pierwszym testem, co tłumaczenie zgłasza jako założenie). `break` i `continue` pozostają bez zmian.

Rozwijanie nawiasów klamrowych odbywa się tak jak w powłoce, przed uruchomieniem programu: `rm -f /srv/{a,b}.tmp` to `remove "/srv/a.tmp" "/srv/b.tmp"`, a `{1..3}`, `{01..10}`, `{1..10..2}` i `{a..e}` dają swoje elementy. Kilka grup daje wszystkie kombinacje, od lewej, jak w bash. Grupa w cudzysłowie, grupa bez przecinka i `..` (`{}`, `{a}`) oraz słowo o więcej niż 1000 rozwiniętych elementów nie są rozwijane. W `for` pętla `for i in {1..10}` to `each 1..10 as i { … }`, a każda inna lista jest listą swoich słów.

<a id="counted-loops-and-select"></a>

## Pętle liczone i `select`

Arytmetyczne `for ((i=A; i<=B; i+=S))` z granicami będącymi liczbami całkowitymi staje się `each A..B as i step: S { … }` (`i<B` kończy się na `B - 1`). `select v in a b; do … done` staje się `repeat until: false { let v = ask "#? " choices: ["a", "b"] … }`, które kończy `break` w treści. `while read l; do … done < FILE` staje się `each (lines "FILE") as l { … }`. Nie są tłumaczone: arytmetyczne `for`, którego granice nie są zapisanymi liczbami całkowitymi, treść pętli używająca `$x` wewnątrz dłuższego tekstu (należy zapisać `@x.path`) oraz potok do `while read`.

<a id="functions-and-script-parameters"></a>

## Funkcje i parametry skryptu

`f() { … }` i `function f { … }` stają się `define f(…) { … }`. Parametr jest nazywany od zmiennej, która przyjmuje `$1`, `$2` (`dir="$1"`, `days=${2:-30}`), a w przeciwnym razie nazywa się `arg1`, `arg2`, z adnotacją w raporcie. Wywołanie `f x y` staje się `f("x", "y")`.

W skrypcie `$1`, `$2` i `$@` poza funkcjami stają się blokiem `params`, który rozpoczyna program, typ jest wyprowadzany z użycia (`path` dla operandu `rm`, `cp` i testów plików, `int` dla `-eq`, `-gt` i innych testów liczbowych, w przeciwnym razie `text`), wartość domyślna `${2:-30}` jest wartością domyślną parametru, `shift` przesuwa numerację, `$@` jest listą `args`, `${10}` i dalsze są parametrami jak `$1` do `$9` (`$10` to `$1` i znak `0`, jak w bash), a `getopts` deklaruje jeden parametr na opcję: `bool` dla flagi, `text` dla opcji z argumentem. Program jest wywoływany przez `nurt run script.nurt dir: "/srv" days: 7`.

```text
dir="$1"
keep=${2:-7}
rm -rf "$dir"
```

```nurt
params {
    dir: path
    keep: text = "7"
}
remove @dir
```

<a id="http-server-and-websocket"></a>

## Serwer HTTP i WebSocket

<!-- chapter: servers-events-input -->

| Bash | Nurt |
|---|---|
| `python3 -m http.server 8080` | `http.serve 8080 root: "/home/user/www"` |
| `python3 -m http.server 8080 --bind 0.0.0.0` | `http.serve 8080 host: "0.0.0.0" root: "/home/user/www"` |
| serwer odpowiadający `ok` na `/health` | `http.serve 8080 handler: (filter path == "/health" \|> select status: 200 body: "ok")` |
| `websocat ws://localhost:8080/ws` z jedną wiadomością | `ws.connect "ws://localhost:8080/ws" send: "hello"` |
| `websocat -n1 wss://host/ws` | `ws.connect "wss://host/ws" receive: 1` |

Serwer zatrzymuje się po anulowaniu, po `duration` albo po `max_requests`
odpowiedziach i zwraca rekord ze swoimi licznikami.

<a id="file-events"></a>

## Zdarzenia plików

| Bash | Nurt |
|---|---|
| `inotifywait -m -e modify,create /home/user/incoming` | `watch "/home/user/incoming" events: [modify, create]` |
| `inotifywait -e create -t 600 /home/user/incoming` | `watch "/home/user/incoming" events: [create] count: 1 duration: 10m` |
| `fswatch -r /home/user/app/src` | `watch "/home/user/app/src"` |

Polecenie tylko odczytuje i kończy się po `count` rekordach albo po `duration`.

<a id="standard-input"></a>

## Standardowe wejście

| Bash | Nurt |
|---|---|
| `cat` albo `while read line` nad potokiem | `stdin \|> filter text ~ /error/i` |
| `jq '.[] \| select(.status != "ok")'` na potoku | `stdin as: json \|> filter status != "ok"` |

Polecenie odrzuca terminal, chyba że `terminal: true`, i odczytuje najwyżej `max_bytes`.

<a id="administration-of-accounts-mounts-and-the-kernel"></a>

## Administracja kontami, montowaniami i jądrem

<!-- chapter: administration -->

| Bash | Nurt |
|---|---|
| `mkfifo [-m MODE] P` | `create "P" type: fifo mode: "MODE"` |
| `mknod P p`, `mknod P c|b MAJOR MINOR` | `create "P" type: fifo`, `create "P" type: device kind: char|block major: MAJOR minor: MINOR` |
| `useradd [-m] [-s SHELL] [-d HOME] [-G G1,G2] [-c TEXT] [-u UID] [-r] NAME` | `accounts.create name: "NAME" …` |
| `usermod [-s] [-d] [-G] [-c] [-L or -U] NAME` | `accounts.modify name: "NAME" …` (`-L` to `lock: true`, `-U` to `lock: false`) |
| `usermod -aG GROUP NAME` | `groups.add_member name: "GROUP" member: "NAME"` |
| `userdel [-r] NAME` | `accounts.remove name: "NAME" keep_home: true`; z `-r`, `keep_home: false` |
| `groupadd [-g GID] [-r] NAME`, `groupdel NAME` | `groups.create name: "NAME" …`, `groups.remove name: "NAME"` |
| `gpasswd -a USER GROUP`, `gpasswd -d USER GROUP` | `groups.add_member`, `groups.remove_member` |
| `passwd NAME` | `accounts.password name: "NAME"`; hasło pochodzi z odwołania do sekretu silnika, nigdy z programu |
| `mount [-t T] [-o O1,O2] DEVICE TARGET`, `umount TARGET` | `mount device: "DEVICE" target: "TARGET" type: "T" options: ["O1", "O2"]`, `unmount target: "TARGET"` |
| `sysctl -w KEY=VALUE` (jeden klucz na wywołanie) | `sysctl.set key: "KEY" value: "VALUE"` |

<a id="modules-and-firewall"></a>

## Moduły i zapora

| Bash | Nurt |
|---|---|
| `modprobe MODULE [PARAM…]`, `modprobe -r MODULE`, `rmmod MODULE` | `modules.load name: "MODULE" params: […]`, `modules.unload name: "MODULE"` |
| `ufw allow or deny PORT[/PROTO]`, `ufw allow from SOURCE to any port PORT proto PROTO` | `firewall.allow` lub `firewall.deny` z `port: PORT protocol: "PROTO" source: "SOURCE"` |
| `firewall-cmd [--zone=Z] --add-port=PORT/PROTO`, `--remove-port=…` | `firewall.allow port: PORT protocol: "PROTO" zone: "Z"`, `firewall.remove …` |
| `nft add rule … input or output tcp or udp dport PORT accept or drop`, `iptables -A INPUT or OUTPUT -p tcp or udp --dport PORT -j ACCEPT or DROP [-s SOURCE]` | `firewall.allow` lub `firewall.deny` z `port: PORT protocol: "tcp" direction: "in"` lub `"out"` |

<a id="routes-name-servers-clock-power-and-disks"></a>

## Trasy, serwery nazw, zegar, zasilanie i dyski

| Bash | Nurt |
|---|---|
| `ip route add DEST via GW dev IF metric N`, `ip route del DEST` | `network.route_add destination: "DEST" gateway: "GW" interface: "IF" metric: N`, `network.route_remove destination: "DEST"` |
| `resolvectl dns IF SERVER…` | `network.dns_set interface: "IF" servers: ["SERVER", …]` |
| `timedatectl set-timezone ZONE`, `date -s "TIME"` | `clock.timezone_set "ZONE"`, `clock.set "TIME"` |
| `shutdown -r or -h [now or +MINUTES] [MESSAGE]`, `shutdown -c`, `reboot`, `poweroff`, `halt` | `power.restart` lub `power.shutdown` z `delay: Nm` i `message: "…"`, `power.cancel`, `power.restart`, `power.shutdown` |
| `parted -s DEVICE rm N`, `parted -s DEVICE mkpart … START END` | `disks.partition device: "DEVICE" action: "delete" number: N`, `action: "create" start: "START" end: "END"` |
| `mkfs.FS [-L LABEL] DEVICE`, `mkfs -t FS DEVICE` | `disks.format device: "DEVICE" fs: "FS" label: "LABEL"` |
| `sqlite3 DB "SQL"` | `sql "DB" "SQL"` |

Reguła wykraczająca poza regułę portu (`iptables -t nat …`, reguła z modułem dopasowania) jest uruchamiana przez `run ["iptables", …] cwd: "/"`, a z `privilege: elevated`, gdy została zapisana z `sudo`. Postać z opcją, która nie ma odpowiednika, jest błędem wskazującym tę opcję. `sudo` przed którymkolwiek z tych poleceń dodaje `privilege: elevated`, jak przy każdym poleceniu.

<a id="background-jobs-and-waiting"></a>

## Zadania w tle i oczekiwanie

| Bash | Nurt |
|---|---|
| `CMD &` | `run ["CMD"] background: true`, co zwraca zadanie z identyfikatorem |
| `wait` | `jobs until: all_finished wait: 10m` |
| `wait PID1 PID2` | `jobs ["j1", "j2"] until: all_finished wait: 10m` |
| `wait -n` | `jobs ["j1", "j2"] until: any_finished wait: 10m` |
| `wait` zatrzymujące się przy pierwszym niepowodzeniu | `jobs ["j1", "j2"] until: any_failed wait: 10m` |
| `kill %1 %2` | `jobs ["j1", "j2"] state: running \|> stop` |
| `xargs -P4 -n8 CMD` | `find … \|> run ["CMD"] batch: 8 parallel: 4` |

Zobacz [parallel-tasks](parallel-tasks.md).

<a id="exit-return-source-and-trap"></a>

## Exit, return, source i trap

<!-- chapter: shell-scripts -->

`exit N` to `exit N`: kod wyjścia procesu `nurt`, którego nie zmieniają sprzątania opisane niżej. `exit` wewnątrz funkcji kończy w bashu cały skrypt i jest tu odrzucane; funkcję kończy się przez `return`. `return N` to `return N`, wartość funkcji, a nie kod wyjścia, który zawodzi wywołującego, więc tłumaczenie jest prawdopodobne i podaje swoje założenie. `source F` i `. F` z zapisanym wprost plikiem to `import "F"`: funkcje pliku są wczytywane przed powiązaniem programu.

<a id="traps-groups-and-options-of-the-shell"></a>

## Pułapki, grupy i opcje powłoki

`trap 'CMD' EXIT` to `on_exit { CMD }`, a `trap 'CMD' INT`, `TERM` i `HUP` to `on_signal interrupt { CMD }`, `on_signal terminate { CMD }` i `on_signal hangup { CMD }`; trap na `ERR` jest odrzucany, ponieważ postacią języka jest `try { … } on_error { … }` wokół poleceń. Grupa `{ …; }` z kilkoma poleceniami zmieniającymi to blok `steps`. `set -e`, `set -u` i `set -o pipefail` są zachowaniem języka: program zatrzymuje się na pierwszym błędzie, nieznana nazwa jest błędem przed jakimkolwiek skutkiem, a potok kończy się niepowodzeniem, gdy zawiedzie jeden z jego etapów. `set -x` … `set +x` to blok `with trace: true { … }`, a `set -x` na początku skryptu to opcja `--trace`; ślad jest składnikiem raportu `trace`, jednym wierszem dla każdej instrukcji, gałęzi i iteracji.

```text
trap 'rm -f /srv/app/.lock' EXIT
make || exit 2
```

```nurt
on_exit {
    remove "/srv/app/.lock" on_missing: skip
}
run ["make"] cwd: "/srv/app" || exit 2
```

<a id="what-is-rejected"></a>

## Co jest odrzucane

Podpowłoka `( … )` jest blokiem `steps { … }` (pojedyncze polecenie pozostaje bez zmian). `read -p "Q: " v` to `let v = ask "Q: "`, a `$v` staje się `@v.value`. `eval "tekst"` z tekstem zapisanym w skrypcie jest tłumaczeniem tego tekstu; `eval "$cmd"` nie ma tłumaczenia, ponieważ program budowany w czasie działania to polecenie `eval` języka. Tylko postacie zależne od samej powłoki nie mają tłumaczenia: `read -s`, `read -t`, `read` kilku nazw, `eval` tekstu budowanego w czasie działania oraz dokumenty here inne niż `cat > file`. `cd D && CMD` jest tłumaczone tylko dla ścieżki bezwzględnej w tym samym wierszu, jako `cwd` polecenia `run` lub jako ścieżki rozwiązywane względem `D`; inne użycia `cd` są odrzucane z adnotacją o parametrze wywołania `base`. Skrypt, który potrzebuje którejś z nich, działa bez zmian jako plik wykonywalny z wierszem `#!`, `run ["/srv/app/script.sh"] cwd: "/srv/app"`; `run ["bash", "script.sh"]` jest odrzucane błędem `E_SHELL_DENIED`, dopóki `run.denied_shells` wymienia `bash` (domyślnie). Postać bez tłumaczenia jest nazwana razem z jej miejscem w skrypcie i problemem; należy zapisać ją w Nurt (`each`, `while`, `repeat`, `when`, `steps`) albo wysłać jej polecenia jako osobne programy. Błąd nigdy nie proponuje powłoki.

<a id="scripts"></a>

## Skrypty

Polecenie `nurt migrate` tłumaczy skrypt na program Nurt z warunkami, pętlami, funkcjami i `params` oraz zgłasza to, czego nie udało się przetłumaczyć. Nagłówek pliku programu i raport (`untranslated`, na przykład `lines 7, 12`) nazywają miejsce każdej instrukcji bez tłumaczenia; każda z nich pozostaje komentarzem z kodem błędu, problemem i poprawką. Funkcja zdefiniowana w skrypcie jest `define`, a jej późniejsze wywołania są wywołaniami.

Parametr `shell` polecenia `run` oraz wywołania `run ["bash", "-c", …]`, `run ["sh", "-c", …]`, `run ["pwsh", "-Command", …]` i `run ["cmd", "/C", …]` pozostają wyłącznie trybem zgodności; żadne tłumaczenie, błąd ani raport ich nie proponuje, a powłoki z `run.denied_shells` (domyślnie `bash`, `sh`, `dash` i `ash`) są odrzucane z błędem `E_SHELL_DENIED`.

<a id="script-state"></a>

## Stan skryptu

`nurt migrate` śledzi stan, który buduje skrypt. Zmienna, której przypisano wartość dosłowną (`out=build`, `n=$((a + b))` ze znanymi `a` i `b`), jest zastępowana tą wartością tam, gdzie powłoka rozwinęłaby zmienną; cytowanie zachowuje znaczenie, a wartość, która zmieniłaby podział słowa przez powłokę, nie jest wstawiana i zmienna zachowuje swój błąd. Zmienna przypisana z polecenia, w gałęzi, w pętli albo przez `read` od tego miejsca nie jest znana i nigdy nie jest zgadywana. Wewnątrz warunku, pętli albo funkcji jako znana jest czytana tylko zmienna, którą cały skrypt przypisuje raz.

Samotne `cd D` z dosłowną ścieżką przesuwa katalog, w którym czytane są następne instrukcje, a program bez `cd` działa w katalogu z `--base` (`cwd`). Każde inne `cd` czyni katalog nieznanym i ścieżka względna jest wtedy odrzucana.

<a id="whole-scripts"></a>

## Całe skrypty

Gdy taki odczyt zostawia instrukcję bez tłumaczenia, cały skrypt bierze kompilator `nurt migrate`. Zmienna staje się nazwaną wartością czytaną w czasie działania programu (`let home = evaluate default(env("HOME"), "")`), `$(CMD)` wartością z wyjściem polecenia, `cd` katalogiem `cwd` następnych poleceń, `set -e` dopiskiem `|| exit exit_code`, a treść funkcji stoi w miejscu jej wywołania. Argumenty skryptu to parametr `args`: `nurt run FILE args: '["a", "b"]'`. Każde polecenie skryptu jest wtedy wywołaniem `run`, więc program robi to samo co skrypt i jest dłuższy od napisanego ręcznie. `source` czyta pliki, które tylko ustawiają zmienne: `activate` środowiska wirtualnego, `~/.local/bin/env`, `~/.cargo/env` i `/etc/os-release`. Instrukcja bez tłumaczenia pozostawia nieznane to, co by ustawiła: późniejsza instrukcja, która czyta taką zmienną, działa w takim katalogu albo wywołuje taką funkcję, także nie jest tłumaczona, więc żadne polecenie nie działa z dawną ani pustą wartością.

<a id="interpreter-fragments"></a>

## Fragmenty interpretera

Polecenie, którego znaczenie jest znane dopiero w czasie działania skryptu, trafia samo do wbudowanego interpretera Nurta: `run ["nurt", "bash", "-c", …]`; powłoka systemu pozostaje zabroniona. Raport nazywa je statusem `interpreted`, polem `fragments` i wierszami `# interpreted:` programu.

| Bash | Tłumaczenie |
|---|---|
| `eval $text` wartości, którą skrypt nadał raz, na najwyższym poziomie | tekst przetłumaczony na miejscu |
| `eval "$text"` każdej innej wartości | fragment, który widzi każdą zmienną i funkcję |
| `source F`, `. F` pliku, który istnieje w chwili tłumaczenia skryptu | plik przetłumaczony na miejscu: jego zmienne, funkcje i katalog są zmiennymi, funkcjami i katalogiem programu |
| `source F` pliku, który skrypt wskazuje dopiero w czasie działania | fragment, który widzi każdą zmienną i funkcję; funkcje definiowane przez plik nie są znane programowi, więc gdy późniejsze polecenie nie jest poleceniem powłoki ani funkcją skryptu, ostatni fragment zaczyna się od `source` |
| `getopts SPEC NAME` | fragment; `OPTIND`, `OPTARG` i `NAME` wracają |
| `read` z terminala, `-n`, `-t`, `-d` albo z zachętą | fragment; nazwy, które czyta, wracają, a bez nazwy `REPLY`; wraca też tablica z `read -a` |
| `${!name}` | fragment, który wypisuje wartość |
| `umask go-w` | interpreter wylicza maskę, a `session umask` ją ustawia |
| `exec 3>&1`, później `>&3` | `>&3` pisze na standardowe wyjście skryptu, także wewnątrz `$( … )` |
| `${PIPESTATUS[n]}` | pole `pipe_status` poprzedniego potoku |
| `CMD > F 2>&1 &` | interpreter uruchamia polecenie z jego przekierowaniami jako zadanie; `$!` to identyfikator zadania |
| `wait`, `wait $!` | `jobs wait: 1h until: all_finished`, `jobs "j1" wait: 1h` |
| każda inna instrukcja bez formy w Nurt, na przykład `case` z `;;&` | fragment; zmienne i tablice, które ustawia, wracają |
| funkcja bez formy w Nurt | funkcja pozostaje tekstem powłoki, a każde jej wywołanie jest fragmentem |
| instrukcja, która zmienia powłokę dla następnych instrukcji (`ulimit`, `trap` dla sygnału albo w funkcji, `declare -A`, `kill $!`), plik z funkcjami wskazany dopiero w czasie działania | ostatni fragment: ta instrukcja i reszta skryptu, z dotychczasowym stanem; program kończy się jego kodem wyjścia |

Fragment widzi tylko zmienne, które wymienia jego tekst, poza `eval` i `source` tekstu albo pliku, który nie jest znany: te widzą każdą zmienną (do 256; skrypt z większą liczbą jest odrzucany jako `fragment_state`). Jego zmiany zmiennych i katalogu oraz `exit` wracają do programu. Fragment nigdy nie zawiera całego skryptu: gdy przed instrukcją nic nie zostało przetłumaczone, instrukcja jest odrzucana. Programy uruchamiane przez fragment podlegają tym samym blokadom i temu samemu dziennikowi co reszta programu. Raport oznacza każdą instrukcję ostatniego fragmentu jako `interpreted` i podaje, dlaczego fragment zaczyna się w tym miejscu.

<a id="script-output"></a>

## Wyjście skryptu

Tekst `echo` albo `printf` z wartością znaną dopiero w czasie działania (zmienna pętli, parametr) jest zapisywany przez `format`. `A > F` zapisuje plik tylko tam, gdzie bajty są takie same jak w powłoce: `cat F > G` to `copy`, a liczba z potoku to `count`; `ls`, `grep`, `head` i podobne pokazują w Nurt tabelę, więc ich przekierowanie jest odrzucane. Wynik polecenia (`v=$(cat plik)`) jest listą, nie tekstem, i nie wchodzi do tekstu. Zmierzone pokrycie opisuje `docs/conventions/migration-measures.md`.

<a id="configuring-the-shell"></a>

## Konfiguracja powłoki

Instrukcje `~/.bashrc` i `~/.inputrc`, które konfigurują powłokę interaktywną, mają odpowiednie słowo powłoki `nurt`. W sesji albo w `init.nurt` są tłumaczone, gdy są zapisane w notacji bash, a `source ~/.bashrc` tłumaczy cały plik instrukcja po instrukcji, pomija polecenia złożone i podaje liczbę instrukcji, których nie udało się przetłumaczyć. Zob. [interactive-shell](interactive-shell.md).

| Bash | Nurt |
|---|---|
| `alias ll='ls -l'`, `unalias ll`, `unalias -a` | `alias ll = "ls -l"`, `unalias ll`, `unalias -a` |
| `source F`, `. F` | `source "F"`; początkowe `~` albo `$HOME/` oznacza katalog domowy |
| `PS1='\u@\h:\w\$ '` | `prompt "{user}@{host}:{dir}{sigil} "`; `\W`, `\t`, `\j`, `\n`, kolory `\e[…m` i `$(__git_ps1 " (%s)")` są tłumaczone, każde inne podstawienie jest pomijane |
| `bind '"\C-x": clear-screen'`, `bind -m vi-command '"x": undo'`, `bind '"\C-g": "git status"'` | `bind "ctrl-x" clear-screen`, `bind normal "x" undo`, `bind "ctrl-g" insert "git status"`; `\M-x` i `\ex` to `alt-x` |
| `set -o vi`, `set -o emacs`, `bind 'set editing-mode vi'` | `edit_mode vi`, `edit_mode emacs` |

<a id="history-and-completion"></a>

## Historia i uzupełnianie

| Bash | Nurt |
|---|---|
| `history 20`, `fc -ln -5`, `fc -s old=new cmd` | `shell_history 20`, `fc -l -n -5`, `fc -s old=new cmd` |
| `!!`, `!$`, `!n`, `!prefix`, `^old^new` | Te same formy w sesji interaktywnej |
| `complete -W 'a b' cmd`, `complete -f cmd`, `complete -A hostname ssh` | `complete cmd words: "a b"`, `complete cmd args: files`, `complete ssh args: ssh-hosts` |
| `compgen -W 'a b' -- x`, `compgen -f x` | `complete list words: "a b" prefix: "x"`, `complete list args: files prefix: "x"` |
| `bash -c 'LINE'`, `sh -c 'LINE'` | `nurt -c 'LINE'`; wiersz jest tłumaczony jak powyżej |

Funkcja uzupełniania (`complete -F`), klawisz przypisany do polecenia powłoki (`bind -x`) i znak zachęty uruchamiający polecenia nie są tłumaczone.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
