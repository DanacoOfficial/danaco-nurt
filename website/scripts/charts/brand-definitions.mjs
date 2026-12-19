// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/scripts/charts/brand-definitions.mjs
// Responsibility:   The plates of the brand on the design pages: the construction of the mark, the drawings for small sizes, the clear space, the palette, the wordmark, the layouts, the matrix of grounds and variants, the minimum sizes, the choice of the variant by the ground and the forbidden uses. Each plate draws the production SVG files of branding/svg/ and the values of branding/ in their own colours on their own grounds, with the title, the description, the caption and the table of the data in both languages; a plate holds no value of its own.
// Dependencies:     website.scripts.charts.svg, website.scripts.charts.brand-sources
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

import { round } from './svg.mjs';
import {
  contrast,
  readClearSpace,
  readForbiddenUses,
  readLayouts,
  readMarkConstruction,
  readMinimumSizes,
  readPairings,
  readPalette,
  readSiteContrast,
  readSmallDrawings,
  readTokens,
  readVariantChoice,
  readWordmark,
} from './brand-sources.mjs';

/** The width of a plate in the units of the drawing; the figure of a plate is wider than the figure of a chart. */
const plateWidth = 640;

/** Formats a decimal number by the language: a comma in Polish, a point in English. */
const decimal = (value, locale, digits = 2) => new Intl.NumberFormat(locale === 'en' ? 'en-GB' : 'pl-PL', { maximumFractionDigits: digits, minimumFractionDigits: 0 }).format(value);

/** A contrast ratio as it is written in the specification: "14.9 : 1". */
const ratio = (value, locale) => `${decimal(value, locale, 1)} : 1`;

/** Replaces the decimal points of a value read from identity.md with commas in Polish. */
const localNumbers = (text, locale) => (locale === 'en' ? text : text.replace(/(\d)\.(\d)/g, '$1,$2'));

/** Joins items as a list of words: "a, b and c". */
const sentence = (items, locale) => {
  const word = locale === 'en' ? 'and' : 'i';
  if (items.length <= 1) return items.join('');
  return `${items.slice(0, -1).join(', ')} ${word} ${items[items.length - 1]}`;
};

/** A rectangle in a literal colour. */
const rect = (x, y, w, h, fill, { rx = 0, extra = '' } = {}) => `<rect x="${round(x)}" y="${round(y)}" width="${round(w)}" height="${round(h)}"${rx ? ` rx="${rx}"` : ''} fill="${fill}"${extra}/>`;

/** A straight line in a literal colour; `dash` draws it dashed. */
const stroke = (x1, y1, x2, y2, colour, { width = 1, dash = '', opacity = 1 } = {}) =>
  `<line x1="${round(x1)}" y1="${round(y1)}" x2="${round(x2)}" y2="${round(y2)}" stroke="${colour}" stroke-width="${width}"${dash ? ` stroke-dasharray="${dash}"` : ''}${opacity === 1 ? '' : ` stroke-opacity="${opacity}"`}/>`;

/**
 * An embedded production file of branding/svg/ at (x, y) in a box of w x h; `slice` fills the box (grounds), otherwise the artwork keeps its proportions inside it.
 * The identifiers of the file take the number of the embedding, so that a file drawn twice on one plate never repeats an identifier.
 */
function place(canvas, artwork, x, y, w, h, { slice = false, extra = '' } = {}) {
  canvas.embeddings = (canvas.embeddings ?? 0) + 1;
  const body = artwork.body.replace(/\bid="([^"]+)"/g, `id="$1-${canvas.embeddings}"`).replace(/url\(#([^)]+)\)/g, `url(#$1-${canvas.embeddings})`);
  return `<svg x="${round(x)}" y="${round(y)}" width="${round(w)}" height="${round(h)}" viewBox="${artwork.viewBox.join(' ')}" preserveAspectRatio="xMidYMid ${slice ? 'slice' : 'meet'}" aria-hidden="true"${extra}>${body}</svg>`;
}

/**
 * A production file defined once as a symbol of the plate and returned as its identifier; `slice` fills the box of each use (grounds), otherwise the artwork keeps its proportions.
 * A plate that draws one file in many cells defines it once and places it with `use`, so the page carries each file a single time.
 */
function symbol(canvas, artwork, key, { slice = false } = {}) {
  canvas.symbols = canvas.symbols ?? new Set();
  const id = `${canvas.id}-${key}`;
  if (!canvas.symbols.has(id)) {
    canvas.symbols.add(id);
    canvas.raw(`<defs><symbol id="${id}" viewBox="${artwork.viewBox.join(' ')}" preserveAspectRatio="xMidYMid ${slice ? 'slice' : 'meet'}">${artwork.body}</symbol></defs>`);
  }
  return id;
}

/** A use of a symbol of the plate in a box of w x h at (x, y). */
const use = (id, x, y, w, h) => `<use href="#${id}" x="${round(x)}" y="${round(y)}" width="${round(w)}" height="${round(h)}"/>`;

/** The two chevrons of the mark from the paths of the 96 grid, at (x, y) scaled by `scale`, in the fills `left` and `right`; `attributes` go on the group. */
const chevrons = (paths, x, y, scale, left, right, attributes = '') =>
  `<g transform="translate(${round(x)} ${round(y)}) scale(${round(scale * 1000) / 1000})"${attributes}><path fill="${left}" d="${paths.left}"/><path fill="${right}" d="${paths.right}"/></g>`;

/** Splits a label into lines that fit `width` in the units of the drawing; the advance follows the muted text of the charts. */
function wrap(text, width, advance = 6.5) {
  const lines = [];
  let line = '';
  for (const word of text.split(' ')) {
    const next = line ? `${line} ${word}` : word;
    if (next.length * advance > width && line) {
      lines.push(line);
      line = word;
    } else {
      line = next;
    }
  }
  if (line) lines.push(line);
  return lines;
}

