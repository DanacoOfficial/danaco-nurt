---
command: directory.create
group: directory
summary: Tworzy użytkownika, grupę, komputer lub jednostkę organizacyjną w katalogu.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/directory.create.md -->
<!-- Responsibility:   Documents directory.create.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# directory.create

<a id="synopsis"></a>

## Składnia

```text
directory.create <kind> <name> [name: value]...
```

<a id="description"></a>

## Opis

`directory.create` dodaje obiekt do katalogu LDAP. Polecenie zastępuje `New-ADUser`, `New-ADGroup`, `New-ADComputer` i `New-ADOrganizationalUnit`. Wywołanie jest zmianą celu `directory:<nazwa wyróżniona>` z nieobecnego na obecny; `undo` usuwa obiekt ponownie.

Nazwa wyróżniona jest nazwą obiektu w kontenerze: `CN=<name>` dla użytkowników, grup i komputerów oraz `OU=<name>` dla jednostek, z zabezpieczeniem każdego znaku specjalnego nazwy, więc `Smith, John` pozostaje jedną nazwą. Bez `container` użytkownik lub grupa trafia do `CN=Users`, komputer do `CN=Computers`, a jednostka do samego kontekstu. Kontener musi istnieć, a ani nazwa wyróżniona, ani nazwa konta nie mogą być zajęte; oba warunki są sprawdzane, zanim cokolwiek zostanie zapisane.

| Rodzaj | Wartości domyślne |
|---|---|
| `user` | `sAMAccountName` jest nazwą (najwyżej 20 znaków), `userPrincipalName` jest nazwą i nazwą DNS domeny, konto jest tworzone jako wyłączone |
| `group` | `sAMAccountName` jest nazwą, `group_scope` i `security` dają `groupType` |
| `computer` | `sAMAccountName` jest nazwą z końcowym `$` (nazwa ma najwyżej 15 znaków), konto jest kontem stacji roboczej |
| `unit` | tylko klasa obiektu `organizationalUnit` |

Na serwerze o innym schemacie niż Active Directory, na przykład OpenLDAP, co pokazuje wpis główny serwera, obiekty mają klasy standardowe, a domyślnym kontenerem jest sam kontekst:

| Rodzaj | Klasa obiektu i wartości domyślne |
|---|---|
| `user` | `inetOrgPerson`; `uid` i `sn` są nazwą, chyba że podaje je `attributes` |
| `group` | `groupOfNames` z pustą nazwą jako pierwszym członkiem, którego ta klasa wymaga; `posixGroup`, gdy `attributes` podaje `gidNumber` |
| `computer` | `device` |
| `unit` | `organizationalUnit` |

`password` i `enabled` kończą się tam błędem `E_UNSUPPORTED`, zanim cokolwiek zostanie zapisane, a `group_scope` i `security` nie mają znaczenia.

`attributes` ustawia dalsze atrybuty i zastępuje domyślny o tej samej nazwie, na przykład `sAMAccountName`, `userPrincipalName`, `description` lub `mail`; atrybuty `objectClass`, `objectGUID`, `objectSid`, `unicodePwd`, `userPassword`, `distinguishedName`, `memberOf` i `member` nie są w ten sposób zapisywane.

Użytkownik jest tworzony jako wyłączony, ponieważ serwer katalogu odmawia włączenia konta bez hasła. Z `password` polecenie ustawia hasło w drugiej operacji przez TLS i włącza konto (`enabled: false` pozostawia je wyłączone); hasło jest wysyłane tylko przez połączenie szyfrowane, jest maskowane w koszu i raporcie i nigdy nie jest zachowywane dla `undo`. Bez `password` raport informuje, że konto pozostaje wyłączone, i wskazuje `directory.password` oraz `directory.account` jako następne kroki.

