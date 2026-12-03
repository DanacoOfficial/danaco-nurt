---
title: Dziennik i cofanie
order: 7
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/journal.md -->
<!-- Responsibility:   Documents Journal and undo. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.5, 2026-12-03 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Dziennik i cofanie {#journal-and-undo}

Dziennik zapisuje każdą operację zmieniającą pliki wraz z poprzednią zawartością, której potrzebuje cofnięcie (undo). Kontrakt znajduje się w [specyfikacji](../../spec/journal.md).

## Polecenia {#commands}

| Polecenie | Funkcja |
|---|---|
| `history` | wypisuje operacje; filtruje według stanu, ścieżki i zakresu |
| `undo` | cofa jedną operację, operacje od wskazanego punktu, operacje sesji lub zadania albo zmiany podanych plików |
| `session.changes` | wypisuje pliki zmienione przez sesję, z dodanymi i usuniętymi wierszami i jedną różnicą na plik |
| `session.mark` | nazywa punkt dziennika, tak aby operacje po nim tworzyły zadanie |
| `redo` | stosuje ponownie cofniętą operację |
| `journal.status` | pokazuje, czy dziennik jest włączony i co zawiera |
| `journal.space` | pokazuje wolne miejsce i miejsce zajmowane przez dziennik |
| `journal.limits` | ustawia retencję dla sesji lub użytkownika |
| `journal.pin` | zachowuje wpis ponad limity retencji |
| `journal.purge` | usuwa wpisy |

```nurt example
history limit: 5
```

## Stany wpisów {#entry-states}

| Stan | Znaczenie |
|---|---|
| `available` | wpis można cofnąć |
| `partial` | część zachowanej zawartości zwolniono, aby odzyskać miejsce na dysku |
| `expired` | wpis opuścił okno retencji |
| `undone` | wpis został cofnięty |

## Konflikty cofnięcia {#undo-conflicts}

Gdy plik zmienił się po operacji, `undo` zgłasza `E_JOURNAL_CONFLICT` z plikiem i skrótami. Parametr `on_conflict` wybiera `force`, `include_later`, `partial` lub `abort`; wartość domyślna `report` niczego nie zmienia.

```nurt example
undo 18 on_conflict: include_later
```

## Retencja {#retention}

Wartości domyślne zachowują ostatnie 30 operacji oraz operacje z ostatnich 30 minut. Klucze `journal.max_ops`, `journal.max_age` i `journal.max_size` zmieniają limity; zobacz [Konfiguracja](configuration.md). Operacja, której poprzednia zawartość nie została zachowana, jest zgłaszana jako `irreversible` wraz z przyczyną.

Limity kroków i wieku dotyczą operacji sesji, która się zakończyła. Sesja się zakończyła, gdy przez `journal.session_idle` (domyślnie 4 godziny) nie wykonała żadnej operacji; do tego czasu wszystkie jej operacje pozostają możliwe do cofnięcia, niezależnie od liczby i wieku. Budżet rozmiaru i potrzeba wolnego miejsca dotyczą każdej operacji: gdy wolumin potrzebuje miejsca, dziennik zwalnia zawartość jak dotąd, nigdy nie odrzuca operacji i zgłasza ją jako `irreversible`.

Przebieg wygaszania, który działa przy uruchomieniu programu, odczytuje każdy wpis dziennika, także wpisy innych kont współdzielących wolumin, więc nie jest powtarzany przez 60 sekund po poprzednim przebiegu. Jest powtarzany wcześniej, gdy maszynę uruchomiono ponownie, gdy konto wykonało operację albo gdy zmieniły się ustawienia retencji. `journal.limits`, `journal.pin`, `journal.purge` i usługa miejsca nie czekają na ten odstęp. Operacja może więc przeżyć swój limit wieku nawet o 60 sekund, a wpisy dodawane przez inne konta mogą w tym czasie przekraczać budżet rozmiaru.

## Sesja i zadanie {#a-session-and-a-task}

`session.changes` wypisuje w jednym wywołaniu to, co zmieniła bieżąca sesja, `session.mark` nazywa początek zadania, a `undo session: true` lub `undo since: "name"` odwraca całą sesję lub zadanie jako jedną operację, którą `redo` może przywrócić. `undo` z `preview: true` wypisuje najpierw, które pliki wrócą do jakiego stanu, których operacji nie można przywrócić i dlaczego oraz które pliki zmieniły się po sesji.

```nurt example
session.mark "refactor-config"
```

```nurt example
session.changes since: "refactor-config" diff: true
```

```nurt example
undo since: "refactor-config" preview: true
```

## Gdy dziennik nie może zachować poprzedniej zawartości {#when-the-journal-cannot-keep-the-previous-content}

Awaria dziennika nigdy nie odrzuca ani nie przerywa operacji. Zanim operacja zmieni cel, Nurt zachowuje poprzednią zawartość w pierwszym z tych miejsc, które ją przyjmie:

1. dziennik woluminu celu (klon, kopia, przeniesienie albo manifest wpisu);
2. inne miejsce na tym samym woluminie (`.nurt-rescue` obok katalogu dziennika woluminu, a następnie obok celu), pomijane, gdy na woluminie brakuje miejsca;
3. katalog stanu konta;
4. inny wolumin z dziennikiem;
5. wynik operacji, dla plików do 64 KiB (godny uwagi skutek `previous_content_relocated` zawiera zawartość jako zapis szesnastkowy);
6. plik obok wyniku, gdy host ustawia katalog wyników;
7. pamięć procesu (`memory:<id>` w godnym uwagi skutku).

Zawartość zachowana w pliku w miejscach od 2 do 4 jest wskazana przez wpis dziennika, więc `undo` przywraca ją jak każdą inną zawartość, a cel nie jest nieodwracalny. Plik jest usuwany, gdy wpis wygasa lub jest czyszczony oraz gdy operacja jest wycofywana.

Dopiero gdy żadne miejsce nie przyjmuje zawartości, operacja jest wykonywana bez żadnej kopii. Cel zachowuje znacznik `irreversible`, a raport zawiera pełny alarm w `detail` znacznika: że operacji nie można cofnąć, dlaczego, oraz każde miejsce, które wypróbowano, wraz z przyczyną, na przykład `no space left`. Zawartość zachowana w wyniku, w pliku obok wyniku lub w pamięci znajduje się poza jakimkolwiek wpisem dziennika: alarm mówi, gdzie jest, a `undo` jej nie przywraca.

Znacznik, który wynika z decyzji (wyłączony dziennik, wolumin sieciowy, operacja większa niż limit wpisu, plik specjalny), nie jest awarią dziennika. Żadne inne miejsce nie jest wypróbowywane, a alarm to stwierdza.

Brak miejsca dla dziennika nigdy nie odrzuca operacji, niezależnie od tego, na którym kroku zmiany wystąpi: przy kopiowaniu poprzedniej zawartości, przy przeniesieniu poprzedniego pliku lub zastąpionego celu do wpisu dziennika oraz przy zatwierdzaniu wpisu. Zawartość jest zachowywana w pierwszym miejscu z powyższej listy, które ją przyjmie; w przeciwnym razie cel otrzymuje znacznik `irreversible` wraz z alarmem, a operacja jest wykonywana.

Zmiana, która zastępuje zawartość istniejącego pliku, zapisuje nową zawartość do pliku tymczasowego obok niego i go podmienia, co wymaga na woluminie celu miejsca na całą nową zawartość. Gdy na tym woluminie brakuje miejsca, a nowa zawartość nie powiększa pliku (obcięcie, krótszy tekst, nadpisanie co najwyżej tego samego rozmiaru, kopia pliku, który nie jest większy), Nurt zapisuje zawartość w samym pliku jako ostatni krok, po zachowaniu poprzedniej zawartości w pierwszym miejscu listy, które ją przyjmie, dzięki czemu zmiana nie wymaga żadnego miejsca. Zmiana, która powiększa plik ponad miejsce jego własnego woluminu, kończy się błędem `E_NO_SPACE` przed jakąkolwiek zmianą: brakuje miejsca w samym celu, co nie jest brakiem miejsca dla dziennika. Zapis, który przesyła zawartość przez plik pośredni (duże wejście `write`, `compress`, `extract`), nadal wymaga miejsca obok celu.

## Niedostępne woluminy {#unreachable-volumes}

Wolumin zapisany dla dziennika może być niedostępny: odmontowany zasób albo zablokowany serwer NFS lub SMB. Nie blokuje to uruchomienia. Nurt odpytuje każdy zapisany wolumin przez najwyżej `space.volume_probe_ms` milisekund łącznie (domyślnie `1500`). Wolumin, który nie odpowiada w tym czasie albo zawodzi, jest pomijany do końca sesji, a Nurt zgłasza to raz w krótkiej notatce, a nie jako błąd. Pozostałe woluminy działają jak zwykle, a zmiana na pominiętym woluminie jest wykonywana bez zachowania. Operacja, której cel leży na pominiętym woluminie, kończy się błędem `E_TIMEOUT` lub `E_IO` i informuje o konieczności zamontowania woluminu lub sprawdzenia zasobu. Wolumin pozostaje zapisany: Nurt odpytuje go ponownie przy następnym uruchomieniu i po minucie. Odzyskiwanie dziennika również nie czeka na pominięty wolumin. Notatka jest wypisywana raz na strumieniu błędów, także z `--verbosity quiet`, a `nurt doctor` wymienia pominięte woluminy. Program, który zmienia ścieżkę wskazaną z nazwy na pominiętym woluminie, kończy się niepowodzeniem przed uruchomieniem; ścieżka obliczana dopiero w trakcie działania programu nie jest sprawdzana z wyprzedzeniem.

## Odporność na awarię {#crash-safety}

Operacja na wielu celach jest jednym wpisem dziennika. Po utracie zasilania krok odzyskiwania wycofuje wpis, który nie został zatwierdzony.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
