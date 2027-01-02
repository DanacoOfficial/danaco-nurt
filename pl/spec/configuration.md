<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/configuration.md -->
<!-- Responsibility:   Documents Configuration `nurt-config/1`. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="configuration-nurt-config1"></a>

# Konfiguracja `nurt-config/1`

Danaco Nurt odczytuje swoją konfigurację z plików TOML, zmiennych środowiskowych
i ustawień czasu wykonania na siedmiu poziomach pierwszeństwa. Postacią
maszynowo czytelną formatu jest schemat JSON `spec/schemas/nurt-config-1.schema.json`,
generowany z typu Rust `nurt_contracts::config::Config`. Przykładowe pliki
znajdują się w `spec/golden/config/`;
`spec/golden/config/defaults.toml` wymienia każdy klucz wraz z jego wartością
domyślną.

<a id="1-files"></a>

## 1. Pliki

Plik konfiguracji jest dokumentem TOML. Tabele odpowiadają poniższym sekcjom, a
każdy klucz jest opcjonalny: pusty plik jest konfiguracją wbudowaną.

| System | Plik systemowy | Plik użytkownika | Katalog stanu |
|---|---|---|---|
| Linux | `/etc/nurt/nurt.toml` | `$XDG_CONFIG_HOME/nurt/nurt.toml` (domyślnie `~/.config/nurt/nurt.toml`) | `$XDG_STATE_HOME/nurt/` |
| macOS | `/Library/Application Support/Nurt/nurt.toml` | `~/Library/Application Support/Nurt/nurt.toml` | `~/Library/Application Support/Nurt/` |
| Windows | `%PROGRAMDATA%\Nurt\nurt.toml` | `%APPDATA%\Nurt\nurt.toml` | `%LOCALAPPDATA%\Nurt\` |

Plik projektu nazywa się `.nurt.toml` i leży w katalogu projektu. Receptury
zapisane poleceniem `recipe` nie są konfiguracją: są przechowywane w
`recipes.toml` w katalogu pliku użytkownika oraz w `.nurt.recipes.toml`
projektu, w formacie z [`recipes.md`](recipes.md). Zmienna
`NURT_CONFIG` wskazuje jeszcze jeden plik. Aplikacja osadzająca bibliotekę może
przekazać konfigurację w JSON przy otwieraniu silnika (`nurt_engine_open`); jest
ona stosowana na poziomie pliku `NURT_CONFIG`, po tym pliku.

<a id="2-levels-and-precedence"></a>

## 2. Poziomy i pierwszeństwo

| Poziom | Identyfikator | Źródło |
|---|---|---|
| 1 | `builtin` | wbudowane wartości domyślne |
| 2 | `system` | plik systemowy |
| 3 | `user` | plik użytkownika |
| 4 | `project` | `.nurt.toml` projektu |
| 5 | `config_file` | plik wskazany przez `NURT_CONFIG`; konfiguracja aplikacji osadzającej |
| 6 | `environment` | zmienne `NURT_*`, odczytywane przy uruchomieniu procesu |
| 7 | `runtime` | parametry wywołania, opcje żądania, `trash.limits` |

Wyższy poziom nadpisuje niższy, klucz po kluczu:

- tabele są scalane: klucz ustawiony na wyższym poziomie zastępuje tylko ten
  klucz;
- skalary i tablice są zastępowane w całości (do tablicy nigdy się nie
  dopisuje);
- warstwy tego samego poziomu są stosowane w kolejności ich odczytu.

Poziom, który ustawił każdy klucz, jest zapisywany. Raportuje go na przykład
`log.status` dla obowiązujących limitów kosza.

Klucz, którego format nie definiuje, jest ignorowany i zgłaszany
wywołującemu jako skutek `unknown_config_key` z kluczem i plikiem, raz na
sesję; wartość niezgodna z typem swojego klucza jest błędem, który
wskazuje klucz, poziom i plik.

<a id="3-project-files-and-trust"></a>

## 3. Pliki projektu i zaufanie

Plik projektu pochodzi z repozytorium i nie jest zaufany. Może ustawiać
wyłącznie:

| Klucze | Warunek |
|---|---|
| `scope.base`, `scope.project_roots` | zawsze |
| `report.*`, `run.*` | zawsze |
| `nurt-trash.*` i `nurt-log.*` | tylko dla projektu zaufanego |

Projekt jest zaufany, gdy jego katalog jest wymieniony w
`scope.trusted_projects`. Listę można ustawić w pliku systemowym, w pliku
użytkownika, w pliku `NURT_CONFIG` (lub w konfiguracji aplikacji osadzającej)
oraz w zmiennej `NURT_TRUSTED_PROJECTS`. Nie można jej ustawić w pliku projektu
ani w czasie wykonania, tak aby ani repozytorium, ani żądanie nie mogły nadać
zaufania.

Klucze, które nie są stosowane, są zgłaszane za pomocą tych kodów `notable`:

| Klucz | Poziom | Kod `notable` |
|---|---|---|
| `scope.trust*` | project, runtime | `trust_config_ignored` |
| `service.*` | project | `trust_config_ignored` |
| `privilege.*` | project | `trust_config_ignored` |
| `nurt-trash.*` i `nurt-log.*` | projekt, który nie jest zaufany | `trash_config_ignored` |
| każdy inny klucz spoza powyższej listy | project | `project_config_ignored` |

Reguła jest dostępna dla implementacji jako czysta funkcja
`nurt_contracts::config::allowed_at(level, key)`.

<a id="4-protection-floors"></a>

## 4. Progi ochronne

`nurt-log.floor.max_ops` i `nurt-trash.floor.max_age` są najniższymi limitami
kroków i wieku kosza. Niższa wartość efektywna, z dowolnego poziomu, jest
podnoszona do progu, a zmiana jest odnotowywana w `log.status`; `unlimited`
jest powyżej każdego progu. Wartości pochodzące z pliku projektu są podnoszone
do co najmniej 10 kroków i 5 minut, nawet gdy żaden próg nie jest ustawiony.
Progi ustawia zwykle administrator (plik systemowy) albo aplikacja osadzająca
przy otwieraniu silnika; próg może jedynie podnieść ochronę: gdy kilka poziomów
ustawia ten sam próg, wygrywa najwyższa wartość, niezależnie od pierwszeństwa
poziomów, tak aby plik użytkownika nie mógł obniżyć progu ustawionego w pliku
systemowym.

<a id="5-values"></a>

## 5. Wartości

| Typ | Składnia | Przykłady |
|---|---|---|
| czas trwania | cyfry, po których następuje `ms`, `s`, `m`, `h`, `d` lub `w`, także łączone; bez gołych liczb | `"1500ms"`, `"30m"`, `"1h30m"` |
| rozmiar | liczba z `b`, `kb`, `mb`, `gb`, `tb` (potęgi 1000) lub `kib`, `mib`, `gib`, `tib` (potęgi 1024); dozwolony jest ułamek; liczba całkowita oznacza bajty | `"256mib"`, `"1.5tb"`, `4096` |
| procent | liczba z co najwyżej dwoma miejscami po przecinku, po której następuje `%` | `"15%"`, `"12.5%"` |
| limit kroków | liczba całkowita od `1` do `100000` albo `"unlimited"`; `0` nie jest akceptowane | `30`, `"unlimited"` |
| limit wieku | czas trwania od `10s` do `365d` albo `"unlimited"` | `"24h"` |
| budżet rozmiaru | rozmiar co najmniej `1mib`, procent pojemności woluminu (`1%` do `90%`), procent wolnego miejsca łącznie z danymi kosza (`1%free` do `100%free`) albo `"unlimited"` | `"20gib"`, `"10%"`, `"50%free"` |
| limit bajtów | rozmiar albo `"unlimited"` | `"unlimited"` |
| rozmiar lub procent | rozmiar albo procent pojemności woluminu | `"5gib"`, `"15%"` |

Jednostki zapisuje się małymi literami. Gdy konfiguracja jest zapisywana
z powrotem (na przykład przez `nurt_engine_config_get`), czasy trwania i
rozmiary używają największej jednostki, która dokładnie reprezentuje wartość:
`"120s"` jest zapisywane jako `"2m"`, `"24h"` jako `"1d"`.

<a id="6-environment-variables"></a>

## 6. Zmienne środowiskowe

| Zmienna | Klucz | Wartość |
|---|---|---|
| `NURT_CONFIG` | — | ścieżka dodatkowego pliku konfiguracji |
| `NURT_SYNTAX` | `syntax.variant` | tekst |
| `NURT_SYNTAX_TOLERANT` | `syntax.tolerant` | wartość logiczna |
| `NURT_CORRECTION` | `correction.enabled` | wartość logiczna |
| `NURT_BASE` | `scope.base` | tekst |
| `NURT_PROJECT_ROOTS` | `scope.project_roots` | lista |
| `NURT_TRUSTED_PROJECTS` | `scope.trusted_projects` | lista |
| `NURT_TRASH` | `nurt-trash.enabled` | wartość logiczna |
| `NURT_TRASH_ANCHORS` | `nurt-trash.anchors` | lista |
| `NURT_LOG_MAX_OPS` | `nurt-log.max_ops` | tekst |
| `NURT_TRASH_MAX_AGE` | `nurt-trash.max_age` | tekst |
| `NURT_TRASH_MAX_SIZE` | `nurt-trash.max_size` | tekst |
| `NURT_TRASH_MAX_OP_SIZE` | `nurt-trash.max_op_size` | tekst |
| `NURT_TRASH_OVERSIZE` | `nurt-trash.oversize` | tekst |
| `NURT_TRASH_OVERWRITE` | `nurt-trash.overwrite` | tekst |
| `NURT_TRASH_NETWORK` | `nurt-trash.volumes.network` | wartość logiczna |
| `NURT_TRASH_REMOVABLE` | `nurt-trash.volumes.removable` | wartość logiczna |
| `NURT_SPACE_RESERVE` | `space.reserve` | tekst |
| `NURT_SPACE_SOFT` | `space.soft` | tekst |
| `NURT_SPACE_POLL_MS` | `space.poll_ms` | liczba całkowita |
| `NURT_RUN_TIMEOUT` | `run.timeout` | tekst |
| `NURT_RUN_WAIT` | `run.wait` | tekst |
| `NURT_RUN_DENIED_SHELLS` | `run.denied_shells` | lista |
| `NURT_LANGUAGE` | `output.language` | tekst |
| `NURT_COLOR` | `output.color` | tekst |
| `NURT_RESULTS_DIR` | `output.results_dir` | tekst |
| `NURT_MAX_RECORDS` | `limits.max_records` | liczba całkowita |
| `NURT_THREADS` | `limits.threads` | liczba całkowita |
| `NURT_PROGRAMS_CATALOGS` | `programs.catalogs` | lista |
| `NURT_HTTP_PROXY` | `http.proxy` | tekst |
| `NURT_EXT_DIR` | `ext.dir` | tekst |
| `NURT_STATE_DIR` | `state.dir` | tekst |
| `NURT_LOG` | `log.level` | tekst |
| `NURT_SESSION` | `session.id` | tekst |

Wartości logiczne to `1`, `true`, `yes`, `on`, `0`, `false`, `no` lub `off` (w
dowolnej wielkości liter). Listy są rozdzielane znakiem `:` (`;` w systemie
Windows); puste elementy są pomijane. Tekst jest konwertowany według typu
klucza, więc `NURT_LOG_MAX_OPS=unlimited` i `NURT_LOG_MAX_OPS=30` są
obie poprawne. Klient HTTP respektuje także standardowe zmienne `HTTP_PROXY`,
`HTTPS_PROXY` i `NO_PROXY`. Pozostałe zmienne są ignorowane.

<a id="7-keys"></a>

## 7. Klucze

„Brak” w kolumnie wartości domyślnej oznacza, że klucz nie jest ustawiony i
obowiązuje zachowanie opisane w kolumnie znaczenia.

<a id="71-syntax"></a>

### 7.1 `[syntax]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `syntax.variant` | `a`, `b`, `c` | `a` | wariant notacji postaci tekstowej |
| `syntax.tolerant` | wartość logiczna | `true` | akceptowanie także notacji pozostałych wariantów |

