<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/spec/sandbox.md -->
<!-- Responsibility:   Documents sandbox.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Warstwy kopiowania przy zapisie polecenia `run`

Niniejszy dokument określa warstwy z kopiowaniem przy zapisie, w których `run` wykonuje program (parametr `sandbox`), sondę hosta oraz właściwości systemu Linux, na których opierają się warstwy. Dokumentacja Rust crate'a `nurt-sandbox` jest normatywna dla sygnatur; niniejszy dokument jest normatywny dla zachowania, przyczyn odmowy i wymagań wobec jądra.

<a id="1-principles"></a>

## 1. Zasady

1. Izolacja zapisów. Program w warstwie zapisuje do warstwy górnej nad rzeczywistymi systemami plików. Żaden zapis programu nie trafia do rzeczywistego pliku; rzeczywiste pliki zmieniają się wyłącznie wtedy, gdy `sandbox.commit` przenosi wybrane zmiany transakcją zmian kosza, jako jeden wpis dziennika operacji, który wycofuje `undo`.
2. Brak granicy bezpieczeństwa. Warstwa chroni pliki przed przypadkową zmianą przez program; nie izoluje programu wrogiego. Gniazda usług systemowych są maskowane, lecz błąd jądra lub otwarty interfejs usługi pozostają osiągalne. Niezaufany kod uruchamia się w maszynie wirtualnej.
3. Jawna odmowa. Gdy host nie może utworzyć warstwy, `run` z parametrem `sandbox` kończy się błędem `E_UNSUPPORTED` przed uruchomieniem programu, z przyczyną w `details.reason` i sposobem jej usunięcia w `fix`. Warstwa nigdy nie jest zastępowana uruchomieniem bez warstwy.
4. Wyłącznie Linux. Warstwy korzystają z przestrzeni użytkowników, przestrzeni montowań i systemu plików overlay systemu Linux. W innym systemie każde polecenie grupy `sandbox` kończy się błędem `E_OS_ONLY`.

<a id="2-configuration"></a>

## 2. Konfiguracja

Sekcja `[sandbox]` konfiguracji zawiera klucze warstw (specyfikacja konfiguracji, punkt 7.17). `sandbox.enabled` ma domyślnie wartość `true`; przy `false` polecenie `run` z parametrem `sandbox` kończy się błędem `E_UNSUPPORTED` z przyczyną `disabled`. Plik projektu nie może ustawiać `sandbox.*`.

<a id="3-probe-of-the-host"></a>

## 3. Sonda hosta

Sonda odczytuje host bez jego zmiany i wyznacza tryb warstwy. `sandbox.check` zwraca jej wynik jako jeden rekord rodzaju `map`.

<a id="31-readings"></a>

### 3.1 Odczyty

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

<a id="32-checks"></a>

### 3.2 Sprawdzenia

| Sprawdzenie | Wartości | Reguła |
|---|---|---|
| `userns` | `ok`, `disabled`, `restricted` | `disabled`, gdy `unprivileged_userns_clone` ma wartość 0 albo `max_user_namespaces` ma wartość 0; w przeciwnym razie `restricted`, gdy `apparmor_restrict_unprivileged_userns` jest różne od 0 |
| `overlay` | `ok`, `missing` | jądro wymienia system plików `overlay` |
| `overlay_in_userns` | `ok`, `kernel_too_old` | jądro 5.11 lub nowsze |
| `tmpfs_user_xattr` | `ok`, `kernel_too_old` | jądro 6.6 lub nowsze |
| `seccomp_notify` | `ok`, `missing` | dostępna akcja `user_notif`; jej brak uniemożliwia utworzenie warstwy, której filtr zgłasza wywołania (punkt 5.4) |
| `fuse_overlayfs` | `ok`, `missing` | program znajduje się w ścieżce wyszukiwania |

W systemie innym niż Linux każde sprawdzenie ma wartość `not_applicable`.

<a id="33-mode"></a>

### 3.3 Tryb

| `sandbox.mode` | Tryb | Wymagania |
|---|---|---|
| `auto` | `identity` dla administratora, w przeciwnym razie `rootless`, gdy spełnia wymagania (`fuse`, gdy katalog roboczy albo katalog nad nim należy do konta i do innej grupy, a `fuse-overlayfs` jest zainstalowany), a gdy nie — `fuse`, gdy spełnia wymagania; bez możliwego trybu przyczyny trybu `rootless` | jak niżej |
| `rootless` | `rootless` | `userns` `ok`, `overlay` `ok`, `overlay_in_userns` `ok` oraz `tmpfs_user_xattr` `ok` przy `sandbox.store = "memory"` |
| `identity` | `identity` | administrator, `overlay` `ok` |
| `fuse` | `fuse`, zapisywany w warstwie jako `rootless_fuse` | `userns` `ok`, `fuse_overlayfs` `ok` |

<a id="34-reasons"></a>

### 3.4 Przyczyny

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
| `tmpfs_xattr` | tryb `rootless`, `sandbox.store = "memory"` i `tmpfs_user_xattr` ma wartość `kernel_too_old` | zaktualizuj jądro albo ustaw `sandbox.store = "disk"` |
| `seccomp_missing` | `seccomp_notify` ma wartość `missing`, a `sandbox.observe` ma wartość `all` albo `network` przy `sandbox.net` innym niż `allow` | ustaw `sandbox.observe = "none"` albo zaktualizuj jądro do wersji 5.5 lub nowszej |

<a id="4-facts-of-linux-confirmed-for-the-layers"></a>

## 4. Potwierdzone właściwości systemu Linux

Poniższe właściwości zmierzono na jądrze 7.0.0-38 z konta bez uprawnień (identyfikator użytkownika 1001). Projekt warstw opiera się na nich; zmiana którejkolwiek z nich zmienia projekt.

