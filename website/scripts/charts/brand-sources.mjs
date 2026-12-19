// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/scripts/charts/brand-sources.mjs
// Responsibility:   Reads the data of the plates of the brand from branding/: the values of identity.json, the print geometry, the tables of identity.md (small drawings, colours, variants, minimum sizes, grounds, the matrix of pairings and the forbidden uses) and the production SVG files of the mark, the wordmark, the layouts and the grounds. Every reader returns plain data and stops the build with a clear message when a file does not have the expected form, so a plate is never drawn from a misread file.
// Dependencies:     node:fs, node:path
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';

/** Reads a text file of the repository; `root` is the directory that holds website/. */
function readText(root, file) {
  const location = path.join(root, file);
  if (!existsSync(location)) {
    throw new Error(`charts: file not found: ${file} (the build must run in the website directory of a complete checkout)`);
  }
  return readFileSync(location, 'utf8');
}

const readJson = (root, file) => JSON.parse(readText(root, file));

/** Stops the build with the name of the file and of the part that does not have the expected form. */
function fail(file, what) {
  throw new Error(`charts: ${file}: ${what}; the plates of the brand read this part of the file`);
}

/** The cells of one row of a Markdown table; a bar inside a code span (`svg|png`) belongs to the cell. */
function splitRow(line) {
  const cells = [];
  let cell = '';
  let code = false;
  for (const character of line.trim().slice(1, -1)) {
    if (character === '`') code = !code;
    if (character === '|' && !code) {
      cells.push(cell.trim());
      cell = '';
    } else {
      cell += character;
    }
  }
  cells.push(cell.trim());
  return cells;
}

/**
 * The rows of the first Markdown table after the line that matches `heading` in `text`, as lists of cells.
 * `after` optionally names a later line under the heading after which the table starts.
 */
function tableAfter(text, file, heading, after) {
  const lines = text.split('\n');
  let index = lines.findIndex((line) => heading.test(line));
  if (index < 0) fail(file, `no heading ${heading}`);
  if (after) {
    const start = lines.slice(index).findIndex((line) => after.test(line));
    if (start < 0) fail(file, `no line ${after} under ${heading}`);
    index += start;
  }
  while (index < lines.length && !lines[index].startsWith('|')) index += 1;
  const rows = [];
  for (; index < lines.length && lines[index].startsWith('|'); index += 1) {
    const cells = splitRow(lines[index]);
    if (cells.every((cell) => /^-+$/.test(cell))) continue;
    rows.push(cells);
  }
  if (rows.length < 2) fail(file, `no table under ${heading}`);
  return { header: rows[0], rows: rows.slice(1) };
}