<a id="72-correction"></a>

### 7.2 `[correction]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `correction.enabled` | wartość logiczna | `true` | poprawianie zapisanej postaci programów |
| `correction.max_read` | liczba całkowita | `8` | budżet poprawek programów, które tylko odczytują |
| `correction.max_effect` | liczba całkowita | `4` | budżet poprawek programów, które coś zmieniają |
| `correction.require_first_char` | wartość logiczna | `true` | rozmyte poprawianie nazw zachowuje pierwszy znak |
| `correction.candidates_ttl` | czas trwania | `10m` | czas życia kandydatów, które można zaakceptować po programie niejednoznacznym |
| `correction.auto_accept` | `none`, `case_only` | `none` | programy niejednoznaczne wykonywane bez `accept`; `case_only` wykonuje program, którego jedyny kandydat różni się od zapisanego programu wyłącznie wielkością liter nazw poleceń, a raport podaje korektę |

<a id="73-scope"></a>

### 7.3 `[scope]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `scope.base` | ścieżka | brak | katalog bezwzględny dla ścieżek względnych |
| `scope.project_roots` | lista ścieżek | `[]` | katalogi projektów; zmiany poza nimi są raportowane jako `outside_project` |
| `scope.trusted_projects` | lista ścieżek | `[]` | projekty, których `.nurt.toml` może zmieniać `nurt-trash.*` i `nurt-log.*` (sekcja 3) |
| `scope.approve_targets` | liczba całkowita | `5000` | liczba celów zsumowana w programie, od której raport otrzymuje wpis `target_count_high`; zmiana jest stosowana; `0` wyłącza kontrolę; nie jest kluczem pliku projektu |
| `scope.approve_bytes` | rozmiar | `10gib` | rozmiar zmiany (większy z rozmiarów przed zmianą i po niej, zsumowany po celach), od którego raport otrzymuje wpis `target_count_high`; zmiana jest stosowana; `0` wyłącza kontrolę; nie jest kluczem pliku projektu |
| `scope.zones` | wartość logiczna | `true` | reguła stref ryzyka: polecenie krytyczne i operacja z podwyższonymi uprawnieniami wymagają zatwierdzenia niezależnie od rozmiaru; `false` wyłącza zatwierdzanie; nie jest kluczem pliku projektu |

