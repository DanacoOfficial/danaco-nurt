---
command: directory.find
group: directory
summary: Wyszukuje użytkowników, grupy, komputery i jednostki organizacyjne w Active Directory lub w innym katalogu LDAP.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/directory.find.md -->
<!-- Responsibility:   Documents directory.find.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# directory.find

<a id="synopsis"></a>

## Składnia

```text
directory.find [<name>] [name: value]...
```

<a id="description"></a>

## Opis

`directory.find` odczytuje obiekty z katalogu LDAP i zwraca jeden rekord `cim_object` dla każdego: pole `class` zawiera najbardziej szczegółową klasę obiektu (`user`, `group`, `computer`, `organizationalUnit`), `path` zawiera nazwę wyróżnioną, a `properties` atrybuty. Polecenie zastępuje `Get-ADUser`, `Get-ADGroup`, `Get-ADComputer`, `Get-ADOrganizationalUnit`, `Get-ADObject`, `Get-ADGroupMember` i `Search-ADAccount` oraz działa jednakowo w systemach Linux, macOS i Windows.

`name` wybiera obiekty. Zwykła nazwa pasuje do `sAMAccountName`, `userPrincipalName` i `cn` (dla komputerów także do nazwy hosta DNS i nazwy konta z końcowym `$`); `*` jest wzorcem zastępczym. Nazwa wyróżniona odczytuje ten jeden obiekt, a GUID (`{...}` lub bez nawiasów) i SID (`S-1-5-...`) wybierają według identyfikatora. `kind` ogranicza wynik do jednego rodzaju obiektów. `filter` dodaje warunek w składni filtru LDAP według RFC 4515; nieprawidłowy filtr jest odrzucany przed połączeniem, a wartości budowane z `name` są zabezpieczane, więc nazwa nie może zmienić filtru.

`members_of` wybiera członków grupy podanej nazwą, nazwą wyróżnioną, GUID lub SID; z `recursive: true` uwzględnia członków grup zagnieżdżonych. `state` wybiera konta: `disabled`, `locked`, `password_expired`, `expired` i `inactive` (brak logowania przez `inactive_days`, domyślnie 90). `search_scope` ogranicza przeszukiwaną część drzewa poniżej kontekstu.

`properties` wymienia atrybuty do zwrócenia. Gdy pominięte, zwracany jest zestaw odpowiedni do rodzaju; `["*"]` zwraca każdy atrybut, który konto może odczytać. Wartości są konwertowane na wartości języka:

| Atrybut | Wartość |
|---|---|
| `pwdLastSet`, `lastLogon`, `lastLogonTimestamp`, `accountExpires`, `lockoutTime`, `badPasswordTime` | `instant` w UTC; właściwość jest pomijana, gdy katalog zawiera zero lub wartość maksymalną, które oznaczają „nigdy” |
| `whenCreated`, `whenChanged` | `instant` w UTC |
| `userAccountControl`, `groupType`, `primaryGroupID`, `badPwdCount`, `logonCount` i inne liczniki oraz flagi | `int` |
| `objectGUID`, `objectSid` | `text` w zwykłej postaci zapisu |
| pozostałe atrybuty binarne | `bytes` |
| `member`, `memberOf`, `objectClass` i atrybuty o wielu wartościach | `list` |
| `TRUE`, `FALSE` | `bool` |

Dla konta z `userAccountControl` rekord ma także właściwość `enabled`. Wyszukiwanie jest stronicowane, więc wynik większy niż limit serwera dociera w całości; pozostała część potoku może ograniczyć liczbę rekordów, na przykład za pomocą `first`, a wyszukiwanie kończy się wtedy po tej liczbie.

