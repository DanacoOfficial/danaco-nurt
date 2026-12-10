<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/conventions/shell-replacement-measures.md -->
<!-- Responsibility:   Documents the measures M1 to M3 of the replacement of bash and PowerShell. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Miary zastąpienia powłoki

Wydanie 0.1.6 formułuje swój cel w trzech miarach. Program `shell-replacement` z crate `nurt-bench` oblicza je na podstawie korpusu w `tests/corpus` i zbudowanego programu `nurt`. Wynik jest taki sam dla tego samego korpusu i tego samego `nurt`, na każdej maszynie i przy każdej liczbie wątków.

| Miara | Pytanie | Cel wydania 0.1.6 |
|---|---|---|
| M1 | Jaki udział poleceń, które agenci przekazują narzędziom bash i PowerShell, wykonuje się bez powłoki? | 100 % zamrożonego korpusu |
| M2 | Ile wywołań i znaków wymagają zadania referencyjne w Nurt w porównaniu z bash? | Wywołań nie więcej niż w bash; znaków najwyżej 70 % wartości dla bash |
| M3 | Jaki udział skryptów `nurt migrate` tłumaczy w całości, bez `run ["bash", ...]` i `run ["pwsh", ...]`? | 100 % skryptów repozytorium; co najmniej 90 % skryptów zewnętrznych |

Nic z korpusu nie jest wykonywane. Polecenie lub skrypt jest tłumaczone przez `nurt migrate`, które go nie uruchamia. Rozwiązanie zadania referencyjnego w Nurt jest tylko wiązane przez `nurt check -e`.

## Uruchamianie pomiaru

```text
cargo run -p nurt-bench --bin shell-replacement -- \
    --corpus tests/corpus --nurt target/debug/nurt --check-tasks \
    --text report.txt --json report.json
```

| Opcja | Wartość domyślna | Znaczenie |
|---|---|---|
| `--corpus KATALOG` | wymagana | Katalog korpusu z podkatalogami `agent-commands`, `scripts` i `reference-tasks`. |
| `--commands KATALOG` | brak | Dodatkowy katalog z plikami poleceń w formacie `agent-commands`, na przykład prywatne polecenia z transkryptów własnych agentów. Można powtarzać. Zmienna środowiska `NURT_AGENT_COMMANDS` zawiera dalsze katalogi, rozdzielone jak wpisy `PATH`. |
| `--nurt ŚCIEŻKA` | zmienna środowiska `NURT_BIN`, potem `nurt` | Program, który tłumaczy korpus. |
| `--jobs N` | liczba procesorów | Liczba wątków wywołujących `nurt`. Wynik od niej nie zależy. |
| `--json PLIK` | brak | Plik, do którego trafia raport JSON. |
| `--text PLIK` | brak | Plik, do którego trafia raport tekstowy. Bez `--json` i `--text` raport tekstowy trafia na standardowe wyjście. |
| `--check-tasks` | wyłączona | Sprawdza każde wywołanie Nurt zadań referencyjnych przez `nurt check -e`. |
| `--limit N` | 0 | Mierzy tylko pierwsze N poleceń i skryptów; 0 oznacza wszystkie. |

Pomiar wywołuje `nurt` jako osobny program, więc ten sam program mierzy każde wydanie: pomiar bazowy wydania 0.1.5 jest raportem `shell-replacement` uruchomionego z plikiem wykonywalnym wydania 0.1.5, a raport późniejszego wydania jest raportem tego samego programu uruchomionego z plikiem wykonywalnym tego wydania. Pomiar uruchamia około jednego procesu `nurt` na każde polecenie i skrypt korpusu; `--jobs` ogranicza obciążenie maszyny.

## Warunek wydania

Żadna miara nie może być gorsza niż w poprzednim wydaniu. Raporty `shell-replacement` (`--json`) i przebiegi benchmarku długich sesji (`bench/sessions/session_bench.py run`) wydania są przechowywane w `bench/measures/` jako `NAZWA-<wersja>.json`, na przykład `shell-replacement-0.1.10.json` i `session-change-and-release-nurt-0.1.10.json`. `tools/release/measures_gate.py --directory bench/measures --previous 0.1.9 --current 0.1.10` zestawia każdy plik poprzedniego wydania z plikiem o tej samej nazwie wydania i porównuje: udział poleceń wykonywanych bez powłoki (M1), wywołania i znaki Nurta w zadaniach wzorcowych oraz ich udział w bashu (M2), udział skryptów przetłumaczonych w całości (M3) oraz wywołania, znaki, błędy i powtórzenia każdego przebiegu sesji. Miara gorsza oraz plik poprzedniego wydania bez pliku wydania powodują niepowodzenie bramki; kontrola wstępna wydania (`tools/release/release.sh`) uruchamia ją, gdy `bench/measures/` zawiera plik wydania. Wydanie 0.1.10 nie zawiera raportów, bo jego benchmarki nie były uruchamiane.