| Właściwość | Pomiar | Konsekwencja |
|---|---|---|
| Wywołania systemowe montowań są dostępne w `rustix` 1.1.6 | obecne są `unshare`, `unshare_unsafe`, `fsopen`, `fsconfig_create`, `fsmount`, `move_mount`, `open_tree`, `pivot_root`; brak `mount_setattr` | `mount_setattr` jest wywoływane przez `libc::syscall` |
| System plików w pamięci w przestrzeni użytkowników przechowuje warstwę górną | montowanie overlay z `userxattr` nad `tmpfs` kończy się powodzeniem; zapis pliku dolnej warstwy ustawia w warstwie górnej `user.overlay.origin`, a katalog utworzony ponownie po usunięciu otrzymuje `user.overlay.opaque` | magazynem warstwy jest domyślnie `tmpfs` (`sandbox.store = "memory"`) |
| Proces spoza przestrzeni odczytuje warstwę górną | proces tego samego konta spoza przestrzeni użytkowników odczytuje warstwę górną przez `/proc/<pid>/root` z rzeczywistym właścicielem (1001:974), atrybutem `user.overlay.origin` i znacznikiem usunięcia w postaci urządzenia znakowego 0/0 | eksport warstwy odbywa się poza przestrzenią użytkowników i widzi rzeczywistych właścicieli |
| `pivot_root` po zbudowaniu widoku | `pivot_root . oldroot` w potomnej przestrzeni montowań nad nakładką kończy się powodzeniem, a proces nadrzędny nadal widzi nakładkę | proces nadrzędny buduje widok, a proces potomny do niego wchodzi |
| Zapis pliku innego konta kończy się niepowodzeniem | plik `0666` administratora jest widoczny w warstwie jako 65534:65534; zapis kończy się błędem `EOVERFLOW`, a warstwa górna pozostaje pusta | warstwa trybu `rootless`, której katalog roboczy albo katalog nad nim należy do konta i do innej grupy, dostaje notatkę `foreign_owner:<ścieżka>`, którą raport pokazuje jako `partial_isolation`; w takim katalogu zapisuje tryb `fuse`, a pliki każdego konta zapisuje tryb `identity` |
| Wejście pomocnika ma jeden wątek | `main` programu `nurt` przed przekazaniem sterowania odczytuje wyłącznie argumenty i zmienne | pomocnik jest osobnym procesem uruchamianym przez `exec` i rozpoznawanym w `main` przed wszystkimi innymi czynnościami |
| Nakładka w przestrzeni użytkowników odrzuca warstwę dolną z zablokowanymi montowaniami poniżej | `clone_private_mount` odrzuca katalog dolny, w którym leży montowanie hosta (w przestrzeni każde montowanie hosta jest zablokowane): `lowerdir=/`, `/var` i `/data` kończą się błędem `EINVAL`, `lowerdir=/etc`, `/home` i `/tmp` kończą się powodzeniem; zablokowanego montowania nie można odmontować, a jego powiązanie bez montowań potomnych jest odrzucane | montowanie z innymi montowaniami poniżej otrzymuje szkielet z nakładką nad każdym katalogiem bez montowań (punkt 5.1) |
| `redirect_dir=off` jest odrzucane razem z `userxattr` | montowanie kończy się błędem `EINVAL`; `redirect_dir=nofollow` kończy się powodzeniem, a zmiana nazwy katalogu dolnego kończy się błędem `EXDEV` | nakładki używają `redirect_dir=nofollow` |

<a id="5-plan-of-the-mounts"></a>

## 5. Plan montowań

Plan montowań warstwy jest czystą funkcją tablicy montowań hosta i ustawień warstwy; jest zapisywany jako `plan.json` w katalogu warstwy. Kroki prowadzą od montowania nadrzędnego do potomnych i od nakładki do jej widoków; montowanie, którego nakładka leżałaby pod nim samym, na przykład podwolumin w `/` z całym systemem plików zamontowanym poniżej, otrzymuje własną nakładkę. Montowanie przesłonięte późniejszym montowaniem w tym samym punkcie oraz wszystkie montowania pod nim są pomijane.

| Klasa | Systemy plików | Krok |
|---|---|---|
| `overlay` | `ext2`, `ext3`, `ext4`, `xfs`, `btrfs`, `f2fs`, `jfs`, `tmpfs`, `ramfs`, `zfs`, `squashfs`, `erofs`, `iso9660`, `overlay`, `nfs`, `nfs4`, `vfat`, `exfat`, `ntfs3`, `bcachefs` | `overlay_at`: nakładka z montowaniem jako warstwą dolną; drugie montowanie tego samego urządzenia, którego korzeń leży wewnątrz korzenia pierwszego, staje się krokiem `bind_alias`, czyli widokiem nakładki pierwszego |
| `pseudo` | `proc`, `sysfs`, `cgroup`, `cgroup2`, `devtmpfs`, `devpts`, `mqueue` i pozostałe systemy plików jądra | `kernel`: nowe `/proc` i `/dev`, `/sys` tylko do odczytu oraz pusty katalog tylko do odczytu dla pozostałych punktów montowania; montowania pod nimi są pomijane |
| `unsupported` | `fuse.*`, `fuseblk`, `cifs`, `smb3`, `9p`, `virtiofs`, `ecryptfs`, `ceph`, `glusterfs`, `lustre` i każdy nieznany typ | według `sandbox.unsupported_fs`: `bind_readonly` (`readonly`, domyślnie; notatka `fs_readonly:<ścieżka>`), `passthrough` (`passthrough`; notatka `fs_passthrough:<ścieżka>`) albo odmowa `E_UNSUPPORTED` z przyczyną `unsupported_fs` (`fail`) |

Tablica montowań jest odczytywana wywołaniami systemowymi `listmount` i `statmount`, gdy jądro podaje każde pole każdego montowania: identyfikatory z `/proc/self/mountinfo` (`mnt_id_old`, `mnt_parent_id_old`), urządzenie, korzeń i punkt montowania, atrybuty, typ z podtypem, źródło oraz opcje systemu plików (`opt_array`, jądro 6.13 i nowsze). Montowania przychodzą w kolejności swoich unikatowych identyfikatorów, czyli w kolejności utworzenia, więc późniejsze montowanie przesłania wcześniejsze w tym samym punkcie tak samo jak w tekście jądra. Bez wywołania albo pola tablica jest odczytywana z `/proc/self/mountinfo`; oba sposoby dają tę samą tablicę.

Istniejące ścieżki z `sandbox.mask` stają się krokami `hide` na końcu planu: katalog zakrywa pusty `tmpfs` tylko do odczytu, a plik lub gniazdo — `/dev/null`. Te same kroki ukrywają katalog stanu silnika, katalog wykonawczy konta (`XDG_RUNTIME_DIR`) i agenta SSH (`SSH_AUTH_SOCK`): jego katalog `ssh-…`, a w innym katalogu samo gniazdo. Każda ścieżka jest brana bez dowiązań symbolicznych, a ścieżka, którą pokazuje też inne montowanie tego samego systemu plików, jest ukrywana także tam. Ścieżka, której nie da się ukryć, kończy uruchomienie przed startem programu. Montowanie hosta tylko do odczytu zachowuje nakładkę z notatką `lower_readonly:<ścieżka>`. Ścieżka, która nie jest poprawnym UTF-8, jest zapisywana w `plan.json` jako `b64:` i jej bajty w base64.

<a id="5-1-view-of-a-layer"></a>

### 5.1 Widok warstwy

Pomocnik `nurt sandbox-init` buduje widok w pamięciowym systemie plików warstwy, zamontowanym w `<state>/sandbox/sb<N>/rt`, o rozmiarze `sandbox_limit` (domyślnie `sandbox.max_size`). Każda nakładka ma opcje `userxattr`, `redirect_dir=nofollow`, `metacopy=off`, `index=off`, `xino=off` i `volatile`; jej katalogi górne leżą w `rt/store/upper/<k>`, a katalog roboczy w `rt/store/work/<n>`.

