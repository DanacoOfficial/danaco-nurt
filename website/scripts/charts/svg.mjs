// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/scripts/charts/svg.mjs
// Responsibility:   Drawing helpers for the charts of the site: the canvas with the title and the description, text, bars, legends and the SVG envelope. The colours are classes (ch-*) that the style file of the Chart component maps to the tokens of the two themes, so one file serves both themes.
// Dependencies:     none.
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-17
// License:          see the LICENSE file or https://www.danaco-group.pl

// Approximate advance of one character in the units of the drawing; a label wider than its room stops the generator.
const advance = { t: 6.8, m: 6.5, h: 7.3, v: 7.0 };

export const escapeXml = (text) => String(text).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

/** Width of a label in the units of the drawing. */
export const measure = (text, kind = 't') => [...String(text)].length * advance[kind];

/** The series of a chart: a class for the fill and an optional pattern laid over it, so that a series is not told apart by colour alone. */
export const series = {
  s1: { pattern: null },
  s2: { pattern: 'hatch' },
  s3: { pattern: 'dots' },
  s4: { pattern: null },
  s5: { pattern: 'hatch' },
};

export class Canvas {
  /** Creates the canvas of the chart `name`; the width is the width of the viewBox. */
  constructor(name, width = 360) {
    this.name = name;
    this.width = width;
    this.id = `ch-${name}`;
    this.parts = [];
    this.barIndex = 0;
  }

  /** The labels that do not fit; the generator reports them all at the end. */
  static problems = [];

  /** One text line; `kind` is t (text), m (muted), h (heading) or v (value, monospaced). */
  text(x, y, content, { kind = 't', anchor = 'start', maxWidth } = {}) {
    if (maxWidth !== undefined && measure(content, kind) > maxWidth) {
      Canvas.problems.push(`${this.name}: label too wide (${Math.round(measure(content, kind))} > ${maxWidth}): ${content}`);
    }
    this.parts.push(`<text class="ch-${kind}" x="${round(x)}" y="${round(y)}"${anchor === 'start' ? '' : ` text-anchor="${anchor}"`}>${escapeXml(content)}</text>`);
  }

  /** A rectangle of a series; a bar that grows when the chart enters the view takes the class ch-grow and the next index. */
  bar(x, y, w, h, tone, { grow = true, rx = 2 } = {}) {
    const index = grow ? this.barIndex++ : undefined;
    const attrs = `class="ch-fill ch-${tone}${grow ? ' ch-grow' : ''}" x="${round(x)}" y="${round(y)}" width="${round(w)}" height="${round(h)}" rx="${rx}"${grow ? ` style="--i:${index}"` : ''}`;
    this.parts.push(`<rect ${attrs}/>`);
    const pattern = series[tone]?.pattern;
    if (pattern) {
      this.parts.push(`<rect class="ch-overlay${grow ? ' ch-grow' : ''}" x="${round(x)}" y="${round(y)}" width="${round(w)}" height="${round(h)}" rx="${rx}" fill="url(#${this.id}-${pattern})"${grow ? ` style="--i:${index}"` : ''}/>`);
    }
  }

  /** The track behind a bar. */
  track(x, y, w, h) {
    this.parts.push(`<rect class="ch-track" x="${round(x)}" y="${round(y)}" width="${round(w)}" height="${round(h)}" rx="2"/>`);
  }

  /** A box with an outline, for matrices and tiles. */
  box(x, y, w, h, { tone = '', rx = 5 } = {}) {
    this.parts.push(`<rect class="ch-box${tone ? ` ch-box--${tone}` : ''}" x="${round(x)}" y="${round(y)}" width="${round(w)}" height="${round(h)}" rx="${rx}"/>`);
  }

  /** A straight line; `dash` draws it dashed. */
  line(x1, y1, x2, y2, { dash = false, head = false } = {}) {
    this.parts.push(`<line class="ch-line${dash ? ' ch-line--dash' : ''}" x1="${round(x1)}" y1="${round(y1)}" x2="${round(x2)}" y2="${round(y2)}"${head ? ` marker-end="url(#${this.id}-head)"` : ''}/>`);
  }

  /** A check mark of the matrices: a short polyline, drawn, not a character, so that it is not read as text. */
  tick(cx, cy) {
    this.parts.push(`<polyline class="ch-tick" points="${round(cx - 5)},${round(cy)} ${round(cx - 1.5)},${round(cy + 4)} ${round(cx + 5.5)},${round(cy - 4.5)}"/>`);
  }

