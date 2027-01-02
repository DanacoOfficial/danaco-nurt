<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/errors.md -->
<!-- Responsibility:   Documents Error codes. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="error-codes"></a>

# Kody błędów

Każdy błąd języka ma stabilny kod zapisany wielkimi literami z prefiksem `E_`, komunikat oraz, gdy są znane, etap, pozycję w programie i gotowe zamienniki tekstu programu. Błędy etapów `parse` i `bind` nie mają skutku w świecie: opisują pomyłkę w programie i sposób jej poprawienia, nigdy odmowę. Kody są tylko dodawane w obrębie wersji głównej języka; znaczenie kodu nigdy się nie zmienia.

Poniższa lista kodów, wyliczenie `ErrorCode` modułu `nurt-contracts` i definicja `ErrorCode` schematu `nurt-value-1.schema.json` są tożsame; test modułu porównuje je ze sobą, a drugi test sprawdza, czy każdy kod wspomniany w specyfikacji i w dokumentacji znajduje się na liście.

<a id="error-object"></a>

## Obiekt błędu

Błąd jest składnikiem `error` raportu skutku. Składniki inne niż `code` i `message` są obecne tylko wtedy, gdy mają wartość.

| Składnik | Typ | Znaczenie |
|---|---|---|
| `code` | tekst | Stabilny kod z poniższej tabeli. |
| `message` | tekst | Komunikat w języku angielskim, jedno lub dwa zdania. |
| `at` | obiekt | Pozycja błędu: `stage`, etap, w którym wystąpił błąd (`0` do `7` lub `5a`), oraz miejsce w programie, `line`, `column` i `length`, liczone w skalarnych wartościach Unicode od 1. Błędy zgłoszone podczas działania etapu zawierają `stage` bez miejsca w programie. |
| `location` | obiekt | Pozycja w pliku danych: `path`, `line`, `column`, `end_line`, `end_column`, `byte`. |
| `found` | tekst | Znaleziony fragment, na przykład nazwa nieobsługiwanej konstrukcji. |
| `problem` | tekst | Krótka nazwa konkretnego problemu, na przykład `not_merged`. |
| `fix` | lista tekstów | Gotowe zamienniki tekstu programu, najlepszy pierwszy. |
| `help` | tekst | Temat pomocy z obowiązującymi regułami. |
| `expected` | dowolny | Co było oczekiwane: nazwy, typy, liczby lub skróty; do ośmiu najbliższych nazw dla nieznanych nazw. |
| `actual` | dowolny | Co znaleziono zamiast tego. |
| `sample` | lista tekstów | Próbka dotyczących rekordów lub ścieżek. |
| `candidates` | lista obiektów | Uszeregowane gotowe programy: `rank`, `ref` (identyfikator dla `accept`), `program`, `why`. Nieznana wartość, nieznany parametr albo nieznane pole oraz nieprawidłowa wartość (`E_UNKNOWN_VALUE`, `E_UNKNOWN_PARAM`, `E_UNKNOWN_FIELD`, `E_INVALID_VALUE`) zachowują swój kod i podają programy, które w miejscu `found` wpisują jedną wartość z `expected` i się kompilują: jeden taki program jest poprawką `fix`, kilka tworzy `candidates`. Błąd składni (`E_SYNTAX`) podaje w ten sam sposób programy, które przed `found` wpisują jeden token z `expected`. |
| `next_steps` | lista tekstów | Dalsze wywołania kończące zadanie, na przykład części podzielonego programu. |
| `effect_applied` | bool | Skutek programu jest w świecie mimo błędu, jak po nieudanej asercji w etapie `5a` lub scaleniu z konfliktami; nieobecne, gdy fałsz. |
| `details` | obiekt | Dane właściwe dla kodu, na przykład `path`, `os_error`, `holders` używanego pliku, `partial_read` nieudanego etapu, `released` elementy częściowego wpisu kosza. Błąd dotyczący postaci wywołania polecenia (`E_UNKNOWN_PARAM`, `E_UNKNOWN_VALUE`, `E_MISSING_PARAM`, `E_PARAM_CONFLICT`, `E_TYPE`, `E_ARITY`, `E_INVALID_VALUE`), którego `help` nazywa polecenie, zawiera `usage`: sygnaturę polecenia w jednym wierszu, z parametrami pozycyjnymi i każdym parametrem nazwanym. Parametry nazwane mają swoje wartości domyślne lub wartości (`order:asc|desc`), gdy wiersz ma co najwyżej 300 znaków, w przeciwnym razie same nazwy (`glob: mode:`). |
| `cause` | obiekt | Błąd, który spowodował ten błąd, w tej samej postaci. `cause` błędu `E_ROLLED_BACK` jest całym błędem sprawdzenia, bez skracania: dla sprawdzenia, które uruchomiło program i sprawdziło jego kod zakończenia, jest to `E_ASSERT` z `details.exec`. |