## Korpus

| Katalog | Zawartość |
|---|---|
| `tests/corpus/agent-commands` | Pliki JSON Lines; jedno polecenie w wierszu z polami `command`, `shell` (`bash`, `pwsh` lub `cmd`), `os` (`linux`, `macos`, `windows` lub `any`), `source` i `count`. Pliki są posortowane, identyczne polecenia scalone, a `count` jest ich częstością. |
| `tests/corpus/scripts` | Pliki skryptów na dowolnej głębokości: `repository` zawiera zamrożoną kopię skryptów z `tools/`, `packaging/`, `integrations/` i `website/scripts/`; `external` zawiera publiczne skrypty instalacyjne wraz z licencjami. |
| `tests/corpus/reference-tasks` | Jeden plik JSON na zadanie z polami `id`, `category`, `description`, `expected`, `bash` (wywołania narzędzia bash), `nurt` (wywołania narzędzia Nurt) i `source`. |

`tests/corpus/README.md` wymienia źródła, ich licencje i programy przygotowania w `tests/corpus/prepare`. Korpus w repozytorium zawiera wyłącznie źródła publiczne. Program nie ma domyślnego korpusu ani domyślnego katalogu poleceń: każda ścieżka pochodzi z `--corpus`, `--commands` lub `NURT_AGENT_COMMANDS`.

### Własne polecenia agentów

Aby zmierzyć polecenia własnych agentów, wyodrębnij je z transkryptów i przekaż wynik opcją `--commands`:

```text
python3 -I tests/corpus/prepare/extract_transcripts.py /ścieżka/do/transkryptów /ścieżka/do/prywatne/transcripts.jsonl /ścieżka/do/names.txt
shell-replacement --corpus tests/corpus --commands /ścieżka/do/prywatne --nurt target/debug/nurt
```

`extract_transcripts.py` przyjmuje trzy argumenty: katalog z transkryptami jako plikami `*.jsonl` na dowolnej głębokości, plik wynikowy i opcjonalnie plik nazw. Każdy wpis `tool_use` narzędzia, którego nazwa zawiera `bash`, `powershell` lub `pwsh`, a którego dane wejściowe mają tekstowe pole `command`, staje się jednym rekordem. Plik wynikowy ma jeden obiekt JSON w wierszu z polami `command` (tekst), `shell` (`bash`, `pwsh` lub `cmd`), `os` (`linux`, `macos`, `windows` lub `any`), `source` (nazwa źródła, tutaj `transcripts`) i `count` (częstość). Program usuwa sekrety i adresy e-mail, zastępuje katalogi domowe i adresy IPv4 oraz pomija polecenia dłuższe niż 1200 znaków. Plik nazw wymienia prywatne nazwy, których reguły ogólne nie znają, takie jak nazwy hostów, projektów wewnętrznych i katalogów: jedno wyrażenie regularne w wierszu, puste wiersze i wiersze zaczynające się od `#` są pomijane; każde dopasowanie zostaje zastąpione tekstem `example`. Przejrzyj wynik, zanim go udostępnisz: polecenia prywatne zostają na Twojej maszynie i nie należą do tego repozytorium.

## Klasy

Instrukcja skryptu lub polecenia jest klasyfikowana na podstawie jej pozycji w raporcie `nurt migrate --format json`. Klasą polecenia lub skryptu jest najgorsza klasa jego instrukcji.

| Klasa | Znaczenie |
|---|---|
| `native` | Przetłumaczona wyłącznie na polecenia Nurt. |
| `run` | Przetłumaczona i uruchamia program przez `run`, bez powłoki. Uruchomienie pliku skryptu projektu (`run ["bash", "tools/x.sh"]`) jest klasą `run`; mierzy je M3. |
| `needs_base` | Zależy od bieżącego katalogu (`E_PATH_RELATIVE`, samo `cd`, program bez `cwd`). Katalog dostarcza parametr wywołania `base`. |
| `requires_shell` | Konstrukcja powłoki bez tłumaczenia (pętla, warunek, funkcja, blok, `eval`, `source`, parametry, sterowanie przepływem, `||`, here-document) albo tłumaczenie uruchamiające powłokę: `run ["bash", "-c", ...]`, `run ["sh", "-c", ...]`, `run ["pwsh", "-Command", ...]`, `run ["cmd", "/C", ...]` lub parametr `shell:`. |
| `rejected` | Odrzucona: nieznana flaga, program lub operand albo nieobsługiwana forma. Polecenie `cmd` jest tłumaczone przez `nurt migrate --language cmd`, tak jak polecenie bash przez `--language bash`; polecenie bez reguły jest odrzucane. |