  /** A row of keys: a swatch and a label for each entry, wrapped to the width. Returns the y under the last row. */
  legend(y, entries, { x = 4, gap = 18 } = {}) {
    let cursor = x;
    let row = y;
    for (const { tone, label } of entries) {
      const need = 16 + measure(label, 'm') + gap;
      if (cursor + need - gap > this.width - 4 && cursor > x) {
        cursor = x;
        row += 20;
      }
      this.bar(cursor, row, 12, 12, tone, { grow: false });
      this.text(cursor + 18, row + 10, label, { kind: 'm' });
      cursor += need;
    }
    return row + 14;
  }

  /**
   * One text line in a literal colour, for the plates of the brand that stand on their own grounds and do not follow the theme.
   * `size` is the font size in the units of the drawing, `mono` sets the monospaced face, `weight` the weight.
   */
  paint(x, y, content, { fill, size = 12, weight = 400, mono = false, anchor = 'start', maxWidth } = {}) {
    if (maxWidth !== undefined && measure(content, mono ? 'v' : 't') * (size / 12.5) > maxWidth) {
      Canvas.problems.push(`${this.name}: label too wide (${Math.round(measure(content, mono ? 'v' : 't') * (size / 12.5))} > ${maxWidth}): ${content}`);
    }
    this.parts.push(`<text class="ch-p${mono ? ' ch-p--mono' : ''}" x="${round(x)}" y="${round(y)}" fill="${fill}" font-size="${size}"${weight === 400 ? '' : ` font-weight="${weight}"`}${anchor === 'start' ? '' : ` text-anchor="${anchor}"`}>${escapeXml(content)}</text>`);
  }

  /** Markup written as it is: shapes of the brand in literal colours, built by the caller from the files of the repository. */
  raw(markup) {
    this.parts.push(markup);
  }

  /** The SVG text of the chart. */
  render({ title, description, height }) {
    const defs = `<defs>
<pattern id="${this.id}-hatch" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><line class="ch-hatch" x1="0" y1="0" x2="0" y2="6"/></pattern>
<pattern id="${this.id}-dots" width="6" height="6" patternUnits="userSpaceOnUse"><circle class="ch-dot" cx="3" cy="3" r="1.1"/></pattern>
<marker id="${this.id}-head" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path class="ch-headmark" d="M0 0 10 5 0 10z"/></marker>
</defs>`;
    return `<svg xmlns="http://www.w3.org/2000/svg" class="chart__svg" viewBox="0 0 ${this.width} ${round(height)}" width="${this.width}" height="${round(height)}" role="img" aria-labelledby="${this.id}-t ${this.id}-d">
<title id="${this.id}-t">${escapeXml(title)}</title>
<desc id="${this.id}-d">${escapeXml(description)}</desc>
${defs}
${this.parts.join('\n')}
</svg>
`;
  }
}

/** Rounds a coordinate to two decimals so that the files do not change with the floating point of the machine. */
export function round(value) {
  return Math.round(value * 100) / 100;
}

/**
 * Horizontal bars, one row each. A row is { label, segments: [{ value, tone }], total } where the segments are stacked from the left.
 * `max` is the value of a full track. Returns the y under the last row.
 */
export function horizontalBars(canvas, rows, { y, labelWidth = 112, valueWidth = 34, rowHeight = 22, barHeight = 14, max, labelKind = 't' }) {
  const barX = labelWidth + 8;
  const barWidth = canvas.width - barX - valueWidth - 6;
  const scale = max ?? Math.max(...rows.map((row) => row.total ?? row.segments.reduce((sum, segment) => sum + segment.value, 0)));
  let cursor = y;
  for (const row of rows) {
    const total = row.total ?? row.segments.reduce((sum, segment) => sum + segment.value, 0);
    canvas.text(labelWidth, cursor + barHeight - 2.5, row.label, { kind: labelKind, anchor: 'end', maxWidth: labelWidth });
    canvas.track(barX, cursor, barWidth, barHeight);
    let x = barX;
    for (const segment of row.segments) {
      if (segment.value <= 0) continue;
      const width = Math.max(2, (segment.value / scale) * barWidth);
      canvas.bar(x, cursor, width, barHeight, segment.tone);
      x += width;
    }
    canvas.text(barX + barWidth + 6, cursor + barHeight - 2.5, String(row.valueLabel ?? total), { kind: 'v', maxWidth: valueWidth });
    cursor += rowHeight;
  }
  return cursor;
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
