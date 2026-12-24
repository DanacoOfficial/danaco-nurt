---
category: administration
title: Administracja, pakiety i harmonogramy
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/cookbook/administration.md -->
<!-- Responsibility:   Documents Administration, packages and schedules. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-11-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
<a id="administration-packages-and-schedules"></a>

# Administracja, pakiety i harmonogramy

<a id="list-the-services"></a>

## Wyświetlanie usług

Wyświetl usługi, których nazwa pasuje do wzorca.

```nurt example
services /nginx/
```

```text expected
nginx
```

<a id="restart-a-service"></a>

## Restart usługi

Uruchom usługę ponownie.

```nurt example
services name: "nginx" |> restart
```

```text expected
nginx
```

```bash
systemctl restart nginx
```

```powershell
Restart-Service nginx
```

<a id="enable-a-service-at-boot"></a>

## Włączanie usługi przy starcie systemu

Włącz usługę tak, aby uruchamiała się przy starcie systemu.

```nurt example
services name: "nginx" |> enable
```

```text expected
nginx
```

<a id="query-wmi-classes"></a>

## Zapytania o klasy WMI

Odczytaj klasę CIM w systemie Windows.

```nurt example
windows.cim "Win32_OperatingSystem" properties: ["Caption", "Version"]
```

```text expected
Caption
```

```powershell
Get-CimInstance -ClassName Win32_OperatingSystem
```

<a id="read-a-registry-value"></a>

## Odczyt wartości rejestru

Odczytaj wartość rejestru Windows jako ścieżkę.

```nurt example
read "registry:/HKCU/Software/Example/Mode"
```

```text expected
Mode
```

<a id="list-the-installed-packages"></a>

## Wyświetlanie zainstalowanych pakietów

Wyświetl pakiety, dla których dostępna jest nowsza wersja.

```nurt example
package.list outdated: true
```

```text expected
package
```

<a id="search-a-package"></a>

## Wyszukiwanie pakietu

Wyszukaj program w menedżerze pakietów.

```nurt example
package.search "ripgrep"
```

```text expected
ripgrep
```

<a id="install-a-package"></a>

## Instalacja pakietu

Zainstaluj pakiet za pomocą menedżera pakietów hosta.

```nurt example
package.install ["ripgrep"]
```

```text expected
ripgrep
```

```bash
apt install ripgrep
```

<a id="upgrade-the-packages"></a>

## Aktualizacja pakietów

Zaktualizuj wszystkie pakiety hosta.

```nurt example
package.upgrade
```

```text expected
package
```

<a id="schedule-a-daily-job"></a>

## Dzienne zadanie w harmonogramie

Uruchamiaj program kopii zapasowej codziennie o 03:00.

```nurt example
schedule.create "backup" cron: "0 3 * * *" action: (run ["backup"] cwd: "/home/user")
```

```text expected
backup
```

```bash
(crontab -l; echo '0 3 * * * cd /home/user && backup') | crontab -
```

<a id="list-the-schedules"></a>

## Wyświetlanie harmonogramów

Wyświetl aktywne harmonogramy.

```nurt example
schedule.list state: active
```

```text expected
backup
```

<a id="pause-a-schedule"></a>

## Wstrzymanie harmonogramu

Wstrzymaj harmonogram bez jego usuwania.

```nurt example
schedule.pause "s4"
```

```text expected
s4
```

<a id="run-a-schedule-now"></a>

## Natychmiastowe uruchomienie harmonogramu

Uruchom jednokrotnie akcję harmonogramu, poza jego terminem.

```nurt example
schedule.run "s4"
```

```text expected
s4
```

<a id="show-the-history-of-a-schedule"></a>

## Historia harmonogramu

Pokaż ostatnie uruchomienia harmonogramu.

```nurt example
schedule.history "s4" limit: 10
```

```text expected
s4
```

<a id="find-a-program-for-a-task"></a>

## Wyszukiwanie programu do zadania

Przeszukaj programy i pakiety pod kątem zadania.

