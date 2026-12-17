// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/scripts/build-charts.mjs
// Responsibility:   Draws the charts of the site from the data of the repository (the command catalog, the benchmark tasks, the crate graph, the error codes, the changelog, the release targets and the recorded runs) and writes them as SVG files with a metadata file each into src/generated/charts/. Runs at the start of every build, so a new release draws its charts from its own data; the directory is not tracked by git.
// Dependencies:     node:fs, node:path, website.scripts.charts.index
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-17
// License:          see the LICENSE file or https://www.danaco-group.pl

import { mkdirSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { buildCharts, outputDirectory } from './charts/index.mjs';

const charts = buildCharts();

mkdirSync(outputDirectory, { recursive: true });
// A chart that no longer exists leaves no file behind.
const wanted = new Set(charts.flatMap(({ name, locale }) => [`${name}.${locale}.svg`, `${name}.${locale}.json`]));
for (const file of readdirSync(outputDirectory)) {
  if (!wanted.has(file)) rmSync(path.join(outputDirectory, file));
}
for (const { name, locale, svg, meta } of charts) {
  writeFileSync(path.join(outputDirectory, `${name}.${locale}.svg`), svg);
  writeFileSync(path.join(outputDirectory, `${name}.${locale}.json`), meta);
}
console.log(`build-charts: ${charts.length} charts in src/generated/charts`);

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
