<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/node-engine-benchmark.md -->
<!-- Responsibility:   Documents Node engine benchmark. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.7, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Pomiar silników Node {#node-engine-benchmark}

Dokument jest procedurą pomiaru, który rozstrzyga o silniku warstwy Node (rozdział 2 dokumentu [node.md](node.md)): czas startu, czas obliczeń, czas instalacji, zgodność z test262, przyrost pliku wykonywalnego i czas budowy QuickJS-NG, Boa oraz `deno_core` z V8, w porównaniu z Node.js 26.14.0. Pomiar wykonuje się jednokrotnie, w pełnej kontroli wydania 0.1.6, na maszynie, która w tym czasie niczego nie buduje. Definicje zestawów znajdują się w `bench/suites/`; programem jest `nurt-bench suite`.

## 1. Co jest mierzone {#1-what-is-measured}

| Wartość | Sposób | Miejsce zapisu |
|---|---|---|
| czas startu | zestaw `js-startup`: 50 uruchomień `-e 1` oraz mniejszych skryptów | `results/js-startup/<podmiot>.json` |
| czas obliczeń | zestaw `js-compute`: `fib(30)`, sortowanie, JSON, łańcuchy znaków, `acorn` na pliku 9,1 MB, `terser` na pliku 544 KB | `results/js-compute/<podmiot>.json` |
| scenariusze bramek | zestaw `js-compute`: `tsc --version` i `npm run build` projektu wzorcowego | `results/js-compute/<podmiot>.json` |
| czas instalacji | zestaw `npm-install`: `npm ci` z zimną i ciepłą pamięcią podręczną, `npm install` bez pliku blokady, `npx` programu lokalnego | `results/npm-install/<podmiot>.json` |
| zgodność | test262 w jednym przypiętym commicie, jeden przebieg na silnik | `results/facts.toml` i dzienniki |
| rozmiar pliku wykonywalnego | rozmiar po usunięciu symboli każdego programu silnika, rozmiar `nurt` względem wydania 0.1.5 | `results/facts.toml` |
| czas budowy | czysta budowa wydania każdego programu silnika | `results/facts.toml` |

Podmioty pomiaru:

| Podmiot | Warstwa | Program | Wersja |
|---|---|---|---|
| `node` | node | wzorzec: `node`, `npm`, `npx` z oficjalnego archiwum | Node.js 26.14.0, npm 11.21.3, V8 14.6.202.34 |
| `nurt` | node | `nurt` uruchamiany jako `node`, `npm`, `npx` | kopia robocza `release-0.1.6` |
| `quickjs-ng` | engine | `qjs` | QuickJS-NG v0.18.0, silnik dołączany przez `rquickjs` 0.15.0 |
| `boa` | engine | `boa` z crate'u `boa_cli` | 0.22.0 |
| `v8` | engine | `deno-core-runner` z `bench/engines/deno-core-runner` | `deno_core` 0.413.0, crate `v8` 150.4.0 |

Scenariusz warstwy `engine` wymaga wyłącznie programu, który wykonuje plik skryptu i ma `console.log`; działa na każdym podmiocie. Scenariusz warstwy `node` wymaga interfejsu programistycznego Node.js i działa wyłącznie na `node` i `nurt`. Zestawy porównują więc trzy silniki w scenariuszach `engine`, a `nurt` z `node` we wszystkich scenariuszach.

## 2. Przygotowanie maszyny {#2-preparation-of-the-machine}

Wymagania: Linux x86_64 z co najmniej 16 GiB pamięci i 30 GiB wolnego miejsca na dysku, dostęp do sieci, `git`, `cmake`, kompilator C, `curl`, `python3` oraz łańcuch narzędzi Rust workspace (1.98 lub nowszy). W czasie pomiaru na maszynie nie działa nic innego: kontrola wydania nie buduje równolegle, maszyna ma stałą politykę częstotliwości procesora i nie jest zalogowany żaden inny użytkownik. Maszynę zapisuje się w pliku `results/machine.txt`:

```text
export WORK=/srv/nurt-engine-benchmark
export REPO=/srv/nurt-release-0.1.6
mkdir -p "$WORK"/engines "$WORK"/bin/nurt "$WORK"/downloads "$WORK"/results
{ uname -a; lscpu; grep MemTotal /proc/meminfo; rustc --version; cmake --version | head -n 1; } > "$WORK"/results/machine.txt
```

`REPO` jest kopią roboczą `release-0.1.6`, która zawiera pozycje pracy W16.1 (adapter silnika) oraz W16.4–W16.19 albo późniejszy stan gałęzi; pomiar podmiotu `nurt` wymaga `nurt` z cechą `node`.

## 3. Budowa podmiotów {#3-build-of-the-subjects}

Każdą budowę mierzy się słowem kluczowym powłoki `time`; wartość `real` jest czasem budowy w sekundach i trafia do pliku faktów (rozdział 6). Polecenia wykonuje się jedno po drugim.

### 3.1 Node.js 26.14.0 (wzorzec) {#31-nodejs-26140-reference}

```text
cd "$WORK"/downloads
curl -fLO https://nodejs.org/dist/v26.14.0/node-v26.14.0-linux-x64.tar.xz
curl -fLO https://nodejs.org/dist/v26.14.0/SHASUMS256.txt
grep ' node-v26.14.0-linux-x64.tar.xz$' SHASUMS256.txt | sha256sum -c -
tar -xJf node-v26.14.0-linux-x64.tar.xz -C "$WORK"/engines
export NODE_BIN="$WORK"/engines/node-v26.14.0-linux-x64/bin
"$NODE_BIN"/node -p "process.versions.node + ' ' + process.versions.v8"
"$NODE_BIN"/npm --version
```

Oczekiwane wyjście to `26.14.0 14.6.202.34` oraz `11.21.3`.

### 3.2 QuickJS-NG v0.18.0 {#32-quickjs-ng-v0180}

```text
git clone --depth 1 --branch v0.18.0 https://github.com/quickjs-ng/quickjs "$WORK"/engines/quickjs-ng
cd "$WORK"/engines/quickjs-ng
cmake -B build -DCMAKE_BUILD_TYPE=Release
time cmake --build build -j "$(nproc)"
strip -o "$WORK"/bin/qjs build/qjs
stat -c %s "$WORK"/bin/qjs
```

Znacznik `v0.18.0` odpowiada silnikowi `rquickjs` 0.15.0: jego plik `quickjs/quickjs.h` definiuje `QJS_VERSION_MAJOR 0`, `QJS_VERSION_MINOR 18` i `QJS_VERSION_PATCH 0`. `rquickjs` stosuje łatki (kontrola stosu, atomowe identyfikatory klas, MSVC), których program `qjs` nie ma; pomiar silnika zintegrowanego wykonuje się ponownie na samym `nurt` (rozdział 5.3).

### 3.3 Boa 0.22.0 {#33-boa-0220}

```text
time cargo install boa_cli --version 0.22.0 --locked --root "$WORK"/engines/boa
strip -o "$WORK"/bin/boa "$WORK"/engines/boa/bin/boa
stat -c %s "$WORK"/bin/boa
git clone --depth 1 --branch v0.22 https://github.com/boa-dev/boa "$WORK"/engines/boa-src
cd "$WORK"/engines/boa-src
cargo build --release -p boa_tester
```

Czasem budowy Boa jest wartość `real` polecenia `cargo install`. Druga część buduje uruchamiacz test262 Boa (rozdział 4).

### 3.4 V8 przez `deno_core` 0.413.0 {#34-v8-through-deno_core-04130}

```text
cd "$REPO"
time cargo build --release --manifest-path bench/engines/deno-core-runner/Cargo.toml --target-dir "$WORK"/engines/deno-core-runner-target
strip -o "$WORK"/bin/deno-core-runner "$WORK"/engines/deno-core-runner-target/release/deno-core-runner
stat -c %s "$WORK"/bin/deno-core-runner
```

Crate `v8` pobiera statyczną bibliotekę V8 z GitHub w czasie tej budowy; czas pobierania wchodzi w czas budowy, a raport go wskazuje. Drugą wartością jest czas budowy z biblioteką już obecną w pamięci podręcznej: należy usunąć katalog `deno-core-runner-target`, zachować pamięć podręczną crate'u `v8` (`RUSTY_V8_ARCHIVE` ustawione na pobrany plik) i zbudować ponownie.

### 3.5 `nurt` i `nurt-bench` {#35-nurt-and-nurt-bench}

```text
cd "$REPO"
time cargo build --release --locked -p nurt-cli
cargo build --release --locked -p nurt-bench
stat -c %s target/release/nurt
ln -sf "$REPO"/target/release/nurt "$WORK"/bin/nurt/node
ln -sf "$REPO"/target/release/nurt "$WORK"/bin/nurt/npm
ln -sf "$REPO"/target/release/nurt "$WORK"/bin/nurt/npx
```

Dowiązania wybierają personality po nazwie programu. Dla rozmiaru względem wydania 0.1.5 (kryterium C18) budowę bazową wykonuje się w drugim drzewie roboczym, a rozmiary obu plików wykonywalnych zbudowanych tym samym profilem porównuje się:

```text
git -C "$REPO" worktree add "$WORK"/nurt-0.1.5 origin/release-0.1.5
cd "$WORK"/nurt-0.1.5
cargo build --release --locked -p nurt-cli
stat -c %s target/release/nurt
```

Przyrost obejmuje wszystko, co dodało wydanie 0.1.6, nie tylko warstwę Node. Gdy kryterium C18 nie jest spełnione, `release-0.1.6` buduje się jeszcze raz z cechami domyślnymi `nurt-cli` pomniejszonymi o `node`, a różnicę tej budowy i budowy pełnej zapisuje się w raporcie, aby znać przyrost spowodowany warstwą Node.

## 4. Zgodność z test262 {#4-conformance-to-test262}

Wszystkie przebiegi używają jednej kopii test262 w commicie `b0d6185d13764bb1aef168218a1a034d646a70a3` (czoło `tc39/test262` w dniu 2026-12-03):

```text
git clone https://github.com/tc39/test262 "$WORK"/test262
git -C "$WORK"/test262 checkout b0d6185d13764bb1aef168218a1a034d646a70a3
```

### 4.1 QuickJS-NG {#41-quickjs-ng}

```text
cd "$WORK"/engines/quickjs-ng
ln -sfn "$WORK"/test262 test262
build/run-test262 -m -c test262.conf -a 2>&1 | tee "$WORK"/results/test262-quickjs-ng.log | tail -n 5
```

Ostatni wiersz ma postać `Result: F/T errors, E excluded, S skipped`. `passed` to `T - F`, `failed` to `F`, `skipped` to `E + S`.

### 4.2 Boa {#42-boa}

```text
cd "$WORK"/engines/boa-src
target/release/boa_tester run --test262-path "$WORK"/test262 --suite test --output "$WORK"/results/test262-boa -c test262_config.toml 2>&1 | tee "$WORK"/results/test262-boa.log | tail -n 20
```

Sumy znajdują się w `results/test262-boa/latest.json` (`t` testów łącznie, `o` zaliczonych, `i` ignorowanych, `p` awarii) oraz na końcu dziennika. `failed` to `t - o - i`.

### 4.3 V8 {#43-v8}

`test262-harness` z `eshost` uruchamia test262 na programie, który ma interfejs znanego hosta. Program `deno-core-runner` go nie ma, więc V8 mierzy się przez V8 wzorcowego Node.js (V8 14.6.202.34). V8 z `deno_core` 0.413.0 jest nowszą wersją tego samego silnika; wynik jest dla niego dolną granicą, a plik faktów podaje zmierzoną wersję.

```text
"$NODE_BIN"/npm install --prefix "$WORK"/harness test262-harness@10.0.0
"$WORK"/harness/node_modules/.bin/test262-harness --host-type=node --host-path="$NODE_BIN"/node --test262-dir "$WORK"/test262 -t 8 --reporter simple "$WORK/test262/test/language/**/*.js" "$WORK/test262/test/built-ins/**/*.js" "$WORK/test262/test/annexB/**/*.js" --features-exclude=Temporal,ShadowRealm,decorators,import-defer,source-phase-imports,explicit-resource-management 2>&1 | tee "$WORK"/results/test262-v8.log | tail -n 5
```

Uruchamiacz wypisuje liczby testów, które wykonano, zaliczono i które zakończyły się niepowodzeniem; liczba testów pominiętych przez wykluczenie funkcji jest różnicą względem liczby plików.

### 4.4 Odczyt wyników {#44-reading-the-figures}

Trzy uruchamiacze stosują własne listy wykluczonych funkcji, więc liczby są porównywalne wyłącznie w stosunku `passed / (passed + failed)` oraz w liście funkcji, które każdy uruchamiacz pomija; raport kopiuje oba. Uruchamiacz `nurt-js-test262` (pozycja pracy W16.2) wykonuje każdy silnik za cechą `JsEngine` według jednej listy; gdy istnieje, jego liczby zastępują tę tabelę przy podejmowaniu decyzji, a jego plikiem bazowym jest `tests/js/test262-baseline.toml` (rozdział 7.1).

## 5. Pomiar {#5-measurement}

### 5.1 Plik podmiotów {#51-subjects-file}

```text
cat > "$WORK"/subjects.toml <<EOF
format = "nurt-bench-subjects/1"
reference = "node"

[[subject]]
name = "node"
layer = "node"
node = "$NODE_BIN/node"
npm = "$NODE_BIN/npm"
npx = "$NODE_BIN/npx"
path_prepend = ["$NODE_BIN"]

[[subject]]
name = "nurt"
layer = "node"
node = "$WORK/bin/nurt/node"
npm = "$WORK/bin/nurt/npm"
npx = "$WORK/bin/nurt/npx"
path_prepend = ["$WORK/bin/nurt"]

[[subject]]
name = "quickjs-ng"
layer = "engine"
node = "$WORK/bin/qjs"

[[subject]]
name = "boa"
layer = "engine"
node = "$WORK/bin/boa"

[[subject]]
name = "v8"
layer = "engine"
node = "$WORK/bin/deno-core-runner"
EOF
```

Pole `node` jest poleceniem, które wykonuje plik skryptu, `npm` i `npx` są poleceniami menedżera pakietów i uruchamiacza pakietów, a `path_prepend` wymienia katalogi umieszczane na początku `PATH` dla każdego procesu podmiotu, tak aby skrypt, który uruchamia `node` (tak robi `tsc` z `node_modules/.bin`), trafiał do podmiotu.

### 5.2 Uruchomienie zestawów {#52-run-of-the-suites}

```text
cd "$REPO"
target/release/nurt-bench suite run --suite bench/suites/js-startup.toml --suite bench/suites/js-compute.toml --suite bench/suites/npm-install.toml --subjects "$WORK"/subjects.toml --work "$WORK"/suite-work --definitions bench/suites --out "$WORK"/results 2>&1 | tee "$WORK"/results/suite-run.log
```

Program przygotowuje każdy zestaw jednokrotnie z podmiotem wzorcowym (pobranie plików wejściowych ze sprawdzeniem SHA-256, instalacja `typescript` 5.9.3 i projektów wzorcowych prawdziwym npm), a następnie wykonuje każdy scenariusz dla każdego podmiotu, jedno uruchomienie po drugim, i zapisuje `results/<zestaw>/<podmiot>.json`. Scenariusz, który się nie powiódł, nie zatrzymuje pozostałych; jego wynik ma status `failed` i powód. Kod wyjścia wynosi 1, gdy jakiś scenariusz się nie powiódł. Opcje `--subject NAZWA`, `--scenario ID` i `--repeats N` ograniczają przebieg, na przykład do powtórzenia jednego scenariusza.

Zestawy wymagają sieci (rejestr i `cdn.jsdelivr.net`). Najdłużej trwają scenariusze `npm-install`; scenariusze `acorn-typescript` i `terser-lodash` trwają minuty na silnikach bez JIT. Limity czasu znajdują się w plikach zestawów.

### 5.3 Fakty {#53-facts}

Wartości, których zestawy nie wytwarzają, zapisuje się ręcznie w `results/facts.toml`, w formacie `nurt-bench-facts/1`: jeden wpis `[[subject]]` na podmiot, z polami z rozdziału 6.4. Źródła wartości:

| Pole | Źródło |
|---|---|
| `engine` | `process.versions.v8` wzorca; `qjs --help` albo znacznik dla QuickJS-NG; wersja crate'u dla Boa; `v8::V8::get_version()` albo wersja crate'u dla V8; `process.versions.quickjs` wypisane przez `nurt node -p` dla `nurt` |
| `binary_bytes` | rozmiar programu silnika po usunięciu symboli (rozdziały 3.2–3.4); dla `nurt` rozmiar `target/release/nurt` |
| `baseline_binary_bytes` | wyłącznie dla `nurt`: rozmiar `target/release/nurt` wydania 0.1.5 (rozdział 3.5) |
| `build_seconds` | wartość `real` mierzonej budowy podmiotu (rozdział 3) |
| `test262_passed`, `test262_failed`, `test262_skipped` | rozdział 4 |

### 5.4 Porównanie {#54-comparison}

```text
cd "$REPO"
target/release/nurt-bench suite compare "$WORK"/results --gates bench/suites/gates.toml --facts "$WORK"/results/facts.toml
```

Polecenie zapisuje `results/comparison.md` i `results/comparison.json` oraz wypisuje raport: mediany czasów ze stosunkiem do wzorca, werdykty bramek, fakty oraz scenariusze, których wyjście różni się od wyjścia wzorca. Kod wyjścia wynosi 0, gdy żadna bramka nie ma werdyktu `FAIL` i żadne wyjście się nie różni.

## 6. Formaty {#6-formats}

Wszystkie pliki są w UTF-8. Identyfikator formatu jest pierwszym polem pliku i jest sprawdzany przy wczytaniu.

### 6.1 Plik zestawu `nurt-bench-suite/1` {#61-suite-file-nurt-bench-suite1}

| Pole | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `format` | tekst | | `nurt-bench-suite/1` |
| `id` | tekst | | identyfikator zestawu; nazwa jego katalogu wyników |
| `description` | tekst | | opis |
| `prepare` | lista kroków | pusta | kroki wykonywane raz na wywołanie, w katalogu roboczym, z podmiotem wzorcowym |
| `scenario` | lista scenariuszy | | co najmniej jeden |

Scenariusz ma pola:

| Pole | Typ | Wartość domyślna | Znaczenie |
|---|---|---|---|
| `id` | tekst | | identyfikator, unikatowy w zestawie |
| `description` | tekst | | co scenariusz mierzy |
| `layer` | `engine` albo `node` | | warstwa, której scenariusz wymaga |
| `argv` | lista tekstów | | wiersz poleceń; słowa `{node}`, `{npm}`, `{npx}` rozwijają się do polecenia podmiotu (kilka słów), a `{reference_node}`, `{reference_npm}`, `{reference_npx}` do polecenia wzorca |
| `repeats` | liczba całkowita od 1 do 1000 | 10 | liczba mierzonych uruchomień |
| `warmup` | liczba całkowita | 0 | uruchomienia przed mierzonymi; ich czasy są odrzucane |
| `timeout_seconds` | liczba całkowita | 600 | limit czasu jednego uruchomienia; uruchomienie, które go przekroczy, jest zabijane wraz z grupą procesów, a scenariusz kończy się niepowodzeniem |
| `expect_exit` | liczba całkowita | 0 | oczekiwany kod wyjścia |
| `expect_stdout` | tekst | brak | tekst, który standardowe wyjście musi zawierać |
| `compare_output` | wartość logiczna | false | czy wyjście jest porównywane między podmiotami |
| `cwd` | tekst | katalog scenariusza | katalog roboczy |
| `prepare` | lista kroków | pusta | kroki wykonywane raz na podmiot przed pierwszym uruchomieniem |
| `each` | lista kroków | pusta | kroki wykonywane przed każdym uruchomieniem, także przed uruchomieniami rozgrzewkowymi |

Zastępniki tekstowe, używane w dowolnym miejscu napisu, to `{subject}`, `{work}` (wspólny katalog roboczy), `{dir}` (katalog scenariusza i podmiotu, `<work>/runs/<podmiot>/<scenariusz>`, opróżniany przed scenariuszem), `{suites}` (katalog definicji) i `{cache}` (pamięć podręczna pakietów podmiotu, `<work>/cache/<podmiot>`). Ścieżka względna jest względna wobec `{dir}`.

Krok jest tabelą z polem `kind`:

| `kind` | Pola | Działanie |
|---|---|---|
| `run` | `argv`, `cwd`, `timeout_seconds` (1800), `skip_if_exists` | uruchamia program i wymaga kodu wyjścia 0; krok jest pomijany, gdy istnieje ścieżka `skip_if_exists` |
| `download` | `url`, `path`, `sha256` | pobiera plik i sprawdza jego SHA-256; plik z tym skrótem jest zachowywany |
| `remove` | `path` | usuwa plik lub katalog; brak ścieżki nie jest błędem |
| `copy` | `from`, `to`, `skip_if_exists` | kopiuje plik lub drzewo katalogów, podążając za dowiązaniami symbolicznymi |
| `assemble` | `output`, `parts` | zapisuje skrypt z części: `text` (dosłowny tekst), `file` (zawartość pliku), `wrapped` (zawartość pliku w funkcji, której parametry `exports`, `module`, `define`, `require` są niezdefiniowane, tak aby biblioteka w uniwersalnym formacie modułów definiowała obiekt globalny), `json_string` (instrukcja `var <nazwa> = <napis JSON z pliku>;`) |

Krok zapisuje wyłącznie poniżej katalogu roboczego; każde inne miejsce docelowe jest odrzucane.

### 6.2 Plik podmiotów `nurt-bench-subjects/1` {#62-subjects-file-nurt-bench-subjects1}

| Pole | Typ | Znaczenie |
|---|---|---|
| `format` | tekst | `nurt-bench-subjects/1` |
| `reference` | tekst | nazwa podmiotu, z którym porównuje się pozostałe |
| `subject` | lista | podmioty |

Podmiot ma `name`, `layer` (`engine` albo `node`), `node` (polecenie, które wykonuje plik skryptu: program i jego początkowe argumenty, dzielone jak wiersz poleceń, ze ścieżkami bezwzględnymi), `npm` i `npx` (opcjonalne) oraz `path_prepend` (opcjonalna lista katalogów).

### 6.3 Plik wyników `nurt-bench-suite-result/1` {#63-result-file-nurt-bench-suite-result1}

Plik `results/<zestaw>/<podmiot>.json` ma pola `format`, `suite`, `subject`, `reference`, `layer`, `host` (`linux`, `windows`, `macos`), `cpus`, `started` (RFC 3339) i `scenarios`. Wynik scenariusza ma `id`, `layer`, `status` (`ok`, `failed`, `skipped`), `compare_output`, `message` (powód niepowodzenia lub pominięcia), `output` (pierwsze 200 znaków standardowego wyjścia ostatniego uruchomienia), `samples_ms` (czasy mierzonych uruchomień w milisekundach, w kolejności uruchomień) oraz `summary` z polami `count`, `min_ms`, `median_ms`, `mean_ms`, `p90_ms` (najbliższa ranga) i `max_ms`. Czas uruchomienia jest czasem zegarowym od startu procesu do jego zakończenia.

### 6.4 Plik bramek `nurt-bench-gates/1` i plik faktów `nurt-bench-facts/1` {#64-gates-file-nurt-bench-gates1-and-facts-file-nurt-bench-facts1}

Bramka ma `id`, `description`, `kind`, `suite`, `scenario` i `max`. Rodzaj `ratio` to mediana czasu podmiotu podzielona przez medianę czasu wzorca dla scenariusza; `median_ms` to mediana czasu podmiotu; `binary_growth_bytes` to `binary_bytes` pomniejszone o `baseline_binary_bytes` z faktów podmiotu. Bramka jest spełniona, gdy wartość wynosi najwyżej `max`; werdykt `no data` oznacza brak wyniku lub faktu i nie jest niepowodzeniem.

Bramki pliku `bench/suites/gates.toml`:

| Bramka | Wartość | Limit | Źródło |
|---|---|---|---|
| `Q-W16-1-tsc-version` | stosunek, scenariusz `tsc-version` zestawu `js-compute` | najwyżej 10 | bramka Q-W16-1 projektu: w przeciwnym razie V8 staje się pozycją pracy wydania 0.1.7 |
| `Q-W16-1-npm-run-build` | stosunek, scenariusz `npm-run-build` zestawu `js-compute` | najwyżej 10 | bramka Q-W16-1 |
| `C12-tsc-version` | stosunek, scenariusz `tsc-version` | najwyżej 5 | kryterium C12 dokumentu [node.md](node.md) |
| `C17` | mediana `eval-1` zestawu `js-startup` w milisekundach | najwyżej 15 | kryterium C17 |
| `C18` | przyrost pliku wykonywalnego w bajtach | najwyżej 12000000 | kryterium C18 |

Plik faktów ma `format` i jeden wpis `[[subject]]` na podmiot z polami `name`, `engine` (tekst wersji), `binary_bytes`, `baseline_binary_bytes`, `build_seconds`, `test262_passed`, `test262_failed` i `test262_skipped`; każde pole poza `name` jest opcjonalne.

## 7. Pliki, które wypełnia pomiar {#7-files-that-the-measurement-fills}

Pomiar nie zapisuje niczego w repozytorium. Poniższe pliki powstają w repozytorium po pomiarze, w pozycjach pracy wskazanych w tabeli, w formatach opisanych niżej; żaden z nich nie istnieje wcześniej.

| Plik | Tworzony przez | Zawartość |
|---|---|---|
| `tests/js/test262-baseline.toml` | W16.2, z pierwszego przebiegu `nurt-js-test262` | plik bazowy test262 dla silnika `nurt` |
| `tests/node/status.toml` | W16.20, z pierwszego przebiegu zaimportowanych testów Node.js | status każdego wybranego testu `nodejs/node` |

### 7.1 `tests/js/test262-baseline.toml` {#71-testsjstest262-baselinetoml}

| Pole | Typ | Znaczenie |
|---|---|---|
| `format` | tekst | `nurt-test262-baseline/1` |
| `test262_commit` | tekst | commit test262, który uruchomiono |
| `engine` | tekst | silnik i wersja, na przykład `quickjs-ng 0.18.0 (rquickjs 0.15.0)` |
| `runner` | tekst | `nurt-js-test262` i jego wersja |
| `totals` | tabela | `passed`, `failed`, `skipped` |
| `skip` | lista tabel | `path` (wzorzec ścieżek poniżej `test/`) i `reason`; testy, których uruchamiacz nie wykonuje |
| `expected_failure` | lista tabel | `path` (jeden plik testu), `mode` (`default`, `strict`), `reason`; testy, które się wykonują i kończą niepowodzeniem |

Zmiana nie może zmniejszyć `passed` i nie może dodać wpisu `expected_failure` bez powodu; kontrola uruchamiacza porównuje wynik z plikiem.

### 7.2 `tests/node/status.toml` {#72-testsnodestatustoml}

| Pole | Typ | Znaczenie |
|---|---|---|
| `format` | tekst | `nurt-node-status/1` |
| `node_version` | tekst | znacznik `nodejs/node`, z którego pochodzą testy, `v26.14.0` |
| `test` | lista tabel | `path` (względem korzenia `nodejs/node`), `status` (`pass`, `fail`, `skip`), `reason` (wymagane dla `fail` i `skip`), `group` (`must_pass` dla listy bramki G3, w przeciwnym razie puste) |

## 8. Decyzja po pomiarze {#8-decision-after-the-measurement}

Raport z rozdziału 5.4 trafia do Danaco Official wraz z plikami `results/`. Reguły decyzji:

1. Gdy `Q-W16-1-tsc-version` lub `Q-W16-1-npm-run-build` ma werdykt `FAIL`, wydanie 0.1.6 zachowuje QuickJS-NG, a backend V8 (cecha Cargo `engine-v8`, budowana z `deno_core`) staje się pozycją pracy wydania 0.1.7.
2. Gdy udział zaliczonych testów QuickJS-NG w test262 jest niższy niż 85 procent testów, które uruchamia (bramka G1 dokumentu [node.md](node.md)), a Boa bramkę osiąga, backend Boa staje się silnikiem zapasowym pozycji pracy W16.1; decyzję podejmuje Danaco Official.
3. Gdy `C17` lub `C18` ma werdykt `FAIL`, przyczynę ustala się i usuwa przed wydaniem; liczby trafiają do raportu.

Pomiar powtarza się w systemie Windows 11 (x86_64 i aarch64) oraz w systemie macOS z tymi samymi plikami zestawów: plik podmiotów wskazuje pliki wykonywalne tych systemów z `.exe` tam, gdzie trzeba, i ukośnikami w ścieżkach, a dowiązania z rozdziału 3.5 są dowiązaniami twardymi `node.exe`, `npm.exe` i `npx.exe` do `nurt.exe`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