Polecenie przechodzi, gdy jego klasą jest `native`, `run` lub `needs_base`. Jednowierszowe polecenie bash jest tłumaczone jako `cd /home/user/work && POLECENIE`, co zastępuje katalog roboczy narzędzia agenta; każde inne polecenie jest tłumaczone w postaci pierwotnej. Katalog dotyczy pierwszej instrukcji wiersza, ponieważ `nurt migrate` stosuje `cd` tylko do polecenia po nim w tym samym wierszu; późniejsza instrukcja wiersza albo instrukcja polecenia wielowierszowego, która wymaga katalogu, jest klasy `needs_base`.

## Luki

Luka jest formą, która blokuje polecenia lub skrypty. Każde polecenie lub skrypt liczy się raz dla każdej ze swoich luk. Raport szereguje luki według liczby wystąpień, następnie według liczby różnych poleceń, następnie według klucza.

| Klucz | Znaczenie |
|---|---|
| `loop`, `condition`, `function`, `block`, `eval`, `source`, `parameters`, `control`, `or_list`, `here_document` | Konstrukcja powłoki bez tłumaczenia. |
| `shell-invocation: PROGRAM` | Tłumaczenie uruchamia powłokę. |
| `ZNACZNIK: PROGRAM` | Instrukcja programu `PROGRAM` jest odrzucona z powodu `ZNACZNIK` (nazwa w nawiasie na końcu opisu problemu w raporcie albo kod błędu). |
| `base: ZNACZNIK` | Instrukcja zależy od bieżącego katalogu (tylko M3; M1 liczy ją jako przechodzącą). |
| `interpreter-run: PROGRAM` | Tłumaczenie instrukcji skryptu uruchamia interpreter powłoki (tylko M3). |
| `migrate-failure` | `nurt migrate` nie zwrócił raportu. |

## M2

Wywołaniami są pozycje `bash` i `nurt` zadania; znakami są wartości skalarne Unicode tych pozycji. Cele są spełnione, gdy suma wywołań Nurt nie jest większa od sumy wywołań bash, a znaki wywołań Nurt stanowią najwyżej 700 na tysiąc znaków wywołań bash (`chars_permille`). `--check-tasks` zgłasza każde wywołanie Nurt, które `nurt check -e` odrzuca.

## M3

Skrypt jest przetłumaczony w całości, gdy żadna instrukcja nie jest nieprzetłumaczona i żadne tłumaczenie nie uruchamia interpretera powłoki. Grupami są pierwsze składniki ścieżki skryptu (`repository`, `external`); zbiorami są pierwsze dwa składniki ścieżki, która ma ich więcej niż dwa (`external/rustup`, `repository/tools`).

## Raport

Raport tekstowy ma po jednym bloku na miarę, z celem w pierwszym wierszu M1 i M2. Raport JSON ma format `nurt-shell-replacement/1`:

| Składnik | Zawartość |
|---|---|
| `format` | `nurt-shell-replacement/1` |
| `nurt_version` | Wynik `nurt -V`. |
| `corpus` | `records`, `occurrences`, `scripts`, `tasks`. |
| `m1` | `total` i `by_source`, każde z liczbami `unique` i `weighted` według klas; `gaps`. |
| `m2` | `tasks`, `categories`, `total`, `calls_not_more_than_bash`, `tasks_with_more_calls`, `chars_permille`, `validation`. |
| `m3` | `groups`, `by_set`, `scripts`, `gaps`. |

`unique` liczy każde różne polecenie raz; `weighted` liczy je tyle razy, ile występuje. Luka ma składniki `key`, `occurrences`, `commands` i `example`; przykładem jest najkrótsze zablokowane polecenie lub skrypt, w jednym wierszu o długości najwyżej 160 znaków.

## Ograniczenia

- Tłumaczenie nie wykonuje polecenia. Polecenie, które `nurt migrate` tłumaczy, nie ma udowodnionego wyniku równego wynikowi oryginału.
- Zgłaszany jest tylko pierwszy problem instrukcji, więc instrukcja z kilkoma lukami liczy się dla pierwszej z nich do czasu jej usunięcia.
- Polecenie w formie wielowierszowej jest mierzone bez przedrostka katalogu roboczego; jego ścieżki względne liczą się jako `needs_base`.
- `nurt` jest wywoływany raz dla każdego polecenia i skryptu, z własnym katalogiem stanu, a wywołanie nie ma limitu czasu.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
