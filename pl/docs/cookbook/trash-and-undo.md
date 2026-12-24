---
category: trash-and-undo
title: Kosz, cofanie i bezpieczeństwo
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/cookbook/trash-and-undo.md -->
<!-- Responsibility:   Documents Log, undo and safety. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
<a id="trash-undo-and-safety"></a>

# Kosz, cofanie i bezpieczeństwo

<a id="show-the-history-of-operations"></a>

## Wyświetlanie historii operacji

Pokaż pięć ostatnich operacji kosza.

```nurt example
history limit: 5
```

```text expected
id
```

<a id="undo-an-operation"></a>

## Cofnięcie operacji

Cofnij jedną operację według jej numeru.

```nurt example
undo 18
```

```text expected
18
```

<a id="undo-with-later-changes-included"></a>

## Cofnięcie z uwzględnieniem późniejszych zmian

Cofnij operację wraz z późniejszymi operacjami, które dotknęły tych samych plików.

```nurt example
undo 18 on_conflict: include_later
```

```text expected
18
```

<a id="undo-the-changes-of-one-file"></a>

## Cofnięcie zmian jednego pliku

Cofnij zmiany jednego pliku dokonane od danej operacji.

```nurt example
undo file: "/home/user/app/src/a.go" since: 18
```

```text expected
/home/user/app/src/a.go
```

<a id="redo-an-undone-operation"></a>

## Ponowienie cofniętej operacji

Zastosuj ponownie cofniętą operację.

```nurt example
redo 18
```

```text expected
18
```

<a id="show-the-details-of-an-operation"></a>

## Wyświetlanie szczegółów operacji

Pokaż pliki jednej operacji.

```nurt example
history 18 details: true
```

```text expected
18
```

<a id="find-the-operations-that-touched-a-path"></a>

## Wyszukiwanie operacji, które dotknęły ścieżki

Pokaż operacje, które zmieniły ścieżkę.

```nurt example
history path: "/home/user/app/src/a.go"
```

```text expected
/home/user/app/src/a.go
```

<a id="pin-an-operation"></a>

## Przypięcie operacji

Zachowaj operację w koszu przez 24 godziny.

```nurt example
trash.pin 18 until: 24h
```

```text expected
18
```

<a id="show-the-space-of-the-trash"></a>

## Wyświetlanie miejsca kosza

Pokaż wolne miejsce oraz miejsce zajęte przez kosz woluminu.

```nurt example
trash.space
```

```text expected
free
```

<a id="show-the-state-of-the-trash"></a>

## Wyświetlanie stanu kosza

Pokaż, czy kosz jest włączony i ile operacji zawiera.

```nurt example
log.status
```

```text expected
log
```

<a id="set-the-retention-limits"></a>

## Ustawienie limitów przechowywania

Zachowaj ostatnie 100 operacji sesji.

```nurt example
trash.limits steps: 100
```

```text expected
100
```

<a id="purge-expired-entries"></a>

## Usunięcie wygasłych wpisów

Usuń z kosza wpisy do danej operacji włącznie.

```nurt example
trash.purge up_to: 17
```

```text expected
17
```

<a id="guard-a-change-with-a-count"></a>

## Zabezpieczenie zmiany licznikiem

Zatrzymaj się przed jakąkolwiek zmianą, gdy polecenie obejmuje więcej plików, niż oczekiwano.

```nurt example
find "/home/user/app/build" glob: "**/*.o" |> assert count: 12 |> remove
```

```text expected
E_ASSERT
```

<a id="check-a-change-with-a-build"></a>

## Weryfikacja zmiany budowaniem

Uruchom budowanie po zmianie i wycofaj ją, gdy budowanie zakończy się błędem.

```nurt example
search /oldName\(/ "/home/user/app/src" glob: "**/*.go" |> replace "newName(" |> verify (run ["go", "build", "./..."] cwd: "/home/user/app" |> assert exit_code: 0)
```

```text expected
newName
```

<a id="list-the-operations-that-were-only-partly-undoable"></a>

## Wyświetlanie operacji cofalnych tylko częściowo

Wyświetl operacje, których zmiany są w koszu zachowane tylko częściowo.

```nurt example
history state: partial limit: 10
```

```text expected
partial
```

<a id="list-the-operations-that-were-undone"></a>

## Wyświetlanie operacji, które zostały cofnięte

Wyświetl operacje, które zostały cofnięte i można je ponowić.

```nurt example
history state: undone
```

```text expected
undone
```

<a id="list-the-operations-that-removed-files"></a>

## Wyświetlanie operacji, które usunęły pliki

Wyświetl operacje, które usunęły co najmniej jeden plik.

```nurt example
history deleted: true limit: 20
```

```text expected
id
```

<a id="undo-every-operation-back-to-a-point"></a>

## Cofnięcie wszystkich operacji do danego punktu

Cofnij wszystkie operacje nowsze niż operacja 12, od najnowszej, w jednej transakcji.

```nurt example
undo to: 12
```

```text expected
12
```

<a id="undo-operations-of-all-sessions"></a>

## Cofnięcie operacji wszystkich sesji

Cofnij operacje wszystkich sesji nowsze niż operacja 12.

```nurt example
undo to: 12 all_sessions: true
```

```text expected
12
```

<a id="undo-what-is-possible-and-report-the-rest"></a>

## Cofnięcie tego, co możliwe, i zgłoszenie reszty

Cofnij pliki operacji, których nie dotykają późniejsze zmiany, a pozostałe zgłoś.

```nurt example
undo 18 on_conflict: partial
```

```text expected
18
```

<a id="cancel-an-undo-on-conflict"></a>

## Anulowanie cofnięcia przy konflikcie

Pozostaw wszystkie pliki bez zmian, gdy późniejsza zmiana dotyka pliku operacji.

```nurt example
undo 18 on_conflict: abort
```

```text expected
18
```

<a id="undo-the-changes-of-a-file-made-in-the-last-hour"></a>

## Cofnięcie zmian pliku z ostatniej godziny

Przywróć jeden plik do stanu sprzed godziny.

```nurt example
undo file: "/home/user/app/src/a.go" since: ago(1h)
```

```text expected
/home/user/app/src/a.go
```

<a id="release-a-pinned-operation"></a>

## Zwolnienie przypiętej operacji

Pozwól koszowi zwolnić operację, która była przypięta.

```nurt example
trash.pin 18 release: true
```

```text expected
18
```

<a id="limit-the-age-of-the-trash-for-the-account"></a>

## Ograniczenie wieku kosza dla konta

Zachowaj operacje z ostatnich siedmiu dni dla bieżącego konta.

```nurt example
trash.limits age: 7d scope: user
```

```text expected
7d
```

<a id="guard-a-replacement-with-a-file-count"></a>

## Zabezpieczenie zastąpienia liczbą plików

Zatrzymaj się przed zastąpieniem, gdy wyszukiwanie znajdzie więcej niż pięć plików.

```nurt example
search /legacyApi/ "/home/user/app/src" |> assert paths: 1..5 |> replace "currentApi"
```

```text expected
E_ASSERT
```

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