| Montowanie `overlay_at` hosta | W widoku |
|---|---|
| poniżej nie leży żadne montowanie hosta | jedna nakładka z punktem montowania jako warstwą dolną |
| poniżej leżą inne montowania, na przykład pod `/` | szkielet w `rt/skel/<k>`, powiązany nad punktem montowania |
| korzeń montowania jest plikiem | plik hosta powiązany tylko do odczytu; notatka `file_readonly:<ścieżka>` |
| konto nie ma do niego dostępu | pominięte, a punkt montowania ma uprawnienia `0000`; notatka `mount_unreachable:<ścieżka>` |

| Wpis montowania ze szkieletem | W szkielecie |
|---|---|
| punkt montowania innego montowania | pusty katalog albo plik, zakrywany przez krok tamtego montowania |
| katalog zawierający punkt montowania | katalog szkieletu, zbudowany w ten sam sposób |
| pozostały katalog | nakładka z katalogiem hosta jako warstwą dolną i `rt/store/upper/<k>/<ścieżka>` jako warstwą górną |
| dowiązanie symboliczne | to samo dowiązanie |
| plik, gniazdo, urządzenie | plik hosta powiązany tylko do odczytu; zapis kończy się błędem `EROFS`, usunięcie błędem `EBUSY` |

W trybie `rootless` katalog szkieletu i katalog górny nakładki należą do konta. Katalog hosta należący do innego konta jest pokazywany bez prawa zapisu jego konta (uprawnienia `0755` widoczne jako `0555`), aby program nie tworzył wpisów tam, gdzie host by ich odmówił; katalog, którego konto nie może odczytać, jest pokazywany z uprawnieniami `0000`. W trybie `identity` taki katalog otrzymuje konto, grupę i uprawnienia katalogu hosta (punkt 5.5). Program może tworzyć wpisy w katalogu szkieletu, do którego ma prawo zapisu; są one eksportowane tak samo jak wpisy nakładki.

Widok otrzymuje nowe `/proc` przestrzeni procesów warstwy (`proc_fallback` i `/proc` hosta, gdy jądro go odmówi), `/sys` tylko do odczytu razem z montowaniami pod nim oraz nowe `/dev` z urządzeniami `null`, `zero`, `full`, `random`, `urandom` i `tty` hosta, własną instancją `devpts`, `shm` i dowiązaniami `fd`, `stdin`, `stdout`, `stderr` i `ptmx`. Przy `sandbox_net: block` warstwa ma własną przestrzeń sieciową z włączonym interfejsem `lo`; przy `log` i `allow` program korzysta z sieci hosta, warstwa otrzymuje notatkę `net:log` albo `net:allow`, a raport oznacza uruchomienie jako nieodwracalne z przyczyną `network`.

Programy potoku bajtów są procesami potomnymi jednego procesu, który ma już tożsamość, filtr wywołań systemowych i katalog roboczy warstwy; bajty między nimi przechodzą przez potoki systemu. Ten proces otwiera pliki `stdout`, `stderr` i `tee` w widoku, więc przekierowanie jest zmianą warstwy, przekazuje programom sygnały zatrzymania i kończy się tak jak ostatni program, a z `pipefail` tak jak ostatni program, który się nie powiódł. Zapis uruchomienia przechowuje statusy w `pipe_status`, a liczbę bajtów zapisanych do plików `stdout` i `stderr` w `redirected_bytes`.

<a id="5-2-export"></a>

### 5.2 Eksport

Po zakończeniu programu nadzorca odczytuje każdy katalog górny i każdy katalog szkieletu przez `/proc/<komora>/root` i zapisuje jeden wiersz `entries.jsonl` dla każdego zmienionego wpisu: `k` (montowanie), `path` (ścieżka hosta), `action` (`create`, `modify`, `delete`, `attributes`), `kind` (`file`, `directory`, `link`, `special`) oraz, jeśli dotyczą, `size`, `mode`, `link_target` i `content` — kopię zapisanego pliku w `files/m<k>/<ścieżka>` z uprawnieniami `0600` (`files/raw/<n>` dla ścieżki spoza UTF-8). Wpis innego rodzaju niż ścieżka hosta ma `replaces`, czyli rodzaj wpisu hosta. Wpis pod katalogiem, który zajął miejsce dowiązania symbolicznego hosta, ma `below_link`, czyli ścieżkę dowiązania, i działanie `create`: ta sama ścieżka hosta prowadzi przez dowiązanie do innego katalogu. W trybie `identity` wpis ma także `uid` i `gid`, czyli konto i grupę wpisu. Plik skopiowany do warstwy górnej bez zmiany zawartości i uprawnień nie jest zmianą; w trybie `identity` katalog albo plik o tej samej zawartości z innym kontem lub grupą jest wpisem `attributes`. Znacznik usunięcia (urządzenie znakowe 0/0) to `delete`; katalog z `user.overlay.opaque = y`, który program usunął i utworzył ponownie, jest porównywany z katalogiem hosta nazwa po nazwie na każdej głębokości: plik zapisany ponownie z tą samą zawartością i uprawnieniami nie jest zmianą, a nazwa, która nie została zapisana ponownie, to `delete`. Wpisy szkieletu są porównywane z listą wpisów, które miał przy starcie programu (`rt/prepared.<k>`), więc wpis utworzony albo usunięty w tym czasie przez inny proces hosta nie jest zmianą warstwy. Wolne miejsce magazynu poniżej 64 KiB daje notatkę `sandbox_limit`. W trybie `rootless_fuse` eksport odczytuje także znaczniki `fuse-overlayfs` (punkt 5.8).

<a id="5-3-changes-in-the-report"></a>

### 5.3 Zmiany w raporcie

Każdy wiersz `entries.jsonl` jest jednym rekordem `change` ze `store: layer`, budowanym przez `sandbox.changes` i przez raport uruchomienia. Rekord jest zmianą warstwy, nigdy systemu: nie trafia do dziennika, `undo` go nie obejmuje i nie jest wymieniany w `changes` raportu ani w `@changed`.

| Wpis | `action` | Flagi |
|---|---|---|
| `create` | `create` | `directory`, `symlink` albo `special` i `not_committable`, zależnie od rodzaju |
| `modify` | `modify` | `symlink` dla dowiązania |
| `delete` | `delete` | `whiteout`; `directory` dla katalogu |
| `attributes` | `attributes` | `mode_only` |

Bity `04000` i `02000` trybu pliku dają flagi `setuid` i `setgid`. Plik ma `size_before` i `hash_before` (`sha256:`) obecnej ścieżki hosta oraz `size_after` i `hash_after` kopii w `files/`. Gdy wywołanie prosi o różnicę, plik o rozmiarze najwyżej `sandbox.diff_max_bytes` bajtów, którego obie wersje są tekstem w rozpoznanym kodowaniu (UTF-8, UTF-16, windows-1250 i pozostałe), bez znaku zerowego, otrzymuje fragmenty różnicy (3 wiersze kontekstu, najwyżej `report.diff_max_hunks`) oraz `added` i `removed`; ścieżka pasująca do wzorca z `sandbox.diff_exclude` (`**` dowolny ciąg, `*` dowolny ciąg bez `/`, `?` jeden znak) otrzymuje `diff_omitted_secret`, większy plik `too_large_to_compare`, a inna treść `binary`. Każdy wpis jest porównywany z obecną ścieżką hosta: `conflict:exists` dla tworzonej ścieżki, która już istnieje, `conflict:missing` dla zmienianej albo usuwanej ścieżki, której już nie ma, `conflict:type_changed` dla ścieżki innego rodzaju niż podczas eksportu, a `conflict:content_not_kept` dla pliku, którego zawartości nie udało się skopiować do warstwy.

