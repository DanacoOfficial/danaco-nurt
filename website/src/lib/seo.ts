// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/src/lib/seo.ts
// Responsibility:   The title and the description of a page as search engines show them: a title of at most 60 characters that drops its middle parts when it is longer, a description between 70 and 160 characters made of whole sentences and never cut with an ellipsis, and the description of a command page built from the summary of the command.
// Dependencies:     none.
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

/** Lengths that search engines show without cutting the text. */
export const seoLimits = { titleMax: 60, descriptionMin: 70, descriptionMax: 160 } as const;

/**
 * Joins the parts of a title. When the whole title is longer than the limit, the middle parts (the section) are dropped,
 * so that the name of the page and the name of the site stay.
 */
export function composeTitle(parts: (string | undefined)[], separator: string): string {
  const present = parts.filter((part): part is string => Boolean(part));
  const full = present.join(separator);
  if (full.length <= seoLimits.titleMax || present.length <= 2) {
    return full;
  }
  return [present[0], present[present.length - 1]].join(separator);
}

/**
 * Brings a description within the limits: a short one receives the supplement, a long one keeps its whole sentences that
 * fit. Text is never cut inside a sentence; a first sentence longer than the limit stays whole, and the check of the build
 * (scripts/check-seo.mjs) then asks for a written description in src/data/docs-descriptions.ts.
 */
export function fitDescription(text: string, supplement = ''): string {
  let result = text.replace(/\s+/g, ' ').trim();
  if (result.length < seoLimits.descriptionMin && supplement) {
    result = `${result.replace(/[.:;,]?$/, '.')} ${supplement}`.trim();
  }
  if (result.length <= seoLimits.descriptionMax) {
    return result;
  }
  const window = result.slice(0, seoLimits.descriptionMax);
  const sentenceEnd = Math.max(window.lastIndexOf('. '), window.lastIndexOf('? '), window.lastIndexOf('! '));
  if (sentenceEnd + 1 >= seoLimits.descriptionMin) {
    return window.slice(0, sentenceEnd + 1);
  }
  return result;
}

/**
 * The description of a command page. The documentation describes a command as "name: summary"; the template receives the
 * name and the summary in the places {name} and {summary}. Returns undefined when the text has another form.
 */
export function commandDescription(name: string, description: string, template: string): string | undefined {
  const prefix = `${name}: `;
  if (!description.startsWith(prefix)) {
    return undefined;
  }
  const summary = description.slice(prefix.length).trim();
  const full = template.replace('{name}', name).replace('{summary}', summary);
  if (full.length <= seoLimits.descriptionMax) {
    return full;
  }
  // Without the closing list of the parts of the page, and for a long summary the plain form "name: summary".
  const withoutTail = full.slice(0, full.indexOf(summary) + summary.length);
  return withoutTail.length <= seoLimits.descriptionMax ? withoutTail : fitDescription(summary);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
