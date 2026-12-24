---
command: sandbox.check
group: sandbox
summary: Sprawdza, czy host może uruchamiać programy w warstwie z kopiowaniem przy zapisie, i podaje tryb, stan każdego sprawdzenia oraz przyczyny, które uniemożliwiają utworzenie warstwy, wraz ze sposobem ich usunięcia.
since: 0.1.14
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/sandbox.check.md -->
<!-- Responsibility:   Documents sandbox.check.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->


# sandbox.check

<a id="synopsis"></a>

## Składnia

```text
sandbox.check
```

<a id="description"></a>

## Opis

`sandbox.check` odczytuje, co host udostępnia warstwom z kopiowaniem przy zapisie polecenia `run`, i zwraca jeden rekord rodzaju `map`. Odczytuje przełączniki jądra w `/proc/sys`, systemy plików w `/proc/filesystems`, tożsamość konta oraz programy `fuse-overlayfs`, `fusermount3` i `fusermount` w ścieżce wyszukiwania; niczego nie montuje i nie uruchamia żadnego procesu.

| Pole | Znaczenie |
|---|---|
| `os` | system operacyjny |
| `kernel` | wydanie jądra; nieobecne w systemie innym niż Linux |
| `enabled` | wartość `sandbox.enabled` |
| `available` | `true`, gdy można utworzyć warstwę: warstwy są włączone, istnieje możliwy tryb i żadna przyczyna tego nie uniemożliwia |
| `mode` | tryb, którego użyłaby warstwa: `rootless`, `identity` albo `fuse`; `null`, gdy żaden tryb nie jest możliwy |
| `userns` | przestrzenie użytkowników konta bez uprawnień: `ok`, `disabled` albo `restricted` |
| `overlay` | system plików overlay w jądrze: `ok` albo `missing` |
| `overlay_in_userns` | system plików overlay w przestrzeni użytkowników, od jądra 5.11: `ok` albo `kernel_too_old` |
| `tmpfs_user_xattr` | atrybuty `user.*` w systemie plików w pamięci, od jądra 6.6: `ok` albo `kernel_too_old` |
| `seccomp_notify` | powiadomienia o wywołaniach systemowych dla nadzorcy: `ok` albo `missing`; bez nich warstwa działa bez rejestru programów i połączeń |
| `fuse_overlayfs` | program `fuse-overlayfs`: `ok` albo `missing` |
| `fusermount` | ścieżka programu `fusermount3` albo `fusermount`, jeżeli jest zainstalowany |
| `reasons` | kody przyczyn uniemożliwiających utworzenie warstwy, w kolejności sprawdzeń |
| `messages` | czego brakuje hostowi, jeden tekst na przyczynę |
| `fix` | sposób usunięcia każdej przyczyny, jeden tekst na przyczynę |

W systemie innym niż Linux każde sprawdzenie ma wartość `not_applicable`, a jedyną przyczyną jest `os`. W takim systemie wiązanie odrzuca polecenie błędem `E_OS_ONLY`, zanim zostanie ono wykonane.

Tryb wynika z `sandbox.mode`. Przy `auto` administrator używa trybu `identity`; w pozostałych przypadkach używany jest `rootless`, jeżeli nic go nie uniemożliwia, a w przeciwnym razie `fuse`, jeżeli zainstalowano `fuse-overlayfs`. Kody pola `reasons` są wartościami `details.reason`, z którymi `run` z parametrem `sandbox` kończy się błędem `E_UNSUPPORTED`:

| Przyczyna | Znaczenie | Sposób usunięcia |
|---|---|---|
| `os` | system nie jest Linuksem | uruchom program w systemie Linux lub w maszynie wirtualnej z Linuksem |
| `disabled` | `sandbox.enabled` ma wartość `false`, domyślną do czasu ukończenia warstw | ustaw `sandbox.enabled = true` w konfiguracji użytkownika |
| `nested` | wywołanie działa wewnątrz warstwy (ustawiona zmienna `NURT_SANDBOX`) | uruchom program w warstwie, która zawiera to wywołanie |
| `userns_disabled` | `kernel.unprivileged_userns_clone` ma wartość 0 albo `user.max_user_namespaces` ma wartość 0 | ustaw oba przełączniki albo uruchom jako administrator |
| `apparmor_userns_restricted` | `kernel.apparmor_restrict_unprivileged_userns` ma wartość 1, domyślną w Ubuntu 24.04 i nowszych | ustaw przełącznik na 0 albo uruchom jako administrator |
| `overlay_missing` | jądro nie ma systemu plików overlay | załaduj moduł poleceniem `modprobe overlay` |
| `overlay_in_userns` | jądro jest starsze niż 5.11 | zaktualizuj jądro, zainstaluj `fuse-overlayfs` albo uruchom jako administrator |
| `tmpfs_xattr` | jądro jest starsze niż 6.6, a zapisy są przechowywane w pamięci (`sandbox.store = "memory"`) | zaktualizuj jądro albo ustaw `sandbox.store = "disk"` |
| `identity_needs_administrator` | `sandbox.mode = "identity"` bez uprawnień administratora | uruchom z `privilege: elevated` albo ustaw `sandbox.mode = "auto"` |
| `no_fuse` | `sandbox.mode = "fuse"` bez programu `fuse-overlayfs` | zainstaluj pakiet `fuse-overlayfs` |

<a id="parameters"></a>

## Parametry

`sandbox.check` nie ma parametrów.

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `map` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |
| Systemy operacyjne | `linux` |

<a id="examples"></a>

## Przykłady

Sprawdzenie, czy host może uruchamiać programy w warstwie:

```nurt example
sandbox.check
```

Wykaz przyczyn uniemożliwiających utworzenie warstwy i sposobów ich usunięcia:

```nurt example
sandbox.check |> select reasons fix
```

Stan funkcji jądra wymaganych przez tryb `rootless`:

```nurt example
sandbox.check |> select mode userns overlay_in_userns tmpfs_user_xattr
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowe rozwiązanie |
|---|---|---|
| `E_OS_ONLY` | System nie jest Linuksem. | Uruchom polecenie na hoście z Linuksem przez `remote.run`. |

Przełącznik, którego nie można odczytać, nie jest błędem: sonda traktuje brak przełącznika jądra jako zezwolenie, a brak pliku jako brak funkcji.

<a id="related"></a>

## Powiązane

`run`, `remote.run`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
