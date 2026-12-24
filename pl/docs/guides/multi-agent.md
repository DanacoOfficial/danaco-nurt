---
name: multi-agent
description: Kilku agentów lub kilka sesji zmieniających te same pliki bez wzajemnego nadpisywania.
commands: [read, info, write, replace, edit, set, history, undo]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/multi-agent.md -->
<!-- Responsibility:   Guide: several agents or sessions changing the same files without overwriting each other. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="multi-agent"></a>

# wielu agentów

<a id="the-etag"></a>

## Etag

Każdy odczyt pliku zawiera `etag`, wartość identyfikującą jego zawartość. Zmiana pliku jest stosowana tylko wtedy, gdy plik nadal ma zawartość, która została odczytana. `read` i `info` zwracają `etag` w swoich rekordach, a polecenie zmieniające sprawdza go przed zapisem.

```nurt
info "/srv/app/config.toml"
```

<a id="conditional-writes"></a>

## Zapisy warunkowe

Parametr `if_match` czyni sprawdzenie jawnym: zmiana jest stosowana tylko wtedy, gdy plik ma podany `etag`. Przyjmują go `write`, `replace`, `insert`, `edit`, `set` i `patch`. Bez `if_match` sprawdzenie używa stanu, który odczytało to samo wywołanie.

`if_match` przyjmuje `etag` dokładnie w postaci, w jakiej zwracają go `info`, `lines`, `read` i raporty: `<rozmiar>-<modyfikacja>-<wolumin>-<id niskie>-<id wysokie>` szesnastkowo, z dopiskiem `-sha256:<hex>`, gdy rekord zawiera skrót zawartości. Przyjmowany jest także sam skrót zawartości, `sha256:<hex>`, oraz jego pierwsze cyfry, co najmniej 8, z `sha256:` albo bez, tak jak raporty pokazują skrót (`4fdbc441`).

```nurt
write "/srv/app/config.toml" "mode = 1\n" mode: overwrite if_match: "4b-18edd1e4af13e777-905-5e06f99-0"
```

<a id="stale-content"></a>

## Nieaktualna zawartość

Zmiana pliku, który inna sesja zmodyfikowała po jego odczytaniu, kończy się błędem `E_STALE` i pozostawia plik bez zmian. Błąd wskazuje ścieżkę i bieżący `etag` w postaci podanego `if_match`, a jego `fix` jest wywołaniem z tym `etag`. Środkiem zaradczym jest ponowny odczyt pliku, ocena, czy zmiana nadal ma zastosowanie, i wysłanie zmiany z nowym `etag`.

<a id="retrying"></a>

## Ponawianie

Odczyt następujący po `E_STALE` zwraca bieżącą zawartość. `read` z parametrem `unchanged_since` nie zwraca niczego, gdy plik nie zmienił się od podanego `etag`, co czyni powtarzane sprawdzanie tanim. Program, który zmienia kilka plików, zatrzymuje się na pierwszym konflikcie, zanim jakikolwiek plik zostanie zapisany.

```nurt
read "/srv/app/config.toml" unchanged_since: "a41f9c"
```

<a id="sessions-and-the-log"></a>

## Sesje i dziennik

Parametr wywołania `session` nazywa sesję wywołania. Dziennik rejestruje sesję każdej operacji, a `history` wyświetla wyłącznie operacje bieżącej sesji, a `history all_sessions: true` operacje wszystkich sesji (`agent` wybiera jedną nazwaną sesję); `undo` cofa wyłącznie operacje bieżącej sesji, chyba że podano `all_sessions: true`. Cofnięcie operacji, której pliki zostały zmienione przez inną sesję, zgłasza konflikt zamiast odrzucać cudzą zmianę; zob. przewodnik `trash-undo`.

```nurt
history limit: 20
```

<a id="trying-a-change-in-a-layer"></a>

## Próba zmiany w warstwie

W systemie Linux agent może uruchomić nieznany instalator lub budowanie w warstwie kopiowania przy zapisie, zanim dotknie plików innych sesji. Warstwa należy do sesji, która ją utworzyła; `sandbox.list` pokazuje warstwy sesji, a `all_sessions: true` warstwy każdej sesji konta.

| Krok | Wywołanie |
|---|---|
| próba programu bez zachowania czegokolwiek | `run ["make", "install"] cwd: "/srv/app" sandbox: true sandbox_exit: discard` |
| zatwierdzenie wybranych zmian jako jednego wpisu dziennika, który odwraca `undo` | `sandbox.commit "sb3" paths: ["/srv/app"]` |
| odrzucenie niepotrzebnej warstwy | `sandbox.discard "sb3"` |

Zatwierdzenie porównuje każdy wpis z bieżącym stanem plików, więc plik, który inna sesja zmieniła po uruchomieniu, jest konfliktem (`changed_in_system`) i nie zostaje nadpisany bez `on_conflict: overwrite`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
