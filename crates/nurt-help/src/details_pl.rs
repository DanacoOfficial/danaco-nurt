// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-help::details_pl
// Responsibility:   Polish texts of the details of notes and irreversible effects.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Polish texts of the details of notes and irreversible effects.
//!
//! The commands write the detail of a note in English. A response in Polish
//! gives it in Polish: the detail is matched against the English templates of
//! [`DETAILS`], whose `{}` stand for the values (paths, names, numbers,
//! programs), and the Polish template puts the values back with `{1}`, `{2}`
//! and so on. A place `{#}` takes only a number (digits, with spaces between
//! groups and a decimal point), so that a short template such as `{#} files`
//! does not take a longer English text. A value that is itself a detail of
//! the table is translated too.
//! A detail joined of parts by `; ` is translated part by part. A detail that
//! no template matches gives `None`.

/// English templates of details and their Polish texts.
pub const DETAILS: &[(&str, &str)] = &[
    // Detection of the changes of a run.
    (
        "changes are detected only in {}; changes elsewhere are not detected and not recorded, so `undo` cannot revert them",
        "zmiany są wykrywane tylko w {1}; zmiany gdzie indziej nie są wykrywane ani zapisywane, więc `undo` ich nie cofnie",
    ),
    (
        "{} directories on other file systems were not entered",
        "pominięte katalogi na innych systemach plików: {1}",
    ),
    (
        "{} unreadable directories were skipped",
        "pominięte nieczytelne katalogi: {1}",
    ),
    (
        "{} is shared with other processes: the changes are those observed there while the program ran, not only those the program made, and the list may hold changes of other processes; narrow `watch` to the working directory of the program",
        "{1} jest współdzielony z innymi procesami: zmiany to te zaobserwowane tam w czasie działania programu, nie tylko wykonane przez program, i lista może zawierać zmiany innych procesów; zawęź `watch` do katalogu roboczego programu",
    ),
    (
        "{} changes by other sessions are not shown",
        "niepokazane zmiany innych sesji: {1}",
    ),
    (
        "changes below names of `run.track_ignore` that existed before the run, such as `.git`, are not recorded in the log and `undo` does not revert them",
        "zmiany pod nazwami z `run.track_ignore`, które istniały przed uruchomieniem, na przykład `.git`, nie są zapisywane w dzienniku i `undo` ich nie cofa",
    ),
    ("the execution was cancelled", "wykonanie zostało anulowane"),
    (
        "the time limit of the run ended",
        "skończył się limit czasu uruchomienia",
    ),
    (
        "it took longer than the time budget of automatic detection",
        "trwało dłużej niż budżet czasu automatycznego wykrywania",
    ),
    (
        "changes made by the program were not detected: the scan after the run stopped because {}",
        "zmiany programu nie zostały wykryte: skanowanie po uruchomieniu zatrzymało się, ponieważ {1}",
    ),
    (
        "automatic change detection skipped: scanning {} took longer than {} s; name the directories the program changes in `watch` or use `track_changes: scan`",
        "automatyczne wykrywanie zmian pominięte: skanowanie {1} trwało dłużej niż {2} s; podaj w `watch` katalogi, które program zmienia, albo użyj `track_changes: scan`",
    ),
    (
        "automatic change detection skipped: the watch scope {} holds more than {} entries; name the directories the program changes in `watch` or use `track_changes: scan`",
        "automatyczne wykrywanie zmian pominięte: zakres obserwacji {1} zawiera więcej niż {2} wpisów; podaj w `watch` katalogi, które program zmienia, albo użyj `track_changes: scan`",
    ),
    (
        "automatic change detection skipped without a scan: the watch scope {} held more than {} entries when it was scanned {} s ago; name the directories the program changes in `watch` or use `track_changes: scan`",
        "automatyczne wykrywanie zmian pominięte bez skanowania: zakres obserwacji {1} zawierał więcej niż {2} wpisów przy skanowaniu {3} s temu; podaj w `watch` katalogi, które program zmienia, albo użyj `track_changes: scan`",
    ),
    (
        "automatic change detection skipped: {} is the file system root, which holds too many entries to scan; name the directories the program changes in `watch` or use `track_changes: scan`",
        "automatyczne wykrywanie zmian pominięte: {1} to korzeń systemu plików, który ma za dużo wpisów do skanowania; podaj w `watch` katalogi, które program zmienia, albo użyj `track_changes: scan`",
    ),
    (
        "automatic change detection skipped",
        "automatyczne wykrywanie zmian pominięte",
    ),
    (
        "the program changes {} outside the watched directories, which are too large or protected to be recorded: the change is not saved and `undo` cannot bring it back",
        "program zmienia {1} poza obserwowanymi katalogami, które są za duże albo chronione, by je zapisać: zmiana nie jest zachowana i `undo` jej nie przywróci",
    ),
    (
        "changes made by the program outside the watched directories are not detected",
        "zmiany programu poza obserwowanymi katalogami nie są wykrywane",
    ),
    // Runs and jobs.
    ("the program ran", "program został uruchomiony"),
    (
        "the program ended by a signal or was stopped",
        "program zakończył się sygnałem albo został zatrzymany",
    ),
    (
        "program {} of the pipe (`{}`) ended with status {}",
        "program {1} potoku (`{2}`) zakończył się kodem {3}",
    ),
    ("exited with code {}", "zakończył się kodem {1}"),
    ("exit code {}", "kod wyjścia {1}"),
    ("exit {}", "kod wyjścia {1}"),
    (
        "exit 0 in {}; {} lines, {} bytes of output",
        "kod wyjścia 0 po {1}; wyjście: wierszy {2}, bajtów {3}",
    ),
    (
        "{} bytes of output beyond run.spool_max were not kept",
        "niezachowane bajty wyjścia ponad run.spool_max: {1}",
    ),
    ("process replaced by {}", "proces zastąpiony przez {1}"),
    ("retry of job {}", "ponowienie zadania {1}"),
    (
        "{} detached from its session",
        "{1} odłączony od swojej sesji",
    ),
    ("signal {} to {}", "sygnał {1} do {2}"),
    ("priority of {}", "priorytet {1}"),
    (
        "the stage changed files directly",
        "etap zmienił pliki bezpośrednio",
    ),
    ("ended by the time limit", "zakończone przez limit czasu"),
    (
        "a check failed without a finding",
        "kontrola zawiodła bez znaleziska",
    ),
    ("not run: {}", "nieuruchomione: {1}"),
    ("{} formatted: {}", "sformatowane ({1}): {2}"),
    (
        "{}: the check ended in a panic",
        "{1}: kontrola zakończyła się awarią programu",
    ),
    (
        "The {} took {}, {}% longer than call {} of the same kind ({}).",
        "{1} trwał {2}, o {3}% dłużej niż wywołanie {4} tego samego rodzaju ({5}).",
    ),
    ("run", "uruchomienie"),
    ("test run", "przebieg testów"),
    ("check", "kontrola"),
    ("next: {}", "dalej: {1}"),
    ("deprecated: shell", "przestarzałe: powłoka"),
    ("use: {}", "zamiast tego: {1}"),
    (
        "use: run [\"program\", \"argument\"] or a command of Nurt",
        "zamiast tego: run [\"program\", \"argument\"] albo polecenie Nurta",
    ),
    (
        "see `help skill: \"bash-migration\"`",
        "zobacz `help skill: \"bash-migration\"`",
    ),
    // Approvals, thresholds and space.
    (
        "the program reaches {} targets and {}, at or above the threshold of {}",
        "program obejmuje {1} celów i {2}, co najmniej próg {3}",
    ),
    ("{}; cannot be undone: {}", "{1}; nie da się cofnąć: {2}"),
    (
        "{} would remain free on `{}`, below the {} of `space.warn_below`",
        "na `{2}` zostałoby wolne {1}, poniżej {3} z `space.warn_below`",
    ),
    ("free space on the volume", "wolne miejsce na woluminie"),
    ("the size budget of the trash", "budżet rozmiaru kosza"),
    ("the limits of the trash", "limity kosza"),
    (
        "operations {} can no longer be undone: this operation needed room in the trash ({}) and released their entries",
        "operacji {1} nie da się już cofnąć: ta operacja potrzebowała miejsca w koszu ({2}) i zwolniła ich wpisy",
    ),
    (
        "the space of {} mounted volumes could not be read",
        "nie udało się odczytać miejsca zamontowanych woluminów: {1}",
    ),
    (
        "raise the limit with trash.limits",
        "podnieś limit przez trash.limits",
    ),
    (
        "raise the limit with trash.limits or set nurt-trash.oversize to keep",
        "podnieś limit przez trash.limits albo ustaw nurt-trash.oversize na keep",
    ),
    // Undo, the log and sessions.
    (
        "the undo would be refused with E_LOG_CONFLICT: {} item(s) differ from the log{}; {}",
        "cofnięcie zostałoby odrzucone z E_LOG_CONFLICT: elementy różne od dziennika: {1}{2}; {3}",
    ),
    (
        "`on_conflict: include_later`, `merge`, `force` or `restore` decide what to do",
        "o dalszym postępowaniu decyduje `on_conflict: include_later`, `merge`, `force` albo `restore`",
    ),
    (
        "`on_conflict: merge`, `force` or `restore` decide what to do",
        "o dalszym postępowaniu decyduje `on_conflict: merge`, `force` albo `restore`",
    ),
    (
        "`{}` cannot be rolled back",
        "`{1}` nie może zostać wycofane",
    ),
    (
        "a part of the construct failed and its changes were rolled back",
        "część konstrukcji zawiodła, a jej zmiany zostały wycofane",
    ),
    (
        "a part of the construct failed and some changes could not be restored",
        "część konstrukcji zawiodła i części zmian nie udało się przywrócić",
    ),
    (
        "the step continues the state of one operation",
        "krok kontynuuje stan jednej operacji",
    ),
    (
        "`{}` reached its limit after {} iteration(s): {}",
        "`{1}` osiągnęło limit po iteracjach: {2}: {3}",
    ),
    (
        "`{}` ran on {}; the remote engine records its own changes in its own log, undo them there",
        "`{1}` działało na {2}; zdalny silnik zapisuje swoje zmiany we własnym dzienniku, cofnij je tam",
    ),
    (
        "the change deletes the base directory {} of the call; relative paths of later calls of the session have no directory to resolve against, so set `session base:` to another directory",
        "zmiana usuwa katalog bazowy {1} wywołania; ścieżki względne kolejnych wywołań sesji nie mają względem czego się rozwiązywać, więc ustaw `session base:` na inny katalog",
    ),
    (
        "{}; the entry is left out of the list: remove the file {} from the history directory",
        "{1}; wpis pominięto na liście: usuń plik {2} z katalogu historii",
    ),
    (
        "{}: {} entries, {} bytes; own session {}, other sessions {}, other accounts {}; the entries are removed for good and these operations can no longer be undone",
        "{1}: wpisów {2}, bajtów {3}; własna sesja {4}, inne sesje {5}, inne konta {6}; wpisy są usuwane na stałe i tych operacji nie da się już cofnąć",
    ),
    (
        "no continuation is kept: {}; the rest cannot be read with `next`; fix: narrow the query (a narrower `path` or `glob`, `filter`, `first N`, or fewer fields with `select`) or raise `continuation.max_size`",
        "kontynuacja nie jest zachowana: {1}; reszty nie da się odczytać przez `next`; zawęź zapytanie (węższe `path` albo `glob`, `filter`, `first N` albo mniej pól w `select`) albo podnieś `continuation.max_size`",
    ),
    // Files.
    (
        "the target is outside the project directories",
        "cel leży poza katalogami projektu",
    ),
    (
        "the target is in a system directory",
        "cel leży w katalogu systemowym",
    ),
    (
        "the target is configuration in the home directory",
        "cel jest konfiguracją w katalogu domowym",
    ),
    ("many files were deleted", "usunięto wiele plików"),
    (
        "a directory was deleted with all its content",
        "usunięto katalog z całą zawartością",
    ),
    (
        "existing files were replaced",
        "zastąpiono istniejące pliki",
    ),
    (
        "a file with content is now empty",
        "plik z zawartością jest teraz pusty",
    ),
    (
        "the file became much smaller",
        "plik stał się znacznie mniejszy",
    ),
    (
        "many replacements in one file",
        "wiele zastąpień w jednym pliku",
    ),
    ("the number of targets is high", "liczba celów jest duża"),
    (
        "the program had no targets, so nothing was changed",
        "program nie miał celów, więc nic się nie zmieniło",
    ),
    (
        "the written content is identical to the existing content",
        "zapisana zawartość jest identyczna z istniejącą",
    ),
    (
        "intermediate keys were created",
        "utworzono klucze pośrednie",
    ),
    (
        "the document has a repeated key; the last occurrence was changed",
        "dokument ma powtórzony klucz; zmieniono ostatnie wystąpienie",
    ),
    (
        "the change is visible through every alias of the node",
        "zmiana jest widoczna przez każdy alias węzła",
    ),
    (
        "{} replacements in {} files and `expect` was not given: set `expect: 1` to require a single match",
        "zastąpienia: {1} w plikach: {2}, a `expect` nie podano: ustaw `expect: 1`, aby wymagać jednego dopasowania",
    ),
    (
        "{} replacements and `expect` was not given: set `expect: 1` to require a single match",
        "zastąpienia: {1}, a `expect` nie podano: ustaw `expect: 1`, aby wymagać jednego dopasowania",
    ),
    (
        "skipped {}: the destination already exists and `on_conflict: skip` keeps it",
        "pominięte {1}: cel już istnieje, a `on_conflict: skip` go zachowuje",
    ),
    (
        "an entry name is not valid UTF-8 and was skipped",
        "nazwa wpisu nie jest poprawnym UTF-8 i została pominięta",
    ),
    (
        "entries on another file system below a target were not erased: `one_filesystem` is true",
        "wpisy na innym systemie plików pod celem nie zostały wymazane: `one_filesystem` ma wartość true",
    ),
    (
        "`erase` removes {} permanently at {}: their content is deliberately not kept in the trash or anywhere else, so `undo` cannot bring it back.",
        "`erase` usuwa na stałe {1} w {2}: ich zawartość celowo nie jest zachowywana w koszu ani nigdzie indziej, więc `undo` jej nie przywróci.",
    ),
    (
        "`{}` is a whole name, so only entries of that name were renamed; names that only hold it were kept: {}; rename them with a regex pattern",
        "`{1}` to cała nazwa, więc zmieniono nazwy tylko wpisów o tej nazwie; nazwy, które ją tylko zawierają, zostały: {2}; zmień je wzorcem regex",
    ),
    (
        "the change adds {} to `{}`: {}",
        "zmiana dodaje {1} do `{2}`: {3}",
    ),
    (
        "the syntax pattern does not parse as {}, so the {} files were not searched: {}; write a complete construct of the language or give `language:`",
        "wzorzec składni nie parsuje się jako {1}, więc pliki {2} nie zostały przeszukane: {3}; napisz pełną konstrukcję języka albo podaj `language:`",
    ),
    (
        "files that could not be read as text: {}",
        "pliki, których nie da się odczytać jako tekst: {1}",
    ),
    (
        "{} is not UTF-8 text; change it with `edit`, which keeps other encodings",
        "{1} nie jest tekstem UTF-8; zmień go przez `edit`, które zachowuje inne kodowania",
    ),
    (
        "{} (from the text of the statements)",
        "{1} (z tekstu instrukcji)",
    ),
    ("statement {}: {}", "instrukcja {1}: {2}"),
    (
        "(file named by statement {})",
        "(plik wskazany przez instrukcję {1})",
    ),
    ("stored as {}", "zapisane jako {1}"),
    (
        "call of a native function by {}",
        "wywołanie funkcji natywnej przez {1}",
    ),
    // Code.
    (
        "the file listing stopped at code.index_max_files ({}) files; narrow the search or raise the limit",
        "lista plików zatrzymała się na code.index_max_files ({1}) plików; zawęź wyszukiwanie albo podnieś limit",
    ),
    (
        "the file listing stopped at code.index_max_files ({}) files; narrow `path` or `glob`",
        "lista plików zatrzymała się na code.index_max_files ({1}) plików; zawęź `path` albo `glob`",
    ),
    (
        "the file listing stopped at code.index_max_files ({}) files, so files beyond it were not searched; narrow the rename with `paths` or raise the limit",
        "lista plików zatrzymała się na code.index_max_files ({1}) plików, więc dalsze pliki nie zostały przeszukane; zawęź zmianę nazwy przez `paths` albo podnieś limit",
    ),
    (
        "the symbol index stopped at code.index_max_files ({}) files; narrow `path` or `glob`, or raise the limit",
        "indeks symboli zatrzymał się na code.index_max_files ({1}) plików; zawęź `path` albo `glob` albo podnieś limit",
    ),
    (
        "language servers are not available in this engine; use source: syntax",
        "serwery języka nie są dostępne w tym silniku; użyj source: syntax",
    ),
    (
        "language servers are not available",
        "serwery języka nie są dostępne",
    ),
    (
        "the language server gave no answer, so the result holds syntax diagnostics only and 0 results do not mean that the code is correct: {}",
        "serwer języka nie odpowiedział, więc wynik zawiera tylko diagnostykę składni, a 0 wyników nie znaczy, że kod jest poprawny: {1}",
    ),
    (
        "no project marker (`.git`, `pyproject.toml`, `package.json`, `go.mod` and others) was found above {}, so the language server and the search cover only that directory; pass `root` with the project directory or `paths` to reach files in other directories",
        "nad {1} nie znaleziono znacznika projektu (`.git`, `pyproject.toml`, `package.json`, `go.mod` i innych), więc serwer języka i wyszukiwanie obejmują tylko ten katalog; podaj `root` z katalogiem projektu albo `paths`, aby objąć pliki w innych katalogach",
    ),
    (
        "this engine was opened without language servers, so the rename went by identifiers (confidence: identifier) and can miss references that a server finds; run the call with the `nurt` program, or open the engine with process components",
        "ten silnik otwarto bez serwerów języka, więc zmiana nazwy szła po identyfikatorach (confidence: identifier) i może pominąć odwołania, które znalazłby serwer; uruchom wywołanie programem `nurt` albo otwórz silnik z komponentami procesów",
    ),
    (
        "the language server found nothing to rename at `{}`",
        "serwer języka nie znalazł niczego do zmiany nazwy w `{1}`",
    ),
    (
        "{}; the rename went by identifiers (confidence: identifier)",
        "{1}; zmiana nazwy szła po identyfikatorach (confidence: identifier)",
    ),
    (
        "{} directories could not be read and were not searched; check their permissions",
        "katalogi nieczytelne i nieprzeszukane: {1}; sprawdź ich uprawnienia",
    ),
    (
        "edits outside the rename scope were not applied: {}; widen `paths` or `root` to include them",
        "edycje poza zakresem zmiany nazwy nie zostały zastosowane: {1}; poszerz `paths` albo `root`, aby je objąć",
    ),
    (
        "`scope: file` leaves references in other files unchanged: {}",
        "`scope: file` zostawia odwołania w innych plikach bez zmian: {1}",
    ),
    (
        "{} occurrences of `{}` in code were not renamed; check them before relying on the change",
        "wystąpienia `{2}` w kodzie bez zmiany nazwy: {1}; sprawdź je, zanim zaufasz zmianie",
    ),
    // Git.
    (
        "merge driver {} is not run; the built-in text driver merged the file",
        "sterownik scalania {1} nie jest uruchamiany; plik scalił wbudowany sterownik tekstowy",
    ),
    (
        "already up to date: no object received and no reference moved",
        "już aktualne: nie odebrano obiektów i żadna referencja się nie przesunęła",
    ),
    (
        "the HTTP settings for {} are invalid: {}; correct the http.* configuration of the repository",
        "ustawienia HTTP dla {1} są niepoprawne: {2}; popraw konfigurację http.* repozytorium",
    ),
    ("the {} hook was not run", "hook {1} nie został uruchomiony"),
    (
        "the {} hook ran as a user program",
        "hook {1} działał jako program użytkownika",
    ),
    (
        "the hooks of the repository were not run because `hooks` is false",
        "hooki repozytorium nie zostały uruchomione, bo `hooks` ma wartość false",
    ),
    (
        "the hooks of the repository were not run because programs cannot be started in this context",
        "hooki repozytorium nie zostały uruchomione, bo w tym kontekście nie można uruchamiać programów",
    ),
    (
        "no branch points to the new commit; create one with git.branch",
        "żadna gałąź nie wskazuje nowego commitu; utwórz ją przez git.branch",
    ),
    (
        "the format `{}` runs no such program; ignored {}",
        "format `{1}` nie uruchamia takiego programu; pominięto {2}",
    ),
    ("the commits would be signed", "commity zostałyby podpisane"),
    ("signed with key {}", "podpisano kluczem {1}"),
    ("commit {} is replaced", "commit {1} jest zastępowany"),
    (
        "files left out by `exclude`",
        "pliki pominięte przez `exclude`",
    ),
    ("files left out by exclude", "pliki pominięte przez exclude"),
    (
        "{} changed files left out by `exclude`",
        "zmienione pliki pominięte przez `exclude`: {1}",
    ),
    (
        "{} paths left out by `exclude`",
        "ścieżki pominięte przez `exclude`: {1}",
    ),
    (
        "files left out of the review by `exclude`",
        "pliki pominięte w przeglądzie przez `exclude`",
    ),
    (
        "diff.algorithm patience is computed with the histogram algorithm",
        "diff.algorithm patience jest liczony algorytmem histogram",
    ),
    (
        "textconv program not run, the stored content is compared",
        "program textconv nie jest uruchamiany, porównywana jest zapisana zawartość",
    ),
    (
        "invalid function pattern `{}`, the default rule is used",
        "niepoprawny wzorzec funkcji `{1}`, użyto reguły domyślnej",
    ),
    (
        "no code service for `{}`, whole functions are shown",
        "brak usługi kodu dla `{1}`, pokazywane są całe funkcje",
    ),
    (
        "filter drivers not run: {}",
        "nieuruchomione sterowniki filtrów: {1}",
    ),
    (
        "filter driver `{}` was not applied: {}; the content is stored unfiltered",
        "sterownik filtra `{1}` nie został zastosowany: {2}; zawartość zapisano bez filtra",
    ),
    (
        "core.fsmonitor is set; every status checks the files directly",
        "ustawiono core.fsmonitor; każdy status sprawdza pliki bezpośrednio",
    ),
    (
        "review rule `{}` has an invalid pattern and was not applied",
        "reguła przeglądu `{1}` ma niepoprawny wzorzec i nie została zastosowana",
    ),
    (
        "only the first {} untracked files were reviewed; stage files or review fewer paths",
        "przejrzano tylko pierwsze {1} nieśledzonych plików; dodaj pliki do indeksu albo przeglądaj mniej ścieżek",
    ),
    (
        "ignored files named explicitly were staged (git add needs -f): {}",
        "do indeksu dodano jawnie wskazane pliki ignorowane (git add wymaga -f): {1}",
    ),
    (
        "paths outside the sparse checkout are not compared with the working tree",
        "ścieżki poza sparse checkout nie są porównywane z drzewem roboczym",
    ),
    (
        "history limited to {} commits",
        "historia ograniczona do {1} commitów",
    ),
    (
        "only the first {} files below the directory were checked",
        "sprawdzono tylko pierwsze {1} plików pod katalogiem",
    ),
    ("in progress: {}", "w toku: {1}"),
    ("http.sslVerify is false", "http.sslVerify ma wartość false"),
    // System and network.
    ("{} has no address", "{1} nie ma adresu"),
    ("{} listen {}:{}", "{1} nasłuchuje {2}:{3}"),
    ("{} connect {}:{}", "{1} łączy się z {2}:{3}"),
    (
        "launchctl print {} has no services block; service states are unknown",
        "launchctl print {1} nie ma bloku usług; stany usług są nieznane",
    ),
    (
        "lines of launchctl print {} were not recognized and were skipped",
        "wiersze launchctl print {1} nie zostały rozpoznane i pominięto je",
    ),
    (
        "property list skipped: {}",
        "pominięto listę właściwości: {1}",
    ),
    (
        "{} skipped: the service is already {}",
        "{1} pominięte: usługa jest już {2}",
    ),
    ("symbolic link key", "klucz będący dowiązaniem symbolicznym"),
    ("volatile key", "klucz ulotny"),
    (
        "the owning process of {} sockets is not readable by this account: pid and process are null for them; repeat the call with `privilege: elevated` to read them",
        "proces będący właścicielem gniazd ({1}) jest nieczytelny dla tego konta: pid i process mają dla nich wartość null; powtórz wywołanie z `privilege: elevated`, aby je odczytać",
    ),
    (
        "the sockets of {} processes of other accounts are not listed",
        "nie wymieniono gniazd procesów innych kont: {1}",
    ),
    (
        "the shadow database is not readable; `disabled` is not reported",
        "baza shadow jest nieczytelna; `disabled` nie jest podawane",
    ),
    (
        "the value of `{}` is not valid UTF-8; invalid bytes were replaced",
        "wartość `{1}` nie jest poprawnym UTF-8; niepoprawne bajty zastąpiono",
    ),
    ("fallback: program ({})", "zastępczo: program ({1})"),
    // Reasons why the previous content is not kept (`rescue::reason_text`).
    (
        "a program with an effect outside the local file system was run",
        "uruchomiono program działający poza lokalnym systemem plików",
    ),
    (
        "references of a remote repository were updated",
        "zaktualizowano odwołania zdalnego repozytorium",
    ),
    (
        "references of a remote repository were fetched into the local repository",
        "odwołania zdalnego repozytorium pobrano do repozytorium lokalnego",
    ),
    (
        "a network request that changes remote state was sent",
        "wysłano żądanie sieciowe, które zmienia stan zdalny",
    ),
    (
        "a database was changed without a preserved copy",
        "zmieniono bazę danych bez zachowanej kopii",
    ),
    (
        "a process or job was stopped",
        "zatrzymano proces albo zadanie",
    ),
    (
        "the state of a system service was changed",
        "zmieniono stan usługi systemowej",
    ),
    (
        "system packages were installed, removed or upgraded",
        "zainstalowano, usunięto albo zaktualizowano pakiety systemowe",
    ),
    (
        "a program or an external write changed the file and the previous content was not kept",
        "program albo zapis zewnętrzny zmienił plik, a poprzednia zawartość nie została zachowana",
    ),
    (
        "there was no space for a copy of the previous content",
        "zabrakło miejsca na kopię poprzedniej zawartości",
    ),
    (
        "the trash is disabled or its space service is not running",
        "kosz jest wyłączony albo jego usługa miejsca nie działa",
    ),
    (
        "the target lies on a network volume without a log",
        "cel leży na woluminie sieciowym bez dziennika",
    ),
    (
        "the target lies on a removable volume without a log",
        "cel leży na woluminie wymiennym bez dziennika",
    ),
    (
        "log entries were purged",
        "wpisy dziennika zostały usunięte",
    ),
    (
        "the target is a special file (device, pipe, socket or pseudo file system)",
        "cel jest plikiem specjalnym (urządzenie, potok, gniazdo albo pseudosystem plików)",
    ),
    (
        "the operation is larger than the limit for a single trash entry",
        "operacja przekracza limit jednego wpisu kosza",
    ),
    (
        "preserved content of part of a bulk operation was released to free disk space",
        "zachowaną zawartość części operacji zbiorczej zwolniono, aby odzyskać miejsce na dysku",
    ),
    (
        "the kept output of a background job was removed",
        "usunięto zachowane wyjście zadania w tle",
    ),
    (
        "the state of a running process was changed",
        "zmieniono stan działającego procesu",
    ),
    (
        "log entries of earlier operations expired because of this operation",
        "wpisy dziennika wcześniejszych operacji wygasły z powodu tej operacji",
    ),
    (
        "the trash failed while recording the operation",
        "kosz zawiódł podczas zapisu operacji",
    ),
    (
        "the trash could not keep the previous content",
        "kosz nie mógł zachować poprzedniej zawartości",
    ),
    (
        "the previous content ({}) exceeds {} ({}); {}, or approve the change to run it without undo",
        "poprzednia zawartość ({1}) przekracza {2} ({3}); {4} albo zatwierdź zmianę, aby wykonać ją bez możliwości cofnięcia",
    ),
    (
        "the change names a target not declared as external write",
        "zmiana wskazuje cel niezadeklarowany jako zapis zewnętrzny",
    ),
    (
        "the scope holds more entries than automatic detection accepts",
        "zakres zawiera więcej wpisów, niż przyjmuje automatyczne wykrywanie",
    ),
    // Mass deletion: the most specific form first.
    (
        "{#} files, {}, {#}% of {}",
        "plików: {1}, {2}, {3}% katalogu {4}",
    ),
    (
        "{#} file, {}, {#}% of {}",
        "plików: {1}, {2}, {3}% katalogu {4}",
    ),
    ("{#} files, {#}% of {}", "plików: {1}, {2}% katalogu {3}"),
    ("{#} file, {#}% of {}", "plików: {1}, {2}% katalogu {3}"),
    ("{#} files, {}", "plików: {1}, {2}"),
    ("{#} file, {}", "plików: {1}, {2}"),
    ("{#} files", "plików: {1}"),
    ("{#} file", "plików: {1}"),
    // Sizes, listings and labels.
    ("replaced {#} bytes", "zastąpiono bajtów: {1}"),
    ("{#} -> {#} bytes", "{1} -> {2} bajtów"),
    ("{#} bytes", "bajtów: {1}"),
    ("mode {} created as {}", "tryb {1} utworzony jako {2}"),
    (
        "paths left out by `exclude`",
        "ścieżki pominięte przez `exclude`",
    ),
    (
        "entries beyond `limit: {}` left out",
        "pominięte wpisy ponad `limit: {1}`",
    ),
    ("also visible at {}", "widoczne także w {1}"),
    (
        "`{}` remains {} times ({}): {}",
        "`{1}` pozostaje {2} razy ({3}): {4}",
    ),
    ("field of {}", "pole {1}"),
    ("operation {}", "operacja {1}"),
    ("job {}", "zadanie {1}"),
    ("change {}", "zmiana {1}"),
    ("from {}", "z {1}"),
];

