<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/node.md -->
<!-- Responsibility:   Documents Node compatibility. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-07 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

<a id="node-compatibility"></a>

# Zgodność z Node

Specyfikacja określa, jak program `nurt` uruchamia programy JavaScript i TypeScript pod nazwami `node`, `npx` i `npm`, tak aby skrypty, pakiety i narzędzia napisane dla Node.js działały na maszynie, na której Node.js nie jest zainstalowany. Ustala silnik, docelową wersję Node.js, obsługiwany interfejs programistyczny, menedżer pakietów, ładowanie modułów natywnych, obsługę plików TypeScript oraz kryteria odbioru wyniku.

Dokument wiąże crate'y `nurt-js`, `nurt-node-lib`, `nurt-node-bindings`, `nurt-node-resolve`, `nurt-nodehost`, `nurt-napi`, `nurt-npm` i `nurt-js-test262` oraz testy odbiorcze wydania 0.1.6.

<a id="1-purpose-and-scope"></a>

## 1. Przeznaczenie i zakres

<a id="11-function"></a>

### 1.1 Funkcja

`nurt` zawiera wbudowany silnik JavaScript z interfejsem programistycznym zgodnym z Node.js. Poniższe wywołania działają w systemach Linux, macOS i Windows bez zainstalowanego `node`:

1. `node plik.js`, `node plik.mjs`, `node plik.cjs`, `node plik.ts`, `node plik.mts`, `node plik.cts`, `node -e "kod"`, `node -p "wyrażenie"`, `node -` (standardowe wejście), `node --check`, `node -r moduł`, `node --import moduł` oraz `node` bez argumentów (interaktywny REPL);
2. `npx pakiet argumenty` i `npm exec`;
3. `npm run skrypt`, `npm test`, `npm start`, `npm install`, `npm ci`, `npm ls`, `npm pack`, `npm init`, `npm view` (zakres określa rozdział 4);
4. pakiety w `node_modules`, wskazane polami `main`, `exports`, `imports`, `type` i `bin` pliku `package.json`;
5. moduły natywne (pliki `.node`) zbudowane dla Node-API (rozdział 3.7);
6. programy, które same uruchamiają `node`: skrypty z pierwszym wierszem `#!/usr/bin/env node`, `child_process.spawn('node', ...)`, `process.execPath` oraz narzędzia edytorów.

Wymaganie Danaco Official: po zainstalowaniu Nurt można odinstalować `node`, a istniejące programy i skrypty JavaScript działają dalej.

<a id="12-decisions"></a>

### 1.2 Decyzje

| Przedmiot | Decyzja |
|---|---|
| Silnik | QuickJS-NG przez crate `rquickjs` (wersja 0.15, która zawiera QuickJS-NG 0.18.0), za cechą `JsEngine`; V8 można dodać później jako cechę Cargo bez zmiany warstwy Node |
| Moduły natywne | pliki `.node` ładuje warstwa Node-API napisana w Rust (crate `nurt-napi`); `process.dlopen` nie kończy się już błędem `ERR_DLOPEN_FAILED` dla obsługiwanego modułu |
| Linia Node.js | najnowsza linia z długoterminowym wsparciem (LTS) w dniu 2026-12-03: Node.js 26 „Lithium”, wydanie v26.14.0 (rozdział 3.1) |
| Menedżer pakietów | hybrydowy: wbudowany `nurt-npm` dla poleceń z rozdziału 4.2, pakiet `npm` wykonywany na silniku dla pozostałych poleceń |
| TypeScript | usuwanie typów, jak w Node.js 26 (rozdział 3.6) |
| Platformy | Linux, macOS i Windows, na architekturach x86_64 i aarch64, w tym Windows aarch64 (`aarch64-pc-windows-msvc`) |
| Biblioteka Node | katalog `lib/` repozytorium `nodejs/node` w wersji v26.14.0 jest włączony do repozytorium, z wpisem w `NOTICE` i wpisem w `tools/ci/hygiene-allow.txt` |
| Zakres wydania 0.1.6 | cały zakres tej specyfikacji |

<a id="13-exclusions"></a>

### 1.3 Wyłączenia

| Element | Powód |
|---|---|
| Profilowanie V8 do dziennika (`--prof`) i przetwarzanie jego dziennika (`--prof-process`) | obie opcje są odrzucane: proces kończy się komunikatem `--prof is not supported` (albo `--prof-process is not supported`) i kodem wyjścia 9, ponieważ dziennik by nie powstał; debugger, `--cpu-prof`, `--heap-prof`, pokrycie i zrzuty sterty działają, a ich funkcje i węzły pochodzą z QuickJS-NG |
| Śledzenie V8 (`--trace-opt`, `--trace-deopt` i podobne opcje) | przyjmowane bez skutku |
| Aplikacje w jednym pliku wykonywalnym (`--build-sea`, `--experimental-sea-config`) | obie opcje są odrzucane komunikatem `<opcja> is not supported` i kodem wyjścia 9 |
| `node:vm` z pełną izolacją kontekstów, `node:v8`, `node:wasi` (poza podzbiorem z rozdziału 3.3) | patrz kolumna „Status” w rozdziale 3.3 |
| `tls` i `https` bez składnika OpenSSL (osobnej biblioteki współdzielonej `libnurt-openssl.so`, `libnurt-openssl.dylib` albo `nurt-openssl.dll` w gałęzi 3.5, którą dostarcza instalacja; nie ma jej na Linuksie z musl i na Windows na aarch64, nie jest szukana przy `NURT_OPENSSL=0`, a plik innej gałęzi lub bez wymaganego symbolu jest pomijany): TLS 1.0 i 1.1, renegocjacja, klucze współdzielone (PSK), komunikaty Finished, zestawy szyfrów z CBC lub bez utajniania z wyprzedzeniem | miejsce składnika zajmuje rustls, który ich nie ma; połączenie, które ich wymaga, kończy się błędem OpenSSL nieudanego uzgadniania, a `renegotiate()` kończy się błędem `ERR_SSL_NO_RENEGOTIATION` |
| Jeden `ArrayBuffer`, `Buffer` albo `WebAssembly.Memory` powyżej 2 GB | długości w QuickJS-NG mają 31 bitów; przydział kończy się błędem `RangeError` |
| Kodowania azjatyckie w `TextDecoder` | tablice pochodzą ze standardu Encoding; Node.js ma tablice ICU, które kilka rzadkich znaków przypisują inaczej |
| Krótka nazwa ery w kalendarzach innych niż gregoriański oraz kilka zakresów dat w tych kalendarzach (`Intl.DateTimeFormat`) | data zapisana cyframi ma dłuższą nazwę, na przykład `12/24/8 Reiwa` zamiast `12/24/8 R`, a zakres może powtórzyć erę albo zapisać godzinę każdej daty tak jak w dacie pojedynczej; data i godzina są te same. W językach birmańskim, telugu, galicyjskim i kolońskim rok kalendarza buddyjskiego i kalendarza Minguo jest rokiem tego kalendarza, a Node.js zapisuje tam rok gregoriański. Pełna data w językach czakma, kaszmirskim i mongolskim ma inną formę nazwy miesiąca |
| Obiekty współdzielone: struktury współdzielone, `Atomics.Mutex` i `Atomics.Condition` (`--harmony-struct`, `--experimental-shared-…`) | silnik nie ma sterty wspólnej dla wątków; opcji nie ma na liście przyjmowanych opcji V8, więc kończą się błędem `bad option` i kodem wyjścia 9 |
| Funkcje V8 za składnią `%Nazwa(...)` przy `--allow-natives-syntax`, poza `%CollectGarbage`, `%IsSmi`, `%HasFastProperties`, `%HaveSameMap` i `%GetUndetectable`, które działają | `%DebugPrint`, `%DeoptimizeFunction`, `%NeverOptimizeFunction`, `%OptimizeFunctionOnNextCall`, `%PrepareFunctionForOptimization` i `%WaitForBackgroundOptimization` nic nie robią, ponieważ silnik nie ma kompilatora optymalizującego; każda inna nazwa, na przykład `%GetOptimizationStatus`, kończy się błędem `SyntaxError` `<nazwa> is not defined` |
| Liczniki szybkich wywołań V8 (JIT) | nie istnieją; silnik nie ma szybkich wywołań API do zliczania |
| Opcje strojenia V8 (`--jitless`, `--max-semi-space-size`, `--perf-*` i podobne) | przyjmowane bez skutku |
| Moduły natywne, które wywołują V8 lub interfejs C++ Node.js (`v8::`, `node::`) | silnik nie zawiera V8; ładowanie kończy się błędem `ERR_DLOPEN_FAILED`, który wymienia brakujący symbol |
| Kompilacja modułów natywnych (`node-gyp` wymaga kompilatora C/C++ i Pythona) | nie jest częścią Nurt (rozdział 3.7.5) |
| `corepack`, `yarn`, `pnpm` jako polecenia wbudowane | uruchamiane jako pakiety npm z `node_modules` albo przez `npx` |
| Wartości WebAssembly typów `anyref` i `eqref`, pamięci z adresami 64-bitowymi | silnik WebAssembly nie przekazuje ich do JavaScriptu (rozdział 2.3) |
| `memory.buffer` WebAssembly w trakcie wywołania: powiększenie pamięci przez moduł | JavaScript wywołany przez moduł widzi nową długość dopiero po powrocie z zewnętrznego wywołania |
| `process.memoryUsage().arrayBuffers` po przekazaniu bufora do wątku roboczego | każdy wątek liczy własne bufory; suma wątków różni się od wartości V8 |
| `JSON.stringify` wartości zagnieżdżonej na 10 000 poziomów | kończy się błędem `RangeError: Maximum call stack size exceeded`: silnik osiąga granicę stosu (`--stack-size`, domyślnie 984 KiB) wcześniej niż V8 |
| `atomic.wait` i `atomic.notify` modułu WebAssembly | moduł czeka w kolejce `wasmtime`, której `Atomics.notify` z JavaScriptu nie budzi |
| `WebAssembly.Module.customSections` modułu, który przyszedł z innego wątku | zwraca pustą listę: sekcje ma tylko wątek, który skompilował moduł z bajtów |
| Pełny TypeScript (`enum`, `namespace` z kodem wykonywalnym, `paths` z `tsconfig.json`) | nie należy do usuwania typów; zapewniają go `tsx` i `ts-node` z npm (rozdział 3.6.6) |

