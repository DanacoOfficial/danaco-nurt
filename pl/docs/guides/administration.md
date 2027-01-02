---
name: administration
description: Sprawdzanie i administrowanie systemem: usługi, dzienniki systemowe, procesy, pakiety, konta i dyski.
commands: [services, logs, processes, ports, disks, host, environment, accounts, package.list, package.install, windows.cim, stop, container, db.sql, db.restore]
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/administration.md -->
<!-- Responsibility:   Guide: inspecting and administering a system: services, logs, processes, packages, accounts and disks. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="administration"></a>

# administracja

<a id="boundaries"></a>

## Granice

Polecenia administracyjne odczytują stan systemu, a w niektórych przypadkach go zmieniają. Zmiany częściej niż inna praca wymagają uprawnień administratora, dlatego parametr wywołania `privilege` jest częścią języka, a zmiany poza systemem plików mają operacje odwrotne.

<a id="elevated-work"></a>

## Praca z podwyższonymi uprawnieniami

Praca wymagająca uprawnień administratora przyjmuje parametr wywołania `privilege`: `account` (wartość domyślna) uruchamia z uprawnieniami konta, `elevated` uruchamia z uprawnieniami administratora, a `auto` uruchamia z uprawnieniami konta i powtarza cały etap jednokrotnie z `elevated`, gdy cel kończy się błędem `E_PERMISSION` lub `E_PRIVILEGE`, zanim jakakolwiek zmiana zostanie zachowana. `as_user: "NAME"` uruchamia operację jako inne konto w systemach Linux i macOS. Oba parametry zapisuje się na etapie (`write "/etc/hosts" "..." privilege: elevated`), podaje w żądaniu albo ustawia w wierszu poleceń przez `--privilege` i `--as-user`; klucz konfiguracji `privilege.default` ustawia wartość dla wywołań, które żadnej nie podają. Nurt uruchamia `sudo`, `doas` lub `run0` (albo działa w tym samym procesie, gdy już jest administratorem), wysyła drzewo składni programu, nigdy tekst powłoki, i nigdy nie pyta o hasło: backend, który pytałby o hasło, jest zgłaszany jako `password_required`. Raport operacji podaje `elevated: true`, `backend` oraz, dla `auto`, `elevation_reason`. Gdy żaden backend nie może wykonać operacji, wywołanie kończy się błędem `E_PRIVILEGE`; jego szczegół `backend` wymienia każdy backend wraz z wynikiem, a `next_steps` wskazuje dalszy sposób postępowania. Silnik osadzający wyłącza podwyższanie uprawnień przez `privilege.allowed = false`.

<a id="elevated-entries-in-the-trash"></a>

## Wpisy z podwyższonymi uprawnieniami w koszu

Wpisy z podwyższonymi uprawnieniami znajdują się w koszu konta, a konto ma dostęp do ich kopii; `undo N` i `redo N` takiego wpisu przywracają cele przez ten sam backend; `undo` i `redo` bez numeru, które przywracałyby wpis z podwyższonymi uprawnieniami, kończą się błędem `E_PRIVILEGE` i następnym krokiem `undo N privilege: elevated`. Proces z podwyższonymi uprawnieniami zapisuje kosz konta z uprawnieniami konta w systemach Linux i macOS; w systemie Windows backend `self` jest tym samym kontem.

<a id="undo-of-changes-outside-the-file-system"></a>

## Cofnięcie zmian poza systemem plików

Zmiany poza systemem plików są cofane przez operacje odwrotne, które silnik wyprowadza ze stanu zapisanego w raporcie:

| Operacja | Cofnięcie |
|---|---|
| `package.install` | `package.remove`, gdy pakiet nie był wcześniej zainstalowany; ponowna instalacja zapisanej wersji, gdy wersja się zmieniła |
| `package.remove` | `package.install` zapisanej wersji, o ile repozytorium nadal ją oferuje |
| `package.upgrade` | instalacja zapisanych wersji, o ile repozytorium nadal je oferuje |
| `start`, `stop` | polecenie przeciwne |
| `enable`, `disable` | polecenie przeciwne z zapisanym typem uruchamiania |

`enable` i `disable` są cofane tylko dla typów uruchamiania `disabled` i `automatic`; inne typy uruchamiania czynią wpis nieodwracalnym, a powód podaje raport. Wersja pakietu, której repozytorium już nie oferuje, czyni nieodwracalnym wyłącznie ten pakiet.

<a id="entries-of-the-undo"></a>

## Wpisy cofnięcia