`details.exec` błędu `E_ASSERT` z warunkiem `exit_code`, gdy rekord, który zawiódł, jest wynikiem uruchomienia (`exec`): dowody niepowodzenia, aby nie było potrzebne drugie wywołanie.

| Pole | Typ | Znaczenie |
|---|---|---|
| `command` | lista tekstów | Argumenty uruchomienia. |
| `exit_code` | int lub null | Kod zakończenia uruchomienia; null dla uruchomienia zakończonego sygnałem lub limitem. |
| `diagnostics` | obiekt | Tylko gdy wyjście pochodziło ze znanego narzędzia: `tool`, `errors`, `warnings` (liczby wszystkich), `distinct_errors` (liczba odrębnych przyczyn, gdy jest większa niż liczba wymienionych) oraz `first`, pierwsze najwyżej 10 różnych błędów (`file`, `line`, `col`, `code`, `message`, `severity`, `count`). |
| `tail` | lista tekstów | Ostatnie najwyżej 10 wierszy wyjścia (standardowe wyjście, a potem standardowe wyjście błędów), każdy najwyżej 200 znaków. |
| `output_file` | tekst | Plik z całym wyjściem; nieobecny, gdy uruchomienie niczego nie zachowało. |

Tekst raportu zapisuje je jako wiersze `exec <tool>: N errors, M warnings`, `exec error <file>:<line>:<col>  <code>  <message>` dla każdego wymienionego błędu (najwyżej 10), `exec tail <line>` dla każdego z ostatnich 5 wierszy, gdy nie rozpoznano narzędzia, oraz `exec full <file>`.

<a id="stages"></a>

## Etapy

| Etap | Nazwa | Skutek w świecie |
|---|---|---|
| `0` | `parse` | brak |
| `1` | `bind` | brak |
| `2` | `read` | tylko odczyty |
| `3` | `check` | brak; nieudana asercja niczego nie zmienia |
| `4` | `plan` | brak; podgląd kończy się tutaj |
| `5` | `apply` | zmiana, zapisana w koszu |
| `5a` | `after` | brak; etapy na rekordach skutku, skutek pozostaje |
| `6` | `verify` | nieudana weryfikacja wycofuje skutek |
| `7` | `report` | brak |

<a id="status-of-the-c-interface"></a>

## Status interfejsu C

Funkcje interfejsu C zwracające dokument odpowiedzi (`nurt_run_json`, `nurt_check`, `nurt_parse`, `nurt_correct`, `nurt_exec_wait`, `nurt_page`, `nurt_history`, `nurt_space`) zwracają `NURT_OK` dla każdego błędu języka i przenoszą błąd w dokumencie. Funkcje bez dokumentu odpowiedzi, takie jak `nurt_engine_open`, `nurt_print` i `nurt_ext_load`, zwracają status z kolumny `Status C` i podają obiekt błędu przez `nurt_last_error`. `NURT_E_ABI` jest zarezerwowany dla niezgodności wersji interfejsu; żaden błąd języka nie jest na niego odwzorowywany. Kody ze statusem `NURT_OK` występują tylko w wywołaniach zwracających dokument odpowiedzi.

<a id="codes"></a>

## Kody

