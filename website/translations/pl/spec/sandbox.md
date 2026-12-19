<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/spec/sandbox.md -->
<!-- Responsibility:   Documents sandbox.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.13, 2026-12-19 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Warstwy z kopiowaniem przy zapisie polecenia `run`

Niniejszy dokument określa warstwy z kopiowaniem przy zapisie, w których `run` wykonuje program (parametr `sandbox`), sondę hosta oraz właściwości systemu Linux, na których opierają się warstwy. Dokumentacja Rust crate'a `nurt-sandbox` jest normatywna dla sygnatur; niniejszy dokument jest normatywny dla zachowania, przyczyn odmowy i wymagań wobec jądra.

## 1. Zasady {#1-principles}

1. Izolacja zapisów. Program w warstwie zapisuje do warstwy górnej nad rzeczywistymi systemami plików. Żaden zapis programu nie trafia do rzeczywistego pliku; rzeczywiste pliki zmieniają się wyłącznie wtedy, gdy `sandbox.commit` przenosi wybrane zmiany transakcją zmian kosza, jako jeden wpis dziennika operacji, który wycofuje `undo`.
2. Brak granicy bezpieczeństwa. Warstwa chroni pliki przed przypadkową zmianą przez program; nie izoluje programu wrogiego. Gniazda usług systemowych są maskowane, lecz błąd jądra lub otwarty interfejs usługi pozostają osiągalne. Niezaufany kod uruchamia się w maszynie wirtualnej.
3. Jawna odmowa. Gdy host nie może utworzyć warstwy, `run` z parametrem `sandbox` kończy się błędem `E_UNSUPPORTED` przed uruchomieniem programu, z przyczyną w `details.reason` i sposobem jej usunięcia w `fix`. Warstwa nigdy nie jest zastępowana uruchomieniem bez warstwy.
4. Wyłącznie Linux. Warstwy korzystają z przestrzeni użytkowników, przestrzeni montowań i systemu plików overlay systemu Linux. W innym systemie każde polecenie grupy `sandbox` kończy się błędem `E_OS_ONLY`.

## 2. Konfiguracja {#2-configuration}

Sekcja `[sandbox]` konfiguracji zawiera klucze warstw (specyfikacja konfiguracji, punkt 7.17). `sandbox.enabled` ma wartość `false` do czasu ukończenia warstw; przy `false` polecenie `run` z parametrem `sandbox` kończy się błędem `E_UNSUPPORTED` z przyczyną `disabled`. Plik projektu nie może ustawiać `sandbox.*`.

## 3. Sonda hosta {#3-probe-of-the-host}

Sonda odczytuje host bez jego zmiany i wyznacza tryb warstwy. `sandbox.check` zwraca jej wynik jako jeden rekord rodzaju `map`.

### 3.1 Odczyty {#31-readings}

| Odczyt | Źródło | Gdy nie można odczytać |
|---|---|---|
| system | `std::env::consts::OS` | nigdy |
| wydanie jądra | `uname(2)`, pole `release` | pusty tekst; każde wymaganie wobec jądra uznaje się za spełnione |
| administrator | efektywny identyfikator użytkownika 0 | nigdy |
| `kernel.unprivileged_userns_clone` | `/proc/sys/kernel/unprivileged_userns_clone` | brak przełącznika zezwala na przestrzenie |
| `user.max_user_namespaces` | `/proc/sys/user/max_user_namespaces` | wartość nieznana, zezwala na przestrzenie |
| `kernel.apparmor_restrict_unprivileged_userns` | `/proc/sys/kernel/apparmor_restrict_unprivileged_userns` | brak przełącznika niczego nie ogranicza |
| system plików overlay | wiersz `overlay` w `/proc/filesystems` | brak |
| powiadomienia o wywołaniach systemowych | `user_notif` w `/proc/sys/kernel/seccomp/actions_avail` | brak |
| `fuse-overlayfs` | ścieżka wyszukiwania wywołania | brak |
| `fusermount3`, `fusermount` | ścieżka wyszukiwania wywołania | brak |
| wywołanie wewnątrz warstwy | zmienna `NURT_SANDBOX` | nigdy |

### 3.2 Sprawdzenia {#32-checks}

| Sprawdzenie | Wartości | Reguła |
|---|---|---|
| `userns` | `ok`, `disabled`, `restricted` | `disabled`, gdy `unprivileged_userns_clone` ma wartość 0 albo `max_user_namespaces` ma wartość 0; w przeciwnym razie `restricted`, gdy `apparmor_restrict_unprivileged_userns` jest różne od 0 |
| `overlay` | `ok`, `missing` | jądro wymienia system plików `overlay` |
| `overlay_in_userns` | `ok`, `kernel_too_old` | jądro 5.11 lub nowsze |
| `tmpfs_user_xattr` | `ok`, `kernel_too_old` | jądro 6.6 lub nowsze |
| `seccomp_notify` | `ok`, `missing` | dostępna akcja `user_notif`; jej brak nie uniemożliwia utworzenia warstwy, lecz wyłącza rejestr programów i połączeń |
| `fuse_overlayfs` | `ok`, `missing` | program znajduje się w ścieżce wyszukiwania |

