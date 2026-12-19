// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/scripts/charts/definitions.mjs
// Responsibility:   The charts of the site: for each chart the reader of its data (sources.mjs) and the drawing in both languages, with the title, the description for screen readers, the caption and the table of the data, together with the plates of the brand of brand-definitions.mjs. A chart holds no number of its own; every value comes from a file of the repository.
// Dependencies:     website.scripts.charts.svg, website.scripts.charts.sources, website.scripts.charts.brand-definitions
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-17
// License:          see the LICENSE file or https://www.danaco-group.pl

import { brandCharts } from './brand-definitions.mjs';
import { horizontalBars } from './svg.mjs';
import { readBenchmark, readCatalog, readCrateGraph, readErrors, readReleases, readRuns, readTargets } from './sources.mjs';

/** Formats a number by the grouping of the language. */
const number = (value, locale) => new Intl.NumberFormat(locale === 'en' ? 'en-GB' : 'pl-PL').format(value);

/** Joins items as a list of words: "a, b and c". */
const sentence = (items, locale) => {
  const word = locale === 'en' ? 'and' : 'i';
  if (items.length <= 1) return items.join('');
  return `${items.slice(0, -1).join(', ')} ${word} ${items[items.length - 1]}`;
};

/** The sum of the three platform counts of a record. */
const platformSum = (record) => record.linux + record.windows + record.cross;

/** The localized strings of the data table and the caption shared by every chart. */
export const interfaceText = {
  data: { en: 'Data table', pl: 'Tabela danych' },
  source: { en: 'Source', pl: 'Źródło' },
};

/** Draws the commands of each group of the catalog as bars, the core group in its own colour; returns the parts of the chart. */
function drawCommandGroups(canvas, data, t, locale) {
  const groups = [...data.groups].sort((a, b) => b.commands - a.commands || a.name.localeCompare(b.name));
  const rows = groups.map((group) => ({ label: group.name, segments: [{ value: group.commands, tone: group.name === 'core' ? 's1' : 's2' }] }));
  const legendBottom = canvas.legend(2, [
    { tone: 's1', label: t(['core, always available to the model', 'rdzeń, zawsze dostępny dla modelu']) },
    { tone: 's2', label: t(['optional groups, described on request', 'grupy opcjonalne, opisywane na żądanie']) },
  ]);
  const bottom = horizontalBars(canvas, rows, { y: legendBottom + 10, labelWidth: 104, max: groups[0].commands });
  const top = groups.slice(0, 3).map((group) => `${group.name} ${group.commands}`);
  return {
    height: bottom + 4,
    title: t(['Commands in each group of the catalog', 'Polecenia w grupach katalogu']),
    caption: t([`${number(data.total, locale)} commands in ${groups.length} groups.`, `${number(data.total, locale)} poleceń w ${groups.length} grupach.`]),
    description: t([
      `A bar chart of the ${number(data.total, locale)} commands of the catalog in ${groups.length} groups, from the largest: ${sentence(top, locale)}. The core group is drawn in the accent colour, the optional groups are hatched.`,
      `Wykres słupkowy ${number(data.total, locale)} poleceń katalogu w ${groups.length} grupach, od największej: ${sentence(top, locale)}. Grupa rdzenia ma kolor akcentu, grupy opcjonalne są kreskowane.`,
    ]),
    table: {
      columns: t([['Group', 'Commands', 'Kind'], ['Grupa', 'Polecenia', 'Rodzaj']]),
      rows: groups.map((group) => [group.name, number(group.commands, locale), group.name === 'core' ? t(['core', 'rdzeń']) : t(['optional', 'opcjonalna'])]),
    },
  };
}

/** The labels of the domains of the benchmark in the language of the page. */
function benchmarkLabels(t) {
  return {
    search: t(['Search', 'Wyszukiwanie']),
    'multi-edit': t(['Multi-edit', 'Wiele plików']),
    'single-edit': t(['Single edit', 'Jeden plik']),
    structured: t(['Structured', 'Formaty']),
    code: t(['Code', 'Kod']),
    programs: t(['Programs', 'Programy']),
    background: t(['Background', 'Zadania w tle']),
    system: t(['System', 'System']),
    archives: t(['Archives', 'Archiwa']),
    git: 'Git',
    admin: t(['Administration', 'Administracja']),
    provoke: t(['Provocations', 'Prowokacje']),
  };
}

