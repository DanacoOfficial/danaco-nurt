---
name: remote
description: Uruchamianie programów na innych hostach przez ssh lub WinRM, bez zdalnego PowerShell: rekordy jako wyniki.
commands: [remote.run, remote.exec]
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/guides/remote.md -->
<!-- Responsibility:   Documents remote.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# remote

<a id="boundaries"></a>

## Granice

Grupa `remote` ma dwa polecenia. `remote.run` uruchamia program języka na innym hoście i zwraca jego rekordy; drugi host potrzebuje serwera SSH albo, w systemie Windows, usługi WinRM, a gdy nie ma `nurt`, otrzymuje tymczasowy silnik na czas wywołania. `remote.exec` uruchamia wiersz poleceń hosta i zwraca jego wyjście oraz kod zakończenia; nie potrzebuje tam silnika. Żadne z nich nie wymaga PowerShell po żadnej ze stron.

<a id="transports"></a>

## Transporty

| `via` | Co działa | Uwierzytelnienie | Czego wymaga host |
|---|---|---|---|
| `ssh` | program `ssh` systemu lokalnego | klucz: agent albo `identity`; `BatchMode` zabrania pytania | serwera SSH; dla `remote.run` programu `nurt` w ścieżce logowania albo tymczasowego silnika, który wywołanie przesyła (`engine`) do systemu Linux, macOS lub Windows |
| `winrm` | WS-Management przez HTTPS na port 5986 albo, z `tls: false`, przez HTTP na port 5985 z szyfrowanymi komunikatami | `user` i `password` z NTLM (`auth: ntlm`) albo Basic (`auth: basic`, tylko HTTPS), albo bilet Kerberos zalogowanego użytkownika (`auth: kerberos`) | usługi WinRM; dla HTTPS nasłuchiwacza z certyfikatem; Basic wymaga `AllowBasic`; Kerberos wymaga hosta domeny, nazwanego tak, jak nazywa go domena; dla `remote.run` programu `nurt` w ścieżce albo tymczasowego silnika, który wywołanie przesyła (`engine`) w komunikatach po 192 KiB |

<a id="keys-encryption-and-passwords"></a>

## Klucze, szyfrowanie i hasła

Klucz nieznanego hosta ssh jest odrzucany. Pierwsze połączenie może go przyjąć z `accept_new_host: true`; potem klucz jest w `known_hosts` i jest sprawdzany. WinRM weryfikuje certyfikat usługi względem głównych certyfikatów systemu, chyba że `verify_tls` ma wartość false. Przez HTTP każdy komunikat WinRM jest szyfrowany kluczami NTLM albo Kerberos, czego usługa domyślnie wymaga; Basic nie ma takich kluczy i bez TLS jest odrzucany. Kerberos korzysta z biletu logowania w systemie Windows, a w systemach Linux i macOS z biletu polecenia `kinit`, potwierdza także tożsamość hosta i nie przekazuje biletu dalej. W systemie Linux wymaga biblioteki `libgssapi_krb5.so.2` (pakiet `libgssapi-krb5-2` albo `krb5-libs`); statyczna kompilacja musl nie może jej otworzyć i loguje się programem `curl`, wyłącznie przez HTTPS. Dla NTLM i Basic hasło pochodzi z `password` albo z `NURT_REMOTE_PASSWORD`, użytkownik z `user` albo z `NURT_REMOTE_USER`; oba są maskowane w koszu i raporcie.

<a id="how-remote-run-works"></a>

## Jak działa `remote.run`

Polecenie uruchamia `nurt serve` na hoście (przez ssh albo jako polecenie WinRM) i zapisuje na jego standardowe wejście trzy komunikaty JSON-RPC: `initialize`, `run` i `shutdown`. Program jest ciągiem znaków w komunikacie, więc cytowanie zdalnej powłoki go nie dotyka. Odpowiedzią jest raport zdalnego silnika, a rekordy raportu są rekordami wywołania. Zmiana nie ma rekordów: wywołanie zwraca jeden rekord z `host`, `status`, `kind`, `changes` i `op`, numerem wpisu zdalnego kosza.

To, co zmienia zdalny program, zapisuje zdalny silnik, a lokalny kosz wie tylko, że wywołanie nastąpiło: wywołanie jest nazwane nieodwracalnym. Aby cofnąć, wyślij cofnięcie na tamten host: `remote.run "web01" "undo"`. Z `dry: true` zdalny silnik robi podgląd programu i niczego nie zmienia.

<a id="where-the-temporary-engine-comes-from"></a>

## Skąd pochodzi tymczasowy silnik