`undo N` uruchamia operacje odwrotne wpisu `N`; `undo` bez numeru uruchamia je dla wpisu, który wybiera kosz: najnowszego wpisu sesji, który nie jest cofnięciem. Raport wymienia każdą zmianę, a niepowodzenie wycofuje wcześniejsze. Operacje odwrotne zapisują własne wpisy. Taki wpis jest cofnięciem: `undo` bez numeru go nie cofa i kończy się błędem `E_LOG_NOOP`, a `undo` z jego numerem przywraca stan sprzed cofnięcia.

Nieodwracalne są `restart`, `stop` procesu oraz `run` i żądanie HTTP zmieniające stronę zdalną, o ile wywołanie nie poda `inverse`: pliki zmienione przez program uruchomiony przez `run` z `privilege: elevated` nie są zachowywane.

<a id="databases"></a>

## Bazy danych

`db.sql` zmienia bazę PostgreSQL, MariaDB lub MySQL w jednej transakcji; `url_env` wskazuje zmienną środowiskową z adresem URL, więc żaden adres ani hasło nie trafia do programu, wpisu dziennika ani wyniku. Adres URL może wymagać połączenia szyfrowanego: `?sslmode=verify-full&sslrootcert=/etc/ssl/db-ca.pem` dla PostgreSQL, `?ssl-mode=REQUIRED&ssl-ca=/etc/ssl/db-ca.pem` dla MySQL i MariaDB. Klient otrzymuje te parametry, a nieznany parametr dotyczący szyfrowania daje `E_INVALID_VALUE`. Zanim instrukcje się wykonają, silnik kopiuje wszystkie wiersze każdej tabeli, którą zmienia `INSERT`, `UPDATE`, `DELETE`, `REPLACE` albo `TRUNCATE` w PostgreSQL, i zapisuje SHA-256 wierszy przed zmianą i po niej. `undo` uruchamia `db.restore` kopii, tylko dopóki każda tabela ma wiersze pozostawione przez zmianę; w przeciwnym razie kończy się błędem `E_LOG_CONFLICT`, wskazuje tabelę i liczby wierszy i niczego nie nadpisuje. `preview` uruchamia instrukcje w transakcji, która jest wycofywana, i podaje liczbę oraz próbkę wierszy.

`sql` na pliku SQLite zachowuje w dzienniku plik bazy i jego pliki dziennika, które dziennik przywraca i odmawia z `E_LOG_CONFLICT`, gdy plik zmienił się od tamtej pory. `preview` uruchamia instrukcje na prywatnej kopii i podaje liczbę oraz próbkę wierszy; `ATTACH`, `VACUUM INTO` i `load_extension` nie są próbowane.

<a id="database-changes-that-need-an-approval"></a>

## Zmiany baz danych wymagające zatwierdzenia

Zmiana, której nie obejmuje żadna kopia, na przykład `DROP TABLE`, wykonuje się tylko z `approve: true`; bez tej opcji wywołanie kończy się błędem `E_APPROVAL_REQUIRED` i niczego nie zmienia. Kopia nie obejmuje następujących przypadków: tabele z wyzwalaczami, tabele, do których inne odwołują się z `ON DELETE CASCADE`, `SET NULL` lub `SET DEFAULT`, widoki, tabele MySQL inne niż InnoDB oraz każda inna instrukcja (definicje, `COPY`, `WITH` zmieniające dane, `TRUNCATE` w MySQL). Zmiana tabeli powyżej `sql.copy_max` (256 MiB) kończy się błędem `E_LIMIT` i niczego nie zmienia. Sekwencje nie są przywracane.

<a id="containers"></a>

## Kontenery

`container` steruje Dockerem i Podmanem. `start` i `stop` cofa akcja przeciwna, `run` usunięcie kontenera. Usunięcie zachowuje kopię, zanim cokolwiek usunie: wynik `inspect` kontenera, który `create` potrafi powtórzyć, i jego warstwę zapisu zachowaną przez `commit`; archiwum tar wolumenu; `save` obrazu. `undo` uruchamia `container action: restore` kopii, uruchamia kontener, który działał, i odmawia, gdy obiekt o tej nazwie znów istnieje.

Nieodwracalne, i nazwane przed wykonaniem: urządzenia, sprawdzenia kondycji i kilka sieci kontenera, sterownik wolumenu inny niż `local`, wolumen większy niż `container.volume_copy_max` (1 GiB), wolumen nieczytelny dla konta, gdy przekracza `container.volume_stream_max` (256 MiB) albo środowisko nie ma żadnego obrazu, oraz obraz powyżej `container.image_copy_max` (2 GiB). Odtworzony kontener jest nowy: jego procesy i połączenia nie wracają.