| Kod | Etapy | Status C | Znaczenie |
|---|---|---|---|
| `E_LEXICAL` | 0 | `NURT_E_ARG` | Token jest nieprawidłowy: nieznany znak, niezakończony tekst albo źle zbudowana liczba, rozmiar lub czas trwania. |
| `E_ESCAPE` | 0 | `NURT_E_ARG` | Sekwencja ucieczki w tekście jest nieprawidłowa; pomoc pokazuje przyjmowane sekwencje ucieczki i postać tekstu surowego. |
| `E_SYNTAX` | 0 | `NURT_E_ARG` | Program nie jest zgodny z gramatyką. |
| `E_AMBIGUOUS` | 0, 1 | `NURT_E_ARG` | Poprawka jest możliwa, ale dotyka celu zmiany; `candidates` wymienia uszeregowane gotowe programy. |
| `E_UNCORRECTABLE` | 0, 1 | `NURT_E_ARG` | Program nie może zostać poprawiony regułami poprawiania; `fix` i `help` pokazują dalszą drogę. |
| `E_INTERNAL_CORRECTION` | 0, 1 | `NURT_E_INTERNAL` | Poprawka naruszyła niezmiennik; nic nie jest wykonywane. |
| `E_EXPIRED_CANDIDATE` | 0, 1 | `NURT_E_ARG` | `accept` wskazuje kandydata poprawki, który wygasł lub jest nieznany; program musi zostać wysłany ponownie. |
| `E_AST_VERSION` | 0 | `NURT_E_ARG` | Wersja drzewa składni jest nowsza, niż obsługuje instancja; nieznane węzły są wymienione. |
| `E_AST_SCHEMA` | 0 | `NURT_E_ARG` | Drzewo składni nie jest zgodne ze swoim schematem. |
| `E_UNKNOWN_COMMAND` | 1 | `NURT_E_ARG` | Nieznane polecenie; `expected` wymienia do ośmiu najbliższych nazw. |
| `E_UNKNOWN_PARAM` | 1 | `NURT_E_ARG` | Nieznany parametr polecenia; `expected` wymienia każdy parametr, który przyjmuje postać polecenia, od najbliższego, tak jak `usage`. |
| `E_UNKNOWN_NAME` | 1 | `NURT_E_ARG` | Nieznana nazwa `@name` wyniku `let`. |
| `E_UNKNOWN_FIELD` | 1, 2 | `NURT_E_ARG` | Nieznane pole rekordu; `expected` wymienia pola. |
| `E_UNKNOWN_VALUE` | 1 | `NURT_E_ARG` | Nieznana wartość wyliczenia; `expected` wymienia wartości. |
| `E_MISSING_PARAM` | 1 | `NURT_E_ARG` | Brakuje wymaganego parametru. |
| `E_PARAM_CONFLICT` | 1 | `NURT_E_ARG` | Podano razem parametry, które się wykluczają; `expected` wymienia dopuszczalne kombinacje. |
| `E_TYPE` | 1, 2 | `NURT_E_ARG` | Wartość lub strumień rekordów ma typ, którego miejsce nie przyjmuje; `expected` wymienia przyjmowane typy. |
| `E_ARITY` | 1 | `NURT_E_ARG` | Nieprawidłowa liczba argumentów. |
| `E_INVALID_VALUE` | 1 | `NURT_E_ARG` | Wartość ma właściwy typ, ale nie jest prawidłowa dla miejsca, na przykład wyrażenie cron, strefa czasowa lub zbyt krótki interwał. |
| `E_CONFIG` | 0, 1 | `NURT_E_ARG` | Konfiguracja jest nieprawidłowa: nieznany klucz, wartość nieprawidłowego typu lub poza zakresem albo plik, który się nie parsuje; `location` wskazuje miejsce w pliku. |
| `E_PATH_RELATIVE` | 1 | `NURT_E_ARG` | Podano ścieżkę względną bez parametru wywołania `base`. Wyjątkiem są ścieżki poleceń `git`, które nazywają pliki repozytorium (`paths` w `git.stage`, `git.restore`, `git.commit`, `git.review`, `git.show`, `git.checkpoint` i `git.stash`, `path` w `git.diff`, `git.log`, `git.blame` i `git.resolve`, `file` w `git.show` i `git.blame`): ścieżka względna jest tam czytana w repozytorium polecenia, jak w `git add`, także przy `base`. Jest to ścieżka względna wobec korzenia repozytorium, czyli postać, którą wypisują `git.status` i `git.resolve`, albo ścieżka względna wobec `base`, gdy nazywa plik, który repozytorium ma (w drzewie roboczym lub w indeksie); ścieżka istniejąca w obu postaciach jest ścieżką względną wobec korzenia repozytorium. |
| `E_PATH_FOREIGN` | 1 | `NURT_E_ARG` | Ścieżka jest zapisana w postaci obcej dla systemu, na przykład litera dysku w systemie Linux lub nazwa, której system Windows nie dopuszcza. |
| `E_ONE_EFFECT` | 1 | `NURT_E_ARG` | Więcej niż jeden etap zmieniający lub uruchamiający albo etap po skutku, który nie jest tam dozwolony; `next_steps` dzieli program. |
| `E_OS_ONLY` | 1 | `NURT_E_ARG` | Polecenie istnieje tylko w innym systemie operacyjnym. |
| `E_UNSUPPORTED` | 1, 4, 5 | `NURT_E_ARG` | Parametr lub tryb nie jest dostępny w tym systemie, na przykład limit pamięci bez obsługi w jądrze. |
| `E_REGEX` | 1 | `NURT_E_ARG` | Wyrażenie regularne lub szablon zamiany jest nieprawidłowy. |
| `E_KEY_SYNTAX` | 1 | `NURT_E_ARG` | Ścieżka kluczy w dokumencie jest nieprawidłowa. |
| `E_PATTERN_SYNTAX` | 1 | `NURT_E_ARG` | Wzorzec składni nie parsuje się w języku docelowym. |
| `E_QUERY` | 1, 2, 5 | `NURT_E_ARG` | Zapytanie do dokumentu nie kompiluje się lub nie daje się uruchomić. |
| `E_SQL` | 1, 2, 5 | `NURT_E_ARG` | Instrukcji SQL nie można przygotować ani wykonać albo zmienia dane przy `write: false`. |
| `E_ARG` | 1, 5 | `NURT_E_ARG` | Argumentu wywołania nie można przekazać bez zmiany jego znaczenia, na przykład znak NUL w argumencie procesu. |
| `E_CONTINUATION_EXPIRED` | 2 | `NURT_E_ARG` | Kontynuacja odczytywana przez `next` wygasła lub została usunięta przez limity `continuation.max_age`, `continuation.max_count` lub `continuation.max_size`, albo żadna nie jest przechowywana; `next_steps` zawiera wywołanie, które ją wytworzyło. |
| `E_EXTERNAL_MISSING` | 1, 5 | `NURT_OK` | Program wymagany przez polecenie nie jest zainstalowany; `fix` pokazuje, jak go zainstalować. |
| `E_EXTERNAL_FAILED` | 2, 5 | `NURT_OK` | Program zewnętrzny używany przez polecenie, taki jak serwer języka, zawiódł lub złamał swój protokół. |
| `E_PROGRAM_NOT_FOUND` | 1, 5 | `NURT_OK` | Program do uruchomienia nie został znaleziony w ścieżce wyszukiwania; `candidates` wymienia podobne nazwy. `fix` proponuje program ze ścieżki wyszukiwania tylko w odległości do 1 edycji dla nazwy do 5 znaków i do 2 edycji dla dłuższej, a dla nazwy działającego pliku wykonywalnego (`nurt`) jego pełną ścieżkę. |
| `E_SPAWN` | 5 | `NURT_OK` | Nie udało się uruchomić programu: brak uprawnienia do wykonania, nieznany format, brakujący interpreter lub katalog roboczy. |
| `E_ASSERT` | 3, 4, 5a | `NURT_OK` | Asercja nie jest spełniona. Przed skutkiem nic się nie zmieniło; po skutku skutek pozostaje, a raport jest kompletny, chyba że asercja stoi w sprawdzeniu `verify`, które wycofuje skutek (`E_ROLLED_BACK`). |
| `E_BINARY` | 2, 5 | `NURT_OK` | Zawartość binarna tam, gdzie wymagany jest tekst. |
| `E_DOC_PARSE` | 2, 5 | `NURT_E_ARG` | Plik nie jest prawidłowym dokumentem swojego formatu; `location` pokazuje miejsce. |
| `E_FORMAT` | 2, 4, 5 | `NURT_OK` | Format jest uszkodzony lub nieobsługiwany, na przykład archiwum lub notatnik. |
| `E_ENCRYPTED` | 2 | `NURT_OK` | Archiwum lub dokument jest zaszyfrowany. |
| `E_ARCHIVE_UNSAFE` | 4 | `NURT_OK` | Element archiwum wskazuje poza katalog docelowy, a wywołanie ma `strict: true`; nic nie zostało wypakowane. |
| `E_UNSUPPORTED_CONSTRUCT` | 4, 5 | `NURT_OK` | Konstrukcji dokumentu nie można zmienić bez utraty jego układu; konstrukcja jest nazwana w `found`; nic się nie zmieniło. |
| `E_KEY_NOT_FOUND` | 2, 5 | `NURT_OK` | Ścieżka kluczy nie istnieje w dokumencie. |
| `E_KEY_CONFLICT` | 5 | `NURT_OK` | Ścieżka kluczy przechodzi przez wartość innego rodzaju, na przykład indeks w mapie. |
| `E_UNSUPPORTED_LANGUAGE` | 2, 5 | `NURT_OK` | Brak gramatyki dla języka pliku. |
| `E_SYMBOL_NOT_FOUND` | 2, 5 | `NURT_OK` | Symbol nie ma definicji. |
| `E_SYMBOL_AMBIGUOUS` | 2, 5 | `NURT_OK` | Symbol ma kilka definicji; `candidates` wymienia gotowe programy. |
| `E_RENAME_CONFLICT` | 4, 5 | `NURT_OK` | Nowa nazwa koliduje z istniejącym symbolem w swoim zakresie. |
| `E_NO_MATCH` | 4 | `NURT_OK` | Zamiana lub edycja nie znalazła dopasowania, choć wywołanie go wymagało. |
| `E_PATCH_REJECTED` | 4 | `NURT_OK` | Fragment łatki nie daje się zastosować. |
| `E_OUT_OF_RANGE` | 2, 4 | `NURT_OK` | Numer wiersza, strona lub pozycja leży poza zawartością, na przykład wiersz za końcem pliku. |
| `E_STALE` | 5 | `NURT_OK` | Plik zmienił się po jego odczytaniu; cała operacja została wycofana. |
| `E_ENCODING` | 5 | `NURT_OK` | Znaku nie można przedstawić w kodowaniu pliku. |
| `E_IO` | 2, 5 | `NURT_E_IO` | Błąd wejścia lub wyjścia systemu plików. |
| `E_PERMISSION` | 2, 5 | `NURT_E_IO` | Dostęp odmówiony przez uprawnienia. |
| `E_EXISTS` | 2, 5 | `NURT_E_IO` | Cel już istnieje. |
| `E_NOT_FOUND` | 2, 4, 5 | `NURT_E_IO` | Cel nie istnieje. |
| `E_IN_USE` | 2, 4, 5 | `NURT_E_IO` | Cel jest używany; procesy, które go trzymają, są wymienione. |
| `E_PRIVILEGE` | 2, 5 | `NURT_E_IO` | Operacja wymaga uprawnień, które nie są dostępne: żaden backend podniesienia uprawnień jej nie wykonał albo system odmówił podniesienia uprawnień kontu. Szczegóły: `backend` (wypróbowane backendy i wynik każdego: `not_installed`, `password_required`, `denied`, `not_administrator`, `cannot_switch_user`, `failed`), `reason` (`disabled_by_configuration`, gdy `privilege.allowed` ma wartość `false`; `embedded_engine`, gdy silnik działa w innym programie niż plik wykonywalny `nurt`); `next_steps` wskazuje dalszą drogę. |
| `E_NO_SPACE` | 2, 5 | `NURT_E_IO` | Za mało miejsca na woluminie. |
| `E_TIMEOUT` | 2, 5 | `NURT_E_TIMEOUT` | Osiągnięto limit czasu. |
| `E_CANCELLED` | 2, 5 | `NURT_E_CANCELLED` | Wykonanie zostało anulowane. |
| `E_LIMIT` | 2, 5 | `NURT_OK` | Osiągnięto limit zasobów. |
| `E_CONFIRM` | 4 | `NURT_OK` | Trwałe usunięcie z `confirm`, którego token nie pasuje już do celów, bo zbiór wpisów się zmienił albo token należy do innych celów; nic nie zostało usunięte. `fix` zawiera wywołanie z bieżącym żetonem. |
| `E_APPROVAL_REQUIRED` | 4 | `NURT_OK` | Skutek zatrzymuje reguła stref ryzyka (`scope.zones`: polecenie krytyczne, podwyższone uprawnienia, zawartość, której kosz by nie zachował, zmiana bazy danych nieobjęta kopią), a wywołanie go nie zatwierdza: status to `planned`, plan jest wypisany, a ten skutek niczego nie zmienił. Progi `scope.approve_targets` i `scope.approve_bytes` nie dają tego błędu. `fix` zawiera ten sam program, który powtarza się z opcją wywołania `approve: true` (wiersz poleceń `--approve`); `details.approve` wskazuje opcję, flagę i zmienną hosta. Polecenie `erase` nie używa tego błędu. |
| `E_SHELL_DENIED` | 4 | `NURT_OK` | `run` uruchamia powłokę, której zabrania `run.denied_shells` (domyślnie `bash`, `sh`, `dash` i `ash`, które zastępuje Nurt): lista polecenia wymienia ją jako pierwszą, także po `env`, `sudo`, `doas`, `nice`, `nohup`, `timeout`, `stdbuf`, `setsid` albo `time`, albo wskazuje ją parametr `shell`. Nic nie zostało uruchomione. `found` wskazuje powłokę; `fix` zawiera program Nurt zastępujący wiersz `-c`, gdy korekta go zna. Potok powłoki zastępuje `run ["program", "argument"]` z `|> lines`, `filter` i `first`. |
| `E_STAGE_FAILED` | 2, 5, 6 | `NURT_OK` | Etap zakończył się niepowodzeniem; `partial_read` w `details` może zawierać to, co odczytano. |
| `E_ROLLED_BACK` | 2, 5, 6 | `NURT_OK` | Weryfikacja albo część konstrukcji (`steps`, `atomic`) nie powiodła się, a skutek został wycofany; przyczyna wskazuje, co zawiodło. |
| `E_ROLLBACK_FAILED` | 2, 5, 6 | `NURT_OK` | Wycofanie nie mogło przywrócić wszystkiego; pliki są wymienione wraz z instrukcjami. |
| `E_LOG_NOOP` | 4 | `NURT_OK` | Brak takiej operacji w koszu albo nic do cofnięcia lub ponowienia. |
| `E_TRASH_EXPIRED` | 4 | `NURT_OK` | Wpis kosza wygasł; nic się nie zmieniło. |
| `E_LOG_CONFLICT` | 4 | `NURT_OK` | Bieżący stan różni się od stanu po operacji; różnice i możliwości wyboru są wymienione; nic się nie zmieniło. |
| `E_LOG_PARTIAL` | 4 | `NURT_OK` | Wpis jest częściowy: niektóre elementy zostały zwolnione; wywołanie żądało całego wpisu; nic się nie zmieniło. |
| `E_TRASH_CORRUPT` | 4, 5 | `NURT_E_IO` | Wpis kosza nie przeszedł kontroli integralności; jego dane są zachowane do naprawy. |
| `E_SANDBOX_CORRUPT` | 2, 5 | `NURT_E_IO` | Magazyn warstwy piaskownicy jest uszkodzony lub został podmieniony: manifest nie daje się odczytać, brakuje wpisu albo zmienił się właściciel magazynu; warstwa pozostaje do wglądu i nic nie zostało zatwierdzone. |
| `E_UNKNOWN_JOB` | 2 | `NURT_OK` | Nieznane zadanie w tle. |
| `E_JOB_STATE` | 5 | `NURT_OK` | Działanie nie jest dozwolone w bieżącym stanie zadania, na przykład wznowienie zadania, które nie jest wstrzymane. |
| `E_INTERACTIVE` | 4, 5 | `NURT_OK` | Program wymaga terminala albo odpowiedzi, której wywołanie nie podało: znany program interaktywny uruchomiony bez terminala albo pytanie programu na przechwyconym terminalu, do którego nie pasuje żaden wpis `answers`. Pole `fix` zawiera nieinteraktywną postać polecenia albo wywołanie z odpowiedzią. |
| `E_TEST_NO_FRAMEWORK` | 2 | `NURT_OK` | Nie rozpoznano frameworka testowego projektu. |
| `E_UNKNOWN_RUN` | 2 | `NURT_OK` | Nieznane uruchomienie testów. |
| `E_UNKNOWN_ANALYSIS` | 2 | `NURT_OK` | Nieznana analiza. |
| `E_OUTPUT_PARSE` | 5 | `NURT_OK` | Nie udało się odczytać wyjścia frameworka testowego lub analizatora; dołączony jest surowy wynik wykonania. |
| `E_NETWORK` | 2, 5 | `NURT_OK` | Błąd sieci: rozpoznawanie nazw, połączenie, TLS, serwer pośredniczący, przekierowania lub protokół. |
| `E_HASH_MISMATCH` | 5 | `NURT_OK` | Pobrany plik nie ma oczekiwanego skrótu; nie został zachowany. |
| `E_SERVICE` | 5 | `NURT_OK` | Menedżer usług zgłosił błąd. |
| `E_SERVICE_NOT_RUNNING` | 2, 5 | `NURT_OK` | Usługa w tle instancji nie działa. |
| `E_CATALOG` | 2 | `NURT_OK` | Jawnie skonfigurowanego katalogu programów nie można odczytać. |
| `E_GIT_NOT_REPOSITORY` | 2 | `NURT_OK` | Ścieżka nie leży wewnątrz repozytorium; `candidates` wymienia pobliskie repozytoria. Gdy w pobliżu nie ma repozytorium, `fix` to `git.init` tej ścieżki, z wyjątkiem ścieżki chronionej, która nie ma `fix`. |
| `E_GIT_REVISION` | 2 | `NURT_OK` | Rewizja jest nieznana, niejednoznaczna lub źle zbudowana. |
| `E_GIT_REF` | 2, 5 | `NURT_OK` | Nazwa referencji jest nieprawidłowa, istnieje, nie istnieje, nie jest scalona lub jest wyewidencjonowana gdzie indziej. |
| `E_GIT_DIRTY` | 4 | `NURT_OK` | Zmiany lokalne zostałyby nadpisane; nic się nie zmieniło. |
| `E_GIT_CONFLICT` | 5 | `NURT_OK` | Scalanie zakończyło się konfliktami; skutek jest zastosowany, a konflikty są wymienione. |
| `E_GIT_IN_PROGRESS` | 4 | `NURT_OK` | Trwa scalanie lub zmiana bazy albo żadne nie trwa, gdy jest wymagane. |
| `E_GIT_LOCKED` | 4, 5 | `NURT_OK` | Istnieje plik blokady repozytorium. |
| `E_GIT_NON_FAST_FORWARD` | 4 | `NURT_OK` | Historie się rozeszły tam, gdzie dozwolone jest tylko przewinięcie. |
| `E_GIT_NOTHING_TO_COMMIT` | 4 | `NURT_OK` | Nie ma nic do zatwierdzenia. |
| `E_GIT_HOOK` | 5 | `NURT_OK` | Hak zakończył się niezerowym kodem wyjścia; nie utworzono zatwierdzenia. |
| `E_GIT_SIGN` | 5 | `NURT_OK` | Nie udało się podpisać zatwierdzenia lub znacznika. |
| `E_GIT_AUTH` | 5 | `NURT_OK` | Uwierzytelnienie jest wymagane lub zostało odrzucone przez zdalne repozytorium. |
| `E_GIT_HOST_KEY` | 5 | `NURT_OK` | Klucz hosta zdalnego repozytorium jest nieznany lub się zmienił. |
| `E_GIT_PUSH_REJECTED` | 5 | `NURT_OK` | Zdalne repozytorium odrzuciło aktualizację co najmniej jednej referencji. |
| `E_GIT_PROTOCOL` | 5 | `NURT_OK` | Zdalne repozytorium złamało protokół albo brakuje mu wymaganej możliwości. |
| `E_GIT_UNSUPPORTED` | 2, 4 | `NURT_OK` | Funkcja repozytorium nie jest obsługiwana. |
| `E_GIT_HUNK` | 4, 5 | `NURT_OK` | Identyfikator fragmentu jest źle zbudowany lub nieznany, fragment zmienił się od chwili wymienienia albo wybranych wierszy nie można zastosować. |
| `E_GIT_CHECKPOINT` | 4, 6 | `NURT_OK` | Punkt kontrolny nie ma zapisanego indeksu albo jego zawartość nie zgadza się po przywróceniu; ścieżki są wymienione. |
| `E_GIT_WORKTREE` | 4 | `NURT_OK` | Drzewo robocze jest nieznane, jest głównym drzewem roboczym, jest zablokowane lub zawiera katalog roboczy. |
| `E_GIT_CONFIG` | 2, 4, 5 | `NURT_OK` | Konfiguracja repozytorium jest nieprawidłowa: wartości nie można sparsować lub brakuje wymaganego klucza. |
| `E_INTERNAL` | 0, 1, 2, 3, 4, 5, 5a, 6, 7 | `NURT_E_INTERNAL` | Błąd wewnętrzny; raport jest kompletny do tego miejsca. |