Połączenie opisują `server`, `tls`, `auth`, `bind_user`, `bind_password`, `verify_tls` i `context`, jak dla `directory.find`; `undo` zmiany sięga do tego samego serwera i używa tych samych danych logowania ze środowiska.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `kind` | `enum(user\|group\|computer\|unit)` | wymagany | Rodzaj nowego obiektu. |
| `name` | `text` | wymagany | Nazwa nowego obiektu; nazwa konta użytkownika lub grupy, chyba że sAMAccountName podano w attributes. |
| `container` | `text` | brak | Nazwa wyróżniona kontenera; CN=Users dla użytkowników i grup, CN=Computers dla komputerów oraz kontekst dla jednostek, gdy pominięte. |
| `attributes` | `map<any>` | brak | Dalsze atrybuty według nazwy: tekst, liczba całkowita, wartość logiczna lub lista z nich; zastępują wartości domyślne polecenia. |
| `password` | `text` | brak | Początkowe hasło użytkownika lub komputera; konto jest wtedy włączane. Maskowane w koszu i raporcie. |
| `enabled` | `bool` | brak | Czy konto użytkownika jest włączone; true, gdy podano hasło, a konto bez hasła pozostaje wyłączone. |
| `group_scope` | `enum(global\|domain_local\|universal)` | `global` | Zakres nowej grupy. |
| `security` | `bool` | `true` | Nowa grupa jest grupą zabezpieczeń; false tworzy grupę dystrybucyjną. |
| `server` | `text` | brak | Serwer katalogu jako nazwa hosta, host:port lub adres URL LDAP; NURT_DIRECTORY_SERVER albo, w systemie Windows, domena użytkownika, gdy pominięte. |
| `tls` | `enum(ldaps\|starttls\|none)` | `ldaps` | Zabezpieczenie transportu: TLS od pierwszego bajtu, przejście przez StartTLS albo brak; hasło jest wysyłane tylko przez TLS. |
| `auth` | `enum(auto\|simple\|kerberos\|ntlm)` | `auto` | Uwierzytelnienie; auto używa Kerberos bez hasła i prostego wiązania z hasłem. |
| `bind_user` | `text` | brak | Nazwa wiążąca dla uwierzytelnienia prostego i NTLM, nazwa wyróżniona lub user@domain; NURT_DIRECTORY_USER, gdy pominięte. |
| `bind_password` | `text` | brak | Hasło wiązania; maskowane w koszu i raporcie; NURT_DIRECTORY_PASSWORD, gdy pominięte. |
| `verify_tls` | `bool` | `true` | Weryfikuje certyfikat TLS serwera. |
| `context` | `text` | brak | Kontekst nazw (nazwa bazowa domeny) nowego obiektu; domyślny kontekst nazw serwera, gdy pominięte. |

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
| Warunki odwracalności | `undo` usuwa obiekt, który został utworzony. |

<a id="examples"></a>

## Przykłady

Utworzenie użytkownika z hasłem; konto jest włączone.

```nurt example
directory.create kind: user name: "alice" password: "Correct-Horse-9" attributes: {"givenName": "Alice", "sn": "Smith", "mail": "alice@corp.example"}
```

Utworzenie użytkownika bez hasła; konto pozostaje wyłączone.

```nurt example
directory.create kind: user name: "bob" container: "OU=Staff,DC=corp,DC=example"
```

Utworzenie uniwersalnej grupy dystrybucyjnej.

```nurt example
directory.create kind: group name: "all-staff" group_scope: universal security: false
```

Utworzenie konta komputera.

```nurt example
directory.create kind: computer name: "SRV01"
```

Utworzenie jednostki organizacyjnej w innej jednostce.

```nurt example
directory.create kind: unit name: "Sales" container: "OU=Staff,DC=corp,DC=example"
```

Podgląd utworzenia: katalog jest odczytywany, a nic nie jest zapisywane.

```nurt example
directory.create kind: user name: "carol" preview: true
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Brakuje `kind` lub `name` albo nie wskazano serwera. | Podaj parametr lub ustaw NURT_DIRECTORY_SERVER. |
| `E_INVALID_VALUE` | Nazwa jest za długa albo zawiera znak niedozwolony w nazwie konta, atrybut nie jest zapisywany przez to polecenie, hasło podano dla grupy lub jednostki, hasło jest wysyłane bez TLS albo konto jest włączane bez hasła. | Popraw wartość; użyj `tls: ldaps` lub `tls: starttls`. |
| `E_NOT_FOUND` | Kontener nie istnieje. | Utwórz najpierw kontener lub popraw `container`. |
| `E_EXISTS` | Nazwa wyróżniona lub nazwa konta jest zajęta. | Wybierz inną nazwę. |
| `E_PERMISSION` | Konto wiążące nie może tworzyć obiektów w kontenerze. | Zaloguj się kontem z odpowiednim prawem. |
| `E_STAGE_FAILED` | Serwer odmówił operacji, na przykład dlatego, że hasło nie spełnia polityki haseł; komunikat zawiera wynik serwera. | Przeczytaj tekst serwera i wybierz hasło spełniające politykę. |
| `E_NETWORK` | Serwer jest nieosiągalny albo uzgadnianie TLS się nie powiodło. | Sprawdź `server`, port i certyfikat. |

<a id="related"></a>

## Powiązane

`directory.find` odczytuje obiekty, `directory.modify` je zmienia, `directory.remove` je usuwa, a `directory.password` i `directory.account` kończą konfigurację użytkownika utworzonego bez hasła.

<a id="notes"></a>

## Uwagi

Gdy operacja hasła nowego użytkownika zawiedzie po utworzeniu obiektu, polecenie kończy się błędem serwera i podaje, że część zmiany została zastosowana; konto istnieje jako wyłączone, a `directory.password` powtarza drugi krok.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