Progi `scope.approve_targets` i `scope.approve_bytes` nie zatrzymują zmiany: wykonawca sumuje cele i bajty każdego skutku programu lub skryptu, a skutek, który doprowadza sumę do progu, jest stosowany i otrzymuje w `notable` wpis `target_count_high` z `count` (cele programu) i `detail` (suma i próg). Skutek zatrzymany przez regułę stref nie jest stosowany: status to `planned`, raport wymienia zaplanowane zmiany tego skutku, a `error` to `E_APPROVAL_REQUIRED` z problemem `approval_required`; `error.details` zawiera `command`, `zone`, `reason`, `targets` i `bytes` (suma programu wraz z zatrzymanym skutkiem), `effect_targets`, `effect_bytes`, `approve_targets`, `approve_bytes` oraz `approve`, czyli sposoby powtórzenia programu z zatwierdzeniem: opcję wywołania `approve: true` (wiersz poleceń `--approve`) albo zmienną `NURT_APPROVE` ustawioną na `1` dla wywołania; `error.fix` zawiera ten sam program. Host może też ustawić rozszerzenie `ApprovalPolicy::Granted` wykonawcy; rozszerzenie ma pierwszeństwo przed opcją, a opcja, także jawne `approve: false`, przed zmienną. Skutki programu zastosowane przed zatrzymanym pozostają zastosowane, z wyjątkiem konstrukcji sterującej, która jest wycofywana w całości. Cel liczy się raz, podobnie pliki i katalogi pod usuwanym katalogiem, które zmiana zgłasza. Program z `preview: true` nigdy nie jest zatrzymywany. Polecenie `erase` jest liczone jak każdy inny skutek i jest poleceniem krytycznym (zob. strefy ryzyka). Zmienna nie jest kluczem konfiguracji: jest czytana wyłącznie ze środowiska wywołania, a plik konfiguracji nie może jej ustawić.

<a id="zones-of-risk"></a>

#### Strefy ryzyka

Z `scope.zones = true` (wartość domyślna) zatwierdzenie nie zależy wyłącznie od rozmiaru. Reguła jest deterministyczna i czyta swoje fakty z listy poleceń krytycznych, z planu skutku oraz z opcji wywołania. Niezależnie od rozmiaru program wymaga zatwierdzenia, gdy

- uruchamia polecenie krytyczne: zmianę poza hostem, której nie można cofnąć, albo zniszczenie danych, których `undo` nie przywróci. Lista to `git.push` z `force` ustawionym na `true`, `yes` lub `lease`, z `force_with_lease` albo z `delete: true` oraz `disks.format`, `disks.partition`, `directory.remove`, `power.shutdown` i `erase` w każdym wywołaniu, więc wywołanie `erase` bez `preview` wymaga zatwierdzenia, a `confirm` w `erase` jedynie wiąże wywołanie ze znanym zbiorem celów. Każde inne polecenie, także to, którego `effect` w katalogu to `external` albo którego `reversibility` to `irreversible` (zwykły `git.push`, `package.install`, `mount`, `trash.purge`), nie wymaga zatwierdzenia ze względu na klasę; jego raport oznacza to, czego nie można cofnąć;
- działa z podwyższonymi uprawnieniami: `privilege: elevated` lub `as_user` w wywołaniu albo na etapie oraz podwyższone uruchomienie `privilege: auto`;
- zastępuje lub usuwa zawartość, której kosz by nie zachował: plan oznacza cel powodem `too_large_for_trash`, `trash_inactive`, `no_space_for_copy`, `network_volume` albo `removable_volume`;
- zmienia bazę danych bez kopii, którą `undo` mogłoby przywrócić: plan `db.sql` ma oznaczenie `database`, na przykład dla `DROP TABLE` albo tabeli z wyzwalaczami. Zmiana objęta kopią nie wymaga zatwierdzenia.

Miejsce zmiany nie ma znaczenia: zapis, usunięcie lub przeniesienie poza projektem, w katalogu domowym albo w katalogu systemowym działa bez zatwierdzenia poniżej progów, jest zapisane w logu i cofane przez `undo`; raport oznacza cel w katalogu systemowym (`system_path`) albo poza projektem (`outside_project`). Polecenie `erase` należy do listy poleceń krytycznych: usuwa cele trwale w jednym zatwierdzonym wywołaniu i podaje ścieżki bezwzględne tego, co usunęło.

Bez zatwierdzenia odpowiedź jest taka sama jak dla progu: status `planned`, plan skutku i błąd `E_APPROVAL_REQUIRED` z `fix` zawierającym ten sam program. `error.message` podaje strefę i przyczynę w jednym wierszu, na przykład `` git.push needs approval (zone: approval): critical command `git.push`; the change cannot be undone ``, a `error.details` zawiera `zone` (`free` dla progu, `approval` dla reguły stref), `reason` (ten sam wiersz bez polecenia) oraz pola progów. Plik projektu nie może ustawić `scope.zones`: repozytorium nie może wyłączyć reguły.

<a id="74-nurt-trash-i-nurt-log"></a>

### 7.4 `[nurt-trash]` i `[nurt-log]`

