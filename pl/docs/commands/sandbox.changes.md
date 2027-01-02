---
command: sandbox.changes
group: sandbox
summary: Wymienia zmiany warstwy jako rekordy change z store layer, czyli to, co jej program utworzył, zmienił i usunął, w porównaniu z obecnym stanem systemu; system pozostaje nietknięty.
since: 0.1.14
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/sandbox.changes.md -->
<!-- Responsibility:   Documents sandbox.changes.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->


# sandbox.changes

<a id="synopsis"></a>

## Składnia

```text
sandbox.changes <id> [name: value]...
```

<a id="description"></a>

## Opis

`sandbox.changes` wymienia to, co zapisał program warstwy z kopiowaniem przy zapisie: po jednym rekordzie rodzaju `change` na każdy zmieniony wpis warstwy, w kolejności ścieżek. Każdy rekord ma `store: layer`: jest zmianą warstwy, a nie systemu, więc nie trafia do dziennika, `undo` go nie obejmuje, a `@changed` go nie wymienia. Raport `run … sandbox: true` pokazuje pierwsze 20 zmian w polu `sandbox`; to polecenie wymienia wszystkie.

| Wpis warstwy | `action` | Flagi |
|---|---|---|
| nowa ścieżka | `create` | `directory`, `symlink` albo `special` zależnie od rodzaju |
| plik albo dowiązanie o innej treści | `modify` | `symlink` dla dowiązania |
| usunięta ścieżka | `delete` | `whiteout`; `directory` dla katalogu |
| ścieżka o innych wyłącznie uprawnieniach | `attributes` | `mode_only` |

Wpis z bitem setuid albo setgid ma flagę `setuid` albo `setgid`; plik specjalny ma `special` i `not_committable`. Plik ma `size_before` i `hash_before` systemu oraz `size_after` i `hash_after` warstwy.

Katalog, który program usunął i utworzył ponownie, jest porównywany z katalogiem systemu nazwa po nazwie: plik zapisany ponownie z tą samą treścią i trybem nie jest zmianą, a plik, który nie został zapisany ponownie, jest usuniętą ścieżką.

Z `diff: true` plik tekstowy o rozmiarze najwyżej `sandbox.diff_max_bytes` bajtów otrzymuje fragmenty różnicy w `diff`, najwyżej `report.diff_max_hunks`, oraz liczby wierszy w `added` i `removed`. Plik pasujący do wzorca z `sandbox.diff_exclude` ma flagę `diff_omitted_secret` i nie ma różnicy, większy plik ma `too_large_to_compare`, a treść, która nie jest tekstem w żadnym znanym kodowaniu, ma `binary`.

Każdy wpis jest porównywany z obecnym stanem systemu. `conflict:exists` oznacza ścieżkę, którą warstwa tworzy, a system już ma, `conflict:missing` ścieżkę, którą warstwa zmienia albo usuwa, a której system już nie ma, `conflict:type_changed` ścieżkę, która nie jest już tego rodzaju co wtedy, gdy program ją zmieniał, `conflict:changed_in_system` plik lub katalog, który system zmienił po rozpoczęciu uruchomienia, `conflict:symlink_in_path` ścieżkę pod dowiązaniem symbolicznym, a `conflict:content_not_kept` plik, którego treści nie udało się skopiować do warstwy. Porównanie jest tym, które wykonuje `sandbox.commit`, więc wpisy wymieniane przez `conflicts: true` to wpisy, dla których zatwierdzenie jest odmawiane, a liczba `conflicts` w `sandbox.list` i `sandbox.show` je zlicza.

Ścieżka, która nie jest poprawnym UTF-8, zachowuje swoje bajty w `raw_path`.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `id` | `text` | wymagany | Warstwa, na przykład sb3. |
| `path` | `path` | brak | Wyłącznie zmiany pod tą ścieżką albo poniżej niej. |
| `glob` | `glob` | brak | Wyłącznie zmiany, których ścieżka pasuje do wzorca; wzorzec bez początkowego / pasuje na dowolnej głębokości. |
| `diff` | `bool` | `false` | Dodaje różnice plików tekstowych do sandbox.diff_max_bytes; pliki z sandbox.diff_exclude otrzymują flagę diff_omitted_secret. |
| `conflicts` | `bool` | `false` | Wyłącznie zmiany kolidujące z obecnym stanem systemu: conflict:exists, conflict:missing, conflict:type_changed, conflict:changed_in_system, conflict:symlink_in_path albo conflict:content_not_kept. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `change` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `source` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |
| Systemy operacyjne | `linux` |

<a id="examples"></a>

## Przykłady

Zmiany warstwy:

```nurt example
sandbox.changes "sb3"
```

Różnice plików jednego katalogu:

```nurt example
sandbox.changes "sb3" path: "/home/user/app" diff: true
```

Zmiany kolidujące z obecnym stanem systemu:

```nurt example
sandbox.changes "sb3" conflicts: true
```

Liczba usuniętych plików warstwy:

```nurt example
sandbox.changes "sb3" |> filter action == "delete" |> count
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowe rozwiązanie |
|---|---|---|
| `E_OS_ONLY` | System nie jest Linuksem. | Uruchom polecenie na hoście z Linuksem przez `remote.run`. |
| `E_NOT_FOUND` | Warstwy nie ma w magazynie; `problem` ma wartość `sandbox`. | Wyświetl warstwy poleceniem `sandbox.list`. |
| `E_INVALID_VALUE` | Identyfikator nie jest literami `sb` z numerem. | Podaj warstwę tak, jak pokazuje ją `sandbox.list`. |
| `E_SANDBOX_CORRUPT` | Rekord albo lista zmian warstwy jest uszkodzona. | Odrzuć warstwę poleceniem `sandbox.discard`. |
| `E_CONFIG` | Silnik nie ma katalogu stanu. | Skonfiguruj katalog stanu silnika. |

<a id="related"></a>

## Powiązane

`run` z `sandbox: true`, `sandbox.show`, `sandbox.list`, `sandbox.discard`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