/** Draws the bar of the published and the held-out tasks at the top of the benchmark chart; returns the y under it. */
function drawBenchmarkSplit(canvas, t, locale, published, held) {
  const barX = 4;
  const barWidth = canvas.width - 8;
  const publishedWidth = (published / (published + held)) * barWidth;
  canvas.text(4, 12, t(['Published and held out', 'Opublikowane i kontrolne']), { kind: 'h' });
  canvas.track(barX, 20, barWidth, 16);
  canvas.bar(barX, 20, publishedWidth, 16, 's1');
  canvas.bar(barX + publishedWidth, 20, barWidth - publishedWidth, 16, 's4');
  canvas.text(barX, 54, t([`${number(published, locale)} published`, `${number(published, locale)} opublikowanych`]), { kind: 'm', maxWidth: 170 });
  canvas.text(barX + barWidth, 54, t([`${number(held, locale)} held out`, `${number(held, locale)} w zbiorze kontrolnym`]), { kind: 'm', anchor: 'end', maxWidth: 170 });
  return 60;
}

/** The table of the data of the benchmark chart: the tasks of each domain by platform and split. */
function benchmarkTable(data, t, locale) {
  const platforms = ['linux', 'windows', 'cross'];
  return {
    columns: t([['Domain', 'Linux', 'Windows', 'Cross-system', 'Published', 'Held out', 'Total'], ['Dziedzina', 'Linux', 'Windows', 'Międzysystemowe', 'Opublikowane', 'Kontrolne', 'Razem']]),
    rows: data.domains.map((domain) => [
      `${String(domain.id).padStart(2, '0')} ${domain.slug}`,
      ...platforms.map((platform) => number(domain.public[platform] + domain.held[platform], locale)),
      number(platformSum(domain.public), locale),
      number(platformSum(domain.held), locale),
      number(platformSum(domain.public) + platformSum(domain.held), locale),
    ]),
  };
}

/** Draws the tasks of the benchmark: the split into published and held-out tasks and a stacked bar of the platforms for each domain. */
function drawBenchmarkTasks(canvas, data, t, locale) {
  const labels = benchmarkLabels(t);
  const published = data.domains.reduce((acc, domain) => acc + platformSum(domain.public), 0);
  const held = data.domains.reduce((acc, domain) => acc + platformSum(domain.held), 0);
  const total = published + held;
  const splitBottom = drawBenchmarkSplit(canvas, t, locale, published, held);
  canvas.text(4, splitBottom + 24, t(['Tasks by domain and platform', 'Zadania według dziedziny i systemu']), { kind: 'h' });
  const legendBottom = canvas.legend(splitBottom + 34, [
    { tone: 's1', label: 'Linux' },
    { tone: 's2', label: 'Windows' },
    { tone: 's3', label: t(['cross-system', 'międzysystemowe']) },
  ]);
  const rows = data.domains.map((domain) => ({
    label: labels[domain.slug] ?? domain.slug,
    segments: ['linux', 'windows', 'cross'].map((platform, index) => ({ value: domain.public[platform] + domain.held[platform], tone: ['s1', 's2', 's3'][index] })),
  }));
  const widest = Math.max(...rows.map((row) => row.segments.reduce((acc, segment) => acc + segment.value, 0)));
  const bottom = horizontalBars(canvas, rows, { y: legendBottom + 8, labelWidth: 112, max: widest });
  return {
    height: bottom + 4,
    title: t(['The tasks of the benchmark', 'Zadania benchmarku']),
    caption: t([`${number(total, locale)} tasks in ${data.domains.length} domains.`, `${number(total, locale)} zadań w ${data.domains.length} dziedzinach.`]),
    description: t([
      `${number(total, locale)} benchmark tasks: ${number(published, locale)} published and ${number(held, locale)} held out. A stacked bar for each of the ${data.domains.length} domains shows its tasks for Linux, for Windows and for all three systems; the table lists the numbers.`,
      `${number(total, locale)} zadań benchmarku: ${number(published, locale)} opublikowanych i ${number(held, locale)} w zbiorze kontrolnym. Słupek dla każdej z ${data.domains.length} dziedzin pokazuje jej zadania dla Linuksa, dla Windows i dla wszystkich trzech systemów; tabela podaje liczby.`,
    ]),
    table: benchmarkTable(data, t, locale),
  };
}

