---
name: sandbox
description: Próba instalatora lub budowania w warstwie kopiowania przy zapisie, a następnie zatwierdzenie wybranych zmian przez kosz albo ich odrzucenie.
commands: [run, sandbox.check, sandbox.list, sandbox.show, sandbox.changes, sandbox.commit, sandbox.discard, undo]
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/guides/sandbox.md -->
<!-- Responsibility:   Documents sandbox.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# sandbox

<a id="what-a-layer-is"></a>

## Czym jest warstwa

`run` z `sandbox: true` uruchamia jeden program w warstwie kopiowania przy zapisie `sb<N>` nad systemami plików hosta. Program widzi każdy plik hosta, ale każdy zapis, usunięcie i zmiana atrybutów trafia do warstwy; prawdziwe pliki nie zmieniają się, dopóki `sandbox.commit` nie przeniesie wybranych zmian do systemu. Zatwierdzenie jest jednym wpisem dziennika kosza, więc jedno `undo` je odwraca. Niepotrzebną warstwę usuwa `sandbox.discard` i nic z niej nie trafia do systemu.

Warstwa nie jest granicą bezpieczeństwa. Chroni przed przypadkową zmianą plików przez program; nie zamyka wrogiego programu. Program działa z uprawnieniami konta, może czytać każdy plik, który czyta konto, a błąd jądra albo otwarty interfejs usługi systemowej pozostaje osiągalny z warstwy. Niezaufany kod uruchamia się w maszynie wirtualnej.

Warstwy istnieją wyłącznie w systemie Linux. W innym systemie każde polecenie grupy `sandbox` kończy się błędem `E_OS_ONLY`, a `run` z `sandbox` błędem `E_UNSUPPORTED` z przyczyną `os`.

Programy potoku (`run line: "a | b"`) działają w tej samej warstwie, a plik, który odbiera ich wyjście (`>`, `stdout`, `stderr`, `tee`), również jest zmianą warstwy. W bloku `steps` pole `sandbox` uruchomienia podaje warstwę następnemu krokowi: `let built = run ["make"] sandbox: true`, potem `sandbox.commit @built.sandbox`.

<a id="checking-the-host"></a>

## Sprawdzenie hosta

`sandbox.check` odczytuje hosta bez zmieniania go i zwraca tryb, którego użyłaby warstwa, wynik każdego sprawdzenia oraz przyczyny odmowy wraz z poprawkami.

```nurt
sandbox.check
```

| Tryb | Kiedy | Co buduje warstwę |
|---|---|---|
| `rootless` | konto bez uprawnień, dozwolone przestrzenie nazw użytkownika, jądro 5.11 lub nowsze (6.6 lub nowsze przy magazynie w pamięci) | system plików overlay jądra w przestrzeni nazw użytkownika |
| `rootless_fuse` | konto bez uprawnień, którego jądro nie montuje overlay w przestrzeni nazw użytkownika, z zainstalowanym `fuse-overlayfs` | program `fuse-overlayfs` |
| `identity` | administrator albo `privilege: elevated` | system plików overlay z odwzorowaniem każdego identyfikatora hosta |

<a id="trying-an-installer"></a>

## Próba instalatora

Pierwsze uruchomienie nieznanego instalatora jest próbą: `sandbox_exit: discard` zlicza zmiany warstwy, raportuje je i usuwa warstwę po zakończeniu programu.

```nurt
run ["sh", "./install.sh", "--prefix", "/home/user/opt"] cwd: "/home/user/src/tool" sandbox: true sandbox_exit: discard
```

Raport wymienia zmiany warstwy pod rekordem `exec`: ścieżki, które program utworzył, zmienił i usunął, z uwagą `network_attempt`, gdy program próbował połączyć się z adresem spoza interfejsu pętli zwrotnej. Nic z tego nie trafia do systemu.

<a id="installing-with-a-commit"></a>

## Instalacja z zatwierdzeniem

Bez `sandbox_exit` warstwa zostaje zachowana do czasu jej zastosowania albo odrzucenia. `sandbox.changes` wymienia jej zmiany, a `diff: true` dodaje różnicę każdego zmienionego pliku tekstowego.

```nurt
run ["make", "install"] cwd: "/home/user/src/tool" sandbox: true
```

```nurt
sandbox.changes "sb3" diff: true
```

