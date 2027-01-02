<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/trash.md -->
<!-- Responsibility:   Documents Log and file system contract. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="trash-and-file-system-contract"></a>

# Kontrakt kosza i systemu plików

Ten dokument określa kontrakt logu operacji (moduł
`nurt_contracts::log`) oraz interfejsu systemu plików (moduł
`nurt_contracts::fs`). Dokumentacja Rust obu modułów jest normatywna dla
sygnatur; ten dokument jest normatywny dla protokołu, gwarancji i semantyki
odniesienia implementacji testowych.

<a id="1-principles"></a>

## 1. Zasady

1. Pokrycie. Każda zmiana plików, wartości dostawców lub stanu repozytorium
   wykonana przez polecenie przechodzi przez transakcję mutacji i jest
   zapisywana w koszu. Jedyne wyjątki są wymienione w tabeli pokrycia
   (`tables/log-coverage.toml`, sekcja 13) i są zawsze raportowane z
   jawnym znacznikiem nieodwracalności.
2. Kolejność. Poprzednia zawartość każdego celu jest zachowywana, zanim
   cokolwiek zostanie zmienione. W każdej chwili awarii poprzednia zawartość
   istnieje w co najmniej jednym miejscu.
3. Priorytet miejsca. Wolne miejsce użytkownika ma pierwszeństwo przed
   koszem. Kosz nigdy nie powoduje niepowodzenia operacji
   użytkownika z powodu braku miejsca, kwalifikacji lub limitów: gdy
   dopuszczenie odmawia zachowania poprzedniej zawartości, operacja jest
   wykonywana bez zachowania, a cel jest oznaczany jako nieodwracalny.
   Awaria samego kosza podczas przenoszenia usuwanego celu do kosza
   (każdy błąd inny niż zmiana nazwy między urządzeniami, która przechodzi
   na kopię, oraz brak miejsca na tę kopię) powoduje niepowodzenie operacji
   przy celu pozostawionym na miejscu; usunięcie nigdy nie kasuje danych po
   tym, jak kosz nie zdołał ich zachować.
4. Jawność. Brak pokrycia jest zawsze widoczny w wyniku. Wyniki nigdy nie
   podają, do kiedy operację można cofnąć.

<a id="2-concepts"></a>

## 2. Pojęcia

