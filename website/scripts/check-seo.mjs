// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/scripts/check-seo.mjs
// Responsibility:   Checks the built site the way a search engine reads it: every page has one title of at most 60 characters and one description of 70 to 160 characters that is not cut with an ellipsis, no two pages of one language share a title, every page open to indexing is in the sitemap with its canonical address, and the sitemap holds no page closed to indexing or missing from the build. The search pages and the error pages are left out. An argument names another directory than dist.
// Dependencies:     node:fs, node:path
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const dist = process.argv[2] ? path.resolve(process.argv[2]) : path.join(root, 'dist');
const limits = { titleMax: 60, descriptionMin: 70, descriptionMax: 160 };

/** Lists the HTML files of a directory; the search index keeps fragments of pages and is skipped. */
function htmlFiles(directory) {
  return readdirSync(directory).flatMap((name) => {
    const full = path.join(directory, name);
    if (statSync(full).isDirectory()) {
      return name === 'pagefind' ? [] : htmlFiles(full);
    }
    return name.endsWith('.html') ? [full] : [];
  });
}

/** Decodes the entities that the generator writes in attributes and text. */
function decode(text) {
  return text
    .replace(/&#(\d+);/g, (_, code) => String.fromCodePoint(Number(code)))
    .replace(/&#x([0-9a-f]+);/gi, (_, code) => String.fromCodePoint(parseInt(code, 16)))
    .replace(/&quot;/g, '"')
    .replace(/&apos;|&#39;/g, "'")
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&amp;/g, '&');
}

const sitemapFiles = existsSync(dist) ? readdirSync(dist).filter((name) => /^sitemap-\d+\.xml$/.test(name)) : [];
const inSitemap = new Set(sitemapFiles.flatMap((name) => [...readFileSync(path.join(dist, name), 'utf8').matchAll(/<loc>([^<]+)<\/loc>/g)].map((match) => decode(match[1]))));

const errors = [];
const titles = new Map();
const canonicals = new Set();
for (const file of htmlFiles(dist)) {
  const address = path.relative(dist, file);
  if (/^(pl\/)?(404|search)(\/index)?\.html$/.test(address)) {
    continue;
  }
  const head = /<head>([\s\S]*?)<\/head>/.exec(readFileSync(file, 'utf8'))?.[1] ?? '';
  const pageTitles = [...head.matchAll(/<title>([^<]*)<\/title>/g)].map((match) => decode(match[1]));
  const descriptions = [...head.matchAll(/<meta name="description" content="([^"]*)"/g)].map((match) => decode(match[1]));
  const canonical = /<link rel="canonical" href="([^"]+)"/.exec(head)?.[1];
  const indexed = !/<meta name="robots" content="noindex/.test(head);
  const language = /<html lang="([^"]+)"/.exec(readFileSync(file, 'utf8'))?.[1] ?? '';
  if (pageTitles.length !== 1) {
    errors.push(`${address}: ${pageTitles.length} titles (1)`);
  } else {
    const [title] = pageTitles;
    if (title.length > limits.titleMax) {
      errors.push(`${address}: title has ${title.length} characters (at most ${limits.titleMax}): ${title}`);
    }
    const key = `${language} ${title}`;
    titles.set(key, [...(titles.get(key) ?? []), address]);
  }
  if (descriptions.length !== 1) {
    errors.push(`${address}: ${descriptions.length} descriptions (1)`);
  } else {
    const { length } = descriptions[0];
    if (length < limits.descriptionMin || length > limits.descriptionMax) {
      errors.push(`${address}: description has ${length} characters (${limits.descriptionMin} to ${limits.descriptionMax}); write one in src/data/docs-descriptions.ts`);
    }
    if (/(\.\.\.|…)$/.test(descriptions[0])) {
      errors.push(`${address}: description is cut with an ellipsis: ${descriptions[0]}`);
    }
  }
  if (!canonical) {
    errors.push(`${address}: no canonical address`);
    continue;
  }
  canonicals.add(canonical);
  if (indexed && !inSitemap.has(canonical)) {
    errors.push(`${address}: open to indexing but not in the sitemap: ${canonical}`);
  }
  if (!indexed && inSitemap.has(canonical)) {
    errors.push(`${address}: closed to indexing but in the sitemap: ${canonical}`);
  }
}
for (const [key, addresses] of titles) {
  if (addresses.length > 1) {
    errors.push(`the title "${key.slice(key.indexOf(' ') + 1)}" is shared by ${addresses.join(', ')}`);
  }
}
for (const address of inSitemap) {
  if (!canonicals.has(address)) {
    errors.push(`the sitemap names a page that the build does not hold: ${address}`);
  }
}
if (sitemapFiles.length === 0) {
  errors.push('no sitemap in the build');
}

if (errors.length > 0) {
  console.error(errors.join('\n'));
  console.error(`check-seo: ${errors.length} errors`);
  process.exit(1);
}
console.log(`check-seo: ${titles.size} pages, ${inSitemap.size} sitemap addresses, no errors`);

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