<a id="refusals-carry-a-way-forward"></a>

## Odmowy wskazują dalszą drogę

Każda odmowa silnika zawiera `fix`, jeden lub więcej programów gotowych do ponownego wysłania, albo `expected`, wartości, które miejsce przyjmuje. Wywołujący nigdy nie potrzebuje drugiego wywołania, aby dowiedzieć się, jak kontynuować. Reguły, według których budowana jest dalsza droga, są stałe i nie używają szacowania:

- `E_EXISTS`: `fix` zawiera ten sam program z `mode: overwrite` (`on_conflict: overwrite` dla polecenia, które ma ten parametr) oraz, dla `write`, program z `mode: append`.
- `E_NOT_FOUND`: dla zapisu, którego katalogu nadrzędnego brakuje, `fix` zawiera ten sam program z `parents: true`. Dla ścieżki, której ostatni istniejący katalog zawiera wpis o podobnej nazwie, `fix` zawiera program z tym wpisem. Nazwa jest podobna, gdy jej odległość edycyjna od zapisanej wynosi najwyżej 2, przy porównaniu obu małymi literami; z kilku wpisów brany jest najbliższy, a wpisy w tej samej odległości są porządkowane według nazwy; wpis, którego odległość nie jest mniejsza niż długość zapisanej nazwy, nie jest oferowany. Gdy żaden wpis nie jest podobny, odmowa nie ma `fix` i podaje brakującą ścieżkę.
- `E_MISSING_PARAM` dla wyliczenia: `fix` zawiera jeden program z najbezpieczniejszą wartością, a `expected` wymienia pozostałe wartości. Najbezpieczniejszą wartością jest ta, która tylko czyta, w przeciwnym razie ta, którą można cofnąć, w przeciwnym razie ta, którą można cofnąć, gdy poprzednia zawartość została zachowana, według `effects` polecenia w katalogu (wartość bez wpisu ma skutek polecenia); z równych wartości pierwsza jest ta, która nie nazywa operacji niszczącej (`delete`, `overwrite`, `replace`, `force`, `hard`, `reset`), a następnie pierwsza w kolejności katalogu.
- `E_UNKNOWN_PARAM` dla opcji wywołania: parametr żądania (`limit`, `max_chars`, `save_to`, `cursor`, `format`, `verbosity`, `diff`, `diff_context`, `language`, `base`, `accept`) zapisany w programie, którego polecenie nie ma parametru o tej nazwie, jest odrzucany z komunikatem, że jest opcją wywołania; `details.call_option` go nazywa, a `fix` zawiera program bez niego.
- `E_UNKNOWN_FIELD`: `expected` wymienia pola rekordów tego miejsca. Gdy parametr polecenia, które wytworzyło rekordy, wybiera inną postać rekordów, która ma to pole (`git.show` z `hunks: false` ma `subject`), `fix` zawiera program z tym parametrem, a `details.shape` nazywa parametr i jego wartość.