`sandbox.commit` przenosi zmiany do systemu. `paths` bierze tylko wpisy pod podanymi ścieżkami, a `exclude` pozostawia wpisy oczekujące; katalog utworzony przez warstwę nad wybranym wpisem jest zatwierdzany razem z nim. Plik z bitem setuid lub setgid jest zatwierdzany tylko z `allow_special: true`, a plik specjalny nigdy.

```nurt
sandbox.commit "sb3" paths: ["/home/user/opt"] exclude: ["**/.cache/**"]
```

Po częściowym zatwierdzeniu warstwa ma stan `partial`, a kolejne `sandbox.commit` bierze resztę jako osobny wpis dziennika. `undo` odwraca zatwierdzenie jak każdą inną zmianę; wpisy znowu oczekują wtedy w warstwie.

<a id="conflicts"></a>

## Konflikty

Przed jakąkolwiek zmianą każdy wybrany wpis jest porównywany z bieżącym stanem systemu. Ścieżka, która ma już tę samą treść i te same uprawnienia, liczy się jako zastosowana.

| Konflikt | Znaczenie |
|---|---|
| `exists` | warstwa tworzy ścieżkę, którą system ma z inną treścią |
| `missing` | warstwa zmienia ścieżkę, której system już nie ma |
| `type_changed` | ścieżka systemu nie jest już tego rodzaju co wtedy, gdy program ją zmieniał |
| `changed_in_system` | system zmienił plik po rozpoczęciu uruchomienia |
| `symlink_in_path` | na ścieżce leży dowiązanie symboliczne systemu, którego warstwa nie zastępuje |
| `content_not_kept` | treści pliku nie udało się skopiować do warstwy |

`on_conflict: error` (domyślnie) kończy zatwierdzenie błędem `E_STALE` i wymienia od razu każdy konflikt; `skip` pozostawia wpisy w konflikcie jako oczekujące z uwagą `sandbox_conflict`; `overwrite` stosuje `exists`, `type_changed` i `changed_in_system`, a poprzednią treść zachowuje w koszu. `missing`, `symlink_in_path` i `content_not_kept` nigdy nie są stosowane.

```nurt
sandbox.changes "sb3" conflicts: true
```

<a id="several-steps-in-one-layer"></a>

## Kilka kroków w jednej warstwie

`sandbox: "sb<N>"` uruchamia kolejny program w warstwie sesji, która czeka na zatwierdzenie. Program widzi zapisy wcześniejszych uruchomień, więc konfiguracja, budowanie i instalacja tworzą jedną warstwę i jedno zatwierdzenie.

```nurt
run ["./configure", "--prefix=/home/user/opt"] cwd: "/home/user/src/tool" sandbox: true
```

```nurt
run ["make", "install"] cwd: "/home/user/src/tool" sandbox: "sb3"
```

Kolejne uruchomienie zachowuje tryb i tożsamość warstwy: warstwa zbudowana z `privilege: elevated` przyjmuje kolejne uruchomienia tylko z `privilege: elevated`, a inna wartość `sandbox_identity` kończy się błędem `E_PARAM_CONFLICT`.

<a id="network"></a>

## Sieć

| `sandbox_net` | Program otrzymuje |
|---|---|
| `block` (domyślnie `sandbox.net`) | własną sieć wyłącznie z interfejsem pętli zwrotnej |
| `log` | sieć hosta; każda próba połączenia jest zapisywana jako rekord `sandbox_net` |
| `allow` | sieć hosta bez rekordów |

Warstwa zachowuje pliki hosta bez zmian; nie cofa tego, co program wysłał przez sieć. Pobieranie potrzebne instalatorowi działa z `log` lub `allow`; warstwa otrzymuje wtedy uwagę `net:log` lub `net:allow`, a raport oznacza uruchomienie jako nieodwracalne. `sandbox.show "sb3" part: network` wymienia zapisane próby, a `part: processes` uruchomione programy.

<a id="administrator-and-elevated-layers"></a>

## Administrator i warstwy podwyższone

Uruchomienie z `privilege: elevated` albo przez administratora buduje warstwę w trybie `identity`: każdy identyfikator hosta jest odwzorowany, więc program zapisuje w `/usr` i `/etc` oraz nadaje pliki innym kontom wewnątrz warstwy. `sandbox_identity: user` uruchamia program jako konto, a `root` jako administratora. Każde późniejsze wywołanie dotyczące tej warstwy (`sandbox.show`, `sandbox.changes`, `sandbox.commit`, `sandbox.discard` i kolejne uruchomienie) trafia do tego samego zaplecza z podwyższonymi uprawnieniami.

