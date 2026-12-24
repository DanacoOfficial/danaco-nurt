---
title: Nurt dla użytkowników basha
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/cheatsheets/nurt-for-bash-users.md -->
<!-- Responsibility:   Documents Nurt for bash users. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-06 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
<a id="nurt-for-bash-users"></a>

# Nurt dla użytkowników basha

Każdy wiersz zestawia polecenie Bash z jego postacią w Nurt. Ostatnia kolumna podaje, czy Nurt poprawia nawyk automatycznie, odrzuca go błędem zawierającym poprawkę, czy odrzuca go błędem bez programu i prosi o program z danego wiersza.

Ścieżki pochodzą z hosta z systemem Linux, a parametr wywołania `base` ma wartość `/home/user/app`.

<a id="files-and-directories"></a>

## Pliki i katalogi

| Reguła | Bash | Nurt | Wynik |
|---|---|---|---|
| B01 | `rm -rf /home/user/app/build` | `remove "/home/user/app/build"` | poprawiane automatycznie: rekurencja jest domyślna, a brakująca ścieżka jest pomijana |
| B01c | `rm -f /home/user/app/{a,b}.tmp` | `remove "/home/user/app/a.tmp" "/home/user/app/b.tmp" recursive: false` | poprawiane automatycznie: nawiasy klamrowe są rozwijane tak jak w powłoce; `for i in {1..10}` to `each 1..10 as i { … }` |
| B01b | `rm -- /home/user/app/a.txt` | `remove "/home/user/app/a.txt" recursive: false on_missing: error` | poprawiane automatycznie: `--` kończy opcje w `rm`, `cp`, `mv`, `mkdir`, `touch` i `cat`; słowa po nim są ścieżkami |
| B02 | `rm /home/user/app/build/*.tmp` | `find "/home/user/app/build" glob: "*.tmp" depth: 1 hidden: false type: any \|> filter type != "directory" \|> remove recursive: false on_missing: error` | poprawiane automatycznie: wzorzec glob jest rozwijany tak jak w bashu, bez rekurencji |
| B03 | `mv /home/user/a.txt /home/user/archive` | `move "/home/user/a.txt" to: "/home/user/archive"` | poprawiane automatycznie |
| B04 | `cp -r /home/user/app /home/user/backup` | `copy "/home/user/app" to: "/home/user/backup" preserve: false` | poprawiane automatycznie |
| B05 | `mkdir -p /home/user/app/out` | `create "/home/user/app/out" type: directory` | poprawiane automatycznie |
| B06 | `touch /home/user/app/a.txt` | `create "/home/user/app/a.txt" type: file on_exists: touch` | poprawiane automatycznie |
| B07 | `chmod -R 755 /home/user/app/bin` | `attributes "/home/user/app/bin" mode: "755" recursive: true` | poprawiane automatycznie |
| B09 | `ln -s /home/user/app/src /home/user/link` | `create "/home/user/link" type: link target: "/home/user/app/src"` | poprawiane automatycznie |
| B13 | `ls -la /home/user/app` | `list "/home/user/app" \|> select [mode, owner, group, size, modified, name]` | poprawiane automatycznie |
| B14 | `find /home/user/app -name '*.go' -type f` | `find "/home/user/app" glob: "**/*.go" type: file` | poprawiane automatycznie |
| B37 | `stat /home/user/app/a.txt` | `info "/home/user/app/a.txt"` | poprawiane automatycznie |

<a id="reading-and-searching-text"></a>

## Odczyt i wyszukiwanie tekstu

| Reguła | Bash | Nurt | Wynik |
|---|---|---|---|
| B10 | `cat /home/user/app/a.txt` | `read "/home/user/app/a.txt"` | poprawiane automatycznie |
| B11 | `tail -n 20 /home/user/app/a.log` | `read "/home/user/app/a.log" last: 20` | poprawiane automatycznie |
| B12 | `wc -l /home/user/app/a.txt` | `lines "/home/user/app/a.txt" \|> count` | poprawiane automatycznie |
| B15 | `grep -rni 'todo' /home/user/app/src` | `search /todo/ "/home/user/app/src" case_sensitive: false` | poprawiane automatycznie: wzorzec w składni podstawowego wyrażenia regularnego jest konwertowany z założeniem, które nazywa raport |
| B16 | `sed -i 's/oldName/newName/g' /home/user/app/a.go` | `replace /oldName/ "newName" in: ["/home/user/app/a.go"]` | poprawiane automatycznie |
| B17 | `sed -n '10,20p' /home/user/app/a.go` | `read "/home/user/app/a.go" lines: 10..20` | poprawiane automatycznie |
| B37b | `sha256sum /home/user/app/a.tar.gz` | `hash "/home/user/app/a.tar.gz"` | poprawiane automatycznie |
| B37c | `diff /home/user/a.txt /home/user/b.txt` | `diff "/home/user/a.txt" "/home/user/b.txt"` | poprawiane automatycznie |
| B37d | `du -h /home/user/app` | `list "/home/user/app" depth: 1 type: directory view: sizes` | poprawiane automatycznie: podkatalogi pierwszego poziomu z sumami rozmiarów |

