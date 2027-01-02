---
command: undo
group: core
summary: Cofa operacje z kosza, dopóki kosz przechowuje poprzednią treść (domyślnie 24 godziny, nurt-trash.max_age).
since: 0.1.0
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/undo.md -->
<!-- Responsibility:   Documents undo.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# undo

<a id="synopsis"></a>

## Składnia

```text
undo [<id>] [name: value]...
```

<a id="description"></a>

## Opis

`undo` przywraca stan sprzed jednej lub kilku operacji zapisanych w
koszu. Naprawia pomyłkę; nie zastępuje sprawdzenia wyniku operacji, zanim
się na nim oprze.

Operację można cofnąć, dopóki kosz ją przechowuje: domyślnie przez 24 godziny od
operacji (`nurt-trash.max_age`, zmienna `NURT_TRASH_MAX_AGE`), a co najmniej do
zakończenia jej sesji; limit kroków, budżet rozmiaru i potrzeba wolnego miejsca
mogą zakończyć to wcześniej.
`history` pokazuje najwcześniejszy czas w `expires` dla każdej operacji, która
jest jeszcze dostępna. Potem `undo` kończy się błędem `E_TRASH_EXPIRED`.

Dokładnie jedna forma wybiera operacje:

| Forma | Cofane operacje | Zapisany zakres |
|---|---|---|
| brak wyboru | najnowsza dostępna operacja sesji, która sama nie jest cofnięciem; po zmianie w sesji, która niczego nie zmieniła, albo po programie lub skrypcie (`run`, `nurt bash`, `nurt node`) bez wpisu w dzienniku wywołanie kończy się `E_LOG_NOOP`, a jego `fix` podaje wcześniejszą operację z numerem; wywołanie bez sesji bierze najnowszą operację wykonaną bez sesji, a nigdy operację innej sesji | `op` |
| `id` | operacja `id`, wszystkie jej elementy; operacja zbiorcza jest cofana w całości | `op` |
| `to` | każda dostępna operacja nowsza niż `to` w sesji, od najnowszej, jako jedna transakcja | `to` |
| `session` | każda dostępna operacja bieżącej sesji, od najnowszej, jako jedna transakcja | `to` |
| `since` bez `file` | każda dostępna operacja bieżącej sesji po numerze operacji lub po znaczniku, od najnowszej, jako jedna transakcja | `to` |
| `file` | każda dostępna operacja, która zmieniła plik, nowsza niż `since` albo wszystkie, tylko dla tego pliku; plik wraca do stanu sprzed najstarszej z nich | `file` |
| `id` z `paths` | tylko wskazane elementy operacji `id` | `paths` |

Wybierane są tylko operacje wykonane przed wywołaniem. `undo`, które działa dalej
w tle, nigdy nie bierze zmiany wykonanej po jego wywołaniu; gdy taka zmiana
dotyczyła tego samego pliku, cofnięcie kończy się błędem `E_LOG_CONFLICT`.
Domyślny wybór `redo` stosuje tę samą zasadę.

Cofnięcie cofnięcia jest stosowane ponownie za pomocą `redo`; domyślny wybór
nigdy nie wybiera cofnięcia ani `erase`, które niczego nie zachowuje. Operacje innych sesji w zakresie `to` są
pomijane i wymieniane w `skipped`, chyba że `all_sessions` ma wartość true.

`session: true` i `since` bez `file` cofają całą sesję albo zadanie w jednym
wywołaniu. Wybierają operacje sesji wywołania nowsze niż podany punkt (wszystkie
dla `session: true`) i nigdy operacji innej sesji, która jest wymieniana w
`skipped`; `all_sessions` ich nie dotyczy. `since` wskazuje punkt numerem operacji
albo nazwą znacznika ustawionego przez `session.mark`; operacje po znaczniku są
zadaniem. Czas w `since` obowiązuje tylko z `file`. Cofnięcie jest jedną
operacją kosza, więc `redo` przywraca całą sesję lub zadanie; pierwszy wiersz tekstu podaje numer wpisu i wywołanie (`OK undo · 1 file · 3b freed · redo 22240`) i nie podaje `redo`, gdy cofnięcie pozostawiło elementy, których nie mogło przywrócić. Wywołanie bez
sesji kończy się błędem `E_INVALID_VALUE`, ponieważ bez sesji zostałaby wybrana
każda operacja konta.