Raport `run … sandbox: true` ma pole `sandbox`: rekord `sandbox` warstwy z pierwszymi 20 zmianami w polu `changes`, po którym tekst raportu podaje wiersz `next` z krokami warstwy. Raport dodaje notatki `sandbox_pending` (oczekująca warstwa ze zmianami), `sandbox_limit` (notatka `sandbox_limit` magazynu albo notatka `events_limit` zdarzeń), `network_attempt` (próby połączenia z adresem spoza `127.0.0.0/8`, `::1`, `0.0.0.0` i `::`, z ich liczbą oraz pierwszymi pięcioma adresami i werdyktami), `partial_isolation` (notatki `mount_unreachable`, `alias_skipped:`, `readonly_skipped:`, `passthrough_skipped:`, `fs_readonly:`, `fs_passthrough:`, `proc_fallback`, `foreign_owner:`, `net:log` i `net:allow`) oraz `special_permission` (wpisy z `setuid`, `setgid` albo `special`).

### 5.4 Filtr wywołań systemowych i zdarzenia

Program instaluje filtr seccomp po `PR_SET_NO_NEW_PRIVS` jako ostatni krok przed `execve`; dziedziczy go każdy uruchomiony przez niego proces. Filtr jest budowany dla architektury pliku wykonywalnego (`x86_64` albo `aarch64`) i sprawdza w tej kolejności:

| Krok | Warunek | Działanie |
|---|---|---|
| 1 | inna architektura albo wywołanie ABI `x32` | proces zostaje zabity |
| 2 | wywołanie profilu `sandbox.hardening` | `EPERM` |
| 3 | `clone3`, z wyjątkiem `relaxed` | `ENOSYS`, aby biblioteka C użyła `clone` |
| 4 | `clone` z flagą nowej przestrzeni nazw, z wyjątkiem `relaxed` | `EPERM` |
| 5 | przy `strict`: `personality` inne niż 0 i zapytanie `0xffffffff`, `memfd_create` z `MFD_EXEC` | `EPERM` |
| 6 | `execve`, `execveat`, gdy `sandbox.observe` ma wartość `all` | powiadomienie nadzorcy |
| 7 | `connect` oraz `sendto` z adresem, gdy `sandbox.observe` ma wartość inną niż `none`, a sieć `block` albo `log` | powiadomienie nadzorcy |
| 8 | każde inne wywołanie | dozwolone |

| `sandbox.hardening` | Odmawiane wywołania |
|---|---|
| `default` | `kexec_load`, `kexec_file_load`, `init_module`, `finit_module`, `delete_module`, `bpf`, `perf_event_open`, `userfaultfd`, `keyctl`, `add_key`, `request_key`, `open_by_handle_at`, `io_uring_setup`, `io_uring_enter`, `io_uring_register`, `swapon`, `swapoff`, `reboot`, `settimeofday`, `clock_settime`, `acct`, `quotactl`; `mount`, `umount2`, `pivot_root`, `move_mount`, `fsopen`, `fsconfig`, `fsmount`, `fspick`, `open_tree`, `mount_setattr`, `setns`, `unshare` |
| `strict` | `default` oraz `ptrace`, `process_vm_readv`, `process_vm_writev` |
| `relaxed` | `default` bez wywołań montowania, `setns` i `unshare` |

Filtr przekazuje nadzorcy deskryptor swoich powiadomień przez gniazdo uniksowe. Zgłoszone wywołanie czeka na odpowiedź nadzorcy. Nadzorca odczytuje argumenty z `/proc/<pid>/mem`: ścieżkę i najwyżej 64 argumenty o łącznej długości do 4096 bajtów przy uruchomieniu albo najwyżej 128 bajtów adresu połączenia. Z `/proc/<pid>/status` odczytuje proces nadrzędny, identyfikator procesu wewnątrz warstwy (`NSpid`) i użytkownika, z `/proc/<pid>/cwd` katalog roboczy, a rodzaj gniazda z kopii jego deskryptora (`pidfd_getfd`, `SO_TYPE`). Po sprawdzeniu, że wywołanie nadal czeka (`SECCOMP_IOCTL_NOTIF_ID_VALID`), rejestruje wywołanie i odpowiada:

| Wywołanie | Sieć | Werdykt | Odpowiedź |
|---|---|---|---|
| `execve`, `execveat` | dowolna | brak | wywołanie jest kontynuowane |
| `connect`, `sendto` do `127.0.0.0/8`, `::1`, `0.0.0.0` albo `::` | `block` | `allowed` | wywołanie jest kontynuowane w przestrzeni sieciowej warstwy |
| `connect`, `sendto` do innego adresu internetowego | `block` | `blocked` | wywołanie jest kontynuowane; przestrzeń nie ma trasy i jądro go odmawia |
| `connect`, `sendto` do ścieżki gniazda | `block` | `blocked` | `EACCES` |
| `connect`, `sendto` do gniazda abstrakcyjnego albo innej rodziny | `block` | `allowed` | wywołanie jest kontynuowane |
| `connect`, `sendto` | `log` | `observed` | wywołanie jest kontynuowane |

Odpowiedź nie jest zabezpieczeniem: inny wątek programu może zmienić adres po jego odczycie przez nadzorcę. Zabezpieczeniem są przestrzeń sieciowa i maski widoku. Nie są rejestrowane: `sendmsg` i `sendmmsg` z adresem oraz abstrakcyjne gniazda hosta przy `log` i `allow`.

Argumenty uruchomienia są zapisywane bez sekretów: wartość po `--password`, `--passwd`, `--pass`, `--token`, `--secret`, `--api-key`, `--apikey`, `--access-key`, `--secret-key` i `--private-key` (także w postaci `--opcja=wartość`), wartość po `-p` programów `mysql`, `mysqldump`, `mariadb`, `mysqladmin` i `sshpass`, hasło z `użytkownik:hasło` po `-u`, `--user`, `-U` i `--proxy-user` programu `curl`, wartość nagłówka `Authorization`, `Proxy-Authorization`, `Cookie`, `Set-Cookie` albo takiego, którego nazwa zawiera jeden z członów podanych dalej, wartość `NAZWA=wartość`, której nazwa zawiera `TOKEN`, `SECRET`, `PASSWORD`, `PASSWD` albo `KEY`, oraz hasło adresu `schemat://użytkownik:hasło@host` są zastępowane przez `***`.