<a id="14-definitions"></a>

### 1.4 Definicje

| Termin | Definicja |
|---|---|
| silnik | implementacja ECMAScript: parser, kompilator bajtkodu lub JIT, środowisko wykonania, odśmiecanie pamięci, `Promise`, moduły ES |
| warstwa Node | moduły `node:*`, obiekty globalne (`process`, `Buffer`, `console`, `setTimeout`, `fetch`, `URL`, `TextEncoder` i inne) oraz ładowarka modułów, działające na silniku |
| binding | funkcja natywna (Rust) udostępniona kodowi JavaScript warstwy Node; odpowiednik `internalBinding('fs')` w Node.js |
| ładowarka CJS | implementacja `require()`, `module.exports` i opakowania `(exports, require, module, __filename, __dirname)` |
| ładowarka ESM | implementacja `import`, `export`, `import()`, `import.meta` i `await` na najwyższym poziomie |
| `exports` | pole `package.json`, które odwzorowuje podścieżki pakietu na pliki z warunkami `node`, `import`, `require` i `default` |
| Node-API | stabilny interfejs C dla modułów natywnych (`js_native_api.h`, `node_api.h`), wersje od 1 do 10; funkcje nazywają się `napi_*` i `node_api_*` |
| moduł natywny | biblioteka dynamiczna z rozszerzeniem `.node`, która rejestruje swoje eksporty przez Node-API |
| `uv_*` | podzbiór interfejsu libuv, z którego moduły natywne korzystają bezpośrednio (pętla zdarzeń, uchwyty, kolejka pracy, wątki, muteksy, czas) |
| test262 | oficjalny zestaw testów zgodności ECMAScript, repozytorium `tc39/test262`, licencja BSD-3-Clause |
| package-lock | plik `package-lock.json` z `lockfileVersion` 3 |
| tarball | archiwum `.tgz` pakietu pobierane z rejestru i weryfikowane polem `integrity` (SRI sha512) |
| rejestr | serwer HTTP zgodny z interfejsem `registry.npmjs.org` (metadane pakietów w JSON, tarballe) |
| skrypt cyklu życia | skrypt z `package.json` wykonywany przy instalacji: `preinstall`, `install`, `postinstall`, `prepare` |

<a id="2-engine"></a>

## 2. Silnik

<a id="21-decision"></a>

### 2.1 Decyzja

Silnikiem wydania 0.1.6 jest QuickJS-NG, używany przez crate `rquickjs` 0.15 (MIT; dołączony silnik to QuickJS-NG 0.18.0). Warstwa Node jest niezależna od silnika: każdy dostęp do silnika przechodzi przez cechę `JsEngine` crate'u `nurt-js`, dzięki czemu backend V8 (`deno_core` z `rusty_v8`, cecha Cargo `engine-v8`) lub backend Boa można dodać zmianą ograniczoną do jednego crate'u.

Uzasadnienie:

1. Rozmiar i dystrybucja: QuickJS zwiększa plik wykonywalny o kilka MB, V8 o dziesiątki MB (statyczna biblioteka `rusty_v8` dla Linux x86_64 ma po kompresji 40,9 MB) i jest pobierany z GitHub w czasie `cargo build`, co wychodzi poza zamknięty zbiór źródeł crates.io.
2. Czas startu: polecenia, które mają największe znaczenie, uruchamia się w dużej liczbie (`npm run`, `node -e`, narzędzia budowy); start w ułamku milisekundy znaczy więcej niż przepustowość długich obliczeń.
3. Licencje: `rquickjs` (MIT) i QuickJS-NG (MIT) znajdują się na liście `deny.toml`.
4. Osadzanie: interfejs `rquickjs` jest bezpiecznym interfejsem Rust, z limitami pamięci i stosu (`set_memory_limit`, `set_max_stack_size`), przerywaniem (`set_interrupt_handler`) oraz modułami ES przez `Loader` i `Resolver`.
5. Wariant zapasowy: Boa (`boa_engine` 0.22, `Unlicense OR MIT`) ma najszersze wsparcie ES wśród silników napisanych w Rust (`Intl`, `Temporal`) i jest wariantem zapasowym, jeżeli pomiar z rozdziału 2.2 wykaże krytyczny brak w QuickJS-NG. Jego `rust-version` na gałęzi `main` (1.100) jest wyższy niż w workspace (1.98).
6. JavaScriptCore jest wykluczony: brak utrzymywanej biblioteki dla Linux i Windows, a WebKit zawiera komponenty LGPL.

<a id="22-measurement-and-gates"></a>

### 2.2 Pomiar i bramki

Pomiar trzech silników kandydujących (QuickJS-NG, Boa, `deno_core` z V8) oraz przebieg test262 dla każdego z nich wykonuje program `nurt-bench suite` z zestawami `js-startup`, `js-compute` i `npm-install`; definicje znajdują się w `bench/suites/`. Zmierzone wartości zapisuje się w `tests/js/test262-baseline.toml` (test262) i w `tests/node/status.toml` (testy Node).

| Bramka | Warunek | Skutek niespełnienia |
|---|---|---|
| Q-W16-1 | mediana czasu `tsc --version` i `npm run build` projektu wzorcowego w `nurt` wynosi najwyżej 10-krotność mediany w Node.js 26.14.0 na tej samej maszynie | wydanie 0.1.6 zachowuje QuickJS-NG; backend V8 staje się pozycją pracy wydania 0.1.7 |
| C17 | mediana czasu `node -e 1` w 50 uruchomieniach wynosi najwyżej 15 ms | ścieżka startu jest optymalizowana przed wydaniem |

<a id="23-consequences-of-the-choice"></a>

### 2.3 Konsekwencje wyboru

| Właściwość QuickJS-NG | Skutek | Łagodzenie |
|---|---|---|
| brak JIT | programy intensywne obliczeniowo (kompilator TypeScript `tsc`, `webpack`, `eslint`, `prettier`, `vite` z dużym grafem) działają kilka razy wolniej niż w Node.js | bramka Q-W16-1; backend V8 (cecha Cargo `engine-v8`) |
| brak `Intl` | `toLocaleString`, `Intl.DateTimeFormat`, `Intl.NumberFormat` i `localeCompare` z ustawieniami regionalnymi mają zachowanie podstawowe | pozycja pracy W16.7b dodaje podzbiór `Intl` z danymi ICU4X (`icu_*`, Unicode-3.0): `NumberFormat`, `DateTimeFormat`, `Collator`, `PluralRules` dla ustawień `en` i `pl`, z możliwością rozszerzenia |
| brak `Temporal` | rzadko używany przez pakiety npm | poza zakresem |
| kompilacje wiązania dla MSVC i aarch64 są u producenta „eksperymentalne” | ryzyko w systemie Windows | ciągła integracja na `windows-latest` (x86_64) i `windows-11-arm` (aarch64); test262 uruchamiany także w systemie Windows |
| błędy bezpieczeństwa QuickJS | ryzyko przy wykonywaniu obcego kodu | zależność jest aktualizowana w ciągu 48 godzin od ogłoszenia; Nurt wykonuje obcy kod wyłącznie z uprawnieniami użytkownika |

<a id="24-conformance-of-the-candidates"></a>

### 2.4 Zgodność kandydatów

| Silnik | Dowód publiczny | Ocena |
|---|---|---|
| V8 | codzienny przebieg `test262.fyi` | najwyższa zgodność; nowe funkcje pojawiają się najwcześniej |
| QuickJS-NG | repozytorium uruchamia test262 (`test262.conf`, `run-test262`); README `rquickjs` podaje „almost complete ES2020” | wysoka dla ES2020–ES2023; brak `Temporal`, `Intl`, dekoratorów, `ShadowRealm`; dokładne liczby zapisuje pomiar |
| Boa | `boajs.dev/conformance`; plik danych `latest.json` repozytorium `boa-dev/data` podaje 53 578 testów, z czego 51 457 zaliczonych (96,0 procent testów uruchamianych przez Boa) | wysoka, z `Intl` i `Temporal`; liczba nie jest wprost porównywalna z innymi silnikami, ponieważ zbiór pominięć jest inny |

<a id="25-architecture-of-the-node-layer"></a>

### 2.5 Architektura warstwy Node

Warstwa Node składa się z dwóch części, aby wymiana silnika wymagała zmiany w jednym crate:

| Część | Język | Zawartość |
|---|---|---|
| biblioteka JavaScript warstwy Node | JavaScript, osadzona jako bajtkod | moduły `events`, `stream`, `buffer`, `util`, `path`, `url`, `querystring`, `string_decoder`, `assert`, `readline`, `timers`, `console`, `module`, `fs` (opakowania), `http`, `https`, `child_process`, ładowarki CJS i ESM, `process`; źródłem jest katalog `lib/` repozytorium `nodejs/node` w wersji v26.14.0 (licencja MIT), który działa na obiektach `primordials` i `internalBinding` |
| bindingi natywne | Rust | `fs`, `os`, `process_methods`, `spawn_sync`, `process_wrap`, `pipe_wrap`, `tcp_wrap`, `stream_wrap`, `tty_wrap`, `cares_wrap` (`dns`), `crypto`, `zlib`, `http_parser`, `buffer`, `string_decoder`, `url` (parser WHATWG), `encoding_binding`, `timers`, `util`, `errors`, `symbols`, `worker`, `messaging`, `uv` (kody błędów), `config`, `constants` |