`[nurt-trash]` obejmuje przechowywanie poprzedniej treści w koszu (`nurt.trash`): retencję według wieku i rozmiaru, próg wieku i woluminy. `[nurt-log]` obejmuje kroki dziennika operacji (`nurt.log`), które `undo` może cofnąć: limit kroków, jego próg i sesje. Wydanie 0.1.9 i wcześniejsze miały jedną sekcję `[journal]`; klucz tej sekcji jest błędem konfiguracji, a komunikat podaje nowy klucz (na przykład `journal.max_ops` → `nurt-log.max_ops`, `journal.max_age` → `nurt-trash.max_age`). Zmienne `NURT_JOURNAL_*` mają nowe nazwy `NURT_TRASH_*` i `NURT_LOG_MAX_OPS`.

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `nurt-trash.enabled` | wartość logiczna | `true` | zapisywanie zmian w koszu |
| `nurt-log.max_ops` | limit kroków | `30` | liczba ostatnich operacji zmieniających, które można cofnąć |
| `nurt-trash.max_age` | limit wieku | `24h` | jak długo poprzednia zawartość jest przechowywana |
| `nurt-trash.max_size` | budżet rozmiaru | `10%` | budżet rozmiaru na wolumin; rezerwa miejsca zawsze obowiązuje |
| `nurt-trash.max_size_min` | rozmiar | `2gib` | dolne ograniczenie budżetów procentowych |
| `nurt-trash.max_size_max` | rozmiar | `50gib` | górne ograniczenie budżetów procentowych |
| `nurt-trash.max_size_total` | limit bajtów | `unlimited` | budżet sumowany dla wszystkich woluminów |
| `nurt-trash.max_op_size` | limit bajtów | `unlimited` | limit pojedynczej operacji |
| `nurt-trash.oversize` | `skip`, `keep` | `skip` | operacja większa niż budżet: wykonana bez zachowania poprzedniej zawartości (raportowana jako nieodwracalna) albo zachowana ponad budżet |
| `nurt-trash.age_clock` | `wall`, `active` | `wall` | wpisy starzeją się według czasu zegarowego albo tylko wtedy, gdy komputer pracuje |
| `nurt-log.floor.max_ops` | limit kroków | brak | najniższy limit kroków (sekcja 4) |
| `nurt-trash.floor.max_age` | limit wieku | brak | najniższy limit wieku (sekcja 4) |
| `nurt-trash.pin_max_age` | czas trwania | `24h` | domyślny czas trwania `trash.pin` |
| `nurt-log.session_idle` | czas trwania | `4h` | czas bez operacji, po którym sesja jest uznawana za zakończoną; najnowsze wpisy sesji, która się nie zakończyła, są wyłączone spod `nurt-log.max_ops` i `nurt-trash.max_age` |
| `nurt-log.session_max_ops` | limit kroków | `500` | liczba najnowszych wpisów sesji, która się nie zakończyła, wyłączonych spod limitów; starsze wygasają według limitów |
| `nurt-trash.overwrite` | `exchange`, `clone_or_copy` | `exchange` | zachowywanie nadpisywanych plików |
| `nurt-log.count_undo_as_op` | wartość logiczna | `true` | cofnięcie liczy się jako krok |
| `nurt-log.history_keep` | liczba całkowita | `1000` | wygasłe wpisy, których metryki są zachowywane dla `history` |
| `nurt-trash.dir_name` | tekst | `.nurt` | katalog z `nurt.log` i `nurt.trash` na woluminie bez katalogów systemowych `nurt setup` |
| `nurt-trash.anchors` | lista ścieżek | `[]` | katalogi, w których leżą `nurt.log` i `nurt.trash` zamiast katalogów systemowych i najwyższego zapisywalnego katalogu woluminu: kosz woluminu leży w pierwszym podanym katalogu na tym woluminie, wolumin bez takiego katalogu nie ma kosza, dziennik poleceń leży w pierwszym podanym katalogu na woluminie katalogu stanu, inaczej w katalogu stanu; środowiska testowe i piaskownice oddzielają tak swoje zmiany od kosza konta: taka instancja dzieli katalog stanu z kontem, ale katalogi kosza odczytuje z podanych katalogów, więc ani nie używa, ani nie zapisuje w `volumes.json` katalogu kosza konta i nigdy nie przenosi sekwencji ani indeksu konta |
| `nurt-trash.volumes.network` | wartość logiczna | `false` | prowadzenie kosza na woluminach sieciowych |
| `nurt-trash.volumes.removable` | wartość logiczna | `false` | prowadzenie kosza na woluminach wymiennych |
| `nurt-trash.volume` | tabela według punktu montowania | pusta | ustawienia jednego woluminu: `enabled`, `reserve`, `soft`, `max_ops`, `max_age`, `max_size`; nieobecne klucze są dziedziczone |

<a id="75-space"></a>

### 7.5 `[space]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `space.reserve` | rozmiar lub procent | `15%` | wolne miejsce, którego kosz nigdy nie zajmuje |
| `space.reserve_min` | rozmiar | `5gib` | dolne ograniczenie rezerwy procentowej |
| `space.reserve_max` | rozmiar | `50gib` | górne ograniczenie rezerwy procentowej |
| `space.soft` | rozmiar lub procent | brak: rezerwa plus większa z wartości 5 % i 2 GiB, nie więcej niż rezerwa plus 20 GiB | próg, przy którym usługa zaczyna zwalniać dane kosza |
| `space.margin` | rozmiar lub procent | brak: mniejsza z wartości 1 % i 1 GiB | margines powyżej rezerwy |
| `space.warn_below` | rozmiar lub procent | `1gib` | wolne miejsce na woluminie zapisu uznawane za małe: gdy zapis zostawia na woluminie mniej (po uwzględnieniu limitu konta, gdy `space.quota_aware`), raport ma notę `low_space` o ważności `warning`; zapis jest wykonywany; `0` wyłącza notę |
| `space.poll_ms` | liczba całkowita | `250` | okres pomiaru wolnego miejsca, w milisekundach |
| `space.poll_fast_ms` | liczba całkowita | `50` | okres pomiaru w pobliżu progu, w milisekundach |
| `space.heartbeat_ms` | liczba całkowita | `500` | okres sygnału życia usługi, w milisekundach |
| `space.heartbeat_max_age_ms` | liczba całkowita | `2000` | wiek, po którym sygnał życia jest nieaktualny, w milisekundach |
| `space.sync_budget_ms` | liczba całkowita | `1500` | budżet synchronicznego zwalniania przed zapisem, w milisekundach |
| `space.settle_ms` | liczba całkowita | `1000` | oczekiwanie na wzrost wolnego miejsca po zwolnieniu, w milisekundach |
| `space.quota_aware` | wartość logiczna | `true` | uwzględnianie limitów (quot) konta |
| `space.volume_probe_ms` | liczba całkowita | `1500` | limit czasu odpytywania zapisanych woluminów przy uruchomieniu, w milisekundach; wolumin, który nie odpowiada w tym czasie, jest pomijany do końca sesji |

<a id="76-run"></a>

