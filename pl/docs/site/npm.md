---
title: Pakiety (npm i npx)
order: 15
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/site/npm.md -->
<!-- Responsibility:   Documents the npm and npx personalities of Nurt. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Pakiety (npm i npx)

Osobowości `npm` i `npx` programu instalują i uruchamiają pakiety rejestru npm
bez zainstalowanego Node.js. Osobowość wybiera nazwa, pod którą program startuje
(`npm`, `npx`), zmienna środowiska `NURT_PERSONALITY=npm` albo
`NURT_PERSONALITY=npx` albo polecenia `nurt npm` i `nurt npx`. `npm --version`
wypisuje `10.9.2`, czyli wydanie npm, którego zachowanie odwzorowują polecenia.

## Polecenia

| Polecenie | Skróty | Działanie |
|---|---|---|
| `install [<spec>...]` | `i`, `add` | instaluje zależności z `package.json` albo dopisuje do niego pakiety |
| `ci` | `clean-install` | usuwa `node_modules` i instaluje dokładnie `package-lock.json`; kończy się błędem, gdy plik blokady i `package.json` się różnią |
| `uninstall <nazwa>...` | `rm`, `remove`, `un` | usuwa pakiety z `package.json` i `node_modules` |
| `update [<nazwa>...]` | `up` | przenosi pakiety na najnowsze wersje dozwolone przez ich zakresy |
| `run-script [<nazwa> [<argumenty>...]]` | `run` | wykonuje skrypt razem ze skryptami `pre` i `post`; bez nazwy wypisuje skrypty |
| `test`, `start`, `stop`, `restart` | `t` | wykonuje skrypt o tej nazwie; `start` bez skryptu uruchamia `node server.js` |
| `exec <polecenie> [<argumenty>...]` | `x` | uruchamia program wykonywalny projektu albo pobiera pakiet do pamięci podręcznej i go uruchamia |
| `init [<inicjator>]` | `create` | zapisuje `package.json`; `init <nazwa>` uruchamia pakiet `create-<nazwa>` |
| `view <spec> [<pole>...]` | `info`, `show` | pokazuje pakiet rejestru; `--json` wypisuje JSON |
| `config get\|set\|delete\|list` | `c` | czyta i zapisuje `.npmrc`; `--location project` zapisuje plik projektu |
| `pack [--dry-run]` | | zapisuje `<nazwa>-<wersja>.tgz` pakietu |
| `version [<nowa>\|major\|minor\|patch\|premajor\|preminor\|prepatch\|prerelease]` | | podnosi wersję w `package.json` i `package-lock.json`; w repozytorium git tworzy rewizję i znacznik `v<wersja>` |
| `ls [<nazwa>...]` | `list` | wypisuje drzewo; `--all`, `--depth <n>`, `--json` |
| `outdated` | | wymienia zależności, które mają nowsze wersje |
| `audit` | | wysyła wersje z pliku blokady do usługi ostrzeżeń rejestru; `--json`, `--audit-level <poziom>` |
| `prune` | | usuwa pakiety spoza drzewa |
| `root`, `bin`, `prefix` | | wypisuje katalog `node_modules`, programów wykonywalnych albo projektu |

`npx <polecenie> [<argumenty>...]` działa jak `npm exec`: opcje przed
poleceniem należą do npx (`--yes`, `-p <pakiet>`, `-c <tekst>`), każde słowo po
poleceniu należy do polecenia.

## Instalacja

| Opcja | Działanie |
|---|---|
| `-D`, `--save-dev` | zapisuje pakiety w `devDependencies` |
| `-O`, `--save-optional` | zapisuje pakiety w `optionalDependencies` |
| `-E`, `--save-exact` | zapisuje dokładną wersję zamiast `^<wersja>` |
| `--no-save` | instaluje bez zmiany `package.json` |
| `-g`, `--global` | instaluje do prefiksu: pakiety do `<prefiks>/lib/node_modules` (Windows: `<prefiks>\node_modules`), programy wykonywalne do `<prefiks>/bin` (Windows: `<prefiks>`) |
| `--omit=dev`, `--production` | pomija zależności deweloperskie; to samo robi `NODE_ENV=production` |
| `--omit=optional` | pomija zależności opcjonalne |
| `--ignore-scripts` | nie wykonuje skryptów cyklu życia |
| `--offline` | korzysta wyłącznie z pamięci podręcznej i plików lokalnych |
| `--prefer-offline` | bierze opis pakietu z pamięci podręcznej bez względu na wiek i pyta rejestr tylko o brakujący |
| `--prefer-online` | pyta rejestr, czy każdy opis pakietu w pamięci podręcznej jest aktualny |

