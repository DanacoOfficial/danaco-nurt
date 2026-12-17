// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/config/analytics.ts
// Responsibility:   Settings of the cookie-free traffic statistics (Umami, self-hosted): the host that is counted and the attributes of the counting script.
// Dependencies:     website.config.site
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-17
// License:          see the LICENSE file or https://www.danaco-group.pl

import { site } from './site';

// The host whose visits are counted; every other build (preview, local, path deployment) carries no script.
const countedHost = 'nurt.danaco-group.pl';

// The identifier of the website in the Umami panel (https://stats.danaco-group.pl/); it is public, as it appears in the page source.
const websiteId = '0bfad139-09bd-4ec6-9431-3605f9b8e52f';

// The script and the collection point are served from the own domain of the site under /_stats/ (first party), so the content policy needs no other origin.
const statsPath = '/_stats';

const enabled = import.meta.env.PROD && new URL(site.url).host === countedHost && site.mode === 'subdomain';

export const analytics = {
  enabled,
  script: {
    src: `${statsPath}/s.js`,
    defer: true,
    'data-website-id': websiteId,
    'data-host-url': `${site.url}${statsPath}`,
    'data-domains': countedHost,
    'data-do-not-track': 'true',
  },
} as const;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