/// Polish text of `detail`, or `None` when no template matches it or one of
/// its parts.
#[must_use]
pub fn detail_pl(detail: &str) -> Option<String> {
    whole(detail, 0).or_else(|| by_parts(detail))
}

/// Deepest translation of the values inside a matched template.
const MAX_DEPTH: usize = 2;

/// The detail translated by one template that matches it whole; a template
/// equal to the detail goes before the templates with places, which would
/// otherwise keep a part of it in English. A value that holds `; ` would
/// take several parts of a joined detail into one place, so such a match is
/// left to [`by_parts`].
fn whole(detail: &str, depth: usize) -> Option<String> {
    if let Some((_, polish)) = DETAILS.iter().find(|(english, _)| *english == detail) {
        return Some((*polish).to_owned());
    }
    DETAILS.iter().find_map(|(english, polish)| {
        let values = matched(english, detail)?;
        if values.iter().any(|value| value.contains("; ")) {
            return None;
        }
        let mut text = (*polish).to_owned();
        for (index, value) in values.iter().enumerate() {
            let value = if depth < MAX_DEPTH {
                whole(value, depth + 1).unwrap_or_else(|| (*value).to_owned())
            } else {
                (*value).to_owned()
            };
            text = text.replace(&format!("{{{}}}", index + 1), &value);
        }
        Some(text)
    })
}

