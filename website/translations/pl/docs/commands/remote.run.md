---
command: remote.run
group: remote
summary: Uruchamia program języka na innym hoście i zwraca jego rekordy.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/remote.run.md -->
<!-- Responsibility:   Documents remote.run.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# remote.run

## Składnia {#synopsis}

```text
remote.run <host> <program> [name: value]...
```

## Opis {#description}

`remote.run` uruchamia program języka na innym hoście i zwraca rekordy jego wyniku, tak że potok odczytuje odpowiedź innego komputera tak samo jak lokalną. Polecenie zastępuje `Invoke-Command` i `Enter-PSSession` dla programów Nurt i nie wymaga PowerShell po żadnej ze stron.

Zdalny host uruchamia `nurt serve`, serwer JSON-RPC silnika. Program trafia do niego jako ciąg znaków komunikatu JSON, więc nie dotyka go cytowanie powłoki, a odpowiedź jest odczytywana ze standardowego wyjścia serwera. `via: ssh` (domyślnie) uruchamia program `ssh` systemu z `BatchMode`: nie zadaje pytań, więc loguje klucz z agenta albo z `identity`, a klucz nieznanego hosta jest odrzucany, chyba że `accept_new_host` ma wartość true. `via: winrm` wysyła komunikaty WS-Management przez HTTPS na port 5986 hosta z systemem Windows i loguje się przez `user` i `password` za pomocą NTLM (`auth: ntlm`) albo Basic (`auth: basic`); komunikaty nigdy nie są wysyłane przez zwykłe HTTP.

Wynikiem są rekordy zdalnego raportu. Program, który nie daje rekordów, na przykład zmiana, daje jeden rekord z hostem, statusem, rodzajem operacji, liczbą zmian i numerem wpisu zdalnego kosza.

To, co program zmienia, zapisuje w koszu zdalny silnik. Wywołanie jest więc przed uruchomieniem nazwane nieodwracalnym, a `undo` po stronie lokalnej go nie obejmuje: zmianę cofa się na tamtym hoście przez `remote.run "host" "undo"`. Z `dry: true` zdalny silnik uruchamia program jako podgląd, niczego nie zmienia, a wywołanie nie jest oznaczane.

Hasło jest czytane z `password` albo z `NURT_REMOTE_PASSWORD` i jest maskowane w koszu i raporcie; użytkownik jest czytany z `user` albo z `NURT_REMOTE_USER`.

## Parametry {#parameters}

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `host` | `text` | wymagany | Nazwa lub adres hosta. |
| `program` | `text` | wymagany | Program języka, który zdalny silnik uruchamia, jako tekst. |
| `dry` | `bool` | `false` | Zdalny silnik wykonuje podgląd programu zamiast jego uruchomienia. |
| `via` | `enum(ssh\|winrm)` | `ssh` | Transport: program ssh systemu albo WinRM przez HTTPS. |
| `user` | `text` | brak | Konto na hoście; NURT_REMOTE_USER, gdy pominięte; dla ssh konto logowania, gdy pominięto oba. |
| `password` | `text` | brak | Hasło dla WinRM; maskowane w koszu i raporcie; NURT_REMOTE_PASSWORD, gdy pominięte. ssh nie pyta o hasło: użyj klucza. |
| `domain` | `text` | brak | Domena konta dla WinRM; pusta dla konta lokalnego. |
| `auth` | `enum(ntlm\|basic)` | `ntlm` | Uwierzytelnienie WinRM: NTLM albo Basic, gdy usługa na to pozwala. |
| `port` | `int` | brak | Port; 22 dla ssh i 5986 dla WinRM, gdy pominięty. |
| `identity` | `text` | brak | Plik klucza prywatnego dla ssh; klucze agenta i użytkownika, gdy pominięty. |
| `verify_tls` | `bool` | `true` | Weryfikuje certyfikat usługi WinRM. |
| `accept_new_host` | `bool` | `false` | Przy pierwszym połączeniu wpisuje klucz nieznanego hosta ssh do known_hosts. |
| `nurt` | `text` | `"nurt"` | Program silnika na zdalnym hoście. |
| `wait` | `duration` | `2m` | Czas oczekiwania na zdalny program. |

## Wejście i wyjście {#input-and-output}

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `any` |

## Skutek {#effect}

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `external` |
| Odwracalność | `irreversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Zdalny silnik zapisuje własne zmiany w koszu: cofnij je na tamtym hoście przez remote.run i undo. Z dry zdalny silnik tylko robi podgląd programu i niczego nie zmienia. |
| External use | `system_program`: `ssh`; Przez ssh program uruchamia `nurt serve` na zdalnym hoście; WinRM przez HTTPS nie wymaga programu. |

## Przykłady {#examples}

Odczyt dysków serwera z systemem Linux.

```nurt example
remote.run "web01" "disks" user: "deploy"
```

Podgląd zmiany na serwerze przed jej wykonaniem.

```nurt example
remote.run "web01" "sysctl.set \"vm.swappiness\" \"10\"" dry: true
```

Odczyt usług hosta z systemem Windows przez WinRM.

```nurt example
remote.run "win01" "services" via: winrm user: "admin" domain: "CORP"
```

Cofnięcie ostatniej zmiany na hoście.

```nurt example
remote.run "web01" "undo"
```

## Błędy {#errors}

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Brakuje `host` lub `program` albo WinRM nie ma użytkownika lub hasła. | Podaj parametr lub ustaw zmienną. |
| `E_INVALID_VALUE` | Host, użytkownik, port lub transport jest nieprawidłowy. | Odczytaj komunikat. |
| `E_EXTERNAL_MISSING` | `ssh` nie jest zainstalowany. | Zainstaluj klienta OpenSSH albo użyj `via: winrm`. |
| `E_PERMISSION` | Host odrzucił logowanie. | Użyj klucza (`identity`) albo sprawdź `user`, `password` i `domain`. |
| `E_NETWORK` | Host jest nieosiągalny, klucz hosta jest nieznany albo uzgadnianie TLS się nie powiodło. | Sprawdź host i port; zobacz `accept_new_host` i `verify_tls`. |
| `E_TIMEOUT` | Zdalny program nie zakończył się w czasie `wait`. | Zwiększ `wait`. |
| `E_EXTERNAL_FAILED` | Zdalnego silnika brak, odrzucił rozmowę albo program tam się nie powiódł; komunikat podaje zdalny kod błędu. | Zainstaluj `nurt` na hoście albo popraw program. |

## Powiązane {#related}

`remote.exec` uruchamia wiersz poleceń hosta i działa tam, gdzie nie zainstalowano silnika; polecenia grup `hyperv` i `iis` uruchamia się na hoście z systemem Windows przez `remote.run`, na przykład `remote.run "win01" "vm.list" via: winrm user: "admin"`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