/** Draws the construction of the mark on its grid with the cuts, the apex, the box, the centre of the turn, the slope, the stroke and the stream; returns the parts of the plate. */
function drawConstruction(canvas, data, t, locale) {
  const size = 360;
  const s = size / data.grid;
  const u = (value) => value * s;
  const { tones } = data;
  const parts = [rect(0, 0, size, size, tones.ground, { rx: 6 })];
  for (let line = 8; line < data.grid; line += 8) {
    parts.push(stroke(u(line), 0, u(line), size, tones.line, { width: 0.6, opacity: 0.28 }), stroke(0, u(line), size, u(line), tones.line, { width: 0.6, opacity: 0.28 }));
  }
  parts.push(`<rect x="${round(u(data.box.x0))}" y="${round(u(data.box.y0))}" width="${round(u(data.box.width))}" height="${round(u(data.box.height))}" fill="none" stroke="${tones.gold}" stroke-opacity="0.55" stroke-width="1" stroke-dasharray="4 3"/>`);
  parts.push(chevrons(data.paths, 0, 0, s, tones.silver, tones.gold));
  parts.push(stroke(u(data.cuts.silver), u(2), u(data.cuts.silver), u(94), tones.silver, { width: 1, dash: '3 3', opacity: 0.9 }));
  parts.push(stroke(u(data.cuts.gold), u(2), u(data.cuts.gold), u(94), tones.gold, { width: 1, dash: '3 3', opacity: 0.9 }));
  parts.push(stroke(u(data.apexX), u(12), u(data.apexX), u(90), tones.line, { width: 1, dash: '2 3' }));
  // The slope of the upper arm: a right triangle of 4 along and 3 up whose long side lies on the outer edge of the arm, the first segment of the silver path.
  const [x1, y1, x2, y2] = data.paths.left.match(/-?\d+(?:\.\d+)?/g).slice(0, 4).map(Number);
  const edge = (x) => y1 + ((y2 - y1) / (x2 - x1)) * (x - x1);
  const [ax, bx] = [28, 40];
  parts.push(`<polyline points="${round(u(ax))},${round(u(edge(ax)))} ${round(u(ax))},${round(u(edge(bx)))} ${round(u(bx))},${round(u(edge(bx)))}" fill="none" stroke="${tones.line}" stroke-width="1.2"/>`);
  // The stroke across the upper arm and the stream across the centre of the turn, both measured along the normal of the arms.
  const [nx, ny] = [Math.sin((data.theta * Math.PI) / 180), Math.cos((data.theta * Math.PI) / 180)];
  const sx = 36;
  parts.push(stroke(u(sx), u(edge(sx)), u(sx + nx * data.stroke), u(edge(sx) + ny * data.stroke), tones.ground, { width: 1.6 }));
  const [cx, cy] = data.centre;
  const half = data.stream / 2;
  parts.push(stroke(u(cx + nx * half), u(cy - ny * half), u(cx - nx * half), u(cy + ny * half), tones.line, { width: 1.4 }));
  parts.push(`<circle cx="${round(u(cx))}" cy="${round(u(cy))}" r="3" fill="none" stroke="${tones.silver}" stroke-width="1"/>`);
  parts.push(stroke(u(data.cuts.gold), u(91), u(data.cuts.silver), u(91), tones.line, { width: 1.2 }));
  canvas.raw(parts.join('\n'));
  const label = (x, y, text, anchor = 'start') => canvas.paint(u(x), u(y), text, { fill: tones.line, size: 10.5, anchor });
  label(data.cuts.gold - 0.8, 5.5, decimal(data.cuts.gold, locale), 'end');
  label(data.cuts.silver + 0.8, 5.5, decimal(data.cuts.silver, locale));
  label(data.apexX, 94.6, `x = ${decimal(data.apexX, locale)}`, 'middle');
  label(48, 95, decimal(data.interlock, locale), 'middle');
  label(ax - 1, (edge(ax) + edge(bx)) / 2 + 1, '3', 'end');
  label((ax + bx) / 2, edge(bx) - 1.2, '4', 'middle');
  label(sx + nx * data.stroke + 1.2, edge(sx) + ny * data.stroke + 3.4, decimal(data.stroke, locale));
  label(45, 42.5, `${data.centre[0]}, ${data.centre[1]}`, 'end');
  label(52.5, 52, decimal(data.stream, locale));

  const rows = [
    [t(['Grid', 'Siatka']), `${data.grid} x ${data.grid}`],
    [t(['Centre of the turn', 'Środek obrotu']), `(${data.centre[0]}, ${data.centre[1]})`],
    [t(['Slope of the arms', 'Nachylenie ramion']), `3 : 4 (${decimal(data.theta, locale, 2)}°)`],
    [t(['Stroke', 'Kreska']), decimal(data.stroke, locale)],
    [t(['Stream between the chevrons', 'Nurt między szewronami']), decimal(data.stream, locale)],
    [t(['Apex of the silver chevron', 'Wierzchołek srebrnego']), `x = ${decimal(data.apexX, locale)}`],
    [t(['Cuts: silver and gold', 'Cięcia: srebro i złoto']), `x = ${decimal(data.cuts.silver, locale)}, ${decimal(data.cuts.gold, locale)}`],
    [t(['Interlock of the tips', 'Zazębienie końców']), decimal(data.interlock, locale)],
    [t(['Radii: apex, ends, inner', 'Promienie zaokrągleń']), `${decimal(data.radii.outer, locale)} / ${decimal(data.radii.ends, locale)} / ${decimal(data.radii.inner, locale)}`],
    [t(['Box of the mark', 'Pole znaku']), `${decimal(data.box.width, locale)} x ${decimal(data.box.height, locale)}`],
  ];
  const left = size + 24;
  canvas.text(left, 14, t(['Values in units of the 96 grid', 'Wartości w jednostkach siatki 96']), { kind: 'h', maxWidth: plateWidth - left });
  rows.forEach(([name, value], index) => {
    const y = 44 + index * 31;
    canvas.text(left, y, name, { kind: 'm', maxWidth: plateWidth - left });
    canvas.text(left, y + 15, value, { kind: 'v', maxWidth: plateWidth - left });
  });
  return {
    height: size,
    title: t(['Construction of the mark', 'Konstrukcja znaku']),
    caption: t([
      `The gold chevron is the silver one turned by 180 degrees about (${data.centre[0]}, ${data.centre[1]}); dashed lines mark the cuts, the apex and the box of the mark.`,
      `Złoty szewron to srebrny obrócony o 180 stopni wokół (${data.centre[0]}, ${data.centre[1]}); linie przerywane wyznaczają cięcia, wierzchołek i pole znaku.`,
    ]),
    description: t([
      `The mark drawn on a grid of ${data.grid} by ${data.grid} units, lines every 8 units. The arms rise at 3 to 4, the stroke is ${decimal(data.stroke, locale)} units, the stream ${decimal(data.stream, locale)}. The silver cut stands at x = ${decimal(data.cuts.silver, locale)}, the gold at x = ${decimal(data.cuts.gold, locale)}, so the tips interlock by ${decimal(data.interlock, locale)} units.`,
      `Znak na siatce ${data.grid} na ${data.grid} jednostek z liniami co 8 jednostek. Ramiona wznoszą się w stosunku 3 do 4, grubość kreski wynosi ${decimal(data.stroke, locale)} jednostek, a szerokość kanału ${decimal(data.stream, locale)}. Cięcie srebrnego szewronu przebiega w x = ${decimal(data.cuts.silver, locale)}, a złotego w x = ${decimal(data.cuts.gold, locale)}, dzięki czemu końce zachodzą na siebie o ${decimal(data.interlock, locale)} jednostki.`,
    ]),
    table: { columns: t([['Parameter', 'Value'], ['Parametr', 'Wartość']]), rows },
  };
}

/** The range of sizes of a small drawing in the language of the page. */
const sizeRange = (text, locale) => (locale === 'en' ? text : text.replace(/^from /, 'od ').replace(' to ', '–'));

/** Draws the four drawings of the mark on their pixel grids and at their real size; returns the parts of the plate. */
function drawSmallDrawings(canvas, data, t, locale) {
  const tile = 145;
  const gap = (plateWidth - tile * data.drawings.length) / (data.drawings.length - 1);
  const { tones } = data;
  const parts = [];
  data.drawings.forEach((drawing, index) => {
    const x = index * (tile + gap);
    parts.push(rect(x, 0, tile, tile, tones.ground, { rx: 5 }));
    const cell = tile / drawing.pixels;
    for (let line = 1; line < drawing.pixels; line += 1) {
      parts.push(stroke(x + line * cell, 0, x + line * cell, tile, tones.line, { width: 0.5, opacity: 0.3 }), stroke(x, line * cell, x + tile, line * cell, tones.line, { width: 0.5, opacity: 0.3 }));
    }
    parts.push(chevrons(drawing.paths, x, 0, tile / 96, tones.silver, tones.gold));
    parts.push(rect(x, tile + 10, drawing.pixels + 12, drawing.pixels + 12, tones.ground, { rx: 3 }));
    parts.push(chevrons(drawing.paths, x + 6, tile + 16, drawing.pixels / 96, tones.silver, tones.gold));
  });
  canvas.raw(parts.join('\n'));
  data.drawings.forEach((drawing, index) => {
    const x = index * (tile + gap);
    const name = drawing.key === 'main' ? t(['Main', 'Główny']) : drawing.name;
    canvas.text(x + 72, tile + 24, `${drawing.pixels} px`, { kind: 'm' });
    canvas.text(x, tile + 88, name, { kind: 'h', maxWidth: tile });
    canvas.text(x, tile + 104, sizeRange(drawing.usedAt, locale), { kind: 'm', maxWidth: tile });
    // The values of the main drawing hold at 48 px, which the line above already gives; the table keeps the full wording.
    canvas.text(x, tile + 120, `${t(['stroke', 'kreska'])} ${localNumbers(drawing.stroke.replace(/ at .*$/, ''), locale)}`, { kind: 'm', maxWidth: tile });
    canvas.text(x, tile + 136, `${t(['stream', 'nurt'])} ${localNumbers(drawing.stream.replace(/ at .*$/, ''), locale)}`, { kind: 'm', maxWidth: tile });
    canvas.text(x, tile + 152, `${t(['cuts', 'cięcia'])} x = ${localNumbers(drawing.cuts.replace(' and ', locale === 'en' ? ' and ' : ' i '), locale)}`, { kind: 'm', maxWidth: tile });
  });
  return {
    height: tile + 160,
    title: t(['Drawings for small sizes', 'Rysunki na małe rozmiary']),
    caption: t([
      'Each drawing on the pixel grid of its smallest size, and beside its size label at the real size in pixels of the page.',
      'Każdy rysunek na siatce pikseli swojego najmniejszego rozmiaru, a obok etykiety rozmiaru w rzeczywistej wielkości w pikselach strony.',
    ]),
    description: t([
      `Four drawings of the mark side by side, each on its pixel grid: ${sentence(data.drawings.map((drawing) => `${drawing.key === 'main' ? 'the main drawing' : drawing.name} ${drawing.usedAt}`), 'en')}. The small drawings have square ends and no interlock, so that every face of a cut falls on a pixel edge.`,
      `Cztery rysunki znaku obok siebie, każdy na swojej siatce pikseli: ${sentence(data.drawings.map((drawing) => `${drawing.key === 'main' ? 'rysunek główny' : drawing.name} ${sizeRange(drawing.usedAt, 'pl')}`), 'pl')}. Małe rysunki mają proste końce i nie mają zazębienia, aby każda ściana cięcia leżała na krawędzi piksela.`,
    ]),
    table: {
      columns: t([['Drawing', 'Used at', 'Stroke', 'Stream', 'Cuts'], ['Rysunek', 'Używany przy', 'Kreska', 'Nurt', 'Cięcia']]),
      rows: data.drawings.map((drawing) => [
        drawing.key === 'main' ? t(['Main', 'Główny']) : drawing.name,
        sizeRange(drawing.usedAt, locale),
        localNumbers(drawing.stroke.replace(' at ', locale === 'en' ? ' at ' : ' przy '), locale),
        localNumbers(drawing.stream.replace(' at ', locale === 'en' ? ' at ' : ' przy '), locale),
        `x = ${localNumbers(drawing.cuts.replace(' and ', locale === 'en' ? ' and ' : ' i '), locale)}`,
      ]),
    },
  };
}

