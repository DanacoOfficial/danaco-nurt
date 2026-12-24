---
command: directory.member
group: directory
summary: Dodaje członków do grupy albo ich usuwa.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/directory.member.md -->
<!-- Responsibility:   Documents directory.member.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# directory.member

<a id="synopsis"></a>

## Składnia

```text
directory.member <group> <members> [name: value]...
```

<a id="description"></a>

## Opis

`directory.member` dodaje użytkowników, grupy lub komputery do grupy katalogu LDAP albo je z niej usuwa. Polecenie zastępuje `Add-ADGroupMember` i `Remove-ADGroupMember`; członków grupy wylistowuje `directory.find members_of:`, które zastępuje `Get-ADGroupMember`.

Grupę i każdego członka wskazuje nazwa, nazwa wyróżniona, GUID lub SID. Nazwa niepasująca do żadnego obiektu lub pasująca do kilku kończy polecenie, zanim cokolwiek zostanie zmienione, tak samo jak obiekt, który nie może być członkiem (członkiem musi być użytkownik, grupa, komputer, kontakt lub zewnętrzny podmiot zabezpieczeń). Bieżący skład jest odczytywany w zakresach, w jakich zwraca go Active Directory, więc grupa dowolnej wielkości jest porównywana w całości; serwer o innym schemacie, na przykład OpenLDAP, zwraca go od razu w całości, a pusty pierwszy członek klasy `groupOfNames` nie jest liczony. Członek, który już jest w grupie (albo już nie jest, dla `action: remove`), jest pomijany; gdy nikt nie pozostaje, raport podaje `unchanged`, więc to samo wywołanie można uruchomić dwa razy.

Każdy członek, który się zmienia, jest zmianą celu `directory:<grupa>/member:<członek>` z `absent` na `present` albo odwrotnie. `undo` stosuje akcję przeciwną do członków, którzy się zmienili, i do żadnych innych. Grupa podstawowa konta (zwykle Domain Users) nie jest zapisana w atrybucie `member`, więc nie można jej zmienić tym poleceniem.

Połączenie opisują `server`, `tls`, `auth`, `bind_user`, `bind_password`, `verify_tls` i `context`, jak dla `directory.find`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `group` | `text` | wymagany | Nazwa, nazwa wyróżniona, GUID lub SID grupy. |
| `members` | `list<text>` | wymagany | Użytkownicy, grupy lub komputery według nazwy, nazwy wyróżnionej, GUID lub SID. |
| `action` | `enum(add\|remove)` | `add` | Dodaje członków do grupy albo usuwa ich z niej. |
| `server` | `text` | brak | Serwer katalogu jako nazwa hosta, host:port lub adres URL LDAP; NURT_DIRECTORY_SERVER albo, w systemie Windows, domena użytkownika, gdy pominięte. |
| `tls` | `enum(ldaps\|starttls\|none)` | `ldaps` | Zabezpieczenie transportu: TLS od pierwszego bajtu, przejście przez StartTLS albo brak; hasło jest wysyłane tylko przez TLS. |
| `auth` | `enum(auto\|simple\|kerberos\|ntlm)` | `auto` | Uwierzytelnienie; auto używa Kerberos bez hasła i prostego wiązania z hasłem. |
| `bind_user` | `text` | brak | Nazwa wiążąca dla uwierzytelnienia prostego i NTLM, nazwa wyróżniona lub user@domain; NURT_DIRECTORY_USER, gdy pominięte. |
| `bind_password` | `text` | brak | Hasło wiązania; maskowane w koszu i raporcie; NURT_DIRECTORY_PASSWORD, gdy pominięte. |
| `verify_tls` | `bool` | `true` | Weryfikuje certyfikat TLS serwera. |
| `context` | `text` | brak | Kontekst nazw (nazwa bazowa domeny), w którym szukane są nazwy; domyślny kontekst nazw serwera, gdy pominięte. |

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
| Warunki odwracalności | `undo` stosuje akcję przeciwną do członków, którzy się zmienili; członkowie, którzy już byli w żądanym stanie, są pomijani. |

<a id="examples"></a>

## Przykłady

Dodanie dwóch użytkowników do grupy.

```nurt example
directory.member "ops" members: ["alice", "bob"]
```

Usunięcie użytkownika z grupy.

```nurt example
directory.member "ops" members: ["alice"] action: remove
```

Dodanie grupy do innej grupy według nazw wyróżnionych.

```nurt example
directory.member "CN=all-staff,OU=Groups,DC=corp,DC=example" members: ["CN=ops,OU=Groups,DC=corp,DC=example"]
```

Podgląd zmiany członkostwa.

```nurt example
directory.member "ops" members: ["carol"] preview: true
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Brakuje `group` lub `members` albo nie wskazano serwera. | Podaj parametr. |
| `E_INVALID_VALUE` | Lista członków jest pusta, nazwa pasuje do więcej niż jednego obiektu albo obiekt nie może być członkiem. | Wskaż co najmniej jednego członka; użyj nazwy wyróżnionej. |
| `E_NOT_FOUND` | Grupa lub członek nie istnieje. | Sprawdź nazwy za pomocą `directory.find`. |
| `E_PERMISSION` | Konto wiążące nie może zmienić grupy. | Zaloguj się kontem z odpowiednim prawem. |
| `E_STAGE_FAILED` | Serwer odmówił zmiany; komunikat zawiera jego wynik. | Przeczytaj tekst serwera. |
| `E_NETWORK` | Serwer jest nieosiągalny albo uzgadnianie TLS się nie powiodło. | Sprawdź `server`, port i certyfikat. |

<a id="related"></a>

## Powiązane

`directory.find` z `members_of` wylistowuje członków, `directory.create` tworzy grupę, a `directory.modify` zmienia pozostałe atrybuty grupy.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
