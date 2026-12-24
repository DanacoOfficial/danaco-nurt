---
name: login-shell
description: Nurt jako powłoka logowania konta oraz jako interpreter wywoływany przez inne programy z opcją -c, ze skryptu z linią #! albo z programem na standardowym wejściu.
commands: [run, write, accounts.modify]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/login-shell.md -->
<!-- Responsibility:   Guide: nurt as the login shell of an account and as the interpreter that other programs call with -c, from a script with #!. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="login-shell"></a>

# login-shell

<a id="how-a-program-calls-a-shell"></a>

## Jak program wywołuje powłokę

Inne programy wywołują powłokę konta na cztery sposoby. `nurt` obsługuje wszystkie.

| Wywołanie | Znaczenie |
|---|---|
| `nurt -c "<program>" [nazwa: wartość ...]` | Wykonuje jeden program i kończy działanie, jak `bash -c` i `pwsh -Command`. Argumenty po programie są wartościami jego `params`. |
| `nurt -l`, `nurt --login`, nazwa zaczynająca się od `-` | Powłoka logowania: na terminalu pliki profilu są wczytywane przed plikami startowymi. `login`, `su -` i `sshd` uruchamiają powłokę konta pod nazwą `-nurt`. |
| `nurt -i` | Sesja interaktywna. |
| `nurt -`, `nurt` z potokiem | Czyta program ze standardowego wejścia i wykonuje go jako skrypt. |

Opcje można zapisać w grupie, `nurt -lc "<program>"`. Pierwszy argument będący istniejącym plikiem z rozszerzeniem `.nurt` uruchamia ten plik, a pozostałe argumenty są jego parametrami, więc wykonywalny plik zaczynający się od `#!/usr/bin/env nurt` działa jako `./clean.nurt dir: /srv/app`. Plik wykonywalny wywołany jako `sh`, `bash`, `dash` lub `ash` (dowiązanie o takiej nazwie) zastępuje powłokę systemu i czyta wiersz jako tekst powłoki.

<a id="what--c-runs"></a>

## Co wykonuje `-c`

`nurt -c` przyjmuje wiersz, który inny program napisał dla powłoki: `sshd` dla polecenia przekazanego do `ssh`, `scp`, `rsync` i `git` przez `ssh`, `make` z `SHELL=nurt`, `npm` z `script-shell`, haki `git`. Wiersz jest wykonywany w tej kolejności i żaden krok nie uruchamia `/bin/sh`:

1. *Polecenie protokołu* (`git-upload-pack`, `git-receive-pack`, `git-upload-archive`, `scp -t`, `scp -f`, `rsync --server`, `sftp-server`) uruchamia swój program ze standardowymi strumieniami powłoki, bajt po bajcie. `scp`, `rsync` i `git clone` przez `ssh` działają z kontem, którego powłoką jest `nurt`.
2. Silnik sprawdza wiersz. Program języka oraz tekst w notacji bash, który korekta tłumaczy na program (`cd /srv/app && make test`, `rm -rf build`, `ls -la`), jest wykonywany, a jego raport jest wyjściem.
3. *Proste polecenie*, którego silnik nie zna, czyli słowa z cytowaniem `'…'`, `"…"` lub ukośnikiem odwrotnym i nic więcej z powłoki, uruchamia swój program bez powłoki, ze standardowymi strumieniami powłoki: `git-lfs-authenticate '/srv/a.git' download`.
4. Każdy inny tekst powłoki (listy, potoki, przekierowania, zmienne, pętle), który nie ma tłumaczenia, kończy się błędem `E_SHCOMPAT_PENDING` z nazwą wiersza, dopóki interpreter zgodności `nurt` nie zostanie podłączony do pliku wykonywalnego. `nurt migrate script.sh` tłumaczy plik skryptu i wskazuje wiersze, których nie potrafi przetłumaczyć.

Ścieżki względne w wierszu są rozwiązywane względem katalogu procesu: `-c` ustawia na niego parametr wywołania `base`.

<a id="make-nurt-the-shell-of-an-account"></a>