Biblioteka `lib/` Node.js jest użyta zamiast nowych modułów, ponieważ kody błędów (`ERR_*`), komunikaty, zachowanie strumieni (`highWaterMark`, kolejność zdarzeń), `util.inspect` i `assert` są wynikiem wieloletnich poprawek, a testy `nodejs/node` zakładają dokładnie to zachowanie. Katalog jest włączony z wpisem w `NOTICE` (licencja MIT Node.js) i wpisem w `tools/ci/hygiene-allow.txt`, ponieważ pliki zachowują oryginalne brzmienie i nie mają nagłówka producenta. Włączony jest wyłącznie `lib/`; `deps/` i `test/fixtures` Node.js mają własne licencje i nie są włączane.

| Crate | Rola | Zależności zewnętrzne (licencja) |
|---|---|---|
| `nurt-js` | adapter silnika: cecha `JsEngine` (kontekst, wartości, funkcje natywne, moduły, mikrozadania, limity, przerywanie); implementacja `quickjs` (cecha `engine-quickjs`, domyślna) | `rquickjs` 0.15 (MIT) z cechami `loader` i `futures` |
| `nurt-node-lib` | pliki JavaScript warstwy Node (`lib/` w wersji v26.14.0, `primordials`), kompilowane do bajtkodu przez `build.rs` za pośrednictwem `nurt-js`; plik `NODE_VERSION` | brak |
| `nurt-node-bindings` | bindingi natywne z powyższej tabeli i pętla zdarzeń | `mio`, `brotli`, `flate2`, `zstd`, `sha2`, `sha1`, `md-5`, `blake3`, `hmac`, `aes`, `cbc`, `ctr`, `aes-gcm`, `chacha20poly1305`, `rsa`, `p256`, `p384`, `ed25519-dalek`, `pbkdf2`, `scrypt`, `hkdf`, `sha3`, `ripemd`, `rustls`, `libloading` (ładuje składnik OpenSSL, który nie jest zależnością Cargo), `hickory-resolver`, `url`, `idna`, `notify`, `nurt-fs`, `nurt-proc`, `nurt-sys` |
| `nurt-node-resolve` | rozwiązywanie CJS i ESM, `package.json`, `exports` i `imports`, pamięć podręczna wyników | parser zakresów wersji npm (własny albo `node-semver`, MIT) |
| `nurt-nodehost` | fasada: opcje z rozdziału 3.2, REPL, ładowarki, pętla zdarzeń, wykonanie pliku, `-e`, `-p`, usuwanie typów TypeScript | `nurt-js`, `nurt-node-lib`, `nurt-node-bindings`, `nurt-node-resolve`, `nurt-napi`, `nurt-interp-host`, crate'y parsera `oxc` (MIT) |
| `nurt-napi` | warstwa Node-API dla modułów natywnych (rozdział 3.7) | `libloading` albo bezpośrednie `dlopen` i `LoadLibraryExW` |
| `nurt-npm` | menedżer pakietów (rozdział 4) | `ureq`, `tar`, `flate2`, `sha2`, `base64`, `serde_json`, `rayon`, `tokio`, `zip`; parser zakresów wersji npm |
| `nurt-js-test262` | uruchamiacz test262 w Rust (czyta metadane YAML, buduje kontekst z `assert.js`, `sta.js`, `propertyHelper.js`, `doneprintHandle.js`, udostępnia obiekt `$262`) | `saphyr` |

Crate `nurt-node` (dodatek Node-API dla hostów, które ładują Nurt do Node.js) już istnieje; fasada z tej specyfikacji nazywa się dlatego `nurt-nodehost`.

<a id="3-behavior"></a>

## 3. Zachowanie

<a id="31-target-version-and-identification"></a>

### 3.1 Wersja docelowa i identyfikacja

| Element | Wartość |
|---|---|
| Linia Node.js | 26 „Lithium”, długoterminowe wsparcie od 2026-10-28, tryb konserwacji od 2027-10-20, koniec życia 2029-04-30 (źródło: `https://github.com/nodejs/Release`, plik `schedule.json`) |
| wydanie przypięte | v26.14.0, opublikowane 2026-11-30 (źródło: `https://nodejs.org/dist/index.json`, wpis z `"lts": "Lithium"`) |
| `node --version`, `process.version` | `v26.14.0` |
| `process.versions` | `node` = `26.14.0`; `nurt` = wersja Nurt; `quickjs` = wersja silnika (0.18.0 w wydaniu 0.1.6); `modules` = `147`; `napi` = `10`; `uv` = `1.52.1`; `zlib`, `unicode` i pozostałe klucze Node.js 26.14.0 są obecne z wartościami używanej implementacji |
| `process.release.name` | `node` |
| `process.execPath` | ścieżka pliku wykonywalnego `nurt` albo dowiązania `node`, przez które uruchomiono program; `process.execPath` z argumentami `-e` i plikiem działa |
| `process.argv0` | `node` |
| `process.platform`, `process.arch` | `linux`, `darwin`, `win32`; `x64`, `arm64` |
| `npm --version` | `11.21.3`, wydanie npm zawarte w Node.js 26.14.0 |

Przypięte wydanie jest aktualizowane w wydaniu następującym po rozpoczęciu nowej linii LTS; `NODE_VERSION` jest jedynym miejscem, które je przechowuje.

<a id="32-command-line-options"></a>

### 3.2 Opcje wiersza poleceń

| Opcja | Typ | Wartość domyślna | Skutek |
|---|---|---|---|
| `plik [argumenty]` | ścieżka | brak | wykonuje plik: `.mjs` jako ESM, `.cjs` jako CJS, `.js` według `type` najbliższego `package.json`, `.ts`, `.mts` i `.cts` po usunięciu typów (rozdział 3.6), `.json`, `.node` przez Node-API (rozdział 3.7) |
| `-e`, `--eval kod` | tekst | brak | wykonuje kod jako CJS; wyrażenie `import()` jest dozwolone; adnotacje typów są usuwane, chyba że podano `--no-strip-types` |
| `-p`, `--print kod` | tekst | brak | wykonuje kod i wypisuje wynik |
| `-c`, `--check` | flaga | wyłączona | sprawdza składnię JavaScript i kończy; składnia TypeScript nie jest akceptowana w `--check` |
| `-r`, `--require moduł` | ścieżka | brak | ładuje moduł przed plikiem; opcję można powtarzać |
| `--import moduł` | ścieżka | brak | ładuje moduł ES przed plikiem |
| `--input-type=module\|commonjs\|module-typescript\|commonjs-typescript` | wartość | brak (składnia modułu jest wykrywana) | typ kodu z `-e` i ze standardowego wejścia; wartości `-typescript` są niedostępne z `--no-strip-types` |
| `-` | flaga | | czyta kod ze standardowego wejścia |
| `--` | flaga | | koniec opcji |
| `--experimental-strip-types` | flaga | włączona | przyjmowana bez skutku: usuwanie typów jest domyślnie włączone |
| `--no-experimental-strip-types`, `--no-strip-types` | flaga | wyłączona | wyłącza usuwanie typów: pliki `.ts`, `.mts` i `.cts` kończą się błędem `ERR_UNKNOWN_FILE_EXTENSION` |
| `--experimental-strip-private-modules` | flaga | wyłączona | dopuszcza usuwanie typów w `node_modules` dla pakietów, których `package.json` zawiera `"private": true` |
| `--experimental-transform-types` | flaga | | odrzucana jako `bad option: --experimental-transform-types` z kodem wyjścia 9, jak w Node.js 26, który usunął tę flagę |
| `--stack-size=n` | KiB | 984 | limit stosu silnika |
| `--max-old-space-size=n` | MiB | 2048 | limit sterty silnika, odwzorowany na limit pamięci QuickJS |
| `--no-warnings`, `--trace-warnings`, `--unhandled-rejections=tryb`, `--enable-source-maps`, `--experimental-*`, `--no-deprecation`, `--trace-deprecation`, `--throw-deprecation`, `--title`, `--env-file=plik`, `--watch` (podzbiór), `--conditions=nazwa`, `-C nazwa` | | | przyjmowane; `--env-file` i `--conditions` odnoszą skutek; pozostałe zachowują się jak w Node.js tam, gdzie warstwa je wspiera; opcja nieznana kończy się komunikatem `bad option: --nazwa` i kodem wyjścia 9 |
| `--build-snapshot wejście.js`, `--build-snapshot-config plik`, `--snapshot-blob plik` | | `snapshot.blob` | tworzą migawkę startową i uruchamiają z niej program. Migawka zawiera tekst skryptu budującego, środowisko budowy, ziarno wartości losowych budowy (`node:crypto` i `Math.random`), do 4096 odczytów zegara oraz dostawców OpenSSL (dawnego, FIPS), którzy obowiązywali, a nie stertę silnika: proces uruchomiony z migawki wykonuje skrypt ponownie bez jego wyjścia, z wartościami losowymi, odczytami zegara i dostawcami z budowy, dopóki trwa faza budowania, wywołuje funkcje zarejestrowane w `v8.startupSnapshot`, a potem funkcję główną migawki albo program z wiersza poleceń. Skutki skryptu poza procesem powtarzają się przy każdym uruchomieniu. Migawka nieprzydatna kończy proces kodem wyjścia 14 |
| `NODE_OPTIONS`, `NODE_PATH`, `NODE_ENV` (wyłącznie dla programu), `NODE_EXTRA_CA_CERTS`, `NODE_NO_WARNINGS`, `NODE_DEBUG`, `NODE_TLS_REJECT_UNAUTHORIZED` | zmienne środowiska | | obsługiwane jak w Node.js |
| `-v`, `--version` | flaga | | wypisuje `v26.14.0` |
| `-h`, `--help` | flaga | | wypisuje tekst pomocy |