<a id="pushes-and-inverses-of-the-caller"></a>

## Wypchnięcia i operacje odwrotne wywołującego

`git.push` do ścieżki albo zdalnego repozytorium `file://` cofa dziennik. Wypchnięcie przez HTTP lub SSH zapisuje wartość każdego odwołania, które serwer przyjął, przed zmianą i po niej. `undo` z `approve: true` wypycha stare wartości z powrotem, każdą tylko dopóki serwer nadal ma wartość pozostawioną przez wypchnięcie; usunięta gałąź lub tag wracają tylko dopóki odwołania nadal nie ma (`force_with_lease: "absent"`). Gdy serwer odmawia, cofnięcie kończy się błędem `E_LOG_CONFLICT` i nic nie jest nadpisywane. Obiekty, które wypchnięcie wysłało, zostają na serwerze.

`inverse` w `run` i `http.request` to program Nurt, który wykonuje `undo`. Silnik kompiluje go przed wykonaniem wywołania i przechowuje w dzienniku, który zapisuje jego tekst, więc nie może zawierać sekretów; silnik nie sprawdza, co on przywraca. Bez `inverse` skutek pozostaje nieodwracalny. `inverse` jest tekstem zapisanym w potoku programu; w bloku (`when`, `each`, `steps`) albo jako wartość obliczana daje `E_INVALID_VALUE`.

<a id="copies-of-the-state"></a>

## Kopie stanu

Kopie wierszy, kontenerów, wolumenów i obrazów leżą w `db-undo/<id>` i `container-undo/<id>` katalogu stanu, do którego wchodzi tylko konto: katalogi mają tryb 0700, a pliki 0600. Kopia należy do wpisu dziennika, który ją nazywa: znika, gdy wpis wygaśnie według retencji dziennika, zostanie wyczyszczony albo cofnięty, a wpis zapisany przez cofnięcie ma własną kopię dla `redo`. `trash.purge` od razu usuwa kopie wpisów, które zwalnia, a wraz z kopią kontenera prywatny obraz `nurt-undo-<id>:kept`, który trzyma dla niej środowisko kontenerów; obraz używany jeszcze przez przywrócony kontener znika po usunięciu tego kontenera. Poza tym silnik szuka kopii bez wpisu najwyżej raz na minutę, a kopia, której nie nazwał żaden wpis, znika dziesięć minut po jej utworzeniu; gdy dziennik nie potrafi powiedzieć, które wpisy żyją, niczego nie usuwa. Konfiguracja kontenera może zawierać hasła w jego środowisku: pozostaje w swojej kopii i nigdy nie jest pokazywana ani zapisywana w dzienniku. Połączenie z bazą nigdy nie jest przechowywane.

<a id="services"></a>

## Usługi

`services` wyświetla usługi wraz z ich stanem i typem uruchamiania. `state` zawęża listę, a `scope` wybiera usługi systemowe lub użytkownika. `start`, `restart`, `enable` i `disable` przyjmują usługi z wejścia, a `stop` kończy usługi, procesy i zadania.

```nurt
services state: "running"
services name: "nginx" |> restart
```

<a id="processes-and-ports"></a>

## Procesy i porty

`processes` wyświetla uruchomione procesy, a `ports` wyświetla porty wraz z procesami, które je zajmują. `open_files` wskazuje procesy, które mają otwarty dany plik, co wyjaśnia `E_IN_USE`.

```nurt
processes name: "node" |> filter memory > 500mb |> select pid name memory
ports state: listen |> filter port == 8080
```

<a id="logs"></a>

## Dzienniki systemowe

`logs` odczytuje zdarzenia z dziennika systemowego: dziennika systemd, Dziennika zdarzeń systemu Windows lub ujednoliconego dziennika macOS. `level` ustawia najniższy poziom ważności, `since` i `until` ograniczają czas, a `message` filtruje tekst.

```nurt
logs level: error since: ago(1h) limit: 50
```

<a id="packages-and-accounts"></a>

## Pakiety i konta

`package.list` i `package.search` odczytują repozytoria pakietów, a `package.install`, `package.remove` i `package.upgrade` zmieniają zainstalowane pakiety za pośrednictwem menedżera systemu. `accounts` wyświetla konta użytkowników i grupy, `host` opisuje system operacyjny, a `environment` wyświetla zmienne wraz z zakresem, w którym są ustawione. W systemie Windows `windows.cim` odpytuje klasy CIM.

```nurt
package.list outdated: true
accounts kind: group
host
```

<a id="system-calls-instead-of-programs"></a>