Specyfikator to `nazwa`, `nazwa@<zakres>`, `nazwa@<etykieta>`,
`@zakres/nazwa@<zakres>`, `alias@npm:nazwa@<zakres>`, katalog (`./lib`,
`file:../lib`, dowiązany do `node_modules`), plik archiwum (`./pkg.tgz`) albo
adres URL archiwum.

Drzewo jest rozwiązywane wszerz. Zależność widoczna już z pakietu zależnego jest
użyta ponownie, gdy jej wersja spełnia zakres; brakująca trafia do głównego
`node_modules`; sprzeczna zostaje zagnieżdżona w `node_modules` pakietu
zależnego. Wymagane zależności równorzędne (peer) są instalowane, opcjonalne nie.
Wersje z istniejącego pliku blokady zostają zachowane, gdy spełniają zakresy.
Plik blokady zgodny z `package.json` jest instalowany bez pobierania dokumentów
pakietów z rejestru.

Każde archiwum jest sprawdzane z polem `integrity` (SHA-512, SHA-384, SHA-256
albo SHA-1) przed rozpakowaniem; niezgodność przerywa instalację błędem
`EINTEGRITY`. Archiwa są przechowywane w pamięci podręcznej pod swoim skrótem
SHA-512. Są tam też opisy pakietów: opis jest używany bez zapytania tak długo,
jak pozwala rejestr (`max-age`), a potem Nurt pyta rejestr, czy opis się zmienił
(`ETag`). Wersja, której brakuje w zachowanym opisie, jest szukana w nowym, a
`view` zawsze pyta rejestr. Pakiety, których pola `os`, `cpu` albo `libc` (`glibc` lub `musl`,
rozpoznawane w Linuksie po dynamicznej ładowarce systemu) wykluczają komputer,
są pomijane, gdy są opcjonalne, a w pozostałych przypadkach odrzucane błędem
`EBADPLATFORM`.

Plik blokady to `package-lock.json` w wersji 3 (`npm-shrinkwrap.json` jest
czytany, gdy istnieje); rozmieszczone drzewo zapisuje także plik
`node_modules/.package-lock.json`.

## Przestrzenie robocze

Pole `workspaces` głównego `package.json` (lista wzorców albo obiekt, którego
`packages` jest taką listą) wskazuje katalogi przestrzeni roboczych: ścieżkę
dosłowną, ścieżkę z `*` lub `?` wewnątrz segmentu, `**` dla dowolnej głębokości
oraz `!` przed wzorcem, który usuwa katalogi. Katalog z `package.json` jest
przestrzenią roboczą. `install` i `ci` dowiązują każdą przestrzeń do głównego
`node_modules` pod jej nazwą, umieszczają zależności wszystkich przestrzeni w
głównym `node_modules` (wersja w konflikcie trafia do `node_modules`
przestrzeni, która jej potrzebuje) i zapisują przestrzenie w `package-lock.json`
jako wpisy `packages/<katalog>` oraz wpisy `link`. Katalog, który opuścił listę,
nigdy nie jest usuwany. `--workspace=<nazwa lub katalog>` (`-w`, powtarzalne) i
`--workspaces` uruchamiają `run-script` i `test` w wybranych przestrzeniach, w
kolejności ich katalogów; kod wyjścia to pierwszy kod różny od zera.

## Kosz i cofanie

`install`, `ci`, `uninstall`, `update` i `prune` projektu działają jako jeden
program `run` Nurt z obserwowanym folderem projektu, więc zmiany
`node_modules`, `package.json` i `package-lock.json`, razem ze skryptami cyklu
życia, są jedną operacją kosza, a `nurt undo` przywraca pliki zmienione
przez polecenie, takie jak `package.json` i `package-lock.json`. Wyjście npm
pojawia się po zakończeniu polecenia. `--global`, `--dry-run` i polecenia,
które tylko czytają, działają bez kosza. Zmienna
`NURT_NPM_TRASH=off` wyłącza kosz; na woluminach w pamięci, takich jak
`tmpfs`, poprzednia zawartość trafia do kosza woluminu katalogu stanu konta,
więc `nurt undo` działa także tam.