<a id="writing-text"></a>

## Zapis tekstu

| Reguła | Bash | Nurt | Wynik |
|---|---|---|---|
| B19 | `echo "dist/" >> /home/user/app/.gitignore` | `write "/home/user/app/.gitignore" "dist/\n" mode: append` | poprawiane automatycznie |

<a id="archives"></a>

## Archiwa

| Reguła | Bash | Nurt | Wynik |
|---|---|---|---|
| B34 | `tar -xzf /home/user/dl/data.tar.gz -C /home/user/data` | `archive.extract "/home/user/dl/data.tar.gz" into: "/home/user/data"` | poprawiane automatycznie |
| B34b | `gzip /home/user/app/a.log` | `compress "/home/user/app/a.log" keep: false` | poprawiane automatycznie |

<a id="processes-and-system"></a>

## Procesy i system

| Reguła | Bash | Nurt | Wynik |
|---|---|---|---|
| B35a | `ps aux` | `processes` | poprawiane automatycznie |
| B35b | `df -h` | `disks` | poprawiane automatycznie |
| B35f | `df -h /home/user` | `disks "/home/user"` | poprawiane automatycznie |
| B35c | `ss -ltnp` | `ports protocol: tcp` | poprawiane automatycznie |
| B35d | `printenv` | `environment` | poprawiane automatycznie |
| B35e | `which git` | `program.find "git"` | poprawiane automatycznie |
| B36 | `kill -9 4132` | `processes pid: 4132 \|> stop signal: kill` | poprawiane automatycznie |
| B36b | `kill -USR1 4132` | `processes pid: 4132 \|> signal usr1` | poprawiane automatycznie: program działa dalej po sygnale; stop zakończyłby go po grace |
| B36c | `kill -l` | `signals` | poprawiane automatycznie |
| B36d | `killall -HUP nginx` | `processes name: "nginx" \|> stop signal: hangup` | poprawiane automatycznie |
| B36e | `renice -n 10 -p 4132` | `processes pid: 4132 \|> renice 10` | poprawiane automatycznie |
| B36f | `ulimit -n 4096` | `session max_open_files: 4096` | poprawiane automatycznie: limit dotyczy każdego programu sesji |
| B36g | `umask 022` | `session umask: "022"` | poprawiane automatycznie |
| B36h | `wait` | `jobs wait: 1h until: all_finished` | poprawiane automatycznie: oczekiwanie kończy się po podanym czasie, najwyżej run.max_wait |
| B36i | `disown` | `jobs state: running \|> disown` | poprawiane automatycznie |

<a id="running-programs"></a>

## Uruchamianie programów

| Reguła | Bash | Nurt | Wynik |
|---|---|---|---|
| B29 | `npm run build &` | `run ["npm", "run", "build"] background: true` | poprawiane automatycznie: `&` przechodzi w background: true; program działa w katalogu wywołania |
| B30 | `timeout 60 make test` | `run ["make", "test"] timeout: 1m` | poprawiane automatycznie: limit przechodzi w timeout:; program działa w katalogu wywołania |
| B30b | `nohup make test` | `run ["make", "test"] background: true` | poprawiane automatycznie: nohup przechodzi w background: true, czyli zadanie procesu nadzorcy, które przeżywa konsolę; program działa w katalogu wywołania |
| B20 | `cd /home/user/app && make` | `run ["make"] cwd: "/home/user/app"` | poprawiane automatycznie: konwertowana jest tylko zmiana na katalog bezwzględny w tym samym wierszu |
| B20b | `export FOO=bar` | `session env: {"FOO": "bar"}` | poprawiane automatycznie: samo w wierszu zmienna zostaje dla programów sesji; przed programem w tym samym wierszu staje się parametrem env polecenia run |
| B31 | `CI=1 npm test` | `run ["npm", "test"] env: {"CI": "1"}` | poprawiane automatycznie: przypisanie przechodzi w env:; program działa w katalogu wywołania |
| B60 | `make test -j4` | `run ["make", "test", "-j4"]` | poprawiane automatycznie: program systemu nie wymaga ani run, ani listy; słowa zachowują cytowanie powłoki |
| B60b | `^find /home/user/app -name build` | `run ["find", "/home/user/app", "-name", "build"]` | poprawiane automatycznie: program systemu jest uruchamiany tak, jak zapisano, w tym samym wywołaniu; przedrostek ^ uruchamia program, chociaż Nurt ma polecenie o tej nazwie |
| B61 | `grep --null-data error /home/user/app/a.log` | `run ["grep", "--null-data", "error", "/home/user/app/a.log"]` | poprawiane automatycznie: flaga bez odpowiednika w Nurt nie przerywa wywołania: program jest uruchamiany tak, jak zapisano, bez powłoki, a raport podaje fallback: run |