W systemie innym niż Linux każde sprawdzenie ma wartość `not_applicable`.

### 3.3 Tryb {#33-mode}

| `sandbox.mode` | Tryb | Wymagania |
|---|---|---|
| `auto` | `identity` dla administratora, w przeciwnym razie `rootless`, gdy spełnia wymagania, a gdy nie — `fuse`, gdy spełnia wymagania; bez możliwego trybu przyczyny trybu `rootless` | jak niżej |
| `rootless` | `rootless` | `userns` `ok`, `overlay` `ok`, `overlay_in_userns` `ok`, `tmpfs_user_xattr` `ok` |
| `identity` | `identity` | administrator, `overlay` `ok` |
| `fuse` | `fuse` | `userns` `ok`, `fuse_overlayfs` `ok` |

### 3.4 Przyczyny {#34-reasons}

Przyczyny są wymieniane w kolejności: system, przełącznik `sandbox.enabled`, wywołanie wewnątrz warstwy oraz przyczyny trybu w kolejności sprawdzeń. Każdy kod jest wartością `details.reason` błędu `E_UNSUPPORTED`.

| Przyczyna | Warunek | Sposób usunięcia |
|---|---|---|
| `os` | system nie jest Linuksem | uruchom program w systemie Linux lub w maszynie wirtualnej z Linuksem |
| `disabled` | `sandbox.enabled = false` | ustaw `sandbox.enabled = true` w konfiguracji użytkownika |
| `nested` | ustawiona zmienna `NURT_SANDBOX` | uruchom program w warstwie, która zawiera to wywołanie |
| `identity_needs_administrator` | `sandbox.mode = "identity"` bez uprawnień administratora | uruchom z `privilege: elevated` albo ustaw `sandbox.mode = "auto"` |
| `userns_disabled` | `userns` ma wartość `disabled` | ustaw `kernel.unprivileged_userns_clone=1` oraz `user.max_user_namespaces` powyżej 0 albo uruchom jako administrator |
| `apparmor_userns_restricted` | `userns` ma wartość `restricted` | ustaw `kernel.apparmor_restrict_unprivileged_userns=0` albo uruchom jako administrator |
| `no_fuse` | tryb `fuse` bez programu `fuse-overlayfs` | zainstaluj pakiet `fuse-overlayfs` |
| `overlay_missing` | `overlay` ma wartość `missing` | załaduj moduł poleceniem `modprobe overlay` |
| `overlay_in_userns` | tryb `rootless` i `overlay_in_userns` ma wartość `kernel_too_old` | zaktualizuj jądro, zainstaluj `fuse-overlayfs` albo uruchom jako administrator |
| `tmpfs_xattr` | tryb `rootless` i `tmpfs_user_xattr` ma wartość `kernel_too_old` | zaktualizuj jądro albo ustaw `sandbox.store = "disk"` |

## 4. Potwierdzone właściwości systemu Linux {#4-facts-of-linux-confirmed-for-the-layers}

Poniższe właściwości zmierzono na jądrze 7.0.0-38 z konta bez uprawnień (identyfikator użytkownika 1001). Projekt warstw opiera się na nich; zmiana którejkolwiek z nich zmienia projekt.

| Właściwość | Pomiar | Konsekwencja |
|---|---|---|
| Wywołania systemowe montowań są dostępne w `rustix` 1.1.6 | obecne są `unshare`, `unshare_unsafe`, `fsopen`, `fsconfig_create`, `fsmount`, `move_mount`, `open_tree`, `pivot_root`; brak `mount_setattr` | `mount_setattr` jest wywoływane przez `libc::syscall` |
| System plików w pamięci w przestrzeni użytkowników przechowuje warstwę górną | montowanie overlay z `userxattr` nad `tmpfs` kończy się powodzeniem; zapis pliku dolnej warstwy ustawia w warstwie górnej `user.overlay.origin`, a katalog utworzony ponownie po usunięciu otrzymuje `user.overlay.opaque` | magazynem warstwy jest domyślnie `tmpfs` (`sandbox.store = "memory"`) |
| Proces spoza przestrzeni odczytuje warstwę górną | proces tego samego konta spoza przestrzeni użytkowników odczytuje warstwę górną przez `/proc/<pid>/root` z rzeczywistym właścicielem (1001:974), atrybutem `user.overlay.origin` i znacznikiem usunięcia w postaci urządzenia znakowego 0/0 | eksport warstwy odbywa się poza przestrzenią użytkowników i widzi rzeczywistych właścicieli |
| `pivot_root` po zbudowaniu widoku | `pivot_root . oldroot` w potomnej przestrzeni montowań nad nakładką kończy się powodzeniem, a proces nadrzędny nadal widzi nakładkę | proces nadrzędny buduje widok, a proces potomny do niego wchodzi |
| Zapis pliku innego konta kończy się niepowodzeniem | plik `0666` administratora jest widoczny w warstwie jako 65534:65534; zapis kończy się błędem `EOVERFLOW`, a warstwa górna pozostaje pusta | raport oznacza taki zapis notatką `partial_isolation` z przyczyną `foreign_owner`; takie pliki zapisuje tryb `identity` |
| Wejście pomocnika ma jeden wątek | `main` programu `nurt` przed przekazaniem sterowania odczytuje wyłącznie argumenty i zmienne | pomocnik jest osobnym procesem uruchamianym przez `exec` i rozpoznawanym w `main` przed wszystkimi innymi czynnościami |

