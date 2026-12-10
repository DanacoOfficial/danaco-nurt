// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/src/lib/docs/translations.ts
// Responsibility:   Access to the Polish translations of imported documentation pages: which entries have one and the translation of an entry; a translation has the identifier of its English original.
// Dependencies:     astro:content
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

import { getCollection, type CollectionEntry } from 'astro:content';

export type DocsTranslation = CollectionEntry<'docsTranslations'>;

// Returns the key of the translation.
export function translationKey(entry: DocsTranslation): string {
  return entry.id;
}

// Returns all documentation translations.
export async function getDocsTranslations(): Promise<DocsTranslation[]> {
  return getCollection('docsTranslations');
}

// Returns the identifiers of the translated documentation entries.
export async function translatedDocsIds(): Promise<Set<string>> {
  const translations = await getDocsTranslations();
  return new Set(translations.map(translationKey));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
