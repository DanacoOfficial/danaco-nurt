// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/scripts/indexnow.mjs
// Responsibility:   Tells the search engines that take part in IndexNow (Bing, Yandex, Seznam, Naver) which pages of a deployed release exist, so that they visit the changed pages without waiting for their own schedule. The addresses come from the sitemap of the release directory; the key file of the release proves that the site owns the key. Run after the release is live.
// Dependencies:     node:fs, node:path, website.config.seo, website.config.site
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl
//
// Usage: node scripts/indexnow.mjs <release-directory> [--dry-run]
// Exit codes: 0 accepted (HTTP 200 or 202) or dry run, 1 rejected or unreachable, 2 wrong use.

import { existsSync, readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';

const [directory, flag] = process.argv.slice(2);
if (!directory || (flag && flag !== '--dry-run')) {
  console.error('usage: node scripts/indexnow.mjs <release-directory> [--dry-run]');
  process.exit(2);
}

const seoSource = readFileSync(new URL('../config/seo.ts', import.meta.url), 'utf8');
const key = /indexNowKey:\s*'([0-9a-f]{32})'/.exec(seoSource)?.[1];
if (!key || !existsSync(path.join(directory, `${key}.txt`))) {
  console.error('indexnow: the key is not in config/seo.ts or its file is missing from the release directory');
  process.exit(2);
}

const urls = readdirSync(directory)
  .filter((name) => /^sitemap-\d+\.xml$/.test(name))
  .flatMap((name) => [...readFileSync(path.join(directory, name), 'utf8').matchAll(/<loc>([^<]+)<\/loc>/g)].map((match) => match[1]));
if (urls.length === 0) {
  console.error('indexnow: no addresses in the sitemap of the release directory');
  process.exit(2);
}
const { origin, host } = new URL(urls[0]);
const body = { host, key, keyLocation: `${origin}/${key}.txt`, urlList: urls.slice(0, 10000) };

if (flag === '--dry-run') {
  console.log(`indexnow: would send ${body.urlList.length} addresses of ${host} with the key at ${body.keyLocation}`);
  process.exit(0);
}

const response = await fetch('https://api.indexnow.org/indexnow', {
  method: 'POST',
  headers: { 'Content-Type': 'application/json; charset=utf-8' },
  body: JSON.stringify(body),
}).catch((error) => {
  console.error(`indexnow: ${error.message}`);
  process.exit(1);
});
console.log(`indexnow: HTTP ${response.status} for ${body.urlList.length} addresses of ${host}`);
process.exit(response.status === 200 || response.status === 202 ? 0 : 1);

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