/** Draws the clear space around the mark and around the horizontal layout; returns the parts of the plate. */
function drawClearSpace(canvas, data, t, locale) {
  const height = 250;
  const { tones } = data;
  const parts = [];
  // The mark: a quarter of the height of its box on every side.
  const markTile = 250;
  const zoneW = data.box.width + 2 * data.markSpace;
  const zoneH = data.box.height + 2 * data.markSpace;
  const s = 216 / zoneH;
  const zx = (markTile - zoneW * s) / 2;
  const zy = (height - zoneH * s) / 2;
  parts.push(rect(0, 0, markTile, height, tones.ground, { rx: 6 }));
  parts.push(rect(zx, zy, zoneW * s, zoneH * s, tones.accent, { extra: ' fill-opacity="0.13"' }));
  parts.push(`<rect x="${round(zx)}" y="${round(zy)}" width="${round(zoneW * s)}" height="${round(zoneH * s)}" fill="none" stroke="${tones.accent}" stroke-opacity="0.7" stroke-dasharray="4 3"/>`);
  parts.push(rect(zx + data.markSpace * s, zy + data.markSpace * s, data.box.width * s, data.box.height * s, tones.ground));
  parts.push(place(canvas, data.mark, zx + (data.markSpace - data.box.x0) * s, zy + (data.markSpace - data.box.y0) * s, 96 * s, 96 * s));
  // The horizontal layout: the cap height x on every side.
  const lockupX = markTile + 20;
  const lockupTile = plateWidth - lockupX;
  const [, , vw, vh] = data.lockup.viewBox;
  const space = data.capHeight;
  const ls = (lockupTile - 24) / (vw + 2 * space);
  const lw = (vw + 2 * space) * ls;
  const lh = (vh + 2 * space) * ls;
  const lx = lockupX + (lockupTile - lw) / 2;
  const ly = (height - lh) / 2;
  parts.push(rect(lockupX, 0, lockupTile, height, tones.ground, { rx: 6 }));
  parts.push(rect(lx, ly, lw, lh, tones.accent, { extra: ' fill-opacity="0.13"' }));
  parts.push(`<rect x="${round(lx)}" y="${round(ly)}" width="${round(lw)}" height="${round(lh)}" fill="none" stroke="${tones.accent}" stroke-opacity="0.7" stroke-dasharray="4 3"/>`);
  parts.push(rect(lx + space * ls, ly + space * ls, vw * ls, vh * ls, tones.ground));
  parts.push(place(canvas, data.lockup, lx + space * ls, ly + space * ls, vw * ls, vh * ls));
  canvas.raw(parts.join('\n'));
  const label = (x, y, text) => canvas.paint(x, y, text, { fill: tones.accent, size: 11, anchor: 'middle' });
  const unit = decimal(data.markSpace, locale);
  label(markTile / 2, zy + (data.markSpace * s) / 2 + 4, unit);
  label(markTile / 2, zy + zoneH * s - (data.markSpace * s) / 2 + 4, unit);
  label(zx + (data.markSpace * s) / 2, height / 2 + 4, unit);
  label(zx + zoneW * s - (data.markSpace * s) / 2, height / 2 + 4, unit);
  label(lx + lw / 2, ly + (space * ls) / 2 + 4, 'x');
  label(lx + lw / 2, ly + lh - (space * ls) / 2 + 4, 'x');
  label(lx + (space * ls) / 2, height / 2 + 4, 'x');
  label(lx + lw - (space * ls) / 2, height / 2 + 4, 'x');
  wrap(t([`Mark: ${unit} units, a quarter of the box height`, `Znak: ${unit} jednostek, jedna czwarta wysokości pola`]), markTile).forEach((line, index) => canvas.text(0, height + 20 + index * 15, line, { kind: 'm', maxWidth: markTile }));
  canvas.text(lockupX, height + 20, t(['Layouts: x, the cap height of the wordmark', 'Układy: x, wysokość wersalików logotypu']), { kind: 'm', maxWidth: lockupTile });
  return {
    height: height + 42,
    title: t(['Clear space', 'Pole ochronne']),
    caption: t([
      'The tinted band is kept free of any other element; the dashed line is its outer edge.',
      'Zabarwiony pas pozostaje wolny od innych elementów; linia przerywana jest jego zewnętrzną krawędzią.',
    ]),
    description: t([
      `Two plates. The mark alone with a band of ${unit} units on every side, a quarter of the height of its box of ${decimal(data.box.height, locale)} units. The horizontal layout with a band of x, the cap height of the wordmark, on every side.`,
      `Dwie plansze. Sam znak z pasem ${unit} jednostek z każdej strony, czyli jedną czwartą wysokości pola znaku równej ${decimal(data.box.height, locale)} jednostki. Układ poziomy z pasem x, czyli wysokości wersalików logotypu, z każdej strony.`,
    ]),
    table: {
      columns: t([['Element', 'Clear space', 'On every side'], ['Element', 'Pole ochronne', 'Z każdej strony']]),
      rows: [
        [t(['Mark', 'Znak']), t([`${unit} units of the 96 grid`, `${unit} jednostek siatki 96`]), t([`a quarter of the box height (${decimal(data.box.height, locale)})`, `jedna czwarta wysokości pola (${decimal(data.box.height, locale)})`])],
        [t(['Layouts', 'Układy łączone']), 'x', t(['the cap height of the wordmark', 'wysokość wersalików logotypu'])],
      ],
    },
  };
}

/** The roles of the tokens in the language of the page; a token without a role stops the generator, so a new token is never drawn without its name. */
const tokenRoles = {
  graphite: ['main ground', 'grafit'],
  graphite_soft: ['soft ground', 'grafit pomocniczy'],
  black_deep: ['foil and metal', 'głęboka czerń'],
  silver: ['step back', 'srebro'],
  gold: ['step forward', 'złoto'],
  ink: ['ink on light', 'atrament'],
  gold_deep: ['gold on light', 'złoto głębokie'],
  paper: ['light ground', 'papier'],
  paper_warm: ['warm light ground', 'papier ciepły'],
  gold_ground: ['gold ground', 'złoto jasne'],
  caption: ['captions', 'szarość podpisów'],
  cyan: ['the pipe |>', 'cyjan potoku'],
  gold_text: ['gold for text', 'złoto tekstowe'],
};

/** The name of a token in a sentence of the page. */
const tokenName = (token, t) => {
  const role = tokenRoles[token];
  if (!role) throw new Error(`charts: the token ${token} of branding/identity.json has no role in website/scripts/charts/brand-definitions.mjs`);
  return t(role);
};

/** Draws the swatches of the palette with the contrast of each colour on graphite and on paper, and the pairs of the tones; returns the parts of the plate. */
function drawPalette(canvas, data, t, locale) {
  const columns = 4;
  const gap = 12;
  const card = (plateWidth - gap * (columns - 1)) / columns;
  const swatch = 62;
  const cardHeight = swatch + 72;
  const graphite = data.tokens.find((entry) => entry.token === 'graphite').hex;
  const paper = data.tokens.find((entry) => entry.token === 'paper').hex;
  const textOn = (hex) => (contrast(hex, paper) >= contrast(hex, graphite) ? paper : graphite);
  const parts = [];
  data.tokens.forEach((entry, index) => {
    const x = (index % columns) * (card + gap);
    const y = Math.floor(index / columns) * (cardHeight + 10);
    parts.push(rect(x, y, card, swatch, entry.hex, { rx: 6, extra: ' stroke="#7C8390" stroke-opacity="0.35"' }));
  });
  canvas.raw(parts.join('\n'));
  data.tokens.forEach((entry, index) => {
    const x = (index % columns) * (card + gap);
    const y = Math.floor(index / columns) * (cardHeight + 10);
    canvas.paint(x + 10, y + swatch - 10, entry.hex, { fill: textOn(entry.hex), size: 11.5, mono: true });
    canvas.text(x, y + swatch + 18, tokenName(entry.token, t), { kind: 'h', maxWidth: card });
    canvas.text(x, y + swatch + 34, entry.token, { kind: 'v', maxWidth: card });
    canvas.text(x, y + swatch + 50, t([`on graphite ${ratio(entry.onGraphite, locale)}`, `na grafitowym ${ratio(entry.onGraphite, locale)}`]), { kind: 'm', maxWidth: card });
    canvas.text(x, y + swatch + 65, t([`on paper ${ratio(entry.onPaper, locale)}`, `na papierze ${ratio(entry.onPaper, locale)}`]), { kind: 'm', maxWidth: card });
  });
  const rowsOfCards = Math.ceil(data.tokens.length / columns);
  const top = rowsOfCards * (cardHeight + 10) + 14;
  canvas.text(0, top, t(['Pairs of the tones (WCAG 2.1)', 'Pary tonów (WCAG 2.1)']), { kind: 'h' });
  const chipGap = 14;
  const chipColumns = 2;
  const chip = (plateWidth - chipGap * (chipColumns - 1)) / chipColumns;
  const chipParts = [];
  data.pairs.forEach((pair, index) => {
    const x = (index % chipColumns) * (chip + chipGap);
    const y = top + 14 + Math.floor(index / chipColumns) * 56;
    chipParts.push(rect(x, y, 64, 44, pair.secondHex, { rx: 5, extra: ' stroke="#7C8390" stroke-opacity="0.35"' }));
  });
  canvas.raw(chipParts.join('\n'));
  data.pairs.forEach((pair, index) => {
    const x = (index % chipColumns) * (chip + chipGap);
    const y = top + 14 + Math.floor(index / chipColumns) * 56;
    canvas.paint(x + 32, y + 29, 'Aa', { fill: pair.firstHex, size: 19, weight: 700, anchor: 'middle' });
    canvas.text(x + 74, y + 18, `${tokenName(pair.first, t)} / ${tokenName(pair.second, t)}`, { kind: 'm', maxWidth: chip - 74 });
    canvas.text(x + 74, y + 35, ratio(pair.ratio, locale), { kind: 'v', maxWidth: chip - 74 });
  });
  const strongest = [...data.tokens].sort((a, b) => b.onGraphite - a.onGraphite)[0];
  return {
    height: top + 14 + Math.ceil(data.pairs.length / chipColumns) * 56,
    title: t(['Palette', 'Paleta kolorów']),
    caption: t([
      'Contrast computed from the HEX of each token by WCAG 2.1; the gold on light keeps 3 : 1 for the mark and lines, not for text.',
      'Kontrast obliczono według WCAG 2.1 na podstawie wartości HEX każdego tokenu. Złoto głębokie na jasnym tle spełnia próg 3 : 1 dla znaków graficznych i linii, lecz nie dla tekstu.',
    ]),
    description: t([
      `${data.tokens.length} swatches of the colour tokens, each with its HEX value and its contrast on graphite and on paper; the highest contrast on graphite has ${tokenName(strongest.token, t)}, ${ratio(strongest.onGraphite, locale)}. Below, ${data.pairs.length} pairs of tones: ${sentence(data.pairs.map((pair) => `${tokenName(pair.first, t)} on ${tokenName(pair.second, t)} ${ratio(pair.ratio, locale)}`), 'en')}.`,
      `${data.tokens.length} próbek tokenów kolorów, każda z wartością HEX i kontrastem na tle grafitowym i na papierze; największy kontrast na grafitowym ma ${tokenName(strongest.token, t)}, ${ratio(strongest.onGraphite, locale)}. Poniżej ${data.pairs.length} par tonów: ${sentence(data.pairs.map((pair) => `${tokenName(pair.first, t)} / ${tokenName(pair.second, t)} ${ratio(pair.ratio, locale)}`), 'pl')}.`,
    ]),
    table: {
      columns: t([
        ['Token', 'Role', 'HEX', 'sRGB', 'CMYK FOGRA39', 'CMYK FOGRA47', 'On graphite', 'On paper'],
        ['Token', 'Rola', 'HEX', 'sRGB', 'CMYK FOGRA39', 'CMYK FOGRA47', 'Na grafitowym', 'Na papierze'],
      ]),
      rows: data.tokens.map((entry) => [entry.token, tokenName(entry.token, t), entry.hex, entry.srgb ?? '', entry.coated ?? '', entry.uncoated ?? '', ratio(entry.onGraphite, locale), ratio(entry.onPaper, locale)]),
    },
  };
}