npm uruchomiony przez program `run` Nurt, którego obserwowane katalogi
obejmują projekt (`watch`, domyślnie katalog roboczy programu), nie tworzy
własnego wpisu: `run` przekazuje obserwowane katalogi w zmiennej
`NURT_RUN_WATCH`, a zmiany są zapisywane raz, we wpisie tego `run` i w jego
sesji. `run` przekazuje zmienną tylko wtedy, gdy zachował poprzednią treść
każdego obserwowanego pliku; przy `track_changes: none`, `run.preimage: off`,
pominiętym automatycznym wykrywaniu albo osiągniętym limicie poprzedniej treści
npm tworzy własny wpis. Projekt spoza obserwowanych katalogów npm zapisuje
w sposób opisany wyżej. Razem z obserwowanymi katalogami `run` przekazuje
`NURT_RUN_MARKER`, ścieżkę pliku znacznika, który `run` trzyma zablokowany do
swojego końca; npm zostawia zmiany `run` tylko wtedy, gdy `run` trzyma tę
blokadę, więc npm uruchomiony później przez proces, który przeżył `run`, albo
po awarii `run` tworzy własny wpis. Znacznikiem jest tylko ścieżka w postaci,
którą nadaje `run` (`…/run-markers/<pid>-<n>.run`, zwykły plik); innej
wartości npm nie blokuje ani nie usuwa. Podczas pracy npm trzyma blokadę
współdzieloną na pliku użytkowników obok znacznika, a `run` przed ostatnim
skanem czeka na tę blokadę do 10 minut, także na npm, który program zostawił
uruchomiony. `run` trzyma blokadę do usunięcia znacznika, więc npm, który
startuje od ostatniego skanu, tworzy własny wpis. Dopiero gdy `run` przestał
czekać (uwaga `detection_scope`; `run` od razu usuwa znacznik), npm, który
nadal pracuje, pisze ostrzeżenie na standardowe wyjście błędów: jego zmiany
po ostatnim skanie `run` nie trafiły do żadnego wpisu.

Poprzednia treść `node_modules` nie jest zachowywana. `run`, który usunął albo
zmienił tam ścieżki, na przykład `npm uninstall`, oznacza swój wpis jako
nieodwracalny i podaje liczbę ścieżek: `undo` przywraca `package.json`
i `package-lock.json`, a `npm install` instaluje pakiety ponownie.

## Programy wykonywalne i skrypty

Programy wykonywalne pakietu (`bin` albo pliki z `directories.bin`) są
dowiązywane do katalogu `.bin` tego `node_modules`, w którym leży pakiet: jako
dowiązanie symboliczne w systemach Unix, jako pliki pośredniczące `<nazwa>.cmd`,
`<nazwa>.ps1` i `<nazwa>` w Windows. Plik pośredniczący uruchamia interpreter
wskazany w pierwszym wierszu `#!` pliku.

Skrypty `preinstall`, `install` i `postinstall` pakietów są wykonywane po
rozpakowaniu, od najgłębiej położonego pakietu do korzenia. `npm install` bez
argumentów i `npm ci` wykonują skrypty `preinstall`, `install`, `postinstall` i
`prepare` projektu. Pakiet z plikiem `binding.gyp` bez skryptu instalacji
dostaje ostrzeżenie: natywne dodatki buduje `node-gyp`, który nie jest częścią
Nurt.

Skrypt projektu wypisuje przed uruchomieniem baner na standardowe wyjście: pusty
wiersz, `> nazwa@wersja zdarzenie`, polecenie (każdy wiersz po `> `) i koniec
wiersza. `npx`, `npm exec` i skrypty zależności nie wypisują banera, a
ustawienie `loglevel=silent` go wyłącza.

Skrypt jest wykonywany w katalogu swojego pakietu przez `/bin/sh -c` w systemach
Unix i `%ComSpec% /d /s /c` w Windows; ustawienie `script-shell` wskazuje inną
powłokę, a gdy żadna nie istnieje, używana jest powłoka Nurt. `PATH` zaczyna się
od katalogów `node_modules/.bin` pakietu i wszystkich katalogów nadrzędnych, a
kończy dowiązaniami `node`, `npm`, `npx` i `sh` do programu, więc skrypt wywołuje
`node` na komputerze bez Node.js, a zainstalowany Node.js ma pierwszeństwo.
Zmienne odpowiadają zmiennym npm:

| Zmienna | Wartość |
|---|---|
| `npm_lifecycle_event` | nazwa skryptu |
| `npm_lifecycle_script` | treść skryptu |
| `npm_package_name`, `npm_package_version` | nazwa i wersja pakietu |
| `npm_package_json` | ścieżka `package.json` |
| `npm_command` | polecenie npm (`install`, `run-script`) |
| `npm_config_user_agent` | `npm/10.9.2 node/v22.12.0 <os> <arch> nurt/<wersja>` |
| `npm_execpath` | ścieżka programu |
| `npm_node_execpath`, `NODE` | ścieżka dowiązania `node` |
| `INIT_CWD` | katalog, w którym uruchomiono npm |

## Konfiguracja

Ustawienia pochodzą, od najsłabszego do najsilniejszego, z pliku globalnego
(`<prefiks>/etc/npmrc` albo `--globalconfig`), z pliku użytkownika
(`$HOME/.npmrc` albo `--userconfig`, albo `NPM_CONFIG_USERCONFIG`), z pliku
`.npmrc` projektu, ze zmiennych `npm_config_<klucz>` i z opcji
`--<klucz>=<wartość>`. Wiersz ma postać `klucz=wartość`; `;` i `#` rozpoczynają
komentarz; `${NAZWA}` jest zastępowane zmienną środowiska. Klucze `ca`, `omit`
i `include` mogą wystąpić w jednym pliku kilka razy, także jako `ca[]`; ich
wartości obowiązują łącznie.

