<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/architecture/sandbox.md -->
<!-- Responsibility:   Documents the architecture of the copy-on-write layers: processes, plan of the mounts, store, filter of the system calls and commit. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="copy-on-write-layers"></a>

# Warstwy kopiowania przy zapisie

Moduł `nurt-sandbox` uruchamia jeden program wywołania `run … sandbox: true` w warstwie kopiowania przy zapisie nad systemami plików hosta Linux. Buduje warstwę z przestrzeni nazw użytkownika, montowań, procesów i sieci oraz z systemu plików overlay, po zakończeniu programu zapisuje zmiany warstwy i przenosi wybrane zmiany do systemu przez transakcję kosza. Warstwa nie jest granicą bezpieczeństwa: chroni przed przypadkową zmianą plików przez program i nie zamyka wrogiego programu.

<a id="processes"></a>

## Procesy

| Proces | Działa w | Zadanie |
|---|---|---|
| silnik | przestrzeniach nazw hosta | bada hosta, planuje montowania, tworzy warstwę w magazynie, uruchamia pomocnika i buduje raport |
| pomocnik `nurt sandbox-init` | przestrzeniach nazw hosta | nadzorca: zapisuje mapy identyfikatorów, odpowiada na powiadomienia filtra, eksportuje zmiany przez `/proc/<pierwszy proces>/root` i zapisuje rekord warstwy |
| pierwszy proces warstwy | nowych przestrzeniach nazw użytkownika, montowań, procesów oraz, przy `sandbox_net: block`, sieci | buduje widok warstwy, wchodzi do niego przez `pivot_root`, uruchamia program i czeka na każdy proces warstwy; w trybie `rootless_fuse` uruchamia też jeden `fuse-overlayfs` na każdą nakładkę |
| program | widoku warstwy | działa z filtrem seccomp warstwy, instalowanym po `PR_SET_NO_NEW_PRIVS` jako ostatni krok przed `execve` |

Pomocnik jest tym samym plikiem wykonywalnym `nurt`, rozpoznawanym w `main` przed czymkolwiek innym, aby proces wywołujący `unshare` miał jeden wątek. Odczytuje opis uruchomienia z `sb<N>/<pid>-<czas>-spec.json` i usuwa ten plik po odczytaniu.

<a id="plan-of-the-mounts"></a>

## Plan montowań

Plan jest czystą funkcją tabeli montowań hosta i ustawień warstwy, zapisywaną jako `sb<N>/plan.json`. Tabela pochodzi z wywołań systemowych `listmount` i `statmount`, gdy jądro podaje każde pole każdego montowania (jądro 6.13 i nowsze), a w przeciwnym razie z `/proc/self/mountinfo`; obie drogi dają tę samą tabelę.

| Klasa montowania | Krok planu | W widoku |
|---|---|---|
| dyskowy, pamięciowy lub sieciowy system plików | `overlay_at` albo `bind_alias` dla drugiego montowania tego samego urządzenia | nakładka z montowaniem jako warstwą dolną; montowanie, pod którym leżą inne montowania, otrzymuje szkielet z nakładką nad każdym katalogiem bez montowań |
| system plików jądra | `kernel` | świeże `/proc` i `/dev`, `/sys` tylko do odczytu, pusty katalog tylko do odczytu dla pozostałych |
| FUSE, CIFS, 9p i inne systemy plików bez obsługi nakładek | `bind_readonly`, `passthrough` albo odmowa, według `sandbox.unsupported_fs` | widok tylko do odczytu, prawdziwy system plików albo `E_UNSUPPORTED` |
| ścieżka z `sandbox.mask` i katalogi ukryte | `hide` | pusty `tmpfs` tylko do odczytu nad katalogiem, `/dev/null` nad plikiem |

Przestrzeń nazw użytkownika blokuje każde montowanie hosta, a jądro odmawia nakładki, której katalog dolny zawiera zablokowane montowanie. Odpowiedzią jest szkielet: katalogi montowania są odtwarzane w systemie plików w pamięci warstwy, każdy katalog bez montowań poniżej otrzymuje własną nakładkę, a każdy punkt montowania jest przykryty krokiem swojego montowania.

<a id="store"></a>

## Magazyn