Z `preview: true` formy `to`, `session` i `since` bez `file` wymieniają każdy
skutek cofnięcia i niczego nie zmieniają: pliki, które wracają do wcześniejszego
stanu, wraz ze stanem, do którego każdy wraca (`changes`), elementy, których nie
można przywrócić, wraz z operacją i przyczyną (`irreversible`, zwolnione dla
miejsca lub nigdy nieprzechowane), różnice między bieżącym stanem a koszem,
z którymi cofnięcie z `on_conflict: report` zakończyłoby się błędem, operacje
innych sesji, które pozostają bez zmian, oraz operacje zakresu, które wygasły.
Rekord wyniku zlicza je w `summary` i wymienia w `after`: `sources`, `conflicts`,
`unavailable`, `skipped` i `expired`. Różnicą jest zmiana pliku po sesji (rodzaj
`modified`, `deleted` lub `created`) albo późniejsza operacja innej sesji na tym
samym pliku (rodzaj `later_entry`).

Podgląd i plan `undo id` podają skrót każdego pliku takiego, jaki jest na dysku w chwili podglądu, więc `hash_before` to skrót pliku teraz, a nie skrót zapisany po operacji. Przy `on_conflict: restore` podgląd wymienia w `warnings` wiersze późniejszych zmian, które przywrócenie usuwa; przy `force` wymienia późniejsze zmiany, których scalenie nie potrafi oddzielić i które odrzuciłyby cofnięcie.

Raporty nazywają operację `op`, natomiast parametr, który ją wybiera, to `id`.
Wywołanie zapisane jako `undo op: N` lub `undo operation: N` jest
poprawiane na `undo id: N` (reguła L06) i wykonywane; poprawka jest
wymieniana w wyniku.

Zanim cokolwiek zostanie zapisane, każdy element całego wyboru jest
porównywany ze stanem zapisanym w koszu po operacji: skrót zawartości,
rodzaj, rozmiar i bity uprawnień, brak usuniętych wpisów, zawartość
zachowana dla nadpisanych i usuniętych plików oraz późniejsze operacje, które
zmieniły te same elementy. Zmiana uprawnień jest porównywana tylko według
rodzaju i bitów uprawnień, a późniejszy zapis, dopisanie lub obcięcie
zawartości pliku nie jest dla niej konfliktem: uprawnienia wracają, a zawartość
zostaje. Późniejsza zmiana uprawnień, usunięcie lub przeniesienie pliku nadal
jest konfliktem. Różnica niczego nie zmienia i nie zużywa numeru
operacji; zamiast tego o dalszym przebiegu decyduje `on_conflict`:

