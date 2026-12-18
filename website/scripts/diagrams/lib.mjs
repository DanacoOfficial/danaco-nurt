// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/scripts/diagrams/lib.mjs
// Responsibility:   Drawing helpers for the diagrams of the site: boxes, text lines, arrows and the SVG envelope with the title, the description and the colours of the site themes.
// Dependencies:     none.
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-09
// License:          see the LICENSE file or https://www.danaco-group.pl

// Approximate advance of one character in the units of the drawing; a label wider than its box stops the generator.
const advance = { t: 6.9, m: 6.4, h: 7.4, c: 7.3, s: 6.4, f: 6.6 };

const escapeXml = (text) => text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

export const lineHeight = 18;

/**
 * A vertical flow of boxes joined by arrows. An item is { lines, tone, label }; the label stands to the right of the arrow that leaves the item.
 * Returns the y coordinate under the last box.
 */
export function flow(diagram, items, { x = 12, w = 376, y = 10, gap = 30, arrowX = 36 } = {}) {
  let cursor = y;
  items.forEach((item, index) => {
    const box = diagram.box({ x, y: cursor, w, lines: item.lines, tone: item.tone ?? '' });
    cursor = box.bottom;
    if (index < items.length - 1) {
      diagram.arrow(x + arrowX, cursor, x + arrowX, cursor + gap, { dash: item.dashArrow });
      if (item.label) diagram.text(x + arrowX + 12, cursor + gap / 2 + 4, item.label, { kind: 'm', maxWidth: w - arrowX - 16 });
      cursor += gap;
    }
  });
  return cursor;
}

export class Diagram {
  // Creates the diagram with the name and the width.
  constructor(name, width = 400) {
    this.name = name;
    this.width = width;
    this.parts = [];
    this.id = `dg-${name}`;
    this.boxCount = 0;
  }

  /** The labels that do not fit their boxes; the generator reports them all at the end. */
  static problems = [];

  /** Width of a label in the units of the drawing. */
  static measure(text, kind) {
    return [...text].length * advance[kind];
  }

  /** One text line; `kind` is t (text), m (muted), h (heading), c (code), f (small code), a (accent) or s (small). */
  text(x, y, text, { kind = 't', anchor = 'start', maxWidth } = {}) {
    const metric = kind === 'a' ? 'h' : kind;
    if (maxWidth !== undefined && Diagram.measure(text, metric) > maxWidth) {
      Diagram.problems.push(`${this.name}: label too wide (${Math.round(Diagram.measure(text, metric))} > ${maxWidth}): ${text}`);
    }
    this.parts.push(`<text class="dg-${kind}" x="${x}" y="${y}"${anchor === 'start' ? '' : ` text-anchor="${anchor}"`}>${escapeXml(text)}</text>`);
  }

  /** A box with lines of text; returns its bounds. `lines` is a list of [text, kind]. */
  box({ x, y, w, lines, tone = '', h, align = 'middle', pad = 9 }) {
    const height = h ?? pad * 2 + lines.length * lineHeight - 3;
    // A box with text takes its place in the order of the flow (the style variable --i, which the style layer uses to light the boxes one after another); a box without text is a colour key and stays still.
    const key = lines.length === 0;
    this.parts.push(`<rect class="dg-box${tone ? ` dg-box--${tone}` : ''}${key ? ' dg-box--key' : ''}" x="${x}" y="${y}" width="${w}" height="${height}" rx="6"${key ? '' : ` style="--i:${this.boxCount++}"`}/>`);
    const startY = y + (height - lines.length * lineHeight) / 2 + 13;
    lines.forEach(([content, kind = 't'], index) => {
      const tx = align === 'middle' ? x + w / 2 : x + 12;
      this.text(tx, startY + index * lineHeight, content, { kind, anchor: align === 'middle' ? 'middle' : 'start', maxWidth: w - 16 });
    });
    return { x, y, w, h: height, cx: x + w / 2, cy: y + height / 2, bottom: y + height, right: x + w };
  }

  /** A straight arrow; `dash` draws it dashed. */
  arrow(x1, y1, x2, y2, { dash = false } = {}) {
    this.parts.push(`<line class="dg-line${dash ? ' dg-line--dash' : ''}" x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}" marker-end="url(#${this.id}-head)"/>`);
  }

  /** A line without a head. */
  rule(x1, y1, x2, y2, { dash = false } = {}) {
    this.parts.push(`<line class="dg-line${dash ? ' dg-line--dash' : ''}" x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}"/>`);
  }

  /** A polyline arrow through the given points. */
  path(points, { dash = false } = {}) {
    this.parts.push(`<polyline class="dg-line${dash ? ' dg-line--dash' : ''}" points="${points.map((p) => p.join(',')).join(' ')}" marker-end="url(#${this.id}-head)"/>`);
  }

  // Renders the diagram as SVG text.
  render({ title, description, height, locale }) {
    const header = [
      'Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.',
      'Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl',
      'https://github.com/DanacoOfficial | support@danaco-group.pl',
      '',
      `Module:           website/src/assets/diagrams/${this.name}.${locale}.svg`,
      `Responsibility:   Diagram "${title}" in the language ${locale}, written by website/scripts/build-diagrams.mjs; edit the script, not this file.`,
      'Dependencies:     none.',
      'Author:           Danaco Official',
      'Version:          0.1.13, 2026-12-09',
      'License:          see the LICENSE file or https://www.danaco-group.pl',
    ].map((line) => `<!-- ${line} -->`.replace('<!--  -->', '<!-- -->')).join('\n');
    const footer = [
      'Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.',
      'Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl',
      'Support: support@danaco-group.pl',
    ].map((line) => `<!-- ${line} -->`).join('\n');
    const style = `<style>
.dg-box{fill:var(--bg-raised,#fff);stroke:var(--line-strong,#c3c8ce);stroke-width:1.2}
.dg-box--accent{fill:var(--accent-soft,rgba(163,114,42,.1));stroke:var(--accent,#c9a15a)}
.dg-box--muted{fill:var(--bg-sunken,#edeff1)}
.dg-box--pipe{stroke:var(--pipe,#0a7ea4)}
.dg-box--dash{stroke-dasharray:5 4}
.dg-line{fill:none;stroke:var(--text-muted,#4a515c);stroke-width:1.4}
.dg-line--dash{stroke-dasharray:4 4}
.dg-head{fill:var(--text-muted,#4a515c)}
.dg-t,.dg-m,.dg-h,.dg-c,.dg-a,.dg-s,.dg-f{font-family:var(--font-sans,system-ui,sans-serif);font-size:13px;fill:var(--text,#0b0c0e)}
.dg-m{fill:var(--text-muted,#4a515c);font-size:12px}
.dg-s{fill:var(--text-muted,#4a515c);font-size:11.5px}
.dg-h{font-weight:600}
.dg-c,.dg-f{font-family:var(--font-mono,ui-monospace,monospace);font-size:12px}
.dg-f{font-size:11px}
.dg-a{fill:var(--accent-text,#8a5e1f);font-weight:600}
</style>`;
    const marker = `<marker id="${this.id}-head" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path class="dg-head" d="M0 0 10 5 0 10z"/></marker>`;
    return `${header}
<svg xmlns="http://www.w3.org/2000/svg" class="diagram__svg" viewBox="0 0 ${this.width} ${height}" role="img" aria-labelledby="${this.id}-t ${this.id}-d">
<title id="${this.id}-t">${escapeXml(title)}</title>
<desc id="${this.id}-d">${escapeXml(description)}</desc>
${style}
<defs>${marker}</defs>
${this.parts.join('\n')}
</svg>
${footer}
`;
  }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
