---
command: iis.binding
group: iis
summary: Dodaje lub usuwa powiązanie witryny IIS.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/iis.binding.md -->
<!-- Responsibility:   Documents iis.binding.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# iis.binding

<a id="synopsis"></a>

## Składnia

```text
iis.binding <action> <site> [name: value]...
```

<a id="description"></a>

## Opis

`iis.binding` dodaje powiązanie do witryny Internet Information Services albo je usuwa przez edycję `applicationHost.config`. Polecenie zastępuje `New-WebBinding`, `New-IISSiteBinding`, `Remove-WebBinding` i `Remove-IISSiteBinding`.

Powiązanie to trójka `address:port:host` protokołu, tak jak zapisuje ją IIS: `*:80:` oznacza każdy adres na porcie 80 dla każdej nazwy hosta. Budują ją `protocol`, `address`, `port` i `host`; port to 80 dla `http` i 443 dla `https`, gdy go pominięto. `add` kończy się `E_EXISTS`, gdy którakolwiek witryna ma takie samo powiązanie, ponieważ IIS nie odróżniłby ich, a komunikat wskazuje witrynę. `remove` kończy się `E_NOT_FOUND`, gdy witryna nie ma takiego powiązania.

Powiązanie `https` wskazuje certyfikat w magazynie hosta; to polecenie nie wiąże certyfikatu.

Zmiana jest zmianą celu `iis:binding:<site>/<protocol>/<address:port:host>`. Plik przechodzi przez kosz, a `undo` go przywraca. Bez `config` polecenie wymaga systemu Windows.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `action` | `enum(add\|remove)` | wymagany | Dodaje powiązanie albo je usuwa. |
| `site` | `text` | wymagany | Nazwa witryny. |
| `protocol` | `enum(http\|https)` | `http` | Protokół powiązania. |
| `address` | `text` | `"*"` | Adres IP powiązania; `*` oznacza każdy adres. |
| `port` | `int` | brak | Port powiązania; 80 dla http i 443 dla https, gdy pominięty. |
| `host` | `text` | `""` | Nazwa hosta powiązania; każda nazwa, gdy pusta. |
| `config` | `text` | brak | Bezwzględna ścieżka pliku konfiguracji; C:/Windows/System32/inetsrv/config/applicationHost.config, gdy pominięte, co wymaga systemu Windows. |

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
| Skutek | `local` |
| Odwracalność | `reversible_if_preserved` |
| Implementacja | `builtin` |
| Warunki odwracalności | `undo` przywraca plik konfiguracji z kosza. |

<a id="examples"></a>

## Przykłady

Dodanie powiązania dla nazwy hosta.

```nurt example
iis.binding add "shop" port: 80 host: "www.shop.example.com"
```

Dodanie powiązania na porcie 443.

```nurt example
iis.binding add "shop" protocol: https host: "www.shop.example.com"
```

Usunięcie powiązania.

```nurt example
iis.binding remove "shop" port: 80 host: "www.shop.example.com"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_OS_ONLY` | Nie podano `config`, a system nie jest Windows. | Wskaż plik przez `config` albo uruchom polecenie na hoście. |
| `E_EXISTS` | Jakaś witryna ma to powiązanie. | Wybierz inny port lub host; zobacz `iis.list kind: binding`. |
| `E_NOT_FOUND` | Witryna, powiązanie lub plik nie istnieje. | Sprawdź za pomocą `iis.list`. |
| `E_INVALID_VALUE` | Protokół, adres, port lub host jest nieprawidłowy. | Odczytaj komunikat. |
| `E_PERMISSION` | Użytkownik nie może zapisać pliku. | Uruchom z `privilege: elevated`. |

<a id="related"></a>

## Powiązane

`iis.site` tworzy witrynę z jej pierwszym powiązaniem, `iis.list kind: binding` wylistowuje powiązania.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