Po zakończeniu programu nadzorca zapisuje `processes.jsonl`, jeden wiersz na uruchomienie w ich kolejności (`no`, `pid`, `ns_pid`, `ppid_no`, `argv`, `exe`, `cwd`, `uid`, `started_ms`, `depth`), oraz `network.jsonl`, jeden wiersz na rodzinę, adres, port, protokół i werdykt (`no`, `pid`, `process_no`, `call`, `family`, `address`, `port`, `proto`, `verdict`, `errno`, `count`, `first_ms`, `last_ms`). Łącznie zachowywanych jest najwyżej `sandbox.max_events` wierszy; zdarzenia ponad limit są tylko liczone, a warstwa otrzymuje notatkę `events_limit`. Liczniki `processes` i `net_attempts` warstwy obejmują wszystkie zdarzenia.

<a id="55-mode-identity"></a>

### 5.5 Tryb `identity`

Tryb `identity` buduje administrator (efektywny identyfikator użytkownika 0, punkt 3.3). Nadzorca odwzorowuje każdy identyfikator hosta na niego samego: `uid_map` i `gid_map` zawierają `0 0 4294967295`, a `setgroups` pozostaje dozwolone. Program widzi prawdziwe konta i grupy plików; `chown`, bity `04000` i `02000` oraz tworzenie plików innych kont działają w warstwie, a prawa administratora sięgają tylko przestrzeni nazw warstwy.

| `sandbox_identity` | Program w trybie `identity` |
|---|---|
| `root` | użytkownik i grupa 0 |
| `user` (domyślnie) | konto i grupa, do których należy katalog stanu silnika, bez innych grup; wywołanie podwyższone zachowuje katalog stanu konta, więc program działa jako konto |

Warstwa wywołania podwyższonego ma w rekordzie `elevated: true` oraz backend wywołania w `backend` (`self`, `sudo`, `doas`, `run0`). Katalogiem stanu pozostaje katalog konta, a proces podwyższony po zakończeniu przekazuje pliki warstwy kontu.

| Porównanie | Tryb `rootless` | Tryb `identity` |
|---|---|---|
| Odwzorowanie identyfikatorów | jeden identyfikator, `setgroups` zabronione | każdy identyfikator na siebie |
| Konta plików widoczne dla programu | tylko konto; inne pliki jako 65534 | wszystkie konta |
| Zapis w `/usr` lub `/etc` | odmowa jak bez warstwy | zapis w warstwie |
| Konta tworzonych katalogów widoku | konto | konto i grupa hosta |
| Zatwierdzanie | konto, które zatwierdza | administrator, przez backend warstwy (punkt 7.2) |

<a id="56-continuation-of-a-layer"></a>

### 5.6 Kontynuacja warstwy

`run … sandbox: "sb<N>"` uruchamia program w istniejącej warstwie `sb<N>`, aby kilka kroków (`./configure`, `make`, `make install`) budowało jedną warstwę. Warstwa musi należeć do sesji wywołania i czekać na zatwierdzenie (`pending`, `partial`); tryb i prawa podwyższone wywołania muszą być takie same jak przy utworzeniu warstwy, a zatwierdzenie warstwy nie może czekać na swój wpis dziennika.

Uruchomienie przejmuje plan montowań warstwy (`plan.json`), jej tożsamość oraz, jeśli wywołanie ich nie podaje, jej sieć (`sandbox_net`) i limit (`sandbox_limit`); `sandbox_identity` inne niż tożsamość warstwy kończy się błędem `E_PARAM_CONFLICT`. Nadzorca pod blokadą warstwy ponownie odczytuje jej stan i zatwierdzone wpisy, zapisuje stan w polu `continued_from` rekordu i przenosi `files/`, `commit.json` i `entries.jsonl` do `sb<N>/previous/`, a pierwszy proces warstwy przed startem programu zapisuje każdy wpis ponownie w widoku: usunięcie jest usuwane, plik otrzymuje kopię zawartości, dowiązanie swój cel, a każdy wpis swoje uprawnienia (w trybie `identity` najpierw konto i grupę). Wpis, który zatwierdzenie już przeniosło do systemu (`sandbox.commit` warstwy `partial`), jest pomijany, bo pokazuje go system. Wpis specjalny jest pomijany z notatką `replay_skipped:<ścieżka>`.

Eksport po zakończeniu programu ponownie porównuje widok z systemem: wygrywa nowszy stan wpisu, a wpis utworzony i potem usunięty nie jest zmianą. Uruchomienie dopisuje rekord do `runs` warstwy, pozostawia warstwę w stanie `pending` bez `continued_from` i usuwa `previous/` z wcześniejszym `commit.json` (numery zatwierdzonych wpisów odnosiły się do wcześniejszej listy). Uruchomienie, które zawiedzie przed zakończeniem eksportu, przywraca warstwie wcześniejszą listę, kopie, zatwierdzone wpisy i stan z notatką `continue_failed: <komunikat>`. Gdy wcześniej zakończy się sam nadzorca, `continued_from` pozostaje w rekordzie: warstwa ma znowu ten stan, a resztę przywraca następne polecenie na warstwie albo `sandbox.list`.

<a id="57-store-on-the-disk"></a>

### 5.7 Magazyn na dysku

Przy `sandbox.store = "disk"` katalogi górne i robocze nakładek leżą na dysku, więc uruchomienie może zapisać więcej, niż mieści pamięć. Zapisy uruchomienia leżą w `<sandbox.store_dir>/sb<N>` albo, gdy `sandbox.store_dir` jest puste, w katalogu `disk` warstwy; nadzorca tworzy katalog z trybem `0700` przed startem programu i usuwa go po zakończeniu eksportu, więc warstwa zachowuje tylko `entries.jsonl` i `files/`. System plików w pamięci na `rt/` pozostaje i mieści szkielety; katalog zapisów jest dowiązany na `rt/store`.

