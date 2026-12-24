---
command: firewall.allow
group: administration
summary: Zezwala na ruch na porcie.
since: 0.1.1
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/firewall.allow.md -->
<!-- Responsibility:   Documents firewall.allow.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# firewall.allow

<a id="synopsis"></a>

## Składnia

```text
firewall.allow <port> [name: value]...
```

<a id="description"></a>

## Opis

`firewall.allow` dodaje regułę, która przepuszcza ruch na porcie. Reguła, która już jest w zaporze, nie jest dodawana ponownie: raport podaje `unchanged` i nic nie jest oznaczane. Wywołanie jest zmianą celu `firewall:<rule>` z `absent` na `present`; `undo` usuwa regułę ponownie za pomocą `firewall.remove`, w tym samym zapleczu i tej samej tabeli. Reguły są opisywane przez `port`, `protocol`, `source`, `direction` i `zone`. `source` to zdalny adres ruchu: nadawca ruchu przychodzącego i odbiorca ruchu wychodzącego. Port to liczba od 1 do 65535 albo zakres `first-last`.

Zaporę wybiera `backend`. Z wartością `auto` polecenie wybiera pierwszą zainstalowaną i działającą: w systemie Linux firewalld, następnie ufw, następnie nftables; w systemie macOS pf; w systemie Windows Zaporę Windows Defender.

| Zaplecze | System | Uwagi |
|---|---|---|
| `nftables` | Linux | Reguły znajdują się w łańcuchach `input` i `output` tabeli `table` (domyślnie `nurt`, rodzina `inet`); tabela i łańcuch są tworzone, gdy ich brakuje, a tabela jest usuwana, gdy usunięcie reguły zostawia ją bez reguł i wyłącznie z akceptującymi łańcuchami filtrującymi. Komentarz reguły zawiera jej klucz. `zone` nie jest dostępne. |
| `firewalld` | Linux | Reguła jest dodawana do konfiguracji uruchomieniowej i do trwałej. Zwykłe reguły zezwalające są portami; reguły z `source` i każda reguła blokująca są regułami rozszerzonymi (rich rules). `zone` domyślnie przyjmuje strefę domyślną firewalld; obsługiwany jest tylko ruch przychodzący. |
| `ufw` | Linux | Reguły są dodawane i usuwane za pomocą `ufw`; `zone` nie jest dostępne. |
| `pf` | macOS | Reguły znajdują się w kotwicy `nurt`, która zawiera wyłącznie reguły Nurt i jest ładowana w całości poleceniem `pfctl -a nurt -f -`. Kotwica zaczyna działać, gdy `pf.conf` odwołuje się do niej przez `anchor "nurt"`. `zone` nie jest dostępne. |
| `windows` | Windows | Reguły są tworzone za pomocą `netsh advfirewall firewall add rule` i usuwane za pomocą `delete rule` pod nazwą `nurt:<key>`, a odczytywane z zasad w rejestrze; `zone` wskazuje profil `domain`, `private` lub `public`. |

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `port` | `int \| text` | wymagany | Port lub zakres portów, na przykład 8000-8100. |
| `protocol` | `enum(tcp\|udp)` | `tcp` | Protokół transportowy. |
| `source` | `text` | brak | Zdalny adres lub sieć w postaci CIDR: nadawca ruchu przychodzącego i odbiorca ruchu wychodzącego; dowolny, gdy pominięty. |
| `direction` | `enum(inbound\|outbound)` | `inbound` | Kierunek ruchu. |
| `zone` | `text` | brak | Strefa firewalld lub profil systemu Windows (domain, private, public); domyślna, gdy pominięta. |
| `backend` | `enum(auto\|nftables\|firewalld\|ufw\|pf\|windows)` | `auto` | Zapora do użycia; auto wybiera pierwszą zainstalowaną i działającą. |
| `table` | `text` | `"nurt"` | Tabela rodziny inet, która zawiera reguły nftables. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `effect` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `external` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | `undo` usuwa dodaną regułę; reguła, która już istniała, pozostaje nietknięta. |
| External use | `system_program`: `nft`, `firewall-cmd`, `ufw`, `pfctl`, `reg`, `netsh`; Reguły są odczytywane i zmieniane przez nft, firewall-cmd, ufw lub pfctl; w systemie Windows reguły są odczytywane z zasad w rejestrze (reg) i zmieniane za pomocą netsh. |

<a id="examples"></a>

## Przykłady

Zezwolenie na port 22 dla TCP.

```nurt example
firewall.allow 22 privilege: elevated
```

Zezwolenie na zakres portów UDP z jednej sieci.

```nurt example
firewall.allow "8000-8100" protocol: udp source: "10.0.0.0/8" privilege: elevated
```

Użycie nftables i tabeli o podanej nazwie, ruch wychodzący.

```nurt example
firewall.allow 443 direction: outbound backend: nftables table: "nurt" privilege: elevated
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_INVALID_VALUE` | `port`, `source` lub `zone` jest nieprawidłowe. | Zapisz port od 1 do 65535, adres w postaci CIDR albo zwykłą nazwę. |
| `E_UNSUPPORTED` | Zaplecze nie potrafi wyrazić pola, na przykład `zone` w ufw albo `direction: outbound` w firewalld. | Pomiń pole albo wybierz inne `backend`. |
| `E_PRIVILEGE` | Program systemowy odmówił zmiany z powodu braku uprawnień. | Powtórz wywołanie z `privilege: elevated`. Wywołanie z `preview: true`, które nie może odczytać reguł, nadal zwraca plan, ze stanem przed oznaczonym jako `unverified`. |
| `E_EXTERNAL_MISSING` | Nie znaleziono programu systemowego, który to potrafi. | Zainstaluj program albo wskaż `backend`. |

<a id="related"></a>

## Powiązane

`firewall.rules` wyświetla reguły, `firewall.remove` je usuwa, a `firewall.allow` jest przeciwieństwem `firewall.deny`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