<a id="network"></a>

## Sieć

| Reguła | Bash | Nurt | Wynik |
|---|---|---|---|
| B32 | `curl -s https://example.com/health` | `http.request "https://example.com/health" follow_redirects: false` | poprawiane automatycznie |
| B32c | `curl -s https://example.com/a \| grep foo` | `http.request "https://example.com/a" follow_redirects: false find: /foo/ find_context: 0` | poprawiane automatycznie: `find` zachowuje akapity strony pasujące do wzorca, a nie pojedyncze wiersze |
| B32b | `wget -O /home/user/a.tar.gz https://example.com/a.tar.gz` | `http.download "https://example.com/a.tar.gz" "/home/user/a.tar.gz"` | poprawiane automatycznie |

<a id="git"></a>

## Git

| Reguła | Bash | Nurt | Wynik |
|---|---|---|---|
| B38 | `git -C /home/user/app status` | `git.status "/home/user/app"` | poprawiane automatycznie |

<a id="services-and-packages"></a>

## Usługi i pakiety

| Reguła | Bash | Nurt | Wynik |
|---|---|---|---|
| B40 | `systemctl restart nginx` | `services name: "nginx" \|> restart` | poprawiane automatycznie |
| B40b | `apt install -y ripgrep` | `package.install ["ripgrep"] manager: apt` | poprawiane automatycznie |

<a id="control-flow"></a>

## Przepływ sterowania

| Reguła | Bash | Nurt | Wynik |
|---|---|---|---|
| B41 | `while read line; do gzip "$line"; done < /home/user/app/files.txt` | `each (lines "/home/user/app/files.txt") as line {     compress @line.text keep: false }` | poprawiane automatycznie: pętla to `each (lines "/home/user/app/files.txt") as line { compress @line.text keep: false }`; pętla `read` z `done < plik` albo z `cat plik \|` przed nią jest pętlą `each` po wierszach, a wiersz jest polem text |
| B41b | `tail -f /home/user/app/a.log` | `run ["tail", "-f", "/home/user/app/a.log"] background: true` | błąd bez poprawki: Nurt nie ma polecenia śledzącego plik; program należy uruchomić jako zadanie i odczytywać przez `jobs` |
| B26b | `echo "version: $(cat /home/user/app/VERSION)"` | `let version = read "/home/user/app/VERSION"` | błąd bez poprawki: wynik programu nie jest podstawiany w tekście; należy zapisać go przez `let` i przekazać `@version` |
| B22 | `mkdir /home/user/out && cp /home/user/a.txt /home/user/out` | `create "/home/user/out" type: directory parents: false` | błąd z poprawką: dwa polecenia zmieniające nie są uruchamiane w jednym programie; poprawką jest jedno wywołanie na zmianę, to jest pierwsze |
| B25 | `rm -rf "$BUILD"/*` | `find "/home/user/app/build" glob: "*" depth: 1 \|> remove` | błąd bez poprawki: zmienna BUILD nie jest zdefiniowana; należy ją wcześniej przypisać (`BUILD=/home/user/app/build`) albo zapisać katalog |
| B26 | `DIR=/home/user/app` | `let dir = evaluate "/home/user/app"` | poprawiane automatycznie: `NAME=value` w osobnym wierszu jest instrukcją `let` z nazwą małymi literami; `$DIR` staje się wtedy `@dir`, a w tekście `"{@dir}/src"` |
| B25b | `TAG="build-$$"` | `let tag = evaluate format("build-{}", pid())` | poprawiane automatycznie: `$$`, `$PPID`, `$HOSTNAME`, `$RANDOM` to `pid()`, `parent_pid()`, `hostname()` i `random(0..32767)`, a `$#` w skrypcie to `len(@args)`; `i=$((i + 1))` oraz `${v#p}`, `${v%p}`, `${v/a/b}`, `${#v}`, `${v^^}`, `${v:-x}` stają się funkcjami, gdy zmienna była wcześniej przypisana |
| B31b | `export CI=1` | `session env: {"CI": "1"}` | poprawiane automatycznie: bez programu po sobie `export` ustawia zmienną dla późniejszych uruchomień sesji; `unset NAME` daje `null`; przed programem zmienna zostaje w uruchomieniu (`env:`) |
| B28 | `sudo systemctl restart nginx` | `services name: "nginx" \|> restart privilege: elevated` | poprawiane automatycznie: program działa z parametrem wywołania privilege: elevated; sudo -u NAME daje as_user |
| B50a | `for ((i=1; i<=9; i+=2)); do mkdir -p /home/user/out; done` | `each 1..9 as i step: 2 {     create "/home/user/out" type: directory }` | poprawiane automatycznie |
| B50b | `while read line; do mkdir -p /home/user/out; done < /home/user/list.txt` | `each (lines "/home/user/list.txt") as line {     create "/home/user/out" type: directory }` | poprawiane automatycznie |
| B50c | `read -p "Name: " name` | `let name = ask "Name: "` | poprawiane automatycznie: odpowiedź jest rekordem pytania; $name staje się @name.value |
| B50d | `select c in red green; do mkdir -p /home/user/out; break; done` | `repeat until: false {     let c = ask "#? " choices: ["red", "green"]     create "/home/user/out" type: directory     break }` | poprawiane automatycznie |

