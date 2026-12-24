---
command: iis.state
group: iis
summary: Uruchamia lub zatrzymuje witrynę albo pulę aplikacji IIS, lub recykluje pulę.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/iis.state.md -->
<!-- Responsibility:   Documents iis.state.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# iis.state

<a id="synopsis"></a>

## Składnia

```text
iis.state <action> <name> [name: value]...
```

<a id="description"></a>

## Opis

`iis.state` uruchamia lub zatrzymuje witrynę albo pulę aplikacji Internet Information Services, lub recykluje pulę, przez `appcmd.exe` z IIS. Polecenie zastępuje `Start-Website`, `Stop-Website`, `Start-WebAppPool`, `Stop-WebAppPool` i `Restart-WebAppPool`.

Stan witryny lub puli żyje w usłudze, a nie w pliku konfiguracji, więc polecenie najpierw odczytuje stan (`appcmd list`), planuje zmianę i uruchamia `appcmd start`, `stop` lub `recycle`. Witryna lub pula, która ma żądany stan, jest pomijana: raport podaje `unchanged`. Witryna lub pula, która nie istnieje, kończy polecenie błędem `E_NOT_FOUND`. Recyklowana jest tylko uruchomiona pula i tylko pula: `recycle` wymaga `kind: pool`.

Zmiana jest zmianą celu `iis:site:<name>` albo `iis:pool:<name>` z `started` na `stopped` lub odwrotnie. `undo` wykonuje zmianę przeciwną. Recykling kończy procesy robocze puli i odrzuca ich pamięć, więc nie można go cofnąć; katalog poleceń oznacza akcję `recycle` jako nieodwracalną, a podgląd ją wskazuje.

Polecenie działa tylko w systemie Windows i gdzie indziej kończy się `E_OS_ONLY`; program jest sprawdzany w każdym systemie.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `action` | `enum(start\|stop\|recycle)` | wymagany | Uruchamia, zatrzymuje lub recykluje. |
| `name` | `text` | wymagany | Nazwa witryny lub puli. |
| `kind` | `enum(site\|pool)` | `site` | Witryna albo pula aplikacji; recyklowana jest tylko pula. |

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
| Warunki odwracalności | `undo` wykonuje zmianę przeciwną: stop po start i start po stop. Recykling kończy procesy robocze puli i nie można go cofnąć. |
| Systemy operacyjne | `windows` |
| External use | `system_program`: `appcmd`; Stan jest odczytywany i zmieniany przez appcmd.exe usługi IIS. |

| Akcja | Skutek | Odwracalność | Uwaga |
|---|---|---|---|
| `recycle` | `external` | `irreversible` | Dotyczy przypadku, gdy action to recycle. |

<a id="examples"></a>

## Przykłady

Zatrzymanie witryny na czas prac serwisowych.

```nurt example
iis.state stop "shop"
```

Ponowne uruchomienie.

```nurt example
iis.state start "shop"
```

Recykling puli aplikacji.

```nurt example
iis.state recycle "ApiPool" kind: pool
```

Zatrzymanie puli aplikacji.

```nurt example
iis.state stop "ApiPool" kind: pool
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_OS_ONLY` | System nie jest Windows. | Uruchom polecenie na hoście przez `remote.run` lub `remote.exec`. |
| `E_NOT_FOUND` | Żadna witryna ani pula nie ma tej nazwy. | Sprawdź za pomocą `iis.list`. |
| `E_INVALID_VALUE` | Recyklowana ma być witryna albo pula do recyklingu nie jest uruchomiona. | Użyj `kind: pool`; najpierw uruchom pulę. |
| `E_PERMISSION` | Użytkownik nie może zarządzać IIS. | Uruchom z `privilege: elevated`. |
| `E_EXTERNAL_MISSING` | `appcmd.exe` nie jest zainstalowany; brakuje roli Web-Server lub jej narzędzi zarządzania. | Zainstaluj narzędzia zarządzania IIS. |

<a id="related"></a>

## Powiązane

`iis.list` z `state: true` pokazuje stan, `iis.site` i `iis.pool` zmieniają konfigurację.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