### 7.6 `[run]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `run.timeout` | czas trwania | `0s` | limit czasu programu; `0s` oznacza brak limitu, więc program, który działa dłużej niż `run.wait`, jest kontynuowany jako zadanie aż do swojego zakończenia, a ogranicza go tylko `timeout` podany w wywołaniu |
| `run.wait` | czas trwania | `3s` | czas oczekiwania na pierwszym planie, zanim program będzie kontynuowany w tle |
| `run.idle_timeout` | czas trwania | `60s` | czas bez wyjścia i aktywności procesora, po którym program jest raportowany jako zablokowany |
| `run.kill_grace` | czas trwania | `5s` | czas między żądaniem zakończenia a zabiciem grupy procesów |
| `run.env_defaults` | tabela tekstów | `PYTHONUTF8="1"`, `PYTHONIOENCODING="utf-8"`, `NO_COLOR="1"`, `TERM="dumb"`, `GIT_TERMINAL_PROMPT="0"`, `PAGER="cat"`, `GIT_PAGER="cat"`, `DEBIAN_FRONTEND="noninteractive"` | zmienne dodawane do środowiska każdego programu |
| `run.track_changes` | `auto`, `scan`, `events`, `none` | `auto` | wykrywanie zmian plików dokonanych przez program |
| `run.track_ignore` | lista nazw | `[".git"]` | nazwy wyłączone z wykrywania zmian |
| `run.preimage` | `auto`, `off` | `auto` | zachowywanie poprzedniej zawartości zadeklarowanych i obserwowanych plików przed uruchomieniem programu |
| `run.preimage_budget` | czas trwania | `1500ms` | budżet czasu zachowywania poprzedniej zawartości |
| `run.preimage_max_entries` | liczba całkowita | `20000` | największa liczba zachowywanych plików |
| `run.preimage_copy_max` | rozmiar | `256mib` | największa ilość kopiowana, gdy klonowanie jest niedostępne |
| `run.preimage_exclude` | lista nazw | `node_modules`, `.git`, `target`, `build`, `dist`, `.venv`, `__pycache__` | nazwy nigdy niezachowywane |
| `run.irreversible_patterns` | lista wzorców | `[]` | wzorce argumentów dodawane do wbudowanej tabeli programów ze skutkami poza komputerem; tokeny są rozdzielane spacjami, `*` pasuje do dowolnego tokenu, `a\|b` pasuje do alternatyw; wbudowanej tabeli nie można usunąć |
| `run.parallel` | liczba całkowita | `1` | domyślna liczba partii uruchamianych jednocześnie |
| `run.spool_max` | limit bajtów | `1gib` | największe wyjście zachowywane na program: jego pierwsza część oraz, do jednej czwartej limitu (najwyżej 64 MiB), jego ostatnia część; bajty między nimi są pomijane, oznaczane wierszem `[... N bytes omitted ...]` w pliku buforowym i raportowane z uwagą `spool_limit`; liczniki i skrót obejmują całe wyjście; `unlimited` zachowuje wszystko i może być ustawione na dowolnym poziomie, łącznie z poziomem czasu wykonania dla jednego przebiegu |
| `run.supervisor` | `auto`, `none` | `auto` | nadzór nad programami, które kontynuują w tle po zakończeniu wiersza poleceń; `none` dopuszcza programy w tle wyłącznie wewnątrz długo żyjącego procesu |
| `run.waits_threshold` | czas trwania | `3s` | czas oczekiwania, powyżej którego program jest wymieniany wśród oczekiwań sprawdzanego programu |
| `run.max_wait` | czas trwania | `10m` | najdłuższy czas, przez który jedno wywołanie `jobs` czeka na zadania (`wait` z `until`); dłuższy `wait` jest skracany do tej wartości, a wynik zawiera notatkę |
| `run.denied_shells` | lista nazw | `["bash", "sh", "dash", "ash"]` | powłoki, których `run` nie uruchamia, według nazwy programu bez katalogu i `.exe`; uruchomienie jednej z nich (`run ["bash", "-c", "…"]`, skrypt `run ["sh", "build.sh"]`, `shell: bash`, także po `env`, `sudo`, `doas`, `nice`, `nohup`, `timeout`, `stdbuf`, `setsid`, `time`) jest odrzucane błędem `E_SHELL_DENIED`, zanim cokolwiek się uruchomi, a `fix` zawiera program Nurt zastępujący wiersz, gdy korekta go zna; Nurt zastępuje te powłoki; `[]` dopuszcza każdą powłokę |
| `run.shell_undo` | `true`, `false` | `true` | `nurt sh` i `nurt bash` zapisują skrypt albo wiersz poleceń (`-c`) jako jeden wpis dziennika, więc jedno `undo` przywraca pliki, które zmienił, a `nurt node` zapisuje program JavaScript; dowiązania `sh`, `bash` i `node` do pliku wykonywalnego działają tak samo; powłoka interaktywna, powłoka systemu (gdy `/bin/sh` albo `/bin/bash` jest tym plikiem wykonywalnym) oraz przebieg wewnątrz programu `run` Nurt nie są zapisywane; zmienne środowiskowe `NURT_SHELL_TRASH=off` i `NURT_NODE_UNDO=off` wyłączają zapis dla jednego przebiegu |

<a id="77-output"></a>

### 7.7 `[output]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `output.language` | `en`, `pl` | `en` | język komunikatów i pomocy |
| `output.color` | `auto`, `always`, `never` | `auto` | kolory dla ludzi |
| `output.head` | liczba całkowita | `0` | pierwsze wiersze wyjścia programu zachowane w rekordzie `run`; `0` oznacza brak limitu wierszy |
| `output.tail` | liczba całkowita | `0` | ostatnie wiersze wyjścia programu zachowane w rekordzie `run`; `0` oznacza brak limitu wierszy |
| `output.max_bytes` | liczba całkowita | `1048576` | bajty tekstu jednego strumienia wyjścia programu zachowane w rekordzie `run` (całe wyjście zostaje w pliku); `0` oznacza brak limitu |
| `output.budget_chars` | liczba całkowita | `4000` | znaki tekstu odpowiedzi; tekst do budżetu jest podawany w całości, dłuższy jest cięty na końcu wiersza, kończy się `more: next` i jest kontynuowany przez `next` (kolejny budżet) lub `next all` (reszta); parametr wywołania `budget_chars` go nadpisuje; `0` oznacza brak limitu |
| `output.first_chars` | liczba całkowita | brak | wcześniejsza nazwa `output.budget_chars`; gdy ustawiony, zastępuje budżet |
| `output.spool_ttl` | czas trwania | `1h` | czas życia plików z pełnym wyjściem programu |
| `output.results_dir` | ścieżka | brak: `results` w katalogu stanu | katalog pełnych wyników zapisanych do plików |

<a id="78-report"></a>

### 7.8 `[report]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `report.mass_threshold` | liczba całkowita | `200` | liczba celów, od której operacja jest raportowana jako zbiorcza |
| `report.diff_max_hunks` | liczba całkowita | `20` | fragmenty w próbce różnic |
| `report.diff_max_lines` | liczba całkowita | `200` | wiersze w próbce różnic |
| `report.notable.mass_files` | liczba całkowita | `100` | usunięte pliki, od których raportowane jest `mass_delete` |
| `report.notable.mass_bytes` | rozmiar | `1gib` | usunięte bajty, od których raportowane jest `mass_delete` |
| `report.notable.mass_ratio` | liczba | `0.8` | udział usuniętego katalogu, od którego raportowane jest `mass_delete` |
| `report.notable.shrink_ratio` | liczba | `0.5` | udział rozmiaru, o który kurczy się plik o rozmiarze co najmniej 1 KiB, od którego raportowane jest `size_shrunk` |
| `report.notable.per_file_repl` | liczba całkowita | `100` | zamiany w jednym pliku, od których raportowane jest `many_per_file` |
| `report.notable.targets_high` | liczba całkowita | `500` | cele, od których raportowane jest `target_count_high` |

<a id="78a-continuation"></a>

### 7.8a `[continuation]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `continuation.max_age` | czas trwania | `1h` | kontynuacja starsza niż ta wartość wygasa |
| `continuation.max_count` | liczba całkowita | `50` | największa liczba zachowywanych kontynuacji; najstarsza jest usuwana jako pierwsza |
| `continuation.max_size` | rozmiar | `256mib` | największa ilość miejsca wszystkich zachowywanych wyników; najstarszy jest usuwany jako pierwszy |

Zachowywane wyniki znajdują się w obszarze `results` katalogu stanu, poza
koszem, i są usuwane na końcu sesji konsoli lub przez te limity.

<a id="79-text-limits-fs"></a>