/** Draws the wordmark with its cap line, x-height and the gap between the words, and the pair corrections with the closest approach of the letters; returns the parts of the plate. */
function drawWordmark(canvas, data, t, locale) {
  const tileHeight = 190;
  const { tones } = data;
  const s = 0.56;
  const left = 28;
  const baseline = 128;
  const capLine = baseline - 100 * s;
  const xLine = baseline - data.xHeight * s;
  const [, vy, vw, vh] = data.artwork.viewBox;
  const parts = [rect(0, 0, plateWidth, tileHeight, tones.ground, { rx: 6 })];
  for (const y of [capLine, xLine, baseline]) parts.push(stroke(12, y, plateWidth - 12, y, tones.line, { width: 0.8, dash: '4 3', opacity: 0.7 }));
  parts.push(place(canvas, data.artwork, left, baseline + vy * s, vw * s, vh * s));
  const [first, second] = data.words;
  const gapStart = left + first.x1 * s;
  const gapEnd = left + second.x0 * s;
  parts.push(stroke(gapStart, baseline + 14, gapEnd, baseline + 14, tones.accent, { width: 1.2 }));
  parts.push(stroke(gapStart, baseline + 9, gapStart, baseline + 19, tones.accent, { width: 1.2 }), stroke(gapEnd, baseline + 9, gapEnd, baseline + 19, tones.accent, { width: 1.2 }));
  canvas.raw(parts.join('\n'));
  canvas.paint(plateWidth - 14, capLine - 5, t(['cap height 100', 'wersaliki 100']), { fill: tones.line, size: 10.5, anchor: 'end' });
  canvas.paint(plateWidth - 14, xLine + 13, t([`x-height ${decimal(data.xHeight, locale)}`, `wysokość x ${decimal(data.xHeight, locale)}`]), { fill: tones.line, size: 10.5, anchor: 'end' });
  canvas.paint(plateWidth - 14, baseline - 5, t(['baseline 0', 'linia pisma 0']), { fill: tones.line, size: 10.5, anchor: 'end' });
  canvas.paint((gapStart + gapEnd) / 2, baseline + 34, decimal(data.wordGap, locale), { fill: tones.accent, size: 11, anchor: 'middle' });
  const sign = (value) => (value > 0 ? `+${value}` : `${value}`.replace('-', '−'));
  canvas.paint(left + (first.x0 * s + first.x1 * s) / 2, 26, `${data.family} ${data.weights[0]} · ${t(['tracking', 'odstęp międzyliterowy'])} ${sign(data.tracking[0])}‰`, { fill: tones.line, size: 11, anchor: 'middle' });
  canvas.paint(left + (second.x0 * s + second.x1 * s) / 2, 26, `${data.family} ${data.weights[1]} · ${sign(data.tracking[1])}‰`, { fill: tones.line, size: 11, anchor: 'middle' });

  const top = tileHeight + 26;
  canvas.text(0, top, t(['Pair corrections (per mille of the em)', 'Korekty par liter (promile firetu)']), { kind: 'h' });
  canvas.text(380, top, t(['Closest approach (cap units)', 'Najmniejsza odległość (wersaliki)']), { kind: 'h' });
  const axis = 180;
  const largest = Math.max(...data.pairs.map((pair) => Math.abs(pair.value)));
  const scale = 140 / largest;
  const widest = Math.max(...data.pairs.map((pair) => pair.gap ?? 0));
  data.pairs.forEach((pair, index) => {
    const y = top + 14 + index * 22;
    canvas.text(36, y + 11, pair.letters, { kind: 'v', anchor: 'end' });
    canvas.track(axis - 140, y, 280, 14);
    const width = Math.max(2, Math.abs(pair.value) * scale);
    canvas.bar(pair.value >= 0 ? axis : axis - width, y, width, 14, pair.value >= 0 ? 's1' : 's2');
    canvas.text(axis + 150, y + 11, sign(pair.value), { kind: 'v' });
    if (pair.gap !== null) {
      canvas.track(380, y, 200, 14);
      canvas.bar(380, y, (pair.gap / widest) * 200, 14, pair.gap === Math.min(...data.pairs.map((entry) => entry.gap ?? Infinity)) ? 's5' : 's3');
      canvas.text(590, y + 11, decimal(pair.gap, locale, 1), { kind: 'v' });
    }
  });
  canvas.line(axis, top + 8, axis, top + 14 + data.pairs.length * 22, { dash: true });
  const narrowest = [...data.pairs].filter((pair) => pair.gap !== null).sort((a, b) => a.gap - b.gap)[0];
  return {
    height: top + 18 + data.pairs.length * 22,
    title: t(['Wordmark', 'Logotyp']),
    caption: t([
      `${data.family}: Danaco in ${data.weights[0]}, Nurt in ${data.weights[1]}; the gap between the words is ${decimal(data.wordGap, locale)} cap units and N, r and t are cut at 3 : 4 by ${decimal(data.bevel, locale)} per mille.`,
      `${data.family}: Danaco w grubości ${data.weights[0]}, Nurt w ${data.weights[1]}; odstęp między słowami wynosi ${decimal(data.wordGap, locale)} jednostek wersalika, a N, r i t mają ścięcia 3 : 4 po ${decimal(data.bevel, locale)} promili.`,
    ]),
    description: t([
      `The wordmark on graphite with its cap line, x-height of ${decimal(data.xHeight, locale)} and baseline, and the gap of ${decimal(data.wordGap, locale)} cap units between Danaco and Nurt. Below, the pair corrections from ${sign(Math.min(...data.pairs.map((pair) => pair.value)))} to ${sign(largest)} per mille and the closest approach of each pair; the narrowest is ${narrowest.letters}, ${decimal(narrowest.gap, locale, 1)} cap units.`,
      `Logotyp na grafitowym tle z linią wersalików, wysokością x ${decimal(data.xHeight, locale)} i linią pisma oraz odstępem ${decimal(data.wordGap, locale)} jednostek wersalika między Danaco i Nurt. Poniżej korekty par od ${sign(Math.min(...data.pairs.map((pair) => pair.value)))} do ${sign(largest)} promili i najmniejsze zbliżenie każdej pary; najwęższa jest para ${narrowest.letters}, ${decimal(narrowest.gap, locale, 1)} jednostki wersalika.`,
    ]),
    table: {
      columns: t([['Pair', 'Correction (‰)', 'Closest approach'], ['Para', 'Korekta (‰)', 'Najmniejsze zbliżenie']]),
      rows: data.pairs.map((pair) => [pair.letters, sign(pair.value), pair.gap === null ? '' : decimal(pair.gap, locale, 1)]),
    },
  };
}