## Wywołania systemowe zamiast programów

W systemie Linux polecenia dla parametrów jądra, montowań, modułów jądra, tras, DNS, zegara i zasilania rozmawiają z jądrem i z systemd zamiast uruchamiać programy:

| Polecenie | Interfejs | Program zapasowy |
|---|---|---|
| `sysctl.set` | pliki w `/proc/sys` | `sysctl` |
| `mount`, `unmount` | `fsopen(2)`, `fsconfig(2)`, `fsmount(2)`, `move_mount(2)`, `mount(2)`, `umount2(2)`; tablica montowań to `/proc/self/mountinfo` | `mount`, `umount`, `findmnt` |
| `modules.load`, `modules.unload` | `finit_module(2)`, `init_module(2)`, `delete_module(2)`; lista to `/proc/modules`, a zależności to `modules.dep` | `modprobe`, `lsmod` |
| `network.route_add`, `network.route_remove` | rtnetlink | `ip` |
| `network.dns_set` | `org.freedesktop.resolve1` na magistrali systemowej | `resolvectl` |
| `clock.timezone_set`, `clock.ntp` | `org.freedesktop.timedate1` na magistrali systemowej | `timedatectl` |
| `clock.set` | `clock_settime(2)` | `date` |
| `power.restart`, `power.shutdown`, `power.cancel` | `org.freedesktop.login1` na magistrali systemowej | `shutdown` |

<a id="fallback-to-the-program"></a>

## Powrót do programu

Interfejs jest wykrywany przy starcie operacji. System bez niego (brak `/proc/sys`, brak magistrali systemowej, jądro bez `fsopen(2)`) nie jest błędem: polecenie uruchamia program, a raport zawiera notę `native_fallback` ze szczegółem `fallback: program` i przyczyną. Moduł wymieniony w konfiguracji `modprobe`, montowanie wymagające programu pomocniczego montowania (`mount.nfs`, `mount.cifs`, `mount.fuse`), urządzenia pętlowego, opcji propagacji albo wykrycia typu systemu plików zawsze trafiają do programu, ponieważ tę konfigurację stosuje tylko program. Odmowa samego interfejsu (brak uprawnień, wartość, której jądro nie przyjmuje) kończy polecenie tak, jak odmowa programu, błędem `E_PERMISSION` lub `E_PRIVILEGE`; program nie jest próbowany po raz drugi. Kosz, `undo` i `preview: true` działają jak dotąd: zapisane stany i operacje odwrotne nie zależą od sposobu wykonania zmiany.

<a id="programs-that-stay"></a>

## Programy, które pozostają

Konta, grupy, partycje, systemy plików, zapora i menedżery pakietów pozostają przy programach systemu (`useradd`, `usermod`, `userdel`, `groupadd`, `groupdel`, `gpasswd`, `chpasswd`, `parted`, `mkfs.*`, `nft`, `ufw`, `firewall-cmd`, `apt-get`, `dnf`, `pacman`, `zypper`). Konta i grupy nie są edytowane bezpośrednio w `/etc/passwd`, `/etc/shadow` i `/etc/group`, ponieważ programy stosują także `login.defs`, zakresy identyfikatorów, pliki `/etc/subuid` i `/etc/subgid`, skrzynkę pocztową i pamięć podręczną `nscd` lub `sssd` oraz zakładają blokady (`lckpwdf`, `/etc/passwd.lock`), które respektuje każde inne narzędzie systemu; druga implementacja tego zachowania rozchodziłaby się z programami. Program, który nie jest zainstalowany, kończy polecenie błędem `E_EXTERNAL_MISSING`, a `fix` wskazuje sposób instalacji: `package.install "passwd" manager: apt` w Debianie i Ubuntu, pakiet odpowiedniego menedżera w Fedorze, Arch i openSUSE oraz wiersz polecenia `apk` w Alpine.

<a id="disks"></a>

## Dyski

`disks` wyświetla zamontowane woluminy wraz z ich pojemnością i wolnym miejscem. Polecenie `trash.space` podaje, ile z tego miejsca zajmuje kosz.

```nurt
disks |> filter free < 10gib
```

<a id="native-administration-commands"></a>

## Natywne polecenia administracyjne

Każde z poniższych poleceń zmienia system, przyjmuje `privilege`, zgłasza swój skutek i zapisuje poprzedni stan w koszu. Operacja odwrotna to operacja, którą wykonuje `undo`. Polecenia są ładowane z grupą `administration` opisu narzędzia, więc sesja, która nie administruje systemem, ich nie zawiera.

