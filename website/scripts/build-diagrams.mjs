// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/scripts/build-diagrams.mjs
// Responsibility:   Writes the diagrams of the site as static SVG files, one English and one Polish file for each diagram, into src/assets/diagrams/. The content of each diagram follows the documentation in docs/ and spec/; the labels of both languages stand next to each other so that the two files keep one drawing.
// Dependencies:     node:fs, node:path, website.scripts.diagrams.lib (run with --check, it writes nothing and fails when a file differs from the drawing)
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-09
// License:          see the LICENSE file or https://www.danaco-group.pl

import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Diagram, flow } from './diagrams/lib.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const outputDirectory = path.join(root, 'src/assets/diagrams');

/** Pick the string of the language: every label is written as [en, pl]. */
const pick = (locale) => (pair) => (locale === 'en' ? pair[0] : pair[1]);

/** A row of colour keys: a swatch and a label for each entry. */
function legend(d, y, entries, step) {
  entries.forEach(([tone, label], index) => {
    const x = 12 + index * step;
    d.box({ x, y, w: 14, h: 14, lines: [], tone });
    d.text(x + 20, y + 11, label, { kind: 's', maxWidth: step - 26 });
  });
}

const diagrams = {
  // The program of the home page as a pipeline of stages (docs/site/language.md, spec/stages.md).
  pipeline: (t, d) => {
    const stages = [
      { lines: [['find "/home/user/project" glob: "**/*.go"', 'c'], [t(['source: reads and produces records', 'źródło: odczytuje i tworzy rekordy']), 'm']], label: 'entry: path, name, size, modified, …' },
      { lines: [['filter size > 1mb and modified > ago(24h)', 'c'], [t(['transform: keeps the matching records', 'transformacja: zachowuje pasujące rekordy']), 'm']], label: 'entry' },
      { lines: [['sort size order: desc', 'c'], [t(['transform: orders by a field', 'transformacja: porządkuje według pola']), 'm']], label: 'entry' },
      { lines: [['first 20', 'c'], [t(['transform: keeps the first records', 'transformacja: zachowuje pierwsze rekordy']), 'm']], label: t(['records of the result', 'rekordy wyniku']) },
      { lines: [[t(['One modifying stage (optional)', 'Jeden etap zmieniający (opcjonalny)']), 'h'], [t(['remove, replace, move, run, …', 'remove, replace, move, run, …']), 'c']], tone: 'dash', label: t(['records of the effect', 'rekordy skutku']), dashArrow: true },
      { lines: [[t(['Stages after the effect (optional)', 'Etapy po skutku (opcjonalne)']), 'h'], ['assert, filter, select, first, last, skip,', 'm'], ['count, sort, group, lines, parse, split', 'm']], tone: 'dash', dashArrow: true },
      { lines: [[t(['verify (optional, the last stage)', 'verify (opcjonalny, ostatni etap)']), 'h'], [t(['a failure rolls the effect back', 'niepowodzenie wycofuje skutek']), 'm']], tone: 'dash' },
    ];
    // The report closes the flow; it is a stage of the executor, not of the program.
    const items = [...stages, { lines: [[t(['Report', 'Raport']), 'h'], [t(['nurt-report/1: text, JSON, Markdown', 'nurt-report/1: tekst, JSON, Markdown']), 'm']], tone: 'accent' }];
    items[6].label = t(['effect and result', 'skutek i wynik']);
    const bottom = flow(d, items, { y: 8, gap: 28 });
    return {
      height: bottom + 10,
      title: t(['A program as a pipeline of stages', 'Program jako potok etapów']),
      description: t([
        'The program find, filter, sort, first as a pipeline. The command find reads the file system and produces records of the kind entry with the fields path, name, size and modified. filter keeps the records that match a condition, sort orders them by a field and first keeps the first records; each stage passes its records to the next. After these stages a program may have one modifying stage, stages that read the records of its effect and a verify stage; the run ends with a report.',
        'Program find, filter, sort, first jako potok. Polecenie find odczytuje system plików i tworzy rekordy rodzaju entry z polami path, name, size i modified. filter zachowuje rekordy spełniające warunek, sort porządkuje je według pola, a first zachowuje pierwsze rekordy; każdy etap przekazuje swoje rekordy następnemu. Po tych etapach program może mieć jeden etap zmieniający, etapy odczytujące rekordy jego skutku oraz etap verify; wykonanie kończy się raportem.',
      ]),
    };
  },

  // The steps of an execution (docs/site/language.md, spec/stages.md, the engine page).
  'execution-steps': (t, d) => {
    const step = (number, name, description, tone) => ({ lines: [[`${number} · ${name}`, 'h'], [description, 'm']], tone });
    const items = [
      step(0, t(['parse', 'parsowanie']), t(['the text is corrected and parsed into a tree', 'tekst jest poprawiany i parsowany do drzewa']), 'muted'),
      step(1, t(['bind', 'wiązanie']), t(['the tree is bound to the catalog; static checks', 'drzewo jest wiązane z katalogiem; kontrole statyczne']), 'muted'),
      step(2, t(['read', 'odczyt']), t(['sources and transforms produce records', 'źródła i transformacje tworzą rekordy']), ''),
      step(3, t(['check', 'kontrola']), t(['checks before the effect (assert)', 'kontrole przed skutkiem (assert)']), 'muted'),
      step(4, t(['plan', 'plan']), t(['the effect stage computes its targets', 'etap skutku oblicza swoje cele']), ''),
      step(5, t(['apply', 'zastosowanie']), t(['the effect stage changes files in a trash transaction', 'etap skutku zmienia pliki w transakcji kosza']), 'accent'),
      step('5a', t(['after', 'po']), t(['stages after the effect read its records', 'etapy po skutku odczytują jego rekordy']), 'muted'),
      step(6, t(['verify', 'weryfikacja']), t(['the verify pipeline runs; a failure rolls back', 'potok verify; niepowodzenie wycofuje skutek']), 'pipe'),
      step(7, t(['report', 'raport']), t(['the change report is built', 'budowany jest raport skutku']), 'muted'),
    ];
    items[4].label = t(['preview: true ends here', 'preview: true kończy się tutaj']);
    items[5].label = t(['commit; a failure rolls back', 'zatwierdzenie; błąd wycofuje']);
    const bottom = flow(d, items, { y: 8, gap: 26 });
    const legendY = bottom + 18;
    legend(d, legendY, [['muted', t(['no change', 'bez zmian'])], ['', t(['reads only', 'odczyt'])], ['accent', t(['changes', 'zmiana'])], ['pipe', t(['rollback', 'wycofanie'])]], 94);
    return {
      height: legendY + 24,
      title: t(['The steps of an execution', 'Kroki wykonania programu']),
      description: t([
        'Nine steps in order: 0 parse, 1 bind, 2 read, 3 check, 4 plan, 5 apply, 5a after, 6 verify and 7 report. Steps 0, 1, 3, 5a and 7 change nothing, steps 2 and 4 only read, step 5 changes files in a trash transaction and step 6 rolls the effect back on failure. A preview ends after step 4.',
        'Dziewięć kroków po kolei: 0 parsowanie, 1 wiązanie, 2 odczyt, 3 kontrola, 4 plan, 5 zastosowanie, 5a po, 6 weryfikacja i 7 raport. Kroki 0, 1, 3, 5a i 7 niczego nie zmieniają, kroki 2 i 4 tylko odczytują, krok 5 zmienia pliki w transakcji kosza, a krok 6 wycofuje skutek przy niepowodzeniu. Podgląd kończy się po kroku 4.',
      ]),
    };
  },

  // Recording a change, undo and redo (docs/site/trash.md, spec/trash.md, the page trash-and-undo).
  'change-cycle': (t, d) => {
    const steps = [
      { lines: [[t(['1  The command declares every object it will change', '1  Polecenie deklaruje każdy obiekt, który zmieni']), 't']] },
      { lines: [[t(['2  The trash preserves their previous state', '2  Kosz zachowuje poprzedni stan obiektów']), 't']] },
      { lines: [[t(['3  The command applies the changes (atomic replace)', '3  Polecenie stosuje zmiany (atomowa zamiana)']), 't']] },
      { lines: [[t(['4  The executor commits the entry or rolls back', '4  Wykonawca zatwierdza wpis albo wycofuje']), 't']] },
    ];
    steps[3].lines[0][0] = t(['4  The executor commits the entry, or rolls back', '4  Wykonawca zatwierdza wpis albo wycofuje operację']);
    let y = flow(d, steps, { y: 8, gap: 14, arrowX: 24 });
    d.arrow(36, y, 36, y + 22);
    y += 22;
    const entry = d.box({ x: 12, y, w: 376, tone: 'accent', lines: [[t(['Trash entry with a number', 'Wpis kosza z numerem']), 'h'], [t(['previous content and the state after the operation', 'poprzednia zawartość i stan po operacji']), 'm'], [t(['history lists the entries and their states', 'history wyświetla wpisy i ich stany']), 'm']] });
    y = entry.bottom + 24;
    d.arrow(104, entry.bottom, 104, y);
    d.arrow(296, entry.bottom, 296, y);
    const undo = d.box({ x: 12, y, w: 184, lines: [['undo N', 'c'], [t(['compares each item with', 'porównuje każdy element z']), 'm'], [t(['the recorded state; a', 'zapisanym stanem;']), 'm'], [t(['changed file gives', 'zmieniony plik daje']), 'm'], ['E_LOG_CONFLICT', 'c']] });
    const redo = d.box({ x: 204, y, w: 184, h: undo.h, lines: [['redo', 'c'], [t(['reapplies an undone', 'stosuje ponownie cofniętą']), 'm'], [t(['operation; newer', 'operację; nowsze']), 'm'], [t(['changes give', 'zmiany dają']), 'm'], ['E_LOG_CONFLICT', 'c']] });
    d.arrow(104, undo.bottom, 104, undo.bottom + 22);
    const rollback = d.box({ x: 12, y: undo.bottom + 22, w: 376, tone: 'pipe', lines: [[t(['The rollback is a separate entry', 'Cofnięcie jest osobnym wpisem']), 'h'], [t(['it has its own number and keeps the current state,', 'ma własny numer i zachowuje bieżący stan,']), 'm'], [t(['so redo can reapply it', 'więc redo może je zastosować ponownie']), 'm']] });
    const states = rollback.bottom + 16;
    d.text(200, states + 12, t(['States: available, partial, expired, undone', 'Stany: available, partial, expired, undone']), { kind: 's', anchor: 'middle', maxWidth: 376 });
    return {
      height: states + 24,
      title: t(['Recording a change, undo and redo', 'Zapis zmiany, undo i redo']),
      description: t([
        'A modifying command declares its objects, the trash preserves their previous state, the command applies the changes and the executor commits the entry or rolls the operation back. The entry has a number and holds the previous content. undo compares every item with the recorded state and reports E_LOG_CONFLICT when a file changed; the rollback is a separate entry, so redo can reapply it and never overwrites newer changes. The states of an entry are available, partial, expired and undone.',
        'Polecenie zmieniające deklaruje swoje obiekty, kosz zachowuje ich poprzedni stan, polecenie stosuje zmiany, a wykonawca zatwierdza wpis albo wycofuje operację. Wpis ma numer i przechowuje poprzednią zawartość. undo porównuje każdy element z zapisanym stanem i zgłasza E_LOG_CONFLICT, gdy plik się zmienił; cofnięcie jest osobnym wpisem, więc redo może je zastosować ponownie i nigdy nie nadpisuje nowszych zmian. Stany wpisu to available, partial, expired i undone.',
      ]),
    };
  },

  // The nurt-rpc/1 session (docs/reference/serve-protocol.md, the page protocols).
  'serve-protocol': (t, d) => {
    const clientX = 70;
    const serverX = 306;
    const client = d.box({ x: 12, y: 8, w: 116, lines: [[t(['Host', 'Host']), 'h']] });
    d.box({ x: 228, y: 8, w: 156, lines: [['nurt serve --stdio', 'c']], tone: 'accent' });
    const top = client.bottom;
    let y = top + 46;
    const rows = [
      ['right', ['initialize', 'c'], t(['protocol nurt-rpc/1, capabilities', 'protocol nurt-rpc/1, capabilities'])],
      ['left', [t(['result', 'wynik']), 't'], t(['versions, features, groups, limits', 'wersje, funkcje, grupy, limity'])],
      ['right', ['run', 'c'], t(['request nurt-request/1', 'żądanie nurt-request/1'])],
      ['left-dash', ['nurt/event', 'c'], 'exec.started … exec.finished'],
      ['left', [t(['response', 'odpowiedź']), 't'], t(['nurt-response/1 with nurt-report/1', 'nurt-response/1 z nurt-report/1'])],
      ['right', ['cancel', 'c'], t(['request_id or job_id', 'request_id lub job_id'])],
      ['left', ['{cancelled: boolean}', 'c'], t(['the run gets -32002, E_CANCELLED', 'anulowane run: -32002, E_CANCELLED'])],
      ['right', ['shutdown', 'c'], ''],
      ['left', [t(['null, exit code 0', 'null, kod wyjścia 0']), 't'], t(['after the requests in flight', 'po żądaniach w toku'])],
    ];
    const spacing = 54;
    const lastY = y + (rows.length - 1) * spacing;
    d.rule(clientX, top, clientX, lastY + 14, { dash: true });
    d.rule(serverX, top, serverX, lastY + 14, { dash: true });
    rows.forEach(([direction, first, second], index) => {
      const rowY = y + index * spacing;
      const toServer = direction === 'right';
      const dash = direction === 'left-dash';
      if (toServer) d.arrow(clientX + 2, rowY, serverX - 2, rowY);
      else d.arrow(serverX - 2, rowY, clientX + 2, rowY, { dash });
      const hasSecond = second !== '';
      const middle = (clientX + serverX) / 2;
      d.text(middle, hasSecond ? rowY - 20 : rowY - 8, first[0], { kind: first[1], anchor: 'middle', maxWidth: 232 });
      if (hasSecond) d.text(middle, rowY - 6, second, { kind: 'm', anchor: 'middle', maxWidth: 232 });
    });
    const notes = lastY + 38;
    d.text(200, notes, t(['Framing: ndjson (default) or content-length.', 'Ramkowanie: ndjson (domyślne) albo content-length.']), { kind: 's', anchor: 'middle', maxWidth: 376 });
    d.text(200, notes + 16, t(['Before initialize every method but shutdown gets -32600.', 'Przed initialize metody poza shutdown dają -32600.']), { kind: 's', anchor: 'middle', maxWidth: 376 });
    return {
      height: notes + 28,
      title: t(['A session of the protocol nurt-rpc/1', 'Sesja protokołu nurt-rpc/1']),
      description: t([
        'The host starts nurt serve --stdio and sends initialize with the protocol nurt-rpc/1; the server answers with the versions, features, groups and limits. A run request produces nurt/event notifications from exec.started to exec.finished and then the response nurt-response/1 with the report nurt-report/1. A cancel request is answered with cancelled and the cancelled run with the error -32002 and E_CANCELLED. shutdown makes the server answer the requests in flight and exit with code 0. Framing is ndjson or content-length, and before initialize every other method except shutdown gets -32600.',
        'Host uruchamia nurt serve --stdio i wysyła initialize z protokołem nurt-rpc/1; serwer odpowiada wersjami, funkcjami, grupami i limitami. Żądanie run daje powiadomienia nurt/event od exec.started do exec.finished, a następnie odpowiedź nurt-response/1 z raportem nurt-report/1. Na żądanie cancel serwer odpowiada polem cancelled, a anulowane run kończy się błędem -32002 i E_CANCELLED. shutdown powoduje, że serwer odpowiada na żądania w toku i kończy działanie z kodem 0. Ramkowanie to ndjson albo content-length, a przed initialize każda inna metoda poza shutdown dostaje -32600.',
      ]),
    };
  },

  // The interfaces and the layers of the engine (the page architecture/overview).
  interfaces: (t, d) => {
    d.text(12, 18, t(['Entry points', 'Punkty wejścia']), { kind: 's' });
    const entries = [
      ['CLI', 'nurt-cli'],
      ['serve', 'nurt-rpc/1'],
      ['mcp', 'nurt-mcp'],
      ['libnurt', 'nurt-ffi'],
    ];
    const boxes = entries.map(([name, detail], index) => d.box({ x: 12 + index * 96, y: 26, w: 88, lines: [[name, 'h'], [detail, 'm']] }));
    const engineY = boxes[0].bottom + 26;
    boxes.forEach((box) => d.arrow(box.cx, box.bottom, box.cx, engineY));
    const engine = d.box({ x: 12, y: engineY, w: 376, tone: 'accent', lines: [[t(['Engine, nurt-core', 'Silnik, nurt-core']), 'h'], [t(['request nurt-request/1, response nurt-response/1', 'żądanie nurt-request/1, odpowiedź nurt-response/1']), 'm'], [t(['with the change report nurt-report/1', 'z raportem zmian nurt-report/1']), 'm']] });
    d.arrow(36, engine.bottom, 36, engine.bottom + 22);
    const layers = [
      { lines: [[t(['Language front end', 'Przód języka']), 'h'], ['nurt-syntax, nurt-correct', 'm']], label: t(['tree nurt-ast/1', 'drzewo nurt-ast/1']) },
      { lines: [[t(['Catalog, checker and planner', 'Katalog, kontrola i planowanie']), 'h'], ['nurt-catalog, nurt-bind, nurt-plan', 'm']], label: t(['bound tree nurt-bound/1 and plan', 'drzewo powiązane nurt-bound/1 i plan']) },
      { lines: [[t(['Executor and commands', 'Wykonawca i polecenia']), 'h'], ['nurt-exec, nurt-files, nurt-text, nurt-git, …', 'm']], label: t(['changes through the transaction', 'zmiany przez transakcję']) },
      { lines: [[t(['Trash and file system', 'Kosz i system plików']), 'h'], ['nurt-trash, nurt-space, nurt-fs', 'm']], label: t(['effects', 'skutki']) },
      { lines: [[t(['Report', 'Raport']), 'h'], ['nurt-report', 'm']], tone: 'muted' },
    ];
    const bottom = flow(d, layers, { y: engine.bottom + 22, gap: 24 });
    return {
      height: bottom + 10,
      title: t(['Entry points and layers of the engine', 'Punkty wejścia i warstwy silnika']),
      description: t([
        'Four entry points, the command line program nurt-cli, nurt serve with the protocol nurt-rpc/1, nurt mcp and the C library libnurt with nurt-ffi, call the same engine facade nurt-core, which takes a request nurt-request/1 and returns a response nurt-response/1 with the report nurt-report/1. A program passes through the language front end, the catalog, checker and planner, the executor with the commands, and the trash with the file system; the report describes the effects.',
        'Cztery punkty wejścia, program wiersza poleceń nurt-cli, nurt serve z protokołem nurt-rpc/1, nurt mcp i biblioteka C libnurt z nurt-ffi, wywołują tę samą fasadę silnika nurt-core, która przyjmuje żądanie nurt-request/1 i zwraca odpowiedź nurt-response/1 z raportem nurt-report/1. Program przechodzi przez przód języka, katalog z kontrolą i planowaniem, wykonawcę z poleceniami oraz kosz z systemem plików; raport opisuje skutki.',
      ]),
    };
  },

  // Verifying a downloaded release (SECURITY.md, the page supply-chain).
  'release-verification': (t, d) => {
    const items = [
      { lines: [[t(['Files of the release', 'Pliki wydania']), 'h'], [t(['program archive, checksums.txt, checksums.txt.asc', 'archiwum programu, checksums.txt, checksums.txt.asc']), 'm']] },
      { lines: [['gpg --import danaco-nurt.asc', 'c'], [t(['the public key of the release', 'klucz publiczny wydania']), 'm']] },
      { lines: [['gpg --verify checksums.txt.asc checksums.txt', 'c'], [t(['the output names the fingerprint of the primary key', 'wynik podaje odcisk klucza głównego']), 'm']], label: t(['valid signature', 'podpis poprawny']) },
      {
        tone: 'accent',
        lines: [
          [t(['Compare the fingerprint', 'Porównaj odcisk']), 'h'],
          [t(['releases 0.1.8 and later', 'wydania 0.1.8 i nowsze']), 'm'],
          ['F6F1 FF0D A87F DE26 E453  7B50 C54E D0C4 ED9C 0643', 'f'],
          [t(['releases 0.1.0 to 0.1.7', 'wydania 0.1.0–0.1.7']), 'm'],
          ['5BEC C5F4 067A 8392 8961  8DB7 65E3 E606 1204 E0FC', 'f'],
        ],
        label: t(['the fingerprint matches', 'odcisk się zgadza']),
      },
      { lines: [['sha256sum --check checksums.txt', 'c'], [t(['every archive against its SHA-256 digest', 'każde archiwum względem sumy SHA-256']), 'm']], label: t(['all digests match', 'wszystkie sumy się zgadzają']) },
      { lines: [[t(['Use the verified archive', 'Użyj zweryfikowanego archiwum']), 'h']], tone: 'muted' },
    ];
    const bottom = flow(d, items, { y: 8, gap: 24 });
    d.text(200, bottom + 20, t(['A failed check at any step: do not use the files.', 'Niepowodzenie dowolnej kontroli: nie używaj plików.']), { kind: 's', anchor: 'middle', maxWidth: 376 });
    return {
      height: bottom + 32,
      title: t(['Verifying a downloaded release', 'Weryfikacja pobranego wydania']),
      description: t([
        'Six steps. Take the program archive, checksums.txt and checksums.txt.asc of the release. Import the public key with gpg --import. Verify the signature with gpg --verify checksums.txt.asc checksums.txt. Compare the fingerprint of the primary key: releases 0.1.8 and later are signed with F6F1 FF0D A87F DE26 E453 7B50 C54E D0C4 ED9C 0643 and releases 0.1.0 to 0.1.7 with 5BEC C5F4 067A 8392 8961 8DB7 65E3 E606 1204 E0FC. Check the archives with sha256sum --check checksums.txt, then use the archive. A failed check at any step means that the files are not used.',
        'Sześć kroków. Weź archiwum programu, checksums.txt i checksums.txt.asc wydania. Zaimportuj klucz publiczny poleceniem gpg --import. Zweryfikuj podpis poleceniem gpg --verify checksums.txt.asc checksums.txt. Porównaj odcisk klucza głównego: wydania 0.1.8 i nowsze są podpisane kluczem F6F1 FF0D A87F DE26 E453 7B50 C54E D0C4 ED9C 0643, a wydania 0.1.0–0.1.7 kluczem 5BEC C5F4 067A 8392 8961 8DB7 65E3 E606 1204 E0FC. Sprawdź archiwa poleceniem sha256sum --check checksums.txt, a następnie użyj archiwum. Niepowodzenie dowolnej kontroli oznacza, że pliki nie są używane.',
      ]),
    };
  },

  // What install.sh does (website/public/install.sh).
  'install-flow': (t, d) => {
    const items = [
      { lines: [['install.sh', 'c'], [t(['detects the system and the architecture', 'rozpoznaje system i architekturę']), 'm']] },
      { lines: [[t(['Download checksums.txt', 'Pobranie checksums.txt']), 'h'], [t(['of the latest release or of NURT_VERSION', 'ostatniego wydania lub NURT_VERSION']), 'm']] },
      { lines: [[t(['Verify the signature (optional)', 'Weryfikacja podpisu (opcjonalna)']), 'h'], [t(['only with --public-key and gpg: checksums.txt.asc', 'tylko z --public-key i gpg: checksums.txt.asc']), 'm']], tone: 'dash' },
      { lines: [[t(['Download the archive of the target', 'Pobranie archiwum dla systemu']), 'h'], ['nurt-<version>-<target>.tar.gz', 'c']] },
      { lines: [[t(['Verify the SHA-256 digest', 'Sprawdzenie sumy SHA-256']), 'h'], [t(['of the archive against checksums.txt; a mismatch stops', 'archiwum względem checksums.txt; różnica przerywa']), 'm']], tone: 'accent' },
      { lines: [[t(['Install nurt', 'Instalacja nurt']), 'h'], [t(['into $HOME/.local/bin or --bin-dir', 'do $HOME/.local/bin lub --bin-dir']), 'm']] },
      { lines: [[t(['Create the links', 'Utworzenie dowiązań']), 'h'], ['sh, bash, pwsh, powershell, node, npm, npx', 'c']], tone: 'muted' },
    ];
    const bottom = flow(d, items, { y: 8, gap: 22 });
    return {
      height: bottom + 10,
      title: t(['The installation by install.sh', 'Instalacja przez install.sh']),
      description: t([
        'install.sh detects the system and the architecture, downloads checksums.txt of the release, verifies its signature checksums.txt.asc when a public key is given with --public-key and gpg is installed, downloads the archive of the target, verifies the SHA-256 digest of the archive against checksums.txt and stops on a mismatch, installs nurt into $HOME/.local/bin or the directory of --bin-dir, and creates the links sh, bash, pwsh, powershell, node, npm and npx unless --no-interpreter-links is given.',
        'install.sh rozpoznaje system i architekturę, pobiera checksums.txt wydania, weryfikuje jego podpis checksums.txt.asc, gdy kluczem publicznym podano --public-key i jest zainstalowany gpg, pobiera archiwum dla systemu, sprawdza sumę SHA-256 archiwum względem checksums.txt i przerywa przy różnicy, instaluje nurt w $HOME/.local/bin albo w katalogu z --bin-dir oraz tworzy dowiązania sh, bash, pwsh, powershell, node, npm i npx, chyba że podano --no-interpreter-links.',
      ]),
    };
  },

  // The precedence of the configuration (docs/site/configuration.md).
  'config-precedence': (t, d) => {
    const levels = [
      [t(['7  Parameters of the call', '7  Parametry wywołania']), '', 'accent'],
      [t(['6  Variables NURT_*', '6  Zmienne NURT_*']), 'NURT_SYNTAX, …', ''],
      [t(['5  File named by NURT_CONFIG', '5  Plik wskazany przez NURT_CONFIG']), '', ''],
      [t(['4  Project file', '4  Plik projektu']), '.nurt.toml', ''],
      [t(['3  User file', '3  Plik użytkownika']), '~/.config/nurt/nurt.toml', ''],
      [t(['2  System file', '2  Plik systemowy']), '/etc/nurt/nurt.toml', ''],
      [t(['1  Built-in defaults', '1  Wartości wbudowane']), '', 'muted'],
    ];
    let y = 8;
    levels.forEach(([label, detail, tone]) => {
      const box = d.box({ x: 12, y, w: 340, tone, align: 'start', lines: [[label, 't']] });
      if (detail) d.text(box.right - 12, box.cy + 4, detail, { kind: 's', anchor: 'end' });
      if (detail && Diagram.measure(label, 't') + Diagram.measure(detail, 's') > 316) Diagram.problems.push(`config-precedence: row too wide: ${label} ${detail}`);
      y = box.bottom + 8;
    });
    d.arrow(372, y - 14, 372, 14);
    d.text(200, y + 12, t(['Later levels override earlier ones. Paths: Linux.', 'Późniejsze poziomy zastępują wcześniejsze. Ścieżki: Linux.']), { kind: 's', anchor: 'middle', maxWidth: 376 });
    return {
      height: y + 24,
      title: t(['The precedence of the configuration', 'Pierwszeństwo konfiguracji']),
      description: t([
        'Seven levels, from the strongest: 7 the parameters of the call, 6 the variables NURT_*, 5 the file named by NURT_CONFIG, 4 the file .nurt.toml of the project, 3 the user file nurt.toml, 2 the system file nurt.toml and 1 the built-in defaults. A later level overrides an earlier one. The paths shown are those of Linux.',
        'Siedem poziomów, od najsilniejszego: 7 parametry wywołania, 6 zmienne NURT_*, 5 plik wskazany przez NURT_CONFIG, 4 plik .nurt.toml projektu, 3 plik użytkownika nurt.toml, 2 plik systemowy nurt.toml i 1 wartości wbudowane. Późniejszy poziom zastępuje wcześniejszy. Pokazane ścieżki dotyczą systemu Linux.',
      ]),
    };
  },
};