/** Draws the crates of each architecture layer, the highest layer first; returns the parts of the chart. */
function drawCrateLayers(canvas, data, t, locale) {
  const names = {
    contract: t(['contract', 'kontrakt']),
    foundation: t(['foundation', 'fundament']),
    base: t(['base', 'baza']),
    library: t(['library', 'biblioteka']),
    component: t(['component', 'komponent']),
    host: 'host',
    interface: t(['interface', 'interfejs']),
    tool: t(['tool', 'narzędzia']),
  };
  const layers = [...data.layers].reverse().map((layer) => ({ ...layer, name: names[layer.name] ?? layer.name }));
  canvas.text(4, 12, t(['highest layer: entry points and tools', 'najwyższa warstwa: punkty wejścia i narzędzia']), { kind: 'm', maxWidth: 352 });
  const rows = layers.map((layer) => ({ label: layer.name, segments: [{ value: layer.crates, tone: 's1' }] }));
  const bottom = horizontalBars(canvas, rows, { y: 24, labelWidth: 96, rowHeight: 24, barHeight: 16, max: Math.max(...layers.map((layer) => layer.crates)), labelKind: 'v' });
  canvas.text(4, bottom + 14, t(['lowest layer: the frozen contracts', 'najniższa warstwa: zamrożone kontrakty']), { kind: 'm', maxWidth: 352 });
  const crates = layers.reduce((acc, layer) => acc + layer.crates, 0);
  const listed = sentence(layers.map((layer) => `${layer.name} ${layer.crates}`), locale);
  return {
    height: bottom + 22,
    title: t(['Crates in each architecture layer', 'Moduły w warstwach architektury']),
    caption: t([
      `${crates} crates in ${layers.length} layers; a crate depends only on its own layer and the layers below it.`,
      `${crates} modułów w ${layers.length} warstwach; moduł zależy tylko od własnej warstwy i warstw niższych.`,
    ]),
    description: t([
      `${crates} crates in ${layers.length} layers, from the highest: ${listed}. A crate depends only on crates of its own layer or a lower one.`,
      `${crates} modułów w ${layers.length} warstwach, od najwyższej: ${listed}. Moduł zależy tylko od modułów własnej warstwy lub niższej.`,
    ]),
    table: { columns: t([['Layer', 'Crates'], ['Warstwa', 'Moduły']]), rows: layers.map((layer) => [layer.name, number(layer.crates, locale)]) },
  };
}

/** Classifies the effect of a step of the execution from the text of spec/errors.md: rollback, change or none. */
function stepEffect(effect) {
  if (/roll/.test(effect)) return 'rollback';
  return /^the change/.test(effect) ? 'change' : 'none';
}

/** Draws the error codes that can occur in each step of the execution; returns the parts of the chart. */
function drawErrorSteps(canvas, data, t, locale) {
  const tones = { none: 's2', change: 's1', rollback: 's3' };
  const effectNames = { none: t(['none', 'brak']), change: t(['change', 'zmiana']), rollback: t(['rollback', 'wycofanie']) };
  const legendBottom = canvas.legend(2, [
    { tone: 's2', label: t(['changes nothing', 'nic nie zmienia']) },
    { tone: 's1', label: t(['applies the change', 'stosuje zmianę']) },
    { tone: 's3', label: t(['may roll the change back', 'może wycofać zmianę']) },
  ]);
  const rows = data.steps.map((step) => ({ label: `${step.stage} ${step.name}`, segments: [{ value: step.codes, tone: tones[stepEffect(step.effect)] }] }));
  const bottom = horizontalBars(canvas, rows, { y: legendBottom + 10, labelWidth: 84, max: Math.max(...data.steps.map((step) => step.codes)), labelKind: 'v' });
  const busiest = [...data.steps].sort((a, b) => b.codes - a.codes)[0];
  return {
    height: bottom + 4,
    title: t(['Error codes by the step of the execution', 'Kody błędów według kroku wykonania']),
    caption: t([
      `${data.codeCount} codes; a code that occurs in several steps is counted in each of them.`,
      `${data.codeCount} kodów; kod występujący w kilku krokach jest liczony w każdym z nich.`,
    ]),
    description: t([
      `The number of error codes that can occur in each of the ${data.steps.length} steps of an execution, from 0 parse to 7 report. Most codes, ${busiest.codes}, occur in step ${busiest.stage} ${busiest.name}. The language has ${data.codeCount} codes in all.`,
      `Liczba kodów błędów, które mogą wystąpić w każdym z ${data.steps.length} kroków wykonania, od 0 parse do 7 report. Najwięcej kodów, ${busiest.codes}, występuje w kroku ${busiest.stage} ${busiest.name}. Język ma w sumie ${data.codeCount} kodów.`,
    ]),
    table: {
      columns: t([['Step', 'Name', 'Codes', 'Effect'], ['Krok', 'Nazwa', 'Kody', 'Skutek']]),
      rows: data.steps.map((step) => [step.stage, step.name, number(step.codes, locale), effectNames[stepEffect(step.effect)]]),
    },
  };
}

