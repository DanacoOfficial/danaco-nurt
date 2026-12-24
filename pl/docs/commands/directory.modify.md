---
command: directory.modify
group: directory
summary: Zmienia atrybuty, nazwę lub kontener obiektu katalogu.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/directory.modify.md -->
<!-- Responsibility:   Documents directory.modify.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# directory.modify

<a id="synopsis"></a>

## Składnia

```text
directory.modify <name> [name: value]...
```

<a id="description"></a>

## Opis

`directory.modify` zmienia obiekt katalogu LDAP. Polecenie zastępuje `Set-ADUser`, `Set-ADGroup`, `Set-ADComputer`, `Set-ADObject`, `Rename-ADObject` i `Move-ADObject`. Obiekt wskazuje `name`: nazwa, nazwa wyróżniona, GUID lub SID; nazwa pasująca do więcej niż jednego obiektu kończy polecenie listą ich nazw wyróżnionych.

`set` zastępuje wartości atrybutów, `add` dodaje wartości, których nie ma, a `remove` usuwa wartości; wartością jest tekst, liczba całkowita, wartość logiczna lub lista z nich, a `null` w `set` usuwa atrybut. Liczby całkowite i wartości logiczne są zapisywane tak, jak zapisuje je katalog (`TRUE` i `FALSE`). `rename` nadaje obiektowi nową nazwę względną, a `move` przenosi go do innego kontenera; oba działania następują po zmianach atrybutów. Atrybuty `objectClass`, `objectGUID`, `objectSid`, `unicodePwd`, `userPassword`, `distinguishedName`, `memberOf` i `member` nie są tu zapisywane: do haseł służy `directory.password`, a do członkostwa w grupach `directory.member`.

Polecenie odczytuje wartości każdego atrybutu, który zmienia. Gdy obiekt ma już żądane wartości, raport podaje `unchanged` i nic nie jest zapisywane. W przeciwnym razie plan zapisuje wartości przed zmianą i po niej dla każdego atrybutu oraz starą i nową nazwę wyróżnioną jako stan celu `directory:<nazwa wyróżniona>`; `undo` ustawia zapisane wartości ponownie, usuwa atrybut, który nie istniał, i przywraca obiektowi starą nazwę i kontener.

Połączenie opisują `server`, `tls`, `auth`, `bind_user`, `bind_password`, `verify_tls` i `context`, jak dla `directory.find`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text` | wymagany | Nazwa, nazwa wyróżniona, GUID lub SID obiektu. |
| `kind` | `enum(any\|user\|group\|computer\|unit)` | `any` | Rodzaj obiektu. |
| `set` | `map<any>` | brak | Atrybuty, których wartości są zastępowane: tekst, liczba całkowita, wartość logiczna lub lista z nich; null usuwa atrybut. |
| `add` | `map<any>` | brak | Wartości dodawane do atrybutów, o ile ich tam nie ma. |
| `remove` | `map<any>` | brak | Wartości usuwane z atrybutów. |
| `rename` | `text` | brak | Nowa nazwa obiektu (jego nazwa względna). |
| `move` | `text` | brak | Nazwa wyróżniona kontenera, do którego obiekt jest przenoszony. |
| `server` | `text` | brak | Serwer katalogu jako nazwa hosta, host:port lub adres URL LDAP; NURT_DIRECTORY_SERVER albo, w systemie Windows, domena użytkownika, gdy pominięte. |
| `tls` | `enum(ldaps\|starttls\|none)` | `ldaps` | Zabezpieczenie transportu: TLS od pierwszego bajtu, przejście przez StartTLS albo brak; hasło jest wysyłane tylko przez TLS. |
| `auth` | `enum(auto\|simple\|kerberos\|ntlm)` | `auto` | Uwierzytelnienie; auto używa Kerberos bez hasła i prostego wiązania z hasłem. |
| `bind_user` | `text` | brak | Nazwa wiążąca dla uwierzytelnienia prostego i NTLM, nazwa wyróżniona lub user@domain; NURT_DIRECTORY_USER, gdy pominięte. |
| `bind_password` | `text` | brak | Hasło wiązania; maskowane w koszu i raporcie; NURT_DIRECTORY_PASSWORD, gdy pominięte. |
| `verify_tls` | `bool` | `true` | Weryfikuje certyfikat TLS serwera. |
| `context` | `text` | brak | Kontekst nazw (nazwa bazowa domeny), w którym szukany jest obiekt; domyślny kontekst nazw serwera, gdy pominięte. |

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
| Warunki odwracalności | `undo` przywraca zapisane wartości atrybutów oraz poprzednią nazwę i kontener. |

<a id="examples"></a>

## Przykłady

Zmiana stanowiska i numeru telefonu użytkownika.

```nurt example
directory.modify "alice" kind: user set: {"title": "Lead Engineer", "telephoneNumber": "+48 22 555 0100"}
```

Usunięcie przełożonego użytkownika.

```nurt example
directory.modify "alice" kind: user set: {"manager": null}
```

Dodanie i usunięcie wartości atrybutu wielowartościowego.

```nurt example
directory.modify "alice" kind: user add: {"otherTelephone": ["+48 22 555 0101"]} remove: {"otherTelephone": ["+48 22 555 0199"]}
```

Zmiana nazwy grupy i przeniesienie jej do innego kontenera.

```nurt example
directory.modify "CN=ops,CN=Users,DC=corp,DC=example" rename: "operations" move: "OU=Groups,DC=corp,DC=example"
```

Ustawienie hasła konta usługi jako nigdy niewygasającego.

```nurt example
directory.modify "svc-backup" kind: user set: {"userAccountControl": 66048}
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Nie podano żadnego z `set`, `add`, `remove`, `rename` i `move` albo nie wskazano serwera. | Wskaż, co zmienić. |
| `E_INVALID_VALUE` | Nazwa atrybutu jest nieprawidłowa lub nie jest zapisywana przez to polecenie, wartość zawiera znak sterujący, `name` pasuje do więcej niż jednego obiektu albo nowy kontener nie jest nazwą wyróżnioną. | Popraw nazwę; użyj nazwy wyróżnionej obiektu. |
| `E_TYPE` | Wartość w `set`, `add` lub `remove` nie jest tekstem, liczbą całkowitą, wartością logiczną ani listą z nich. | Zapisz wartość jako tekst. |
| `E_NOT_FOUND` | Obiekt lub nowy kontener nie istnieje. | Sprawdź nazwy za pomocą `directory.find`. |
| `E_EXISTS` | Nowa nazwa jest zajęta w kontenerze albo atrybut ma już wartość. | Wybierz inną nazwę. |
| `E_PERMISSION` | Konto wiążące nie może zmienić atrybutu. | Zaloguj się kontem z odpowiednim prawem. |
| `E_STAGE_FAILED` | Serwer odmówił operacji; komunikat zawiera jego wynik. | Przeczytaj tekst serwera. |

<a id="related"></a>

## Powiązane

`directory.find` odczytuje atrybuty, `directory.member` zmienia członków grupy, `directory.password` resetuje hasło, a `directory.account` włącza lub wyłącza konto.

<a id="notes"></a>

## Uwagi

Zmiany kilku atrybutów jednego obiektu są jedną operacją serwera, stosowaną w całości albo wcale. Zmiana nazwy lub kontenera jest drugą operacją po niej; gdy zawiedzie, zmiany atrybutów pozostają zastosowane, a błąd to podaje.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