### 7.9 `[text]`, `[limits]`, `[fs]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `text.legacy_encodings` | lista | `windows-1250`, `ibm852`, `iso-8859-2`, `windows-1252` | starsze kodowania brane pod uwagę, w kolejności, gdy plik nie jest poprawnym UTF-8 |
| `text.new_file_line_ending` | `lf`, `crlf` | `lf` | koniec wiersza nowych plików |
| `limits.max_records` | liczba całkowita | `5000000` | największa liczba rekordów przechowywanych w pamięci przez jeden etap; więcej to błąd (`E_LIMIT`), nigdy ciche obcięcie |
| `limits.max_file_bytes_text` | rozmiar | `1gib` | największy plik odczytywany jako tekst |
| `limits.threads` | liczba całkowita | brak: liczba rdzeni procesora | wątki robocze |
| `fs.sharing_retry_ms` | liczba całkowita | `2000` | czas ponowień po naruszeniu współdzielenia (Windows), w milisekundach |

<a id="79a-loop-function"></a>

### 7.9a `[loop]`, `[function]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `loop.max_iterations` | liczba całkowita | `10000` | największa liczba iteracji `repeat` lub `while` bez `limit` (jawny `limit` zastępuje oba klucze pętli); osiągnięcie jej kończy `repeat` błędem `E_LIMIT` (`E_ROLLED_BACK` z przyczyną `E_LIMIT`, gdy zmiany pętli są wycofywane), a `while` normalnie, i raport to podaje |
| `loop.max_time` | czas trwania | `10m` | najdłuższy czas `repeat` lub `while` bez `limit`, z tym samym wynikiem |
| `function.max_depth` | liczba całkowita, od 1 do 1024 | `64` | najgłębsze zagnieżdżenie wywołań funkcji zdefiniowanych przez `define`; głębsza rekurencja kończy się błędem `E_LIMIT` |

<a id="710-code"></a>

### 7.10 `[code]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `code.servers` | tabela według języka | `python`: `pyright-langserver --stdio`; `typescript`, `javascript`: `typescript-language-server --stdio`; `go`: `gopls`; `rust`: `rust-analyzer`; `c`, `cpp`: `clangd` | serwery języków; każdy wpis ma `command` (program i argumenty, wyszukiwany w `PATH`) oraz opcjonalne `init` (opcje inicjalizacji) |
| `code.servers_allow` | `all`, `off` lub lista języków | `all` | serwery, które mogą zostać uruchomione |
| `code.server_idle` | czas trwania | `10m` | czas, po którym nieużywany serwer się zatrzymuje; serwer zatrzymuje się także, gdy jego katalog główny projektu przestaje istnieć i gdy proces Nurt się kończy |
| `code.server_retry` | czas trwania | `5m` | czas przed ponownym uruchomieniem serwera, który zawiódł |
| `code.max_servers` | liczba całkowita | `4` | serwery działające jednocześnie |
| `code.timeout` | czas trwania | `20s` | limit czasu żądania do serwera |
| `code.timeout_max` | czas trwania | `2m` | największy limit czasu, jaki może zażądać polecenie |
| `code.index_max_files` | liczba całkowita | `20000` | największa liczba plików indeksowanych do analizy składniowej |
| `code.file_bytes_max` | rozmiar | `1mib` | największy analizowany plik |
| `code.diagnostics_quiet` | czas trwania | `1500ms` | czas bez nowych diagnostyk, po którym diagnostyki są kompletne (co najmniej `50ms`) |

<a id="711-documents-sql"></a>

### 7.11 `[documents]`, `[sql]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `documents.max_bytes` | rozmiar | `256mib` | największy odczytywany dokument ustrukturyzowany |
| `documents.yaml_version` | `1.1`, `1.2` | `1.2` | wersja YAML dokumentów bez dyrektywy |
| `documents.xml_external_entities` | wartość logiczna | `false` | rozwiązywanie encji zewnętrznych dokumentów XML |
| `sql.busy_timeout` | czas trwania | `5s` | oczekiwanie na zablokowaną bazę SQLite |
| `sql.lock_timeout` | czas trwania | `15s` | oczekiwanie `db.sql` i `db.restore` na zablokowaną tabelę PostgreSQL lub MySQL; MySQL liczy pełne sekundy |
| `sql.copy_max` | rozmiar | `256mib` | największa tabela, w bajtach wierszy, której wiersze zmiana przez `db.sql` kopiuje na potrzeby `undo`; większa jest odrzucana błędem `E_LIMIT`, zanim zostanie zmieniona; kopia przechodzi przez pamięć |

<a id="712-programs-http"></a>

### 7.12 `[programs]`, `[http]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `programs.catalogs` | lista ścieżek lub tabel `{ path, priority, enabled }` | `[]` | zewnętrzne katalogi programów w formacie `nurt-program-catalog/1`; bez nich polecenia opisują zainstalowane programy |
| `programs.index_dir` | ścieżka | brak: katalog pamięci podręcznej użytkownika | katalog indeksu programów |
| `programs.help_timeout` | czas trwania | `3s` | limit czasu odczytu pomocy programu na żądanie |
| `programs.sources_disabled` | lista wartości `path`, `package`, `app`, `man`, `catalog` | `[]` | źródła informacji o programach, które nie są używane |
| `http.proxy` | URL | brak: ustawienie systemowe | serwer pośredniczący żądań HTTP i pobrań Git |

<a id="713-git"></a>

### 7.13 `[git]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `git.trash_refs` | wartość logiczna | `false` | zachowywanie usuniętych gałęzi w `refs/nurt/trash/` |
| `git.hooks.timeout` | czas trwania | `10m` | limit czasu haka repozytorium |
| `git.ssh.known_hosts` | `strict`, `accept_new` | `strict` | weryfikacja kluczy hostów SSH |
| `git.ssh.identity_files` | lista ścieżek | `[]`: standardowe pliki tożsamości | pliki kluczy prywatnych |
| `git.signing.key_file` | ścieżka | brak | plik tajnego klucza OpenPGP, importowany do tymczasowego katalogu domowego GnuPG w celu podpisywania zatwierdzeń, gdy konfiguracja repozytorium nie wskazuje klucza przechowywanego przez `gpg-agent` |
| `git.signing.openpgp_source` | `gpg_agent`, `key_file` | brak: gpg-agent, a następnie plik klucza | jedyny posiadacz tajnego klucza używanego do podpisów OpenPGP; podpis w obu przypadkach tworzy GnuPG (`gpg.openpgp.program` lub `gpg.program`) |
| `git.checkpoint.keep` | liczba całkowita | `50` | punkty kontrolne zachowywane na repozytorium |
| `git.status.limit` | liczba całkowita | `200` | wpisy wymieniane przez `git.status` przed stronicowaniem |
| `git.network.timeout` | czas trwania | `5m` | limit czasu operacji sieciowej |

Konfiguracja repozytorium Git (na przykład `user.signingKey`,
`commit.gpgSign`, `http.proxy`, `core.*`) obowiązuje tak jak w Git; powyższe
klucze obejmują tylko to, czego Git nie definiuje.

<a id="714-verify-ext-service-state-log-session"></a>