## Ustawienie `nurt` jako powłoki konta

W systemach Linux i macOS powłoka konta musi być wpisana w `/etc/shells`. Pakiety `.deb` i `.rpm` dopisują tam `/usr/bin/nurt` przy instalacji i usuwają przy odinstalowaniu. Dla innej lokalizacji należy raz wykonać poniższe programy z uprawnieniami administratora; każdy z nich jest programem języka:

```text
write "/etc/shells" text: "/usr/local/bin/nurt\n" mode: append privilege: elevated
accounts.modify "ann" shell: "/usr/local/bin/nurt" privilege: elevated
```

Drugi wiersz odpowiada `chsh -s /usr/local/bin/nurt ann` albo `usermod -s`. Aby sprawdzić konto przed pierwszym logowaniem, należy otworzyć drugą sesję ze starą powłoką i w pierwszej przetestować z nową powłoką `ssh ann@host`, `scp`, `rsync` i `git clone`.

<a id="return-to-bash"></a>

## Powrót do bash

Administrator przywraca kontu bash tym samym poleceniem, a konto, które nie może się zalogować, naprawia się z konsoli maszyny albo z innego konta:

```text
accounts.modify "ann" shell: "/bin/bash" privilege: elevated
```

Bez użycia `nurt` to samo robi `chsh -s /bin/bash ann` albo `usermod -s /bin/bash ann`. Usunięcie pakietu `nurt` usuwa `/usr/bin/nurt` z `/etc/shells`; powłokę kont należy zmienić wcześniej.

<a id="replace-bash-and-dash-with-nurt"></a>

## Zastąpienie bash i dash przez `nurt`

Plik wykonywalny uruchamia interpreter POSIX sh i bash z crate `nurt-shcompat`, gdy jest wywołany jako `sh`, `dash`, `ash` (dialekt `sh`) lub `bash` (dialekt `bash`) albo przez podpolecenie `nurt sh` i `nurt bash`. Przyjmuje opcje powłoki (`-c`, `-s`, `-i`, `-l`, `-e`, `-u`, `-x`, `-o nazwa`, `--norc`, `--noprofile`, `--rcfile plik`, `--version`) i zwraca status wyjścia skryptu. Raport z uruchomienia, które przechodzi przez silnik, niesie notę `compat: sh` lub `compat: bash`.

```text
nurt bash -c 'a=(x y z); echo "${#a[@]} ${a[1]}"'
nurt sh -c 'for f in /etc/*.conf; do echo "$f"; done | head -n 2'
nurt bash --version
```

Pierwszy wiersz wypisuje `3 y`, drugi dwa pierwsze pliki `.conf` z `/etc`, a trzeci wiersz wersji emulowanego bash.

<a id="packages-that-replace-bash-and-dash"></a>

## Pakiety zastępujące bash i dash

Archiwa i `install.sh` tworzą dowiązania `sh`, `bash` i pozostałe nazwy obok `nurt` w katalogu programu. Aby sam system używał `nurt` jako `/bin/sh` i `/bin/bash`, zainstaluj pakiet `nurt-shell` (budowany przez `packaging/deb/build-shell-deb.sh` i podpakiet `.rpm`). Dowiązuje on `/usr/bin/sh`, `/usr/bin/bash`, `/usr/bin/rbash` i `/usr/bin/dash` do `nurt`, wpisuje powłoki do `/etc/shells` i zastępuje pakiety `bash` i `dash`:

```text
apt-get install ./nurt_0.1.6_amd64.deb ./nurt-shell_0.1.6_amd64.deb
```

Potem `apt` usuwa `bash` i `dash`, a skrypty opiekuna innych pakietów, jednostki `systemd`, `cron`, `make` i hooki `git` działają na interpreterze wbudowanym w `nurt`. Skrypt `tools/shcompat/debian-acceptance.sh` sprawdza to na maszynie Debian 13, którą można odtworzyć. Droga powrotna to `apt-get install bash dash`, co usuwa `nurt-shell`. Usunięcie pakietu `nurt-shell` usuwa jego wiersze z `/etc/shells`; najpierw zmień powłokę kont.