Kody wyjścia: 0 sukces; 1 nieprzechwycony wyjątek; 2 błąd użycia (nieznana opcja po `--`); 7 błąd w obsłudze wyjątku; 9 nieprawidłowy argument, także port `--inspect*` inny niż 0 albo 1024–65535; `128+n` sygnał; wartość `process.exitCode` albo argument `process.exit(n)`.

<a id="33-programming-interface-and-status"></a>

### 3.3 Interfejs programistyczny i status

Status: P oznacza pełny, Z podzbiór, W następne wydanie, N poza zakresem. Kolumna „Źródło” wskazuje pochodzenie implementacji.

| Moduł lub obiekt | Status | Źródło | Uwagi |
|---|---|---|---|
| `process` | P | lib + binding `process_methods` | `argv`, `argv0`, `env` (obiekt pośredniczący, który zapisuje do środowiska), `cwd`, `chdir`, `exit`, `exitCode`, `pid`, `ppid`, `platform`, `arch`, `version(s)`, `hrtime(.bigint)`, `uptime`, `memoryUsage`, `cpuUsage`, `resourceUsage`, `nextTick`, `on('exit'/'uncaughtException'/'unhandledRejection'/'SIGINT'/'SIGTERM'/'warning')`, `emitWarning`, `stdin`/`stdout`/`stderr` (strumienie; `isTTY`, `columns`, `rows`, `setRawMode`), `umask`, `getuid` i pokrewne (Unix), `kill`, `abort`, `binding` (zablokowane), `dlopen`, `report` (Z: raport zbudowany w JavaScript z pustym `javascriptHeap`), `permission` (model uprawnień z `--permission`), `getBuiltinModule`, `loadEnvFile` |
| `fs` (synchroniczny, z wywołaniem zwrotnym, `fs/promises`) | P | lib + binding `fs` | `readFile`, `writeFile`, `appendFile`, `readdir` (`withFileTypes`, `recursive`), `stat`, `lstat`, `fstat`, `statfs`, `access`, `exists`, `mkdir` (`recursive`), `mkdtemp`, `rm`, `rmdir`, `unlink`, `rename`, `copyFile`, `cp`, `symlink`, `readlink`, `realpath`, `chmod`, `chown`, `utimes`, `truncate`, `open`, `close`, `read`, `write`, `readv`, `writev`, `createReadStream`, `createWriteStream`, `watch`, `watchFile` (obserwacja przez `notify`), `opendir`, `FileHandle`, `fs.constants`, `glob`; operacje zmieniające pliki przechodzą przez `nurt-fs`; w systemach Linux i macOS program jest jednym wpisem dziennika, który cofa `nurt undo` (zmienna `NURT_NODE_UNDO` o wartości `off` wyłącza zapis) |
| `path` (`posix`, `win32`) | P | lib | czysty JavaScript |
| `os` | P | binding `os` | `platform`, `arch`, `type`, `release`, `version`, `hostname`, `homedir`, `tmpdir`, `cpus`, `totalmem`, `freemem`, `uptime`, `loadavg`, `networkInterfaces`, `userInfo`, `EOL`, `constants`, `availableParallelism`, `machine`, `endianness`, `devNull` |
| `child_process` | P | binding `spawn_sync`, `process_wrap`, `pipe_wrap` | `spawn`, `spawnSync`, `exec`, `execSync`, `execFile`, `execFileSync`, `fork` (uruchamia `nurt node` z kanałem IPC), opcja `stdio` (`pipe`, `inherit`, `ignore`, deskryptory, `ipc`), `shell: true` (uruchamia powłokę systemową: interpreter zgodności `sh` Nurt w systemach Unix, interpreter zgodności `cmd` w systemie Windows, bez zewnętrznych powłok), `env`, `cwd`, `timeout`, `killSignal`, `windowsVerbatimArguments`, `windowsHide`, `detached`, `signal`; `node` w `spawn('node')` jest rozwiązywane do `nurt` z personality `node` |
| `http`, `https` | P (klient i serwer HTTP/1.1) | lib + binding `http_parser` (własny parser z błędami i flagami zgodności Node.js), `tcp_wrap`, `tls_wrap` (składnik OpenSSL 3.5, a gdy go nie ma, `rustls`) | `createServer`, `request`, `get`, `Agent` (keep-alive), `IncomingMessage`, `ServerResponse`, `STATUS_CODES`, `METHODS`, nagłówki, `chunked`, `Upgrade` (WebSocket dla `ws`), `http.setMaxIdleHTTPParsers`; HTTPS na OpenSSL albo na `rustls`, z magazynem certyfikatów systemu |
| `http2`, `dgram`, `cluster`, `inspector`, `repl` (zaawansowany), `trace_events`, `wasi`, `v8`, `sqlite` | W lub N | | `cluster`, `dgram`, `http2`, `v8` i `wasi` ładują się (`wasi` z ostrzeżeniem `ExperimentalWarning` Node.js); `sqlite` ma bazy, instrukcje, sesje, kopie zapasowe i funkcje użytkownika; `repl` ma sesję interaktywną z podglądem, uzupełnianiem oraz `.load`, `.save`, `.editor`; `trace_events` zapisuje plik śledzenia i obsługuje `createTracing`; `inspector` ma `Session`, `open`, `url` oraz serwer `--inspect` z domenami `Runtime`, `Debugger`, `Profiler`, `HeapProfiler`, `NodeTracing`, `NodeWorker`, `Target`, `Network` i `DOMStorage` |
| `net` | P | binding `tcp_wrap`, `pipe_wrap`, `stream_wrap` | `createServer`, `connect`, `Socket`, `Server`, `isIP`, gniazda domeny Unix i potoki nazwane Windows, `BlockList`, `SocketAddress` |
| `tls` | Z | binding `tls_wrap` (składnik OpenSSL 3.5, a gdy go nie ma, `rustls`) | `connect`, `createServer`, SNI, ALPN, certyfikaty PEM i PKCS#12, sesje i bilety, OCSP, dziennik kluczy, PSK, renegocjacja, `createSecureContext`: ze składnikiem TLS 1.0–1.3 i każda metoda `SecureContext`; bez niego TLS 1.2 i 1.3 oraz `createSecureContext` częściowo |
| `dns` | Z | binding `cares_wrap` (`hickory-resolver`) | `lookup`, `resolve*`, `promises`, `Resolver` |
| `events` | P | lib | `EventEmitter`, `once`, `on`, `EventTarget`, `AbortSignal`, `captureRejections` |
| `stream` (`stream/promises`, `stream/web`) | P | lib + `internalBinding('stream_wrap')` | `Readable`, `Writable`, `Duplex`, `Transform`, `PassThrough`, `pipeline`, `finished`, `compose`, `Readable.from`, `ReadableStream`, `WritableStream`, `TransformStream` |
| `buffer` | P | lib + binding `buffer` | `Buffer`, `Blob`, `File`, `atob`, `btoa`, kodowania `utf8 utf16le latin1 ascii base64 base64url hex binary ucs2`, `transcode` (podzbiór), `kMaxLength` |
| `url` (`URL`, `URLSearchParams`, `url.parse`, `fileURLToPath`, `pathToFileURL`, `domainToASCII`) | P | binding `url` (parser WHATWG: crate'y `url` i `idna`) | |
| `util` | P | lib | `inspect` (wszystkie opcje), `format`, `promisify`, `callbackify`, `deprecate`, `inherits`, `types`, `parseArgs`, `styleText`, `TextEncoder`, `TextDecoder`, `isDeepStrictEqual`, `debuglog` |
| `crypto` | Z | binding `crypto` (RustCrypto, `aws-lc-rs`) | `createHash` (md5, sha1, sha2, sha3, blake2, ripemd160), `createHmac`, `randomBytes`, `randomUUID`, `randomInt`, `getRandomValues`, `pbkdf2`, `scrypt`, `hkdf`, `createCipheriv` i `createDecipheriv` (aes-128/192/256-cbc, -ctr, -gcm, chacha20-poly1305), `createSign` i `createVerify` (RSA, ECDSA, Ed25519), `generateKeyPairSync` (RSA, EC, Ed25519), `createPublicKey`, `createPrivateKey`, `KeyObject`, `timingSafeEqual`, `webcrypto` i `subtle` (digest, sign, verify, encrypt, decrypt, generateKey, importKey, exportKey, deriveBits), `X509Certificate` (Z); `createDiffieHellman` i `createECDH` (działają w 0.1.8) |
| `zlib` | P | binding `zlib` (`flate2`, `brotli`, `zstd`) | `gzip`, `gunzip`, `deflate`, `inflate`, `deflateRaw`, `inflateRaw`, `unzip`, `brotliCompress`, `brotliDecompress`, `zstdCompress`, strumienie, `crc32` |
| `timers`, `timers/promises` | P | lib + binding `timers` | `setTimeout`, `setInterval`, `setImmediate`, `clearX`, `unref`, `ref`, `hasRef`, `refresh`, `scheduler.wait`, `scheduler.yield`; pętla zdarzeń jest zbudowana na `mio` |
| `worker_threads` | Z | binding `worker`, `messaging` | `Worker` (osobny kontekst silnika w osobnym wątku, `workerData`, `postMessage`, `MessageChannel`, `MessagePort`, `SharedArrayBuffer` i `Atomics` w zakresie wspieranym przez silnik, `isMainThread`, `parentPort`, `threadId`, `receiveMessageOnPort`, `markAsUntransferable`); jeden `Runtime` QuickJS na wątek |
| `readline` (`readline/promises`) | P | lib | `createInterface`, `question`, `emitKeypressEvents`, `clearLine` |
| `string_decoder`, `querystring`, `punycode`, `constants`, `sys`, `assert` (`strict`), `async_hooks`, `diagnostics_channel`, `perf_hooks`, `console`, `module`, `tty`, `test`, `vm` | `console`, `string_decoder`, `querystring`, `punycode`, `assert`, `perf_hooks`, `diagnostics_channel`, `module`, `tty`: P; `async_hooks`: Z (`AsyncLocalStorage`, `AsyncResource` bez pełnego `executionAsyncId`); `vm`: Z (`runInThisContext`, `runInNewContext`, `Script`, `compileFunction`; bez pełnej izolacji); `test`: Z | lib | `module` udostępnia `createRequire`, `builtinModules`, `register` dla zaczepów ESM; `AsyncLocalStorage` opiera się na kontekście obietnic silnika (zaczep obietnic QuickJS-NG; wariant zapasowy: propagacja przez opakowanie `Promise.prototype.then` i `queueMicrotask`) |
| globalne obiekty webowe | P | lib + bindingi | `fetch`, `Request`, `Response`, `Headers`, `FormData`, `AbortController`, `AbortSignal`, `URL`, `URLSearchParams`, `TextEncoder`, `TextDecoder`, `Blob`, `File`, `structuredClone`, `queueMicrotask`, `performance`, `EventTarget`, `Event`, `MessageChannel`, `BroadcastChannel`, `crypto`, `navigator`, `WebAssembly` (Z), `ReadableStream`, `CompressionStream`, `WebSocket` (klient), `setTimeout` i pokrewne; `fetch` używa jednego klienta: `ureq` z `rustls` albo klienta zbudowanego na bindingu `http_parser` (wybór w pozycji pracy W16.12) |

<a id="34-es-modules-commonjs-and-packagejson"></a>

### 3.4 Moduły ES, CommonJS i `package.json`

| Element | Zachowanie |
|---|---|
| typ pliku | `.mjs` to ESM; `.cjs` to CJS; `.js` zależy od pola `type` najbliższego `package.json` (`module` albo `commonjs`; brak pola oznacza `commonjs`, z wykrywaniem składni modułu jak w Node.js 26, chyba że podano `--no-experimental-detect-module`); `.json` ładuje się przez `require` i `import ... with { type: 'json' }`; `.ts`, `.mts` i `.cts` według rozdziału 3.6; `.node` przez Node-API (rozdział 3.7); `.wasm` kończy się błędem bez flagi |
| rozwiązywanie CJS | algorytm `require.resolve`: moduły wbudowane (z prefiksem `node:` i bez), ścieżki względne, `node_modules` w górę drzewa, `NODE_PATH`, `~/.node_modules`, `~/.node_libraries`, `index.js`, rozszerzenia `.js .json .node`, pole `main`, `exports` z warunkami `require`, `node`, `default` i warunkami dodanymi przez `--conditions` |
| rozwiązywanie ESM | algorytm `ESM_RESOLVE`: pełne nazwy plików (bez dopełniania rozszerzeń), `exports` i `imports` (`#nazwa`), warunki `import`, `node`, `default`, wzorce `./*`, `exports` blokujące dostęp do plików niewymienionych (`ERR_PACKAGE_PATH_NOT_EXPORTED`), odwołanie pakietu do samego siebie po nazwie, `import.meta.url`, `import.meta.dirname`, `import.meta.filename`, `import.meta.resolve` |
| współdziałanie | `import` modułu CJS (nazwane eksporty przez analizę leksykalną `cjs-module-lexer`, wersję JavaScript `nodejs/cjs-module-lexer`, MIT); `require()` modułu ES bez `await` na najwyższym poziomie (domyślnie w Node.js 26; `--no-require-module` wyłącza); `import()` w CJS |
| `package.json` | pola `name`, `version`, `type`, `main`, `exports`, `imports`, `bin`, `scripts`, `dependencies`, `devDependencies`, `peerDependencies`, `optionalDependencies`, `workspaces`, `engines` (informacyjnie), `os` i `cpu` (instalacja), `files`, `publishConfig`; błąd składni JSON kończy się kodem `ERR_INVALID_PACKAGE_CONFIG` |
| pamięć podręczna kompilacji | bajtkod modułów jest zapisywany w katalogu `NODE_COMPILE_CACHE`, gdy zmienna jest ustawiona, w podkatalogu nazwanym od skrótu zawartości pliku i wersji silnika; domyślnie wyłączona |
| mapy źródeł | `--enable-source-maps` czyta `//# sourceMappingURL` z map w pliku lub w adresach `data:`; stos błędu zawiera oryginalne `plik:wiersz:kolumna` |

<a id="35-event-loop-and-termination"></a>

### 3.5 Pętla zdarzeń i zakończenie

1. Jeden wątek główny z pętlą zdarzeń: kolejki `nextTick`, mikrozadania silnika, timery, wejście i wyjście (`mio`: epoll, kqueue, IOCP), `setImmediate`, `close`.
2. Proces kończy się, gdy nie ma aktywnych uchwytów ani oczekujących operacji; zdarzenia `beforeExit` i `exit` są wywoływane w kolejności Node.js.
3. Nieobsłużone odrzucenie obietnicy (`unhandledRejection`) używa trybu `throw`: proces kończy się kodem 1 i komunikatem na standardowym wyjściu błędów.
4. Sygnały: `SIGINT`, `SIGTERM` i `SIGHUP` są obsługiwane przez `process.on`; bez obsługi działa akcja domyślna; w systemie Windows `SIGINT` i `SIGBREAK`.
5. Standardowe wejście i wyjście działają jako strumienie; zapis jest synchroniczny dla plików i potoków, asynchroniczny dla gniazd; kodowanie to UTF-8.

<a id="36-typescript"></a>

### 3.6 TypeScript

`nurt` uruchamia pliki TypeScript przez usuwanie typów, z zachowaniem Node.js 26 (źródło: strona „Modules: TypeScript” dokumentacji v26.14.0).

<a id="361-default-behavior"></a>

#### 3.6.1 Zachowanie domyślne

Usuwanie typów jest domyślnie włączone i stabilne. W dokumentacji Node.js historia wygląda tak: włączone domyślnie od v23.6.0 i v22.18.0, bez ostrzeżenia o funkcji eksperymentalnej od v24.3.0 i v22.18.0, stabilne od v25.2.0 i v24.12.0. `nurt` nie wypisuje żadnego ostrzeżenia. Flaga `--no-strip-types` (alias `--no-experimental-strip-types`) wyłącza tę funkcję; flaga `--experimental-strip-types` jest przyjmowana bez skutku, ponieważ skrypty napisane dla wcześniejszych linii ją przekazują. Flaga `--experimental-transform-types` została usunięta w Node.js 26.0.0 i jest odrzucana (rozdział 3.2).

<a id="362-files-and-module-system"></a>

#### 3.6.2 Pliki i system modułów

| Rozszerzenie | System modułów |
|---|---|
| `.ts` | ustalany jak dla `.js`: według pola `type` najbliższego `package.json` (bez niego CommonJS, z wykrywaniem składni modułu) |
| `.mts` | zawsze moduł ES, jak `.mjs` |
| `.cts` | zawsze CommonJS, jak `.cjs` |
| `.tsx` | nieobsługiwane |

Rozszerzenie pliku jest obowiązkowe w `import` i `import()` oraz, ze względu na zgodność wsteczną, w `require()`: `import './plik.ts'`, `require('./plik.ts')`. `nurt` zastępuje składnię typów białymi znakami, więc numery wierszy i kolumn w śladach stosu pozostają poprawne, a mapy źródeł nie są generowane. Plik `tsconfig.json` jest ignorowany; opcje takie jak `paths` nie mają skutku (obsługiwaną alternatywą są importy podścieżek z prefiksem `#`).

<a id="363-supported-syntax"></a>

#### 3.6.3 Obsługiwana składnia

Obsługiwana jest wyłącznie składnia, którą można usunąć: adnotacje typów, `interface`, `type`, `import type`, `export type`, modyfikatory `type` w listach importu, typy ogólne, wyrażenia `as` i `satisfies`, asercje braku wartości pustej, `declare`, modyfikatory dostępu i `abstract` bez skutku w czasie wykonania oraz `namespace` zawierający wyłącznie typy. Poniższe konstrukcje wymagają generowania kodu i kończą się błędem `ERR_UNSUPPORTED_TYPESCRIPT_SYNTAX`: deklaracje `enum`, `namespace` z kodem wykonywalnym, właściwości parametrów konstruktora oraz aliasy importu (`import a = b.c`). Dekoratory kończą się błędem parsowania, ponieważ nie należą do JavaScript. Ze względu na usuwanie typów słowo kluczowe `type` jest wymagane przy imporcie typów: `import type { T } from './m.ts'` i `import { f, type T } from './m.ts'`; import typu bez `type` jest importem wartości i kończy się błędem w czasie wykonania.

<a id="364-non-file-input"></a>

#### 3.6.4 Dane wejściowe inne niż pliki

Usuwanie typów dotyczy `--eval` i standardowego wejścia. System modułów określa `--input-type` (`module-typescript`, `commonjs-typescript`) albo wykrywanie. Składnia TypeScript nie jest obsługiwana w REPL i w `--check`.

<a id="365-packages"></a>

#### 3.6.5 Pakiety

Aby zniechęcić do publikowania pakietów napisanych w TypeScript, plik TypeScript w ścieżce `node_modules` jest odrzucany z błędem `ERR_UNSUPPORTED_NODE_MODULES_TYPE_STRIPPING`. Flaga `--experimental-strip-private-modules` zezwala na to dla pakietów, których `package.json` zawiera `"private": true` (na przykład pakiety obszarów roboczych).

<a id="366-implementation-and-full-typescript"></a>

#### 3.6.6 Implementacja i pełny TypeScript

Node.js usuwa typy parserem skompilowanym do WebAssembly i kończy się błędem `ERR_WEBASSEMBLY_NOT_SUPPORTED`, gdy WebAssembly jest niedostępne. `nurt` usuwa typy parserem napisanym w Rust (crate'y projektu `oxc`, licencja MIT), który nie zależy od silnika. Ładowarka wywołuje go dla każdego pliku TypeScript i zapamiętuje wynik według skrótu zawartości.

Programy, które potrzebują całego TypeScript (`enum`, `tsconfig.json`, `paths`), używają pakietu z npm: `npx tsx plik.ts` albo `node --import=tsx plik.ts`. `tsx` korzysta z `esbuild`, którego natywny plik wykonywalny działa jako proces potomny i nie wymaga wsparcia Node-API (rozdział 3.7.6).

<a id="37-native-add-ons"></a>

### 3.7 Moduły natywne

<a id="371-scope"></a>

#### 3.7.1 Zakres

`process.dlopen` i `require` pliku `.node` ładują moduły natywne, które używają Node-API. Warstwą jest crate `nurt-napi`. `nurt` eksportuje symbole `napi_*` i `node_api_*` stabilnej powierzchni Node-API do wersji 10 (nagłówki `js_native_api.h` i `node_api.h` w wersji v26.14.0; powierzchnia eksperymentalna wybierana przez `NAPI_EXPERIMENTAL` nie jest eksportowana) oraz podzbiór `uv_*` używany przez moduły zestawu odbiorczego. Domyślna wersja modułu to 8; moduł może zażądać wyższej, do 10, makrem `NAPI_VERSION`.

<a id="372-acceptance-set"></a>

#### 3.7.2 Zestaw odbiorczy

Warstwa jest przyjęta, gdy ładują się następujące pakiety i przechodzą scenariusz z rozdziału 5.3: `node-addon-api` (nakładka C++ na Node-API, tylko nagłówki, używana przez moduły), `sharp`, `better-sqlite3`, `bcrypt` i `@parcel/watcher`, oraz gdy działa `esbuild` (jego część natywna jest plikiem wykonywalnym, który interfejs JavaScript uruchamia jako proces potomny). W dniu 2026-12-03 opublikowane wersje `sharp` 0.35.6, `better-sqlite3` 13.2.0, `bcrypt` 6.0.0 i `@parcel/watcher` 2.6.0 deklarują zależność `node-addon-api`, która jest warunkiem ich załadowania. Zbiór funkcji `uv_*` jest sumą niezdefiniowanych symboli `uv_*` opublikowanych plików binarnych tych pakietów dla platform wydania; pomiar wylicza je poleceniami `nm -D --undefined-only` (Linux, macOS) i `dumpbin /imports` (Windows) i zapisuje wynik w `tests/node/status.toml`.

<a id="373-export-of-symbols"></a>

#### 3.7.3 Eksport symboli

| System | Mechanizm |
|---|---|
| Linux, macOS | symbole są eksportowane dynamicznie z pliku wykonywalnego: kompilacja przekazuje konsolidatorowi opcję eksportu dynamicznego (`--export-dynamic` dla konsolidatorów GNU i LLVM w systemie Linux, `-export_dynamic` w systemie macOS) wraz z listą eksportowanych nazw, tak aby `dlopen` modułu rozwiązywał `napi_*` i `uv_*` z głównego pliku wykonywalnego; moduły są otwierane z `RTLD_NOW \| RTLD_LOCAL` |
| Windows | symbole są eksportowane z `nurt.exe` przez tabelę eksportu generowaną przez `build.rs` (plik `.def` z nazwami `napi_*`, `node_api_*` i `uv_*`); obok instalowane jest dowiązanie twarde `node.exe` do `nurt.exe`, aby moduł zbudowany względem `node.lib`, którego tabela importu wymienia `node.exe`, rozwiązywał się do działającego obrazu |

<a id="374-registration-and-loading"></a>

#### 3.7.4 Rejestracja i ładowanie

Ładowarka otwiera plik (`dlopen`, `LoadLibraryExW` z `LOAD_WITH_ALTERED_SEARCH_PATH`) i szuka rejestracji w tej kolejności: symbol `napi_register_module_v1` (z opcjonalnym symbolem `node_api_module_get_api_version_v1` dla żądanej wersji), następnie moduł zarejestrowany w czasie ładowania przez `napi_module_register`. Plik, który nie oferuje żadnego z nich, kończy się błędem `ERR_DLOPEN_FAILED` z komunikatem `Module did not self-register`. Brakujący symbol, brakująca biblioteka zależna i niezgodny plik binarny (architektura, format) kończą się błędem `ERR_DLOPEN_FAILED` z komunikatem ładowarki systemu, który wymienia brakujący symbol lub bibliotekę. Moduł jest inicjowany raz na proces i na kontekst; ponowne `process.dlopen` tego samego pliku zwraca istniejące eksporty dla modułu świadomego kontekstu i kończy się błędem `ERR_DLOPEN_FAILED` dla modułu, który nie jest świadomy kontekstu, jak w Node.js.

W systemie Windows moduły zbudowane przez `node-gyp` zawierają zaczep ładowania opóźnionego `win_delay_load_hook.cc`. Zaczep przekierowuje opóźniony import `node.exe` do uchwytu działającego pliku wykonywalnego (`GetModuleHandle(NULL)`), którym jest `nurt.exe` niezależnie od jego nazwy. `nurt` obsługuje ten mechanizm: nie instaluje własnego, konkurencyjnego zaczepu i utrzymuje stabilne nazwy eksportów, więc moduł, który zawiera zaczep, ładuje się, gdy proces uruchomiono jako `nurt.exe node`. Moduł bez zaczepu ładuje się, gdy proces uruchomiono pod nazwą `node.exe`.

Uchwyty Node-API (`napi_value`) są odwzorowywane na wartości silnika wewnątrz zakresów uchwytów; `napi_ref` i `napi_wrap` utrzymują wartości przy życiu między wywołaniami; `napi_threadsafe_function` i `napi_async_work` działają na pętli zdarzeń `nurt`; finalizatory działają na wątku pętli zdarzeń.

<a id="375-compilation"></a>

#### 3.7.5 Kompilacja

`nurt` nie kompiluje modułów natywnych. Gdy skrypt instalacyjny uruchamia `node-gyp` (`node-gyp rebuild`, `node-gyp-build` bez pasującego gotowego pliku albo skrypt domyślny pakietu z `binding.gyp`), a kompilator C/C++ lub Python jest niedostępny, polecenie kończy się kodem wyjścia 1 i komunikatem wskazującym brakujące narzędzie. Gdy pakiet `node-gyp` i zestaw narzędzi są obecne, działają przez `child_process` jak w Node.js; ta kombinacja leży poza zestawem odbiorczym. `nurt-npm` zgłasza pakiet, który wymaga budowy i nie ma gotowego pliku, komunikatem `native build unsupported: <pakiet> needs node-gyp, a C/C++ compiler and Python` i kodem wyjścia 1, z wyjątkiem pakietu z `optionalDependencies`, który jest pomijany jak w npm.

<a id="376-executables-of-packages"></a>

#### 3.7.6 Pliki wykonywalne pakietów

Pakiety, które dostarczają część natywną jako plik wykonywalny (`esbuild` i jego pakiety `@esbuild/<platforma>`, pliki binarne `@swc/core`, które nie są plikami `.node`), działają przez `child_process` i nie wymagają obsługi Node-API.

<a id="4-npm"></a>

## 4. npm

<a id="41-variants"></a>

### 4.1 Warianty

| Wariant | Opis | Zalety | Wady |
|---|---|---|---|
| A. `npm-cli.js` na silniku | pakiet `npm` (JavaScript, Artistic-2.0) wykonuje `npm/bin/npm-cli.js` przez warstwę Node | pełne pokrycie poleceń (publish, audit, access, workspaces, config, doctor, dist-tag, owner, org, hook, token, deprecate, pkg, diff, explain, query, sbom, fund) i identyczne zachowanie błędów; npm aktualizuje się przez wymianę pakietu | wymaga dokładnego i kompletnego interfejsu Node (`fs`, `child_process`, `http(s)`, `zlib`, `crypto`, `stream`, `os`, `readline`, `worker_threads`); duży graf JavaScript (około 200 pakietów, dziesiątki MB) wykonywany na interpreterze bez JIT działa kilka razy wolniej niż w Node.js; start trwa od setek milisekund do sekund; licencja Artistic-2.0 leży poza listą `deny.toml`; 15–40 MB danych |
| B. wbudowany menedżer w Rust (`nurt-npm`) | własna implementacja instalacji, `run`, `exec` i `npx`, `ls`, `pack`, `init`, `view`, `config` | start w milisekundach; instalacja ograniczona wejściem i wyjściem oraz równoległością; brak zależności od kompletności interfejsu Node; instalacja jest operacją kosza Nurt, którą można cofnąć; wynik (drzewo `node_modules` i `package-lock.json` v3) jest zgodny z npm | algorytm `@npmcli/arborist` (zależności peer, `overrides`, deduplikacja, `--legacy-peer-deps`, workspaces, `bundleDependencies`, `optionalDependencies` z `os` i `cpu`, aliasy `npm:`, `git+`, `file:`, `link:`) jest kosztowny do odtworzenia; polecenia zarządzania rejestrem (publish, token, access, org, owner) nie wchodzą do pierwszego wydania |
| C. hybryda | B dla `install`, `ci`, `run`, `exec`, `npx`, `ls`, `pack`, `init`, `view`, `config`, `cache`; A dla pozostałych poleceń, gdy użytkownik zainstalował pakiet `npm` (`npm i -g npm`) albo Nurt pobrał go na żądanie | start i szybkość B; pełna zgodność A tam, gdzie koszt B się nie opłaca | dwa mechanizmy do utrzymania; komunikat wskazuje, który mechanizm wykonuje polecenie |

<a id="42-decision"></a>

### 4.2 Decyzja

Wariant C. Wydanie 0.1.6 wdraża B dla: `npm run`, `npm test`, `npm start`, `npm stop`, `npm restart`, `npm exec`, `npx`, `npm install` (z `package.json`, z nazw pakietów, `--save`, `--save-dev`, `--global`, `--no-save`), `npm ci`, `npm ls`, `npm pack`, `npm init` (odpowiedzi domyślne i `-y`), `npm view`, `npm config get|set|list`, `npm cache`, `npm root`, `npm bin`, `npm prefix`, `npm version` (podnosi wersję w `package.json`, bez tagów git), `npm uninstall`, `npm update`, `npm outdated`, `npm link` (podzbiór), `npm prune`, `npm dedupe` (wynik nieoptymalny jest dozwolony), `npm audit` (zapytanie do rejestru z raportem, bez `fix`).

Pozostałe polecenia (publish, access, token, org, owner, hook, deprecate, dist-tag, team, profile, star, sbom, diff, query, explain) wykonuje pakiet `npm` na silniku (wariant A). Pakiet jest pobierany na żądanie do `~/.cache/nurt/npm/<wersja>` po wyraźnym potwierdzeniu użytkownika; wersja to ta z `npm --version` w rozdziale 3.1. `npm` nie jest redystrybuowany z Nurt.

Kryterium wymagania D8 brzmi: istniejące skrypty i programy działają dalej. Najczęstsze użycia w skryptach i narzędziach budowy to `npm run`, `npm ci`, `npm install` i `npx`, a bez JIT wariant A byłby dla nich powolny. Wariant B startuje w milisekundach, a jego instalacje można cofnąć.

<a id="43-behavior-of-nurt-npm"></a>

### 4.3 Zachowanie `nurt-npm`

| Element | Zachowanie |
|---|---|
| rejestr | domyślnie `https://registry.npmjs.org/`; `.npmrc` (projektu, użytkownika `~/.npmrc`, globalny `$PREFIX/etc/npmrc`, `NPM_CONFIG_*`, `npm_config_*`): `registry`, `@zakres:registry`, `//host/:_authToken`, `//host/:_auth`, `//host/:username` z `//host/:_password`, `_auth` (tylko dla rejestru domyślnego), `proxy`, `https-proxy`, `noproxy`, `strict-ssl`, `cafile`, `ca`, `cache`, `prefix`, `save-exact`, `save-prefix`, `legacy-peer-deps`, `engine-strict`, `ignore-scripts`, `script-shell`, `omit`, `include`, `production`, `loglevel` (`silent` nie wypisuje podsumowania ani nagłówka skryptu), `maxsockets`, `fetch-retries`, `fetch-retry-mintimeout`, `fetch-retry-maxtimeout`, `fetch-timeout`, `before`; `fund`, `audit`, `progress` i `always-auth` są przyjmowane i nie mają skutku |
| metadane | żądania `GET <rejestr>/<pakiet>` z nagłówkiem `Accept: application/vnd.npm.install-v1+json; q=1.0, application/json; q=0.8`; buforowanie warunkowe (`ETag`, `If-None-Match`); pamięć podręczna w `~/.npm/_cacache` w formacie `cacache` (układ npm, aby pamięć była wspólna) |
| tarball | pobranie, weryfikacja `integrity` (sha512 lub sha1), rozpakowanie do `node_modules/<nazwa>` z zachowaniem uprawnienia wykonywalnego, odrzucanie ścieżek wychodzących poza katalog (`..`, ścieżki bezwzględne, dowiązania poza katalogiem); katalog tymczasowy i przeniesienie atomowe |
| rozwiązywanie zależności | algorytm zgodny z `arborist`: najwyższa pasująca wersja, własny parser zakresów npm (`^`, `~`, `>=`, `x`, `\|\|`, `-`, tagi `latest`, `next`, `beta`), automatyczne zależności peer (npm 7 i nowsze), `overrides`, aliasy `npm:`, `file:`, `link:`, `git+https:` i `github:` (przez `nurt-git`), adresy tarballi, `workspaces` z podzbiorem poleceń `-w` i `--workspaces`; `resolutions` i `workspace:*` (nie należą do npm) są ignorowane |
| `package-lock.json` | odczyt i zapis `lockfileVersion` 3 (pola `packages`, `resolved`, `integrity`, `dev`, `optional`, `peer`, `engines`, `os`, `cpu`, `hasInstallScript`, `bin`, `funding`, `license`); odczyt wersji 1 i 2 oraz zapis wersji 3; `npm ci` wymaga zgodności `package.json` i pliku blokady oraz usuwa `node_modules` przed instalacją |
| skrypty cyklu życia | wykonywane w kolejności npm (`preinstall`, `install`, `postinstall`, `prepublish`, `preprepare`, `prepare`, `postprepare`) ze zmiennymi `npm_package_*`, `npm_config_*`, `npm_lifecycle_event`, `npm_node_execpath`, `npm_execpath`, `INIT_CWD` oraz `PATH` z `node_modules/.bin` na początku; powłoką jest `script-shell` albo `sh -c` (Unix; interpreter zgodności `sh` Nurt) i `cmd /d /s /c` (Windows; interpreter zgodności `cmd`); `--ignore-scripts` wyłącza skrypty |
| skrypty `node-gyp` | rozdział 3.7.5 |
| `npm run` | bez argumentu wypisuje skrypty; `pre<nazwa>` i `post<nazwa>`, argumenty po `--`, `--if-present`, `-w`, `--workspaces`; wynikiem jest kod wyjścia skryptu |
| `npx` i `npm exec` | polecenie jest rozwiązywane w kolejności: `node_modules/.bin` projektu, `PATH` pakietów lokalnych, pamięć podręczna `_npx` (instalacja do `~/.npm/_npx/<skrót>`), pobranie pakietu po pytaniu `Need to install the following packages` (`--yes` pomija pytanie) |
| kosz Nurt | instalacja, usunięcie i aktualizacja pakietów zapisują się jako jedna operacja `npm install` kosza Nurt, którą można cofnąć przez `nurt undo`; pamięć podręczna `cacache` nie należy do kosza |
| wyjście | zwięzłe, z kluczową treścią npm (`added N packages in Xs`, `up to date`, `found 0 vulnerabilities`); obowiązuje poziom `loglevel` z `.npmrc` |

<a id="44-installation-conformance-test"></a>

### 4.4 Test zgodności instalacji

Wynik `nurt-npm` jest porównywany z npm na korpusie 200 pakietów: 50 najczęściej pobieranych, 50 z zależnościami peer, 30 z `optionalDependencies` zależnymi od platformy, 30 ze skryptami cyklu życia, 20 z aliasami `npm:` i `file:`, 20 projektów z `workspaces`. Drzewo `node_modules` po instalacji przez `nurt-npm` ma ten sam zbiór ścieżek i wersji pakietów co po instalacji przez npm (pominięcia: kolejność dowiązań, pliki `.package-lock.json` w `node_modules`), a `package-lock.json` jest semantycznie równoważny (równość po normalizacji kluczy). Kryterium: co najmniej 95 procent projektów z identycznym drzewem; 100 procent projektów daje instalację, po której `npm ls` prawdziwego npm (uruchamiane w ciągłej integracji) nie zgłasza błędu i zwraca kod wyjścia 0.

<a id="5-acceptance-criteria"></a>

## 5. Kryteria odbioru

<a id="51-conformance-test-suites"></a>

### 5.1 Zestawy testów zgodności

| Warstwa | Źródło | Licencja | Użycie |
|---|---|---|---|
| T1: test262 | `tc39/test262`, katalogi `test/language`, `test/built-ins`, `test/annexB`, `test/harness`; wyłączone: `test/intl402`, `test/staging`, funkcje `Temporal`, `ShadowRealm`, `decorators`, `import-defer`, `source-phase-imports`, `explicit-resource-management` (silnik ich nie implementuje) | BSD-3-Clause | pobierane w ciągłej integracji z przypiętego commita; uruchamiacz `nurt-js-test262`; plik bazowy `tests/js/test262-baseline.toml` z listą pominięć i powodem; zmiana nie może zmniejszyć liczby zaliczonych testów |
| T2: testy Node | `nodejs/node` w znaczniku `v26.14.0`: wybrany podzbiór `test/parallel/test-*.js`, `test/sequential`, `test/es-module`, `test/message` (porównanie komunikatów `.out`), wspólne `test/common`, `test/fixtures`; testy TypeScript `test-typescript*` należą do podzbioru | MIT (część `fixtures` zawiera dane osób trzecich; licencja każdego katalogu `fixtures` jest sprawdzana przed użyciem) | pobierane w ciągłej integracji ze znacznika zgodnego z `NODE_VERSION`; test jest zaliczony, gdy proces kończy się kodem 0 (konwencja Node.js); podzbiór to pliki `test-<moduł>-*.js` dla modułów ze statusem P i Z (rozdział 3.3), bez testów oznaczonych `SKIP` lub `FAIL` w plikach `*.status` Node.js dla danej platformy, testów wymagających `--expose-internals`, `--inspect`, `internalBinding` poza zakresem, `process.binding`, debuggera i profilera `node:inspector`, `node:v8` i `vm` ponad zakres, `test/parallel/test-http2-*`, `test-cluster-*`, `test-dgram-*`, `test-inspector-*` oraz `test-worker-*` poza listą Z; wynikiem jest plik `tests/node/status.toml` z listą pominięć i powodem |
| T3: pakiety npm | 150 najczęściej pobieranych pakietów bez modułów natywnych (`lodash`, `express`, `chalk`, `commander`, `yargs`, `axios`, `moment`, `dayjs`, `uuid`, `semver`, `minimist`, `glob`, `rimraf`, `debug`, `async`, `bluebird`, `underscore`, `request`, `ws`, `zod`, `typescript`, `prettier`, `eslint`, `mocha`, `jest`, każdy z własnymi testami pobranymi z repozytorium pakietu) | licencje pakietów (głównie MIT, ISC, Apache-2.0, BSD); pobierane w ciągłej integracji, nie są włączane do repozytorium | `npm ci && npm test` pakietu; wynik porównywany z Node.js (liczba zaliczonych testów) |
| T4: skrypty npm | 100 plików `package.json` publicznych projektów (React, Vue, Angular CLI, Next.js, Vite, esbuild z natywnymi `optionalDependencies`) | MIT | `npm ci && npm run build` |
| T5: wyrocznia | własne programy (600 przypadków) uruchamiane przez prawdziwy `node` na uruchamiaczach `ubuntu-latest`, `macos-latest`, `windows-latest` i `windows-11-arm` | Apache-2.0 | porównanie wyjścia, kodu wyjścia i błędów (`err.code`, `err.message`) |
| T6: instalacja | korpus 200 pakietów z rozdziału 4.4 | | porównanie drzewa `node_modules` i pliku blokady z prawdziwym npm |
| T7: Node-API | testy `nodejs/node` w `test/js-native-api` i `test/node-api`, budowane w ciągłej integracji przez `node-gyp` względem nagłówków v26.14.0 na maszynie z kompilatorem i uruchamiane przez `nurt` | MIT | wyłącznie powierzchnia stabilna (bez `NAPI_EXPERIMENTAL`); wynik zapisany w `tests/node/status.toml` |

<a id="52-gates"></a>

### 5.2 Bramki

| Bramka | Warunek | Termin |
|---|---|---|
| G1 | T1: co najmniej 85 procent testów `language` i `built-ins` w wybranym zakresie; brak awarii procesu w żadnym teście; żaden test nie trwa dłużej niż 10 s | po pozycji pracy W16.2 |
| G2 | T2: co najmniej 60 procent wybranego podzbioru | po pozycji pracy W16.11 |
| G3 | T2: co najmniej 85 procent wybranego podzbioru i 100 procent listy „muszą przejść” (około 300 plików: `path`, `events`, `buffer`, `util`, `url`, `querystring`, `string_decoder`, `assert`, `fs` bez uprawnień i obserwacji, `os`, `process`, `child_process`, `timers`, `stream`, `zlib`, `crypto` hash, hmac i random, `module`, `http` na interfejsie pętli zwrotnej, `net`, `test-typescript*`) | wydanie 0.1.6 |
| G4 | T3: co najmniej 80 procent pakietów z wynikiem testów równym wynikowi Node.js albo różnym najwyżej o 2 procent; T4: co najmniej 70 procent projektów kończy `build` | wydanie 0.1.6 |
| G5 | T6: co najmniej 95 procent identycznych drzew | wydanie 0.1.6 |
| G6 | T7: co najmniej 90 procent testów powierzchni stabilnej; scenariusz C19 przechodzi na maszynach z rozdziału 5.3 | wydanie 0.1.6 |

Progi G1–G5 wynikają z planu; próg G6 ustala ta specyfikacja.

<a id="53-functional-criteria-on-clean-machines"></a>

### 5.3 Kryteria funkcjonalne na czystych maszynach

Maszyny: (1) Debian 13 (instalacja minimalna), (2) Windows 11 na x86_64, (3) Windows 11 na aarch64. Na każdej zainstalowany jest wyłącznie Nurt: brak `node`, `npm`, `nvm`, `corepack`, brak Pythona i kompilatora C (testy wymagające `node-gyp` są wyłączone).

| Lp. | Scenariusz | Polecenie kontrolne | Wynik oczekiwany |
|---|---|---|---|
| C1 | plik skryptu | `node /opt/test/hello.js` ze skryptem `console.log(process.version, process.argv.length)` | `v26.14.0` i 2, kod wyjścia 0 |
| C2 | `-e` i `-p` | `node -e "console.log(1+1)"` oraz `node -p "[1,2,3].map(x=>x*2).join()"` | `2` i `2,4,6` |
| C3 | ESM | `node /opt/test/m.mjs` z `import fs from 'node:fs'; import {x} from './lib.mjs'; console.log(await Promise.resolve(x))` | wartość `x`, kod wyjścia 0 |
| C4 | `exports` pakietu | projekt z `node_modules/pkg/package.json`, który ma `exports` z warunkami `import` i `require` | `require('pkg')` i `import 'pkg'` ładują różne pliki |
| C5 | kod wyjścia | `node -e "process.exit(7)"`; `node -e "throw new Error('x')"` | kody 7 i 1; komunikat błędu na standardowym wyjściu błędów |
| C6 | `child_process` | `node -e "console.log(require('child_process').execSync('echo ok').toString())"` | `ok`; powłoką jest interpreter zgodności `sh` (Debian) albo interpreter zgodności `cmd` (Windows) |
| C7 | HTTP | `node /opt/test/server.js & curl http://127.0.0.1:8080/` ze skryptem, który wywołuje `http.createServer` | odpowiedź serwera, kod wyjścia 0 |
| C8 | `npm install` | `cd /opt/test/proj && npm install express && node -e "require('express')"` | pakiet zainstalowany, `package-lock.json` utworzony, kod wyjścia 0; drzewo zgodne z wyrocznią |
| C9 | `npm ci` | `npm ci` w projekcie z `package-lock.json` | `node_modules` zgodne z plikiem blokady, kod wyjścia 0 |
| C10 | `npm run` | projekt z `"scripts": {"build": "echo a && echo b"}`; `npm run build` | `a`, `b`, kod wyjścia 0; w systemie Windows wykonanie przez interpreter zgodności `cmd` |
| C11 | `npx` | `npx --yes cowsay hello` (pakiet w czystym JavaScript) | wynik programu, kod wyjścia 0 |
| C12 | programy narzędziowe | `npx prettier --check x.js`, `npx eslint x.js`, `npx tsc --version`, `npx vite build` w projekcie wzorcowym | wyniki zgodne z wyrocznią; czas wykonania najwyżej 5-krotnie dłuższy niż w Node.js |
| C13 | brak `node` w systemie | `command -v node` zwraca ścieżkę dowiązania do `nurt`; `ldd $(readlink -f $(command -v node))` nie pokazuje `libnode` ani `libv8` | spełnione |
| C14 | wywołanie przez inne programy | skrypt z `#!/usr/bin/env node`; `python -c "import subprocess;subprocess.run(['node','-e','1'])"`; zaczepy `husky` i `lint-staged` | skrypty wykonane, kody wyjścia zgodne |
| C15 | Windows: `npm.cmd` | `cmd /c npm run build` | wynik jak w C10 |
| C16 | cofnięcie instalacji | `npm install lodash`, następnie `nurt undo` | `node_modules/lodash` i zmiana `package.json` cofnięte |
| C17 | czas startu | `node -e "1"` powtórzone 50 razy | mediana najwyżej 15 ms |
| C18 | rozmiar | `ls -l /usr/local/bin/nurt` po dodaniu warstwy Node | rozmiar jest zapisywany w raporcie; rozmiar nie ma limitu |
| C19 | moduły natywne | `bcrypt`: `hashSync` i `compareSync` zgodne; `better-sqlite3`: baza w pamięci przyjmuje `CREATE TABLE`, `INSERT`, `SELECT` z parametrem powiązanym; `sharp`: obraz PNG 8 na 8 pikseli jest zmniejszany do 4 na 4 i odczytywany jest rozmiar wyniku; `@parcel/watcher`: `subscribe` na katalogu tymczasowym odbiera zdarzenie utworzenia pliku; `esbuild`: `build` jednowierszowego wejścia zwraca oczekiwany kod | każda kontrola przechodzi, kod wyjścia 0, na wszystkich trzech maszynach |
| C20 | TypeScript | `node hello.ts` z adnotacjami wypisuje oczekiwany tekst; pliki `.mts` i `.cts` działają jako moduł ES i CommonJS; `node -e "const x: number = 1; console.log(x)"` wypisuje `1`; `node --no-strip-types hello.ts` kończy się błędem `ERR_UNKNOWN_FILE_EXTENSION` i kodem wyjścia 1; plik z `enum` kończy się błędem `ERR_UNSUPPORTED_TYPESCRIPT_SYNTAX` i kodem wyjścia 1; `node --experimental-transform-types x.ts` kończy się komunikatem `bad option` i kodem wyjścia 9 | jak opisano |
| C21 | Windows aarch64 | scenariusze C1–C10 i C15 w systemie Windows 11 aarch64 | te same wyniki co na x86_64 |

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