/// The detail translated part by part, the parts joined by `; `; `None` when
/// a part has no template. A template may hold `; ` itself, so a run of
/// neighbouring parts that one template translates is taken together, the
/// longest run first.
fn by_parts(detail: &str) -> Option<String> {
    let parts: Vec<&str> = detail.split("; ").collect();
    if parts.len() < 2 {
        return None;
    }
    let mut translated = Vec::new();
    let mut start = 0;
    while start < parts.len() {
        let (end, text) = (start + 1..=parts.len())
            .rev()
            .filter(|end| start > 0 || *end < parts.len())
            .find_map(|end| {
                let run = parts.get(start..end)?.join("; ");
                whole(&run, 0).map(|text| (end, text))
            })?;
        translated.push(text);
        start = end;
    }
    Some(translated.join("; "))
}

/// The values of `text` in the places `{}` of `template`, when the literal
/// parts match: the first and the last at the ends, the others in order,
/// each value as short as the next literal part allows.
fn matched<'t>(template: &str, text: &'t str) -> Option<Vec<&'t str>> {
    let values = values_of(template, text)?;
    let numeric = numeric_places(template);
    let numbers_fit = values
        .iter()
        .zip(&numeric)
        .all(|(value, numeric)| !numeric || is_number(value));
    numbers_fit.then_some(values)
}