/** The text without the Markdown code marks. */
const plain = (cell) => cell.replace(/`/g, '').trim();

/** The first decimal number of a cell, or null. */
const firstNumber = (cell) => {
  const match = /-?\d+(?:\.\d+)?/.exec(cell);
  return match ? Number(match[0]) : null;
};

/**
 * A production SVG file of branding/svg/ reduced to what a plate places inside its own drawing: the viewBox and the shapes, without the title,
 * the description and the comments, with every identifier prefixed by `prefix` so that two embedded files never share one.
 */
function readArtwork(root, name, prefix) {
  const file = `branding/svg/${name}.svg`;
  const text = readText(root, file);
  const open = /<svg\b([^>]*)>/.exec(text);
  const close = text.lastIndexOf('</svg>');
  if (!open || close < 0) fail(file, 'no svg element');
  const viewBox = /viewBox="([^"]+)"/.exec(open[1])?.[1];
  if (!viewBox) fail(file, 'no viewBox');
  const body = text
    .slice(open.index + open[0].length, close)
    .replace(/<title>[\s\S]*?<\/title>/g, '')
    .replace(/<desc>[\s\S]*?<\/desc>/g, '')
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/\bid="([^"]+)"/g, (_, id) => `id="${prefix}-${id}"`)
    .replace(/url\(#([^)]+)\)/g, (_, id) => `url(#${prefix}-${id})`)
    .trim();
  return { file, viewBox: viewBox.split(/\s+/).map(Number), body };
}

/**
 * The horizontal extent of each filled shape of an artwork: { fill, x0, x1 } for every path, read from the absolute commands M, L, Q, C and Z
 * that the production files use; a path with any other command stops the build, because its points could not be read as pairs.
 */
function pathExtents(artwork) {
  return [...artwork.body.matchAll(/<path fill="([^"]+)" d="([^"]+)"/g)].map(([, fill, d]) => {
    if (/[^MLQCZ0-9.\s-]/.test(d)) fail(artwork.file, 'a path uses a command other than M, L, Q, C and Z');
    const numbers = d.match(/-?\d+(?:\.\d+)?/g).map(Number);
    const xs = numbers.filter((_, index) => index % 2 === 0);
    return { fill, x0: two(Math.min(...xs)), x1: two(Math.max(...xs)) };
  });
}

/** The identity of the brand: the values of identity.json and the print geometry. */
function readIdentityValues(root) {
  const identity = readJson(root, 'branding/identity.json');
  const geometry = readJson(root, 'branding/print/print-geometry-values.json');
  if (!identity.mark?.paths_main?.left || !identity.tokens?.graphite) fail('branding/identity.json', 'no mark.paths_main or tokens');
  if (!geometry.mark_features_units || !geometry.mark_box_units) fail('branding/print/print-geometry-values.json', 'no mark_features_units or mark_box_units');
  return { identity, geometry };
}

/** Rounds to two decimals. */
const two = (value) => Math.round(value * 100) / 100;

/** The construction of the mark: the grid, the centre of the turn, the paths, the box, the stroke, the stream, the cuts and the interlock of the tips. */
export function readMarkConstruction(root) {
  const { identity, geometry } = readIdentityValues(root);
  const { mark, tokens } = identity;
  const main = mark.drawings.main;
  const features = geometry.mark_features_units;
  const box = geometry.mark_box_units;
  const goldCut = two(mark.grid - main.end_x);
  return {
    grid: mark.grid,
    centre: mark.centre,
    paths: mark.paths_main,
    theta: main.theta,
    stroke: features.stroke_units,
    stream: features.stream_units,
    apexX: main.apex_x,
    cuts: { silver: main.end_x, gold: goldCut },
    interlock: two(main.end_x - goldCut),
    radii: { outer: features.outer_corner_radius_units, ends: features.end_corner_radius_units, inner: features.inner_corner_radius_units },
    box: { x0: two(box.x0), y0: two(box.y0), x1: two(box.x1), y1: two(box.y1), width: two(box.width), height: two(box.height) },
    tones: { ground: tokens.graphite, silver: tokens.silver, gold: tokens.gold, line: tokens.caption },
  };
}

/** The drawings for small sizes: the paths of S16, S24, S32 and of the main drawing with the rows of the table of section 2.4 of identity.md. */
export function readSmallDrawings(root) {
  const { identity } = readIdentityValues(root);
  const file = 'branding/identity.md';
  const { rows } = tableAfter(readText(root, file), file, /^### 2\.4 Drawings for small sizes/);
  const drawings = rows.map(([drawing, usedAt, stroke, stream, cuts]) => {
    const key = drawing.toLowerCase();
    const paths = key === 'main' ? identity.mark.paths_main : identity.mark.paths_small[key];
    if (!paths) fail(file, `section 2.4 names the drawing ${drawing}, which identity.json does not carry`);
    const pixels = key === 'main' ? 48 : Number(key.slice(1));
    return { key, name: drawing, usedAt, pixels, stroke, stream, cuts: cuts.replace(/^x = /, ''), paths };
  });
  return { drawings, tones: { ground: identity.tokens.graphite, silver: identity.tokens.silver, gold: identity.tokens.gold, line: identity.tokens.caption } };
}

/** The clear space: a quarter of the height of the box around the mark, the cap height of the wordmark around the layouts, and the artwork of both. */
export function readClearSpace(root) {
  const { identity, geometry } = readIdentityValues(root);
  const file = 'branding/identity.md';
  const rule = /^### 2\.5 Clear space and minimum size\n\n(.+)$/m.exec(readText(root, file))?.[1];
  const quarter = rule && /a quarter of the box height \((\d+) units\)/.exec(rule);
  if (!quarter) fail(file, 'section 2.5 does not state the clear space of the mark as a quarter of the box height');
  const box = geometry.mark_box_units;
  return {
    box: { x0: two(box.x0), y0: two(box.y0), width: two(box.width), height: two(box.height) },
    markSpace: Number(quarter[1]),
    capHeight: 100,
    mark: readArtwork(root, 'mark-color-dark', 'cs-mark'),
    lockup: readArtwork(root, 'lockup-horizontal-color-dark', 'cs-lockup'),
    tones: { ground: identity.tokens.graphite, line: identity.tokens.caption, accent: identity.tokens.gold },
  };
}

/** Relative luminance of a colour #RRGGBB by WCAG 2.1. */
function luminance(hex) {
  const channel = (value) => {
    const c = value / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  };
  const [r, g, b] = [1, 3, 5].map((offset) => parseInt(hex.slice(offset, offset + 2), 16));
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}

/** Contrast ratio of two colours by WCAG 2.1, rounded to one decimal. */
export function contrast(first, second) {
  const [light, dark] = [luminance(first), luminance(second)].sort((a, b) => b - a);
  return Math.round(((light + 0.05) / (dark + 0.05)) * 10) / 10;
}

/** The palette: the tokens of identity.json with the print values of section 3 of identity.md, the cyan of the pipe and the lettering tones. */
export function readPalette(root) {
  const { identity } = readIdentityValues(root);
  const file = 'branding/identity.md';
  const text = readText(root, file);
  const { rows } = tableAfter(text, file, /^## 3\. Colour/);
  const print = new Map(rows.map(([, token, hex, srgb, coated, uncoated, pantone]) => [plain(token), { srgb, coated, uncoated, pantone, printHex: hex }]));
  const cyan = /Cyan `(#[0-9A-F]{6})` is reserved for the pipe/.exec(text)?.[1];
  if (!cyan) fail(file, 'section 3 does not name the cyan of the pipe');
  const lettering = /Additional lettering tones: Danaco on dark `(#[0-9A-F]{6})`, Nurt on dark `(#[0-9A-F]{6})`, Danaco on light `(#[0-9A-F]{6})`, Nurt on light `(#[0-9A-F]{6})`/.exec(text);
  if (!lettering) fail(file, 'section 3 does not name the lettering tones');
  const { tokens } = identity;
  const entries = Object.entries(tokens).map(([token, hex]) => {
    const values = print.get(token);
    if (values && values.printHex !== hex) fail(file, `the HEX of ${token} in section 3 (${values.printHex}) differs from identity.json (${hex})`);
    const { printHex, ...rest } = values ?? {};
    return { token, hex, ...rest, onGraphite: contrast(hex, tokens.graphite), onPaper: contrast(hex, tokens.paper) };
  });
  entries.push({ token: 'cyan', hex: cyan, onGraphite: contrast(cyan, tokens.graphite), onPaper: contrast(cyan, tokens.paper) });
  const pair = (first, second) => ({ first, second, firstHex: tokens[first], secondHex: tokens[second], ratio: contrast(tokens[first], tokens[second]) });
  return {
    tokens: entries,
    lettering: { danacoDark: lettering[1], nurtDark: lettering[2], danacoLight: lettering[3], nurtLight: lettering[4] },
    pairs: [pair('silver', 'graphite'), pair('gold', 'graphite'), pair('ink', 'paper'), pair('gold_deep', 'paper'), pair('silver', 'gold'), pair('ink', 'gold_deep')],
  };
}

/** The colour tokens of branding/tokens.css: the name of each custom property, its HEX value and the token of identity.json (or the cyan of the pipe) of the same value, with its contrast on graphite and on paper; a property whose value is no token of the identity stops the build. */
export function readTokens(root) {
  const file = 'branding/tokens.css';
  const declared = [...readText(root, file).matchAll(/(--[a-z-]+):\s*(#[0-9A-Fa-f]{6});/g)].map(([, name, hex]) => ({ name, hex: hex.toUpperCase() }));
  if (declared.length === 0) fail(file, 'no colour custom properties');
  const palette = readPalette(root).tokens;
  return {
    tokens: declared.map((entry) => {
      const match = palette.find((item) => item.hex.toUpperCase() === entry.hex);
      if (!match) fail(file, `the value ${entry.hex} of ${entry.name} is no token of branding/identity.json`);
      return { ...entry, token: match.token, onGraphite: match.onGraphite, onPaper: match.onPaper };
    }),
  };
}

/** The pairs of colours of the website with their contrast by WCAG 2.1: the tokens of identity.json and the gold for text that website/src/styles/tokens.css adds for accent text on light grounds. */
export function readSiteContrast(root) {
  const { identity } = readIdentityValues(root);
  const file = 'website/src/styles/tokens.css';
  const goldText = /--brand-gold-text:\s*(#[0-9A-Fa-f]{6});/.exec(readText(root, file))?.[1];
  if (!goldText) fail(file, 'no --brand-gold-text');
  const colours = { ...identity.tokens, gold_text: goldText.toUpperCase() };
  const pair = (first, second, use) => {
    if (!colours[first] || !colours[second]) fail('branding/identity.json', `no token ${colours[first] ? second : first}`);
    return { first, second, use, firstHex: colours[first], secondHex: colours[second], ratio: contrast(colours[first], colours[second]) };
  };
  return {
    pairs: [
      pair('silver', 'graphite', 'text_dark'),
      pair('gold', 'graphite', 'accent_dark'),
      pair('ink', 'paper', 'text_light'),
      pair('gold_deep', 'paper', 'marks'),
      pair('gold_text', 'paper', 'accent_light'),
      pair('gold_ground', 'graphite', 'focus_dark'),
    ],
    thresholds: { graphics: 3, text: 4.5 },
  };
}

/** The wordmark: the setting of identity.json, the closest approach of the letters from the print geometry and the artwork on the dark ground. */
export function readWordmark(root) {
  const { identity, geometry } = readIdentityValues(root);
  const { wordmark, tokens } = identity;
  const measured = geometry.wordmark_measurements;
  if (!measured?.first?.letter_pairs || !measured?.second?.letter_pairs) fail('branding/print/print-geometry-values.json', 'no wordmark_measurements');
  const gaps = new Map();
  for (const word of [measured.first, measured.second]) {
    word.letter_pairs.forEach((letters, index) => gaps.set(letters, two(word.letter_gaps_units[index])));
  }
  const artwork = readArtwork(root, 'wordmark-color-dark', 'wm');
  return {
    family: wordmark.family,
    weights: wordmark.weights,
    tracking: wordmark.tracking_per_mille,
    wordGap: wordmark.word_gap_cap_units,
    bevel: wordmark.bevel_per_mille[0],
    width: wordmark.width_cap_units,
    xHeight: wordmark.xheight_cap_units,
    pairs: Object.entries(wordmark.pairs_per_mille).map(([letters, value]) => ({ letters, value, gap: gaps.get(letters) ?? null })),
    artwork,
    words: wordExtents(artwork),
    tones: { ground: tokens.graphite, line: tokens.caption, accent: tokens.gold },
  };
}

/** The two words of the wordmark as horizontal extents in cap units, read from the paths of the artwork (Danaco first, Nurt second). */
export function wordExtents(artwork) {
  const extents = pathExtents(artwork);
  if (extents.length !== 2) fail(artwork.file, `the wordmark has ${extents.length} paths, not one for each word`);
  return extents;
}

/** The three layouts: the proportions of identity.json and the artwork of each on the dark ground. */
export function readLayouts(root) {
  const { identity, geometry } = readIdentityValues(root);
  const box = geometry.mark_box_units;
  const layouts = ['horizontal', 'compact', 'vertical'].map((name) => {
    const values = identity.layouts[name];
    if (!values) fail('branding/identity.json', `no layouts.${name}`);
    return {
      name,
      markHeight: values.mark_height / 100,
      gap: values.gap / 100,
      shift: values.mark_shift ?? null,
      artwork: readArtwork(root, `lockup-${name}-color-dark`, `ly-${name}`),
    };
  });
  return { layouts, markAspect: two(box.width / box.height), tones: { ground: identity.tokens.graphite, line: identity.tokens.caption, accent: identity.tokens.gold } };
}

/** The grounds of section 6 of identity.md with the file of each, read as artwork. */
function readGrounds(root, text, file) {
  const { rows } = tableAfter(text, file, /^## 6\. Grounds and pairings/);
  return rows.map(([name, hex, files, use]) => {
    const base = /`(background-[a-z-]+)\.svg/.exec(files)?.[1];
    if (!base) fail(file, `section 6 gives no SVG file for the ground ${name}`);
    return { name, hex, base, use, artwork: readArtwork(root, base, `gr-${base}`) };
  });
}

/** The matrix of pairings of section 6 of identity.md: for each variant and ground whether it is allowed and the measured contrast, with the artwork of the mark in each variant and of each ground. */
export function readPairings(root) {
  const file = 'branding/identity.md';
  const text = readText(root, file);
  const grounds = readGrounds(root, text, file);
  const { header, rows } = tableAfter(text, file, /^## 6\. Grounds and pairings/, /^Matrix of pairings/);
  const columns = header.slice(1);
  if (columns.length !== grounds.length) fail(file, `the matrix of pairings has ${columns.length} grounds, the table of grounds ${grounds.length}`);
  const variants = rows.map(([variant, ...cells]) => {
    const name = plain(variant);
    return {
      name,
      artwork: readArtwork(root, `mark-${name}`, `pv-${name}`),
      cells: cells.map((cell) => {
        if (!/^(yes|no)\b/.test(cell)) fail(file, `the matrix of pairings has the cell "${cell}" for ${name}`);
        return { allowed: cell.startsWith('yes'), ratio: firstNumber(cell) };
      }),
    };
  });
  return { columns, grounds, variants };
}

/** The minimum sizes of section 5 of identity.md: the width of each layout (the mark by height) on screen, in ink, in foil and in blind emboss. */
export function readMinimumSizes(root) {
  const file = 'branding/identity.md';
  const { rows } = tableAfter(readText(root, file), file, /^## 5\. Layouts and variants/, /^Minimum sizes/);
  return {
    layouts: rows.map(([layout, screen, ink, foil, emboss]) => {
      const values = { layout, screen, ink: firstNumber(ink), foil: firstNumber(foil), emboss: firstNumber(emboss) };
      if ([values.ink, values.foil, values.emboss].some((value) => value === null)) fail(file, `the minimum sizes of ${layout} are not numbers`);
      return values;
    }),
  };
}

/** The kinds of forbidden use the plate draws, found in the list of section 6 of identity.md by the words of each item. */
const forbiddenKinds = [
  ['swap', /swapping the tones/],
  ['stretch', /stretching or squeezing/],
  ['mirror', /mirroring/],
  ['outline', /outlining/],
  ['shadow', /shadows and glow/],
  ['contrast', /less than 3 : 1/],
  ['busy', /busy or coloured backgrounds/],
  ['rotate', /rotation/],
  ['typeface', /another typeface/],
  ['stroke', /changing the angle or the stroke/],
  ['crowd', /crowding the clear space/],
  ['gradient', /gradients that are not in the system/],
];

/** The forbidden uses of section 6 of identity.md, each with the kind of drawing, and the paths and tones the drawings use. */
export function readForbiddenUses(root) {
  const { identity } = readIdentityValues(root);
  const file = 'branding/identity.md';
  const sentence = /^Forbidden use \([^)]*\): (.+)\.$/m.exec(readText(root, file))?.[1];
  if (!sentence) fail(file, 'section 6 has no list of the forbidden uses');
  const uses = sentence.split('; ').map((item) => {
    const kind = forbiddenKinds.find(([, pattern]) => pattern.test(item))?.[0];
    if (!kind) fail(file, `the forbidden use "${item}" has no drawing on the plate; add it to website/scripts/charts/brand-sources.mjs`);
    return { kind, text: item.trim() };
  });
  return { uses, paths: identity.mark.paths_main, wordmark: readArtwork(root, 'wordmark-color-dark', 'fu-wordmark'), tones: identity.tokens };
}

/** The choice of the variant by the ground: for each ground of section 6 the variants that the matrix of pairings allows on it. */
export function readVariantChoice(root) {
  const { grounds, variants } = readPairings(root);
  return {
    grounds: grounds.map((ground, index) => ({
      ...ground,
      variants: variants.filter((variant) => variant.cells[index].allowed).map((variant) => ({ name: variant.name, ratio: variant.cells[index].ratio, artwork: variant.artwork })),
    })),
  };
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