```nurt example
program.search "ocr pdf" limit: 3
```

```text expected
ocr
```

<a id="stop-a-service"></a>

## Zatrzymanie usługi

Zatrzymaj usługę i poczekaj na jej zakończenie.

```nurt example
services name: "nginx" |> stop grace: 10s
```

```text expected
nginx
```

```bash
systemctl stop nginx
```

```powershell
Stop-Service nginx
```

<a id="disable-a-service-at-boot"></a>

## Wyłączanie usługi przy starcie systemu

Zapobiegnij uruchamianiu usługi przy starcie systemu.

```nurt example
services name: "cups" |> disable
```

```text expected
cups
```

```bash
systemctl disable cups
```

<a id="start-a-service-and-wait-for-it"></a>

## Uruchomienie usługi i oczekiwanie na nią

Uruchom usługę i poczekaj do 30 sekund, aż zacznie działać.

```nurt example
services name: "postgresql" |> start wait: 30s
```

```text expected
postgresql
```

<a id="list-the-services-of-the-current-user"></a>

## Wyświetlanie usług bieżącego użytkownika

Wyświetl usługi menedżera użytkownika zamiast menedżera systemowego.

```nurt example
services scope: user
```

```text expected
service
```

```bash
systemctl --user list-units --type=service
```

<a id="query-the-running-windows-services"></a>

## Zapytanie o działające usługi Windows

Odczytaj dwie właściwości działających usług przez CIM.

```nurt example
windows.cim "Win32_Service" where: "State = 'Running'" properties: ["Name", "State"]
```

```text expected
Name
```

```powershell
Get-CimInstance -ClassName Win32_Service -Filter "State = 'Running'"
```

<a id="install-a-package-in-a-given-version"></a>

## Instalacja pakietu w podanej wersji

Zainstaluj dokładną wersję pakietu za pomocą wybranego menedżera pakietów.

```nurt example
package.install ["nodejs"] version: "20.11.0" manager: apt
```

```text expected
nodejs
```

<a id="remove-a-package"></a>

## Usuwanie pakietu

Usuń pakiet za pomocą menedżera pakietów hosta.

```nurt example
package.remove ["ripgrep"]
```

```text expected
ripgrep
```

```bash
apt remove ripgrep
```

<a id="upgrade-selected-packages"></a>

## Aktualizacja wybranych pakietów

Zaktualizuj dwa pakiety, pozostałe pozostaw bez zmian.

```nurt example
package.upgrade ["openssl", "curl"]
```

```text expected
openssl
```

<a id="schedule-a-job-at-an-interval"></a>

## Harmonogram w stałym odstępie czasu

Uruchamiaj program czyszczący co sześć godzin.

```nurt example
schedule.create "cleanup" every: 6h action: (run ["cleanup"] cwd: "/home/user")
```

```text expected
cleanup
```

<a id="schedule-a-weekly-job-with-a-time-zone"></a>

## Cotygodniowe zadanie ze strefą czasową

Uruchamiaj raport w każdy poniedziałek o 08:00 w podanej strefie czasowej, najwyżej dwanaście razy.

```nurt example
schedule.create "report" cron: "0 8 * * 1" timezone: "Europe/Warsaw" max_runs: 12 action: (run ["report"] cwd: "/home/user")
```

```text expected
report
```

<a id="resume-a-paused-schedule"></a>

## Wznowienie wstrzymanego harmonogramu

Wznów harmonogram, który został wstrzymany.

```nurt example
schedule.resume "s4"
```

```text expected
s4
```

<a id="remove-a-schedule"></a>

## Usuwanie harmonogramu

Usuń harmonogram, który nie jest już potrzebny.

```nurt example
schedule.remove ["s4"]
```

```text expected
s4
```

<a id="locate-a-program"></a>

## Lokalizacja programu

Pokaż, gdzie program jest zainstalowany, oraz jego wersję.

```nurt example
program.find ["git"] versions: true
```

```text expected
git
```

```bash
command -v git && git --version
```

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
