// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/src/data/facts.ts
// Responsibility:   The numbers the site quotes: counted from the repository at build time or measured in a recorded run, each with a short label (for a measurement the version, the platform and the date). Pages use the Fact component, so that a number is written in one place only.
// Dependencies:     node:fs, website.config.site
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import path from 'node:path';
import type { Locale } from '../../config/i18n';

export type FactId =
  | 'commands'
  | 'coreCommands'
  | 'optionalGroups'
  | 'crates'
  | 'specFiles'
  | 'tests'
  | 'gitComparisons'
  | 'scenarios'
  | 'platforms'
  | 'license'
  | 'trainingPairs'
  | 'benchTasks'
  | 'toolFormats'
  | 'integrationExamples'
  | 'repositoryLines'
  | 'rustLines'
  | 'rustFiles'
  | 'grammars'
  | 'documentFormats';

export interface Fact {
  readonly value: string;
  readonly label: Record<Locale, string>;
  readonly source: Record<Locale, string>;
  readonly href?: string;
  readonly kind: 'counted' | 'measured' | 'stated';
}

// The build runs in the website directory, so the repository is its parent; a module URL points into the bundle and cannot be used.
const repositoryRoot = path.resolve(process.cwd(), '..');

// Counts the entries of the directory that satisfy the predicate.
function countEntries(directory: string, predicate: (name: string) => boolean): number {
  const location = path.join(repositoryRoot, directory);
  if (!existsSync(location)) {
    throw new Error(`facts: directory not found: ${directory} (the build must run in the website directory)`);
  }
  return readdirSync(location).filter(predicate).length;
}

const commandPages = countEntries('docs/commands', (name) => name.endsWith('.md') && name !== 'README.md' && name !== '_template.md');
const crateDirectories = countEntries('crates', (name) => !name.startsWith('.'));
const specificationFiles = countEntries('spec', (name) => name.endsWith('.md'));

// Reads the JSON file of the repository.
function readJson(file: string): Record<string, unknown> {
  const location = path.join(repositoryRoot, file);
  if (!existsSync(location)) {
    throw new Error(`facts: file not found: ${file} (the build must run in the website directory)`);
  }
  return JSON.parse(readFileSync(location, 'utf8')) as Record<string, unknown>;
}

// The catalog index lists one file for the core commands and one for each optional group.
const catalogIndex = readFileSync(path.join(repositoryRoot, 'catalog/_index.toml'), 'utf8');
const coreCommandCount = Number(/\[\[file\]\]\s*name = "core"[\s\S]*?commands = (\d+)/.exec(catalogIndex)?.[1]);
const catalogFiles = (catalogIndex.match(/^\[\[file\]\]/gm) ?? []).length;
if (!Number.isFinite(coreCommandCount) || catalogFiles < 2) {
  throw new Error('facts: catalog/_index.toml has no core entry or no optional group');
}

const taskDomains = readdirSync(path.join(repositoryRoot, 'bench/tasks')).filter((name) => /^\d\d-/.test(name));
const publicTasks = taskDomains.reduce((sum, domain) => sum + countEntries(`bench/tasks/${domain}`, (name) => name.endsWith('.json')), 0);
const heldOutTasks = (readJson('bench/tasks/holdout.json').tasks as unknown[]).length;
const trainingPairs = (readJson('website/training/manifest.json').pairs as { accepted: number }).accepted;
const toolFormats = countEntries('website/training/tools/en', (name) => name.endsWith('.json'));
const integrationExamples = readdirSync(path.join(repositoryRoot, 'integrations/examples')).filter(
  (name) => name !== 'tests' && statSync(path.join(repositoryRoot, 'integrations/examples', name)).isDirectory(),
).length;

// The grammars of the syntax analysis of source code: one dependency of the code crate for each.
const codeManifest = readFileSync(path.join(repositoryRoot, 'crates/nurt-code/Cargo.toml'), 'utf8');
const grammarCount = (codeManifest.match(/^tree-sitter-[a-z0-9-]+\s*=/gm) ?? []).length;

const format = (value: number): string => value.toLocaleString('en-GB');

