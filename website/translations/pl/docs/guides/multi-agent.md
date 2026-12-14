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
<!-- Version:          0.1.10, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# wielu agentów {#multi-agent}

## Etag {#the-etag}

Każdy odczyt pliku zawiera `etag`, wartość identyfikującą jego zawartość. Zmiana pliku jest stosowana tylko wtedy, gdy plik nadal ma zawartość, która została odczytana. `read` i `info` zwracają `etag` w swoich rekordach, a polecenie zmieniające sprawdza go przed zapisem.

```nurt
info "/srv/app/config.toml"
```

## Zapisy warunkowe {#conditional-writes}

Parametr `if_match` czyni sprawdzenie jawnym: zmiana jest stosowana tylko wtedy, gdy plik ma podany `etag`. Przyjmują go `write`, `replace`, `insert`, `edit`, `set` i `patch`. Bez `if_match` sprawdzenie używa stanu, który odczytało to samo wywołanie.

`if_match` przyjmuje `etag` dokładnie w postaci, w jakiej zwracają go `info`, `lines`, `read` i raporty: `<rozmiar>-<modyfikacja>-<wolumin>-<id niskie>-<id wysokie>` szesnastkowo, z dopiskiem `-sha256:<hex>`, gdy rekord zawiera skrót zawartości. Przyjmowany jest także sam skrót zawartości, `sha256:<hex>`, oraz jego pierwsze cyfry, co najmniej 8, z `sha256:` albo bez, tak jak raporty pokazują skrót (`4fdbc441`).

```nurt
write "/srv/app/config.toml" "mode = 1\n" mode: overwrite if_match: "4b-18edd1e4af13e777-905-5e06f99-0"
```

## Nieaktualna zawartość {#stale-content}

Zmiana pliku, który inna sesja zmodyfikowała po jego odczytaniu, kończy się błędem `E_STALE` i pozostawia plik bez zmian. Błąd wskazuje ścieżkę i bieżący `etag` w postaci podanego `if_match`, a jego `fix` jest wywołaniem z tym `etag`. Środkiem zaradczym jest ponowny odczyt pliku, ocena, czy zmiana nadal ma zastosowanie, i wysłanie zmiany z nowym `etag`.

## Ponawianie {#retrying}

Odczyt następujący po `E_STALE` zwraca bieżącą zawartość. `read` z parametrem `unchanged_since` nie zwraca niczego, gdy plik nie zmienił się od podanego `etag`, co czyni powtarzane sprawdzanie tanim. Program, który zmienia kilka plików, zatrzymuje się na pierwszym konflikcie, zanim jakikolwiek plik zostanie zapisany.

```nurt
read "/srv/app/config.toml" unchanged_since: "a41f9c"
```

## Sesje i dziennik {#sessions-and-the-log}

Parametr wywołania `session` nazywa sesję wywołania. Dziennik rejestruje sesję każdej operacji, a `history` wyświetla operacje wszystkich sesji; `undo` cofa wyłącznie operacje bieżącej sesji, chyba że podano `all_sessions: true`. Cofnięcie operacji, której pliki zostały zmienione przez inną sesję, zgłasza konflikt zamiast odrzucać cudzą zmianę; zob. przewodnik `trash-undo`.

```nurt
history limit: 20
```

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