| Źródło | Kiedy | Sprawdzenie |
|---|---|---|
| `engine_file` | wywołanie wskazuje program albo archiwum wydania | nagłówek programu; dla archiwum program `nurt` albo `nurt.exe` w jego wnętrzu |
| uruchomiony `nurt` | statyczna kompilacja dla systemu Linux (musl) albo kompilacja dla systemu macOS lub Windows o celu hosta | brak: programem jest uruchomiony program |
| `remote.engine_dir` | lokalny katalog z archiwami wydania i `checksums.txt` | suma SHA-256 względem `checksums.txt`; podpis `checksums.txt.asc` kluczem wydania, gdy plik tam leży, a `gpg` jest zainstalowany, w przeciwnym razie `signature=unverified` w raporcie |
| `engine_download: true` | wywołanie albo klucz `remote.engine_download` zezwala na pobranie | `curl` pobiera archiwum, `checksums.txt` i `checksums.txt.asc` spod `NURT_RELEASES_URL`; `gpg` sprawdza podpis kluczem wydania, a następnie sumę SHA-256; tryb bez sprawdzenia nie istnieje |

<a id="from-powershell-and-ssh-to-nurt"></a>

## Od PowerShell i ssh do Nurt

| Nawyk | Nurt |
|---|---|
| `ssh web01 uname -r` | `remote.exec "web01" "uname -r"` |
| `Invoke-Command -ComputerName win01 -ScriptBlock { hostname }` | `remote.exec "win01" "hostname" via: winrm user: "admin"` |
| `Invoke-Command -ComputerName win01.corp.example -ScriptBlock { hostname }` z kontem logowania | `remote.exec "win01.corp.example" "hostname" via: winrm auth: kerberos tls: false` |
| `Invoke-Command -ComputerName win01 -ScriptBlock { Get-Service }` | `remote.run "win01" "services" via: winrm user: "admin"` |
| `Invoke-Command -ComputerName win01 -ScriptBlock { Get-VM }` | `remote.run "win01" "vm.list" via: winrm user: "admin"` |
| `Copy-Item -ToSession` narzędzia, a potem `Invoke-Command` | `remote.run "win01" "disks" via: winrm user: "admin" engine: upload engine_download: true` |
| `Enter-PSSession -ComputerName win01` | jedno `remote.run` na każdy krok |
| `Invoke-Command -ComputerName a,b,c -ScriptBlock { ... }` | jedno `remote.run` na każdy host |
| `winrs -r:win01 ipconfig` | `remote.exec "win01" "ipconfig" via: winrm user: "admin"` |

<a id="limits"></a>

## Ograniczenia

- Program wywołania działa we własnej sesji na zdalnym hoście; zmienne nie przechodzą między wywołaniami. Program z kilkoma krokami to jedno wywołanie.
- Odpowiedź jest odczytywana, gdy zdalny program się kończy. Wywołanie prosi o co najwyżej tyle rekordów, ile może pomieścić etap (`max_records` z konfiguracji, najwyżej 5000); aby uzyskać więcej, zawęź program po stronie zdalnej.
- Host osiąga się przez nazwę lub adres; host pośredni ustawia się w konfiguracji ssh (`ProxyJump`), którą czyta `ssh`.
- Pliki przesyła się poleceniem `remote.exec` z narzędziami hosta albo poleceniem `copy` przez udział.

<a id="checking-on-a-host"></a>

## Sprawdzenie na hoście

Testy jednostkowe działają w każdym systemie: komunikaty `nurt serve`, wiersz poleceń `ssh`, komunikaty SOAP i kroki WinRM ze scenariuszowym połączeniem, przesłanie tymczasowego silnika przez scenariuszową usługę WinRM hosta Windows (porcje, potok, suma, sprzątanie i przerwane przesyłanie), pobranie wydania podpisanego kluczem testowym przez `curl` i `gpg` (podpis prawidłowy, uszkodzony i obcy, zmienione archiwum), komunikaty NTLM i odczyt HTTP. Fazy tymczasowego silnika są w testach wykonywane naprawdę: w systemie Linux przez lokalny `sh`, w systemie Windows przez lokalny `cmd.exe /c`, tak jak uruchamia je powłoka logowania serwera OpenSSH dla Windows, wraz ze skryptami PowerShell sondy, przesłania, pamięci podręcznej i sprzątania. Scenariusz `tools/windows/remote-check.nurt` uruchamia oba polecenia na hoście z systemem Windows przez ssh i przez WinRM oraz na hoście z systemem Linux przez ssh, a tymczasowy silnik na hostach z systemami Windows, Linux i macOS; nazwy hostów i archiwów wydania wpisuje się w scenariusz, a poświadczenia pochodzą ze zmiennych środowiska.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