/** The number of entries of a release of the changelog. */
const entriesOf = (release) => release.added + release.changed + release.fixed + release.other;

/** Draws the entries of the changelog of each release, the newest first, stacked by heading; returns the parts of the chart. */
function drawReleaseChanges(canvas, data, t, locale) {
  const releases = [...data.releases].reverse();
  const legendBottom = canvas.legend(2, [
    { tone: 's1', label: t(['added', 'nowe']) },
    { tone: 's2', label: t(['changed', 'zmienione']) },
    { tone: 's3', label: t(['fixed', 'poprawione']) },
    { tone: 's4', label: t(['other', 'inne']) },
  ]);
  const rows = releases.map((release) => ({
    label: `${release.version} · ${release.date.slice(5)}`,
    segments: [
      { value: release.added, tone: 's1' },
      { value: release.changed, tone: 's2' },
      { value: release.fixed, tone: 's3' },
      { value: release.other, tone: 's4' },
    ],
  }));
  const bottom = horizontalBars(canvas, rows, { y: legendBottom + 10, labelWidth: 108, valueWidth: 40, max: Math.max(...releases.map(entriesOf)), labelKind: 'v' });
  const biggest = [...releases].sort((a, b) => entriesOf(b) - entriesOf(a))[0];
  const [first, last] = [data.releases[0], releases[0]];
  return {
    height: bottom + 4,
    title: t(['Entries of the changelog in each release', 'Wpisy dziennika zmian w każdym wydaniu']),
    caption: t([
      `Releases ${first.version} to ${data.limit}; the number of entries under Added, Changed, Fixed and the other headings of CHANGELOG.md.`,
      `Wydania od ${first.version} do ${data.limit}; liczba wpisów pod nagłówkami Added, Changed, Fixed i pozostałymi w CHANGELOG.md.`,
    ]),
    description: t([
      `${releases.length} releases from ${first.version} of ${first.date} to ${last.version} of ${last.date}, newest first, with the number of changelog entries of each. The largest release is ${biggest.version} with ${number(entriesOf(biggest), locale)} entries.`,
      `${releases.length} wydań od ${first.version} z ${first.date} do ${last.version} z ${last.date}, od najnowszego, z liczbą wpisów dziennika zmian w każdym. Największe jest wydanie ${biggest.version}, które ma ${number(entriesOf(biggest), locale)} wpisów.`,
    ]),
    table: {
      columns: t([['Version', 'Date', 'Added', 'Changed', 'Fixed', 'Other', 'Total'], ['Wersja', 'Data', 'Nowe', 'Zmienione', 'Poprawione', 'Inne', 'Razem']]),
      rows: releases.map((release) => [release.version, release.date, ...[release.added, release.changed, release.fixed, release.other, entriesOf(release)].map((value) => number(value, locale))]),
    },
  };
}

/** Draws the matrix of the systems and architectures with the formats of their release archives; returns the parts of the chart. */
function drawReleaseTargets(canvas, data, t) {
  const names = { 'linux-gnu': 'Linux, glibc', 'linux-musl': 'Linux, musl', macos: 'macOS', windows: 'Windows' };
  const labelWidth = 92;
  const columnWidth = (canvas.width - labelWidth - 12) / 2;
  const columns = [['x86_64', 'x86-64'], ['aarch64', 'aarch64']];
  columns.forEach(([, heading], index) => canvas.text(labelWidth + 8 + index * (columnWidth + 4) + columnWidth / 2, 14, heading, { kind: 'h', anchor: 'middle' }));
  let y = 24;
  for (const system of data.systems) {
    canvas.text(labelWidth, y + 24, names[system.id], { kind: 't', anchor: 'end', maxWidth: labelWidth });
    columns.forEach(([architecture], index) => {
      const x = labelWidth + 8 + index * (columnWidth + 4);
      canvas.box(x, y, columnWidth, 36, { tone: 'accent' });
      canvas.tick(x + 16, y + 18);
      canvas.text(x + 30, y + 22, system.formats[architecture].join(', '), { kind: 'm', maxWidth: columnWidth - 36 });
    });
    y += 42;
  }
  const listed = data.systems.map((system) => `${names[system.id]} ${system.formats.x86_64.join(t([' and ', ' i ']))}`).join('; ');
  return {
    height: y + 2,
    title: t(['Release archives by system and architecture', 'Archiwa wydania według systemu i architektury']),
    caption: t([
      'The formats of the archives that each release publishes for every system and architecture.',
      'Formaty archiwów, które każde wydanie publikuje dla każdego systemu i architektury.',
    ]),
    description: t([
      `A matrix of ${data.systems.length} systems by 2 architectures. Every cell has an archive: ${listed}.`,
      `Macierz ${data.systems.length} systemów i 2 architektur. Każda komórka ma archiwum: ${listed}.`,
    ]),
    table: {
      columns: ['System', 'x86-64', 'aarch64'],
      rows: data.systems.map((system) => [names[system.id], system.formats.x86_64.join(', '), system.formats.aarch64.join(', ')]),
    },
  };
}