| `on_conflict` | Zachowanie |
|---|---|
| `report` | kończy się błędem `E_LOG_CONFLICT` wymieniającym każdą różnicę; kończy się błędem `E_LOG_PARTIAL`, gdy operacja ma elementy zwolnione dla miejsca |
| `force` | cofa mimo to; bieżąca zawartość każdego elementu jest zachowana w nowym wpisie kosza; różnice są wymienione w `forced`; zwolnione elementy są pomijane jak przy `partial`. W pliku tekstowym, który zmienił się po operacji, cofane są tylko zmiany operacji: wiersze zmienione przez operację wracają do poprzedniego tekstu, a każda późniejsza zmiana zostaje (trójstronne scalenie zawartości sprzed operacji, po niej i bieżącej). Gdy późniejsza zmiana dotyka wiersza zmienionego przez operację, plik jest binarny albo jego zawartość po operacji nie została zachowana (pliki powyżej 64 KiB i wpisy zapisane przed 0.1.5), cofnięcie kończy się błędem `E_LOG_CONFLICT`, wymienia wiersze w `overlaps` i niczego nie zmienia; każda inna różnica (usunięty albo zastąpiony wpis, późniejsza zmiana atrybutów albo nazwy) jest nadpisywana |
| `merge` | scala ściśle: w pliku tekstowym zmienionym po operacji cofane są tylko zmiany operacji, a każda późniejsza zmiana zostaje, jak przy `force`; każda różnica, która nie jest zmianą treści tekstu, kończy się błędem `E_LOG_CONFLICT` (`reason` `not_content_change` albo `later_entry_beyond_content` w `overlaps`) i nic nie jest nadpisywane. Wynik wymienia każdy scalony plik w `merged` z fragmentami cofniętymi (`undone`) i zachowanymi (`kept`) oraz wierszami każdego fragmentu w zawartości po operacji (`base_lines`) i w zawartości scalonej (`result_lines`); podsumowanie liczy `merged_files`, `undone_hunks`, `kept_hunks` i `skipped_hunks`. Gdy `report` kończy się konfliktem, który scalanie rozstrzyga, pierwszy program w `fix` używa `merge` |
| `restore` | jak `force`, ale przywraca cały plik do stanu sprzed operacji, więc późniejsze zmiany pliku są usuwane; plan i podgląd ostrzegają: `restores the whole file; removes later changes: N lines` |
| `include_later` | cofa także, od najnowszej, późniejsze operacje, które zmieniły te same elementy, oraz ich późniejsze operacje, aż nie pozostanie żadna późniejsza zmiana; kończy się błędem `E_TRASH_EXPIRED`, gdy któraś z nich wygasła; z `to` zachowuje się jak `report`, ponieważ zakres jest już cofany od najnowszej |
| `partial` | cofa pozostałe elementy operacji z elementami zwolnionymi dla miejsca i wymienia zwolnione elementy w `unavailable`; różnic `partial` nie rozstrzyga: cofnięcie kończy się błędem `E_LOG_CONFLICT` jak przy `report`, komunikat mówi, że `partial` dotyczy tylko zwolnionych elementów, a podgląd podaje to samo w `warnings`; różnice rozstrzygają `force`, `restore` albo `include_later` |
| `abort` | kończy się błędem `E_LOG_CONFLICT` zgłaszającym tylko liczbę różnic albo błędem `E_LOG_PARTIAL` |

Dwa parametry doprecyzowują scalanie (`on_conflict: merge` albo `force`); przy
innym `on_conflict` kończą się błędem `E_INVALID_VALUE`:

| Parametr | Zachowanie |
|---|---|
| `on_overlap: refuse` | domyślnie: późniejsza zmiana, która dotyka wiersza zmienionego przez operację, kończy cofnięcie błędem `E_LOG_CONFLICT` (`reason` `overlap`, wiersze w `lines`) i nic się nie zmienia |
| `on_overlap: keep_later` | fragmenty operacji, których dotyka późniejsza zmiana, zostają w obecnej postaci (wygrywa zmiana późniejsza), a każdy inny fragment operacji jest cofany; każdy pozostawiony fragment jest wymieniony w `skipped` scalonego pliku z wierszami w zawartości po operacji (`base_lines`) i w zawartości scalonej (`result_lines`) oraz z wierszami, które by przywrócił (`added`) i zastąpił (`removed`). Gdy późniejsze zmiany dotykają wszystkich fragmentów operacji, nic nie zostałoby cofnięte i cofnięcie kończy się błędem `E_LOG_CONFLICT` (`overlap`). Błąd nakładania proponuje najpierw `on_conflict: merge on_overlap: keep_later` |
| `follow_rename: true` | gdy późniejsze operacje zapisane w dzienniku przeniosły albo przemianowały plik (`move`, `rename`), cofnięcie jest scalane w pliku pod nową ścieżką. Plik jest śledzony po zawartości: od skrótu zapisanego po operacji późniejsza zmiana zawartości ścieżki o zgodnym skrócie przed zmianą przesuwa skrót, a zmiana nazwy ścieżki przesuwa ścieżkę (do 16 zmian nazwy). Późniejsze usunięcie, zmiana atrybutów albo niezgodna zawartość kończy łańcuch, a cofnięcie kończy się tak jak bez `follow_rename`. Scalony plik podaje ścieżki w `followed` (`from`, `to`); dawna ścieżka nie jest odtwarzana. Przeniesienie wykonane poza konsolą nie ma wpisu w dzienniku i nie jest śledzone |

