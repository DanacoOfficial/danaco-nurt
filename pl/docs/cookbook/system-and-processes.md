---
category: system-and-processes
title: System i procesy
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/cookbook/system-and-processes.md -->
<!-- Responsibility:   Documents System and processes. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
<a id="system-and-processes"></a>

# System i procesy

<a id="list-the-processes-by-memory"></a>

## Wyświetlanie procesów według pamięci

Wyświetl pięć procesów zużywających najwięcej pamięci.

```nurt example
processes |> sort memory order: desc |> first 5
```

```text expected
pid
```

```bash
ps aux --sort=-%mem | head -6
```

<a id="find-a-process-by-name"></a>

## Wyszukiwanie procesu według nazwy

Znajdź procesy, których nazwa pasuje do wzorca.

```nurt example
processes /node/
```

```text expected
node
```

<a id="show-who-listens-on-a-port"></a>

## Wyświetlanie, kto nasłuchuje na porcie

Pokaż proces nasłuchujący na porcie 8080.

```nurt example
ports state: listen |> filter port == 8080
```

```text expected
8080
```

```bash
ss -ltnp | grep :8080
```

<a id="stop-a-process"></a>

## Zatrzymanie procesu

Zatrzymaj proces o podanym identyfikatorze.

```nurt example
processes pid: 4132 |> stop
```

```text expected
4132
```

<a id="kill-a-process-that-ignores-termination"></a>

## Zabicie procesu ignorującego zakończenie

Zabij proces, który nie reaguje na sygnał zakończenia.

```nurt example
processes pid: 4132 |> stop signal: kill
```

```text expected
4132
```

<a id="show-the-disks"></a>

## Wyświetlanie dysków

Pokaż zamontowane woluminy i ich wolne miejsce.

```nurt example
disks
```

```text expected
free
```

```bash
df -h
```

<a id="show-the-host"></a>

## Wyświetlanie hosta

Pokaż system operacyjny, użytkownika i zainstalowane programy.

```nurt example
host programs: ["git", "python3", "node"] versions: true
```

```text expected
git
```

<a id="show-the-environment-variables"></a>

## Wyświetlanie zmiennych środowiskowych

Pokaż zmienne środowiskowe procesu, którego nazwa zawiera `PATH`.

```nurt example
environment /PATH/
```

```text expected
PATH
```

<a id="find-the-program-in-the-search-path"></a>

## Wyszukiwanie programu w ścieżce wyszukiwania

Znajdź, gdzie program jest zainstalowany.

```nurt example
program.find "git"
```

```text expected
git
```

<a id="find-the-processes-that-hold-a-file-open"></a>

## Wyszukiwanie procesów trzymających otwarty plik

Znajdź procesy, które utrzymują otwarty plik.

```nurt example
open_files "/home/user/app/app.log"
```

```text expected
pid
```

<a id="read-the-system-log"></a>

## Odczyt dziennika systemowego

Odczytaj 50 najnowszych zdarzeń błędów dziennika systemowego.

```nurt example
logs level: error limit: 50
```

```text expected
error
```

<a id="read-the-log-of-one-unit"></a>

## Odczyt kosza jednej jednostki

Odczytaj kosz jednej jednostki usługi od godziny wstecz.

```nurt example
logs unit: "nginx" since: ago(1h)
```

```text expected
nginx
```

<a id="show-the-accounts"></a>

## Wyświetlanie kont

Wyświetl konta użytkowników hosta.

```nurt example
accounts kind: user
```

```text expected
user
```

<a id="suspend-a-process"></a>

## Wstrzymanie procesu

Wstrzymaj proces do czasu jego wznowienia.

```nurt example
processes pid: 4132 |> suspend
```

```text expected
4132
```

<a id="resume-a-process"></a>

## Wznowienie procesu

Wznów wstrzymany proces.

```nurt example
processes pid: 4132 |> resume
```

```text expected
4132
```

<a id="list-the-processes-of-an-account"></a>

## Wyświetlanie procesów konta

Wyświetl procesy uruchomione dla jednego konta.

```nurt example
processes user: "deploy"
```

```text expected
deploy
```

```bash
ps -u deploy
```

<a id="show-the-working-directory-of-processes"></a>

## Wyświetlanie katalogów roboczych procesów

Pokaż katalogi robocze procesów, których nazwa pasuje do wzorca.

```nurt example
processes /node/ cwd: true
```

```text expected
node
```

<a id="show-the-udp-ports"></a>

## Wyświetlanie portów UDP

Pokaż wszystkie porty używające protokołu UDP, nie tylko nasłuchujące.

```nurt example
ports state: all protocol: udp
```

```text expected
udp
```

```bash
ss -uanp
```

<a id="find-the-disk-with-the-least-free-space"></a>

## Wyszukiwanie dysku z najmniejszą ilością wolnego miejsca

Pokaż wolumin z najmniejszą ilością wolnego miejsca.

```nurt example
disks |> sort free order: asc |> first 1
```

```text expected
free
```

```bash
df -h --output=source,avail | sort -h -k2 | head -2
```

<a id="show-the-variables-of-the-account"></a>

## Wyświetlanie zmiennych konta

Pokaż zmienną środowiskową `PATH` w postaci ustawionej dla konta, a nie dla sesji.

```nurt example
environment "PATH" scope: user
```

```text expected
PATH
```

<a id="search-the-warnings-of-the-system-log"></a>

## Przeszukiwanie ostrzeżeń dziennika systemowego

Pokaż ostrzeżenia z ostatniej doby wspominające o przekroczeniu czasu.

```nurt example
logs level: warning message: /timeout/ since: ago(24h)
```

```text expected
timeout
```

```bash
journalctl -p warning --since '-1 day' | grep -i timeout
```

<a id="read-a-window-of-the-log-of-a-unit"></a>

## Odczyt okna kosza jednostki

Odczytaj kosz jednostki między dwoma punktami w czasie.

```nurt example
logs unit: "sshd" since: ago(2h) until: ago(1h)
```

```text expected
sshd
```

<a id="find-an-installed-program-by-a-keyword"></a>

## Wyszukiwanie zainstalowanego programu według słowa kluczowego

Przeszukaj ścieżkę, pakiety i aplikacje pod kątem programów obsługujących JSON.

```nurt example
program.search "json" source: [path, package] limit: 10
```

```text expected
json
```

<a id="read-the-description-of-a-program"></a>

## Odczyt opisu programu

Odczytaj kartę programu wraz z jego przewodnikiem użycia.

```nurt example
program.describe "jq" include_guide: true
```

```text expected
jq
```

<a id="show-the-versions-of-installed-programs"></a>

## Wyświetlanie wersji zainstalowanych programów

Pokaż lokalizacje i wersje kilku programów.

```nurt example
program.find ["git", "make"] versions: true
```

```text expected
git
```

<a id="stop-a-process-after-a-grace-period"></a>

## Zatrzymanie procesu po okresie karencji

Zakończ proces i zabij go, gdy nie zakończy się w ciągu pięciu sekund.

```nurt example
processes /^runaway$/ |> stop grace: 5s
```

```text expected
runaway
```

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
