// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/src/data/section-pages/pl.ts
// Responsibility:   The Polish content of the landing pages of the sections. Every statement summarises a page of the section; figures that the build counts come from website.src.data.facts.
// Dependencies:     website.src.data.facts, website.src.data.section-pages.types
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

import { commandCount, commandGroupCount } from '../facts';
import type { SectionPagesContent } from './types';

export const sectionPagesPl: SectionPagesContent = {
  common: { indexEyebrow: 'Wszystkie strony', indexTitle: 'Każda strona tego działu' },

  product: {
    program: {
      eyebrow: 'Produkt',
      title: 'Powłoka poleceń z walidacją programów i wycofywaniem zmian',
      lead: `Danaco Nurt łączy w jednym pliku wykonywalnym ${commandCount} poleceń do operacji na plikach, tekście, danych strukturalnych, kodzie źródłowym, repozytoriach Git, procesach i konfiguracji systemów Linux, Windows i macOS.`,
      points: [
        { title: 'Walidacja przed wykonaniem', text: 'Nurt weryfikuje nazwy poleceń, parametry i typy wartości przed wprowadzeniem jakichkolwiek zmian. Komunikat błędu zawiera kod, lokalizację w programie i proponowaną poprawkę.' },
        { title: 'Wycofywanie zmian', text: 'Każda modyfikacja plików jest rejestrowana w dzienniku operacji. Polecenie history wyświetla wykonane operacje, undo przywraca stan sprzed wybranej operacji, a redo ponownie ją stosuje.' },
        { title: 'Raport z każdej zmiany', text: 'Po każdym wykonaniu Nurt zwraca raport zmian w formacie tekstowym, JSON lub Markdown, zgodny z opublikowanym schematem.' },
        { title: 'Bez narzędzi zewnętrznych', text: 'Obsługa Git, archiwów, HTTP, dokumentów i administracji systemem jest wbudowana w program. Nurt nie wymaga instalacji git, curl, unzip ani innych narzędzi.' },
      ],
      programs: [
        {
          title: 'nurt: 20 największych plików Go zmienionych w ciągu ostatniej doby',
          code: 'find "/home/user/project" glob: "**/*.go"\n  |> filter size > 1mb and modified > ago(24h)\n  |> sort size order: desc\n  |> first 20',
          caption: 'find zwraca rekordy z polami size i modified, dlatego filter i sort odwołują się do nich po nazwie, bez parsowania tekstu.',
        },
        {
          title: 'nurt: zamiana, która podaje oczekiwaną liczbę plików',
          code: 'search /oldName\\(/ "/srv/app/src" glob: "**/*.go"\n  |> assert paths: 12\n  |> replace "newName("',
          caption: 'Jeżeli search nie znajdzie dokładnie 12 plików, program kończy się błędem E_ASSERT, a replace nie wprowadza żadnych zmian.',
        },
        {
          title: 'nurt: przegląd dziennika i cofnięcie operacji',
          code: 'history limit: 5\nundo 18',
          caption: 'history wyświetla pięć ostatnich operacji, a undo 18 przywraca stan plików sprzed operacji 18.',
        },
      ],
    },
    numbers: { eyebrow: 'W liczbach', title: 'Zakres funkcjonalny w jednym pliku wykonywalnym' },
    map: {
      eyebrow: 'Polecenia',
      title: 'Polecenia według obszarów zastosowań',
      lead: `${commandCount} poleceń w ${commandGroupCount} grupach. Każde polecenie ma w dokumentacji stronę z opisem parametrów i przykładami.`,
      action: 'Wszystkie możliwości',
      cells: [
        { icon: 'folder-tree', title: 'Pliki i katalogi', code: 'list find info read lines write copy move remove rename create attributes', note: 'Każda zmiana, łącznie z usunięciem pliku, jest rejestrowana w dzienniku i może zostać wycofana.' },
        { icon: 'file-pen', title: 'Tekst', code: 'search replace insert edit diff patch hash convert', note: 'Wyszukiwanie i zamiana tekstu, wyrażeń regularnych i wzorców składniowych; edit wprowadza zestaw zmian w pliku atomowo.' },
        { icon: 'table', title: 'Rekordy', code: 'filter select sort first last skip count group summarize distinct', note: 'Filtrowanie, sortowanie, grupowanie i agregacja wyników dowolnego polecenia, na przykład find lub processes.' },
        { icon: 'braces', title: 'Dane strukturalne', code: 'set query sql', note: 'Odczyt i modyfikacja plików JSON, YAML, TOML, XML, INI i CSV według ścieżki klucza z zachowaniem formatowania, filtry jq oraz zapytania SQL do baz SQLite.' },
        { icon: 'file-code', title: 'Kod źródłowy', code: 'code.symbols code.definition code.references code.rename', note: 'Trzynaście poleceń do analizy kodu: wykaz symboli, wyszukiwanie definicji i odwołań oraz zmiana nazw z uwzględnieniem składni języka.' },
        { icon: 'git-branch', title: 'Kontrola wersji', code: 'git.status git.diff git.commit git.rebase git.push', note: 'Dwadzieścia trzy polecenia Git wbudowane w program, bez zależności od zainstalowanego klienta git.' },
        { icon: 'archive', title: 'Archiwa', code: 'archive.list archive.extract archive.create compress decompress', note: 'Tworzenie, przeglądanie i rozpakowywanie archiwów oraz kompresja i dekompresja plików.' },
        { icon: 'globe', title: 'Sieć', code: 'http.request http.download network.ping network.resolve', note: 'Pobrany plik może zostać wycofany; żądanie modyfikujące stan serwera jest w raporcie oznaczone jako nieodwracalne.' },
        { icon: 'activity', title: 'Procesy', code: 'run jobs retry stop processes ports suspend resume', note: 'run uruchamia program bez pośrednictwa powłoki systemowej; długotrwały proces przechodzi do pracy w tle.' },
        { icon: 'server', title: 'Administracja systemem', code: 'services start restart enable disable windows.cim', note: 'Trzydzieści cztery polecenia do zarządzania usługami, kontami, grupami, montowaniami, dyskami, zaporą, trasami, DNS i czasem systemowym.' },
        { icon: 'calendar', title: 'Harmonogramy', code: 'schedule.create schedule.list schedule.run schedule.history', note: 'Jedna składnia dla cron, timerów systemd, launchd i Harmonogramu zadań Windows.' },
      ],
    },
    audiences: {
      eyebrow: 'Zastosowania',
      title: 'Dla administratorów, zespołów DevOps i platform AI',
      panels: [
        {
          icon: 'terminal',
          title: 'Administratorzy i programiści',
          points: ['Błędne wykonanie remove lub replace można wycofać jednym poleceniem.', 'Program z błędem nie jest wykonywany i nie modyfikuje żadnego pliku.', 'Siedem typowych scenariuszy z gotowymi programami.'],
          action: 'Przykłady zastosowań',
          path: '/product/use-cases/',
        },
        {
          icon: 'bot',
          title: 'Agenci AI i platformy agentowe',
          points: ['Integracja przez Model Context Protocol, serwer JSON-RPC lub bibliotekę C.', 'Każde wywołanie zwraca raport zmian w formacie JSON.', 'Przed wykonaniem host otrzymuje wykaz ścieżek, adresów sieciowych i programów, których dotyczy program agenta.'],
          action: 'Nurt dla agentów AI',
          path: '/product/ai-agents/',
        },
        {
          icon: 'route',
          title: 'Migracja z bash i PowerShell',
          points: ['Dokumentacja wskazuje odpowiedniki poleceń i konstrukcji obu powłok w Nurt.', 'nurt migrate konwertuje warunki, pętle, funkcje i parametry skryptów.', 'Zestawienie odpowiedników poleceń i ściągawki dla każdej platformy.'],
          action: 'Migracja',
          path: '/product/migration/',
        },
      ],
    },
  },

  ai: {
    numbers: { eyebrow: 'Zasoby', title: 'Definicje narzędzia, dane treningowe i benchmark' },
    audiences: {
      eyebrow: 'Odbiorcy',
      title: 'Dla laboratoriów AI i twórców platform agentowych',
      lead: 'Danaco Nurt zastępuje modelowi zestaw narzędzi powłoki jednym narzędziem. Nurt waliduje program, wykonuje go, rejestruje zmiany w dzienniku i zwraca raport.',
      panels: [
        {
          icon: 'cpu',
          title: 'Dla laboratoriów modeli',
          text: 'Zasoby dla zespołów trenujących i oceniających modele.',
          points: ['Definicja narzędzia w ośmiu formatach, w języku angielskim i polskim.', 'Niezmienne kody błędów z lokalizacją i proponowaną poprawką.', 'Pięć pakietów treningowych zweryfikowanych przez Nurt oraz zbiór kontrolny zadań.', 'Wersjonowane interfejsy, zgodne między wydaniami.'],
          action: 'Dla laboratoriów modeli',
          path: '/ai/model-labs/',
        },
        {
          icon: 'bot',
          title: 'Dla silników agentów',
          text: 'Zasoby dla twórców agentów i platform agentowych.',
          points: ['Cztery metody integracji z jednolitym formatem żądań i odpowiedzi.', 'Obsługa sesji, powiadomień o postępie i przerywania wykonania.', 'Kontrola programu przed wykonaniem, praca wielu agentów i wykonanie zdalne.', 'Przykłady integracji i akcja GitHub Actions instalująca Nurt.'],
          action: 'Dla silników agentów',
          path: '/ai/agent-engines/',
        },
      ],
    },
    call: {
      eyebrow: 'Przebieg wywołania',
      title: 'Wywołanie narzędzia w czterech krokach',
      lead: 'Przebieg jest identyczny dla każdej metody integracji.',
      steps: [
        { index: '1', name: 'check', text: 'Nurt analizuje program i weryfikuje go z definicjami poleceń. Błąd zwraca kod, lokalizację w programie i proponowaną poprawkę.', effect: 'bez zmian' },
        { index: '2', name: 'run', text: 'Nurt wykonuje program. Ten sam program działa w systemach Linux, Windows i macOS.', effect: 'zmiana', change: true },
        { index: '3', name: 'report', text: 'Wykonanie zwraca raport nurt-report/1 w formacie tekstowym, JSON, Markdown lub skróconym; obszerny wynik jest dzielony na strony, a next zwraca kolejną.', effect: 'bez zmian' },
        { index: '4', name: 'undo', text: 'Zmiany plików są rejestrowane w dzienniku: błędną operację modelu wskazuje history, a undo ją wycofuje.', effect: 'wycofanie' },
      ],
    },
    routes: {
      eyebrow: 'Integracja',
      title: 'Cztery metody integracji',
      lead: 'Każda metoda przyjmuje żądanie nurt-request/1 i zwraca odpowiedź nurt-response/1 z raportem zmian nurt-report/1.',
      table: {
        columns: ['Metoda', 'Uruchomienie', 'Zastosowanie'],
        rows: [
          ['Wywołanie programu', '`nurt exec "<program>"`', 'host uruchamia osobny proces dla każdego wywołania'],
          ['Serwer Model Context Protocol', '`nurt mcp` lub `nurt mcp --http <address>`', 'uruchamiany przez klienta MCP; integracja nie wymaga własnego kodu'],
          ['Serwer JSON-RPC', '`nurt serve --stdio`', 'platformy z własną pętlą agenta; jeden proces na sesję lub projekt'],
          ['Interfejs C i biblioteki językowe', '`libnurt`, `nurt.h` oraz `bindings/`', 'walidacja i analiza programów w procesie programu nadrzędnego; biblioteki dla języków Python, TypeScript, Go, Java i .NET'],
        ],
      },
    },
    data: {
      eyebrow: 'Trenowanie i ocena',
      title: 'Pakiety treningowe i benchmark zadań',
      panels: [
        {
          icon: 'database',
          title: 'Pakiety treningowe',
          points: ['pairs: 1457 zweryfikowanych par zadanie–program oraz 629 programów odrzuconych z kodem błędu.', 'chat i tool-calls: zweryfikowane pary w formie rozmów, 1309 treningowych i 148 walidacyjnych.', 'tools: definicja narzędzia w 8 formatach i 2 językach.', 'corpus: 251 dokumentów dokumentacji i specyfikacji.'],
          action: 'Pakiety treningowe',
          path: '/ai/training-packages/',
        },
        {
          icon: 'gauge',
          title: 'Benchmark zadań',
          points: ['nurt-bench porównuje skuteczność agentów AI korzystających z Danaco Nurt, bash i PowerShell 7.', '720 zadań w 12 dziedzinach: 648 publicznych i 72 w zbiorze kontrolnym.', 'Wynik każdego zadania jest weryfikowany automatycznie.', 'Protokół i polecenia do przeprowadzenia oceny na własnych modelach.'],
          action: 'Benchmark',
          path: '/ai/benchmark/',
        },
      ],
    },
  },

  quality: {
    numbers: { eyebrow: 'Wyniki', title: 'Wyniki testów i pomiarów' },
    checks: {
      eyebrow: 'Zakres kontroli',
      title: 'Te same kontrole przed każdym wydaniem',
      lead: 'Kontrola wydania obejmuje formatowanie i analizę statyczną kodu, budowanie i testy projektu w systemach Linux i Windows, dokumentację oraz zależności; procesy ciągłej integracji repozytorium definiują te same kontrole, łącznie z systemem macOS i pomiarem pokrycia kodu testami.',
      action: 'Pełna mapa kontroli',
      table: {
        columns: ['Kontrola', 'Przedmiot kontroli', 'Wynik'],
        rows: [
          ['Testy jednostkowe i integracyjne', 'działanie modułów i poleceń zgodnie ze specyfikacją', '20 114 zaliczonych (wersja 0.1.13, Linux, kontrola wydania z 18 grudnia 2026)'],
          ['Testy porównawcze z Git', 'polecenia `git.*` dają ten sam stan repozytorium co `git`, a ich wycofanie przywraca stan początkowy', '778 z 778 zgodnych (wersja 0.1.9)'],
          ['Scenariusze na czystym systemie', 'działanie archiwów wydania w minimalnej instalacji Debian 13', '19 z 19 scenariuszy dla systemu Linux zaliczonych, 3 pominięte jako wymagające systemu Windows; archiwum `gnu` (wersja 0.1.9)'],
          ['Pokrycie kodu', 'udział wierszy kodu wykonywanych przez testy', 'wymagane 80 procent dla całego projektu i 90 procent dla sześciu modułów krytycznych'],
          ['Analiza statyczna i formatowanie', 'formatowanie kodu, ostrzeżenia kompilatora i clippy', '`fmt` bez zmian; `clippy -D warnings` bez ostrzeżeń w systemie Linux (wersja 0.1.9)'],
          ['Polityka zależności', 'licencje, źródła i znane podatności bibliotek zewnętrznych', 'zaliczona, bez uwag (wersja 0.1.9)'],
          ['Testy pakietów', 'poprawność instalatorów, pakietów i manifestów', '277 testów skryptów wydania zaliczonych, 1 pominięty (wersja 0.1.9)'],
        ],
      },
    },
    areas: {
      eyebrow: 'Zakres',
      title: 'Obszary zapewnienia jakości',
      cells: [
        { slug: 'testing', icon: 'flask-conical', title: 'Testowanie', note: 'Zestawy testów, obsługiwane platformy, testy odbiorcze na czystych systemach i nietypowych woluminach.' },
        { slug: 'conformance', icon: 'check-check', title: 'Zgodność', note: 'Porównanie z Git, specyfikacja języka i testy zgodności bibliotek.' },
        { slug: 'performance', icon: 'gauge', title: 'Wydajność', note: 'Wydajność wyszukiwania i zamiany, koszt zachowywania poprzedniej zawartości w koszu, limity wykonania i testy skali.' },
        { slug: 'reliability', icon: 'hard-drive', title: 'Niezawodność', note: 'Gwarancje kosza po awarii i przy zapełnionym dysku oraz operacje oznaczane jako nieodwracalne.' },
        { slug: 'security', icon: 'shield-check', title: 'Bezpieczeństwo', note: 'Model bezpieczeństwa, ochrona ścieżek systemowych, zgłaszanie podatności i kontrole w ciągłej integracji.' },
        { slug: 'supply-chain', icon: 'package-check', title: 'Łańcuch dostaw i wydania', note: 'Polityka zależności, proces budowy i podpisywania wydań oraz weryfikacja sum kontrolnych i podpisów.' },
        { slug: 'engineering-standards', icon: 'list-checks', title: 'Standardy inżynierskie', note: 'Standardy kodu, konwencja commitów, nagłówki licencyjne i automatyczne kontrole zgodności.' },
      ],
    },
  },

  architecture: {
    flow: {
      eyebrow: 'Przetwarzanie',
      title: 'Wykonanie programu w dziewięciu krokach',
      lead: 'Nurt analizuje tekst programu, weryfikuje go z definicjami poleceń, tworzy plan wykonania, wykonuje polecenia, rejestruje zmiany w dzienniku i generuje raport.',
      action: 'Silnik, krok po kroku',
      steps: [
        { index: '0', name: 'parse', text: 'Korekta drobnych błędów zapisu i analiza składniowa tekstu programu.', effect: 'brak' },
        { index: '1', name: 'bind', text: 'Weryfikacja poleceń, parametrów i typów z definicjami poleceń.', effect: 'brak' },
        { index: '2', name: 'read', text: 'Polecenia źródłowe i przekształcające zwracają rekordy.', effect: 'tylko odczyt' },
        { index: '3', name: 'check', text: 'Warunki assert sprawdzane przed wprowadzeniem zmian.', effect: 'brak' },
        { index: '4', name: 'plan', text: 'Polecenie modyfikujące wyznacza zbiór zmian; w tym miejscu kończy się tryb preview.', effect: 'tylko odczyt' },
        { index: '5', name: 'apply', text: 'Zmiany są wprowadzane w transakcji kosza, po zachowaniu poprzedniej zawartości plików.', effect: 'zmiana', change: true },
        { index: '5a', name: 'after', text: 'Kolejne polecenia odczytują rekordy opisujące wprowadzone zmiany.', effect: 'brak' },
        { index: '6', name: 'verify', text: 'Weryfikacja verify; niepowodzenie powoduje automatyczne wycofanie zmian.', effect: 'wycofanie' },
        { index: '7', name: 'report', text: 'Generowanie raportu zmian.', effect: 'brak' },
      ],
    },
    entries: {
      eyebrow: 'Interfejsy',
      title: 'Pięć interfejsów, jeden silnik',
      lead: 'Interfejsy nie implementują języka samodzielnie: każde żądanie, niezależnie od interfejsu, ma postać dokumentu nurt-request/1 i jest wykonywane przez ten sam silnik.',
      items: [
        { command: 'nurt exec', name: 'Program wiersza poleceń', note: 'Plik wykonywalny nurt i jego interfejs w języku Rust.' },
        { command: 'nurt mcp', name: 'Serwer Model Context Protocol', note: 'Narzędzia i zasoby MCP oraz definicje narzędzia nurt.' },
        { command: 'nurt serve', name: 'Serwer JSON-RPC', note: 'Protokół nurt-rpc/1 dla platform z własną pętlą agenta.' },
        { command: 'nurt lsp', name: 'Serwer języka', note: 'Diagnostyka, podpowiedzi i formatowanie plików .nurt w edytorach.' },
        { command: 'libnurt', name: 'Interfejs C i biblioteki językowe', note: 'ABI języka C, nagłówek nurt.h oraz biblioteki dla języków Go, Node.js, .NET, Java i Python.' },
      ],
      core: { name: 'Engine · nurt-core', text: 'Każdy interfejs korzysta z tego samego komponentu Engine z modułu nurt-core.' },
    },
    layers: {
      eyebrow: 'Struktura kodu',
      title: 'Warstwy architektury i moduły',
      lead: 'Danaco Nurt jest zorganizowany jako przestrzeń robocza Cargo. Dozwolone zależności między modułami (crates) określa plik tables/crate-graph.toml, a test automatyczny odrzuca każdą zależność, której ten plik nie dopuszcza.',
      action: 'Wszystkie moduły z opisami',
      table: {
        columns: ['Warstwa', 'Odpowiedzialność', 'Moduły'],
        rows: [
          ['Analiza języka', 'analiza leksykalna i składniowa trzech wariantów zapisu, formatowanie kanoniczne, korekta zapisu, pomoc i migracja skryptów powłoki', '`nurt-syntax` `nurt-correct` `nurt-help` `nurt-migrate`'],
          ['Definicje, walidacja i planowanie', 'rejestr definicji poleceń, walidacja programu i planowanie wykonania', '`nurt-catalog` `nurt-bind` `nurt-plan`'],
          ['Wykonanie', 'strumieniowe wykonywanie potoków poleceń', '`nurt-exec`'],
          ['Kosz i system plików', 'kosz zmian, zarządzanie jego miejscem i obsługa systemu plików dla każdej platformy', '`nurt-trash` `nurt-space` `nurt-fs`'],
          ['Raport', 'model raportu zmian i jego formaty wyjściowe', '`nurt-report`'],
          ['Silnik i usługa', 'komponent Engine i usługa działająca w tle', '`nurt-core` `nurt-service`'],
          ['Program wiersza poleceń', 'plik wykonywalny `nurt` i jego interfejs w języku Rust', '`nurt-cli` `nurt`'],
          ['Serwer Model Context Protocol', 'narzędzia i zasoby MCP oraz definicje narzędzia `nurt`', '`nurt-mcp` `nurt-tooldef`'],
          ['Serwer języka', 'diagnostyka, podpowiedzi i formatowanie plików `.nurt`', '`nurt-langserver`'],
          ['Interfejs C i biblioteki językowe', 'ABI języka C i moduł natywny Node.js', '`nurt-ffi` `nurt-node`'],
        ],
      },
    },
  },

  design: {
    idea: {
      eyebrow: 'Idea',
      title: 'Wstecz w srebrze, naprzód w złocie',
      lead: 'Znak składa się z dwóch identycznych szewronów. Złoty szewron to srebrny obrócony o 180 stopni, więc oba są jednym rysunkiem użytym dwa razy.',
      imageAlt: 'Znak Danaco Nurt: srebrny szewron wskazujący wstecz i złoty szewron wskazujący naprzód.',
      imageCaption: 'Render znaku według zatwierdzonej identyfikacji wizualnej.',
      action: 'Projekt wizualny Nurt',
      points: [
        { title: 'Srebro: krok wstecz', text: 'Lewy szewron jest srebrny i wskazuje wstecz: cofnięcie.' },
        { title: 'Złoto: krok naprzód', text: 'Prawy szewron jest złoty i wskazuje naprzód: zmiana.' },
        { title: 'Odstęp', text: 'Odstęp między równoległymi ramionami szewronów wynosi 5,5 jednostki, czyli połowę grubości kreski równej 11 jednostkom.' },
        { title: 'Jeden kąt', text: 'Ramiona obu szewronów mają nachylenie 3 : 4 (36,87 stopnia); ten sam kąt mają wszystkie linie ukośne w identyfikacji wizualnej.' },
      ],
    },
    colours: {
      eyebrow: 'Kolor',
      title: 'Paleta sześciu kolorów',
      lead: 'Każdy kolor ma jedno przypisane zastosowanie. Na graficie srebro ma kontrast 14,9 : 1, a złoto 8,1 : 1.',
      action: 'Znak, kolor i krój pisma',
      swatches: [
        { name: 'Grafit', value: '#0B0C0E', role: 'tło główne' },
        { name: 'Srebro', value: '#DDE1E6', role: 'krok wstecz' },
        { name: 'Złoto', value: '#C9A15A', role: 'krok naprzód' },
        { name: 'Atrament', value: '#2B2F36', role: 'atrament na jasnym tle' },
        { name: 'Złoto głębokie', value: '#A3722A', role: 'złoto na jasnym tle, znaki i linie' },
        { name: 'Papier', value: '#F6F7F8', role: 'tło jasne' },
      ],
    },
    type: {
      eyebrow: 'Krój pisma',
      title: 'Typografia',
      lead: 'Nazwa jest złożona krojem Geist, geometrycznym krojem bezszeryfowym na licencji SIL Open Font License: Danaco w odmianie 400, Nurt w odmianie 700.',
      mono: 'find "/home/user/app" |> first 5',
      note: 'Geist Mono jest krojem terminala i kodu.',
    },
    files: {
      eyebrow: 'Identyfikacja wizualna',
      title: 'Od koncepcji do plików końcowych',
      panels: [
        { icon: 'eye', title: 'Projekt wizualny Nurt', text: 'Nazwa, znak z dwóch szewronów, geometria, typografia, tła i zastosowanie identyfikacji w produkcie.', action: 'Czytaj', path: '/design/overview/' },
        { icon: 'sliders-horizontal', title: 'Znak, kolor i krój pisma', text: 'Konstrukcja znaku na siatce 96 x 96 jednostek, rysunki dla małych rozmiarów, paleta kolorów z kontrastem i krój pisma.', action: 'Czytaj', path: '/design/mark-and-colour/' },
        { icon: 'download', title: 'Pliki identyfikacji', text: 'Księga identyfikacji oraz pliki wektorowe i rastrowe znaku do pobrania.', action: 'Otwórz', path: '/design/identity/' },
      ],
    },
  },

  project: {
    release: {
      eyebrow: 'Bieżące wydanie',
      title: 'Wersja 0.1.13',
      version: '0.1.13',
      date: '18 grudnia 2026',
      text: 'Poprawki cofania, zapisu do plików specjalnych i kosza; nurt doctor zgłasza każdy nieznany klucz konfiguracji, each z parallel: N zachowuje wszystkie zmiany, a aktualizacja Wasmtime do wersji 51.0.2 usuwa trzy podatności RUSTSEC. Pełna kontrola wydania jest wykonywana raz dla każdego wydania.',
      actions: [
        { label: 'Wydania', path: '/project/releases/' },
        { label: 'Stan bieżący', path: '/project/status/' },
      ],
      timeline: [
        { label: '2026-12-18', title: 'Wersja 0.1.13', text: 'Poprawki cofania, zapisu do plików specjalnych i kosza, zgłaszanie nieznanych kluczy konfiguracji przez nurt doctor, zachowanie wszystkich zmian w each z parallel: N oraz Wasmtime 51.0.2.' },
        { label: '2026-12-16', title: 'Wersja 0.1.12', text: 'Budowa i podpis archiwów dla systemów Linux i Windows na maszynie wydania, zastępowanie interpreterów przez instalator dla Windows wyłącznie na wyraźne żądanie oraz czytelniejsze ekrany instalatora.' },
        { label: '2026-12-15', title: 'Wersja 0.1.11', text: 'Zatwierdzenie erase, bezpieczne rozpakowywanie archiwów, rekord każdego programu w each, błędy składni przy validate: warn oraz pierwsze archiwa dla macOS; razem ze zmianami wersji 0.1.10.' },
      ],
    },
    numbers: { eyebrow: 'Repozytorium', title: 'Projekt w liczbach' },
    systems: {
      eyebrow: 'Platformy',
      title: 'Linux, Windows i macOS',
      lead: 'nurt w systemach Linux i macOS, nurt.exe w Windows. Plik wykonywalny nie wymaga żadnych bibliotek ani środowisk uruchomieniowych poza systemem operacyjnym.',
      table: {
        columns: ['System', 'Architektury', 'Archiwa wydania 0.1.13'],
        rows: [
          ['Linux', 'x86-64, aarch64', 'glibc i statyczne musl'],
          ['Windows', 'x86-64, aarch64', 'MSVC, jako archiwum i jako kreator instalacji'],
          ['macOS', 'x86-64, aarch64', 'archiwum, od wersji 0.1.11'],
        ],
      },
    },
    pages: {
      eyebrow: 'Projekt',
      title: 'Wydania, współpraca i licencja',
      groups: [
        { title: 'Wydania', slugs: ['releases', 'status', 'versioning'] },
        { title: 'Współpraca i wsparcie', slugs: ['contributing', 'support'] },
        { title: 'Licencja i zespół', slugs: ['license', 'about'] },
      ],
    },
  },
};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
