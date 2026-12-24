---
command: directory.password
group: directory
summary: Resetuje hasło konta użytkownika lub komputera.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/directory.password.md -->
<!-- Responsibility:   Documents directory.password.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# directory.password

<a id="synopsis"></a>

## Składnia

```text
directory.password <name> <value> [name: value]...
```

<a id="description"></a>

## Opis

`directory.password` ustawia nowe hasło konta katalogu LDAP, tak jak `Set-ADAccountPassword -Reset`. Hasło jest zapisywane w atrybucie `unicodePwd`, który serwer katalogu przyjmuje tylko przez połączenie szyfrowane, więc polecenie odmawia `tls: none` przed połączeniem.

Reset jest nieodwracalny, a podgląd mówi o tym: poprzednie hasło nie jest przechowywane w katalogu i nie można go przywrócić. Nowe hasło jest sekretem `value`: jest maskowane w koszu i raporcie, nie występuje w wyjściu diagnostycznym planu i nie jest zachowywane dla `undo`. Hasło, które odrzuca polityka domeny (długość, złożoność, historia, minimalny wiek), odrzuca serwer, a polecenie zwraca jego komunikat.

`must_change: true` wymusza zmianę hasła przy następnym logowaniu (`pwdLastSet` jest ustawiane na zero w tej samej operacji). `unlock: true` jednocześnie zdejmuje blokadę konta. Konto wskazuje `name`: nazwa, nazwa wyróżniona, GUID lub SID; musi to być użytkownik albo komputer.

Połączenie opisują `server`, `tls`, `auth`, `bind_user`, `bind_password`, `verify_tls` i `context`, jak dla `directory.find`. `bind_password` jest hasłem konta, które się loguje, i jest innym sekretem niż `value`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text` | wymagany | Nazwa, nazwa wyróżniona, GUID lub SID konta. |
| `value` | `text` | wymagany | Nowe hasło; maskowane w koszu i raporcie. |
| `kind` | `enum(user\|computer\|any)` | `user` | Rodzaj konta. |
| `must_change` | `bool` | `false` | Użytkownik musi zmienić hasło przy następnym logowaniu. |
| `unlock` | `bool` | `false` | Jednocześnie zdejmuje blokadę konta. |
| `server` | `text` | brak | Serwer katalogu jako nazwa hosta, host:port lub adres URL LDAP; NURT_DIRECTORY_SERVER albo, w systemie Windows, domena użytkownika, gdy pominięte. |
| `tls` | `enum(ldaps\|starttls\|none)` | `ldaps` | Zabezpieczenie transportu: TLS od pierwszego bajtu, przejście przez StartTLS albo brak; hasło jest wysyłane tylko przez TLS. |
| `auth` | `enum(auto\|simple\|kerberos\|ntlm)` | `auto` | Uwierzytelnienie; auto używa Kerberos bez hasła i prostego wiązania z hasłem. |
| `bind_user` | `text` | brak | Nazwa wiążąca dla uwierzytelnienia prostego i NTLM, nazwa wyróżniona lub user@domain; NURT_DIRECTORY_USER, gdy pominięte. |
| `bind_password` | `text` | brak | Hasło wiązania; maskowane w koszu i raporcie; NURT_DIRECTORY_PASSWORD, gdy pominięte. |
| `verify_tls` | `bool` | `true` | Weryfikuje certyfikat TLS serwera. |
| `context` | `text` | brak | Kontekst nazw (nazwa bazowa domeny), w którym szukane jest konto; domyślny kontekst nazw serwera, gdy pominięte. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `effect` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `external` |
| Odwracalność | `irreversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Nieodwracalne: poprzednie hasło nie jest przechowywane w katalogu. Hasło jest wysyłane tylko przez TLS i maskowane w koszu i raporcie. |

<a id="examples"></a>

## Przykłady

Reset hasła użytkownika.

```nurt example
directory.password "alice" "Correct-Horse-9"
```

Reset z wymuszeniem zmiany przy następnym logowaniu i zdjęciem blokady.

```nurt example
directory.password "alice" "Temp-Passw0rd-1" must_change: true unlock: true
```

Reset hasła konta komputera.

```nurt example
directory.password "SRV01" "Machine-Secret-7" kind: computer
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Brakuje `name` lub `value` albo nie wskazano serwera. | Podaj parametr. |
| `E_INVALID_VALUE` | Połączenie nie jest szyfrowane, hasło jest puste, za długie lub zawiera znak NUL, `name` pasuje do więcej niż jednego obiektu albo obiekt nie jest kontem. | Użyj `tls: ldaps` lub `tls: starttls`; użyj nazwy wyróżnionej. |
| `E_NOT_FOUND` | Konto nie istnieje. | Sprawdź nazwę za pomocą `directory.find`. |
| `E_PERMISSION` | Konto wiążące nie może zresetować hasła. | Zaloguj się kontem z odpowiednim prawem. |
| `E_STAGE_FAILED` | Serwer nie chce wykonać operacji, zwykle dlatego, że hasło nie spełnia polityki domeny; komunikat zawiera jego wynik. | Wybierz hasło spełniające politykę. |
| `E_NETWORK` | Serwer jest nieosiągalny albo uzgadnianie TLS się nie powiodło. | Sprawdź `server`, port i certyfikat. |

<a id="related"></a>

## Powiązane

`directory.create` tworzy konto, `directory.account` je włącza, wyłącza i odblokowuje, a `accounts.password` ustawia hasło konta lokalnego.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
