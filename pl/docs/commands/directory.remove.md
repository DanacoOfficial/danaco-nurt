---
command: directory.remove
group: directory
summary: Usuwa obiekt katalogu, wraz z obiektami poniżej, gdy ustawiono recursive.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/directory.remove.md -->
<!-- Responsibility:   Documents directory.remove.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# directory.remove

<a id="synopsis"></a>

## Składnia

```text
directory.remove <name> [name: value]...
```

<a id="description"></a>

## Opis

`directory.remove` usuwa obiekt katalogu LDAP. Polecenie zastępuje `Remove-ADUser`, `Remove-ADGroup`, `Remove-ADComputer`, `Remove-ADOrganizationalUnit` i `Remove-ADObject`.

Usunięcie jest nieodwracalne, a podgląd mówi o tym, zanim cokolwiek zostanie usunięte: usunięty obiekt wraca, jeśli w ogóle wraca, z nowym identyfikatorem (SID i GUID), bez hasła i bez członkostw; oryginał może przywrócić tylko Kosz domeny. Podgląd wskazuje obiekt i liczbę obiektów poniżej.

Obiekt, który ma poniżej inne obiekty, nie jest usuwany bez `recursive: true`; polecenie usuwa wtedy obiekt i wszystko poniżej w jednej operacji serwera (kontrolka usuwania drzewa Active Directory). Korzeń kontekstu i obiekt, który katalog oznacza jako krytyczny (`isCriticalSystemObject`), nigdy nie są usuwane.

Obiekt wskazuje `name`: nazwa, nazwa wyróżniona, GUID lub SID; nazwa pasująca do więcej niż jednego obiektu kończy polecenie listą ich nazw wyróżnionych. Połączenie opisują `server`, `tls`, `auth`, `bind_user`, `bind_password`, `verify_tls` i `context`, jak dla `directory.find`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text` | wymagany | Nazwa, nazwa wyróżniona, GUID lub SID obiektu. |
| `kind` | `enum(any\|user\|group\|computer\|unit)` | `any` | Rodzaj obiektu. |
| `recursive` | `bool` | `false` | Usuwa także obiekty poniżej obiektu; bez tego obiekt, który ma poniżej inne, nie jest usuwany. |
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
| Odwracalność | `irreversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Nieodwracalne: usunięty obiekt wraca z nowym SID i GUID, bez hasła i członkostw. Podgląd wskazuje obiekt i liczbę obiektów poniżej. |

<a id="examples"></a>

## Przykłady

Usunięcie użytkownika.

```nurt example
directory.remove "alice" kind: user
```

Podgląd usunięcia jednostki organizacyjnej ze wszystkim, co zawiera.

```nurt example
directory.remove "OU=Sales,OU=Staff,DC=corp,DC=example" recursive: true preview: true
```

Usunięcie konta komputera według nazwy.

```nurt example
directory.remove "SRV01" kind: computer
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_MISSING_PARAM` | Brakuje `name` albo nie wskazano serwera. | Podaj nazwę. |
| `E_NOT_FOUND` | Żaden obiekt danego rodzaju nie pasuje. | Sprawdź nazwę za pomocą `directory.find`. |
| `E_INVALID_VALUE` | `name` pasuje do więcej niż jednego obiektu albo obiekt jest krytyczny lub jest korzeniem kontekstu. | Użyj nazwy wyróżnionej; obiekty krytyczne nie są usuwane. |
| `E_IN_USE` | Obiekt ma poniżej inne obiekty, a `recursive` nie jest ustawione. | Obejrzyj je za pomocą `directory.find`, potem podaj `recursive: true`. |
| `E_PERMISSION` | Konto wiążące nie może usunąć obiektu. | Zaloguj się kontem z odpowiednim prawem. |
| `E_NETWORK` | Serwer jest nieosiągalny albo uzgadnianie TLS się nie powiodło. | Sprawdź `server`, port i certyfikat. |

<a id="related"></a>

## Powiązane

`directory.find` wylistowuje obiekty, które zostałyby usunięte, `directory.create` tworzy obiekt ponownie, a `directory.account` wyłącza konto zamiast je usuwać.

<a id="notes"></a>

## Uwagi

Aby wyłączyć konto z użycia bez utraty jego identyfikatora, wyłącz je za pomocą `directory.account` i przenieś do kontenera kont wycofanych za pomocą `directory.modify`; obie zmiany można cofnąć.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