/** The names of the layouts in the language of the page. */
const layoutNames = {
  mark: ['Mark', 'Znak'],
  horizontal: ['Horizontal', 'Poziomy'],
  compact: ['Compact', 'Zwarty'],
  vertical: ['Vertical', 'Pionowy'],
  wordmark: ['Wordmark', 'Logotyp'],
};

/** The name of a layout; a layout without a name stops the generator. */
const layoutName = (layout, t) => {
  if (!layoutNames[layout]) throw new Error(`charts: the layout ${layout} of branding/identity.md has no name in website/scripts/charts/brand-definitions.mjs`);
  return t(layoutNames[layout]);
};

/** Draws one layout on its tile with the height of the mark and the gap to the name in cap heights; returns the bottom of the tile. */
function drawLayoutTile(canvas, layout, data, x, y, w, h, t, locale) {
  const { tones } = data;
  const [vx, vy, vw, vh] = layout.artwork.viewBox;
  const s = Math.min((w - 90) / vw, (h - 50) / vh);
  const ox = x + (w - vw * s) / 2;
  const oy = y + (h - vh * s) / 2 + 6;
  const parts = [rect(x, y, w, h, tones.ground, { rx: 6 }), place(canvas, layout.artwork, ox, oy, vw * s, vh * s)];
  const markHeight = layout.markHeight * 100;
  const markWidth = markHeight * data.markAspect;
  const gap = layout.gap * 100;
  const px = (value) => ox + (value - vx) * s;
  const py = (value) => oy + (value - vy) * s;
  let markLeft;
  let markTop;
  if (layout.name === 'vertical') {
    markLeft = (vw - markWidth) / 2;
    markTop = 0;
    const gx = px(markLeft + markWidth) + 10;
    parts.push(stroke(gx, py(markHeight), gx, py(markHeight + gap), tones.accent, { width: 1.2 }), stroke(gx - 4, py(markHeight), gx + 4, py(markHeight), tones.accent, { width: 1.2 }), stroke(gx - 4, py(markHeight + gap), gx + 4, py(markHeight + gap), tones.accent, { width: 1.2 }));
  } else {
    markLeft = 0;
    markTop = vy;
    const gy = py(-118);
    parts.push(stroke(px(markWidth), gy, px(markWidth + gap), gy, tones.accent, { width: 1.2 }), stroke(px(markWidth), gy - 4, px(markWidth), gy + 4, tones.accent, { width: 1.2 }), stroke(px(markWidth + gap), gy - 4, px(markWidth + gap), gy + 4, tones.accent, { width: 1.2 }));
  }
  const bx = px(markLeft) - 10;
  parts.push(stroke(bx, py(markTop), bx, py(markTop + markHeight), tones.accent, { width: 1.2 }), stroke(bx - 4, py(markTop), bx + 4, py(markTop), tones.accent, { width: 1.2 }), stroke(bx - 4, py(markTop + markHeight), bx + 4, py(markTop + markHeight), tones.accent, { width: 1.2 }));
  canvas.raw(parts.join('\n'));
  canvas.paint(bx - 6, py(markTop + markHeight / 2) + 4, `${decimal(layout.markHeight, locale)} x`, { fill: tones.accent, size: 11, anchor: 'end' });
  if (layout.name === 'vertical') {
    canvas.paint(px(markLeft + markWidth) + 18, py(markHeight + gap / 2) + 4, `${decimal(layout.gap, locale)} x`, { fill: tones.accent, size: 11 });
  } else {
    canvas.paint(px(markWidth + gap / 2), py(-118) - 8, `${decimal(layout.gap, locale)} x`, { fill: tones.accent, size: 11, anchor: 'middle' });
  }
  canvas.text(x, y + h + 18, `${layoutName(layout.name, t)}: ${t(['mark', 'znak'])} ${decimal(layout.markHeight, locale)} x, ${t(['gap', 'odstęp'])} ${decimal(layout.gap, locale)} x`, { kind: 'm', maxWidth: w });
  return y + h + 26;
}

/** Draws the three layouts; returns the parts of the plate. */
function drawLayouts(canvas, data, t, locale) {
  const [horizontal, compact, vertical] = data.layouts;
  const firstBottom = drawLayoutTile(canvas, horizontal, data, 0, 0, plateWidth, 150, t, locale);
  const half = (plateWidth - 20) / 2;
  drawLayoutTile(canvas, compact, data, 0, firstBottom + 8, half, 170, t, locale);
  const bottom = drawLayoutTile(canvas, vertical, data, half + 20, firstBottom + 8, half, 170, t, locale);
  return {
    height: bottom,
    title: t(['Layouts', 'Układy łączone']),
    caption: t([
      'x is the cap height of the wordmark; the brackets give the height of the mark and the gap between the mark and the name.',
      'x to wysokość wersalików logotypu; nawiasy podają wysokość znaku i odstęp między znakiem a nazwą.',
    ]),
    description: t([
      `Three layouts on graphite: ${sentence(data.layouts.map((layout) => `${layoutName(layout.name, t).toLowerCase()} with the mark ${decimal(layout.markHeight, locale)} cap heights tall and a gap of ${decimal(layout.gap, locale)}`), 'en')}. The compact layout carries the name Nurt alone, the vertical one centres the wordmark under the mark.`,
      `Trzy układy na grafitowym tle: ${sentence(data.layouts.map((layout) => `${layoutName(layout.name, t).toLowerCase()} ze znakiem o wysokości ${decimal(layout.markHeight, locale)} wysokości wersalików i odstępem ${decimal(layout.gap, locale)}`), 'pl')}. Układ zwarty zawiera wyłącznie nazwę Nurt, a układ pionowy umieszcza logotyp centralnie pod znakiem.`,
    ]),
    table: {
      columns: t([['Layout', 'Height of the mark', 'Gap to the name', 'Shift of the centre'], ['Układ', 'Wysokość znaku', 'Odstęp do nazwy', 'Przesunięcie środka']]),
      rows: data.layouts.map((layout) => [layoutName(layout.name, t), `${decimal(layout.markHeight, locale)} x`, `${decimal(layout.gap, locale)} x`, layout.shift === null ? '' : t([`${decimal(layout.shift, locale)} cap units`, `${decimal(layout.shift, locale)} jedn. wersalika`])]),
    },
  };
}

/** The names of the grounds of identity.md in the language of the page, by the column of the matrix and by the row of the table of grounds. */
const groundNames = {
  graphite: ['graphite', 'grafit'],
  'deep black': ['deep black', 'głęboka czerń'],
  light: ['light', 'jasne'],
  'warm light': ['warm light', 'ciepłe jasne'],
  gold: ['gold', 'złote'],
  'graphite+trace': ['graphite + trace', 'grafit + ślad'],
  'light+trace': ['light + trace', 'jasne + ślad'],
  Graphite: ['Graphite', 'Grafit'],
  'Deep black': ['Deep black', 'Głęboka czerń'],
  Light: ['Light', 'Jasne'],
  'Warm light': ['Warm light', 'Ciepłe jasne'],
  'Warm gold': ['Warm gold', 'Ciepłe złote'],
  'Graphite with the trace of the stream': ['Graphite with trace', 'Grafit ze śladem'],
  'Light with the trace of the stream': ['Light with trace', 'Jasne ze śladem'],
};

/** The name of a ground; a ground without a name stops the generator. */
const groundName = (name, t) => {
  if (!groundNames[name]) throw new Error(`charts: the ground "${name}" of branding/identity.md has no name in website/scripts/charts/brand-definitions.mjs`);
  return t(groundNames[name]);
};

/** A badge of the measured contrast or of the material rule in the corner of a cell, with a tick for an allowed pairing. */
function badge(canvas, x, y, allowed, value, locale) {
  const label = value === null ? '' : decimal(value, locale, 1);
  const width = 18 + label.length * 6.4;
  canvas.raw(rect(x - width, y - 15, width, 15, '#000000', { rx: 3, extra: ' fill-opacity="0.62"' }));
  if (allowed) {
    canvas.raw(`<polyline class="ch-tick" points="${round(x - width + 4)},${round(y - 7.5)} ${round(x - width + 6.5)},${round(y - 4.5)} ${round(x - width + 11)},${round(y - 11)}"/>`);
  } else {
    canvas.raw(`<path class="ch-cross" d="M${round(x - width + 4.5)} ${round(y - 11.5)}L${round(x - width + 10.5)} ${round(y - 4)}M${round(x - width + 10.5)} ${round(y - 11.5)}L${round(x - width + 4.5)} ${round(y - 4)}"/>`);
  }
  if (label) canvas.paint(x - 3, y - 4, label, { fill: '#FFFFFF', size: 10, anchor: 'end' });
}

