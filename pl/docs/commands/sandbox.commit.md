---
command: sandbox.commit
group: sandbox
summary: Przenosi zmiany warstwy do systemu jedną transakcją kosza, tak że jedno undo je cofa: wszystkie oczekujące zmiany albo wskazane ścieżki; wpisy sprzeczne ze stanem systemu zatrzymują zatwierdzenie, są pomijane albo nadpisują system.
since: 0.1.14
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/sandbox.commit.md -->
<!-- Responsibility:   Documents sandbox.commit.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->


# sandbox.commit

<a id="synopsis"></a>

## Składnia

```text
sandbox.commit [<id>] [name: value]...
```

<a id="description"></a>

## Opis

`sandbox.commit` przenosi oczekujące zmiany warstwy z kopiowaniem przy zapisie do systemu. Wszystkie zmiany przechodzą przez jedną transakcję kosza: polecenie tworzy jeden wpis dziennika rodzaju `sandbox.commit`, poprzednia zawartość każdego celu jest zachowywana, a jedno `undo` cofa całe zatwierdzenie.

Bez identyfikatora polecenie bierze jedyną warstwę sesji, która czeka na zatwierdzenie. Bez `paths` bierze wszystkie oczekujące wpisy warstwy, z `paths` tylko wpisy wskazane ścieżkami. Ścieżka wskazuje siebie i wszystko pod sobą; tekst z `*`, `?` albo `[` jest wzorcem, a wzorzec bez początkowego `/` pasuje na dowolnej głębokości. `exclude` pozostawia wpisy jako oczekujące według tych samych zasad. Katalog utworzony przez warstwę nad wybranym wpisem jest zatwierdzany razem z nim i ma flagę `implied`, więc plik nigdy nie trafia do systemu bez swojego katalogu. Plik specjalny nigdy nie jest zatwierdzany, a plik z bitem setuid albo setgid tylko z `allow_special: true`; oba wymienia notatka `special_permission`.

Przed pierwszą zmianą każdy wybrany wpis jest porównywany z obecnym stanem systemu. Ścieżka, którą system ma już z tą samą treścią i trybem, liczy się jako zastosowana i nie wymaga operacji. Konfliktem jest ścieżka tworzona przez warstwę, która istnieje z inną treścią (`exists`), ścieżka zmieniana przez warstwę, której już nie ma (`missing`) albo która nie jest już tego rodzaju co wtedy, gdy program ją zmieniał (`type_changed`), ścieżka, którą system zmienił od początku uruchomienia (`changed_in_system`), dowiązanie symboliczne w ścieżce, którego warstwa nie zastępuje (`symlink_in_path`), oraz plik, którego treści nie udało się skopiować do warstwy (`content_not_kept`). Warstwa przechowuje stan każdej ścieżki, którą zmienia: plik zapisany krótko przed uruchomieniem oraz plik przywrócony przez `undo` wcześniejszego zatwierdzenia mają to, co widział program, i nie są konfliktem, niezależnie od swoich czasów. Rozstrzyga o nich `on_conflict`: `error` kończy wywołanie błędem `E_STALE` ze wszystkimi konfliktami naraz, `skip` pozostawia je jako oczekujące z notatką `sandbox_conflict`, a `overwrite` stosuje `exists`, `type_changed` i `changed_in_system` i zachowuje poprzednią zawartość w koszu.