/// Whether `value` is a number: digits, with single spaces between groups and
/// one decimal point or comma.
fn is_number(value: &str) -> bool {
    value.starts_with(|c: char| c.is_ascii_digit())
        && value.ends_with(|c: char| c.is_ascii_digit())
        && value
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '.' | ','))
}

/// For each place of `template`, in order, whether it is a number place `{#}`.
fn numeric_places(template: &str) -> Vec<bool> {
    let mut places = Vec::new();
    let mut rest = template;
    while let Some(at) = rest.find('{') {
        let after = rest.get(at + 1..).unwrap_or_default();
        if let Some(next) = after.strip_prefix('}') {
            places.push(false);
            rest = next;
        } else if let Some(next) = after.strip_prefix("#}") {
            places.push(true);
            rest = next;
        } else {
            rest = after;
        }
    }
    places
}

/// The values of `text` in the places of `template`, whatever their kind.
fn values_of<'t>(template: &str, text: &'t str) -> Option<Vec<&'t str>> {
    let literals = literal_parts(template);
    let (first, rest) = literals.split_first()?;
    let mut remaining = text.strip_prefix(first.as_str())?;
    let mut values = Vec::new();
    for (index, literal) in rest.iter().enumerate() {
        let last = index + 1 == rest.len();
        let at = if last {
            if !remaining.ends_with(literal.as_str()) {
                return None;
            }
            remaining.len() - literal.len()
        } else if literal.is_empty() {
            0
        } else {
            remaining.find(literal.as_str())?
        };
        values.push(&remaining[..at]);
        remaining = &remaining[at + literal.len()..];
    }
    (remaining.is_empty()).then_some(values)
}