Program z `fix` jest kompletny i w wariancie A, więc jest wysyłany bez zmian.

<a id="parameters-that-took-their-default"></a>

## Parametry, które przyjęły wartość domyślną

Program, który coś zmienia i nie podaje parametru, którego wartość domyślna decyduje o skutku, ma tę wartość zgłoszoną: raport tekstowy przy szczegółowości `normal` ma wiersz `defaulted mode=auto` dla `write` bez `mode` oraz `defaulted cwd=/srv/app` dla `run` bez `cwd`. Lista jest składnikiem `defaulted` raportu (`command`, `param`, `value`). Parametry tego rodzaju są w katalogu oznaczone `report_default`. Program, który tylko czyta, nie ma takiego wiersza, a szczegółowość `quiet` go pomija.

<a id="errors-before-the-first-change-space"></a>

## Błędy przed pierwszą zmianą: miejsce

Zanim otworzy się transakcja skutku, wykonawca sumuje dla każdego woluminu bajty, które dodają zaplanowane zmiany (`size_after` minus `size_before` zmiany, która tworzy, zmienia lub rozszerza plik; zmiana bez `size_after` niczego nie dodaje), i porównuje sumę z miejscem, które wolumin oferuje kontu (`available`, ograniczonym pozostałym limitem, gdy `space.quota_aware` ma wartość `true`). Gdy suma jest większa, odpowiedzią jest `E_NO_SPACE` w etapie 5, a nic nie jest zmieniane. `details` zawiera `volume` (punkt montażu), `path` (pierwszy cel na woluminie), `needed`, `available` i `missing` (`needed` − `available`), wszystkie rozmiary w bajtach. Zmiana nazwy pliku na inny wolumin (`move` między woluminami) dodaje jego `size_after` do woluminu docelowego. Wolumin, którego nie można zidentyfikować lub zmierzyć, nie zatrzymuje skutku. Kontrola odrzuca tylko zapis, który się nie mieści; miejsce, którego kosz potrzebuje na zachowanie poprzedniej zawartości, nigdy nie jest powodem odmowy ani zatrzymania operacji (operacja, której poprzedniej zawartości nie można zachować, jest wykonywana i oznaczana jako nieodwracalna). Zapis, który się mieści, ale pozostawia mniej wolnego miejsca niż `space.warn_below`, jest stosowany, a raport zawiera notatkę `low_space`.

