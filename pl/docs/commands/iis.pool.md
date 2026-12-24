---
command: iis.pool
group: iis
summary: Tworzy lub usuwa pulę aplikacji IIS w pliku applicationHost.config.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/iis.pool.md -->
<!-- Responsibility:   Documents iis.pool.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# iis.pool

<a id="synopsis"></a>

## Składnia

```text
iis.pool <action> <name> [name: value]...
```

<a id="description"></a>

## Opis

`iis.pool` tworzy lub usuwa pulę aplikacji Internet Information Services przez edycję `applicationHost.config`. Polecenie zastępuje `New-WebAppPool`, `New-IISAppPool` i `Remove-WebAppPool`.

`create` dodaje pulę ze środowiskiem `runtime` (wersja, na przykład `v4.0`, albo `none` dla braku kodu zarządzanego) i potokiem `pipeline` (`integrated`, który IIS zapisuje przez pominięcie, albo `classic`). Pula o tej nazwie (wielkość liter jest pomijana) kończy polecenie błędem `E_EXISTS`.

`remove` usuwa pulę. Pula, której używa aplikacja albo którą wskazują ustawienia domyślne witryn, nie jest usuwana: polecenie kończy się `E_INVALID_VALUE` i wskazuje aplikacje.

Zmiana jest zmianą celu `iis:pool:<name>`. Plik przechodzi przez kosz, a `undo` go przywraca. Bez `config` polecenie wymaga systemu Windows.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `action` | `enum(create\|remove)` | wymagany | Tworzy pulę albo ją usuwa. |
| `name` | `text` | wymagany | Nazwa puli. |
| `runtime` | `text` | `"v4.0"` | Wersja środowiska .NET, na przykład v4.0, albo none dla braku kodu zarządzanego. |
| `pipeline` | `enum(integrated\|classic)` | `integrated` | Tryb potoku żądań. |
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
| Warunki odwracalności | `undo` przywraca plik konfiguracji z kosza. Pula, której używa aplikacja albo ustawienia domyślne witryn, nie jest usuwana. |

<a id="examples"></a>

## Przykłady

Utworzenie puli dla aplikacji bez kodu zarządzanego.

```nurt example
iis.pool create "ApiPool" runtime: "none"
```

Utworzenie puli z klasycznym potokiem.

```nurt example
iis.pool create "Legacy" runtime: "v2.0" pipeline: classic
```

Usunięcie puli.

```nurt example
iis.pool remove "Legacy"
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_OS_ONLY` | Nie podano `config`, a system nie jest Windows. | Wskaż plik przez `config` albo uruchom polecenie na hoście. |
| `E_EXISTS` | Pula ma tę nazwę. | Wybierz inną nazwę. |
| `E_NOT_FOUND` | Pula lub plik nie istnieje. | Sprawdź za pomocą `iis.list kind: pool`. |
| `E_INVALID_VALUE` | Nazwa lub środowisko jest nieprawidłowe albo pula jest używana. | Odczytaj komunikat; najpierw zmień aplikacje. |
| `E_PERMISSION` | Użytkownik nie może zapisać pliku. | Uruchom z `privilege: elevated`. |

<a id="related"></a>

## Powiązane

`iis.list kind: pool` wylistowuje pule, `iis.app` przypisuje pulę aplikacji, `iis.state` recykluje pulę.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
