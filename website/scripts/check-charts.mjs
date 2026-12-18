// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/scripts/check-charts.mjs
// Responsibility:   Checks that the charts of the site agree with the data of the repository: the files of src/generated/charts equal a fresh drawing from the present data, every chart of a page of dist/ carries the hash of the present data, has a title, a description and a table of its data, and every chart is used in both languages on the same pages. A chart drawn from older data, or a page built before the data changed, fails the check.
// Dependencies:     node:fs, node:path, website.scripts.charts.index
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-17
// License:          see the LICENSE file or https://www.danaco-group.pl

import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildCharts, outputDirectory } from './charts/index.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const dist = path.join(root, 'dist');
const problems = [];

// 1. The generated files equal a fresh drawing from the present data.
const fresh = buildCharts();
const expected = new Map(fresh.flatMap(({ name, locale, svg, meta }) => [[`${name}.${locale}.svg`, svg], [`${name}.${locale}.json`, meta]]));
const present = existsSync(outputDirectory) ? readdirSync(outputDirectory) : [];
for (const [file, text] of expected) {
  const location = path.join(outputDirectory, file);
  if (!existsSync(location)) {
    problems.push(`src/generated/charts/${file} is missing; run "npm run charts"`);
  } else if (readFileSync(location, 'utf8') !== text) {
    problems.push(`src/generated/charts/${file} was drawn from other data than the present data of the repository; run "npm run charts" and build the site again`);
  }
}
for (const file of present) {
  if (!expected.has(file)) problems.push(`src/generated/charts/${file} belongs to no chart; run "npm run charts"`);
}

// 2. The pages of dist/ carry the present charts.
const hashes = new Map(fresh.map(({ name, hash }) => [name, hash]));
const usage = { en: new Map(), pl: new Map() };
let pages = 0;
let figures = 0;

/** Visits every HTML page under the directory and checks the charts on it; reports problems through the list `problems`. */
function walk(directory) {
  for (const entry of readdirSync(directory)) {
    const location = path.join(directory, entry);
    if (statSync(location).isDirectory()) {
      walk(location);
    } else if (entry.endsWith('.html')) {
      inspect(location);
    }
  }
}

/** Checks the figures of the charts on one page: the hash of the data, the title, the description and the table of the data. */
function inspect(location) {
  const html = readFileSync(location, 'utf8');
  if (!html.includes('class="chart"')) return;
  pages += 1;
  const page = path.relative(dist, location);
  const locale = page.startsWith(`pl${path.sep}`) ? 'pl' : 'en';
  for (const match of html.matchAll(/<figure class="chart"([^>]*)>/g)) {
    figures += 1;
    const name = /data-chart="([^"]+)"/.exec(match[1])?.[1];
    const hash = /data-chart-hash="([^"]+)"/.exec(match[1])?.[1];
    const end = html.indexOf('</figure>', match.index);
    const block = html.slice(match.index, end);
    if (!name || !hashes.has(name)) {
      problems.push(`${page}: a chart named "${name}" is not defined`);
      continue;
    }
    usage[locale].set(name, [...(usage[locale].get(name) ?? []), page]);
    if (hash !== hashes.get(name)) {
      problems.push(`${page}: the chart ${name} was drawn from other data (${hash}) than the present data (${hashes.get(name)}); build the site again`);
    }
    for (const [needle, what] of [['role="img"', 'the role img'], ['<title', 'a title'], ['<desc', 'a description'], ['aria-labelledby', 'aria-labelledby'], ['viewBox="', 'a viewBox'], ['width="', 'a width'], ['<table', 'a table of the data'], ['<th', 'column headings']]) {
      if (!block.includes(needle)) problems.push(`${page}: the chart ${name} has no ${what}`);
    }
  }
}

if (!existsSync(dist)) {
  problems.push('dist/ does not exist; run "npm run build" first');
} else {
  walk(dist);
}

// 3. Every chart is used, and the two languages use the same charts on the same pages.
if (existsSync(dist)) {
  for (const name of hashes.keys()) {
    for (const locale of ['en', 'pl']) {
      if (!usage[locale].has(name)) problems.push(`the chart ${name} is not used on any ${locale === 'en' ? 'English' : 'Polish'} page`);
    }
  }
  for (const [name, list] of usage.en) {
    const english = [...list].sort();
    const polish = (usage.pl.get(name) ?? []).map((page) => page.replace(/^pl[\\/]/, '')).sort();
    if (JSON.stringify(english) !== JSON.stringify(polish)) {
      problems.push(`the chart ${name} stands on other pages in the two languages (${english.join(', ')} and ${polish.join(', ')})`);
    }
  }
}

if (problems.length > 0) {
  console.error(problems.map((problem) => `check-charts: ${problem}`).join('\n'));
  process.exit(1);
}
console.log(`check-charts: ${fresh.length} charts agree with the data of the repository; ${figures} figures on ${pages} pages`);

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