Objęte są polecenia, które deklarują `size_after` w swoim planie: `write`, `edit`, `patch`, `convert`, `copy` (kopia, która zapisuje zawartość; klon blokowy nie deklaruje niczego), `move` między woluminami, `archive.extract` oraz polecenia notatników. Polecenie, którego rozmiaru wyjścia nie można ustalić przed zapisem, nie deklaruje niczego i nie jest sprawdzane: `compress`, `decompress`, `archive.create` (rozmiar zależy od kompresji), `download` (rozmiar jest znany po pobraniu) i `git.clone`.

Wolne miejsce potrzebne koszowi na zachowanie poprzedniej zawartości nie jest powodem odmowy: operacja jest wykonywana, a raport zawiera alarm kosza.

<a id="errors-of-the-correction"></a>

## Błędy poprawiania

Błędnie zapisana nazwa polecenia, które zmienia system plików lub stan zdalny albo uruchamia program (`remvoe "/srv/a.txt"`), nigdy nie jest poprawiana samoczynnie. Odpowiedzią jest `E_AMBIGUOUS` w etapie 1; nic nie jest uruchamiane, a pierwszy z `candidates` jest programem z poprawnie zapisaną nazwą, gotowym do ponownego wysłania lub zaakceptowania przez `accept`. Błędnie zapisana nazwa polecenia, które tylko czyta, jest poprawiana, a program jest uruchamiany, podobnie jak nazwy zapisane inną wielkością liter lub synonimem.