```nurt
run ["dpkg", "-i", "/home/user/tool.deb"] cwd: "/" sandbox: true privilege: elevated
```

<a id="where-the-writes-are-kept"></a>

## Gdzie przechowywane są zapisy

| `sandbox.store` | Zapisy działającego programu | Limit |
|---|---|---|
| `memory` (domyślnie) | system plików w pamięci warstwy | `sandbox_limit`, domyślnie `sandbox.max_size` (2 GiB); powyżej program otrzymuje `ENOSPC` |
| `disk` | katalog `<sandbox.store_dir>/sb<N>` albo katalog warstwy, gdy `sandbox.store_dir` jest pusty | ten sam limit, liczony po uruchomieniu |

Magazyn na dysku służy budowaniu większemu niż pamięć oraz jądrom starszym niż 6.6, których system plików w pamięci nie przenosi atrybutów overlay. Katalog musi leżeć tam, gdzie nakładki mogą wyłączyć go ze swoich warstw dolnych; w przeciwnym razie `run` kończy się błędem `E_UNSUPPORTED` z przyczyną `store_dir`.

<a id="what-a-layer-does-not-protect"></a>

## Czego warstwa nie chroni

| Nie chroni | Dlaczego |
|---|---|
| odczytu prywatnych plików | program czyta każdy plik, który czyta konto |
| sieci | z `log` i `allow` program sięga do prawdziwej sieci |
| usług systemowych | gniazdo usługi, które nie jest zamaskowane, może zmienić system poza warstwą |
| jądra | błąd jądra jest osiągalny z przestrzeni nazw użytkownika |

Katalog stanu Nurt, katalog uruchomieniowy konta, katalog agenta SSH oraz ścieżki z `sandbox.mask` są w warstwie ukryte.

<a id="when-the-host-refuses-a-layer"></a>

## Gdy host odmawia warstwy

| `details.reason` | Poprawka w Ubuntu | Poprawka w Debianie | Poprawka w kontenerze |
|---|---|---|---|
| `userns_disabled` | `sysctl kernel.unprivileged_userns_clone=1` i `user.max_user_namespaces` powyżej 0 | to samo | uruchomienie kontenera z dozwolonymi przestrzeniami nazw użytkownika albo uruchomienie jako administrator |
| `apparmor_userns_restricted` | `sysctl kernel.apparmor_restrict_unprivileged_userns=0` | nie dotyczy | nie dotyczy |
| `overlay_missing` | `modprobe overlay` | `modprobe overlay` | załadowanie modułu na hoście kontenera |
| `overlay_in_userns` | aktualizacja jądra do 5.11 lub nowszego albo instalacja `fuse-overlayfs` | to samo | instalacja `fuse-overlayfs` w kontenerze |
| `tmpfs_xattr` | aktualizacja jądra do 6.6 lub nowszego albo ustawienie `sandbox.store = "disk"` | to samo | ustawienie `sandbox.store = "disk"` |
| `no_fuse` | `apt install fuse-overlayfs` | `apt install fuse-overlayfs` | instalacja `fuse-overlayfs` i udostępnienie kontenerowi `/dev/fuse` |
| `seccomp_missing` | ustawienie `sandbox.observe = "none"` | to samo | to samo |
| `store_dir` | ustawienie `sandbox.store_dir` na katalog w osobnym systemie plików albo pozostawienie go pustym | to samo | to samo |
| `nested` | uruchomienie programu w warstwie, która zawiera wywołanie | to samo | to samo |
| `disabled` | ustawienie `sandbox.enabled = true` w konfiguracji użytkownika | to samo | to samo |

<a id="housekeeping"></a>

## Porządkowanie

`sandbox.list` wymienia warstwy sesji z ich stanem i uwagami (`all_sessions: true` dodaje pozostałe sesje konta), `sandbox.show "sb3"` jedną warstwę, a `sandbox.discard "sb3"` usuwa warstwę, której program nie działa; `sandbox.discard older_than: 7d` usuwa każdą warstwę konta, której ostatnie uruchomienie zakończyło się dawniej. Magazyn przechowuje najwyżej `sandbox.max_layers` warstw i `sandbox.store_max_size` bajtów; powyżej nowa warstwa kończy się błędem `E_LIMIT`.

```nurt
sandbox.discard "sb3"
```

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