### 7.14 `[verify]`, `[ext]`, `[service]`, `[state]`, `[log]`, `[session]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `verify.history_max` | liczba całkowita | `50` | przebiegi testów zachowywane do porównania |
| `ext.dir` | ścieżka | brak: `ext` w katalogu konfiguracji | katalog rozszerzeń |
| `ext.native` | wartość logiczna | `false` | zezwolenie na natywne biblioteki rozszerzeń obok WebAssembly |
| `service.mode` | `user`, `system` | `user` | tryb instalacji usługi działającej w tle; `user` działa dla konta (w systemie Linux z włączonym lingering), `system` jest zalecany dla serwerów |
| `state.dir` | ścieżka | brak: katalog stanu systemu operacyjnego | katalog stanu |
| `log.level` | `error`, `warn`, `info`, `debug`, `trace` | `warn` | poziom logów diagnostycznych |
| `session.id` | tekst | brak | identyfikator sesji zapisywany w koszu |
| `session.ttl` | czas trwania | `24h` | czas bez wywołań, po którym wygasają ustawienia sesji (na przykład limity ustawione przez `trash.limits` dla sesji) |
| `session.prompt` | tekst | brak: znak zachęty produktu z katalogiem bazowym | format lewego znaku zachęty sesji interaktywnej; symbole zastępcze w nawiasach klamrowych: `{dir}`, `{dirname}`, `{git}`, `{code}`, `{time}`, `{user}`, `{host}`, `{jobs}`, `{sigil}`, `{shell}`, `{nl}` oraz kolory; polecenie `prompt "<format>"` w sesji lub w pliku `init.nurt` zastępuje ten klucz |

<a id="715-privilege"></a>

### 7.15 `[privilege]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `privilege.default` | `account`, `elevated`, `auto` | `account` | wartość parametru wywołania `privilege`, gdy wywołanie go nie podaje; może ją ustawić silnik osadzający |
| `privilege.allowed` | wartość logiczna | `true` | gdy `false`, `elevated` i `auto` kończą się błędem `E_PRIVILEGE` i przyczyną `disabled_by_configuration`; przełącznik, którym silnik osadzający stosuje swoją politykę |
| `privilege.backends` | lista wartości `self`, `broker`, `sudo`, `doas`, `run0` | brak: lista systemowa | dozwolone backendy w kolejności prób; lista systemowa to `["self", "broker", "sudo", "doas", "run0"]` w systemie Linux, `["self", "broker", "sudo"]` w systemie macOS i `["self", "broker"]` w systemie Windows; `broker` to usługa podnoszenia uprawnień systemu Windows (`nurt service install --elevation`), raportowana jako `not_installed`, gdy jej nie ma, oraz w innych systemach |
| `privilege.group` | tekst | brak: `sudo` lub `wheel` (Linux), `admin` (macOS) | grupa uprawniona do korzystania z usługi podnoszenia uprawnień w systemach Linux i macOS; systemy te nie mają takiej usługi, więc żaden backend nie czyta klucza. W systemie Windows konta wskazuje się podczas instalacji usługi |

Plik projektu nie może ustawiać `privilege.*`.

<a id="716-mcp"></a>

### 7.16 `[mcp]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `mcp.notify_jobs` | wartość logiczna | `true` | gdy `true` (wartość domyślna), serwer MCP wysyła zdarzenia `job.started` i `job.finished` zadań sesji do tej sesji jako `notifications/message` (rejestrator `nurt.job`, poziom `notice`), także po zakończeniu wywołania, które uruchomiło zadanie, tak aby agent poznał wynik zadania w tle bez odpytywania; `data` zdarzeń `job.started` i `job.finished` jest obiektem o jednym kształcie z polami `text`, `job`, `state`, `program`, `label` i `started`, a koniec dodaje `elapsed_ms`, `exit_code`, `signal`, `stdout_tail` i `stderr_tail` (ostatnie 20 wierszy każdego strumienia), `changes`, `op` (numer operacji, który przyjmuje `undo`) i `output_file`; `false` wyłącza powiadomienia; to klient decyduje, czy powiadomienie dociera do modelu |

Plik projektu nie może ustawiać `mcp.*`.

<a id="717-sandbox"></a>

