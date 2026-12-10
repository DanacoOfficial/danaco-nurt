---
title: Raport skutków
order: 6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/effect-report.md -->
<!-- Responsibility:   Documents Effect report. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.9, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Raport skutków {#effect-report}

Każde uruchomienie zwraca opis skutku, a nie tylko informację, że coś się wykonało. Format to `nurt-report/1`; schemat i pełna lista pól znajdują się w [specyfikacji](../../spec/report.md).

## Status {#status}

| Status | Znaczenie |
|---|---|
| `ok` | program się wykonał i skutek został zastosowany |
| `planned` | podgląd obliczył cele i skutek; nic się nie zmieniło |
| `partial` | skutek zastosowano do części celów; `irreversible` lub `error` wymienia pozostałe |
| `failed` | program zakończył się niepowodzeniem; opisuje je element `error` |

## Pola {#fields}

| Pole | Zawartość |
|---|---|
| `op` | numer wpisu logu operacji; nieobecne dla programów odczytujących i podglądów |
| `targets` | liczba plików, katalogów i bajtów, których dotknął program |
| `changes` | zmienione cele na bieżącej stronie |
| `notable` | nietypowe skutki, takie jak `mass_delete`, `size_shrunk` lub `nothing_matched` |
| `irreversible` | skutki, których cofnięcie (undo) nie może odwrócić |
| `records` | wynik programu odczytującego: typ rekordu, liczba dopasowań i wierszy |
| `error` | kod, komunikat, etap, pozycja i korekty programu zakończonego niepowodzeniem |

## Szczegółowość i stronicowanie {#verbosity-and-paging}

Parametr wywołania `verbosity` wybiera `quiet`, `normal` lub `detailed`. `limit` ustawia liczbę rekordów lub zmian na stronie, a `cursor` odczytuje następną stronę; ponowny odczyt strony nigdy nie uruchamia ponownie programu zmieniającego. Odpowiedź, która pomija wiersze, rekordy lub końcówki długich wierszy, zawiera pole `continuation`, a pierwszy wiersz jej tekstu kończy się `more: next`; polecenie `next` zwraca następną część (`next 200`, `next all`, `next full`). `format` wybiera `text`, `json`, `markdown` lub `compact`.

## Operacje na wielu celach {#operations-on-many-targets}

Operacja z 200 lub większą liczbą celów jest operacją masową. Opis pokazuje rozszerzenia, pierwszy i ostatni cel oraz nietypowe skutki, a pełna lista jest dostępna przez kursor.

## Duże zmiany wymagają zatwierdzenia {#large-changes-need-approval}

Program, który tylko czyta, zwraca swój wynik. Zmiana, która pozostaje poniżej progów, jest stosowana i zgłaszana. Zmiany, które razem osiągają `scope.approve_targets` celów (domyślnie 5000) lub `scope.approve_bytes` bajtów (domyślnie `10gib`) w jednym programie lub skrypcie, nie są stosowane: skutek, który doprowadza sumę do progu, zostaje zatrzymany, a raport ma stan `planned`, wymienia zaplanowane zmiany tego skutku tak jak podgląd i zawiera błąd `E_APPROVAL_REQUIRED` z problemem `approval_required`. Ten skutek niczego nie zmienia, a kosz nie otrzymuje dla niego wpisu. Aby go zastosować, powtórz ten sam program z opcją wywołania `approve: true` (wiersz poleceń `--approve`); `erase` nie podlega tej kontroli i prosi o własne potwierdzenie błędem `E_CONFIRM`.

Rozmiar nie jest jedyną przyczyną zatwierdzenia. Nurt utrzymuje strefę wolną: projekt (`base` wywołania, katalog pliku `.nurt.toml`, `scope.project_roots` użytkownika), katalogi z `scope.free_dirs` i katalog tymczasowy hosta. Wewnątrz niej program działa bez zatwierdzenia poniżej progów. Zapis, usunięcie lub przeniesienie poza nią (katalog systemowy, katalog domowy poza projektem, inny wolumin), polecenie krytyczne (`git.push` z `force` albo `delete`, `disks.format`, `disks.partition`, `directory.remove`, `power.shutdown`), oraz operacja z `privilege: elevated` wymagają zatwierdzenia niezależnie od rozmiaru. Wymaga go także połączenie `http.request` lub `http.download` z adresem lokalnym (pętla zwrotna, prywatny, link-local lub unikalny lokalny), oceniane po adresie, z którym klient się łączy, po rozwiązaniu nazwy i przy każdym przekierowaniu (przyczyna `local address`). Błąd `E_APPROVAL_REQUIRED` podaje strefę i przyczynę w jednym wierszu, na przykład `` needs approval (zone: approval): critical command `git.push`; the change cannot be undone ``, a jego `fix` powtarza ten sam program. Inne polecenie ze skutkiem zewnętrznym lub nieodwracalnym (`git.push` bez `force`, `trash.purge`, `package.install`) działa bez zatwierdzenia, a jego raport oznacza to, czego nie można cofnąć. `scope.zones = false` pozostawia tylko progi; plik projektu nie może zmienić `scope.zones` ani `scope.free_dirs`.

Błąd mówi, jak powtórzyć program z zatwierdzeniem: ustaw dla wywołania zmienną środowiskową `NURT_APPROVE` na `1`. `0` dla któregokolwiek progu wyłącza tę kontrolę, a progi nie są kluczami pliku projektu, więc projekt nie może ich obniżyć. Wywołanie z `preview: true` nigdy nie jest zatrzymywane.

Liczba obejmuje pliki i katalogi pod usuwanym katalogiem, gdy zmiana je zgłasza, a rozmiar celu jest większą z wartości jego rozmiaru przed zmianą i po niej. Kontrola obejmuje zmiany, które zapisuje kosz; nie obejmuje działań, których `undo` nie może odwrócić.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
## Ścieżki chronione {#protected-paths}

Niektóre ścieżki nigdy nie są usuwane, przenoszone ani nadpisywane w całości, niezależnie od zatwierdzenia. Polecenia `remove`, `erase`, `move`, `rename` i `copy` odmawiają ich w planie błędem `E_INVALID_VALUE`; `problem` nazywa kontrolę, `found` i `details.path` zawierają ścieżkę, a nic się nie zmienia. `approve: true` ani `privilege: elevated` nie znoszą odmowy, a błąd nie ma `fix`, bo żaden program powtarzający cel nie jest przyjmowany. Polecenie powłoki, które usuwa lub przenosi taką ścieżkę (`rm -rf /`, `rm -rf /*`, `rm -rf ~`, `rm -rf $HOME`, `rm -rf /etc`, `sudo rm -rf /`), nie jest tłumaczone i kończy się tym samym błędem.

| `problem` | Ścieżka chroniona |
|---|---|
| `root` | Korzeń systemu plików: `/` oraz korzeń każdego dysku w Windows. |
| `home` | Katalog domowy konta i każdy jego katalog nadrzędny; katalog domowy każdego konta (`/root`, `/home/NAME`, `/Users/NAME`, `C:\Users\NAME`). |
| `system_path` | Katalog systemowy oraz, dla katalogów, które zawierają tylko inne katalogi, jego bezpośrednie dzieci. Unix: `/bin /boot /dev /etc /lib /lib32 /lib64 /libx32 /opt /proc /run /sbin /srv /sys /usr /var /home /mnt /media /snap`. macOS dodaje `/System /Library /Applications /Users /private /Volumes`. Windows: `C:\Windows`, `C:\Program Files`, `C:\Program Files (x86)`, `C:\ProgramData`, `C:\Users`. |
| `log` | Katalog stanu produktu i każdy jego katalog nadrzędny, to, co w nim leży, oraz katalog o nazwie `.nurt`, `.nurt.trash`, `nurt.log`, `nurt.trash` lub `.nurt-rescue`. |
| `mount_point` | Korzeń punktu montowania. |

Ochrona obejmuje sam katalog, nie pliki w nim: plik taki jak `/etc/hosts` podlega zwykłym regułom zatwierdzenia opisanym wyżej. `erase`, którego nie można cofnąć, odmawia też wszystkiego, co leży w katalogu systemowym.

Odmowa systemu przy odczycie drzewa katalogów do usunięcia (`E_PERMISSION`) również nie podpowiada `privilege: elevated`: `fix` usunięcia nigdy nie jest usunięciem drzewa z podniesionymi uprawnieniami.

## Miejsce przed zapisem {#space-before-a-write}

Przed pierwszą zmianą skutku Nurt sumuje bajty, które jego zmiany dodają na każdym woluminie, i porównuje sumę z wolnym miejscem woluminu, po uwzględnieniu limitu konta, gdy `space.quota_aware` ma wartość `true`. Zapis, który się nie mieści, kończy się błędem `E_NO_SPACE`, zanim cokolwiek się zmieni; błąd wskazuje wolumin i pierwszy cel oraz podaje liczby w `details`: `needed`, `available` i `missing`, w bajtach.

Zapis, który się mieści, ale pozostawia mniej wolnego miejsca niż `space.warn_below` (domyślnie `1gib`; `0` wyłącza notatkę), jest stosowany, a raport zawiera notatkę `low_space` o wadze `warning`, która pozostaje przy szczegółowości `quiet`. Operację może zatrzymać tylko miejsce na sam zapis; miejsce na poprzednią zawartość w koszu nigdy jej nie zatrzymuje: bez niego operacja jest wykonywana i oznaczana jako nieodwracalna.

Kontrola obejmuje polecenia, które znają rozmiar tego, co zapisują, zanim to zapiszą: `write`, `edit`, `patch`, `convert`, `copy` (nie klon blokowy), `move` między woluminami, `archive.extract` oraz polecenia notatników. `compress`, `decompress`, `archive.create`, `download` i `git.clone` zapisują ilość zależną od kompresji lub strony zdalnej, więc nie są sprawdzane.

Suma liczy przyrost każdego pliku (rozmiar po zmianie minus rozmiar przed nią), więc nadpisanie pliku wymaga tylko różnicy, a usunięcie lub zmniejszenie pliku niczego nie dodaje. Polecenie, które nie deklaruje rozmiaru swojego wyniku, nie jest sprawdzane; zapis sam zgłasza wtedy pełny wolumin.

Miejsce, którego [kosz](trash.md) potrzebuje na zachowanie poprzedniej zawartości, nigdy nie powoduje odmowy. Gdy go brakuje, operacja jest wykonywana, a raport zawiera opisany tam alarm.

## Błędy {#errors}

Błąd ma stały kod. [Kody błędów](../../spec/errors.md) wymieniają kody, etap zgłaszający każdy z nich oraz status interfejsu C.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