| Grupa | Polecenia | Systemy | Operacja odwrotna |
|---|---|---|---|
| konta | `accounts.create`, `accounts.modify` (powłoka, katalog domowy, grupy, komentarz, blokada), `accounts.remove` (`keep_home: bool`), `accounts.password` | Linux, macOS, Windows | create i remove są wzajemnie odwrotne (katalog domowy jest zachowywany do wygaśnięcia wpisu); `modify` przywraca zapisane wartości; `password` jest nieodwracalne |
| grupy | `groups.create`, `groups.remove`, `groups.add_member`, `groups.remove_member` | Linux, macOS, Windows | parami |
| montowanie | `mount` (urządzenie, cel, typ, opcje, `persistent`), `unmount` | Linux, macOS; litery dysków i montowania folderów w systemie Windows | `mount` i `unmount` |
| jądro | `sysctl.set` (klucz, wartość, `persistent`), `modules.load`, `modules.unload` | Linux; `sysctl` kluczy zapisywalnych w systemie macOS | poprzednia wartość; load i unload |
| zasilanie | `power.restart`, `power.shutdown` (`at`, `delay`, `message`), `power.cancel` | wszystkie | nieodwracalne po wykonaniu; zaplanowane jest cofane przez `power.cancel` |
| dyski | `disks.partition` (create, delete, resize), `disks.format` (system plików, etykieta) | Linux, macOS, Windows | nieodwracalne |

<a id="network-clock-and-windows-management"></a>

## Sieć, zegar i zarządzanie systemem Windows

Polecenia sieci, zegara, usług i obiektów zarządzania systemu Windows podlegają tym samym zasadom: zgłaszają swój skutek, zapisują poprzedni stan i przyjmują `privilege`.

| Grupa | Polecenia | Systemy | Operacja odwrotna |
|---|---|---|---|
| zapora | `firewall.rules` (odczyt), `firewall.allow`, `firewall.deny`, `firewall.remove` (port, protokół, źródło, kierunek, strefa) | nftables, firewalld i ufw w systemie Linux, pf w systemie macOS, Zapora Windows Defender | dodana reguła jest usuwana |
| sieć | `network.route_add`, `network.route_remove`, `network.dns_set` (serwery, domeny wyszukiwania) | wszystkie | poprzednie trasy i DNS |
| zegar | `clock.timezone_set`, `clock.set`, `clock.ntp` (on, off) | wszystkie | poprzednia strefa czasowa i stan NTP; `clock.set` jest nieodwracalne |
| usługi | `start`, `stop`, `restart`, `enable`, `disable` | wszystkie | jak w tabeli powyżej |
| zarządzanie systemem Windows | wywołania metod `windows.cim` (`invoke: <method>`) | Windows | nieodwracalne, chyba że metoda ma udokumentowaną metodę przeciwną |

<a id="persistence-and-previews"></a>

## Trwałość i podglądy

Hasło podaje się jako odwołanie do sekretu silnika, nigdy jako tekst; kosz go nie przechowuje. `mount` z `persistent: true` zapisuje `/etc/fstab` lub jednostkę montowania systemd, a `sysctl.set` z `persistent: true` zapisuje `/etc/sysctl.d/90-nurt.conf`; oba pliki są rejestrowane w koszu jak każdy plik, więc `undo` je przywraca. Podgląd `disks.partition` i `disks.format` wyświetla urządzenie, jego partycje, systemy plików i punkty montowania oraz rozmiar danych, które zostałyby utracone.

```nurt
accounts.create "deploy" shell: "/bin/bash" groups: ["www-data"] privilege: elevated
groups.add_member "www-data" "backup" privilege: elevated
```

<a id="several-changes-as-one-operation"></a>

## Kilka zmian jako jedna operacja

Zmiana systemu rzadko jest jednym poleceniem. `steps` wykonuje kilka potoków zmieniających jako jeden wpis kosza, w trybie wszystko albo nic; krok oznaczony jako nieodwracalny (restart, program uruchomiony przez `run`, `power.restart`) jest wymieniany przed startem, a po późniejszym niepowodzeniu jest zgłaszany jako niewycofany.

```nurt
steps {
    sysctl.set "net.ipv4.ip_forward" "1" persistent privilege: elevated
    firewall.allow port: 8443 protocol: tcp privilege: elevated
    run ["systemctl", "reload", "app"] cwd: "/" privilege: elevated |> assert exit_code: 0
}
```

`when` wybiera gałąź według stanu systemu, a `each` powtarza zmianę dla listy; `preview` pokazuje wybraną gałąź i każdą iterację bez wprowadzania zmiany. Składnię opisuje [język](../site/language.md).

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
