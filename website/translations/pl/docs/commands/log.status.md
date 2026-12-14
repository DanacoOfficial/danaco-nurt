---
command: log.status
group: log
summary: Raportuje liczbę wpisów, zajęte miejsce, najstarszy wpis oraz aktywne limity wraz z ich źródłami; limity steps i age wygaszają wpisy sesji dopiero po jej zakończeniu (session_idle), więc entries_in_active_sessions może przekraczać steps.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/log.status.md -->
<!-- Responsibility:   Documents log.status.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.11, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# log.status

## Składnia {#synopsis}

```text
log.status [name: value]...
```

## Opis {#description}

`log.status` raportuje stan przechowywania kosza: jeden rekord
`log_state` na wolumin albo dla woluminu, który zawiera `volume`. Jest to
jedyne polecenie raportujące stan przechowywania; wyniki innych poleceń podają,
czy operację można cofnąć, nigdy na jak długo.

Kosz woluminu jest wspólny dla kont, które do niego zapisują, więc liczby
(`entries`, `bytes`, `oldest`, `oldest_id`) obejmują domyślnie wpisy konta
wywołania (`scope: account`). `scope: session` liczy wpisy, które wykonała sesja
wywołania. `scope: all_accounts` liczy wpisy każdego konta woluminu i wymaga
uprawnienia `elevated`; bez niego wywołanie kończy się błędem `E_PRIVILEGE`.
Limity są limitami woluminu niezależnie od zakresu.

Obowiązujące limity są rozstrzygane z siedmiu poziomów konfiguracji, w rosnącej
kolejności pierwszeństwa: wartości domyślne wbudowane, plik systemowy, plik
użytkownika, plik projektu `.nurt.toml` (tylko dla zaufanego projektu), plik
wskazany przez `NURT_CONFIG`, zmienne środowiskowe `NURT_TRASH_*` i `NURT_LOG_MAX_OPS` oraz
ustawienia czasu wykonania z `trash.limits`. Każdy limit jest raportowany
wraz z poziomem, który go ustawił. Dolny próg ochrony (`nurt-log.floor.max_ops`,
`nurt-trash.floor.max_age`) podnosi niższe wartości z dowolnego poziomu; podniesiony
limit ma źródło `floor`.

| Pole | Znaczenie |
|---|---|
| `active` | kosz przechowuje dane na woluminie |
| `entries` | wpisy, które można cofnąć, łącznie z wpisami częściowymi |
| `bytes` | bajty logiczne przechowywane przez kosz; wpisy, które są zwalniane, nie są liczone |
| `bytes_physical` | szacowane bajty na dysku, blok współdzielony przez pliki liczony raz |
| `bytes_expiring` | bajty logiczne wpisów, które są zwalniane |
| `bytes_reclaimable` | część `bytes`, którą odzyskiwanie miejsca może teraz zwolnić: wpisy, które można cofnąć, wpisy częściowe i wpisy cofnięte |
| `entries_in_active_sessions` | wpisy, których limity `steps` i `age` jeszcze nie wygaszają, bo sesja, która je wykonała, jeszcze się nie skończyła |
| `session_idle` | czas bez operacji, po którym sesja jest zakończona (`nurt-log.session_idle`) |
| `limits` | limity `steps`, `age` i `size`, każdy z `name`, `value`, `source`, `scope` i `floor` |
| `volume` | punkt montowania woluminu |
| `oldest` | czas zatwierdzenia najstarszego wpisu, który można cofnąć |
| `oldest_id` | numer tego wpisu |
| `reason` | dlaczego kosz jest wyłączony na woluminie, na przykład `service_down` lub `network_volume`; nieobecne, gdy jest włączony |

`source` wskazuje poziom, który ustawił wartość: `default`, `system`, `user`,
`project`, `config_file`, `environment`, `session` (ustawione przez
`trash.limits` dla sesji, wtedy `scope` ma wartość `session`) lub `floor`.
`floor` podaje dolny próg ochrony dla `steps` i `age`; jest nieobecny, gdy
obowiązuje tylko minimum projektu. `unlimited` jest wartością limitu, który jest
wyłączony.

Rozmiary mają jedną definicję w `log.status`, `trash.limits` (które podaje te
same rekordy bez wartości) i `trash.space`. Z `scope: all_accounts`
`trash.space` podaje te same miary dla całego woluminu: `trash_bytes` to
`bytes` plus `bytes_expiring`, `reclaimable` to `bytes_reclaimable`, a
`bytes_expiring` jest polem o tej samej nazwie. `trash.purge` z
`preview: true` podaje bajty wpisów, które by zwolniło.

Limity `steps` i `age` dotyczą wpisów sesji dopiero po jej zakończeniu, czyli
gdy nie wykonała operacji przez `session_idle` (domyślnie 4 godziny). Do tego
czasu wszystkie jej wpisy można cofnąć bez względu na ich liczbę i wiek, więc
wolumin może przechowywać więcej wpisów, niż pozwalają limity;
`entries_in_active_sessions` je liczy. Wygaszanie według limitów działa przy
starcie programu, w usłudze miejsca oraz po zatwierdzeniu, gdy od ostatniego
przeglądu minął odstęp przeglądu; w międzyczasie nie działa.

## Parametry {#parameters}

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `volume` | `path` | brak | Tylko kosz woluminu, który zawiera tę ścieżkę. |
| `scope` | `enum(session\|account\|all_accounts)` | `account` | Czyje wpisy obejmują liczby: tej sesji, tego konta albo każdego konta woluminu (wymaga privilege: elevated). Limity są limitami woluminu niezależnie od zakresu. |

## Wejście i wyjście {#input-and-output}

| Postać | Wejście | Wyjście |
|---|---|---|
| domyślna | `none` | `log_state` |

## Skutek {#effect}

| Właściwość | Wartość |
|---|---|
| Kategoria | `log` |
| Skutek | `read` |
| Odwracalność | `read` |
| Implementacja | `builtin` |

## Przykłady {#examples}

Zaraportuj kosz każdego woluminu:

```nurt example
log.status
```

Zaraportuj kosz woluminu, który przechowuje projekt:

```nurt example
log.status volume: "/home/user/project"
```

Policz wpisy każdego konta, które współdzieli wolumin:

```nurt example
log.status scope: all_accounts
```

Wyświetl woluminy, na których kosz jest wyłączony:

```nurt example
log.status |> filter active == false
```

## Błędy {#errors}

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_NOT_FOUND` | żaden wolumin kosza nie zawiera `volume` | pomiń `volume` albo wskaż ścieżkę na woluminie z koszem |
| `E_INVALID_VALUE` | `scope` nie jest żadnym z trzech słów | podaj `session`, `account` albo `all_accounts` |
| `E_PRIVILEGE` | `scope: all_accounts` bez uprawnienia `elevated` | podaj `privilege: elevated` albo użyj `scope: account` |
| `E_CONFIG` | plik konfiguracji zawiera nieprawidłowe ustawienie kosza | popraw klucz wskazany w błędzie |
| `E_IO` | nie można odczytać katalogu kosza | sprawdź uprawnienia katalogu kosza |

## Powiązane {#related}

`trash.limits`, `trash.space`, `trash.purge`, `history`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