export const facts: Record<FactId, Fact> = {
  commands: {
    value: String(commandPages),
    kind: 'counted',
    label: { en: 'commands in the catalog', pl: 'poleceń w katalogu' },
    source: { en: 'one page per command in docs/commands', pl: 'jedna strona na polecenie w docs/commands' },
    href: '/docs/commands/',
  },
  coreCommands: {
    value: String(coreCommandCount),
    kind: 'counted',
    label: { en: 'core commands', pl: 'poleceń rdzenia' },
    source: { en: 'the core entry of catalog/_index.toml', pl: 'wpis core w catalog/_index.toml' },
    href: '/docs/guide/',
  },
  optionalGroups: {
    value: String(catalogFiles - 1),
    kind: 'counted',
    label: { en: 'optional command groups', pl: 'opcjonalnych grup poleceń' },
    source: { en: 'the other entries of catalog/_index.toml', pl: 'pozostałe wpisy w catalog/_index.toml' },
    href: '/docs/guide/',
  },
  crates: {
    value: String(crateDirectories),
    kind: 'counted',
    label: { en: 'crates in the workspace', pl: 'modułów w workspace Cargo' },
    source: { en: 'directories of crates/', pl: 'katalogi w crates/' },
    href: '/architecture/crates/',
  },
  specFiles: {
    value: String(specificationFiles),
    kind: 'counted',
    label: { en: 'specification documents', pl: 'dokumentów specyfikacji' },
    source: { en: 'files of spec/', pl: 'pliki w spec/' },
    href: '/docs/specification/',
  },
  tests: {
    value: format(20114),
    kind: 'measured',
    label: { en: 'tests passed in the workspace run', pl: 'testów zaliczonych w przebiegu przestrzeni roboczej' },
    source: { en: 'version 0.1.13, Linux, release check of 18 December 2026', pl: 'wersja 0.1.13, Linux, kontrola wydania z 18 grudnia 2026' },
    href: '/quality/testing/',
  },
  gitComparisons: {
    value: '778',
    kind: 'measured',
    label: { en: 'comparisons with git agree', pl: 'zgodnych porównań z Git' },
    source: { en: 'nurt-git-difftest, version 0.1.9', pl: 'nurt-git-difftest, wersja 0.1.9' },
    href: '/quality/conformance/',
  },
  scenarios: {
    value: '19',
    kind: 'measured',
    label: { en: 'end-to-end scenarios passed on a clean system', pl: 'scenariuszy kompleksowych zaliczonych na czystym systemie' },
    source: { en: 'release archive, version 0.1.9, Debian 13', pl: 'archiwum wydania, wersja 0.1.9, Debian 13' },
    href: '/quality/testing/',
  },
  platforms: {
    value: '3',
    kind: 'stated',
    label: { en: 'operating systems, one executable each', pl: 'systemy operacyjne, po jednym pliku wykonywalnym' },
    source: { en: 'Linux, Windows and macOS', pl: 'Linux, Windows i macOS' },
    href: '/product/platforms/',
  },
  trainingPairs: {
    value: format(trainingPairs),
    kind: 'counted',
    label: { en: 'training pairs checked by the engine', pl: 'par treningowych sprawdzonych przez silnik' },
    source: { en: 'training packages, version 0.1.2', pl: 'pakiety treningowe, wersja 0.1.2' },
    href: '/ai/training-packages/',
  },
  benchTasks: {
    value: format(publicTasks + heldOutTasks),
    kind: 'counted',
    label: { en: 'tasks in the benchmark, in 12 domains', pl: 'zadań w benchmarku, w 12 dziedzinach' },
    source: { en: `${publicTasks} public, ${heldOutTasks} held out`, pl: `${publicTasks} publicznych, ${heldOutTasks} w zbiorze kontrolnym` },
    href: '/ai/benchmark/',
  },
  toolFormats: {
    value: String(toolFormats),
    kind: 'counted',
    label: { en: 'formats of the tool definition', pl: 'formatów definicji narzędzia' },
    source: { en: 'nurt schema tool, English and Polish', pl: 'nurt schema tool, po angielsku i po polsku' },
    href: '/ai/model-labs/',
  },
  integrationExamples: {
    value: String(integrationExamples),
    kind: 'counted',
    label: { en: 'integration examples for SDKs and agent frameworks', pl: 'przykładów integracji z SDK i frameworkami agentowymi' },
    source: { en: 'integrations/examples', pl: 'integrations/examples' },
    href: '/ai/agent-engines/',
  },
  repositoryLines: {
    value: format(2234081),
    kind: 'measured',
    label: { en: 'lines of code and comments in the repository', pl: 'wierszy kodu i komentarzy w repozytorium' },
    source: { en: 'tokei 15.0 without blank lines, 14,652 files, tag v0.1.13, 19 December 2026', pl: 'tokei 15.0 bez pustych wierszy, 14 652 plików, tag v0.1.13, 19 grudnia 2026' },
    href: '/architecture/crates/',
  },
  rustLines: {
    value: format(1185644),
    kind: 'measured',
    label: { en: 'lines of Rust code', pl: 'wierszy kodu w języku Rust' },
    source: { en: 'tokei 15.0 without comments and blank lines, tag v0.1.13, 19 December 2026', pl: 'tokei 15.0 bez komentarzy i pustych wierszy, tag v0.1.13, 19 grudnia 2026' },
    href: '/architecture/crates/',
  },
  rustFiles: {
    value: format(3520),
    kind: 'measured',
    label: { en: 'files of Rust code', pl: 'plików z kodem w języku Rust' },
    source: { en: 'tokei 15.0, tag v0.1.13, 19 December 2026', pl: 'tokei 15.0, tag v0.1.13, 19 grudnia 2026' },
    href: '/architecture/crates/',
  },
  grammars: {
    value: String(grammarCount),
    kind: 'counted',
    label: { en: 'grammars of the syntax analysis of source code', pl: 'gramatyk analizy składniowej kodu źródłowego' },
    source: { en: 'dependencies of crates/nurt-code', pl: 'zależności crates/nurt-code' },
    href: '/docs/guides/refactoring/',
  },
  documentFormats: {
    value: '11',
    kind: 'stated',
    label: { en: 'formats of structured documents', pl: 'formatów dokumentów strukturalnych' },
    source: { en: 'guide on documents, docs/guides/documents.md', pl: 'przewodnik po dokumentach, docs/guides/documents.md' },
    href: '/docs/guides/documents/',
  },
  license: {
    value: 'Apache-2.0',
    kind: 'stated',
    label: { en: 'license of the code', pl: 'licencja kodu' },
    source: { en: 'LICENSE and NOTICE in the repository', pl: 'LICENSE i NOTICE w repozytorium' },
    href: '/project/license/',
  },
};

// The figures that the prose of the data modules quotes, so that a number written in a sentence follows the repository at every build.
export const commandCount = facts.commands.value;
export const commandGroupCount = String(catalogFiles);

// Replaces the placeholders {commands} and {commandGroups} of a text of the interface dictionaries, which have no access to the repository.
export function fillFacts(text: string): string {
  return text.replaceAll('{commands}', commandCount).replaceAll('{commandGroups}', commandGroupCount);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