Gołe słowo w miejscu typu tekst (`help run`, reguła `L25`) jest odczytywane jako tekst z jego znaków. W programie, który tylko czyta, program jest uruchamiany, a raport nazywa poprawkę (`corrected: help "run"`). W programie, który coś zmienia, odpowiedzią jest `E_AMBIGUOUS` z poprawionym programem, jak dla każdej prawdopodobnej poprawki.

Klucz `correction.auto_accept` (`none` lub `case_only`, domyślnie `none`) pozwala jednemu rodzajowi programu niejednoznacznego wykonać się bez `accept`. Z `case_only` błąd `E_AMBIGUOUS`, którego jedyny kandydat różni się od programu wyłącznie wielkością liter nazw poleceń i niczym więcej, jest wykonywany jako ten kandydat; raport nazywa poprawkę (reguła `L03`) i program, który został uruchomiony. Z `none` program nie jest uruchamiany, a kandydat jest oferowany jak dotąd.

Tekst z sekwencją ucieczki, której język nie ma (`"\d+"`, `"C:\proj\data"`), jest odczytywany według swojego miejsca. W miejscu wyrażenia regularnego jest tym wyrażeniem (`search "\d+" "/srv"` działa jako `search /\d+/ "/srv"`), a tekst zapisany jako ścieżka systemu Windows (`"C:\temp\new"`) w miejscu ścieżki jest tą ścieżką z odwrotnymi ukośnikami jako separatorami. Tekst jest zapisany jako ścieżka systemu Windows, gdy zaczyna się od litery dysku i `:\`, od `\\`, od `.\` albo od `..\`; w hoście z systemem Windows każdy tekst w miejscu ścieżki, który zawiera odwrotny ukośnik, jest odczytywany w ten sposób, więc `read "src\a.txt"` nie wymaga podwojonych odwrotnych ukośników. Tekst, w którym wszystkie odwrotne ukośniki są poprawnymi sekwencjami ucieczki (`"C:\\proj\\a.txt"`), jest odczytywany jak dotąd, a `\u` niepołączone z `{` (`"C:\users"`) jest sekwencją ucieczki, której język nie ma, a nie błędną sekwencją Unicode; `\u{…}` z nieprawidłową wartością pozostaje wszędzie `E_ESCAPE`. Te odczytania są prawdopodobne: w programie, który czyta, są stosowane i pokazywane, a w programie, który coś zmienia, odpowiedzią jest `E_AMBIGUOUS` z poprawionym programem. W każdym innym miejscu nieznana sekwencja ucieczki to `E_ESCAPE` w etapie 0, a `fix` wymienia cały program z tekstem zapisanym jako tekst surowy (`r"\d"`) oraz, dla ścieżki systemu Windows, z `/`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