/** Draws the matrix of the ten variants on the seven grounds, each cell with the mark in the variant on the ground file and the measured contrast; returns the parts of the plate. */
function drawPairings(canvas, data, t, locale) {
  const labelWidth = 108;
  const cellGap = 4;
  const cell = (plateWidth - labelWidth - cellGap * (data.columns.length - 1)) / data.columns.length;
  const cellHeight = 54;
  const top = 40;
  data.columns.forEach((column, index) => {
    const x = labelWidth + index * (cell + cellGap) + cell / 2;
    const lines = groundName(column, t).split(' + ').flatMap((part, partIndex) => wrap(partIndex > 0 ? `+ ${part}` : part, cell));
    lines.forEach((line, lineIndex) => canvas.text(x, 14 + lineIndex * 14 + (lines.length === 1 ? 7 : 0), line, { kind: 'm', anchor: 'middle', maxWidth: cell + 2 }));
  });
  data.variants.forEach((variant, row) => {
    const y = top + row * (cellHeight + 4);
    canvas.text(labelWidth - 8, y + cellHeight / 2 + 4, variant.name, { kind: 'v', anchor: 'end', maxWidth: labelWidth - 8 });
    variant.cells.forEach((entry, index) => {
      const x = labelWidth + index * (cell + cellGap);
      const ground = data.grounds[index];
      const groundId = symbol(canvas, ground.artwork, ground.base, { slice: true });
      const markId = symbol(canvas, variant.artwork, `mark-${variant.name}`);
      canvas.raw(`<svg x="${round(x)}" y="${round(y)}" width="${round(cell)}" height="${cellHeight}" aria-hidden="true">${use(groundId, 0, 0, cell, cellHeight)}${use(markId, (cell - 40) / 2, 4, 40, 40)}${entry.allowed ? '' : `<rect class="ch-dim" width="${round(cell)}" height="${cellHeight}"/>`}</svg>`);
      canvas.raw(`<rect class="ch-cell" x="${round(x)}" y="${round(y)}" width="${round(cell)}" height="${cellHeight}" rx="3"/>`);
      badge(canvas, x + cell - 3, y + cellHeight - 3, entry.allowed, entry.ratio, locale);
    });
  });
  const allowed = data.variants.reduce((sum, variant) => sum + variant.cells.filter((entry) => entry.allowed).length, 0);
  const total = data.variants.length * data.columns.length;
  return {
    height: top + data.variants.length * (cellHeight + 4),
    title: t(['Variants on the grounds', 'Warianty na tłach']),
    caption: t([
      'A pairing is allowed when the mark keeps 3 : 1 and the lettering 4.5 : 1 against the ground (WCAG 2.1); metal and emboss follow the material rule. The number is the measured contrast of the mark.',
      'Zestawienie jest dozwolone, gdy znak zachowuje względem tła 3 : 1, a liternictwo 4,5 : 1 (WCAG 2.1); metal i tłoczenie podlegają zasadzie materiału. Liczba to zmierzony kontrast znaku.',
    ]),
    description: t([
      `A matrix of ${data.variants.length} variants of the mark on ${data.columns.length} grounds, each cell drawn from the production file of the variant on the file of the ground. ${allowed} of ${total} pairings are allowed and carry a tick; the others are dimmed and carry a cross.`,
      `Macierz ${data.variants.length} wariantów znaku na ${data.columns.length} tłach; każda komórka jest narysowana z pliku produkcyjnego wariantu na pliku tła. Dozwolonych jest ${allowed} z ${total} zestawień i mają one znak zaznaczenia; pozostałe są przygaszone i przekreślone.`,
    ]),
    table: {
      columns: [t(['Variant', 'Wariant']), ...data.columns.map((column) => groundName(column, t))],
      rows: data.variants.map((variant) => [
        variant.name,
        ...variant.cells.map((entry) => `${entry.allowed ? t(['yes', 'tak']) : t(['no', 'nie'])}${entry.ratio === null ? '' : ` (${decimal(entry.ratio, locale, 1)})`}`),
      ]),
    },
  };
}

/** Draws the minimum sizes of each layout in ink, foil and blind emboss as bars in millimetres, with the screen size beside the name; returns the parts of the plate. */
function drawMinimumSizes(canvas, data, t, locale) {
  const legendBottom = canvas.legend(2, [
    { tone: 's1', label: t(['ink in print', 'farba w druku']) },
    { tone: 's2', label: t(['hot foil', 'folia na gorąco']) },
    { tone: 's3', label: t(['blind emboss', 'tłoczenie ślepe']) },
  ]);
  const labelWidth = 118;
  const barX = labelWidth + 10;
  const barWidth = plateWidth - barX - 70;
  const largest = Math.max(...data.layouts.map((layout) => layout.emboss));
  let y = legendBottom + 14;
  for (const layout of data.layouts) {
    canvas.text(labelWidth, y + 14, layoutName(layout.layout, t), { kind: 'h', anchor: 'end', maxWidth: labelWidth });
    canvas.text(labelWidth, y + 30, `${t(['screen', 'ekran'])} ${layout.screen.split(',')[0].replace(/ \(S\d+\)/, '')}`, { kind: 'm', anchor: 'end', maxWidth: labelWidth });
    [['ink', 's1'], ['foil', 's2'], ['emboss', 's3']].forEach(([medium, tone], index) => {
      const top = y + index * 13;
      canvas.track(barX, top, barWidth, 10);
      canvas.bar(barX, top, Math.max(2, (layout[medium] / largest) * barWidth), 10, tone);
      canvas.text(barX + barWidth + 6, top + 9, `${decimal(layout[medium], locale, 1)} mm`, { kind: 'v' });
    });
    y += 54;
  }
  const widest = [...data.layouts].sort((a, b) => b.emboss - a.emboss)[0];
  return {
    height: y - 8,
    title: t(['Minimum sizes', 'Rozmiary minimalne']),
    caption: t([
      'Width of the whole layout, the mark alone by its height; the values of foil and emboss are computed from the outlines.',
      'Szerokość całego układu, a samego znaku jego wysokość; wartości dla folii i tłoczenia obliczono z obrysów.',
    ]),
    description: t([
      `Bars of the minimum size of ${data.layouts.length} layouts in millimetres for ink, hot foil and blind emboss, with the smallest screen size beside each name. Blind emboss needs the most room, up to ${decimal(widest.emboss, locale, 1)} mm for the ${layoutName(widest.layout, t).toLowerCase()} layout.`,
      `Słupki rozmiaru minimalnego ${data.layouts.length} układów w milimetrach dla farby, folii na gorąco i tłoczenia ślepego, z najmniejszym rozmiarem ekranowym obok nazwy. Najwięcej miejsca wymaga tłoczenie ślepe, do ${decimal(widest.emboss, locale, 1)} mm dla układu ${layoutName(widest.layout, t).toLowerCase()}.`,
    ]),
    table: {
      columns: t([['Layout', 'Screen', 'Ink in print', 'Hot foil', 'Blind emboss'], ['Układ', 'Ekran', 'Farba w druku', 'Folia na gorąco', 'Tłoczenie ślepe']]),
      rows: data.layouts.map((layout) => [
        layoutName(layout.layout, t),
        locale === 'en' ? layout.screen : layout.screen.replace(' main', ' główny'),
        `${decimal(layout.ink, locale, 1)} mm`,
        `${decimal(layout.foil, locale, 1)} mm`,
        `${decimal(layout.emboss, locale, 1)} mm`,
      ]),
    },
  };
}

/** Draws each ground with the marks of the variants allowed on it; returns the parts of the plate. */
function drawVariantChoice(canvas, data, t, locale) {
  const columns = 4;
  const gap = 12;
  const tile = (plateWidth - gap * (columns - 1)) / columns;
  const tileHeight = 96;
  const rowHeight = tileHeight + 100;
  data.grounds.forEach((ground, index) => {
    const x = (index % columns) * (tile + gap);
    const y = Math.floor(index / columns) * rowHeight;
    const marks = ground.variants.map((variant, position) => {
      const perRow = Math.min(3, ground.variants.length);
      const rowCount = Math.ceil(ground.variants.length / 3);
      const column = position % 3;
      const line = Math.floor(position / 3);
      const mx = (tile - perRow * 38) / 2 + column * 38 + 3;
      const my = (tileHeight - rowCount * 40) / 2 + line * 40 + 4;
      return use(symbol(canvas, variant.artwork, `mark-${variant.name}`), mx, my, 32, 32);
    });
    const groundId = symbol(canvas, ground.artwork, ground.base, { slice: true });
    canvas.raw(`<svg x="${round(x)}" y="${round(y)}" width="${round(tile)}" height="${tileHeight}" aria-hidden="true">${use(groundId, 0, 0, tile, tileHeight)}${marks.join('')}</svg>`);
    canvas.raw(`<rect class="ch-cell" x="${round(x)}" y="${round(y)}" width="${round(tile)}" height="${tileHeight}" rx="4"/>`);
    canvas.text(x, y + tileHeight + 17, groundName(ground.name, t), { kind: 'h', maxWidth: tile });
    canvas.text(x, y + tileHeight + 32, ground.hex, { kind: 'v', maxWidth: tile });
    wrap(ground.variants.map((variant) => variant.name).join(', '), tile).slice(0, 3).forEach((line, lineIndex) => canvas.text(x, y + tileHeight + 48 + lineIndex * 14, line, { kind: 'm', maxWidth: tile }));
  });
  const rows = Math.ceil(data.grounds.length / columns);
  return {
    height: rows * rowHeight - 36,
    title: t(['The variant follows the ground', 'Wariant wynika z tła']),
    caption: t([
      'Each ground with the variants of the mark allowed on it by the matrix of pairings.',
      'Każde tło z wariantami znaku, które dopuszcza na nim macierz zestawień.',
    ]),
    description: t([
      `${data.grounds.length} grounds, each drawn from its file with the marks of the allowed variants: ${sentence(data.grounds.map((ground) => `${groundName(ground.name, t).toLowerCase()} ${ground.variants.map((variant) => variant.name).join(', ')}`), 'en')}.`,
      `${data.grounds.length} teł, każde narysowane z jego pliku ze znakami dozwolonych wariantów: ${sentence(data.grounds.map((ground) => `${groundName(ground.name, t).toLowerCase()}: ${ground.variants.map((variant) => variant.name).join(', ')}`), 'pl')}.`,
    ]),
    table: {
      columns: t([['Ground', 'HEX', 'Allowed variants'], ['Tło', 'HEX', 'Dozwolone warianty']]),
      rows: data.grounds.map((ground) => [groundName(ground.name, t), ground.hex, ground.variants.map((variant) => variant.name).join(', ')]),
    },
  };
}

