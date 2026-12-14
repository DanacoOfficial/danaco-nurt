// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/src/content.config.ts
// Responsibility:   Content collections: the authored pages in two languages, the imported documentation and the translations of the imported documentation.
// Dependencies:     astro:content, astro/loaders, website.config.sections, website.src.lib.docs.loader
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

import { defineCollection, z } from 'astro:content';
import { glob } from 'astro/loaders';
import { sectionKeys } from '../config/sections';
import { docsLoader, docsTranslationsLoader } from './lib/docs/loader';

const pages = defineCollection({
  loader: glob({ base: './src/content/pages', pattern: '**/*.mdx' }),
  schema: z.object({
    title: z.string().min(3),
    description: z.string().min(40).max(220),
    section: z.enum(sectionKeys),
    order: z.number().int().min(1),
    eyebrow: z.string().optional(),
    lead: z.string().optional(),
    updated: z.coerce.date().optional(),
    toc: z.boolean().default(true),
    related: z.array(z.string()).default([]),
    keywords: z.array(z.string()).default([]),
  }),
});

const docsSchema = z.object({
  title: z.string(),
  description: z.string(),
  section: z.string(),
  sectionOrder: z.number(),
  order: z.number().optional(),
  repositoryPath: z.string(),
  stem: z.string(),
  commands: z.array(z.string()).optional(),
  summary: z.string().optional(),
  group: z.string().optional(),
  since: z.string().optional(),
});

const docs = defineCollection({
  loader: docsLoader(),
  schema: docsSchema,
});

const docsTranslations = defineCollection({
  loader: docsTranslationsLoader(),
  schema: docsSchema,
});

export const collections = { pages, docs, docsTranslations };

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
