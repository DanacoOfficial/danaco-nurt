---
command: remote.exec
group: remote
summary: Uruchamia wiersz poleceń na innym hoście i zwraca jego wyjście oraz kod zakończenia.
since: 0.1.6
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/remote.exec.md -->
<!-- Responsibility:   Documents remote.exec.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# remote.exec

<a id="synopsis"></a>

## Składnia

```text
remote.exec <host> <command> [name: value]...
```

<a id="description"></a>

## Opis

`remote.exec` uruchamia wiersz poleceń na innym hoście i zwraca jeden rekord z polami `host`, `stdout`, `stderr` i `exit_code`. Polecenie zastępuje `ssh host command`, `Invoke-Command -ScriptBlock` i `winrs` i działa na hoście, na którym nie zainstalowano silnika Nurt.

Wiersz poleceń trafia do powłoki zdalnego logowania, gdy transportem jest ssh, i do `cmd.exe /c`, gdy jest nim WinRM. Obowiązuje cytowanie tej powłoki; `remote.run` go unika, ponieważ wysyła program jako dane. Transport, poświadczenia i limity są takie same jak w `remote.run`: `via`, `user`, `password`, `domain`, `auth`, `port`, `identity`, `tls`, `verify_tls`, `accept_new_host` i `wait`.

Nurt nie wie, co polecenie zmienia na zdalnym hoście, więc wywołanie jest przed uruchomieniem nazwane nieodwracalnym, a `undo` go nie obejmuje. Polecenie, które kończy się kodem innym niż 0, nie jest błędem wywołania: rekord niesie kod, a decyduje program.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `host` | `text` | wymagany | Nazwa lub adres hosta. |
| `command` | `text` | wymagany | Wiersz poleceń dla powłoki zdalnego hosta. |
| `via` | `enum(ssh\|winrm)` | `ssh` | Transport: program ssh systemu albo WinRM. |
| `user` | `text` | brak | Konto na hoście; NURT_REMOTE_USER, gdy pominięte; dla ssh konto logowania, gdy pominięto oba. |
| `password` | `text` | brak | Hasło dla WinRM; maskowane w koszu i raporcie; NURT_REMOTE_PASSWORD, gdy pominięte. ssh nie pyta o hasło: użyj klucza. |
| `domain` | `text` | brak | Domena konta dla WinRM; pusta dla konta lokalnego. |
| `auth` | `enum(ntlm\|kerberos\|basic)` | `ntlm` | Uwierzytelnienie WinRM: NTLM, bilet Kerberos zalogowanego użytkownika bez nazwy i hasła albo Basic, gdy usługa na to pozwala. |
| `port` | `int` | brak | Port; gdy pominięty: 22 dla ssh, 5986 dla WinRM i 5985 dla WinRM z tls: false. |
| `identity` | `text` | brak | Plik klucza prywatnego dla ssh; klucze agenta i użytkownika, gdy pominięty. |
| `tls` | `bool` | `true` | Łączy z WinRM przez HTTPS; false używa HTTP z komunikatami szyfrowanymi kluczami NTLM albo Kerberos i jest odrzucane dla Basic. |
| `verify_tls` | `bool` | `true` | Weryfikuje certyfikat usługi WinRM. |
| `accept_new_host` | `bool` | `false` | Przy pierwszym połączeniu wpisuje klucz nieznanego hosta ssh do known_hosts. |
| `wait` | `duration` | `2m` | Czas oczekiwania na polecenie. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `any` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `external` |
| Odwracalność | `irreversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Nieodwracalne: Nurt nie wie, co polecenie zmienia na zdalnym hoście. |
| External use | `system_program`: `ssh`; Przez ssh wiersz polecenia wykonuje powłoka zdalnego logowania, a przez WinRM cmd.exe. |

<a id="examples"></a>

## Przykłady

Odczyt jądra serwera.

```nurt example
remote.exec "web01" "uname -r" user: "deploy"
```

Uruchomienie polecenia na hoście z systemem Windows przez WinRM.

```nurt example
remote.exec "win01" "ipconfig /all" via: winrm user: "admin" domain: "CORP"
```

Uruchomienie polecenia na hoście domeny z biletem Kerberos zalogowanego użytkownika.

```nurt example
remote.exec "win01.corp.example" "ipconfig /all" via: winrm auth: kerberos tls: false
```

Pobranie wyjścia polecenia jako tekstu.

```nurt example
remote.exec "web01" "hostname" |> select stdout
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Brakuje `host` lub `command` albo WinRM z NTLM lub Basic nie ma użytkownika lub hasła. | Podaj parametr lub ustaw zmienną. |
| `E_INVALID_VALUE` | Host, użytkownik, port lub transport jest nieprawidłowy, podano konto razem z `auth: kerberos` albo `auth: basic` razem z `tls: false`. | Odczytaj komunikat. |
| `E_EXTERNAL_MISSING` | `ssh` nie jest zainstalowany. | Zainstaluj klienta OpenSSH albo użyj `via: winrm`. |
| `E_PERMISSION` | Host odrzucił logowanie albo Kerberos nie ma biletu dla hosta. | Użyj klucza (`identity`), sprawdź `user`, `password` i `domain` albo pobierz bilet poleceniem `kinit` i nazwij host tak, jak nazywa go domena. |
| `E_NETWORK` | Host jest nieosiągalny, klucz hosta jest nieznany albo uzgadnianie TLS się nie powiodło. | Sprawdź host i port; zobacz `accept_new_host` i `verify_tls`. |
| `E_TIMEOUT` | Polecenie nie zakończyło się w czasie `wait`. | Zwiększ `wait`. |

<a id="related"></a>

## Powiązane

`remote.run` uruchamia na hoście program języka i zwraca rekordy.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
