// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/src/data/docs-descriptions.ts
// Responsibility:   Descriptions for search engines of the documentation pages whose source file has no description of its own and whose first paragraph is longer than a search result shows. Each description states what the page holds in at most 160 characters; the key is the address of the English page, and a language without an entry keeps the description taken from the source.
// Dependencies:     website.config.i18n
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

import type { Locale } from '../../config/i18n';

export const docsDescriptions: Record<string, Partial<Record<Locale, string>>> = {
  '/docs/conventions/branches-and-releases/': {
    pl: 'Gałęzie repozytorium Danaco Nurt, kolejność wydania i stan main: kod main równy najnowszemu znacznikowi wydania, a między wydaniami tylko hotfix tekstu.',
  },
  '/docs/cheatsheets/nurt-for-bash-users/': {
    en: 'Bash commands and their Nurt forms side by side, with a note for each habit: corrected automatically, rejected with the fix, or rejected with a question.',
    pl: 'Polecenia basha i ich postać w Nurt obok siebie, z uwagą do każdego nawyku: poprawiany automatycznie, odrzucany z poprawką albo odrzucany z pytaniem.',
  },
  '/docs/cheatsheets/nurt-for-powershell-users/': {
    en: 'PowerShell commands and their Nurt forms side by side, with a note for each habit: corrected automatically, rejected with the fix, or rejected with a question.',
    pl: 'Polecenia PowerShella i ich postać w Nurt obok siebie, z uwagą do każdego nawyku: poprawiany automatycznie, odrzucany z poprawką albo odrzucany z pytaniem.',
  },
  '/docs/cli/exit-codes/': {
    en: 'Exit codes of the nurt command: how they follow the status of the report and the error of a program, the same outcomes that the C interface reports.',
    pl: 'Kody wyjścia polecenia nurt: jak wynikają ze statusu raportu i błędu programu, tak samo jak wyniki zgłaszane przez interfejs C.',
  },
  '/docs/commands/about/': {
    en: 'How the command pages of Danaco Nurt are written: one page per command, with signatures, types and defaults taken from the catalog, never typed by hand.',
    pl: 'Jak powstają strony poleceń Danaco Nurt: jedna strona na polecenie, a sygnatury, typy i wartości domyślne pochodzą z katalogu, nie są pisane ręcznie.',
  },
  '/docs/commands/git.review/': {
    en: 'The git.review command of Danaco Nurt checks changes before a commit and reports one finding record per problem, without changing the repository.',
    pl: 'Polecenie git.review w Danaco Nurt sprawdza zmiany przed rewizją i zgłasza jeden rekord finding na każdy problem, bez zmiany repozytorium.',
  },
  '/docs/commands/git.resolve/': {
    en: 'The git.resolve command of Danaco Nurt settles the conflicts of a stopped merge or rebase in two steps, list and resolve, without editing conflict markers.',
    pl: 'Polecenie git.resolve w Danaco Nurt rozstrzyga konflikty zatrzymanego scalania lub rebase w dwóch krokach, list i resolve, bez edycji znaczników konfliktu.',
  },
  '/docs/commands/log.status/': {
    en: 'The log.status command of Danaco Nurt reports the entries, the space and the oldest entry of the log, and the limits in force with their sources.',
    pl: 'Polecenie log.status w Danaco Nurt podaje liczbę wpisów, zajęte miejsce i najstarszy wpis dziennika oraz obowiązujące limity wraz z ich źródłem.',
  },
  '/docs/commands/session.summary/': {
    en: 'The session.summary command of Danaco Nurt writes a short Markdown summary of what a session changed, built only from the log and ready for a report.',
    pl: 'Polecenie session.summary w Danaco Nurt tworzy krótkie podsumowanie w Markdown tego, co zmieniła sesja, wyłącznie z danych dziennika, gotowe do raportu.',
  },
  '/docs/commands/sql/': {
    en: 'The sql command of Danaco Nurt runs SQL statements on an SQLite database file; a statement that changes data makes the call a change.',
    pl: 'Polecenie sql w Danaco Nurt wykonuje instrukcje SQL na pliku bazy SQLite; instrukcja, która zmienia dane, czyni z wywołania zmianę.',
  },
  '/docs/conventions/licensing/': {
    en: 'Licensing of Danaco Nurt: the Apache License 2.0 in LICENSE, the NOTICE file in every distribution and contributions under the Developer Certificate of Origin.',
    pl: 'Licencjonowanie Danaco Nurt: Apache License 2.0 w pliku LICENSE, plik NOTICE w każdej dystrybucji i wkłady zgodne z Developer Certificate of Origin.',
  },
  '/docs/conventions/commits/': {
    en: 'Commit conventions of Danaco Nurt: Conventional Commits 1.0.0, a sign-off under the Developer Certificate of Origin and the checks of each pull request.',
    pl: 'Konwencje rewizji Danaco Nurt: Conventional Commits 1.0.0, podpis zgodny z Developer Certificate of Origin i kontrole każdego pull requestu.',
  },
  '/docs/groups/system/': {
    en: 'The system group of Danaco Nurt reports the state of the computer: processes, ports, volumes, host facts, environment, accounts, open files and the system log.',
    pl: 'Grupa system w Danaco Nurt zgłasza stan komputera: procesy, porty, woluminy, informacje o hoście, środowisko, konta, otwarte pliki i dziennik systemowy.',
  },
  '/docs/integrators/': {
    en: 'Reference for hosts that give an AI agent the nurt tool: agent runtimes, SDK integrations, editors and services that run Danaco Nurt for a model.',
    pl: 'Opis dla hostów, które dają agentowi AI narzędzie nurt: środowisk agentów, integracji z SDK, edytorów i usług uruchamiających Danaco Nurt dla modelu.',
  },
  '/docs/integrators/tool-calls/': {
    pl: 'Jak wywołanie narzędzia nurt staje się żądaniem: program, ast, cursor, accept i params na najwyższym poziomie, pozostałe argumenty w options.',
  },
  '/docs/integrators/versioning/': {
    en: 'How hosts stay compatible with Danaco Nurt: minor and major versions of the formats, pinning the major version and testing with nurt-conformance.',
    pl: 'Jak hosty zachowują zgodność z Danaco Nurt: wersje podrzędne i główne formatów, przypięcie wersji głównej i testy zestawem nurt-conformance.',
  },
  '/docs/architecture/library-modules/': {
    en: 'An evaluation of three libnurt modules loaded on demand and checked by SHA-256 sum and ABI version: where the weight of the library is, and the recommendation.',
    pl: 'Ocena trzech modułów libnurt ładowanych na żądanie i sprawdzanych sumą SHA-256 oraz wersją ABI: gdzie leży rozmiar biblioteki i jakie jest zalecenie.',
  },
  '/docs/integrators/library-acceptance/': {
    en: 'The conditions under which a release offers the libnurt library backend of the bindings as equal to the process backend, and how each is checked.',
    pl: 'Warunki, pod którymi wydanie oferuje backend biblioteki libnurt w bindingach na równi z backendem procesowym, oraz sposób sprawdzenia każdego z nich.',
  },
  '/docs/providers/registry/': {
    en: 'The registry: provider of Danaco Nurt shows the Windows registry as a tree of paths that list, find, read, write and the other file commands accept.',
    pl: 'Dostawca registry: w Danaco Nurt pokazuje rejestr Windows jako drzewo ścieżek, które przyjmują list, find, read, write i inne polecenia plikowe.',
  },
  '/docs/reference/report-output/': {
    en: 'The report nurt-report/1 of a Danaco Nurt program: how it is reduced to a level of detail, rendered in four formats and carried in nurt-response/1.',
    pl: 'Raport nurt-report/1 programu Danaco Nurt: redukcja do poziomu szczegółowości, renderowanie w czterech formatach i koperta odpowiedzi nurt-response/1.',
  },
  '/docs/specification/catalog/': {
    en: 'The command catalog nurt-catalog/1, the single source of command signatures read by the binder, the help, the model description and the tool definitions.',
    pl: 'Katalog poleceń nurt-catalog/1, jedyne źródło sygnatur poleceń, z którego czytają wiązanie, pomoc, opis dla modelu i definicje narzędzi.',
  },
  '/docs/specification/errors/': {
    en: 'The error codes of Danaco Nurt: stable E_ codes with a message, the stage, the position in the program and ready replacements of the program text.',
    pl: 'Kody błędów Danaco Nurt: stabilne kody E_ z komunikatem, etapem, pozycją w programie i gotowymi zamiennikami tekstu programu.',
  },
  '/docs/specification/services/': {
    en: 'Shared services of Danaco Nurt: how a command of one group calls a capability of another through service traits, and the fallback when a group is absent.',
    pl: 'Usługi współdzielone Danaco Nurt: jak polecenie jednej grupy wywołuje możliwość innej przez cechy usług i co się dzieje, gdy grupa nie jest załadowana.',
  },
  '/docs/specification/keypath/': {
    en: 'Key paths of Danaco Nurt address values inside JSON, YAML, TOML, XML, INI, CSV and other structured documents, and are checked when the program is bound.',
    pl: 'Ścieżki kluczy w Danaco Nurt adresują wartości w dokumentach JSON, YAML, TOML, XML, INI, CSV i innych, a ich poprawność sprawdza wiązanie programu.',
  },
  '/docs/specification/records/': {
    pl: 'Wartości i rekordy Danaco Nurt: typy wartości, ich postać JSON nurt-value/1 oraz każdy rodzaj rekordu z polami, sprawdzane względem generowanego schematu.',
  },
  '/docs/specification/cmd/': {
    en: 'The batch interpreter of Nurt: how it runs .bat and .cmd files and the command lines of the forms cmd /C, cmd /K and cmd /R.',
    pl: 'Interpreter wsadowy Nurt: jak wykonuje pliki .bat i .cmd oraz wiersze poleceń w postaci cmd /C, cmd /K i cmd /R.',
  },
  '/docs/specification/node/': {
    en: 'How nurt runs JavaScript and TypeScript under the names node, npx and npm, so that Node.js scripts and packages work without Node.js installed.',
    pl: 'Jak nurt uruchamia JavaScript i TypeScript pod nazwami node, npx i npm, aby skrypty i pakiety Node.js działały bez zainstalowanego Node.js.',
  },
  '/docs/specification/node-engine-benchmark/': {
    en: 'The measurement that chooses the engine of the Node layer: start, compute and install time, test262 conformance and size of QuickJS-NG, Boa and denocore.',
    pl: 'Pomiar, który wybiera silnik warstwy Node: czas startu, obliczeń i instalacji, zgodność z test262 i rozmiar dla QuickJS-NG, Boa i denocore.',
  },
  '/docs/conventions/shell-replacement-measures/': {
    en: 'The three measures of the goal of release 0.1.6, computed by the program shell-replacement of nurt-bench on the corpus tests/corpus and the built nurt.',
    pl: 'Trzy miary celu wydania 0.1.6, które program shell-replacement z nurt-bench oblicza na korpusie tests/corpus i na zbudowanym programie nurt.',
  },
  '/docs/groups/network/': {
    en: 'The network group of Danaco Nurt: HTTP requests, HTTP, HTTPS and WebSocket servers, downloads, DNS, response times, network interfaces, TCP and UDP sockets.',
    pl: 'Grupa network w Danaco Nurt: żądania i serwer HTTP, HTTPS i WebSocket, pobieranie plików, DNS, czasy odpowiedzi, interfejsy sieciowe oraz gniazda TCP i UDP.',
  },
  '/docs/guide/node-typescript/': {
    en: 'The Node host of Danaco Nurt runs TypeScript files the way Node.js 26 does: it removes the type syntax and runs the JavaScript that remains.',
    pl: 'Host Node programu Danaco Nurt uruchamia pliki TypeScript tak jak Node.js 26: usuwa składnię typów i wykonuje pozostały kod JavaScript.',
  },
  '/docs/guides/functions/': {
    en: 'Functions in Nurt programs: define, results and return, recursion, calls in expressions and in stage arguments, closures and the call of a function by name.',
    pl: 'Funkcje w programach Nurt: define, wyniki i return, rekurencja, wywołania w wyrażeniach i argumentach etapów, domknięcia i wywołanie funkcji po nazwie.',
  },
  '/docs/guides/interactive-shell/': {
    en: 'The interactive session of Nurt as the daily shell: startup file, aliases, functions, prompt, edit modes, history, fc and completion of program arguments.',
    pl: 'Sesja interaktywna Nurt jako codzienna powłoka: plik startowy, aliasy, funkcje, znak zachęty, tryby edycji, historia, fc i uzupełnianie argumentów.',
  },
  '/docs/specification/syntax-tree/': {
    pl: 'Drzewa składni Danaco Nurt: tekst programu staje się drzewem nurt-ast/1, a po powiązaniu z katalogiem drzewem nurt-bound/1; Nurt wykonuje drzewo, nie tekst.',
  },
};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