// With --check the files are not written: the script reports every file that differs from the drawing of the present script and ends with exit code 1.
const checkOnly = process.argv.includes('--check');
const stale = [];
if (!checkOnly) mkdirSync(outputDirectory, { recursive: true });
let written = 0;
for (const [name, draw] of Object.entries(diagrams)) {
  for (const locale of ['en', 'pl']) {
    const diagram = new Diagram(name);
    const { height, title, description } = draw(pick(locale), diagram);
    const file = path.join(outputDirectory, `${name}.${locale}.svg`);
    const text = diagram.render({ title, description, height, locale });
    if (checkOnly) {
      if (!existsSync(file) || readFileSync(file, 'utf8') !== text) stale.push(`src/assets/diagrams/${name}.${locale}.svg`);
    } else {
      writeFileSync(file, text);
    }
    written += 1;
  }
}
if (Diagram.problems.length > 0) {
  console.error([...new Set(Diagram.problems)].join('\n'));
  process.exit(1);
}
if (checkOnly) {
  if (stale.length > 0) {
    console.error(`check-diagrams: ${stale.length} of ${written} diagrams differ from the script; run "npm run diagrams":\n${stale.join('\n')}`);
    process.exit(1);
  }
  console.log(`check-diagrams: ${written} diagrams agree with the script`);
} else {
  console.log(`build-diagrams: ${written} files in src/assets/diagrams`);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
