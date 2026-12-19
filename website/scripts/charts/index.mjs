// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/scripts/charts/index.mjs
// Responsibility:   Builds every chart of the site in both languages from the data of the repository: for each chart and language the SVG text and the metadata file (title, caption, sources, table of the data and the hash of the data). The hash lets a check tell a chart drawn from the present data from a stale one.
// Dependencies:     node:crypto, node:path, website.scripts.charts.definitions, website.scripts.charts.svg
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-17
// License:          see the LICENSE file or https://www.danaco-group.pl

import { createHash } from 'node:crypto';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { charts, interfaceText } from './definitions.mjs';
import { Canvas } from './svg.mjs';

export const locales = ['en', 'pl'];

/** The directory that holds website/, that is the root of the repository. */
export const repositoryRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');

/** The directory that receives the generated charts; it is not tracked by git. */
export const outputDirectory = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../src/generated/charts');

/** The hash of the data of a chart: the first 12 hexadecimal digits of the SHA-256 of its data as JSON. */
export function hashOf(data) {
  return createHash('sha256').update(JSON.stringify(data)).digest('hex').slice(0, 12);
}

/**
 * Builds the charts from the repository at `root`.
 * Returns a list of { name, locale, svg, meta, hash }; stops with an error when a label does not fit its room.
 */
export function buildCharts(root = repositoryRoot) {
  Canvas.problems.length = 0;
  const results = [];
  for (const [name, definition] of Object.entries(charts)) {
    const data = definition.load(root);
    const hash = hashOf(data);
    for (const locale of locales) {
      const t = (pair) => (locale === 'en' ? pair[0] : pair[1]);
      const canvas = new Canvas(name, definition.width);
      const { height, title, caption, description, table } = definition.draw(canvas, data, t, locale);
      const meta = {
        name,
        locale,
        kind: definition.kind ?? 'chart',
        title,
        caption,
        hash,
        sources: definition.sources,
        labels: { data: interfaceText.data[locale], source: interfaceText.source[locale] },
        table,
      };
      results.push({ name, locale, svg: canvas.render({ title, description, height }), meta: `${JSON.stringify(meta, null, 2)}\n`, hash });
    }
  }
  if (Canvas.problems.length > 0) {
    throw new Error([...new Set(Canvas.problems)].join('\n'));
  }
  return results;
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