/** The labels of the forbidden uses in the language of the page, by the kind found in identity.md. */
const forbiddenLabels = {
  swap: ['Swapped tones', 'Zamienione tony'],
  stretch: ['Stretched or squeezed', 'Rozciągnięcie lub ściśnięcie'],
  mirror: ['Mirrored', 'Odbicie lustrzane'],
  outline: ['Outlined', 'Obrys'],
  shadow: ['Shadow or glow', 'Cień lub poświata'],
  contrast: ['Ground below 3 : 1', 'Tło poniżej 3 : 1'],
  busy: ['Busy background', 'Tło zatłoczone'],
  rotate: ['Rotated', 'Obrót'],
  typeface: ['Another typeface', 'Inny krój pisma'],
  stroke: ['Changed stroke', 'Zmieniona kreska'],
  crowd: ['Crowded clear space', 'Naruszone pole ochronne'],
  gradient: ['Gradient outside the system', 'Gradient spoza systemu'],
};

/** The drawing of one forbidden use in a tile of w x h at (0, 0): the mark of the paths treated as the use describes; `id` keeps the filters and gradients apart. */
function forbiddenDrawing(kind, data, w, h, id) {
  const { tones, paths } = data;
  const size = 70;
  const s = size / 96;
  const x = (w - size) / 2;
  const y = (h - size) / 2;
  const centre = `${round(w / 2)} ${round(h / 2)}`;
  const ground = rect(0, 0, w, h, tones.graphite);
  switch (kind) {
    case 'swap':
      return ground + chevrons(paths, x, y, s, tones.gold, tones.silver);
    case 'stretch':
      return ground + `<g transform="translate(${centre}) scale(1.55 0.72) translate(${round(-w / 2)} ${round(-h / 2)})">${chevrons(paths, x, y, s, tones.silver, tones.gold)}</g>`;
    case 'mirror':
      return ground + `<g transform="translate(${centre}) scale(1 -1) rotate(180) translate(${round(-w / 2)} ${round(-h / 2)})">${chevrons(paths, x, y, s, tones.silver, tones.gold)}</g>`;
    case 'outline':
      return ground + `<g transform="translate(${round(x)} ${round(y)}) scale(${round(s * 1000) / 1000})" fill="none" stroke-width="2.2"><path stroke="${tones.silver}" d="${paths.left}"/><path stroke="${tones.gold}" d="${paths.right}"/></g>`;
    case 'shadow':
      return ground + `<defs><filter id="${id}-shadow" x="-40%" y="-40%" width="180%" height="180%"><feDropShadow dx="0" dy="0" stdDeviation="5" flood-color="${tones.gold}" flood-opacity="0.9"/></filter></defs>` + chevrons(paths, x, y, s, tones.silver, tones.gold, ` filter="url(#${id}-shadow)"`);
    case 'contrast':
      return rect(0, 0, w, h, tones.paper) + chevrons(paths, x, y, s, tones.silver, tones.gold);
    case 'busy': {
      const stripes = ['#4FD1F5', tones.gold_ground, '#D96A5B', tones.silver, '#6BB37E', tones.gold].map((colour, index) => rect(index * (w / 6), 0, w / 6, h, colour)).join('');
      return stripes + chevrons(paths, x, y, s, tones.silver, tones.gold);
    }
    case 'rotate':
      return ground + `<g transform="rotate(28 ${centre})">${chevrons(paths, x, y, s, tones.silver, tones.gold)}</g>`;
    case 'typeface':
      return ground + chevrons(paths, 14, (h - 48) / 2, 48 / 96, tones.silver, tones.gold) + `<text x="70" y="${round(h / 2 + 9)}" fill="${tones.paper}" font-family="Georgia, 'Times New Roman', serif" font-size="26" font-style="italic">Nurt</text>`;
    case 'stroke':
      return ground + `<g transform="translate(${round(x)} ${round(y)}) scale(${round(s * 1000) / 1000})" stroke-width="9" stroke-linejoin="round"><path fill="${tones.silver}" stroke="${tones.silver}" d="${paths.left}"/><path fill="${tones.gold}" stroke="${tones.gold}" d="${paths.right}"/></g>`;
    case 'crowd':
      return ground + chevrons(paths, 18, y, s, tones.silver, tones.gold) + rect(18 + size - 2, y + 14, w - size - 30, 8, tones.caption, { rx: 2 }) + rect(18 + size - 2, y + 30, w - size - 44, 8, tones.caption, { rx: 2 }) + rect(18 + size - 2, y + 46, w - size - 36, 8, tones.caption, { rx: 2 });
    case 'gradient':
      return ground + `<defs><linearGradient id="${id}-gradient" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#4FD1F5"/><stop offset="0.5" stop-color="#C05BD9"/><stop offset="1" stop-color="#F2A93B"/></linearGradient></defs>` + chevrons(paths, x, y, s, `url(#${id}-gradient)`, `url(#${id}-gradient)`);
    default:
      throw new Error(`charts: the forbidden use ${kind} has no drawing`);
  }
}

/** Draws the forbidden uses of the mark, each in a tile with a cross; returns the parts of the plate. */
function drawForbiddenUses(canvas, data, t) {
  const columns = 4;
  const gap = 12;
  const tile = (plateWidth - gap * (columns - 1)) / columns;
  const tileHeight = 100;
  const rowHeight = tileHeight + 48;
  data.uses.forEach((use, index) => {
    const label = forbiddenLabels[use.kind];
    if (!label) throw new Error(`charts: the forbidden use ${use.kind} has no label in website/scripts/charts/brand-definitions.mjs`);
    const x = (index % columns) * (tile + gap);
    const y = Math.floor(index / columns) * rowHeight;
    canvas.raw(`<svg x="${round(x)}" y="${round(y)}" width="${round(tile)}" height="${tileHeight}" aria-hidden="true">${forbiddenDrawing(use.kind, data, tile, tileHeight, `${canvas.id}-${index}`)}</svg>`);
    canvas.raw(`<rect class="ch-cell" x="${round(x)}" y="${round(y)}" width="${round(tile)}" height="${tileHeight}" rx="4"/>`);
    canvas.raw(`<circle class="ch-no" cx="${round(x + tile - 13)}" cy="${round(y + 13)}" r="9"/><path class="ch-no-mark" d="M${round(x + tile - 17)} ${round(y + 9)}L${round(x + tile - 9)} ${round(y + 17)}M${round(x + tile - 9)} ${round(y + 9)}L${round(x + tile - 17)} ${round(y + 17)}"/>`);
    wrap(t(label), tile).slice(0, 2).forEach((line, lineIndex) => canvas.text(x, y + tileHeight + 17 + lineIndex * 15, line, { kind: 'm', maxWidth: tile }));
  });
  const rows = Math.ceil(data.uses.length / columns);
  return {
    height: rows * rowHeight - 12,
    title: t(['Forbidden uses', 'Zakazane użycia']),
    caption: t([
      'Each tile shows one use that the identity forbids; the files are used as they are delivered.',
      'Każdy kafelek pokazuje jedno użycie, którego tożsamość zabrania; pliki stosuje się w postaci, w jakiej są dostarczone.',
    ]),
    description: t([
      `${data.uses.length} tiles of forbidden uses of the mark, each crossed out: ${sentence(data.uses.map((use) => forbiddenLabels[use.kind][0].toLowerCase()), 'en')}.`,
      `${data.uses.length} kafelków zakazanych użyć znaku, każdy przekreślony: ${sentence(data.uses.map((use) => forbiddenLabels[use.kind][1].toLowerCase()), 'pl')}.`,
    ]),
    table: {
      columns: t([['Forbidden use', 'Wording of the specification'], ['Zakazane użycie', 'Brzmienie specyfikacji']]),
      rows: data.uses.map((use) => [t(forbiddenLabels[use.kind]), use.text]),
    },
  };
}