Jądro odmawia nakładki, której katalog górny leży w jej warstwie dolnej. Dlatego nakładki wyłączają ze swoich warstw dolnych jedną ścieżkę: najbardziej zewnętrzny ukryty katalog planu, który zawiera katalog zapisów (katalog stanu silnika dla miejsca domyślnego, w przeciwnym razie `sandbox.store_dir`; oba są ukryte w widoku), albo sam katalog zapisów. Montowanie zawierające tę ścieżkę dostaje szkielet (punkt 5.1) z pustym katalogiem w tym miejscu, który zakrywa krok `hide`. Ścieżki leżącej w punkcie montowania, pod `bind_alias`, pod montowaniem bez nakładki albo pod systemem plików jądra nie da się wyłączyć i `run` kończy się `E_UNSUPPORTED` z przyczyną `store_dir`, zanim powstanie warstwa; tak samo kończy się `sandbox.store_dir` zawierające `,`, `:` albo `\`. Względna ścieżka `sandbox.store_dir` kończy się `E_CONFIG`.

Tryb `rootless` z magazynem na dysku nie wymaga `tmpfs_user_xattr` (punkt 3.3). Limit `sandbox_limit` nie ogranicza zapisów na dysku w trakcie działania programu; gdy po eksporcie katalog zapisów zawiera co najmniej tyle bajtów, ile wynosi limit, warstwa dostaje notatkę `sandbox_limit`. Warstwa, której katalog zapisów leży poza jej własnym katalogiem, zapisuje go w polu `store_path` rekordu, a usunięcie warstwy usuwa i jego; rekord, którego `store_path` nie jest ścieżką bezwzględną kończącą się na `sb<N>`, kończy się `E_SANDBOX_CORRUPT`.

<a id="58-mode-rootless_fuse"></a>

### 5.8 Tryb `rootless_fuse`

Host, którego jądro nie montuje systemu plików nakładek w przestrzeni nazw użytkownika, buduje warstwy programem `fuse-overlayfs` (`sandbox.mode = "fuse"` albo `auto`, gdy tryb `rootless` jest niemożliwy; punkt 3.3). Warstwa zapisuje tryb `rootless_fuse`. Pierwszy proces warstwy uruchamia `fuse-overlayfs -f -o lowerdir=…,upperdir=…,workdir=… <ścieżka>` dla każdej nakładki planu zamiast nakładki jądra i czeka do 10 s, aż w tym miejscu zostanie zamontowany system plików programu (FUSE, liczba magiczna `0x65735546`); program, który się zakończy, albo montowanie, które się nie pojawi, pomija montowanie z notatką `mount_unreachable:<ścieżka>` i ostatnim komunikatem programu, a w `/` zatrzymuje warstwę. Program wskazuje ścieżka wyszukiwania wywołania. Program działa z identyfikatorem warstwy, który w trybie `rootless` nie jest 0, więc przy `exec` straciłby `CAP_SYS_ADMIN`; pierwszy proces nadaje mu tę zdolność jako zdolność otoczenia (ambient), aby montował w przestrzeni nazw montowań warstwy, oraz zdolność `CAP_DAC_OVERRIDE`, aby zapisywał poniżej katalogów górnych pokazanych bez prawa zapisu. Jego komunikaty trafiają do `rt/fuse.log`.

Tryb `rootless` odwzorowuje jedno konto i jedną grupę, a `fuse-overlayfs` nadaje kopii katalogu lub pliku jej właściciela i grupę przed pierwszą zmianą w niej. Opcja `squash_to_gid=<grupa>` pokazuje każdy wpis z grupą konta i pozwala kopii zachować konto i grupę warstwy, więc program zmienia także katalog innej grupy. Opcja `noacl` sprawia, że jądro nie czyta listy kontroli dostępu z identyfikatorem spoza przestrzeni nazw użytkownika, którą odrzuca z `EINVAL`; w warstwie decydują bity uprawnień. Katalog, który odmawia swojej grupie tego, na co pozwala innym (`0705`), jest więc dla programu zamknięty. Kopia katalogu traci bit set-group-ID; eksport bierze ten bit z katalogu hosta. Zmiana, której host odmawia kontu, nie udaje się przy `sandbox.commit`. Tryb `identity` odwzorowuje każdy identyfikator i nie potrzebuje tej opcji.

Procesy `fuse-overlayfs` są potomkami pierwszego procesu warstwy i obsługują widok, dopóki działa inny proces warstwy; potem pierwszy proces kończy je sygnałem `SIGTERM`. Przy `sandbox.kill_on_exit = true` kończą się razem z każdym innym procesem, gdy kończy się program.

`fuse-overlayfs` oznacza ukryty wpis urządzeniem znakowym 0/0 tak jak jądro, gdy jądro na to pozwala, a w przeciwnym razie plikiem `.wh.<nazwa>`; katalog, który ukrywa katalog hosta, dostaje atrybut `user.fuseoverlayfs.opaque = y` albo plik `.wh..wh..opq`. Eksport odczytuje obie postaci: `.wh.<nazwa>` to wpis `delete` dla `<nazwa>`, a oznaczony katalog jest porównywany z katalogiem hosta nazwa po nazwie (punkt 5.2).

<a id="6-store-of-the-layers"></a>

## 6. Magazyn warstw

Warstwy są przechowywane w katalogu stanu konta, w `<state>/sandbox/`, z uprawnieniami `0700`; każdy plik magazynu ma uprawnienia `0600`.

| Ścieżka | Zawartość |
|---|---|
| `sequence`, `sequence.lock` | ostatni numer warstwy i blokada numeracji; numer nigdy nie jest nadawany dwukrotnie, także po usunięciu warstwy |
| `sb<N>/layer.json` | rekord warstwy w formacie `nurt-sandbox/1`, nie większy niż 4 MiB |
| `sb<N>/layer.lock` | blokada, którą trzyma proces uruchamiający albo eksportujący warstwę |
| `sb<N>/plan.json` | plan montowań (punkt 5) |
| `sb<N>/<pid>-<time>-spec.json` | opis uruchomienia dla pomocnika, uprawnienia `0600`; pomocnik usuwa go po odczytaniu |
| `sb<N>/rt/` | punkt montowania pamięciowego systemu plików działającej warstwy; na dysku pusty |
| `sb<N>/entries.jsonl`, `sb<N>/files/` | zmienione wpisy i kopie zapisanych plików (punkt 5.2) |
| `sb<N>/processes.jsonl`, `sb<N>/network.jsonl` | uruchomione programy i próby połączeń (punkt 5.4) |
| `sb<N>/commit.json` | zatwierdzone wpisy i zamiar ostatniego zatwierdzenia (punkt 7.1) |
| `sb<N>/previous/` | lista, kopie i zatwierdzone wpisy wcześniejszych uruchomień na czas kontynuacji (punkt 5.6) |
| `sb<N>/disk/` | zapisy działającej warstwy przy `sandbox.store = "disk"` i pustym `sandbox.store_dir` (punkt 5.7) |

Warstwa jest tworzona w `sb<N>.partial/` i przemianowywana po zapisaniu kompletnego rekordu; rekord jest zastępowany przez plik tymczasowy i zmianę nazwy. Program warstwy może sięgnąć do jej magazynu, dlatego każda odczytana z niego wartość jest sprawdzana: rekord, którego nie da się odczytać, który ma inny format albo wskazuje inną warstwę, kończy się błędem `E_SANDBOX_CORRUPT`.

| Stan | Znaczenie | Następne stany |
|---|---|---|
| `creating` | magazyn warstwy jest przygotowywany | `running`, `failed`, `discarded` |
| `running` | program działa w warstwie | `exporting`, `failed`, `lost`; kontynuowana warstwa także wcześniejszy stan |
| `exporting` | zmiany warstwy są eksportowane | `pending`, `discarded`, `failed`, `lost`; kontynuowana warstwa także wcześniejszy stan |
| `pending` | zmiany czekają na zatwierdzenie albo odrzucenie | `running`, `partial`, `committed`, `discarded` |
| `partial` | część zmian jest zatwierdzona | `running`, `pending`, `partial`, `committed`, `discarded` |
| `committed` | wszystkie zmiany są zatwierdzone | `pending`, `partial` po cofnięciu zatwierdzenia, `discarded` |
| `discarded` | warstwa została odrzucona | brak |
| `failed` | warstwy nie udało się uruchomić albo wyeksportować | `discarded` |
| `lost` | proces trzymający warstwę zakończył się w trakcie uruchomienia albo eksportu | `discarded` |

Warstwa w stanie `creating`, `running` albo `exporting`, której blokady nie trzyma żaden proces, jest zgłaszana jako `lost`, a gdy kontynuowało ją kolejne uruchomienie, ze stanem z `continued_from`.

Retencja usuwa warstwy, których nie trzyma żaden proces, w tej kolejności: warstwy `committed`, `discarded`, `failed` i `lost`, których ostatnie uruchomienie zakończyło się dawniej niż `sandbox.retention`; warstwy `pending` i `partial` utworzone dawniej niż `sandbox.pending_max_age`; następnie najstarsze zakończone warstwy, dopóki magazyn zawiera więcej warstw niż `sandbox.max_layers` albo więcej bajtów niż `sandbox.store_max_size`. Uszkodzona warstwa pozostaje do usunięcia poleceniem `sandbox.discard`, a warstwa, której nie da się usunąć, pozostaje do następnego wywołania i nie wstrzymuje usuwania innych. Retencja działa przed każdym `sandbox.list`. Przed usunięciem warstwy każdy jej katalog otrzymuje uprawnienia `u+rwx`, ponieważ katalog roboczy nakładki ma uprawnienia `0000`.

<a id="7-commands-of-the-layers"></a>

## 7. Polecenia warstw

| Polecenie | Wynik |
|---|---|
| `sandbox.list` | jeden rekord `sandbox` na warstwę sesji w kolejności numerów; `state` wybiera jeden stan, `all_sessions` dodaje warstwy pozostałych sesji, `limit` zostawia ostatnie warstwy; uszkodzona warstwa jest pomijana |
| `sandbox.show` | rekord `sandbox` jednej warstwy (`part: summary`), kroki jej planu montowań jako rekordy `map` z polami `layer`, `no`, `step` i polami kroku (`part: mounts`), uruchomione programy jako rekordy `sandbox_process` (`part: processes`), próby połączeń jako rekordy `sandbox_net` (`part: network`) albo wszystkie (`part: all`) |
| `sandbox.commit` | przenosi wybrane oczekujące wpisy warstwy do systemu jedną transakcją kosza (punkt 7.1); jeden rekord `effect` z celem `sandbox:sb<N>`, numerem wpisu dziennika w `op`, zastosowanymi zmianami w `changes` i licznikami `entries`, `already_applied`, `skipped` i `special` |
| `sandbox.discard` | usuwa jedną warstwę, także uszkodzoną, albo z `older_than` każdą warstwę konta, której nie trzyma żaden proces i której ostatnie uruchomienie zakończyło się dawniej; jeden rekord `effect` na warstwę z celem `sandbox:sb<N>` i licznikiem `bytes`; skutek jest nieodwracalny z powodem `purged`, a pliki systemu nie są zmieniane |

Rekord `sandbox` wymienia w polu `next` gotowe wiersze kolejnych kroków: `sandbox.changes sb<N> diff: true`, `sandbox.commit "sb<N>"`, `sandbox.show sb<N>` i `sandbox.discard "sb<N>"` dla warstwy `pending` albo `partial` oraz `sandbox.show sb<N> part: mounts` i `sandbox.discard "sb<N>"` dla warstwy `failed` albo `lost`. Polecenia zmieniające podają identyfikator w cudzysłowie, bo poprawka słowa na tekst w celu zmiany wymaga potwierdzenia.

<a id="7-1-commit"></a>

### 7.1 Zatwierdzanie

`sandbox.commit` przyjmuje warstwę `id`; bez niej bierze jedyną warstwę sesji w stanie `pending` albo `partial` (`E_NOT_FOUND` z `problem = "sandbox"`, gdy takiej nie ma, i `E_MISSING_PARAM` z kandydatami w `details.candidates` oraz jedną poprawką na warstwę, gdy jest ich kilka). Warstwa w innym stanie jest odrzucana: `E_IN_USE` w czasie działania programu albo eksportu, `E_NOT_FOUND` z `problem = "sandbox"` dla stanu `committed`, `discarded`, `failed` albo `lost`.

Wybór. Bez `paths` wybierane są wszystkie oczekujące wpisy. Tekst w `paths` albo `exclude` bez `*`, `?` i `[` wskazuje swoją ścieżkę i wszystkie ścieżki pod nią; z nimi jest wzorcem, a wzorzec bez początkowego `/` pasuje na dowolnej głębokości. Wpis wskazany przez `exclude` pozostaje oczekujący. Katalog tworzony przez warstwę, który jest przodkiem wybranego wpisu, jest zatwierdzany razem z nim i ma flagę `implied`. Plik specjalny nigdy nie jest zatwierdzany, a plik z bitem `04000` albo `02000` tylko z `allow_special: true`; oba pozostają oczekujące i wymienia je notatka `special_permission`. Katalog z tymi bitami jest zwykłym wpisem. Bez konta i grupy z trybu `identity` zmieniany plik zachowuje swoją grupę, a nowy plik pod katalogiem z bitem `02000` otrzymuje grupę tego katalogu, jeżeli konto może ją nadać.

Porównanie. Każdy wybrany wpis jest porównywany z obecnym stanem systemu. Ścieżka zmieniona od uruchomienia ma czas zmiany i-węzła (`ctime`) równy lub późniejszy niż początek pierwszego uruchomienia pomniejszony o 3 s; katalog zmieniany przez warstwę jest porównywany tylko rodzajem, ponieważ zatwierdzenie części warstwy zmienia jego wpisy.

| Wpis | System teraz | Wynik |
|---|---|---|
| każdy wpis | przodek ścieżki inny niż `below_link` jest dowiązaniem symbolicznym | `conflict:symlink_in_path` |
| `create`, `modify` pliku bez `content` | dowolna ścieżka | `conflict:content_not_kept` |
| wpis z `replaces` | ścieżka tego rodzaju, niezmieniona od uruchomienia na żadnej głębokości | zastosowany, ścieżka jest zastępowana w całości |
| wpis z `replaces` | ścieżka tego rodzaju, zmieniona od uruchomienia | `conflict:changed_in_system` |
| wpis z `replaces` | ten sam wpis | `already_applied` |
| wpis z `replaces` | inna ścieżka | `conflict:type_changed` |
| `create` | brak | zastosowany |
| `create` | ten sam rodzaj, tryb, treść i cel dowiązania | `already_applied`: bez operacji, wpis ma status końcowy |
| `create` | inny wpis | `conflict:exists` |
| `modify`, `attributes` | brak | `conflict:missing` |
| `modify`, `attributes` | inny rodzaj | `conflict:type_changed` |
| `modify`, `attributes` pliku albo dowiązania | zmieniony od uruchomienia | `conflict:changed_in_system` |
| `delete` | brak | `already_applied` |
| `delete` | ścieżka albo jeden z co najwyżej `sandbox.max_entries` wpisów pod nią zmienione od uruchomienia, albo więcej wpisów pod nią | `conflict:changed_in_system` |

`on_conflict: error` (wartość domyślna) kończy wywołanie błędem `E_STALE` z `problem = "sandbox_conflict"`, wszystkimi sprzecznymi ścieżkami w `details.paths` i ich przyczynami w `details.reasons`, `details.override` równym true, gdy `overwrite` rozstrzyga wszystkie, oraz poprawkami `… on_conflict: skip` i, gdy rozstrzyga je, `… on_conflict: overwrite`. `skip` pozostawia sprzeczne wpisy i wpisy pod nimi jako oczekujące i dodaje notatkę `sandbox_conflict`. `overwrite` stosuje `exists`, `type_changed` i `changed_in_system` i zachowuje poprzednią zawartość w koszu; `missing`, `symlink_in_path`, `content_not_kept` i zmiana atrybutów ścieżki innego rodzaju kończą wywołanie błędem `E_STALE`.

Operacje. Jedna operacja pliku na cel, w tej kolejności: tworzone katalogi i katalogi, w których konto otrzymuje prawo zapisu, od rodziców; tworzone pliki skopiowane z warstwy z trybem wpisu; zmienione pliki i dowiązania; tworzone dowiązania symboliczne; usunięcia, po jednym na usuwane drzewo; pozostałe zmiany trybu, od najgłębszych. Tworzony katalog, którego tryb ograniczyła maska umask procesu albo system, otrzymuje tryb wpisu po pozostałych operacjach. Zmieniony plik o innym trybie, dowiązanie i wpis innego rodzaju są zastępowane w całości. Transakcja sprawdza wpis leżący pod zastępowanym dopiero po zastąpieniu, więc jego ścieżka nie prowadzi już przez zastąpione dowiązanie. Katalog konta, którego tryb nie pozwala zmieniać wpisów (`0555`), jest otwierany na czas każdej zmiany pod nim i odzyskuje swój tryb; tak samo działają `undo`, wycofanie i odzyskiwanie po awarii. Plan pokazuje każdy cel z różnicą; `preview: true` kończy się na nim. Wpis z `uid` i `gid` (tryb `identity`) nadaje tworzonemu lub zmienianemu plikowi, tworzonemu katalogowi i zmianie atrybutów to konto i grupę, gdy zatwierdza administrator; inne konto zatwierdza plik jako własny.

Zapis. Transakcja jest jednym wpisem dziennika rodzaju `sandbox.commit`, który cofa `undo`. Zatwierdzenie zapisuje `sb<N>/commit.json`: wpisy, które system już miał, oraz intencję z numerem wpisu dziennika i przeniesionymi wpisami. Każde późniejsze `sandbox.commit`, `sandbox.list`, `sandbox.show` i `sandbox.changes` uzgadnia intencję z dziennikiem: wpis w stanie `available`, `partial` albo `expired` czyni wpisy zatwierdzonymi z tym numerem (`committed_op` warstwy), wpis `undone`, uszkodzony albo nieobecny już w dzienniku usuwa intencję i pozostawia je oczekujące, a wpis w toku zachowuje intencję. Zatwierdzenie i uruchomienie w warstwie najpierw odzyskują wpis dziennika, który zakończony proces pozostawił w toku; dopóki intencja pozostaje, kończą się błędem `E_IN_USE`. Gdy wpis dziennika zatwierdzonych wpisów zostanie cofnięty później, znowu są oczekujące. Warstwa ma stan `committed`, gdy każdy wpis jest zatwierdzony albo już zastosowany, a w przeciwnym razie `partial`; kolejne zatwierdzenie bierze pozostałe wpisy jako nowy wpis dziennika.

<a id="72-layers-of-an-elevated-call"></a>

### 7.2 Warstwy wywołania podwyższonego

Wywołanie dotyczące warstwy, której rekord ma `elevated: true`, działa z prawami administratora przez backend wskazany w `backend` rekordu i żaden inny: `sandbox.show`, `sandbox.changes`, `sandbox.commit` i `sandbox.discard` z `id` takiej warstwy, `sandbox.commit` bez `id`, gdy jedyną czekającą warstwą sesji jest taka warstwa, oraz `run … sandbox: "sb<N>"`. Raport ma `elevated: true`, backend i `elevation_reason: "elevated_layer"`. Przy `privilege.allowed = false` wywołanie kończy się błędem `E_PRIVILEGE`; backend, którego `privilege.backends` nie dopuszcza, jest wskazany w `details.backend`.

<a id="8-errors"></a>

## 8. Błędy

| Kod | Kiedy |
|---|---|
| `E_UNSUPPORTED` | host nie może utworzyć warstwy; `details.reason` zawiera przyczynę z punktu 3.4, a `fix` sposób jej usunięcia; etapem jest `bind` dla przyczyny znanej z wywołania i `plan` dla przyczyny wynikającej z jądra; przyczyna `mode` także wtedy, gdy uruchomienie kontynuuje warstwę zbudowaną w innym trybie lub z innymi prawami |
| `E_OS_ONLY` | polecenie grupy `sandbox` w systemie innym niż Linux |
| `E_SANDBOX_CORRUPT` | magazyn warstwy jest uszkodzony lub został podmieniony: manifest nie daje się odczytać, brakuje wpisu albo zmienił się właściciel magazynu; warstwa pozostaje do wglądu i nic nie zostaje zatwierdzone |
| `E_NOT_FOUND` | warstwa wskazana w wywołaniu nie istnieje, żadna warstwa sesji nie czeka na `sandbox.commit`, warstwa zatwierdzana lub kontynuowana ma stan `committed`, `discarded`, `failed` lub `lost` albo kontynuowana warstwa należy do innej sesji; `problem = "sandbox"` |
| `E_IN_USE` | warstwa wskazana w wywołaniu jest uruchomiona albo trwa jej eksport, albo zatwierdzenie kontynuowanej warstwy czeka na swój wpis dziennika |
| `E_STALE` | `sandbox.commit` znalazło wpisy sprzeczne ze stanem systemu, których `on_conflict` nie rozstrzyga; `problem = "sandbox_conflict"`, `details.paths`, `details.reasons`, `details.override` (punkt 7.1) |
| `E_INVALID_VALUE` | identyfikator warstwy nie jest literami `sb` z numerem bez zera wiodącego |
| `E_CONFIG` | silnik nie ma katalogu stanu, więc nie ma magazynu warstw |
| `E_MISSING_PARAM` | `sandbox.discard` nie podaje ani warstwy, ani `older_than`; `sandbox.commit` nie podaje warstwy, a na zatwierdzenie czeka kilka warstw sesji |
| `E_PARAM_CONFLICT` | `sandbox.discard` podaje zarówno warstwę, jak i `older_than`; `run … sandbox: "sb<N>"` podaje `sandbox_identity` inne niż tożsamość warstwy |
| `E_PRIVILEGE` | wywołanie dotyczące warstwy wywołania podwyższonego przy `privilege.allowed = false` albo gdy jej backend nie jest dopuszczony (punkt 7.2) |

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