Operacja jest w stanie `partial`, gdy niektóre jej elementy zostały zwolnione
w celu odzyskania miejsca na dysku albo zostały cofnięte pojedynczo za pomocą
`file` lub `paths`; elementy nadal zachowane pozostają możliwe do cofnięcia.
Elementy cofnięte pojedynczo są przywracane tylko raz; operacja, której
wszystkie elementy są cofnięte, otrzymuje stan `undone`.

W zakresie `to` lub `file` cofnięcie, którego operacja leży w tym samym
zakresie, znosi ją i żadne z nich nie jest cofane; `redo` takiego cofnięcia
jest cofane.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `id` | `int` | najnowsza operacja | Operacja do cofnięcia. |
| `to` | `int` | brak | Cofa każdą operację nowszą niż ta, od najnowszej, w jednej transakcji. |
| `file` | `path` | brak | Cofa każdą zmianę tego pliku od podanego punktu. |
| `session` | `bool` | `false` | Cofa każdą operację bieżącej sesji, od najnowszej, w jednej transakcji; operacje innych sesji nigdy nie są cofane. |
| `since` | `int \| instant \| text` | brak | Operacja, znacznik lub czas, po którym operacje są cofane: z file zmiany tego pliku, w przeciwnym razie operacje bieżącej sesji; czas obowiązuje tylko z file. |
| `paths` | `list<path>` | brak | Cofa tylko zmiany tych ścieżek w obrębie operacji. |
| `all_sessions` | `bool` | `false` | Obejmuje operacje innych sesji; tylko z to. |
| `on_conflict` | `enum(report\|force\|merge\|restore\|include_later\|partial\|abort)` | `report` | Zachowanie, gdy późniejsze zmiany dotykają tych samych plików: report kończy się błędem E_LOG_CONFLICT albo E_LOG_PARTIAL (elementy zwolnione dla miejsca) i wymienia każdą różnicę; abort kończy się tak samo i zgłasza tylko liczbę różnic; force cofa mimo to, zachowując późniejsze zmiany tekstu, o ile nie dotykają wierszy operacji, i nadpisuje każdą inną różnicę; merge cofa tylko zmiany operacji w tekście zmienionym później, zachowuje późniejsze zmiany i kończy się błędem E_LOG_CONFLICT przy każdej różnicy, która nie jest zmianą tekstu, więc nic nie jest nadpisywane; restore przywraca cały plik do stanu sprzed operacji i usuwa późniejsze zmiany; include_later cofa także późniejsze operacje na tych samych elementach, od najnowszej; partial przywraca pozostałe elementy operacji ze zwolnionymi elementami i nie rozstrzyga różnic. |
| `on_overlap` | `enum(refuse\|keep_later)` | `refuse` | Z on_conflict merge albo force: refuse kończy się błędem E_LOG_CONFLICT, gdy późniejsza zmiana dotyka wierszy operacji; keep_later zostawia te wiersze w obecnej postaci, cofa pozostałe zmiany operacji i wymienia pozostawione wiersze jako skipped. |
| `follow_rename` | `bool` | `false` | Z on_conflict merge albo force: gdy późniejsze operacje zapisane w dzienniku przeniosły albo przemianowały plik, scala cofnięcie w pliku pod nową ścieżką zamiast kończyć się błędem; dawna ścieżka nie jest odtwarzana. |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `effect` |

Podgląd `undo id` i `undo id paths:` wylicza elementy, które cofnięcie
przywróci; pozostałe formy mają podgląd bez elementów.

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `log` |
| Skutek | `local` |
| Odwracalność | `reversible` |
| Implementacja | `builtin` |
| Warunki odwracalności | Cofnięcie można odwrócić za pomocą redo. |

<a id="examples"></a>

## Przykłady

Cofnięcie najnowszej operacji sesji:

```nurt example
undo
```

Cofnięcie operacji 18 wraz z późniejszymi operacjami, które zmieniły te same
pliki:

```nurt example
undo 18 on_conflict: include_later
```

Cofnięcie operacji 14 w pliku edytowanym później, z zachowaniem późniejszych
edycji innych wierszy:

```nurt example
undo 14 on_conflict: merge
```

Cofnięcie pozostałych zmian operacji 14, gdy późniejsza edycja dotknęła
jednego z jej wierszy, z zachowaniem tej edycji:

```nurt example
undo 14 on_conflict: merge on_overlap: keep_later
```