/** The uses of the pairs of colours of the website, in the language of the page. */
const pairUses = {
  text_dark: ['text on dark grounds', 'tekst na ciemnym tle'],
  accent_dark: ['accents on dark grounds', 'wyróżnienia na ciemnym tle'],
  text_light: ['text on light grounds', 'tekst na jasnym tle'],
  marks: ['marks and lines', 'znaki graficzne i linie'],
  accent_light: ['accent text on light grounds', 'tekst wyróżniony na jasnym tle'],
  focus_dark: ['focus outline, dark theme', 'wskaźnik fokusu (motyw ciemny)'],
};

/** Draws the custom properties of branding/tokens.css as swatches in two columns: the colour, the name of the property, its HEX value and the role of the token. */
function drawTokens(canvas, data, t, locale) {
  const gap = 24;
  const column = (plateWidth - gap) / 2;
  const swatch = { w: 56, h: 40 };
  const step = 54;
  const rows = Math.ceil(data.tokens.length / 2);
  const cell = (index) => ({ x: Math.floor(index / rows) * (column + gap), y: (index % rows) * step });
  canvas.raw(data.tokens.map((entry, index) => {
    const { x, y } = cell(index);
    return rect(x, y, swatch.w, swatch.h, entry.hex, { rx: 5, extra: ' stroke="#7C8390" stroke-opacity="0.35"' });
  }).join('\n'));
  data.tokens.forEach((entry, index) => {
    const { x, y } = cell(index);
    canvas.text(x + swatch.w + 12, y + 16, entry.name, { kind: 'v', maxWidth: column - swatch.w - 12 });
    canvas.text(x + swatch.w + 12, y + 34, `${entry.hex} · ${tokenName(entry.token, t)}`, { kind: 'm', maxWidth: column - swatch.w - 12 });
  });
  const list = (word) => sentence(data.tokens.map((entry) => `${entry.name} ${entry.hex} (${tokenName(entry.token, t)})`), word);
  return {
    height: rows * step - 10,
    title: t(['Colour tokens', 'Tokeny kolorów']),
    caption: t([
      'The custom properties of branding/tokens.css; the names describe the function, and identity.json carries the same values under tokens.',
      'Właściwości własne pliku branding/tokens.css; nazwy opisują funkcję, a identity.json zawiera te same wartości w sekcji tokens.',
    ]),
    description: t([
      `${data.tokens.length} swatches of the colour tokens declared on :root, each with the name of the custom property, the HEX value and the role: ${list('en')}.`,
      `${data.tokens.length} próbek tokenów kolorów zadeklarowanych w :root, każda z nazwą właściwości własnej, wartością HEX i rolą: ${list('pl')}.`,
    ]),
    table: {
      columns: t([['Custom property', 'HEX', 'Token of identity.json', 'Role', 'On graphite', 'On paper'], ['Właściwość własna', 'HEX', 'Token identity.json', 'Rola', 'Na grafitowym', 'Na papierze']]),
      rows: data.tokens.map((entry) => [entry.name, entry.hex, entry.token, tokenName(entry.token, t), ratio(entry.onGraphite, locale), ratio(entry.onPaper, locale)]),
    },
  };
}

/** Draws the pairs of colours of the website: a sample of the text colour on its ground, the pair, its use and a bar of the contrast on a scale from 1 : 1 to 16 : 1 with the thresholds of graphics (3 : 1) and of text (4.5 : 1). */
function drawSiteContrast(canvas, data, t, locale) {
  const scale = { x: 300, w: 280, top: 16 };
  const at = (value) => scale.x + ((Math.min(value, 16) - 1) / 15) * scale.w;
  const step = 56;
  const top = 30;
  const bottom = top + data.pairs.length * step - 12;
  canvas.text(at(data.thresholds.graphics) - 4, 12, t([`${ratio(data.thresholds.graphics, locale)} graphics`, `${ratio(data.thresholds.graphics, locale)} grafika`]), { kind: 'm', anchor: 'end' });
  canvas.text(at(data.thresholds.text) + 4, 12, t([`${ratio(data.thresholds.text, locale)} text`, `${ratio(data.thresholds.text, locale)} tekst`]), { kind: 'm' });
  canvas.raw(data.pairs.map((pair, index) => rect(0, top + index * step, 72, 44, pair.secondHex, { rx: 5, extra: ' stroke="#7C8390" stroke-opacity="0.35"' })).join('\n'));
  data.pairs.forEach((pair, index) => {
    const y = top + index * step;
    canvas.paint(36, y + 29, 'Aa', { fill: pair.firstHex, size: 19, weight: 700, anchor: 'middle' });
    canvas.text(84, y + 18, `${tokenName(pair.first, t)} / ${tokenName(pair.second, t)}`, { kind: 't', maxWidth: scale.x - 96 });
    canvas.text(84, y + 35, t(pairUses[pair.use]), { kind: 'm', maxWidth: scale.x - 96 });
    canvas.track(scale.x, y + 16, scale.w, 12);
    canvas.bar(scale.x, y + 16, at(pair.ratio) - scale.x, 12, 's1');
    canvas.text(plateWidth, y + 27, ratio(pair.ratio, locale), { kind: 'v', anchor: 'end' });
  });
  canvas.line(at(data.thresholds.graphics), scale.top, at(data.thresholds.graphics), bottom, { dash: true });
  canvas.line(at(data.thresholds.text), scale.top, at(data.thresholds.text), bottom, { dash: true });
  const list = (word) => sentence(data.pairs.map((pair) => `${tokenName(pair.first, t)} ${pair.firstHex} / ${tokenName(pair.second, t)} ${pair.secondHex} ${ratio(pair.ratio, locale)}`), word);
  return {
    height: bottom + 6,
    title: t(['Contrast of the colours of the site', 'Kontrast kolorów witryny']),
    caption: t([
      'Contrast by WCAG 2.1 computed from the HEX values; 3 : 1 is the threshold of graphics and interface components, 4.5 : 1 the threshold of text.',
      'Kontrast według WCAG 2.1 obliczony z wartości HEX; 3 : 1 to próg grafiki i elementów interfejsu, 4,5 : 1 próg tekstu.',
    ]),
    description: t([
      `${data.pairs.length} pairs of colours of the site, each with a sample, its use and a bar of the contrast against the thresholds 3 : 1 and 4.5 : 1: ${list('en')}.`,
      `${data.pairs.length} par kolorów witryny, każda z próbką, zastosowaniem i paskiem kontrastu na tle progów 3 : 1 i 4,5 : 1: ${list('pl')}.`,
    ]),
    table: {
      columns: t([['Colours', 'HEX', 'Ratio', 'Use'], ['Kolory', 'HEX', 'Kontrast', 'Zastosowanie']]),
      rows: data.pairs.map((pair) => [`${tokenName(pair.first, t)} / ${tokenName(pair.second, t)}`, `${pair.firstHex} / ${pair.secondHex}`, ratio(pair.ratio, locale), t(pairUses[pair.use])]),
    },
  };
}

/** The plates of the brand: the files of the repository each one reads, the reader of the data and the drawing. */
export const brandCharts = {
  'brand-construction': { kind: 'plate', width: plateWidth, sources: ['branding/identity.json', 'branding/print/print-geometry-values.json'], load: readMarkConstruction, draw: drawConstruction },
  'brand-small-drawings': { kind: 'plate', width: plateWidth, sources: ['branding/identity.json', 'branding/identity.md'], load: readSmallDrawings, draw: drawSmallDrawings },
  'brand-clear-space': { kind: 'plate', width: plateWidth, sources: ['branding/identity.md', 'branding/svg/mark-color-dark.svg', 'branding/svg/lockup-horizontal-color-dark.svg'], load: readClearSpace, draw: drawClearSpace },
  'brand-palette': { kind: 'plate', width: plateWidth, sources: ['branding/identity.json', 'branding/identity.md'], load: readPalette, draw: drawPalette },
  'brand-wordmark': { kind: 'plate', width: plateWidth, sources: ['branding/identity.json', 'branding/print/print-geometry-values.json', 'branding/svg/wordmark-color-dark.svg'], load: readWordmark, draw: drawWordmark },
  'brand-layouts': { kind: 'plate', width: plateWidth, sources: ['branding/identity.json', 'branding/svg/lockup-*-color-dark.svg'], load: readLayouts, draw: drawLayouts },
  'brand-pairings': { kind: 'plate', width: plateWidth, sources: ['branding/identity.md', 'branding/svg/mark-*.svg', 'branding/svg/background-*.svg'], load: readPairings, draw: drawPairings },
  'brand-minimum-sizes': { kind: 'plate', width: plateWidth, sources: ['branding/identity.md'], load: readMinimumSizes, draw: drawMinimumSizes },
  'brand-variant-choice': { kind: 'plate', width: plateWidth, sources: ['branding/identity.md', 'branding/svg/mark-*.svg', 'branding/svg/background-*.svg'], load: readVariantChoice, draw: drawVariantChoice },
  'brand-forbidden-uses': { kind: 'plate', width: plateWidth, sources: ['branding/identity.md', 'branding/identity.json'], load: readForbiddenUses, draw: drawForbiddenUses },
  'brand-tokens': { kind: 'plate', width: plateWidth, sources: ['branding/tokens.css', 'branding/identity.json', 'branding/identity.md'], load: readTokens, draw: drawTokens },
  'brand-site-contrast': { kind: 'plate', width: plateWidth, sources: ['branding/identity.json', 'website/src/styles/tokens.css'], load: readSiteContrast, draw: drawSiteContrast },
};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