/// The literal parts of a template around its places `{}` and `{#}`; a
/// template without places has one part.
fn literal_parts(template: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut chars = template.chars().peekable();
    while let Some(character) = chars.next() {
        if character == '{' && chars.peek() == Some(&'}') {
            chars.next();
            parts.push(String::new());
        } else if character == '{' && chars.peek() == Some(&'#') {
            chars.next();
            if chars.peek() == Some(&'}') {
                chars.next();
                parts.push(String::new());
            } else if let Some(part) = parts.last_mut() {
                part.push_str("{#");
            }
        } else if let Some(part) = parts.last_mut() {
            part.push(character);
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: a detail with values is translated with its values.
    #[test]
    fn a_detail_with_values_is_translated_with_its_values() {
        assert_eq!(
            detail_pl("signed with key ABCD").as_deref(),
            Some("podpisano kluczem ABCD")
        );
        assert_eq!(
            detail_pl("program 2 of the pipe (`grep x`) ended with status 1").as_deref(),
            Some("program 2 potoku (`grep x`) zakończył się kodem 1")
        );
    }

    /// Covers the case: a detail of parts is translated part by part.
    #[test]
    fn a_detail_of_parts_is_translated_part_by_part() {
        assert_eq!(
            detail_pl(
                "changes are detected only in /srv/app; changes elsewhere are not detected and not recorded, so `undo` cannot revert them; 3 unreadable directories were skipped"
            )
            .as_deref(),
            Some(
                "zmiany są wykrywane tylko w /srv/app; zmiany gdzie indziej nie są wykrywane ani zapisywane, więc `undo` ich nie cofnie; pominięte nieczytelne katalogi: 3"
            )
        );
    }

    /// Covers the case: a value that is a detail is translated too.
    #[test]
    fn a_value_that_is_a_detail_is_translated_too() {
        let detail = "operations 4, 5 can no longer be undone: this operation needed room in the trash (the size budget of the trash) and released their entries";
        assert_eq!(
            detail_pl(detail).as_deref(),
            Some(
                "operacji 4, 5 nie da się już cofnąć: ta operacja potrzebowała miejsca w koszu (budżet rozmiaru kosza) i zwolniła ich wpisy"
            )
        );
    }

    /// Covers the case: an unknown detail has no translation.
    #[test]
    fn an_unknown_detail_has_no_translation() {
        assert!(detail_pl("something nobody wrote").is_none());
    }

    /// Covers the case: every template matches itself and has its places.
    #[test]
    fn every_template_matches_itself_and_has_its_places() {
        for (english, polish) in DETAILS {
            let places = literal_parts(english).len() - 1;
            for index in 1..=places {
                assert!(
                    polish.contains(&format!("{{{index}}}")),
                    "{english} → {polish}"
                );
            }
            let sample = english.replace("{}", "X").replace("{#}", "7");
            assert!(detail_pl(&sample).is_some(), "{english}");
        }
    }

    /// Covers the case: a number place takes only a number.
    #[test]
    fn a_number_place_takes_only_a_number() {
        assert_eq!(detail_pl("12 files").as_deref(), Some("plików: 12"));
        assert_eq!(
            detail_pl("1 234 files, 3.0mib, 40% of /srv/app").as_deref(),
            Some("plików: 1 234, 3.0mib, 40% katalogu /srv/app")
        );
        assert!(detail_pl("several unknown files").is_none());
        assert!(detail_pl("kept 3 lines and 200 bytes").is_none());
    }

    /// Covers the case: the reason of an irreversible change is translated
    /// inside a detail.
    #[test]
    fn the_reason_of_an_irreversible_change_is_translated_inside_a_detail() {
        assert_eq!(
            detail_pl(
                "the previous content (5.0gib) exceeds nurt-trash.max_size (1.0gib); raise the limit with trash.limits, or approve the change to run it without undo"
            )
            .as_deref(),
            Some(
                "poprzednia zawartość (5.0gib) przekracza nurt-trash.max_size (1.0gib); podnieś limit przez trash.limits albo zatwierdź zmianę, aby wykonać ją bez możliwości cofnięcia"
            )
        );
    }

    /// Covers the case: a template equal to a part goes before a template with
    /// a place.
    #[test]
    fn a_template_equal_to_a_part_goes_before_a_template_with_a_place() {
        assert_eq!(
            detail_pl(
                "deprecated: shell; use: run [\"program\", \"argument\"] or a command of Nurt; see `help skill: \"bash-migration\"`"
            )
            .as_deref(),
            Some(
                "przestarzałe: powłoka; zamiast tego: run [\"program\", \"argument\"] albo polecenie Nurta; zobacz `help skill: \"bash-migration\"`"
            )
        );
        assert_eq!(
            detail_pl("use: find").as_deref(),
            Some("zamiast tego: find")
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