<a id="windows"></a>

## Windows

Instalator zapisuje profil „Danaco Nurt” dla Windows Terminal (opcja „Windows Terminal profile”). Aby każda nowa karta otwierała `nurt`, należy wybrać ten profil jako domyślny w Windows Terminal: Ustawienia, Uruchamianie, Domyślny profil, „Danaco Nurt”. Profil uruchamia `nurt.exe` na terminalu, który wczytuje plik startowy `%APPDATA%\nurt\init.nurt`; plik systemowy to `%PROGRAMDATA%\nurt\init.nurt`. Dla hosta konsoli bez Windows Terminal należy uruchamiać `nurt.exe` jako program skrótu. Opcje `-c`, `-l` i `-` oraz wywołanie jako skrypt (`nurt script.nurt`) działają jak w systemie Linux; wiersze `#!` czyta `nurt`, a system je ignoruje.

<a id="macos"></a>

## macOS

Tak samo jak w systemie Linux: `nurt` należy wpisać w `/etc/shells` i ustawić jako powłokę konta poleceniem `accounts.modify`. `chsh -s /bin/zsh` przywraca kontu powłokę systemu.

<a id="startup-files"></a>

## Pliki startowe

Sesja interaktywna wczytuje przed pierwszym znakiem zachęty plik systemowy, a potem plik konta; powłoka logowania wczytuje przed nimi `profile.nurt` z obu miejsc.

| System | Pliki systemowe | Pliki konta |
|---|---|---|
| Linux, macOS | `/etc/nurt/profile.nurt`, `/etc/nurt/init.nurt` | `$XDG_CONFIG_HOME/nurt/profile.nurt`, `$XDG_CONFIG_HOME/nurt/init.nurt` (`~/.config/nurt` bez zmiennej) |
| Windows | `%PROGRAMDATA%\nurt\profile.nurt`, `%PROGRAMDATA%\nurt\init.nurt` | `%APPDATA%\nurt\profile.nurt`, `%APPDATA%\nurt\init.nurt` |

Zmienna `NURT_INIT_FILE` wskazuje jeden plik, który zastępuje pliki startowe. W systemach Linux i macOS plik jest wczytywany tylko wtedy, gdy on i jego katalog należą do konta albo do administratora, a grupa i pozostali nie mogą ich zapisywać; w przeciwnym razie powłoka wskazuje plik na wyjściu błędów i pomija go. Skrypt, `-c` i potok nie wczytują żadnego pliku startowego. Zawartość plików opisuje przewodnik `interactive-shell`.

<a id="scenarios-of-the-acceptance-check"></a>

## Scenariusze kontroli odbiorczej

Scenariusze są wykonywane na czystej maszynie Debian 13 z kontem testowym, którego powłoką jest `nurt`, oraz w systemie Windows 11 z profilem Windows Terminal. Znajdują się w pliku `packaging/tests/login-shell-scenarios.sh`:

| Scenariusz | Oczekiwany wynik |
|---|---|
| `su - test` i logowanie na konsoli | Baner i znak zachęty `nurt`; `version` wypisuje wiersz wersji. |
| `ssh test@host 'list "/etc" depth: 1'` | Raport programu na standardowym wyjściu `ssh`. |
| `ssh test@host 'cd /etc && ls'` | Ten sam raport z tłumaczenia wiersza. |
| `scp file test@host:/tmp/` i `scp test@host:/etc/hostname .` | Plik zostaje skopiowany w obu kierunkach. |
| `rsync -a dir/ test@host:/tmp/dir/` | Katalog zostaje zsynchronizowany. |
| `git clone test@host:/srv/repo.git` | Repozytorium zostaje sklonowane przez `ssh`. |
| `vim`, `less` w sesji | Program wymagający terminala działa; wymaga to terminala `run`, który jest osobną zmianą tego samego wydania. |
| `bash -c 'exit 0'` po powrocie powłoki do `/bin/bash` | Konto wróciło do bash. |

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