Operacje wykonują się w tej kolejności: tworzone katalogi od rodziców, tworzone pliki skopiowane z warstwy z trybem wpisu, zmienione pliki i dowiązania, tworzone dowiązania, zmiany trybu, usunięcia po jednym na usuwane drzewo. Podgląd pokazuje każdy cel z różnicą. Po zatwierdzeniu warstwa ma stan `committed`, gdy wszystkie wpisy są w systemie, a w przeciwnym razie `partial`; kolejne `sandbox.commit` bierze resztę jako kolejny wpis dziennika. Po cofnięciu zatwierdzenia jego wpisy znowu oczekują w warstwie.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `id` | `text` | brak | Warstwa, na przykład sb3; bez niej jedyna warstwa sesji, która czeka na zatwierdzenie. |
| `paths` | `list<text>` | brak | Tylko te ścieżki: ścieżka wskazuje siebie i wszystko pod sobą, tekst z * albo ? jest wzorcem, a wzorzec bez początkowego / pasuje na dowolnej głębokości; katalog utworzony przez warstwę nad wybraną ścieżką jest zatwierdzany razem z nią. |
| `exclude` | `list<text>` | brak | Pomija ścieżki wskazane tymi ścieżkami albo wzorcami; pozostają oczekujące. |
| `on_conflict` | `enum(error\|skip\|overwrite)` | `error` | Wpisy sprzeczne ze stanem systemu: error zatrzymuje z błędem E_STALE i wszystkimi konfliktami, skip pozostawia je jako oczekujące, overwrite stosuje conflict:exists, conflict:type_changed i conflict:changed_in_system i zachowuje poprzednią zawartość w koszu. |
| `allow_special` | `bool` | `false` | Zatwierdza także pliki z bitem setuid albo setgid; plik specjalny nigdy nie jest zatwierdzany. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `effect` |

Rekord `effect` ma cel `sandbox:sb<N>`, działanie `commit`, numer wpisu dziennika w `op`, zastosowane zmiany w `changes` oraz liczniki `entries`, `already_applied`, `skipped` i `special`.

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `local` |
| Odwracalność | `reversible_if_preserved` |
| Implementacja | `builtin` |
| Warunki odwracalności | Zatwierdzone zmiany cofa undo, o ile kosz zachował poprzednią zawartość. |
| Systemy operacyjne | `linux` |

<a id="examples"></a>

## Przykłady

Zatwierdzenie wszystkich zmian warstwy:

```nurt example
sandbox.commit "sb3"
```

Zatwierdzenie tylko tego, co instalacja zapisała pod prefiksem:

```nurt example
sandbox.commit "sb3" paths: ["/home/user/opt"]
```

Zatwierdzenie warstwy bez pamięci podręcznej budowania, z pominięciem wpisów sprzecznych z systemem:

```nurt example
sandbox.commit "sb3" exclude: ["**/.cache/**"] on_conflict: skip
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowe rozwiązanie |
|---|---|---|
| `E_OS_ONLY` | System nie jest Linuksem. | Uruchom polecenie na hoście z Linuksem przez `remote.run`. |
| `E_STALE` | Wpisy są sprzeczne ze stanem systemu, a `on_conflict` ich nie rozstrzyga; `problem` ma wartość `sandbox_conflict`, a `details.paths` i `details.reasons` je wymieniają. | Obejrzyj je poleceniem `sandbox.changes <id> conflicts: true`, potem zatwierdź z `on_conflict: skip` albo `on_conflict: overwrite`. |
| `E_NOT_FOUND` | Warstwy nie ma w magazynie, żadna warstwa sesji nie czeka na zatwierdzenie albo warstwa jest zatwierdzona, odrzucona, nieudana lub utracona; `problem` ma wartość `sandbox`. | Wyświetl warstwy poleceniem `sandbox.list`. |
| `E_MISSING_PARAM` | Wywołanie nie podaje warstwy, a na zatwierdzenie czeka kilka warstw sesji. | Podaj jedną z warstw z `details.candidates`. |
| `E_IN_USE` | Program warstwy działa albo jej zmiany są eksportowane. | Poczekaj na zakończenie programu. |
| `E_INVALID_VALUE` | Identyfikator nie jest literami `sb` z numerem. | Podaj warstwę tak, jak pokazuje ją `sandbox.list`. |
| `E_SANDBOX_CORRUPT` | Magazyn warstwy jest uszkodzony. | Odrzuć warstwę poleceniem `sandbox.discard`. |
| `E_CONFIG` | Silnik nie ma katalogu stanu. | Skonfiguruj katalog stanu silnika. |

<a id="related"></a>

## Powiązane

`sandbox.changes`, `sandbox.discard`, `undo`, `run`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
