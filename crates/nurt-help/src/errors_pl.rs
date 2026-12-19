// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-help::errors_pl
// Responsibility:   Polish meanings and fixes of the error codes.
// Dependencies:     nurt_contracts, errors
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Polish meanings and fixes of the error codes, in the order of the codes,
//! like [`crate::errors::NOTES`]. Codes, names of commands and parameters and
//! the syntax stay as they are.

use nurt_contracts::error::ErrorCode;

use crate::errors::{ErrorNote, note};

/// Polish notes of all error codes, in the order of the codes.
pub(crate) const NOTES_PL: &[ErrorNote] = &[
    note(
        ErrorCode::Lexical,
        "token jest nieprawidłowy: nieznany znak, niezamknięty tekst albo błędna liczba, rozmiar lub czas trwania",
        "popraw token wskazany w pozycji błędu; literały opisuje help syntax",
    ),
    note(
        ErrorCode::Escape,
        "sekwencja ucieczki w tekście jest nieprawidłowa",
        "użyj \\\\ \\\" \\n \\t \\u{..} albo postaci surowej r\"...\"",
    ),
    note(
        ErrorCode::Syntax,
        "program nie spełnia gramatyki",
        "porównaj z podaną poprawką albo z help syntax",
    ),
    note(
        ErrorCode::Ambiguous,
        "korekta jest możliwa, ale dotyka celu zmiany",
        "wyślij jednego z kandydatów w podanej postaci albo zapisz program w postaci kanonicznej",
    ),
    note(
        ErrorCode::Uncorrectable,
        "reguły korekty nie potrafią poprawić programu",
        "skorzystaj z poprawki lub pomocy podanej przy błędzie; zob. help corrections",
    ),
    note(
        ErrorCode::InternalCorrection,
        "korekta naruszyła niezmiennik; nic nie zostało wykonane",
        "wyślij program w postaci kanonicznej i zgłoś ten przypadek",
    ),
    note(
        ErrorCode::ExpiredCandidate,
        "accept wskazuje kandydata, który wygasł albo jest nieznany",
        "wyślij program ponownie, aby otrzymać nowych kandydatów",
    ),
    note(
        ErrorCode::AstVersion,
        "wersja drzewa składniowego jest nowsza, niż obsługuje instancja",
        "użyj drzewa w obsługiwanej wersji albo zaktualizuj instancję",
    ),
    note(
        ErrorCode::AstSchema,
        "drzewo składniowe nie zgadza się ze swoim schematem",
        "sprawdź drzewo względem opublikowanego schematu",
    ),
    note(
        ErrorCode::UnknownCommand,
        "polecenia nie ma w katalogu",
        "wybierz nazwę z expected; help wypisuje polecenia",
    ),
    note(
        ErrorCode::UnknownParam,
        "polecenie nie ma takiego parametru",
        "wybierz nazwę z expected; help <polecenie> wypisuje parametry",
    ),
    note(
        ErrorCode::UnknownName,
        "nazwa @name nie jest wynikiem let w programie",
        "zdefiniuj ją przez let przed użyciem albo wybierz nazwę z expected",
    ),
    note(
        ErrorCode::UnknownField,
        "rekordy nie mają takiego pola",
        "wybierz pole z expected; describe wypisuje pola",
    ),
    note(
        ErrorCode::UnknownValue,
        "wartość nie jest jedną z wartości wyliczenia",
        "wybierz wartość z expected",
    ),
    note(
        ErrorCode::MissingParam,
        "brakuje wymaganego parametru",
        "podaj parametr; help <polecenie> pokazuje, które są wymagane",
    ),
    note(
        ErrorCode::ParamConflict,
        "podano razem parametry, które się wykluczają",
        "zostaw jeden z parametrów wymienionych w expected",
    ),
    note(
        ErrorCode::Type,
        "wartość albo strumień rekordów ma typ, którego to miejsce nie przyjmuje",
        "przekształć wartość albo zmień poprzedni etap; expected wypisuje przyjmowane typy",
    ),
    note(
        ErrorCode::Arity,
        "liczba argumentów jest nieprawidłowa",
        "podaj argumenty wymienione w sygnaturze",
    ),
    note(
        ErrorCode::InvalidValue,
        "wartość ma właściwy typ, ale jest nieprawidłowa w tym miejscu",
        "popraw wartość, na przykład wyrażenie cron albo strefę czasową",
    ),
    note(
        ErrorCode::Config,
        "konfiguracja jest nieprawidłowa",
        "popraw klucz w podanym miejscu",
    ),
    note(
        ErrorCode::PathRelative,
        "podano ścieżkę względną bez parametru wywołania base",
        "zapisz ścieżkę bezwzględną albo podaj base",
    ),
    note(
        ErrorCode::PathForeign,
        "ścieżka jest zapisana w postaci obcej dla tego systemu",
        "zapisz ścieżkę w notacji systemu gospodarza",
    ),
    note(
        ErrorCode::OneEffect,
        "program ma więcej niż jeden etap zmieniający lub uruchamiający albo etap po skutku, który nie jest tam dozwolony",
        "wyślij części wymienione w next_steps jako osobne wywołania",
    ),
    note(
        ErrorCode::OsOnly,
        "polecenie istnieje tylko w innym systemie operacyjnym",
        "użyj odpowiednika polecenia dla tego systemu",
    ),
    note(
        ErrorCode::Unsupported,
        "parametr lub tryb nie jest dostępny w tym systemie",
        "pomiń parametr albo użyj innego trybu",
    ),
    note(
        ErrorCode::Regex,
        "wyrażenie regularne albo szablon zamiany jest nieprawidłowy",
        "popraw wyrażenie; składnia to RE2",
    ),
    note(
        ErrorCode::KeySyntax,
        "ścieżka klucza w dokumencie jest nieprawidłowa",
        "zapisz klucz jako a.b, a[0].b albo a[*]",
    ),
    note(
        ErrorCode::PatternSyntax,
        "wzorzec składniowy nie daje się sparsować w języku docelowym",
        "zapisz wzorzec, który jest prawidłowym kodem tego języka",
    ),
    note(
        ErrorCode::Query,
        "zapytanie do dokumentu nie kompiluje się albo nie daje się wykonać",
        "popraw wyrażenie zapytania",
    ),
    note(
        ErrorCode::Sql,
        "instrukcji SQL nie można przygotować ani wykonać albo zmienia dane przy write: false",
        "popraw instrukcję albo usuń write: false",
    ),
    note(
        ErrorCode::Arg,
        "argumentu nie można przekazać bez zmiany jego znaczenia",
        "usuń znak wskazany w błędzie",
    ),
    note(
        ErrorCode::ContinuationExpired,
        "kontynuacja odczytywana przez next wygasła, została usunięta albo żadna nie jest przechowywana",
        "wykonaj ponownie wywołanie z next_steps",
    ),
    note(
        ErrorCode::ExternalMissing,
        "program wymagany przez polecenie nie jest zainstalowany",
        "zainstaluj program; fix pokazuje jak",
    ),
    note(
        ErrorCode::ExternalFailed,
        "program zewnętrzny używany przez polecenie zawiódł albo złamał swój protokół",
        "sprawdź program i wykonaj polecenie ponownie",
    ),
    note(
        ErrorCode::ProgramNotFound,
        "nie znaleziono programu do uruchomienia w ścieżce wyszukiwania",
        "wybierz nazwę z candidates albo podaj ścieżkę programu",
    ),
    note(
        ErrorCode::Spawn,
        "nie udało się uruchomić programu",
        "sprawdź uprawnienie do wykonywania, interpreter i katalog roboczy",
    ),
    note(
        ErrorCode::Assert,
        "asercja nie zachodzi; przed skutkiem nic się nie zmieniło, po skutku skutek pozostaje, chyba że asercja stoi w sprawdzeniu `verify`, które go wycofuje",
        "sprawdź rzeczywistą wartość podaną w błędzie i popraw program albo oczekiwanie",
    ),
    note(
        ErrorCode::Binary,
        "treść jest binarna tam, gdzie wymagany jest tekst",
        "użyj view: hex albo polecenia dla treści binarnej",
    ),
    note(
        ErrorCode::DocParse,
        "plik nie jest prawidłowym dokumentem swojego formatu",
        "popraw dokument w podanym miejscu",
    ),
    note(
        ErrorCode::Format,
        "format jest uszkodzony albo nieobsługiwany",
        "sprawdź plik; przekonwertuj go na obsługiwany format",
    ),
    note(
        ErrorCode::Encrypted,
        "archiwum lub dokument jest zaszyfrowany",
        "odszyfruj go programem spoza konsoli",
    ),
    note(
        ErrorCode::ArchiveUnsafe,
        "element archiwum wskazuje poza katalog docelowy, a `strict` jest ustawione",
        "wypakuj bez `strict: true`, aby pominąć te elementy, albo wypakuj zaufane archiwum",
    ),
    note(
        ErrorCode::UnsupportedConstruct,
        "konstrukcji dokumentu nie można zmienić bez utraty jego układu",
        "zmień konstrukcję wskazaną w found innym poleceniem",
    ),
    note(
        ErrorCode::KeyNotFound,
        "ścieżka klucza nie istnieje w dokumencie",
        "sprawdź klucz poleceniem read albo utwórz go z create: true",
    ),
    note(
        ErrorCode::KeyConflict,
        "ścieżka klucza przechodzi przez wartość innego rodzaju",
        "użyj ścieżki klucza zgodnej ze strukturą",
    ),
    note(
        ErrorCode::UnsupportedLanguage,
        "brak gramatyki dla języka pliku",
        "użyj poleceń tekstowych dla tego pliku",
    ),
    note(
        ErrorCode::SymbolNotFound,
        "symbol nie ma definicji",
        "sprawdź nazwę poleceniem code.symbols",
    ),
    note(
        ErrorCode::SymbolAmbiguous,
        "symbol ma kilka definicji",
        "wyślij jednego z kandydatów",
    ),
    note(
        ErrorCode::RenameConflict,
        "nowa nazwa koliduje z istniejącym symbolem w tym zakresie",
        "wybierz inną nazwę",
    ),
    note(
        ErrorCode::NoMatch,
        "zamiana albo edycja nie znalazła dopasowania, choć wywołanie go wymagało",
        "sprawdź wzorzec poleceniem search; poluzuj expect",
    ),
    note(
        ErrorCode::PatchRejected,
        "fragment łatki nie daje się zastosować",
        "wygeneruj łatkę ponownie względem bieżącej treści",
    ),
    note(
        ErrorCode::OutOfRange,
        "numer wiersza, strona albo pozycja leży poza treścią",
        "użyj pozycji wewnątrz treści; odczytaj plik, aby poznać jego długość",
    ),
    note(
        ErrorCode::Stale,
        "plik zmienił się po odczycie; cała operacja została wycofana",
        "odczytaj pliki ponownie i powtórz wywołanie",
    ),
    note(
        ErrorCode::Encoding,
        "znaku nie można przedstawić w kodowaniu pliku",
        "przekonwertuj plik albo wybierz inne kodowanie",
    ),
    note(
        ErrorCode::Io,
        "błąd wejścia lub wyjścia systemu plików",
        "sprawdź urządzenie i powtórz wywołanie",
    ),
    note(
        ErrorCode::Permission,
        "dostęp odmówiony przez uprawnienia",
        "zmień uprawnienia poleceniem attributes albo wybierz inną ścieżkę",
    ),
    note(
        ErrorCode::Exists,
        "cel już istnieje",
        "użyj on_conflict albo wybierz inny cel",
    ),
    note(
        ErrorCode::NotFound,
        "cel nie istnieje",
        "sprawdź ścieżkę poleceniem info",
    ),
    note(
        ErrorCode::InUse,
        "cel jest używany; procesy, które go trzymają, są wypisane",
        "zatrzymaj procesy albo wybierz inny cel",
    ),
    note(
        ErrorCode::Privilege,
        "operacja wymaga uprawnienia, którego konto nie ma",
        "uruchom konsolę z wymaganym uprawnieniem",
    ),
    note(
        ErrorCode::NoSpace,
        "za mało miejsca na woluminie",
        "zwolnij miejsce; trash.space pokazuje, ile zajmuje kosz",
    ),
    note(
        ErrorCode::Timeout,
        "osiągnięto limit czasu",
        "zwiększ timeout albo zmniejsz zakres pracy",
    ),
    note(
        ErrorCode::Cancelled,
        "wykonanie zostało anulowane",
        "powtórz wywołanie, gdy będzie potrzebne",
    ),
    note(
        ErrorCode::Limit,
        "osiągnięto limit zasobu",
        "zawęź cele albo zwiększ limit",
    ),
    note(
        ErrorCode::Confirm,
        "trwałe usunięcie wymaga tokenu z jego podglądu albo cele zmieniły się od wydania tokenu; nic nie zostało usunięte",
        "przeczytaj liczby, a potem powtórz wywołanie z confirm: i tokenem z błędu",
    ),
    note(
        ErrorCode::ApprovalRequired,
        "polecenie krytyczne albo uruchomienie z podniesionymi uprawnieniami nie jest zatwierdzone przez wywołanie; zwrócono plan i nic nie zmieniono",
        "przeczytaj powód, a potem powtórz ten sam program z opcją wywołania approve: true (wiersz poleceń: --approve)",
    ),
    note(
        ErrorCode::ShellDenied,
        "run uruchamia powłokę, której konfiguracja zabrania (run.denied_shells); nic nie zostało uruchomione",
        "użyj programu z fix albo poleceń Nurt: run [\"program\", \"argument\"] cwd: z |> lines |> filter |> first, search, lines",
    ),
    note(
        ErrorCode::StageFailed,
        "etap zakończył się błędem",
        "przeczytaj przyczynę w błędzie oraz wynik częściowy, jeśli jest",
    ),
    note(
        ErrorCode::RolledBack,
        "weryfikacja albo część konstrukcji (`steps`, `atomic`) nie powiodła się, a skutek został wycofany",
        "przeczytaj przyczynę w błędzie, a potem popraw zmianę albo część, która zawiodła",
    ),
    note(
        ErrorCode::RollbackFailed,
        "wycofanie nie przywróciło wszystkiego; pliki są wypisane razem z instrukcjami",
        "postępuj zgodnie z instrukcjami w błędzie",
    ),
    note(
        ErrorCode::LogNoop,
        "w logu nie ma takiej operacji albo nie ma czego cofnąć lub ponowić",
        "sprawdź identyfikator poleceniem history",
    ),
    note(
        ErrorCode::TrashExpired,
        "wpis kosza wygasł; nic się nie zmieniło",
        "odtwórz treść z innego źródła",
    ),
    note(
        ErrorCode::LogConflict,
        "bieżący stan różni się od stanu po operacji; nic się nie zmieniło",
        "wybierz wartość on_conflict spośród wypisanych możliwości",
    ),
    note(
        ErrorCode::LogPartial,
        "wpis jest częściowy: część pozycji została zwolniona",
        "cofnij wybrane pliki przez paths: albo podaj on_conflict: partial",
    ),
    note(
        ErrorCode::TrashCorrupt,
        "wpis kosza nie przeszedł kontroli integralności",
        "zachowaj dane i zgłoś ten wpis",
    ),
    note(
        ErrorCode::SandboxCorrupt,
        "magazyn warstwy piaskownicy jest uszkodzony lub został podmieniony",
        "obejrzyj warstwę poleceniem sandbox.show i usuń ją poleceniem sandbox.discard",
    ),
    note(
        ErrorCode::UnknownJob,
        "zadanie w tle jest nieznane",
        "wypisz zadania poleceniem jobs",
    ),
    note(
        ErrorCode::JobState,
        "działanie nie jest dozwolone w bieżącym stanie zadania",
        "sprawdź stan poleceniem jobs",
    ),
    note(
        ErrorCode::Interactive,
        "program wymaga terminala albo odpowiedzi, której wywołanie nie podało",
        "podaj terminal: true i answers: albo użyj nieinteraktywnej postaci polecenia",
    ),
    note(
        ErrorCode::TestNoFramework,
        "nie rozpoznano szkieletu testowego projektu",
        "podaj framework: albo command:",
    ),
    note(
        ErrorCode::UnknownRun,
        "przebieg testów jest nieznany",
        "wypisz przebiegi poleceniem test.list",
    ),
    note(
        ErrorCode::UnknownAnalysis,
        "analiza jest nieznana",
        "najpierw uruchom analyze.check",
    ),
    note(
        ErrorCode::OutputParse,
        "nie udało się odczytać wyjścia szkieletu testowego lub analizatora",
        "użyj surowego wyniku wykonania dołączonego do błędu",
    ),
    note(
        ErrorCode::Network,
        "wystąpił błąd sieci: rozpoznawanie nazw, połączenie, TLS, proxy, przekierowania albo protokół",
        "sprawdź adres i połączenie; ustaw retries",
    ),
    note(
        ErrorCode::HashMismatch,
        "pobrany plik nie ma oczekiwanego skrótu; nie został zachowany",
        "sprawdź źródło i oczekiwany skrót",
    ),
    note(
        ErrorCode::Service,
        "menedżer usług zgłosił błąd",
        "przeczytaj komunikat menedżera usług w błędzie",
    ),
    note(
        ErrorCode::ServiceNotRunning,
        "usługa działająca w tle dla instancji nie jest uruchomiona",
        "uruchom nurt service",
    ),
    note(
        ErrorCode::Catalog,
        "jawnie skonfigurowanego katalogu programów nie można odczytać",
        "sprawdź ścieżkę w konfiguracji",
    ),
    note(
        ErrorCode::GitNotRepository,
        "ścieżka nie leży wewnątrz repozytorium",
        "wybierz ścieżkę z candidates",
    ),
    note(
        ErrorCode::GitRevision,
        "rewizja jest nieznana, niejednoznaczna albo źle zapisana",
        "sprawdź nazwę poleceniem git.log lub git.branch",
    ),
    note(
        ErrorCode::GitRef,
        "nazwa referencji jest nieprawidłowa, istnieje, nie istnieje, nie jest scalona albo jest wyciągnięta gdzie indziej",
        "przeczytaj problem w błędzie i wybierz inną nazwę",
    ),
    note(
        ErrorCode::GitDirty,
        "lokalne zmiany zostałyby nadpisane; nic się nie zmieniło",
        "najpierw zatwierdź zmiany albo zapisz punkt kontrolny",
    ),
    note(
        ErrorCode::GitConflict,
        "scalenie zakończyło się konfliktami; skutek jest zastosowany, a konflikty wypisane",
        "rozwiąż konflikty i kontynuuj",
    ),
    note(
        ErrorCode::GitInProgress,
        "scalenie lub zmiana bazy trwa albo nie trwa żadna, gdy jest wymagana",
        "kontynuuj lub przerwij trwającą operację",
    ),
    note(
        ErrorCode::GitLocked,
        "istnieje plik blokady repozytorium",
        "poczekaj na inną operację albo usuń nieaktualną blokadę",
    ),
    note(
        ErrorCode::GitNonFastForward,
        "historie się rozeszły, a dozwolone jest tylko przewinięcie",
        "najpierw pobierz zmiany i scal je lub zmień bazę",
    ),
    note(
        ErrorCode::GitNothingToCommit,
        "nie ma czego zatwierdzić",
        "dodaj zmiany do poczekalni albo podaj paths:",
    ),
    note(
        ErrorCode::GitHook,
        "hook zakończył się niezerowym kodem wyjścia; nie utworzono commitu",
        "usuń problem zgłoszony przez hook",
    ),
    note(
        ErrorCode::GitSign,
        "nie udało się podpisać commitu lub tagu",
        "sprawdź konfigurację podpisywania",
    ),
    note(
        ErrorCode::GitAuth,
        "zdalne repozytorium wymaga uwierzytelnienia albo je odrzuciło",
        "skonfiguruj poświadczenia dla zdalnego repozytorium",
    ),
    note(
        ErrorCode::GitHostKey,
        "klucz hosta zdalnego repozytorium jest nieznany albo się zmienił",
        "zweryfikuj klucz hosta poza konsolą",
    ),
    note(
        ErrorCode::GitPushRejected,
        "zdalne repozytorium odrzuciło aktualizację co najmniej jednej referencji",
        "pobierz zmiany zdalne i zintegruj je",
    ),
    note(
        ErrorCode::GitProtocol,
        "zdalne repozytorium złamało protokół albo nie ma wymaganej możliwości",
        "sprawdź zdalne repozytorium",
    ),
    note(
        ErrorCode::GitUnsupported,
        "funkcja repozytorium nie jest obsługiwana",
        "użyj repozytorium bez tej funkcji",
    ),
    note(
        ErrorCode::GitHunk,
        "identyfikator fragmentu zmian jest źle zapisany albo nieznany, albo fragment zmienił się od wypisania",
        "wypisz fragmenty ponownie",
    ),
    note(
        ErrorCode::GitCheckpoint,
        "punkt kontrolny nie ma zapisanego indeksu albo jego treść nie zgadza się po przywróceniu",
        "wypisz punkty kontrolne poleceniem git.checkpoint",
    ),
    note(
        ErrorCode::GitWorktree,
        "drzewo robocze jest nieznane, jest głównym drzewem roboczym, jest zablokowane albo zawiera katalog roboczy",
        "wypisz drzewa robocze poleceniem git.worktree",
    ),
    note(
        ErrorCode::GitConfig,
        "konfiguracja repozytorium jest nieprawidłowa: wartości nie da się sparsować albo brakuje wymaganego klucza",
        "popraw wartość albo ustaw brakujący klucz w konfiguracji repozytorium",
    ),
    note(
        ErrorCode::Internal,
        "błąd wewnętrzny; raport jest kompletny do tego miejsca",
        "zgłoś ten przypadek",
    ),
];

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
