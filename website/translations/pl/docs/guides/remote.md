---
name: remote
description: Uruchamianie programów na innych hostach przez ssh lub WinRM, bez zdalnego PowerShell: rekordy jako wyniki.
commands: [remote.run, remote.exec]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/guides/remote.md -->
<!-- Responsibility:   Documents remote.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# remote

## Granice {#boundaries}

Grupa `remote` ma dwa polecenia. `remote.run` uruchamia program języka na innym hoście i zwraca jego rekordy; drugi host potrzebuje silnika `nurt` oraz serwera SSH albo, w systemie Windows, usługi WinRM z nasłuchiwaczem HTTPS. `remote.exec` uruchamia wiersz poleceń hosta i zwraca jego wyjście oraz kod zakończenia; nie potrzebuje tam silnika. Żadne z nich nie wymaga PowerShell po żadnej ze stron.

## Transporty {#transports}

| `via` | Co działa | Uwierzytelnienie | Czego wymaga host |
|---|---|---|---|
| `ssh` | program `ssh` systemu lokalnego | klucz: agent albo `identity`; `BatchMode` zabrania pytania | serwera SSH; dla `remote.run` programu `nurt` w ścieżce logowania |
| `winrm` | WS-Management przez HTTPS na port 5986 | `user` i `password` z NTLM (`auth: ntlm`) albo Basic (`auth: basic`) | usługi WinRM z nasłuchiwaczem HTTPS i certyfikatem; Basic wymaga `AllowBasic` |

Klucz nieznanego hosta ssh jest odrzucany. Pierwsze połączenie może go przyjąć z `accept_new_host: true`; potem klucz jest w `known_hosts` i jest sprawdzany. WinRM weryfikuje certyfikat usługi względem głównych certyfikatów systemu, chyba że `verify_tls` ma wartość false. Komunikaty WinRM nigdy nie idą przez zwykłe HTTP, ponieważ szyfrowanie komunikatów, którego HTTP wymaga, nie jest zaimplementowane; jednokrotne logowanie Kerberos także nie jest zaimplementowane, więc podaje się konto i hasło. Hasło pochodzi z `password` albo z `NURT_REMOTE_PASSWORD`, użytkownik z `user` albo z `NURT_REMOTE_USER`; oba są maskowane w koszu i raporcie.

## Jak działa `remote.run` {#how-remote-run-works}

Polecenie uruchamia `nurt serve` na hoście (przez ssh albo jako polecenie WinRM) i zapisuje na jego standardowe wejście trzy komunikaty JSON-RPC: `initialize`, `run` i `shutdown`. Program jest ciągiem znaków w komunikacie, więc cytowanie zdalnej powłoki go nie dotyka. Odpowiedzią jest raport zdalnego silnika, a rekordy raportu są rekordami wywołania. Zmiana nie ma rekordów: wywołanie zwraca jeden rekord z `host`, `status`, `kind`, `changes` i `op`, numerem wpisu zdalnego kosza.

To, co zmienia zdalny program, zapisuje zdalny silnik, a lokalny kosz wie tylko, że wywołanie nastąpiło: wywołanie jest nazwane nieodwracalnym. Aby cofnąć, wyślij cofnięcie na tamten host: `remote.run "web01" "undo"`. Z `dry: true` zdalny silnik robi podgląd programu i niczego nie zmienia.

## Od PowerShell i ssh do Nurt {#from-powershell-and-ssh-to-nurt}

| Nawyk | Nurt |
|---|---|
| `ssh web01 uname -r` | `remote.exec "web01" "uname -r"` |
| `Invoke-Command -ComputerName win01 -ScriptBlock { hostname }` | `remote.exec "win01" "hostname" via: winrm user: "admin"` |
| `Invoke-Command -ComputerName win01 -ScriptBlock { Get-Service }` | `remote.run "win01" "services" via: winrm user: "admin"` |
| `Invoke-Command -ComputerName win01 -ScriptBlock { Get-VM }` | `remote.run "win01" "vm.list" via: winrm user: "admin"` |
| `Enter-PSSession -ComputerName win01` | jedno `remote.run` na każdy krok |
| `Invoke-Command -ComputerName a,b,c -ScriptBlock { ... }` | jedno `remote.run` na każdy host |
| `winrs -r:win01 ipconfig` | `remote.exec "win01" "ipconfig" via: winrm user: "admin"` |

## Ograniczenia {#limits}

- Program wywołania działa we własnej sesji na zdalnym hoście; zmienne nie przechodzą między wywołaniami. Program z kilkoma krokami to jedno wywołanie.
- Odpowiedź jest odczytywana, gdy zdalny program się kończy. Wywołanie prosi o co najwyżej tyle rekordów, ile może pomieścić etap (`max_records` z konfiguracji, najwyżej 5000); aby uzyskać więcej, zawęź program po stronie zdalnej.
- Host osiąga się przez nazwę lub adres; host pośredni ustawia się w konfiguracji ssh (`ProxyJump`), którą czyta `ssh`.
- Kerberos, szyfrowanie komunikatów przez HTTP i przesyłanie plików nie wchodzą w skład tego wydania; przesyłanie zastępuje `remote.exec` z narzędziami hosta albo `copy` przez udział.

## Sprawdzenie na hoście {#checking-on-a-host}

Testy jednostkowe działają w każdym systemie: komunikaty `nurt serve`, wiersz poleceń `ssh`, komunikaty SOAP i kroki WinRM ze scenariuszowym połączeniem, komunikaty NTLM i odczyt HTTP. Scenariusz `tools/windows/remote-check.nurt` uruchamia oba polecenia na hoście z systemem Windows przez ssh i przez WinRM oraz na hoście z systemem Linux przez ssh; nazwy i poświadczenia bierze ze zmiennych środowiska.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
