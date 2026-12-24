---
command: directory.account
group: directory
summary: Włącza, wyłącza lub odblokowuje konto użytkownika albo komputera.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/directory.account.md -->
<!-- Responsibility:   Documents directory.account.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# directory.account

<a id="synopsis"></a>

## Składnia

```text
directory.account <name> <action> [name: value]...
```

<a id="description"></a>

## Opis

`directory.account` włącza lub wyłącza konto katalogu LDAP albo zdejmuje jego blokadę. Polecenie zastępuje `Enable-ADAccount`, `Disable-ADAccount` i `Unlock-ADAccount`.

`enable` i `disable` zmieniają bit 2 atrybutu `userAccountControl` i pozostawiają każdą inną flagę bez zmian. Konto, które ma już żądany stan, jest pomijane: raport podaje `unchanged` i nic nie jest zapisywane. Zmiana jest zmianą celu `directory:<nazwa wyróżniona>/account` z `enabled` na `disabled` albo odwrotnie, a `undo` stosuje akcję przeciwną.

`unlock` ustawia `lockoutTime` na zero. Konto, które nie jest zablokowane, jest pomijane. Zdjęcie blokady jest nieodwracalne, ponieważ blokadę ustawia katalog po nieudanych logowaniach i nie można jej przywrócić; katalog poleceń oznacza akcję `unlock` odpowiednio.

Konto wskazuje `name`: nazwa, nazwa wyróżniona, GUID lub SID; konto musi mieć atrybut `userAccountControl`, jak użytkownicy i komputery. Połączenie opisują `server`, `tls`, `auth`, `bind_user`, `bind_password`, `verify_tls` i `context`, jak dla `directory.find`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text` | wymagany | Nazwa, nazwa wyróżniona, GUID lub SID konta. |
| `action` | `enum(enable\|disable\|unlock)` | wymagany | Zezwala kontu na logowanie, zabrania go albo zdejmuje blokadę. |
| `kind` | `enum(user\|computer\|any)` | `user` | Rodzaj konta. |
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
| Odwracalność | `reversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | `undo` stosuje przeciwieństwo enable i disable; zdjęcia blokady nie można cofnąć. |

| Akcja | Skutek | Odwracalność | Uwaga |
|---|---|---|---|
| `unlock` | `external` | `irreversible` | Dotyczy przypadku, gdy action to unlock. |

<a id="examples"></a>

## Przykłady

Wyłączenie konta użytkownika, który odszedł.

```nurt example
directory.account "alice" action: disable
```

Ponowne włączenie konta.

```nurt example
directory.account "alice" action: enable
```

Zdjęcie blokady konta użytkownika.

```nurt example
directory.account "bob" action: unlock
```

Wyłączenie konta komputera.

```nurt example
directory.account "SRV01" action: disable kind: computer
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Brakuje `name` lub `action` albo nie wskazano serwera. | Podaj parametr. |
| `E_INVALID_VALUE` | `name` pasuje do więcej niż jednego obiektu albo obiekt nie ma `userAccountControl`. | Użyj nazwy wyróżnionej; wskaż konto. |
| `E_NOT_FOUND` | Konto nie istnieje. | Sprawdź nazwę za pomocą `directory.find`. |
| `E_PERMISSION` | Konto wiążące nie może zmienić konta. | Zaloguj się kontem z odpowiednim prawem. |
| `E_NETWORK` | Serwer jest nieosiągalny albo uzgadnianie TLS się nie powiodło. | Sprawdź `server`, port i certyfikat. |

<a id="related"></a>

## Powiązane

`directory.find` ze `state` wylistowuje konta wyłączone, zablokowane i nieaktywne, `directory.password` resetuje hasło, a `directory.modify` zmienia pozostałe atrybuty konta.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