## 5. Plan montowań {#5-plan-of-the-mounts}

Plan montowań warstwy jest czystą funkcją tablicy montowań hosta (`/proc/self/mountinfo`) i ustawień warstwy; jest zapisywany jako `plan.json` w katalogu warstwy. Kroki prowadzą od montowania nadrzędnego do potomnych; montowanie przesłonięte późniejszym montowaniem w tym samym punkcie oraz wszystkie montowania pod nim są pomijane.

| Klasa | Systemy plików | Krok |
|---|---|---|
| `overlay` | `ext2`, `ext3`, `ext4`, `xfs`, `btrfs`, `f2fs`, `jfs`, `tmpfs`, `ramfs`, `zfs`, `squashfs`, `erofs`, `iso9660`, `overlay`, `nfs`, `nfs4`, `vfat`, `exfat`, `ntfs3`, `bcachefs` | `overlay_at`: nakładka z montowaniem jako warstwą dolną; drugie montowanie tego samego urządzenia, którego korzeń leży wewnątrz korzenia pierwszego, staje się krokiem `bind_alias`, czyli widokiem nakładki pierwszego |
| `pseudo` | `proc`, `sysfs`, `cgroup`, `cgroup2`, `devtmpfs`, `devpts`, `mqueue` i pozostałe systemy plików jądra | `kernel`: nowe `/proc` i `/dev`, `/sys` tylko do odczytu oraz pusty katalog tylko do odczytu dla pozostałych punktów montowania; montowania pod nimi są pomijane |
| `unsupported` | `fuse.*`, `fuseblk`, `cifs`, `smb3`, `9p`, `virtiofs`, `ecryptfs`, `ceph`, `glusterfs`, `lustre` i każdy nieznany typ | według `sandbox.unsupported_fs`: `bind_readonly` (`readonly`, domyślnie; notatka `fs_readonly:<ścieżka>`), `passthrough` (`passthrough`; notatka `fs_passthrough:<ścieżka>`) albo odmowa `E_UNSUPPORTED` z przyczyną `unsupported_fs` (`fail`) |

Istniejące ścieżki z `sandbox.mask` stają się krokami `hide` na końcu planu: katalog zakrywa pusty `tmpfs` tylko do odczytu, a plik lub gniazdo — `/dev/null`. Montowanie hosta tylko do odczytu zachowuje nakładkę z notatką `lower_readonly:<ścieżka>`. Ścieżka, która nie jest poprawnym UTF-8, jest zapisywana w `plan.json` jako `b64:` i jej bajty w base64.

## 6. Magazyn warstw {#6-store-of-the-layers}

Warstwy są przechowywane w katalogu stanu konta, w `<state>/sandbox/`, z uprawnieniami `0700`; każdy plik magazynu ma uprawnienia `0600`.

| Ścieżka | Zawartość |
|---|---|
| `sequence`, `sequence.lock` | ostatni numer warstwy i blokada numeracji; numer nigdy nie jest nadawany dwukrotnie, także po usunięciu warstwy |
| `sb<N>/layer.json` | rekord warstwy w formacie `nurt-sandbox/1`, nie większy niż 4 MiB |
| `sb<N>/layer.lock` | blokada, którą trzyma proces uruchamiający albo eksportujący warstwę |
| `sb<N>/plan.json` | plan montowań (punkt 5) |

Warstwa jest tworzona w `sb<N>.partial/` i przemianowywana po zapisaniu kompletnego rekordu; rekord jest zastępowany przez plik tymczasowy i zmianę nazwy. Program warstwy może sięgnąć do jej magazynu, dlatego każda odczytana z niego wartość jest sprawdzana: rekord, którego nie da się odczytać, który ma inny format albo wskazuje inną warstwę, kończy się błędem `E_SANDBOX_CORRUPT`.