Połączenie opisują `server`, `tls`, `auth`, `bind_user`, `bind_password`, `verify_tls` i `context`; te same parametry mają wszystkie polecenia grupy. Parametr pominięty w wywołaniu pochodzi ze środowiska: `NURT_DIRECTORY_SERVER` (w systemie Windows domena użytkownika, `USERDNSDOMAIN`, gdy zmienna nie jest ustawiona), `NURT_DIRECTORY_USER` i `NURT_DIRECTORY_PASSWORD`. Domyślnym transportem jest LDAPS ze zweryfikowanym certyfikatem. Z `auth: auto` polecenie loguje się przez Kerberos, gdy wywołanie nie ma hasła (Windows oraz kompilacje z funkcją `gssapi`), a w przeciwnym razie prostym wiązaniem przez TLS; `auth: ntlm` wymaga kompilacji z funkcją `ntlm`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text` | brak | Nazwa, wzorzec z symbolami zastępczymi, nazwa wyróżniona, GUID lub SID obiektów; wszystkie obiekty danego rodzaju, gdy pominięte. |
| `kind` | `enum(any\|user\|group\|computer\|unit)` | `any` | Rodzaj obiektów. |
| `filter` | `text` | brak | Dalszy warunek jako filtr LDAP w postaci z RFC 4515, na przykład (mail=*@corp.example). |
| `state` | `enum(disabled\|locked\|password_expired\|expired\|inactive)` | brak | Tylko konta w tym stanie: wyłączone, zablokowane, z wygasłym hasłem, wygasłe albo bez logowania przez inactive_days. |
| `inactive_days` | `int` | `90` | Liczba dni bez logowania, po której konto jest nieaktywne. |
| `search_scope` | `enum(subtree\|onelevel\|base)` | `subtree` | Część drzewa poniżej kontekstu, która jest przeszukiwana. |
| `properties` | `list<text>` | brak | Atrybuty do zwrócenia; zestaw odpowiedni do rodzaju, gdy pominięte, wszystkie atrybuty dla ["*"]. |
| `members_of` | `text` | brak | Tylko członkowie tej grupy, podanej nazwą, nazwą wyróżnioną, GUID lub SID. |
| `recursive` | `bool` | `false` | Z members_of uwzględnia członków grup zagnieżdżonych. |
| `server` | `text` | brak | Serwer katalogu jako nazwa hosta, host:port lub adres URL LDAP; NURT_DIRECTORY_SERVER albo, w systemie Windows, domena użytkownika, gdy pominięte. |
| `tls` | `enum(ldaps\|starttls\|none)` | `ldaps` | Zabezpieczenie transportu: TLS od pierwszego bajtu, przejście przez StartTLS albo brak; hasło jest wysyłane tylko przez TLS. |
| `auth` | `enum(auto\|simple\|kerberos\|ntlm)` | `auto` | Uwierzytelnienie; auto używa Kerberos bez hasła i prostego wiązania z hasłem. |
| `bind_user` | `text` | brak | Nazwa wiążąca dla uwierzytelnienia prostego i NTLM, nazwa wyróżniona lub user@domain; NURT_DIRECTORY_USER, gdy pominięte. |
| `bind_password` | `text` | brak | Hasło wiązania; maskowane w koszu i raporcie; NURT_DIRECTORY_PASSWORD, gdy pominięte. |
| `verify_tls` | `bool` | `true` | Weryfikuje certyfikat TLS serwera. |
| `context` | `text` | brak | Kontekst nazw (nazwa bazowa domeny), od którego zaczyna się wyszukiwanie; domyślny kontekst nazw serwera, gdy pominięte. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `cim_object` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |

<a id="examples"></a>

## Przykłady

Znalezienie użytkownika według nazwy konta.

```nurt example
directory.find "alice" kind: user
```

Wylistowanie użytkowników, których nazwy zaczynają się od `al`, z wybranymi atrybutami.

```nurt example
directory.find "al*" kind: user properties: ["sAMAccountName", "mail", "title"]
```

Wylistowanie wyłączonych kont jednostki organizacyjnej.

```nurt example
directory.find kind: user state: disabled context: "OU=Staff,DC=corp,DC=example"
```

Policzenie członków grupy wraz z grupami zagnieżdżonymi.

```nurt example
directory.find members_of: "ops" recursive: true |> count
```

Znalezienie użytkowników, którzy nie logowali się od 180 dni.

```nurt example
directory.find kind: user state: inactive inactive_days: 180 |> first 20
```

Odczyt z filtrem, przez jawnie podany serwer i proste wiązanie.

```nurt example
directory.find kind: computer filter: "(operatingSystem=Windows Server*)" server: "dc1.corp.example" auth: simple bind_user: "svc-read@corp.example"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Żaden serwer nie jest wskazany przez `server` ani środowisko albo uwierzytelnienie wymaga `bind_user` i `bind_password`. | Podaj `server` lub ustaw NURT_DIRECTORY_SERVER; podaj dane logowania. |
| `E_INVALID_VALUE` | `filter` nie jest prawidłowym filtrem LDAP, `state` nie dotyczy rodzaju, nazwa jest nieprawidłowa albo zażądano prostego wiązania bez TLS. | Popraw filtr; użyj `tls: ldaps` lub `tls: starttls`. |
| `E_UNSUPPORTED` | Program zbudowano bez Kerberos lub NTLM. | Użyj `auth: simple` przez TLS albo kompilacji z funkcją `gssapi` lub `ntlm`. |
| `E_NOT_FOUND` | Kontekst, grupa z `members_of` lub baza nie istnieje. | Sprawdź nazwy. |
| `E_PERMISSION` | Serwer odrzucił dane logowania albo konto nie może odczytać obiektów. | Sprawdź `bind_user` i `bind_password`. |
| `E_NETWORK` | Serwer jest nieosiągalny albo uzgadnianie TLS się nie powiodło. | Sprawdź `server`, port i certyfikat; `verify_tls: false` służy tylko do prób. |
| `E_LIMIT` | Wyszukiwanie zwraca więcej obiektów, niż może pomieścić etap. | Zawęź je za pomocą `filter`, `context` lub `name`. |

<a id="related"></a>

## Powiązane

`directory.create`, `directory.modify`, `directory.remove`, `directory.member`, `directory.password`, `directory.account`, `accounts`, `windows.cim`.

<a id="notes"></a>

## Uwagi

`directory.find` obsługuje przede wszystkim Active Directory: filtry rodzajów używają `objectCategory`, a `state` używa `userAccountControl`, `lockoutTime`, `pwdLastSet`, `accountExpires` i `lastLogonTimestamp`. Na innym serwerze LDAP polecenia działają z atrybutami, które serwer posiada; `filter` i `properties` sięgają do każdego z nich. `lastLogonTimestamp` jest replikowany z opóźnieniem do czternastu dni, więc `inactive` jest miarą zgrubną.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