### 7.17 `[sandbox]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `sandbox.enabled` | wartość logiczna | `true` | gdy `false`, `run` z parametrem `sandbox` kończy się błędem `E_UNSUPPORTED` z przyczyną `disabled` |
| `sandbox.mode` | `auto`, `rootless`, `identity`, `fuse` | `auto` | sposób budowy warstwy: `identity` dla administratora, w przeciwnym razie `rootless`, a gdy to niemożliwe — `fuse`, jeżeli zainstalowano `fuse-overlayfs`; `fuse` także wtedy, gdy katalog roboczy albo katalog nad nim należy do innej grupy konta |
| `sandbox.net` | `block`, `log`, `allow` | `block` | sieć programu w warstwie: własna przestrzeń nazw wyłącznie z interfejsem pętli zwrotnej, sieć rzeczywista z rejestrowaniem prób połączeń albo sieć rzeczywista bez rejestrowania |
| `sandbox.identity` | `user`, `root` | `user` | tożsamość programu w warstwie: identyfikator konta wywołującego albo identyfikator 0 w przestrzeni użytkowników |
| `sandbox.store` | `memory`, `disk` | `memory` | miejsce przechowywania zapisów warstwy |
| `sandbox.store_dir` | ścieżka | pusta | katalog magazynów na dysku, używany przy `store = "disk"`: zapisy uruchomienia leżą w `<store_dir>/sb<N>`, dopóki program działa i warstwa jest eksportowana; wartość pusta trzyma je w katalogu `disk` warstwy. Katalog powstaje z trybem `0700`, jest ukryty w widoku i wyłączony z dolnych warstw nakładek; musi być ścieżką bezwzględną bez `,`, `:` i `\`, leżeć poniżej punktu montowania systemu plików objętego warstwą i nie pod dowiązaniem montowania innego katalogu |
| `sandbox.max_size` | rozmiar | `2gib` | największy rozmiar zapisów jednej warstwy; po jego przekroczeniu program otrzymuje `ENOSPC` |
| `sandbox.max_entries` | liczba całkowita | `500000` | największa liczba zmienionych wpisów jednej warstwy po eksporcie |
| `sandbox.max_events` | liczba całkowita | `50000` | największa liczba zdarzeń procesów i sieci zachowywanych przed przejściem do samego zliczania |
| `sandbox.export_timeout` | czas | `120s` | czas na eksport warstwy po zakończeniu programu |
| `sandbox.retention` | czas | `24h` | czas przechowywania warstw zatwierdzonych, odrzuconych, nieudanych i utraconych |
| `sandbox.pending_max_age` | czas | `7d` | czas przechowywania warstw oczekujących na zatwierdzenie |
| `sandbox.store_max_size` | rozmiar | `8gib` | największy łączny rozmiar magazynów; po jego przekroczeniu nowa warstwa kończy się błędem `E_LIMIT` |
| `sandbox.max_layers` | liczba całkowita | `64` | największa liczba przechowywanych warstw |
| `sandbox.hardening` | `default`, `strict`, `relaxed` | `default` | profil wywołań systemowych, których odmawia filtr warstwy: jądro, moduły, pęki kluczy, `io_uring`, montowania i przestrzenie nazw; przy `strict` także debugowanie innych procesów; przy `relaxed` bez montowań i przestrzeni nazw |
| `sandbox.unsupported_fs` | `readonly`, `passthrough`, `fail` | `readonly` | zachowanie w systemie plików, który nie obsługuje warstwy (FUSE, CIFS, ecryptfs, 9p): widoczny bez możliwości zapisu, zapisy trafiające do rzeczywistego systemu plików albo błąd `E_UNSUPPORTED` |
| `sandbox.mask` | lista ścieżek | gniazda Dockera, containerd, Podmana, magistrali systemowej, systemd i snapd | ścieżki zastępowane pustym wpisem bez możliwości zapisu |
| `sandbox.diff_max_bytes` | rozmiar | `1mib` | największy plik, dla którego obliczana jest różnica tekstowa |
| `sandbox.diff_exclude` | lista wzorców | `**/.env`, `**/.env.*`, `**/*.pem`, `**/*.key`, `**/id_rsa*`, `**/id_ed25519*`, `**/.netrc`, `/etc/shadow`, `/etc/gshadow` | pliki, dla których raport podaje wyłącznie skróty i flagę `diff_omitted_secret` |
| `sandbox.observe` | `all`, `network`, `none` | `all` | rejestrowane wywołania systemowe: uruchomienia programów i próby połączeń, wyłącznie próby połączeń albo żadne |
| `sandbox.kill_on_exit` | wartość logiczna | `true` | pozostałe procesy warstwy są kończone po zakończeniu jej głównego programu |

Plik projektu nie może ustawiać `sandbox.*`.

<a id="718-remote"></a>

### 7.18 `[remote]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `remote.engine` | `auto`, `installed`, `upload` | `auto` | silnik `remote.run` na hoście, gdy wywołanie go nie wskazuje (zmienna `NURT_REMOTE_ENGINE`): zainstalowany `nurt`, a przy jego braku tymczasowy silnik przesyłany, uruchamiany i usuwany; wyłącznie zainstalowany `nurt`; zawsze tymczasowy silnik; przez WinRM tak samo jak przez ssh, z fazami PowerShell hosta Windows |
| `remote.engine_dir` | ścieżka | pusta | lokalny katalog z archiwami wydania `nurt-<wersja>-<cel>.tar.gz` i plikiem `checksums.txt` (zmienna `NURT_REMOTE_ENGINE_DIR`); źródło tymczasowego silnika dla hosta, którego celu nie obsługuje uruchomiony `nurt`; archiwum o sumie SHA-256 innej niż w `checksums.txt` kończy się błędem `E_HASH_MISMATCH` |
| `remote.engine_max_bytes` | rozmiar | `512mib` | największy tymczasowy silnik po rozpakowaniu; większy plik kończy się błędem `E_LIMIT` |
| `remote.stale_after` | czas | `1h` | wiek, po którym przesłanie usuwa porzucone katalogi tymczasowe `nurt-rpc.*` konta na hoście |
| `remote.engine_cache` | `none`, `user` | `none` | pamięć podręczna `remote.run` na hoście, gdy wywołanie jej nie wskazuje (zmienna `NURT_REMOTE_ENGINE_CACHE`): każde wywołanie przesyła tymczasowy silnik; albo silnik zostaje w `$HOME/.cache/nurt-remote/<wersja>-<cel>` (macOS: `$HOME/Library/Caches/nurt-remote`) w trybie 0700, jest sprawdzany sumą SHA-256 przed każdym użyciem, zachowywane są dwa ostatnio używane wpisy, a wpisy nieużywane przez 30 dni są usuwane |
| `remote.engine_download` | wartość logiczna | `false` | czy `remote.run` może pobrać archiwum wydania bieżącej wersji dla celu hosta, gdy wywołanie tego nie wskazuje (zmienna `NURT_REMOTE_ENGINE_DOWNLOAD`): `curl` pobiera archiwum, `checksums.txt` i `checksums.txt.asc` spod `<NURT_RELEASES_URL>/download/v<wersja>/` (adres domyślny `https://github.com/DanacoOfficial/danaco-nurt/releases`), `gpg` sprawdza podpis kluczem wydania we własnym tymczasowym katalogu domowym, a suma SHA-256 archiwum jest porównywana z `checksums.txt`; nieprawidłowy podpis kończy się błędem `E_HASH_MISMATCH` (`signature_invalid`), brak programu błędem `E_EXTERNAL_MISSING` (`curl_missing`, `gpg_missing`); pliki pozostają w `remote-engines/<wersja>/<cel>/` katalogu stanu |

Plik projektu nie może ustawiać `remote.*`: projekt nie wybiera programu wysyłanego na inne hosty.

<a id="719-container"></a>

### 7.19 `[container]`

| Klucz | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `container.image_copy_max` | rozmiar | `2gib` | największy obraz, który `container` zapisuje przed jego usunięciem |
| `container.volume_copy_max` | rozmiar | `1gib` | największy wolumen, który `container` kopiuje przed jego usunięciem |
| `container.volume_stream_max` | rozmiar | `256mib` | największy wolumen kopiowany przez środowisko kontenerów, gdy konto nie może odczytać jego katalogu; kopia przechodzi przez pamięć |

Zasób powyżej swojego limitu jest usuwany bez kopii, a usunięcie jest zgłaszane jako nieodwracalne, zanim się wykona. Plik projektu nie może ustawiać `container.*`.

<a id="8-interface-for-implementations"></a>

## 8. Interfejs dla implementacji

Moduł `nurt_contracts::config` udostępnia:

| Element | Przeznaczenie |
|---|---|
| `Config` i jego sekcje | typowana konfiguracja z wbudowanymi wartościami domyślnymi (`Default`) oraz deserializacją TOML lub JSON |
| `ConfigLevel` | siedem poziomów, w rosnącym pierwszeństwie |
| `allowed_at(level, key)` | reguła z sekcji 3 jako czysta funkcja |
| `ConfigLayer`, `resolve(layers, project_trusted)` | scalanie poziomów z dopuszczaniem, uwagami i poziomem każdego klucza |
| `trusted_projects(layers)` | projekty zaufane z poziomów, które mogą deklarować zaufanie |
| `env_layer(vars, separator)` | poziom środowiska zbudowany ze zmiennych procesu |
| `known_keys()`, `ENV_VARS` | każdy klucz i każda zmienna formatu |
| `PROJECT_FLOOR_MAX_OPS`, `PROJECT_FLOOR_MAX_AGE` | progi wartości z plików projektu |

Testy zgodności sprawdzają wartości
domyślne względem `spec/golden/config/defaults.toml`, wygenerowany schemat
względem zatwierdzonego pliku, każdy plik wzorcowy względem schematu,
pierwszeństwo siedmiu poziomów dla trzech limitów retencji, reguły zaufania
oraz poziom środowiska.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