Cofnięcie operacji 9 w pliku, którego nazwę zmieniło późniejsze `move`:

```nurt example
undo 9 on_conflict: merge follow_rename: true
```

Przywrócenie pliku do stanu sprzed operacji 12:

```nurt example
undo file: "/home/user/app/config.toml" since: 12
```

Cofnięcie dwóch elementów usunięcia zbiorczego:

```nurt example
undo 21 paths: ["/home/user/app/a.go", "/home/user/app/b.go"]
```

Cofnięcie wszystkiego, co zrobiono po operacji 30 w tej sesji:

```nurt example
undo to: 30
```

Cofnięcie każdej operacji bieżącej sesji:

```nurt example
undo session: true
```

Cofnięcie zadania, które rozpoczęło się od znacznika `refactor-config`:

```nurt example
undo since: "refactor-config"
```

Wymienienie skutków cofnięcia sesji bez zmieniania czegokolwiek:

```nurt example
undo session: true preview: true
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_LOG_NOOP` | operacja nie istnieje, jest już cofnięta lub nadal trwa, ścieżka nie jest elementem operacji albo nie ma nic do cofnięcia | wylistuj operacje za pomocą `history` |
| `E_INVALID_VALUE` | argumenty mieszają formy: więcej niż jedno z `id`, `to`, `file` i `session`, `since` jako czas bez `file`, `paths` bez `id`, puste `paths` albo `all_sessions` bez `to`; `on_overlap: keep_later` albo `follow_rename` bez `on_conflict: merge` lub `force`; albo wywołanie formy sesji nie ma sesji | użyj jednej formy ze składni i ustaw opcję żądania `session` |
| `E_NOT_FOUND` | `since` wskazuje znacznik, którego sesja nie ma | wylistuj znaczniki za pomocą `session.mark` |
| `E_TRASH_EXPIRED` | operacja wyboru wygasła; nic się nie zmieniło; `expired` je wylicza | wybierz późniejsze operacje |
| `E_LOG_CONFLICT` | elementy zmieniły się po operacji; nic się nie zmieniło; `conflicts` wylicza każdą różnicę ze skrótem oczekiwanym (`expected`) i skrótem bieżącego pliku (`actual`; `actual` jest puste tylko wtedy, gdy pod ścieżką nic nie istnieje albo nie jest to plik). Przy `on_conflict: force` albo `merge` `overlaps` wymienia pliki, w których późniejsze zmiany dotykają zmian operacji (wiersze bieżącego pliku w `lines`) albo których nie da się scalić (`reason`: `overlap`, `not_text`, `content_not_kept`, `several_operations`, gdy plik zmienił się między dwiema operacjami wyboru, które go zmieniły, `encoding_mismatch`, gdy zawartość przed, po i teraz ma różne kodowania albo znaczniki kolejności bajtów, `eol_conflict`, gdy operacja zmieniła wyłącznie końce wierszy); przy `merge` także różnice, które nie są zmianą tekstu (`not_content_change` z rodzajem w `difference`, `later_entry_beyond_content` z operacją w `later`) | użyj jednego z programów w `fix` albo `on_conflict: merge`, `force`, `restore` lub `include_later` |
| `E_LOG_PARTIAL` | elementy operacji zostały zwolnione dla miejsca; nic się nie zmieniło | `on_conflict: partial` |
| `E_TRASH_CORRUPT` | operacja nie przeszła kontroli integralności; jej dane są zachowane do ratowania | `nurt trash salvage` |
| `E_UNSUPPORTED` | kosz nie może przywrócić elementu (jego poprzedni stan nie został zachowany albo jest to zmiana nazwy klucza dostawcy); nic się nie zmieniło | przywróć element z danych wymienionych przez `history N details: true` albo cofnij pozostałe elementy za pomocą `paths` |
| `E_STALE` | element zmienił się podczas cofania; cofnięcie zostało wycofane | powtórz cofnięcie |
| `E_ROLLBACK_FAILED` | cofnięcie, które zawiodło, nie mogło przywrócić każdego elementu; `failed` je wylicza | przywróć wymienione ścieżki |

<a id="related"></a>

## Powiązane

`redo`, `history`, `session.mark`, `session.changes`, `trash.pin`, `log.status`, `help skill: "trash-undo"`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
