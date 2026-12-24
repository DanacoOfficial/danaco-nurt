---
name: trash-undo
description: Naprawianie pomyłki za pomocą kosza: historia, cofnięcie, ponowienie, limity i miejsce.
commands: [history, undo, redo, log.status, trash.space, trash.limits, trash.pin, trash.purge]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/trash-undo.md -->
<!-- Responsibility:   Guide: repairing a mistake with the trash: history, undo, redo, limits and space. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="trash-undo"></a>

# kosz i cofnięcie

<a id="the-trash"></a>

## Kosz

Każda zmiana plików, wartości dostawców lub stanu repozytorium jest rejestrowana wraz z poprzednim stanem. `history` wyświetla operacje, od najnowszej, wraz z ich stanem: `available`, `partial`, `expired` lub `undone`. `limit`, `since`, `before` i `path` zawężają listę.

```nurt
history limit: 10
history path: "/srv/app/main.go"
```

<a id="undoing-and-redoing"></a>

## Cofanie i ponawianie

`undo` cofa najnowszą operację sesji, którą można jeszcze cofnąć, albo operację wskazaną parametrem `id`. `to` i `since` cofają kilka operacji, od najnowszej, a `paths` przywraca tylko wskazane ścieżki operacji. `redo` stosuje cofniętą operację ponownie. Cofnięcie naprawia pomyłkę widoczną w wyniku; sprawdzenie przez `preview: true` lub `assert` przed zmianą nadal jest bezpieczniejszym postępowaniem.

```nurt
undo 18 paths: ["/srv/app/main.go"]
redo
```

<a id="conflicts"></a>

## Konflikty

Gdy plik zmienił się po operacji, jej cofnięcie odrzuciłoby późniejszą zmianę. `on_conflict` wybiera zachowanie: `report` zatrzymuje i wyświetla konflikty, `abort` pozostawia wszystko bez zmian, `force` cofa tylko zmiany operacji i zachowuje późniejsze zmiany pliku tekstowego (kończy się błędem z listą nakładających się wierszy, gdy późniejsza zmiana dotyka tych samych wierszy) i nadpisuje każdą inną różnicę, `merge` robi to samo dla plików tekstowych, ale niczego nie nadpisuje i kończy się błędem `E_LOG_CONFLICT` przy każdej różnicy, która nie jest zmianą tekstu, `restore` przywraca cały plik i usuwa późniejsze zmiany, `include_later` cofa także późniejsze operacje, a `partial` przywraca pozostałą część wpisu, z którego część zachowanej treści zwolniono albo już cofnięto; nie pomija konfliktu, dlatego ścieżki bez konfliktu należy wskazać parametrem `paths`. Błąd `E_LOG_CONFLICT` wymienia ścieżki będące w konflikcie.

```nurt
undo on_conflict: partial
```

<a id="partial-and-irreversible-entries"></a>

## Wpisy częściowe i nieodwracalne

Wpis jest `partial`, gdy część jego elementów zwolniono, aby odzyskać miejsce na dysku, albo cofnięto już osobno; pozostałe elementy nadal można cofnąć. `history state: partial` wyświetla takie wpisy, a `undo on_conflict: partial` przywraca pozostałe elementy i wymienia zwolnione w `unavailable`. Skutki poza systemem plików, takie jak uruchomienie usługi lub wypchnięcie do repozytorium zdalnego, są rejestrowane jako nieodwracalne i zgłaszane osobno. Błąd `E_LOG_PARTIAL` oznacza, że wywołanie zażądało całości operacji, której część elementów zwolniono; niczego nie zmieniono.

<a id="kinds-of-files-and-metadata"></a>

## Rodzaje plików i metadane

Cofnięcie i ponowienie przywracają rodzaj wpisu i jego metadane, a nie tylko zawartość. Plik z kilkoma dowiązaniami twardymi odzyskuje zawartość pod usuniętą nazwą i pozostaje jednym plikiem z pozostałymi nazwami. Bity uprawnień, konto i grupa pliku, czas modyfikacji, atrybuty rozszerzone i lista ACL wracają do poprzedniego stanu. Plik rzadki zachowuje dziury. Usunięty potok nazwany, gniazdo lub węzeł urządzenia jest przenoszony do kosza i z powrotem; zmiana zawartości takiego węzła nie jest zachowywana (`special_file`). Dowiązanie symboliczne jest przywracane według tekstu celu, także gdy cel nie istnieje, leży poza drzewem lub tworzy pętlę, a skopiowane lub przeniesione drzewo z dowiązaniami jest przywracane dowiązanie po dowiązaniu, także między woluminami.

Operacja z `privilege: elevated` przechowuje kopie w koszu konta, które o nią poprosiło; kopie należą do tego konta i tylko ono może je odczytać, niezależnie od właściciela pliku. Taką operację cofa `undo <id> privilege: elevated`.

<a id="when-undo-is-not-possible"></a>

## Kiedy cofnięcie nie jest możliwe

Kosz informuje przed zmianą, że nie może zachować poprzedniej zawartości. Zmiana, której poprzednia zawartość przekracza `nurt-trash.max_op_size` albo budżet rozmiaru `nurt-trash.max_size`, gdy `nurt-trash.oversize` ma wartość `skip`, zostaje zatrzymana z błędem `E_APPROVAL_REQUIRED` i planem, którego znacznik nieodwracalności `too_large_for_trash` podaje limit; to samo dotyczy zatrzymanej usługi miejsca. Należy zwiększyć limit poleceniem `trash.limits`, ustawić `nurt-trash.oversize` na `keep` albo powtórzyć program z opcją wywołania `approve: true`, która wykonuje go bez możliwości cofnięcia. Wolumin klasy bez własnego kosza (pamięć, sieć, nośnik wymienny) używa kosza innego woluminu, a gdy żaden wolumin nie ma miejsca na zawartość, kaskada ścieżek zachowania przechowuje ją w pliku wskazanym w wyniku.

Zmiana, która musi zwolnić starsze wpisy, aby zrobić miejsce na własny, wymienia je w znaczniku `trash_entries_expired` wyniku. `history` pokazuje `expires` dla operacji, którą można cofnąć, czyli najwcześniejszy czas jej wygaśnięcia z powodu limitu wieku, oraz `expired_by` (`ops`, `time`, `size`, `space`, `purge` lub `irreversible`) dla operacji wygasłej; `undo` wygasłej operacji kończy się błędem `E_TRASH_EXPIRED`, którego komunikat i szczegół `reasons` podają tę samą przyczynę.

Wolumin tylko do odczytu i wolumin pełny powodują niepowodzenie zmiany, cofnięcia i ponowienia z błędem, który to stwierdza (`E_PERMISSION` lub `E_NO_SPACE`); nic nie ginie, nie pozostaje żaden plik tymczasowy, a operację można powtórzyć, gdy wolumin znów pozwala na zapis lub ma miejsce.

<a id="limits-and-space"></a>

## Limity i miejsce

Wpisy wygasają, gdy limity kosza zostaną przekroczone. `log.status` pokazuje liczbę wpisów, zajęte miejsce, najstarszy wpis i obowiązujące limity. `trash.limits` pokazuje lub zmienia limity, `trash.pin` chroni wpisy przed wygaśnięciem, a `trash.space` zgłasza miejsce zajmowane przez kosz na każdym woluminie. `trash.purge` zwalnia wpisy i zajmowane przez nie miejsce, i nie można go cofnąć.

```nurt
log.status
trash.limits scope: user
trash.space
```

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