| Stan | Znaczenie | Następne stany |
|---|---|---|
| `creating` | magazyn warstwy jest przygotowywany | `running`, `failed`, `discarded` |
| `running` | program działa w warstwie | `exporting`, `failed`, `lost` |
| `exporting` | zmiany warstwy są eksportowane | `pending`, `failed`, `lost` |
| `pending` | zmiany czekają na zatwierdzenie albo odrzucenie | `running`, `partial`, `committed`, `discarded` |
| `partial` | część zmian jest zatwierdzona | `partial`, `committed`, `discarded` |
| `committed` | wszystkie zmiany są zatwierdzone | brak |
| `discarded` | warstwa została odrzucona | brak |
| `failed` | warstwy nie udało się uruchomić albo wyeksportować | `discarded` |
| `lost` | proces trzymający warstwę zakończył się w trakcie uruchomienia albo eksportu | `discarded` |

Warstwa w stanie `creating`, `running` albo `exporting`, której blokady nie trzyma żaden proces, jest zgłaszana jako `lost`.

Retencja usuwa warstwy, których nie trzyma żaden proces, w tej kolejności: warstwy `committed`, `discarded`, `failed` i `lost`, których ostatnie uruchomienie zakończyło się dawniej niż `sandbox.retention`; warstwy `pending` i `partial` utworzone dawniej niż `sandbox.pending_max_age`; następnie najstarsze zakończone warstwy, dopóki magazyn zawiera więcej warstw niż `sandbox.max_layers` albo więcej bajtów niż `sandbox.store_max_size`. Uszkodzona warstwa pozostaje do usunięcia poleceniem `sandbox.discard`. Retencja działa przed każdym `sandbox.list`. Przed usunięciem warstwy każdy jej katalog otrzymuje uprawnienia `u+rwx`, ponieważ katalog roboczy nakładki ma uprawnienia `0000`.

## 7. Polecenia warstw {#7-commands-of-the-layers}

| Polecenie | Wynik |
|---|---|
| `sandbox.list` | jeden rekord `sandbox` na warstwę sesji w kolejności numerów; `state` wybiera jeden stan, `all_sessions` dodaje warstwy pozostałych sesji, `limit` zostawia ostatnie warstwy; uszkodzona warstwa jest pomijana |
| `sandbox.show` | rekord `sandbox` jednej warstwy (`part: summary`), kroki jej planu montowań jako rekordy `map` z polami `layer`, `no`, `step` i polami kroku (`part: mounts`) albo oba (`part: all`) |
| `sandbox.discard` | usuwa jedną warstwę, także uszkodzoną, albo z `older_than` każdą warstwę konta, której nie trzyma żaden proces i której ostatnie uruchomienie zakończyło się dawniej; jeden rekord `effect` na warstwę z celem `sandbox:sb<N>` i licznikiem `bytes`; skutek jest nieodwracalny z powodem `purged`, a pliki systemu nie są zmieniane |

Rekord `sandbox` wymienia w polu `next` gotowe wiersze kolejnych kroków: `sandbox.show sb<N>` i `sandbox.discard sb<N>` dla warstwy `pending` albo `partial` oraz `sandbox.show sb<N> part: mounts` i `sandbox.discard sb<N>` dla warstwy `failed` albo `lost`.

## 8. Błędy {#8-errors}

| Kod | Kiedy |
|---|---|
| `E_UNSUPPORTED` | host nie może utworzyć warstwy; `details.reason` zawiera przyczynę z punktu 3.4, a `fix` sposób jej usunięcia; etapem jest `bind` dla przyczyny znanej z wywołania i `plan` dla przyczyny wynikającej z jądra |
| `E_OS_ONLY` | polecenie grupy `sandbox` w systemie innym niż Linux |
| `E_SANDBOX_CORRUPT` | magazyn warstwy jest uszkodzony lub został podmieniony: manifest nie daje się odczytać, brakuje wpisu albo zmienił się właściciel magazynu; warstwa pozostaje do wglądu i nic nie zostaje zatwierdzone |
| `E_NOT_FOUND` | warstwa wskazana w wywołaniu nie istnieje; `problem = "sandbox"` |
| `E_IN_USE` | warstwa wskazana w wywołaniu jest uruchomiona albo trwa jej eksport |
| `E_INVALID_VALUE` | identyfikator warstwy nie jest literami `sb` z numerem bez zera wiodącego |
| `E_CONFIG` | silnik nie ma katalogu stanu, więc nie ma magazynu warstw |
| `E_MISSING_PARAM` | `sandbox.discard` nie podaje ani warstwy, ani `older_than` |
| `E_PARAM_CONFLICT` | `sandbox.discard` podaje zarówno warstwę, jak i `older_than` |

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