| Miejsce | Zawartość | Czas życia |
|---|---|---|
| `<state>/sandbox/sb<N>/` | `layer.json`, `plan.json`, `entries.jsonl`, `files/`, `processes.jsonl`, `network.jsonl`, `commit.json` | do odrzucenia albo usunięcia przez retencję |
| `sb<N>/rt/` | system plików w pamięci działającej warstwy: szkielety, katalogi górne i robocze | przez czas działania programu |
| `<sandbox.store_dir>/sb<N>` albo `sb<N>/disk/` | katalogi górne i robocze przy `sandbox.store = "disk"`, dowiązane na `rt/store` | przez czas działania programu i eksportu jego zmian |

Magazyn ma uprawnienia `0700`, jego pliki `0600`. Program warstwy mógłby sięgnąć do magazynu, dlatego każda odczytana z niego wartość jest sprawdzana; rekord, który się nie parsuje, ma inny format albo wskazuje inną warstwę, kończy się błędem `E_SANDBOX_CORRUPT`. Warstwa przechodzi przez stany `creating`, `running`, `exporting`, `pending`, `partial`, `committed`, `discarded`, `failed` i `lost`; działająca warstwa, której blokady nie trzyma żaden proces, ma stan `lost`, a gdy kontynuowało ją kolejne uruchomienie, odzyskuje wcześniejszy stan i zmiany.

<a id="export"></a>

## Eksport

Po zakończeniu programu nadzorca odczytuje każdy katalog górny i każdy katalog szkieletu przez `/proc/<pierwszy proces>/root` i zapisuje jeden wiersz `entries.jsonl` na każdy zmieniony wpis, z kopią każdego zapisanego pliku w `files/`. Znacznik usunięcia nakładki (urządzenie znakowe 0/0) oznacza usunięcie, a katalog z `user.overlay.opaque`, który program usunął i utworzył ponownie, jest porównywany z katalogiem hosta nazwa po nazwie, więc wpisami są tylko różnice; w trybie `rootless_fuse` to samo znaczą znaczniki `.wh.<nazwa>`, `.wh..wh..opq` i `user.fuseoverlayfs.opaque` programu `fuse-overlayfs`. Eksport działa poza przestrzenią nazw użytkownika i widzi prawdziwych właścicieli plików.

<a id="filter-of-the-system-calls"></a>

## Filtr wywołań systemowych

| Wywołania | Odpowiedź |
|---|---|
| inna architektura, ABI `x32` | proces zostaje zabity |
| profil `sandbox.hardening` (domyślnie ładowanie modułów jądra, `bpf`, `io_uring`, wywołania montowań, `setns` i `unshare`) | `EPERM` |
| `clone3`, z wyjątkiem `relaxed` | `ENOSYS`, aby biblioteka C użyła `clone` |
| `clone` z flagą nowej przestrzeni nazw, z wyjątkiem `relaxed` | `EPERM` |
| `execve`, `execveat` przy `sandbox.observe = "all"` | powiadomienie: nadzorca zapisuje start w `processes.jsonl` |
| `connect`, `sendto` z adresem, gdy `sandbox.observe` jest różne od `none`, a sieć to `block` lub `log` | powiadomienie: nadzorca zapisuje próbę w `network.jsonl` |

Powiadomienie jest zapisem, nie zabezpieczeniem: inny wątek programu może zmienić argument po jego odczytaniu przez nadzorcę. Zabezpieczeniem są przestrzenie nazw i maski widoku.

<a id="commit"></a>

## Zatwierdzenie

`sandbox.commit` wybiera oczekujące wpisy, porównuje każdy z nich z bieżącym stanem systemu i buduje jedną operację na plikach na każdy cel: utworzone katalogi, najpierw nadrzędne; utworzone pliki; zmienione pliki i dowiązania; utworzone dowiązania; zmiany uprawnień; usunięcia, po jednym na usunięte drzewo. Operacje wykonuje jedna transakcja kosza, która zachowuje poprzednią treść każdego celu, więc zatwierdzenie jest jednym wpisem dziennika rodzaju `sandbox.commit`, który odwraca `undo`. Warstwa zapisuje w `commit.json` zamiar zatwierdzenia z numerem jego wpisu dziennika, a każde późniejsze polecenie dotyczące warstwy uzgadnia ten zamiar z dziennikiem: cofnięty wpis dziennika przywraca jego wpisom stan oczekujących.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
