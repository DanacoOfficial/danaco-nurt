// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/astro.config.ts
// Responsibility:   Wiring of the generator: the address and base of the deployment, the integrations, the sitemap with the date of the last change of each page, the Markdown pipeline with the Nurt and EBNF grammars and the build output.
// Dependencies:     astro, @astrojs/mdx, @astrojs/sitemap, @astrojs/markdown-satteri, website.config.site, website.config.i18n
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

import { existsSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'astro/config';
import mdx from '@astrojs/mdx';
import sitemap from '@astrojs/sitemap';
import { site } from './config/site';
import { defaultLocale, localeSettings, locales } from './config/i18n';
import { satteri } from '@astrojs/markdown-satteri';
import { baseLinks } from './src/lib/markdown/hast-base';
import { commandLinks } from './src/lib/markdown/hast-command-links';
import { termLinks } from './src/lib/markdown/hast-term-links';

// The search pages and the error pages stay out of the sitemap; the comparison is on the whole path, so that the page of the search command stays in.
const outsideSitemap = new Set(['/search/', '/pl/search/']);
const errorPage = /^\/(pl\/)?404(\/|\.html|$)/;
const distDirectory = fileURLToPath(new URL('./dist/', import.meta.url));

// Returns the path of the page relative to the base of the site.
function sitePath(page: string): string {
  const pathname = new URL(page).pathname;
  return `/${pathname.slice(site.base.length)}`.replace(/\/{2,}/g, '/');
}

/** The date of the last change that the page states in its metadata, read from the built file. */
function pageModified(page: string): string | undefined {
  const file = `${distDirectory}${sitePath(page).slice(1)}index.html`;
  if (!existsSync(file)) {
    return undefined;
  }
  return /<meta property="article:modified_time" content="([^"]+)"/.exec(readFileSync(file, 'utf8'))?.[1];
}

const nurtGrammar = { ...JSON.parse(readFileSync(fileURLToPath(new URL('../editors/textmate/nurt.tmLanguage.json', import.meta.url)), 'utf8')), name: 'nurt' };
// The EBNF of the grammar pages (ISO 14977 notation); Shiki carries no grammar of it.
const ebnfGrammar = JSON.parse(readFileSync(fileURLToPath(new URL('./src/lib/markdown/ebnf.tmlanguage.json', import.meta.url)), 'utf8'));

export default defineConfig({
  site: site.url,
  base: site.base,
  trailingSlash: 'always',
  output: 'static',
  build: { format: 'directory', assets: '_assets' },
  compressHTML: true,
  devToolbar: { enabled: false },
  integrations: [
    mdx(),
    sitemap({
      i18n: {
        defaultLocale,
        locales: Object.fromEntries(locales.map((locale) => [locale, localeSettings[locale].htmlLang])),
      },
      filter: (page) => !outsideSitemap.has(sitePath(page)) && !errorPage.test(sitePath(page)),
      serialize: (item) => {
        const modified = pageModified(item.url);
        return modified ? { ...item, lastmod: modified } : item;
      },
    }),
  ],
  markdown: {
    syntaxHighlight: 'shiki',
    shikiConfig: {
      theme: 'github-dark-default',
      langs: ['sh', 'bash', 'json', 'toml', 'yaml', 'rust', 'c', 'python', 'powershell', 'text', 'ini', 'diff', 'markdown', nurtGrammar, ebnfGrammar],
      wrap: true,
    },
    processor: satteri({ hastPlugins: [commandLinks, termLinks, baseLinks] }),
  },
  vite: {
    build: { assetsInlineLimit: 0 },
  },
});

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