<a id="programs-of-the-system"></a>

## Programy systemu

| Reguła | Bash | Nurt | Wynik |
|---|---|---|---|
| B62 | `jq -r .name /home/user/app/a.json` | `run ["jq", "-r", ".name", "/home/user/app/a.json"]` | poprawiane automatycznie: program, dla którego Nurt nie ma polecenia, jest uruchamiany tak, jak zapisano, bez powłoki; każda flaga jest przekazywana programowi |
| B62b | `docker ps -a` | `run ["docker", "ps", "-a"]` | poprawiane automatycznie |
| B24 | `make test \| tail -20` | `run ["make", "test"] tail: 20` | poprawiane automatycznie: head, tail i grep po programie to parametry head, tail i filter polecenia run |
| B17b | `cat /home/user/app/a.log \| sed -n '2,4p'` | `lines "/home/user/app/a.log" \|> filter no >= 2 and no <= 4` | poprawiane automatycznie: sed po poleceniu, które daje wiersze, jest etapem; s/a/b/g to replace, a d i p z adresami to filtry |
| B16b | `cat /home/user/app/a.log \| sed 's/foo/bar/g'` | `lines "/home/user/app/a.log" \|> replace /foo/ "bar"` | poprawiane automatycznie: bez g sed zamienia pierwsze dopasowanie w każdym wierszu, więc wzorzec jest zakotwiczony do pierwszego dopasowania wiersza |
| B14b | `find /home/user/app -type f -empty` | `find "/home/user/app" type: file \|> filter size == 0b` | poprawiane automatycznie: -empty jest tłumaczone tylko dla plików |
| B63e | `cat /home/user/app/a.txt \| tr -d '\r'` | `lines "/home/user/app/a.txt" \|> replace /[\r]/ ""` | poprawiane automatycznie: tr po poleceniu, które daje wiersze, jest etapem: -d, -s i pojedyncze znaki to replace |
| B63f | `cat /home/user/app/a.txt \| tr a-z A-Z` | `lines "/home/user/app/a.txt" \|> select text: upper_ascii(text)` | poprawiane automatycznie: tr a-z A-Z i tr [:lower:] [:upper:] to upper_ascii(text), a odwrotnie lower_ascii(text); tak jak tr zmieniają tylko litery a-z, a upper i lower zmieniają każdą literę |
| B63 | `ping -c 3 example.org` | `network.ping "example.org" count: 3` | poprawiane automatycznie: program, który ma polecenie Nurt, jest przez nie zastępowany |
| B63b | `journalctl -u nginx -n 50` | `logs unit: "nginx" limit: 50` | poprawiane automatycznie |
| B63c | `xz -d /home/user/app/a.log.xz` | `decompress "/home/user/app/a.log.xz" keep: false` | poprawiane automatycznie: xz usuwa plik źródłowy, jeśli nie podano -k |
| B63d | `cut -d, -f1,3 /home/user/app/a.csv` | `lines "/home/user/app/a.csv" \|> select text: choose(contains(text, ","), choose(len(split(text, ",")) >= 3, join([at(split(text, ","), 0), at(split(text, ","), 2)], ","), choose(len(split(text, ",")) >= 1, at(split(text, ","), 0), "")), text)` | poprawiane automatycznie: cut z ogranicznikiem jednego znaku i listą kolumn to split i select; znaki, bajty i zakresy otwarte są uruchamiane jako program |

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