| Klucz | Domyślnie | Działanie |
|---|---|---|
| `registry` | `https://registry.npmjs.org/` | rejestr |
| `@<zakres>:registry` | `registry` | rejestr zakresu |
| `//<host>/<ścieżka>/:_authToken` | brak | token wysyłany jako `Authorization: Bearer` do tego rejestru |
| `//<host>/<ścieżka>/:_auth` | brak | dane logowania `użytkownik:hasło` w Base64, wysyłane jako `Authorization: Basic` do tego rejestru |
| `//<host>/<ścieżka>/:username`, `//<host>/<ścieżka>/:_password` | brak | te same dane w dwóch kluczach; hasło jest w Base64 |
| `_auth` | brak | dane logowania w Base64 dla rejestru z klucza `registry`; żaden inny rejestr ich nie dostaje |
| `https-proxy`, `proxy` | `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` | serwer pośredniczący HTTP każdego żądania, używany przez `CONNECT`; obowiązuje pierwszy ustawiony klucz, a potem pierwsza zmienna środowiska |
| `noproxy` | `NO_PROXY` | hosty, z którymi połączenie jest bezpośrednie, oddzielone przecinkami; nazwa obejmuje poddomeny, a `*` każdy host |
| `strict-ssl` | `true` | `false` przyjmuje dowolny certyfikat rejestru |
| `cafile`, `ca` | wbudowane urzędy | urzędy certyfikacji zaufane zamiast wbudowanych: plik PEM albo tekst PEM z `\n` w miejscu końców wierszy |
| `maxsockets` | `15` | liczba jednoczesnych żądań do rejestru |
| `fetch-timeout` | `300000` | najdłuższe żądanie w milisekundach; `0` oznacza brak limitu |
| `fetch-retries` | `2` | liczba powtórzeń nieudanego żądania |
| `fetch-retry-mintimeout`, `fetch-retry-maxtimeout` | `500`, `60000` | przerwa przed pierwszym powtórzeniem i najdłuższa przerwa w milisekundach |
| `before` | brak | data, na przykład `2026-12-31`: późniejsze wersje nie są brane, a znacznik późniejszej wersji oznacza najwyższą wersję nie nowszą od niej |
| `cache` | `$HOME/.npm/_nurt` | pamięć podręczna archiwów, opisów pakietów, pakietów npx i dowiązań |
| `prefix` | `$HOME/.npm-global` | cel `--global` |
| `save-exact` | `false` | zapisuje dokładne wersje |
| `save-prefix` | `^` | przedrostek zapisywanej wersji |
| `ignore-scripts` | `false` | nie wykonuje skryptów cyklu życia |
| `omit` | brak | `dev`, `optional` |
| `include` | brak | `dev`, `optional`: zachowuje to, co pomija `omit`, `--production` albo `NODE_ENV=production` |
| `engine-strict` | `false` | kończy instalację, gdy projekt albo pakiet, który nie jest opcjonalny, wymaga w polu `engines` innego Node.js lub npm; bez tego klucza npm wypisuje ostrzeżenie, a `--force` pomija sprawdzenie |
| `legacy-peer-deps` | `false` | nie instaluje zależności równorzędnych |
| `script-shell` | powłoka systemu | powłoka skryptów |
| `audit-level` | `info` | najniższy poziom ważności, przy którym `audit` kończy się błędem |

`config list` ukrywa wartości kluczy zawierających `_auth` i `_password` oraz
hasło w adresie serwera pośredniczącego.

Klucze `fund`, `audit` i `progress` są przyjmowane i nie mają skutku: `install`
nie wypisuje próśb o finansowanie, nie wykonuje audytu i nie pokazuje paska
postępu. Klucz `always-auth` także nie ma skutku, tak jak w npm od wersji 7:
dane logowania zawsze trafiają do swojego rejestru. Adres serwera
pośredniczącego zaczynający się od `socks` nie jest obsługiwany.

## Kody wyjścia

| Kod | Znaczenie |
|---|---|
| 0 | powodzenie |
| 1 | błąd z komunikatem `npm error ...` na strumieniu błędów; `ls` z brakującymi albo niezgodnymi zależnościami; `outdated` z nieaktualnymi pakietami; `audit` z ostrzeżeniami na poziomie `audit-level` lub wyższym |
| inny | kod wyjścia skryptu albo polecenia uruchomionego przez `run`, `test`, `exec`, `npx` |

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
