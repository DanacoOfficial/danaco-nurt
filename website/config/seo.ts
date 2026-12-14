// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/config/seo.ts
// Responsibility:   Defaults of the page metadata: title pattern, descriptions per language, social card and robots rules.
// Dependencies:     website.config.i18n
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

import type { Locale } from './i18n';

export const seo = {
  titleSeparator: ' · ',
  socialCard: '/social/social-card.png',
  socialCardSize: { width: 1200, height: 630 },
  themeColor: { dark: '#0B0C0E', light: '#F6F7F8' },
  twitterCard: 'summary_large_image',
  // The key of IndexNow; the file of the same name in public/ proves that the site owns it.
  indexNowKey: 'c42a7b5d2d4ddb6485bbd869831ac0c7',
  descriptions: {
    en: 'Danaco Nurt is a command shell where every change can be undone: an alternative to bash and PowerShell for people and AI agents on Linux, Windows and macOS.',
    pl: 'Danaco Nurt to powłoka poleceń, w której każdą zmianę można cofnąć: alternatywa dla basha i PowerShella dla ludzi i agentów AI na Linuksie, Windows i macOS.',
  } satisfies Record<Locale, string>,
  robots: {
    allow: ['/'],
    disallow: [] as string[],
  },
} as const;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