Termin zmiana jest zdefiniowany w [słowniku](glossary.md#change).

| Termin | Znaczenie |
|---|---|
| Operacja | Jeden etap skutków jednego programu; jeden numer (`OpId`), jeden wpis na konto, jedna część wpisu na wolumin. |
| Cel | Jeden adres zmieniany przez operację: wpis systemu plików albo klucz dostawcy (`TargetPath`). Drzewo katalogów usuwane lub tworzone w całości jest jednym celem. |
| Tryb zachowania | Sposób zachowania poprzedniego stanu celu (`PreserveMode`, sekcja 5). |
| Stan wpisu | Trwały stan wpisu (`EntryState`, sekcja 6). |
| Stan operacji | Stan pokazywany językowi (`OpState`): `available`, `partial`, `expired`, `undone`. |

Numery operacji tworzą jeden ciąg na konto, zaczynający się od 1. Odczyty i
podglądy nie zużywają numerów. Numery są unikalne, ale niekoniecznie gęste.

### 2.1 Kosz poleceń i kosz

Kosz ma dwie części. Kosz poleceń (`nurt.log`) przechowuje sekwencję
numerów operacji (`seq`), indeks operacji konta (`ops.jsonl`, jeden wiersz na
polecenie) i blokadę konta (`account.lock`). Kosz (`nurt.trash`) jest
katalogiem kosza jednego woluminu: przechowuje wpisy z poprzednią
zawartością każdego zmienionego, przeniesionego lub usuniętego celu.
Zawartość trafia do kosza przez zmianę nazwy, która działa tylko w obrębie
jednego systemu plików, dlatego każdy wolumin ma własny kosz, a kosz
poleceń jest jednym katalogiem konta.

| Część | Katalog systemowy (po `sudo nurt setup`) | Bez katalogu systemowego |
|---|---|---|
| kosz poleceń | `/var/lib/nurt.log/<uid>` (Linux), `/Library/Application Support/Nurt/nurt.log/<uid>` (macOS) | `.nurt/nurt.log` w najwyżej położonym zapisywalnym katalogu woluminu katalogu stanu |
| kosz woluminu systemowego | `/var/lib/nurt.trash/<uid>` (Linux), `/.nurt.trash/<uid>` (macOS) | `.nurt/nurt.trash` w punkcie montowania, gdy konto może w nim pisać, w przeciwnym razie w najwyżej położonym zapisywalnym katalogu celu na woluminie |
| kosz innego woluminu | `<punkt montowania>/.nurt.trash/<uid>` | jak wyżej |

`nurt setup`, uruchamiane jednorazowo przez administratora, zakłada katalogi
główne z użytkownikiem i grupą `0` oraz trybem `0711`, a katalog konta
wywołującego (`SUDO_UID`) z trybem `0700`. Kosz wybiera katalog systemowy,
gdy tylko on istnieje, i przenosi do niego wpisy katalogu używanego wcześniej:
jedna zmiana nazwy na wpis i tylko wtedy, gdy w tamtym katalogu nie ma
otwartej transakcji. Rejestr konta (`volumes.json`) zapisuje wcześniejszy
katalog, dzięki czemu katalog wskazany w manifeście lub w wierszu indeksu jest
tłumaczony na bieżący. Pliki `seq` i `ops.jsonl` przechodzą w ten sam sposób do katalogu kosza
poleceń. Klucz `nurt-trash.dir_name` (domyślnie `.nurt`) nazywa
katalog z `nurt.log` i `nurt.trash` używany bez katalogów systemowych; Windows
używa go zawsze.

Kosz zapisuje wyłącznie katalogi użytkownika, jako który pisze:
efektywnego użytkownika procesu albo konta, którego kosz prowadzi proces
administratora (`privilege: elevated`). Katalog stanu lub katalog kosza
innego użytkownika jest odrzucany, więc proces administratora uruchomiony
z katalogiem stanu konta nigdy nie zapisuje własnych plików w koszu tego
konta. Plik wpisu, którego proces nie może odczytać, oznacza wpis uszkodzony
(`E_TRASH_CORRUPT`); pozostałe wpisy pozostają dostępne.

Katalog kosza woluminu jest wspólny dla każdego konta pracującego na
woluminie. Wpis i jego nagrobek zapisują konto, które je utworzyło (katalog
stanu konta). `history`, `undo` i `redo` widzą tylko wpisy konta
wywołującego; wpisy zapisane, zanim konto zaczęto zapisywać, nie mają takiego
rekordu i są widoczne dla każdego konta. Odzyskiwanie dokańcza wpis innego
konta, ale jego wiersz indeksu i jego znacznik pozostawia temu kontu.

Konta z oddzielnymi katalogami stanu numerują swoje operacje lokalnie.
Wyłączne utworzenie znacznika `pending/<N>` rozstrzyga, kto jest właścicielem
numeru. Transakcja, która przegrywa to zajęcie (znacznik lub wpis o tym numerze
już istnieje), pobiera nowy numer i próbuje ponownie, co najwyżej osiem razy,
dopóki nie ma jeszcze otwartej żadnej części; dopiero wtedy kosz jest
porzucany dla tej operacji. Poprzednia zawartość jest wtedy zachowywana przez
kaskadę ścieżek zachowania (inne miejsce na woluminie, katalog stanu, inny
wolumin, wynik, plik obok wyniku, pamięć) i, gdy przechowuje ją plik, jest
wskazana przez wpis. Dopiero gdy żadna ścieżka jej nie przyjmuje, cel jest
oznaczany jako nieodwracalny z `trash_error` lub `no_space_for_copy`, a
`detail` znacznika zawiera pełny alarm: że operacji nie można cofnąć, dlaczego oraz
każdą wypróbowaną ścieżkę.

<a id="3-transaction-protocol"></a>

## 3. Protokół transakcji

Wykonawca otwiera transakcję przez `LogStore::begin`, przekazuje ją do
etapu skutków jako `&mut dyn MutationTx` i zatwierdza ją lub wycofuje po
powrocie etapu. Etap nigdy nie zatwierdza.

1. Deklaracja i zachowanie. Etap deklaruje każdy cel przez
   `MutationTx::preserve`, w jednym wywołaniu lub w partiach. Dla każdego celu
   kosz wybiera tryb zachowania, korzystając z `Admission`; przypisuje
   numer operacji przy pierwszym wywołaniu, zapisuje wpis w stanie `prepared`
   i zachowuje poprzedni stan wszystkich zadeklarowanych celów przed
   powrotem. `preserve` nie jest dozwolone po pierwszej zmianie. W wywołaniu
   deklarującym co najmniej 64 cele poprzednia zawartość małego pliku (co
   najwyżej 4096 bajtów, jedna nazwa, bez atrybutów rozszerzonych, ACL i
   strumieni) jest przechowywana w manifeście wpisu zamiast w bloku na plik
   (magazyn `copy`, sekcja 5); manifest jest zapisywany ponownie, trwale,
   zanim `preserve` zwróci wynik.
2. Zastosowanie. Etap zmienia cele przez `MutationTx::apply`. Nowa zawartość
   jest zapisywana do pliku tymczasowego w katalogu celu, wypełnianego albo
   przez kosz (`Mutation::WriteBytes`), albo przez etap za pomocą uchwytu
   zwróconego przez `MutationTx::stage` (`Mutation::CommitStaged`), i
   przełączana atomowo. Metadane poprzedniego pliku są przenoszone przez
   kosz. W transakcji z co najmniej 64 celami kosz nie opróżnia
   każdego nowego pliku i katalogu zaraz po zmianie; opróżnia je wszystkie
   jednym wywołaniem `FsWrite::sync_paths` przed jakimkolwiek innym rodzajem
   zmiany i przed zatwierdzeniem. Jest to bezpieczne, ponieważ poprzedni stan
   każdego celu jest trwały przed jego zmianą, a wpis pozostaje `prepared` do
   zatwierdzenia: awaria przed opróżnieniem jest wycofywana przez
   odzyskiwanie, które przywraca każdy cel nieposiadający zapisanego
   poprzedniego stanu, niezależnie od tego, jaka część nowej zawartości
   dotarła na dysk (sekcja 4). Nic nie jest zatwierdzane, zanim opróżnienie
   zwróci wynik; nieudane opróżnienie wycofuje transakcję. Gdy wolumin
   istniejącego zwykłego pliku nie ma miejsca na plik pośredni (`E_NO_SPACE`
   podczas tworzenia lub wypełniania pliku pośredniego), a nowa zawartość nie
   powiększa pliku (`WriteBytes` i `CopyFrom` co najwyżej o rozmiarze pliku,
   `WriteAt` kończący się wewnątrz pliku, `SetLength` nie większy niż rozmiar),
   kosz zapisuje zawartość w samym pliku, po zachowaniu poprzedniej
   zawartości: przez kopię we wpisie albo, gdy ta kopia zawodzi z braku
   miejsca, przez kaskadę ścieżek zachowania. Wpis zapisuje cel jako zapisany w
   miejscu, tak aby wycofanie i `undo` przywracały zawartość przez zapisanie jej
   z powrotem. Zmiana, która powiększa plik, `CommitStaged` i zmiana pliku, który
   nie istnieje, nie są zapisywane w miejscu: kończą się błędem
   `E_NO_SPACE` i nic nie jest zmieniane. Brak miejsca dla samego kosza nigdy
   nie kończy operacji błędem: ani kopia poprzedniej zawartości, ani
   przeniesienie poprzedniego pliku lub zastąpionego celu do wpisu, ani
   zatwierdzenie.
3. Oczekiwany stan. `TargetSpec::expect` (`unchecked`, `absent`, znacznik
   encji lub skrót zawartości) jest sprawdzany atomowo ze zmianą.
   Niezgodność kończy się błędem `E_STALE` i wycofuje całą transakcję.
   Znacznik encji ma postać `size-modified-volume-low-high` w zapisie
   szesnastkowym, opcjonalnie z dopiskiem `-sha256:<digest>`; znaczniki bez
   skrótu są akceptowane. Znacznik jest nieprzejrzysty: jego postać zależy od
   sposobu jego utworzenia. Czasy modyfikacji plików mają ziarnistość do 2 s
   (FAT), a na ZFS i ext4 bez znaczników czasu multigrain kilka milisekund,
   więc przepisanie pliku o tym samym rozmiarze w obrębie tej ziarnistości
   pozostawia rozmiar i czas bez zmian. Znacznik ze skrótem jest dlatego
   porównywany także ze skrótem bieżącej zawartości. Etap odczytu, który
   odczytał zawartość (`read`, `lines`, `edit`, `convert`, `compress`,
   notatniki), umieszcza w znaczniku skrót zwróconych bajtów, więc `edit`,
   `convert` lub `compress` po takim odczycie odrzuca cudze przepisanie o tym
   samym rozmiarze z `E_STALE`. Znaczniki utworzone wyłącznie z metadanych
   (`list`, `find`, `info`, zastosowanie git, `write`/`copy`/`remove` ścieżek,
   których nie odczytały) są sprawdzane po metadanych, jak dotąd; przepisanie
   o tym samym rozmiarze w obrębie ziarnistości znaczników czasu nie jest dla
   nich wykrywane. Zegary: sprawdzenie opiera się na zegarze lokalnym tylko w
   śledzeniu zmian (patrz niżej); pamięci podręczne atrybutów NFS oraz zegar
   systemu plików różniący się od zegara lokalnego o więcej niż 3 s nie są
   objęte.
4. Zewnętrzni zapisujący. Cele zapisywane przez bibliotekę (osadzony silnik
   bazy danych, zapisujący indeks repozytorium) lub przez uruchomiony program
   są deklarowane z akcją `external_write`; kosz zachowuje ich pełną
   poprzednią zawartość przez klon lub kopię. Po zakończeniu pracy
   zapisującego etap raportuje zmiany przez `MutationTx::observe_external`.
   Zadeklarowane cele zewnętrzne, które nie zostały zgłoszone, są usuwane z
   wpisu przy zatwierdzeniu, a ich kopie zwalniane. Zmiany wykryte skanowaniem
   bez zadeklarowanego celu są zapisywane jako nieodwracalne
   (`previous_content_not_kept`), chyba że istnieje kopia. Katalogi usunięte
   przez program są rejestrowane przez
   `MutationTx::observe_removed_directories`: wpis zachowuje ich bity uprawnień
   i czasy modyfikacji oraz, gdy skan je odczytał, właściciela, atrybuty
   rozszerzone i listę ACL, a cofnięcie i wycofanie tworzą je ponownie przed
   plikami, które się w nich znajdowały.
   Katalog zadeklarowany
   działaniem `create_tree` (`git.init`, `git.clone`) jest zapełniany przez
   własną operację, więc to, co leży w nim przy cofnięciu operacji, nie jest
   zmianą innego programu: `undo` usuwa drzewo bez `on_conflict`, a nadal
   zgłasza konflikt dla ścieżki, którą zmienił w nim późniejszy wpis dziennika.
5. Skutki poza systemem plików. Żądania sieciowe, zatrzymane procesy, zmienione
   usługi i zainstalowane pakiety są zapisywane przez
   `MutationTx::mark_irreversible`. Transakcja może składać się wyłącznie ze
   znaczników.
6. Zapisy wyłączone. Zapisy, które z założenia są poza koszem i nigdy nie
   są cofane (obiekty adresowane zawartością dodawane do magazynu obiektów
   repozytorium), są zapisywane przez `MutationTx::record_exempt`.
7. Zatwierdzenie lub wycofanie. `MutationTx::commit` czyni zmiany trwałymi, a
   wpis `committed`, i zwraca `OpHandle` dla raportu. Transakcja, która niczego
   nie zmieniła i niczego nie oznaczyła, zwraca uchwyt z `op: null` i żaden
   wpis nie istnieje. `MutationTx::rollback` przywraca każdy dotąd zmieniony
   cel, w odwrotnej kolejności. Porzucenie transakcji bez zatwierdzenia
   wycofuje ją.
8. Sprawdzenia po zmianie. Etap może sprawdzić wynik, zanim wykonawca
   zatwierdzi (walidacja, diagnostyka); w razie niepowodzenia wykonawca
   wycofuje z przyczyną `validate_failed`, a wynik ma status `rolled_back`.
   Sprawdzenie po zatwierdzeniu (`verify`) używa
   `LogStore::rollback_committed`, które tworzy wpis rodzaju `undo` i
   oznacza wpis źródłowy jako cofnięty z przyczyną `verify_failed`.
   Niepowodzenia wykryte przed zatwierdzeniem nie tworzą nowego wpisu.

Po niepowodzeniu metody `MutationTx` transakcja jest wycofywana, a każde
dalsze wywołanie kończy się błędem `E_ROLLED_BACK`. Naruszenie protokołu
(`preserve` po zmianie, niezadeklarowany cel, mutacja niezgodna z
zadeklarowaną akcją) jest defektem wywołującego: kompilacje testowe wpadają w
panikę, kompilacje produkcyjne kończą się błędem `E_STAGE_FAILED` i wycofują.

<a id="31-common-operations"></a>

### 3.1 Typowe operacje

| Operacja | Deklaracja (`TargetAction`, `Expect`) | Mutacja |
|---|---|---|
| Zastąpienie zawartości pliku | `modify`, znacznik encji etapu odczytu | `write_bytes` albo `stage` i `commit_staged` dla zawartości strumieniowanej |
| Utworzenie pliku | `create`, `absent` | `write_bytes` lub `commit_staged` |
| Dopisanie | `append` | `append_bytes` |
| Zapis od przesunięcia, zmiana długości | `modify` / `truncate` | `write_at` / `set_length` |
| Usunięcie pliku lub drzewa katalogów | `delete` | `remove` |
| Zmiana nazwy lub przeniesienie, także między woluminami | `rename { to, replace }` | `rename` |
| Zastąpienie wpisu wpisem innego rodzaju | `replace` | `remove`, a następnie mutacja tworząca |
| Utworzenie katalogu lub dowiązania | `create` / `link` | `create_dir`, `create_link`, `create_hard_link` |
| Zmiana metadanych | `attributes` | `set_meta` |
| Ustawienie lub usunięcie wartości dostawcy | `modify` / `delete` na celu dostawcy | `provider_set` / `provider_remove` |
| Kopiowanie klucza dostawcy z poddrzewem albo wartości | `create`, `absent`, na miejscu docelowym | `provider_copy` z klucza źródłowego |
| Cofnięcie zmiany celu dostawcy | `modify` na zmienionym celu | `provider_restore` z zachowaną migawką |
| Biblioteka sama zapisuje plik | `external_write` | `observe_external` po zapisie |
| Nowe drzewo wypełniane przez operację | `create_tree` | zapisy wewnątrz nie są deklarowane |

Kilka plików zmienionych jednym poleceniem to jedna transakcja i jedna
operacja, raportowana jako operacja zbiorcza i cofana w całości.

<a id="32-command-level-operations"></a>

### 3.2 Operacje na poziomie polecenia

`FileOp` łączy deklarację i mutację każdego wiersza powyższej tabeli (`write`,
`create`, `append`, `write_at`, `set_length`, `remove`, `rename`, `copy`,
`copy_over`, `create_dir`, `create_link`, `create_hard_link`, `set_meta`), z
`expect` i `size_hint` jako ustawieniami opcjonalnymi. `apply_ops(tx, ops)`
wykonuje jeden przebieg protokołu: deklaruje i zachowuje każdy cel jednym
wywołaniem `preserve`, a następnie stosuje mutacje po kolei. Poprzedni wpis celu
zadeklarowanego jako `replace` jest usuwany przed mutacją, która tworzy nowy;
dowiązanie pod tą ścieżką jest zastępowane samo, a plik, który wskazuje,
pozostaje bez zmian. Polecenie nigdy więc nie wybiera trybu zachowania,
kolejności protokołu ani strategii między woluminami; robi to kosz.

Zawartość strumieniowana i zapisy biblioteki zachowują jawną postać:
zadeklaruj wszystkie cele przez `preserve`, a następnie `stage` i
`commit_staged` dla każdego pliku albo `observe_external` po zapisaniu pliku
przez bibliotekę. Zastosowanie mutacji do niezadeklarowanego celu jest
naruszeniem protokołu (sekcja 3).

`AfterState.meta`, gdy jest obecne, zawiera metadane odczytane przez kosz
po zmianie, aby wywołujący zapisujący stan plików (indeks repozytorium) nie
powtarzali `stat`.

<a id="4-crash-guarantees-and-recovery"></a>

## 4. Gwarancje awaryjne i odzyskiwanie

| Moment awarii | Stan po odzyskiwaniu |
|---|---|
| Przed przejściem wpisu w `prepared` | Nic się nie zmieniło; brak wpisu. |
| Po `prepared`, podczas zachowywania lub zastosowania | Wpis jest wycofywany: cele, których bieżący skrót równa się skrótowi sprzed zmiany, pozostają bez zmian; cele ze skrótem po zmianie lub nieznanym są przywracane z zachowanych danych; pliki tymczasowe są usuwane. Wpis przechodzi w `undone` z przyczyną `crash`. |
| Podczas wycofywania (`rolling_back`) | Wycofanie jest dokańczane; jest idempotentne. |
| Po `committed` | Wpis jest kompletny i można go cofnąć. |
| Podczas odzyskiwania miejsca (`expiring`) | Usuwanie danych wpisu jest dokańczane. |
| Manifest nie przechodzi kontroli integralności | Wpis przechodzi w `corrupt`; jego dane są zachowywane do ręcznego ratowania. |
| Wycofania nie da się wykonać: nie można odnaleźć poprzedniej zawartości celu albo katalog, który zawierał cel, już nie istnieje | Nic nie jest zmieniane; wpis przechodzi w `corrupt`, a jego dane są zachowywane do ręcznego ratowania. Wpis nie jest ponawiany. |

Manifest operacji z co najmniej 256 celami ma wersję formatu 2: rekordy celów
są spakowane (`targets_z`: tablica JSON skompresowana Zstandard, Base64), a
skrót obejmuje rozpakowany manifest. Elementy wpisu cofnięcia lub ponowienia
są pakowane w ten sam sposób (`items_z`), dzięki czemu wpis cofnięcia wielu
plików pozostaje proporcjonalny do ich liczby z małą stałą. Kosz zapisany
przed tym formatem jest odczytywany bez zmian (wersja 1); czytnik wersji 1
odrzuca wersję 2 i niczego nie zmienia.

`LogStore::recover` działa przed pierwszą transakcją procesu i przed
pierwszą operacją po restarcie; wygasza także przeterminowane wpisy.
Przebieg wygaszania odczytuje każdy wpis każdego woluminu kosza, także
wpisy innych kont, więc host uruchamiany często może ustawić odstęp
przeglądu (`LogBuilder::review_interval`; program `nurt` ustawia 60
sekund). W odstępie po przeglądzie `recover` pomija przebieg wygaszania, chyba
że zmienił się rozruch, konto wykonało operację (zmieniła się długość jego
indeksu operacji) albo zmieniły się ustawienia retencji. `undo` i `redo`
wykonują przebieg wygaszania według tej samej zasady, zanim odczytają wpisy,
więc wpis, który późniejsze operacje wyprowadziły poza limit kroków, nigdy nie
zostaje cofnięty w odstępie przeglądu. Zapis ostatniego
przeglądu to plik `review-stamp.json` w katalogu stanu. Usługa miejsca,
`sweep`, `trash.limits`, `trash.pin` i `trash.purge` nie korzystają z
odstępu. Program `nurt` wykonuje przebieg `recover` w osobnym wątku
(`LogBuilder::review_in_background`), najwyżej raz na odstęp także po
operacjach konta, więc kosz działa, zanim przebieg się
zakończy; `undo` i `redo` wpisu odczytują wtedy tylko ten wpis, aby sprawdzić
jego limity kroków i wieku. Plik `review-attempt.json` w katalogu stanu zapisuje
początek takiego przebiegu, więc rozpoczyna go jeden program na odstęp. Program
jednego polecenia czeka na rozpoczęty przez siebie przebieg po wypisaniu wyniku
najwyżej 2 sekundy; czas oczekiwania podwaja się, do 128 sekund, z każdym kolejnym
przebiegiem, który przerwał koniec programu. Wpis może więc przeżyć swój limit wieku najwyżej o długość odstępu, a
wpisy dodawane przez inne konta mogą w tym czasie przekraczać budżet rozmiaru.
Przebieg wygaszania odczytuje manifest wpisu innego konta, ale nie jego plik
stanu, ponieważ wygasza wyłącznie wpisy własnego konta. Systemy
plików bez trwałych metadanych po opróżnieniu mają kosz domyślnie
wyłączony.

<a id="5-preserve-modes"></a>

## 5. Tryby zachowania

| Tryb | Zastosowanie | Cofnięcie |
|---|---|---|
| `moved` | usunięcie; nadpisany cel przeniesienia | przenosi wpis z powrotem |
| `exchange` | nadpisanie przez atomową zamianę nazw | przenosi starą zawartość z powrotem |
| `replace_backup` | nadpisanie w systemie Windows, nazwa kopii zapasowej wywołania replace | jak `exchange` |
| `hardlink` | nadpisanie, twarde dowiązanie do starej zawartości przed zastąpieniem | jak `exchange` |
| `clone` | klon starej zawartości współdzielący bloki | zapisuje klon z powrotem |
| `copy` | kopia bajtowa starej zawartości, w bloku wpisu lub, dla małych plików operacji z wieloma celami, w manifeście (`inline`, szesnastkowo) | zapisuje kopię z powrotem |
| `none` | poprzednia zawartość niezachowana; zawsze ze znacznikiem nieodwracalności | niemożliwe |
| `created` | cel nie istniał | przenosi nowy wpis do wpisu cofnięcia |
| `meta` | wyłącznie zmiana metadanych | przywraca zapisane metadane |
| `ref` | referencje i indeks repozytorium, przechowywane jako pliki | przywraca zapisane pliki |
| `value` | wartość dostawcy lub poddrzewo klucza | przywraca migawkę, łącznie z nieobecnością |
| `append` | dopisanie, kosz referencji; poprzednia długość i skrót prefiksu | obcina |
| `rename` | zmiana nazwy w obrębie woluminu | zmienia nazwę z powrotem |
| `external` | skutek poza systemem plików; ze znacznikiem nieodwracalności, chyba że wpis przechowuje operację odwrotną | wykonuje operację odwrotną, jeżeli istnieje |

Jeden wpis może łączyć kilka trybów dla swoich celów (na przykład twardy reset:
`ref`, `append`, tryby nadpisania, `moved` i `created`). Sprawdzenie
cofnięcia obejmuje każdy cel wpisu, niezależnie od jego trybu.

Domyślną strategią nadpisania jest `exchange` z przejściem na `clone`, `copy`
i `none`. Plik z więcej niż jednym twardym dowiązaniem jest zapisywany w
miejscu, tak aby wszystkie nazwy widziały nową zawartość; jego poprzednia
zawartość jest zachowywana przez klon lub kopię, a raport pokazuje
`hardlink_set_preserved`.

<a id="6-entry-states"></a>

## 6. Stany wpisu

| Stan wpisu | Stan operacji | Znaczenie |
|---|---|---|
| `prepared` | nie jest wymieniany | Zachowywany lub stosowany; wycofywany po awarii. |
| `committed` | `available` | Można cofnąć. |
| `rolling_back` | nie jest wymieniany | Wycofanie w toku. |
| `partial` | `partial` | Część elementów zwolniona dla miejsca lub cofnięta pojedynczo; resztę można cofnąć. |
| `undone` | `undone` | Cofnięty w całości; przyczyna `undo`, `rolled_back`, `crash`, `verify_failed` lub `validate_failed`. |
| `expiring` | `expired` | Odzyskiwany. |
| `expired` | `expired` | Dla `history` pozostaje tylko nagrobek. |
| `corrupt` | `expired` | Nie przeszedł kontroli integralności albo nie dało się go wycofać po awarii. |

<a id="7-admission-and-space-priority"></a>

## 7. Dopuszczenie i priorytet miejsca

Przed zachowaniem celu kosz pyta `Admission`. Dopuszczenie zachowuje
poprzednią zawartość tylko wtedy, gdy zachodzi wszystko naraz: wolumin
kwalifikuje się (`Admission::eligibility`), usługa miejsca działa, wolne
miejsce po zapisie pozostaje co najmniej na poziomie rezerwy plus marginesu, a
budżet rozmiaru jest zachowany. W przeciwnym razie zwalnia najstarsze wpisy w
ramach synchronicznego budżetu czasu; gdy to nie wystarcza, zwraca `skip` z
przyczyną raportowaną użytkownikowi (`trash_inactive`, `no_space_for_copy`,
`too_large_for_trash`, `network_volume`, `removable_volume`). Dopuszczenie
nigdy nie kończy się niepowodzeniem.

| Stan woluminu | Warunek | Zachowanie |
|---|---|---|
| `normal` | wolne miejsce na poziomie progu miękkiego lub powyżej | dane akceptowane; wygasanie tylko według limitów |
| `soft` | między rezerwą a progiem miękkim | dane akceptowane tylko wtedy, gdy wolne miejsce po zapisie pozostaje co najmniej na poziomie rezerwy plus marginesu; odzyskiwanie miejsca w tle |
| `hard` | poniżej rezerwy | dane nie są akceptowane; natychmiastowe odzyskiwanie miejsca |
| `emergency` | poniżej połowy rezerwy | jak `hard`, odzyskiwanie miejsca na wszystkich rdzeniach, wywołujący nie czekają |

Kosz jest domyślnie nieaktywny na woluminach sieciowych, wymiennych i
opartych na pamięci oraz na woluminach bez trwałych metadanych; jest aktywny
na woluminach overlay, gdzie wpisy warstw niższych są zachowywane przez
kopię.

Niedostępny wolumin zapisany w `volumes.json` (odmontowany zasób, zablokowany
serwer NFS lub SMB) nigdy nie blokuje uruchomienia. Moduł miejsca odpytuje każdy
zapisany wolumin w wątku pomocniczym i czeka na wszystkie odpowiedzi nie dłużej
niż `space.volume_probe_ms` (domyślnie `1500`) łącznie. Wolumin, który nie
odpowiada w tym czasie albo odpowiada błędem, jest pomijany do końca sesji z
jedną zwięzłą notatką, a nie błędem; pozostałe woluminy działają jak zwykle.
Operacja, której cel leży na pominiętym woluminie, kończy się błędem `E_TIMEOUT`
(brak odpowiedzi) lub `E_IO` (błąd), problemem `volume_unavailable` i wskazówką, aby
zamontować wolumin lub sprawdzić zasób. Wolumin pozostaje w `volumes.json`; jest
odpytywany ponownie przy następnym uruchomieniu i po minucie. Na uruchomienie
samego modułu czeka się co najwyżej czterokrotność tego limitu; uruchomienie, które
trwa dłużej, jest zgłaszane jako problem kosza, a dopuszczenie uznaje usługę
za wyłączoną do jego zakończenia. Odzyskiwanie i każdy inny odczyt katalogów
kosza konta pomijają pominięty wolumin, więc nie czekają na niego. Program,
który zmienia zapisaną w nim ścieżkę leżącą na pominiętym woluminie, kończy się
niepowodzeniem przed uruchomieniem z problemem `volume_unavailable`; ścieżka na
dostępnym woluminie nigdy nie jest odrzucana z powodu innego woluminu. Pominięte
woluminy są wymieniane raz na strumieniu błędów pierwszego wywołania procesu
(także przy szczegółowości `quiet`) oraz przez `nurt doctor`.

<a id="8-undo-and-redo"></a>

## 8. Cofnięcie i ponowienie

| Selektor | Semantyka | Wpis |
|---|---|---|
| `last` | najnowszy dostępny wpis sesji, który nie jest cofnięciem | `undo`, zakres `op` |
| `op` | jeden wpis, w całości | zakres `op` |
| `to { after, all_sessions }` | wszystkie dostępne wpisy nowsze niż `after`, od najnowszego, jako jedna transakcja; inne sesje są pomijane i raportowane, chyba że `all_sessions` | zakres `to` |
| `file { path, since }` | najnowsze wpisy, które dotknęły jednego pliku, tylko dla tego pliku; wpisy źródłowe stają się `partial` | zakres `file` |
| `to { after: 0, all_sessions: false }` | cała sesja: polecenie `undo session: true` oraz `undo since:` z numerem lub znacznikiem, który nadaje `after` numer znacznika | zakres `to` |
| `paths { op, paths }` | wybrane elementy jednego wpisu; wpis pozostaje `partial`, dopóki wszystkie elementy nie zostaną cofnięte | zakres `paths` |

Kontrola konfliktów porównuje bieżący skrót każdego elementu ze skrótem
zapisanym po operacji (dla zachowanych danych: skrótem sprzed) dla całego
wyboru przed pierwszym zapisem. Katalog utworzony przez operację jest
porównywany po rodzaju i bitach uprawnień; wpisy w nim, których nie usuwa
żaden element wyboru, są różnicami rodzaju `created`, a dowiązanie uznaje się
za zmienione, gdy długość jego celu jest inna. Wpis w katalogu, któremu nowszy
element wyboru zmienił nazwę, jest porównywany pod obecnym adresem; wpis
w katalogu usuniętym przez nowszy element jest porównywany po powrocie tego
katalogu. Przy `on_conflict: report` (domyślnie)
różnice kończą się błędem `E_LOG_CONFLICT` i nic się nie zmienia; `force`
mimo to cofa i zachowuje bieżącą zawartość we wpisie cofnięcia, a w pliku
tekstowym zmienionym po operacji cofa tylko zmiany operacji (trójstronne
scalenie zawartości przed, po i teraz; późniejsza zmiana tych samych wierszy,
zawartość binarna albo niezachowana zawartość po operacji kończy się błędem
`E_LOG_CONFLICT`) i nadpisuje każdą inną różnicę; `merge` wykonuje to samo
scalenie ściśle: każda różnica, która nie jest zmianą tekstu (usunięty lub
zastąpiony wpis, późniejsza zmiana atrybutów, późniejsza zmiana nazwy), kończy
się błędem `E_LOG_CONFLICT` z przyczyną `not_content_change` albo
`later_entry_beyond_content`, a wynik wymienia każdy scalony plik z cofniętymi i
zachowanymi fragmentami; `restore` przywraca cały plik i usuwa późniejsze zmiany;
`include_later` cofa także późniejsze wpisy dotykające tych samych elementów;
`partial` cofa pozostałe elementy wpisu częściowego; `abort` niczego nie
zmienia. Cofnięcie jest samo wpisem z własnym numerem; zachowuje bieżący stan
każdego przywracanego elementu, więc można je ponowić. Zawartość pliku jest
przywracana tylko w miejsce zwykłego pliku: katalog albo dowiązanie, które
zajęło jego miejsce, trafia najpierw do wpisu cofnięcia. Późniejsza zwykła
operacja na tych samych elementach unieważnia `redo` przez kontrolę
konfliktów.

Zawartość po operacji, wspólny przodek scalenia, jest zachowywana przy zmianie
zawartości pliku tekstowego, w każdym kodowaniu odczytywanym przez scalanie,
przez `modify`, `append` i `truncate`. Plik do 64 KiB jest zachowywany w manifeście (`after.content`,
w granicy 256 KiB na operację). Większy plik do 8 MiB jest zachowywany w pliku
`after.<index>.zst` katalogu wpisu, skompresowany algorytmem Zstandard na
poziomie 3, w granicy 32 MiB na operację; manifest zapisuje liczbę jego bajtów
w `after.content_file`, a bajty te wliczają się do bajtów utrzymywanych przez
wpis. Scalenie używa pliku tylko wtedy, gdy SHA-256 jego zawartości jest równy
skrótowi zapisanemu po operacji; brakujący albo uszkodzony plik oznacza
zawartość niezachowaną. Gdy wpis nie zachowuje zawartości po operacji,
scalenie pobiera ją z nowszych wpisów tego samego pliku (najwyżej 256, od
najstarszego): zawartość, którą taki wpis zachował przed swoją zmianą albo po
niej, jeśli jej SHA-256 jest równy zapisanemu skrótowi.

Scalenie dekoduje trzy zawartości jednym kodowaniem: według znacznika
kolejności bajtów, a bez niego według wykrycia kodowania (UTF-8, UTF-16,
windows-1250, iso-8859-2, windows-1252, ibm852). Zawartość złożona wyłącznie
ze znaków ASCII pasuje do każdego kodowania bez znacznika kolejności bajtów
oprócz UTF-16. Różne kodowania albo znacznik kolejności bajtów tylko w części
zawartości kończą się powodem `encoding_mismatch`; operacja, która zmieniła
wyłącznie końce wierszy, kończy się powodem `eol_conflict`. Scalony tekst jest
zapisywany w kodowaniu i ze znacznikiem kolejności bajtów pliku.

Gdy kilka operacji wyboru zmieniło jeden plik, ich cofnięcie jest scalane
jako łańcuch od najnowszej: cofnięcie najnowszej operacji w zawartość bieżącą,
a cofnięcie każdej starszej w wynik poprzedniego kroku. Łańcuch zachodzi
tylko wtedy, gdy zawartość przed każdą operacją jest zawartością po operacji
poprzedniej; plik zmieniony między dwiema z nich kończy się powodem
`several_operations`. Każdy krok jest zapisywany jako jeden element cofnięcia
i sprawdza skrót zawartości zapisanej przez krok poprzedni.

`on_overlap` rozstrzyga scalanie (`merge` albo `force`), w którym późniejsze
zmiany dotykają wierszy operacji: `refuse` (domyślnie) kończy się
`E_LOG_CONFLICT` z powodem `overlap`; `keep_later` zostawia w obecnej postaci
każdy fragment operacji, którego dotyka późniejsza zmiana, i cofa pozostałe
fragmenty. Każdy pozostawiony fragment jest wymieniony w `skipped` scalonego
pliku i liczony w `skipped_hunks`; gdy późniejsze zmiany dotykają wszystkich
fragmentów operacji, cofnięcie kończy się powodem `overlap`. Przy innym
`on_conflict` wartość `on_overlap: keep_later` kończy się `E_INVALID_VALUE`.

`follow_rename: true` pozwala scalaniu podążyć za plikiem, który późniejsze
operacje zapisane w dzienniku przeniosły albo przemianowały. Plik jest
śledzony po zawartości, bo zapis atomowy zmienia jego i-węzeł: łańcuch zaczyna
się od ścieżki elementu i skrótu zapisanego po operacji, a późniejsze dostępne
wpisy są czytane od najstarszego. Zmiana zawartości ścieżki (`modify`,
`append`, `truncate`), której skrót przed zmianą równa się skrótowi łańcucha,
przesuwa skrót na skrót po zmianie; zmiana nazwy ścieżki, której skrót przed
zmianą równa się skrótowi łańcucha albo nie został zapisany, przesuwa ścieżkę
na miejsce docelowe (do 16 zmian nazwy). Każda inna późniejsza zmiana ścieżki
kończy łańcuch, a cofnięcie kończy się tak jak bez `follow_rename`. Scalanie
czyta i zapisuje plik w ścieżce, na której kończy się łańcuch, scalony plik
zapisuje `followed` (`from`, `to`), a dawna ścieżka nie jest odtwarzana. Przy
innym `on_conflict` parametr `follow_rename` kończy się `E_INVALID_VALUE`.

`redo` przyjmuje `on_conflict: report` (domyślnie) albo `merge`. Ponowienie
jest cofnięciem wpisu cofnięcia, więc `merge` ponownie stosuje zmiany operacji
w pliku tekstowym zmienionym po cofnięciu, z zawartością zachowaną przed
cofnięciem, zawartością po nim i zawartością bieżącą, według zasad scalania
opisanych wyżej; inna wartość kończy się `E_INVALID_VALUE`. Gdy ponowienie z
`report` kończy się różnicami, które scalanie rozstrzyga, pierwszym programem
w `fix` jest `redo N on_conflict: merge`.

<a id="81-elevated-entries"></a>

### 8.1 Wpisy z podwyższonymi uprawnieniami

Operacja wykonywana z `privilege: elevated` jest uruchamiana przez osobny
proces z tożsamością administratora. Jej wpisy znajdują się w koszu konta,
które o nią poprosiło, jak każdy inny wpis, a konto ma dostęp do ich kopii.
Istnieje jeden kosz i jeden licznik: wpis z podwyższonymi uprawnieniami
otrzymuje następny numer konta, a `history`, `log.status`, `undo`, `redo` i
`pin` traktują go jak każdy inny wpis. Wpis wskazuje backend w swoim `action`
(`elevated:<backend>`), a raport operacji podaje `elevated: true` oraz
`backend`.

Proces z podwyższonymi uprawnieniami zapisuje wpis, z poprzednią zawartością,
właścicielem, grupą, trybem, listą kontroli dostępu, atrybutami rozszerzonymi i
kontekstem bezpieczeństwa każdego celu (sekcje 3–7), z uprawnieniami konta, a
nie administratora: w systemie Linux może przełączyć użytkownika i grupę
systemu plików wątku wywołującego (`fsuid`, `fsgid`) na użytkownika i grupę
konta dla każdego wywołania dotyczącego katalogu stanu lub katalogu kosza
konta, więc jądro sprawdza każdy składnik ścieżki, łącznie z dowiązaniem, z
uprawnieniami konta, a każdy plik i katalog jest tworzony jako należący do
konta. W systemie macOS i innych systemach Unix, które nie mają `fsuid`, proces
otwiera katalog kosza bez podążania za dowiązaniami (musi to być katalog
należący do konta), tworzy każdy plik przez `openat(O_CREAT | O_EXCL |
O_NOFOLLOW)` i każdy katalog przez `mkdirat` względem tego deskryptora oraz
przekazuje każdy nowy wpis kontu przez `fchown` (`fchownat` z
`AT_SYMLINK_NOFOLLOW` dla dowiązania) i `fchmod`, zanim cokolwiek zostanie
zapisane; w systemie Windows backend `self` działa jako to samo konto i nie
potrzebuje żadnego z tych mechanizmów. W każdym przypadku proces nigdy nie
podąża za dowiązaniem z większymi uprawnieniami, niż ma konto, i nigdy nie
pozostawia pliku należącego do administratora poniżej katalogu stanu. Kopia
celu do kosza jest odczytywana z uprawnieniami administratora i zapisywana
z uprawnieniami konta, blok po bloku; twarde dowiązanie, klon ani zmiana nazwy
celu do kosza nie są używane (kosz kopiuje zamiast tego). Konto
przesyła użytkownika, grupę i katalog stanu w żądaniu (`nurt-elevated/1`);
proces z podwyższonymi uprawnieniami odrzuca katalog stanu, który nie jest
istniejącym katalogiem należącym do tego użytkownika, oraz użytkownika
różniącego się od zapisanego przez backend (`SUDO_UID`). Żądanie operacji z
`as_user` nie niesie właściciela: wpis znajduje się w koszu tego konta.

`undo` i `redo` wpisu zapisanego przez operację z podwyższonymi uprawnieniami
przywracają cele z uprawnieniami administratora, przez ten sam backend z tą
samą regułą dostępu, i raportują `elevation_reason: elevated_entry`; bez
backendu kończą się błędem `E_PRIVILEGE` z `next_steps`. `undo` i `redo` bez
numeru najpierw znajdują wpis, który by przywróciły, tak jak robi to kosz
(najnowszy dostępny wpis, który nie jest cofnięciem, albo najnowsze dostępne
cofnięcie sesji); gdy ten wpis zapisała operacja z podwyższonymi uprawnieniami,
kończą się błędem `E_PRIVILEGE` i następnym krokiem `undo N privilege:
elevated` (`redo N …` dla `redo`), z numerem wpisu. `undo to:` działa z
uprawnieniami konta.

`enable` lub `disable` jest cofane tylko wtedy, gdy zapisany typ uruchamiania
to `disabled` lub `automatic` (wydanie 0.1.1). Usługa, której zapisany typ
uruchamiania to `manual`, `static` lub `masked`, albo opóźniony start w
systemie Windows, czyni wpis nieodwracalnym: raport zachowuje znacznik
`service_changed`, a jego `detail` podaje przyczynę. Pakiet, którego
repozytorium nie oferuje już w zapisanej wersji, jest nieodwracalny dla
pakietu; pozostałe pakiety `upgrade` pozostają możliwe do cofnięcia.

Operacje poza systemem plików są cofane przez operacje odwrotne. Raport `undo` i
`redo` wymienia zmiany wszystkich operacji odwrotnych wpisu. Gdy jedna z nich się
nie powiedzie, wcześniejsze są wycofywane, a `undo` czekające na zatwierdzenie
pozostawia wpis dostępny. Operacje i ich cofnięcia:

| Operacja | Zapisany stan | Cofnięcie |
|---|---|---|
| `package.install` | czy pakiet był wcześniej zainstalowany i jego wersja | `package.remove`, gdy nie był wcześniej zainstalowany; ponowna instalacja zapisanej wersji, gdy instalacja zmieniła wersję |
| `package.remove` | zainstalowana wersja | `package.install` tej wersji, gdy repozytorium nadal ją oferuje; w przeciwnym razie nieodwracalne w chwili zmiany |
| `package.upgrade` | wersje sprzed aktualizacji | instalacja zapisanych wersji, gdy repozytorium nadal je oferuje; w przeciwnym razie nieodwracalne dla pakietu |
| `start`, `stop` (usługi) | poprzedni stan | polecenie przeciwne |
| `enable`, `disable` | poprzedni typ uruchamiania | polecenie przeciwne z zapisanym typem uruchamiania |
| `restart`, `stop` procesu | brak | nieodwracalne; raport podaje `irreversible` przed zmianą |
| `run`, `http.request` | program podany jako `inverse`, sprawdzony przed zmianą | ten program; bez `inverse` nieodwracalne |
| `db.sql` | wiersze każdej zmienianej tabeli i ich SHA-256 przed zmianą i po niej, w `db-undo/<id>` katalogu stanu | `db.restore` kopii, dopóki tabele zawierają wiersze pozostawione przez zmianę |
| `db.restore` | to samo dla wierszy, które zastępuje | `db.restore` tej kopii |
| `container` z `start`, `stop`, `run` | stan sprzed zmiany | działanie przeciwne; usunięcie kontenera utworzonego przez `run` |
| `container` z `remove` | `inspect` i zapisywalna warstwa kontenera, archiwum wolumenu, `save` obrazu, w `container-undo/<id>` katalogu stanu | `container action: restore` kopii, gdy żaden obiekt nie ma tej nazwy |
| `git.push` przez HTTP i SSH | obiekt, który wskazywała zdalna referencja przed zmianą i po niej | wypchnięcie wcześniejszego obiektu z dzierżawą na późniejszy; wymaga `approve: true` |
| `firewall.allow`, `firewall.deny` | cel `firewall:<rule>`, `absent` na `present` | `firewall.remove` reguły, w backendzie i tabeli, które zostały użyte |
| `firewall.remove` | cel `firewall:<rule>`, `present` na `absent`, jedna zmiana na usuniętą regułę | `firewall.allow` lub `firewall.deny` każdej usuniętej reguły |
| `network.route_add`, `network.route_remove` | cel `route:<destination>` z `via=<gateway> dev=<interface> metric=<n>` | polecenie przeciwne z zapisaną trasą |
| `network.dns_set` | cel `dns:<interface>` z `servers=<list>;search=<list>` | `network.dns_set` z poprzednimi serwerami i domenami; `/etc/resolv.conf` jest celem plikowym przywracanym przez kosz |
| `clock.timezone_set`, `clock.ntp` | cele `clock:timezone` i `clock:ntp` | to samo polecenie z poprzednią wartością |
| `clock.set` | cel `clock:time` | nieodwracalne; raport zachowuje znacznik `external_effect`, a jego `detail` podaje przyczynę |
| `windows.cim` z `invoke` | cel `cim:<class>.<method>` z przestrzenią nazw i warunkiem | udokumentowana metoda przeciwna na tych samych instancjach; w przeciwnym razie nieodwracalne |
| `accounts.create` | wcześniej nieobecne; stan po zmianie jest odczytywany z systemu i zawiera `home_made`, gdy utworzenie konta utworzyło katalog domowy | `accounts.remove`; z `keep_home: true`, chyba że zapisano `home_made` |
| `accounts.modify` | powłoka, katalog domowy, grupy, komentarz i stan blokady przed i po | `accounts.modify` z zapisanymi wartościami pól, które się zmieniły |
| `accounts.remove` | cały stan konta; katalog domowy przechodzi przez kosz | `accounts.create` z zapisanym identyfikatorem, powłoką, katalogiem domowym, grupami i komentarzem oraz `accounts.modify` dla konta zablokowanego; kosz przywraca katalog domowy |
| `accounts.password` | brak | nieodwracalne |
| `groups.create`, `groups.remove` | wcześniej nieobecne; identyfikator i członkowie | parami; usunięta grupa wraca przez `groups.add_member` jej członków |
| `groups.add_member`, `groups.remove_member` | członkowie przed i po | polecenie przeciwne |
| `mount`, `unmount` | wcześniej nieobecne; urządzenie, typ i opcje | parami; edycja `/etc/fstab` jest plikiem kosza |
| `sysctl.set` | poprzednia wartość | `sysctl.set` z tą wartością; plik z `persistent: true` jest plikiem kosza |
| `modules.load`, `modules.unload` | załadowany lub nie | polecenie przeciwne |
| `power.restart`, `power.shutdown` | harmonogram | `power.cancel` dla zaplanowanej akcji; nieodwracalne, gdy akcja wykonuje się od razu |
| `power.cancel`, `disks.partition`, `disks.format` | brak | nieodwracalne; podgląd zmiany dysku wymienia dane, które zostaną utracone |

Pliki zmienione przez program uruchomiony przez `run` z `privilege: elevated`
nie są zachowywane; wpis jest nieodwracalny, a raport to podaje.

<a id="9-errors"></a>

## 9. Błędy

Wszystkie metody `MutationTx` i `LogStore` zwracają błąd języka. Szczegóły
błędów kosza niosą typy modułu kosza:

| Kod | Kiedy | Szczegóły |
|---|---|---|
| `E_STALE` | oczekiwany stan nie zgadza się | `path`, `expected`, `actual` |
| `E_NOT_FOUND`, `E_EXISTS`, `E_PERMISSION`, `E_PRIVILEGE`, `E_IN_USE`, `E_NO_SPACE`, `E_IO` | niepowodzenie celu | `path`, `kind` (rodzaj błędu systemu plików), `os_error`, `holders` |
| `E_CANCELLED` | operacja została anulowana; wycofana | brak |
| `E_ROLLED_BACK` | wywołanie na transakcji, która została wycofana; nieudane sprawdzenie po zmianie | `reason` |
| `E_ROLLBACK_FAILED` | wycofanie lub cofnięcie nie mogło przywrócić każdego elementu | `failed`: lista `TargetPath` |
| `E_STAGE_FAILED` | niewłaściwe użycie protokołu w kompilacjach produkcyjnych | `problem` |
| `E_LOG_NOOP` | brak takiego wpisu, nic do cofnięcia ani ponowienia | `op`, `state` |
| `E_TRASH_EXPIRED` | wpis wyboru wygasł; nic się nie zmieniło | `expired`: lista `OpId` |
| `E_LOG_CONFLICT` | kontrola cofnięcia wykryła różnice; nic się nie zmieniło | `conflicts`: lista `Conflict` |
| `E_LOG_PARTIAL` | wpis częściowy, a wywołanie zażądało całego wpisu | `op`, `available`, `unavailable` |
| `E_TRASH_CORRUPT` | wpis nie przeszedł kontroli integralności | `op` |

Brak miejsca dla kosza, nieaktywny kosz i błędy wejścia/wyjścia
kosza nigdy nie są błędami operacji użytkownika.

Nieudany start kosza nie jest ostateczny. Żądanie, które nadejdzie co najmniej
5 sekund po ostatniej próbie, uruchamia kosz ponownie, a zmiany po udanym starcie
zachowują poprzednią treść. Do tego czasu pozycja listy `irreversible`
z przyczyną `trash_inactive` albo `trash_error` podaje błąd startu w `detail`,
`E_APPROVAL_REQUIRED` w szczególe `trash_problem`, `log.status` w polu `problem`,
a plik `journal-audit.jsonl` w katalogu stanu zapisuje każdy nowy błąd jeden raz
ze zdarzeniem `trash.start_failed`.

<a id="10-retention"></a>

## 10. Retencja

Wpis wygasa, gdy przekroczony zostanie dowolny z trzech limitów (kroki, wiek,
rozmiar) albo gdy użytkownik potrzebuje miejsca. Limity są oceniane względem
bieżącej konfiguracji: obniżenie limitu wygasza wpisy natychmiast, podniesienie
nigdy nie przywraca wygasłych wpisów. Wygaszanie usuwa treść wpisu także poniżej
katalogów, których prawa odmawiają kontu zapisu albo odczytu (`0555`, `0000`).
Wpis, którego nie można usunąć, ponieważ zawiera katalog innego konta, pozostaje
dla późniejszego przebiegu, nie wstrzymuje wygaszania pozostałych wpisów i jest
zapisywany w pliku `journal-audit.jsonl` ze zdarzeniem `trash.unremovable`.
Usuwanie przerwane końcem programu dokańcza następny przebieg wygaszania, zanim
wygasi cokolwiek innego. Operacja zbiorcza wygasa w całości; tylko
odzyskiwanie miejsca może zwolnić część wpisu, który wtedy staje się `partial`.

Limit kroków i limit wieku nie powodują wygasania najnowszych wpisów sesji, która
się nie zakończyła, w liczbie podanej przez `nurt-log.session_max_ops` (domyślnie
500); jej starsze wpisy wygasają według limitów. Sesja się zakończyła, gdy najnowszy wpis sesji jest starszy niż
`nurt-log.session_idle` (mierzony tak jak wiek wpisu, zegarem ściennym, który nigdy nie cofa się,
więc uśpienie i wyłączenie zasilania się liczą, a cofnięty zegar ścienny nigdy nie utrzymuje
otwartej sesji; domyślnie 4 godziny, `0s`
kończy sesję natychmiast). Wpisy bez sesji nie należą do żadnej sesji. Budżet
rozmiaru, budżet dla wszystkich woluminów i potrzeba wolnego miejsca dotyczą
każdego wpisu, więc reguła, że wolne miejsce dla użytkownika ma priorytet, a kosz
nigdy nie odrzuca operacji, pozostaje bez zmian: zawartość zwolniona dla miejsca
sprawia, że wpis staje się `partial`, a alarm jest ten sam.

Budżet rozmiaru woluminu (`nurt-trash.max_size`) wynosi domyślnie 10% jego
pojemności, co najmniej 2 GiB i najwyżej 50 GiB. Przebieg wygaszania pilnuje go
dla całego kosza woluminu i wygasza najpierw najstarsze wpisy konta, także wpisy
sesji, która się nie zakończyła. Operacja do 1% budżetu jest przyjmowana
bez czytania wpisów, więc czas małej zmiany nie rośnie z wielkością
kosza; kosz może przekraczać budżet do następnego przeglądu, który zaczyna się
najwyżej raz na minutę. Większa operacja zwalnia miejsce przed rozpoczęciem.

Konto wpisu jest rozpoznawane po samym katalogu stanu, nie po tekście jego
ścieżki. Wpis katalogu stanu, który już nie istnieje, nie należy do żadnego
konta; dzień po zatwierdzeniu może go wygasić każde konto woluminu, a decydują
wtedy limity tego konta.

<a id="101-sessions-marks-changes-and-the-preview-of-an-undo"></a>

### 10.1 Sesje: znaczniki, zmiany i podgląd cofnięcia

Znacznik (`session.mark`) nazywa punkt logu sesji: zapisuje numer
najnowszego wpisu konta w chwili ustawienia. Znaczniki nie mają numeru i nie są
wpisami; są przechowywane dla sesji w katalogu stanu (`session-marks/<hash>.json`,
wersja 1, usuwane po `session.ttl` bez zmiany) i odczytywane przez
`LogStore::session_marks`.

`LogStore::session_changes` oblicza z wpisów jednej sesji zmianę netto każdego
pliku: stan sprzed najstarszego wpisu, który dotknął pliku (jego zachowana
zawartość, gdy została zachowana), względem stanu znalezionego teraz. Plik
zmieniony z powrotem nie jest wymieniany; przeniesiony plik jest wymieniony raz ze
swoim źródłem; plik, którego bieżący stan różni się od stanu pozostawionego przez
ostatni wpis sesji, jest oznaczony `external`. Wymienia według ścieżki, liczy wpisy
według numeru i nigdy według czasu.

`LogStore::session_reasons` czyta zapisany program każdego wpisu sesji i zwraca
to, co on stwierdza: `label` i `description` polecenia `run` oraz komunikat
`git.commit`. Nic nie jest wnioskowane. `session.summary` składa swój tekst ze
zmian netto, znaczników i tych przyczyn; polecenie należy do grupy `log`
katalogu i jest implementowane przez moduł `nurt-code`, ponieważ porównanie
symboli jest usługą tego modułu.

`LogStore::undo_preview` wybiera wpisy dokładnie tak jak `undo` i zwraca to, co
cofnięcie by zrobiło, bez zapisu: elementy wraz ze stanem, do którego wracają,
elementy, których nie można przywrócić (zwolnione dla miejsca, nigdy nieprzechowane),
różnice kontroli cofnięcia jako listę zamiast błędu, pominięte wpisy innych sesji
oraz wygasłe wpisy zakresu. Nie zużywa numeru.

Stan retencji (liczba wpisów, przechowywane bajty, najstarszy wpis, obowiązujące
limity i ich źródła) jest raportowany wyłącznie przez `log.status`
(`LogStore::status`). `OpHandle`, `UndoOutcome` i każdy inny wynik nie niosą
czasu wygaśnięcia ani wielkości, z której można go wyprowadzić. Jedynym wyjątkiem
jest `OperationRecord`, rekord `history`: jego pole `expires` jest najwcześniejszym
czasem, w którym limit wieku wygasza dostępny wpis, a pole `expired_by` podaje
przyczynę wygaśnięcia wpisu wygasłego (`ops`, `time`, `size`, `space` lub `purge`,
czyli przyczyna z jego znacznika usunięcia; `irreversible` dla dostępnego wpisu,
który nie pozostawił nic do przywrócenia i ma przyczyny nieodwracalności, a który
`history` podaje jako wygasły). `E_TRASH_EXPIRED` zawiera te same przyczyny w
szczególe `reasons`.

Operacja, która zwalnia wpisy wcześniejszych operacji, aby zrobić miejsce na własny
(budżet rozmiaru woluminu, potrzeba wolnego miejsca), wymienia je w znaczniku
nieodwracalności `trash_entries_expired` własnego raportu, z ich numerami w `detail`
znacznika.

Operacja, której kosz nie mógłby zachować, jest zatrzymywana przed wykonaniem i
wymaga zatwierdzenia wywołania (`E_APPROVAL_REQUIRED`), gdy kosz może to przewidzieć
(`LogStore::forecast`): jej poprzednia zawartość przekracza `nurt-trash.max_op_size`
albo budżet rozmiaru przy `nurt-trash.oversize = skip`, dziennik jest wyłączony albo
jej wolumin nie ma kosza i żaden inny wolumin nie może przyjąć zawartości. Plan
zatrzymanej operacji i znacznik nieodwracalności każdego celu są pokazywane tak jak
w podglądzie.

<a id="11-file-system-interface"></a>

## 11. Interfejs systemu plików

`Fs` jest interfejsem tylko do odczytu, przekazywanym każdemu poleceniu.
`FsWrite` wykonuje mutacje; każda metoda wymaga `TxScope`, który tworzą
wyłącznie implementacje kosza i miejsca, więc polecenia zmieniają dane
tylko przez `MutationTx`. `Provider` i `ProviderWrite` obsługują zasoby
podobne do ścieżek, takie jak `registry:` i `env:`; dostawcy z możliwością
zapisu obsługują migawki i dokładne przywracanie.

Ścieżki są bezwzględne i leksykalnie znormalizowane (`AbsPath`); ich postać
serializowana to postać języka z separatorami `/`. Ścieżka z bajtami, które
nie są poprawnym Unicode, jest serializowana jako obiekt `{"path": <language
form with U+FFFD>, "raw_path": <native bytes, base64>}` i odczytywana z
`raw_path`, tak aby manifest wpisu prowadził z powrotem do wpisu, który został
zmieniony; lista katalogu zachowanego drzewa podaje taką nazwę jako `raw_path`
obok `path`. Błędy są wartościami `FsError` z rodzajem, który odwzorowuje się
na kod języka:

| Rodzaj | Kod |
|---|---|
| `not_found` | `E_NOT_FOUND` |
| `permission_denied`, `read_only` | `E_PERMISSION` |
| `privilege` | `E_PRIVILEGE` |
| `exists` | `E_EXISTS` |
| `in_use` | `E_IN_USE` |
| `no_space`, `quota_exceeded` | `E_NO_SPACE` |
| `stale` | `E_STALE` |
| `cross_device`, `unsupported`, `invalid_path`, `not_a_directory`, `is_a_directory`, `not_empty`, `name_too_long`, `loop`, `interrupted`, `io` | `E_IO`, z rodzajem w szczegółach |

<a id="12-reference-semantics-for-test-implementations"></a>

## 12. Semantyka odniesienia dla implementacji testowych

Implementacje testowe muszą zachowywać się dokładnie tak, jak opisano poniżej,
aby testy napisane względem nich obowiązywały dla implementacji rzeczywistych.

<a id="121-pass-through-trash-nooplog"></a>

### 12.1 Kosz przepustowy (`NoopLog`)

1. `begin` zwraca transakcję, która stosuje mutacje bezpośrednio do
   bazowego `FsWrite` z zakresem o przeznaczeniu `operation`.
2. `preserve` waliduje deklaracje tak jak kosz rzeczywisty (istnienie dla
   `create`, `modify`, `delete`; oczekiwany stan) i zwraca dla każdego celu tryb
   `none` z przyczyną `trash_inactive`.
3. Numery operacji są przypisywane od 1 w górę dla każdej instancji, przy
   pierwszym `preserve` lub, dla transakcji wyłącznie ze znacznikami, przy
   zatwierdzeniu.
4. `apply` sprawdza oczekiwany stan bezpośrednio przed zmianą i kończy się
   błędem `E_STALE` przy niezgodności; po każdym niepowodzeniu każde dalsze
   wywołanie kończy się błędem `E_ROLLED_BACK`.
5. `commit` zwraca uchwyt ze wszystkimi celami oznaczonymi `trash_inactive`;
   `rollback` niczego nie przywraca i wymienia każdy zmieniony cel w `failed`.
6. `history` zwraca pustą listę; `details`, `undo`, `redo` i
   `rollback_committed` kończą się błędem `E_LOG_NOOP`; `pin` raportuje
   każdy wpis jako niedostępny; `purge`, `status` i `space` zwracają puste
   wyniki; `limits` zwraca `applied: false`; `recover` i `sweep` zwracają
   puste raporty.
7. Wariant rejestrujący dodatkowo zachowuje listę wywołań w kolejności, dla
   asercji, że każda mutacja przeszła przez transakcję.

<a id="122-admission"></a>

### 12.2 Dopuszczenie

Testowe dopuszczenie zwraca `eligible`, `keep`, stan `normal` i `alive`, chyba
że skonfigurowano inaczej; skonfigurowana decyzja dotyczy każdego żądania.

<a id="123-virtual-file-system"></a>

### 12.3 Wirtualny system plików

1. Ścieżki są porównywane bajt po bajcie na woluminach rozróżniających wielkość
   liter; na woluminach skonfigurowanych jako nierozróżniające wielkości
   liter — po normalizacji NFC i zrównaniu wielkości liter.
2. Każdy warunek niepowodzenia daje jeden rodzaj błędu: brakujący wpis lub
   element nadrzędny `not_found`; plik użyty jako składnik katalogu
   `not_a_directory`; istniejące miejsce docelowe z `no_replace` lub
   `create_new` `exists`; usunięcie niepustego katalogu `not_empty`; zmiana
   nazwy między woluminami `cross_device`; `exchange`, `replace_with_backup` i
   `clone_file` na woluminie bez tej funkcji `unsupported`; skonfigurowane
   naruszenie współdzielenia `in_use` ze skonfigurowanymi posiadaczami.
3. `read_dir` zwraca wpisy w kolejności bajtowej ich nazw.
4. Znaczniki czasu pochodzą z wstrzykniętego `Clock`; każda zmiana zawartości
   ustawia czas modyfikacji na bieżący czas zegarowy i niczego poza tym nie
   zwiększa.
5. Tożsamości plików są przypisywane od 1 w górę dla każdego woluminu; zmiana
   nazwy zachowuje tożsamość, nowy plik otrzymuje nową.
6. Znacznik encji to `(size, modified_ns, file_id)`; `content_hash` to SHA-256
   zawartości.
7. `holders` jest puste, chyba że skonfigurowano inaczej; `can_write_dir`
   podąża za bitami trybu katalogu dla skonfigurowanego konta.
8. Błędy są wstrzykiwane dla ścieżki i operacji (`permission_denied`, `io`,
   `no_space`, `in_use`, `loop`, krótkie odczyty) i dotyczą wyłącznie
   następnego pasującego wywołania, chyba że skonfigurowano je jako trwałe.

<a id="13-coverage-table"></a>

## 13. Tabela pokrycia

`tables/log-coverage.toml` (format `nurt-coverage/1`) jest źródłem
tabeli pokrycia. Ma jeden wiersz na polecenie, albo na polecenie i akcję,
kategorii zmiany i uruchamiania oraz poleceń kosza ze skutkiem.

| Pole | Znaczenie |
|---|---|
| `command` | nazwa polecenia katalogu |
| `action` | opcjonalna akcja, tryb lub wariant celu; wiersz bez niej obejmuje całe polecenie |
| `group` | grupa katalogu |
| `changes` | co operacja zmienia |
| `preserve` | tryby zachowania (sekcja 5) |
| `coverage` | `full`, `partial`, `none` lub `no_effect` |
| `irreversible` | przyczyny raportowane dla wiersza, dodatkowo do `generic_irreversible` |
| `exception` | opis wyjątku; wymagany dla `partial` i `none` |
| `note` | opcjonalne wyjaśnienie |

Reguły wartości pokrycia: wiersze `full` wymieniają wyłącznie tryby
zachowujące dane i żadnych przyczyn; wiersze `partial` wymieniają co najmniej
jeden tryb zachowujący dane oraz wyjątek; wiersze `none` wymieniają `none` lub
`external` (ewentualnie z trybami dla lokalnych skutków ubocznych) oraz
wyjątek; wiersze `no_effect` nie wymieniają żadnych trybów.

Przyczyny wymienione w `generic_irreversible` mogą pogorszyć dowolny wiersz
(nieaktywny kosz, wolumin sieciowy lub wymienny, brak miejsca na kopię,
limity rozmiaru, awaria kosza podczas zapisu). Zestaw testów sprawdza, że
tabela jest poprawnie zbudowana, że każde polecenie katalogu i każda akcja
katalogu ze skutkiem ma wiersz, że każdy wiersz nazywa polecenie katalogu oraz
że nieodwracalne wpisy katalogu nie są oznaczone `full`, a odwracalne nie są
oznaczone `none`.

Test pokrycia implementacji kosza wykonuje każdy wiersz: wykonuje
operację, porównuje pełny stan drzewa (skróty i metadane) przed operacją i po
cofnięciu, sprawdza tryb zachowania względem tabeli, sprawdza przyczyny
nieodwracalności wierszy `partial` i `none` oraz wykrywa mutacje poza
transakcją.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