/** Draws one bar for each recorded run with its passed, failed and skipped share; returns the y under the last bar. */
function drawRunBars(canvas, runs, t, locale, top) {
  const barX = 4;
  const barWidth = canvas.width - 8;
  let y = top;
  for (const run of runs) {
    const total = run.passed + run.failed + run.skipped;
    canvas.text(barX, y + 10, t([run.label.en, run.label.pl]), { kind: 't', maxWidth: 190 });
    canvas.text(barX + barWidth, y + 10, `${number(run.passed, locale)} / ${number(total, locale)}`, { kind: 'v', anchor: 'end', maxWidth: 150 });
    canvas.track(barX, y + 16, barWidth, 12);
    let x = barX;
    for (const [value, tone] of [[run.passed, 's4'], [run.failed, 's5'], [run.skipped, 's3']]) {
      if (value <= 0) continue;
      const width = Math.max(2, (value / total) * barWidth);
      canvas.bar(x, y + 16, width, 12, tone);
      x += width;
    }
    y += 40;
  }
  return y;
}

/** Draws the runs recorded for a release as the shares of passed, failed and skipped tests or scenarios; returns the parts of the chart. */
function drawMeasuredRuns(canvas, data, t, locale) {
  const legendBottom = canvas.legend(2, [
    { tone: 's4', label: t(['passed', 'zaliczone']) },
    { tone: 's5', label: t(['failed', 'niezaliczone']) },
    { tone: 's3', label: t(['skipped', 'pominięte']) },
  ]);
  const bottom = drawRunBars(canvas, data.runs, t, locale, legendBottom + 10);
  const failed = data.runs.filter((run) => run.failed > 0);
  const withFailure = sentence(failed.map((run) => `${run.label.en} (${run.failed} failed)`), 'en');
  const withFailurePl = sentence(failed.map((run) => `${run.label.pl} (niezaliczone: ${run.failed})`), 'pl');
  return {
    height: bottom,
    title: t([`Recorded runs of version ${data.version}`, `Zapisane przebiegi wersji ${data.version}`]),
    caption: t([data.note.en, data.note.pl]),
    description: t([
      `${data.runs.length} recorded runs of version ${data.version}, each as the share of passed, failed and skipped tests or scenarios. ${failed.length === 0 ? 'No run has a failure.' : `Runs with a failure: ${withFailure}.`}`,
      `${data.runs.length} zapisanych przebiegów wersji ${data.version}, każdy jako udział testów lub scenariuszy zaliczonych, niezaliczonych i pominiętych. ${failed.length === 0 ? 'Żaden przebieg nie ma niepowodzeń.' : `Przebiegi z niepowodzeniem: ${withFailurePl}.`}`,
    ]),
    table: {
      columns: t([['Run', 'Platform', 'Passed', 'Failed', 'Skipped'], ['Przebieg', 'Platforma', 'Zaliczone', 'Niezaliczone', 'Pominięte']]),
      rows: data.runs.map((run) => [t([run.label.en, run.label.pl]), t([run.platform.en, run.platform.pl]), number(run.passed, locale), number(run.failed, locale), number(run.skipped, locale)]),
    },
  };
}

/** The charts: the files of the repository each one reads, the reader of the data and the drawing. */
export const charts = {
  'command-groups': { sources: ['catalog/_index.toml', 'catalog/*.toml'], load: readCatalog, draw: drawCommandGroups },
  'benchmark-tasks': { sources: ['bench/tasks/*/*.json', 'bench/tasks/holdout.json'], load: readBenchmark, draw: drawBenchmarkTasks },
  'crate-layers': { sources: ['tables/crate-graph.toml'], load: readCrateGraph, draw: drawCrateLayers },
  'error-steps': { sources: ['spec/errors.md'], load: readErrors, draw: drawErrorSteps },
  'release-changes': { sources: ['CHANGELOG.md', 'website/config/site.ts'], load: readReleases, draw: drawReleaseChanges },
  'release-targets': { sources: ['packaging/README.md'], load: readTargets, draw: drawReleaseTargets },
  'measured-runs': { sources: ['website/src/data/measured-runs.json'], load: readRuns, draw: drawMeasuredRuns },
  ...brandCharts,
};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
