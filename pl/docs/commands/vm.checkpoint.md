---
command: vm.checkpoint
group: hyperv
summary: Tworzy, stosuje lub usuwa punkt kontrolny maszyny wirtualnej.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/vm.checkpoint.md -->
<!-- Responsibility:   Documents vm.checkpoint.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# vm.checkpoint

<a id="synopsis"></a>

## Składnia

```text
vm.checkpoint <name> [<checkpoint>] [name: value]...
```

<a id="description"></a>

## Opis

`vm.checkpoint` tworzy, stosuje lub usuwa punkt kontrolny jednej maszyny wirtualnej Hyper-V. Polecenie zastępuje `Checkpoint-VM`, `Restore-VMSnapshot` i `Remove-VMSnapshot`.

| `action` | Skutek | Cofnięcie |
|---|---|---|
| `create` | Tworzy pełny punkt kontrolny. `checkpoint` nadaje mu nazwę; dostawca wybiera nazwę, gdy pominięte. | `undo` usuwa utworzony punkt kontrolny |
| `apply` | Przywraca maszynę do punktu kontrolnego wskazanego przez `checkpoint`. | Nieodwracalne: zmiany wykonane od utworzenia punktu są odrzucane |
| `remove` | Usuwa punkt kontrolny wskazany przez `checkpoint` i scala jego dyski z nadrzędnym. | Nieodwracalne: usuniętego punktu nie można przywrócić |

`checkpoint` to nazwa albo `InstanceID` punktu kontrolnego; nazwa, którą ma kilka punktów, kończy się `E_INVALID_VALUE`, a `vm.list kind: checkpoint` wylistowuje identyfikatory. `create` zapisuje cel `vm:<GUID>/checkpoint:<InstanceID>` z `absent` na `present`; `apply` zapisuje cel `vm:<GUID>` ze stanu maszyny na `checkpoint:<nazwa>`.

Podgląd `apply` i `remove` wskazuje skutek nieodwracalny, zanim cokolwiek się wykona. Aby zachować drogę powrotu przed `apply`, najpierw utwórz punkt kontrolny przez `action: create`. Maszyna w trakcie przejścia stanu kończy polecenie błędem `E_INVALID_VALUE`; poczekaj na koniec przejścia.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `name` | `text` | wymagany | Nazwa lub GUID maszyny. |
| `action` | `enum(create\|apply\|remove)` | `create` | Tworzy punkt kontrolny, przywraca maszynę do jednego z nich albo usuwa go. |
| `checkpoint` | `text` | brak | Nazwa lub InstanceID punktu kontrolnego do zastosowania lub usunięcia; nazwa nowego punktu dla create. |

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
| Warunki odwracalności | `undo` usuwa utworzony punkt kontrolny. Zastosowanie punktu odrzuca zmiany wykonane od jego utworzenia, a usunięcie scala go z dyskami; żadnego z nich nie można cofnąć. |
| Systemy operacyjne | `windows` |

| Akcja | Skutek | Odwracalność | Uwaga |
|---|---|---|---|
| `apply` | `external` | `irreversible` | Dotyczy przypadku, gdy action to apply. |
| `remove` | `external` | `irreversible` | Dotyczy przypadku, gdy action to remove. |

<a id="examples"></a>

## Przykłady

Utworzenie punktu kontrolnego przed aktualizacją.

```nurt example
vm.checkpoint "web01" checkpoint: "before-update"
```

Lista punktów kontrolnych maszyny.

```nurt example
vm.list "web01" kind: checkpoint
```

Przywrócenie maszyny do punktu kontrolnego.

```nurt example
vm.checkpoint "web01" "before-update" action: apply
```

Usunięcie punktu kontrolnego.

```nurt example
vm.checkpoint "web01" "before-update" action: remove
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_OS_ONLY` | System nie jest Windows. | Uruchom polecenie na hoście przez `remote.run` lub `remote.exec`. |
| `E_MISSING_PARAM` | `apply` lub `remove` nie ma `checkpoint`. | Wskaż punkt kontrolny. |
| `E_NOT_FOUND` | Żadna maszyna ani żaden punkt kontrolny nie ma tej nazwy. | Sprawdź za pomocą `vm.list`. |
| `E_INVALID_VALUE` | Nazwa pasuje do kilku obiektów albo maszyna jest w trakcie przejścia stanu. | Użyj GUID lub InstanceID; poczekaj. |
| `E_STAGE_FAILED` | Dostawca lub jego zadanie nie powiodło się. | Odczytaj znaczenie w komunikacie. |
| `E_PERMISSION` | Użytkownik nie może zarządzać maszynami wirtualnymi. | Uruchom z podniesionymi uprawnieniami albo dołącz do grupy Administratorzy funkcji Hyper-V. |

<a id="related"></a>

## Powiązane

`vm.list` z `kind: checkpoint` wylistowuje punkty kontrolne, `vm.power` zmienia stan zasilania, `vm.remove` niszczy maszynę.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
