# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           design.brand.production.build.kit.wordmark
# Responsibility:   Construction of the wordmark "Danaco Nurt": typeface instances, optical pair spacing, the cut of the
#                   letter t at the angle of the mark, output as outlines in a system where the cap height is 100 units.
# Dependencies:     design.brand.production.build.kit.text; skia-python.
# Author:           Danaco Official
# Version:          2026-11-26
# License:          see the LICENSE file or https://www.danaco-group.pl
"""The wordmark as two paths ("Danaco" and "Nurt") in cap-height units (cap = 100, baseline y = 0, up is negative)."""

import math
from dataclasses import dataclass, field

import skia

import text as T

SLOPE = math.degrees(math.atan2(3.0, 4.0))


@dataclass
class WordmarkSpec:
    family: str = "Geist"
    w_first: int = 400  # weight of "Danaco"
    w_second: int = 700  # weight of "Nurt"
    track_first: float = 22.0  # per mille of the em added after every glyph of "Danaco"
    track_second: float = -4.0
    pair: dict = field(default_factory=dict)  # per mille of the em added after the first glyph of the pair
    word_gap: float = 34.0  # ink to ink between "o" and "N" in cap units
    cut_t: str = "none"  # legacy raised-stem cut of the t: "descending", "rising" or "none"
    t_top: float = 100.0  # height of the highest corner of the legacy cut t, in cap units
    bevel_n: float = 0.0  # length of the 36.87 degree bevels on the free corners of N, in per mille of the em (0 = off)
    bevel_t: float = 0.0  # the same on the top of the stem of t
    bevel_r: float = 0.0  # the same on the terminal of r


def _word(face, text, track, pair):
    shaped, _adv = face.shape(text)
    out = skia.Path()
    x_extra = 0.0
    positions = []
    for i, (cp, gx, _gid) in enumerate(shaped):
        x = gx + x_extra
        positions.append(x)
        p = T.translate(face.glyph_path(cp), x, 0)
        out.addPath(p)
        if i < len(text) - 1:
            x_extra += (track + pair.get(text[i : i + 2], 0.0)) * face.upem / 1000.0
    return out, positions


def _cut_t(path, face, positions, index, spec):
    """Cut the top of the stem of the letter t by a line at the angle of the arms of the mark."""
    cap = face.metrics["cap"]
    glyph = face.glyph_path(ord("t"))
    # stem extents of t: the vertical edge pair that reaches highest
    b = glyph.getBounds()
    top = b.top()
    stem_l, stem_r = _stem_columns(glyph)
    x0 = positions[index]
    stem_top = -spec.t_top / 100.0 * cap
    # raise the stem to the requested height first
    add = skia.Path.Rect(skia.Rect(x0 + stem_l, stem_top, x0 + stem_r, top + 2))
    path = T.union(path, add)
    slope = math.tan(math.radians(SLOPE))  # descending to the right in a y-down system
    big = 5000
    if spec.cut_t == "descending":
        y_at = lambda x: stem_top + slope * (x - (x0 + stem_l))
    else:
        y_at = lambda x: stem_top + slope * ((x0 + stem_r) - x)
    xl, xr = x0 + stem_l - 1, x0 + stem_r + 1
    poly = T.polygon_path([(xl, y_at(xl)), (xr, y_at(xr)), (xr, -big), (xl, -big)])
    return T.subtract(path, poly)


def _bevel_tr(path, x, y, length):
    """Remove the top right corner at (x, y) by a line falling to the right at the angle of the mark (y is down)."""
    k = 0.75
    e = 4.0
    poly = T.polygon_path([(x - length, y), (x + e, y + k * (length + e)), (x + e, y - e)])
    return T.subtract(path, poly)


def _bevel_bl(path, x, y, length):
    """Remove the bottom left corner at (x, y): the same bevel turned by 180 degrees."""
    k = 0.75
    e = 4.0
    poly = T.polygon_path([(x + length, y), (x - e, y - k * (length + e)), (x - e, y + e)])
    return T.subtract(path, poly)


def _stem_columns(glyph):
    """x range of the vertical stem of the letter t (the widest column that reaches the top of the glyph)."""
    best = None
    top = glyph.getBounds().top()
    for contour in T.flatten(glyph):
        for (xa, ya), (xb, yb) in zip(contour, contour[1:] + contour[:1], strict=False):
            if abs(ya - top) < 0.5 and abs(yb - top) < 0.5 and xa != xb:
                lo, hi = min(xa, xb), max(xa, xb)
                if best is None or hi - lo > best[1] - best[0]:
                    best = (lo, hi)
    return best


def build(spec=None):
    """Return a dict with the two paths, widths and metrics in cap units; paths are skia paths."""
    spec = spec or WordmarkSpec()
    f1 = T.Face(spec.family, {"wght": spec.w_first})
    f2 = T.Face(spec.family, {"wght": spec.w_second})
    p1, pos1 = _word(f1, "Danaco", spec.track_first, spec.pair)
    p2, pos2 = _word(f2, "Nurt", spec.track_second, spec.pair)
    if spec.cut_t != "none":
        p2 = _cut_t(p2, f2, pos2, 3, spec)
    if spec.bevel_n > 0:
        gb = f2.glyph_path(ord("N")).getBounds()
        p2 = _bevel_tr(p2, pos2[0] + gb.right(), gb.top(), spec.bevel_n)
        p2 = _bevel_bl(p2, pos2[0] + gb.left(), gb.bottom(), spec.bevel_n)
    if spec.bevel_t > 0:
        glyph = f2.glyph_path(ord("t"))
        _sl, sr = _stem_columns(glyph)
        p2 = _bevel_tr(p2, pos2[3] + sr, glyph.getBounds().top(), spec.bevel_t)
    if spec.bevel_r > 0:
        gb = f2.glyph_path(ord("r")).getBounds()
        p2 = _bevel_tr(p2, pos2[2] + gb.right(), gb.top(), spec.bevel_r)
    s1 = 100.0 / f1.metrics["cap"]
    s2 = 100.0 / f2.metrics["cap"]
    p1 = T.scaled(p1, s1)
    p2 = T.scaled(p2, s2)
    b1, b2 = T.bounds(p1), T.bounds(p2)
    # place "Danaco" with its ink starting at x = 0 and "Nurt" after the requested ink gap
    p1 = T.translate(p1, -b1[0], 0)
    right1 = b1[2] - b1[0]
    p2 = T.translate(p2, right1 + spec.word_gap - b2[0], 0)
    b1, b2 = T.bounds(p1), T.bounds(p2)
    # ink boxes of the single glyphs in the final coordinates (cap units), for the kerning drawings
    glyphs = []
    for word, face, pos, s, shift in (
        ("Danaco", f1, pos1, s1, -T.bounds(T.scaled(_word(f1, "Danaco", spec.track_first, spec.pair)[0], s1))[0]),
        ("Nurt", f2, pos2, s2, right1 + spec.word_gap - T.bounds(T.scaled(_word(f2, "Nurt", spec.track_second, spec.pair)[0], s2))[0]),
    ):
        for i, ch in enumerate(word):
            gb = face.glyph_path(ord(ch)).getBounds()
            glyphs.append((ch, word, (pos[i] + gb.left()) * s + shift, (pos[i] + gb.right()) * s + shift))
    return {
        "glyphs": glyphs,
        "first": p1,
        "second": p2,
        "width": b2[2],
        "x_first": (b1[0], b1[2]),
        "x_second": (b2[0], b2[2]),
        "top": min(b1[1], b2[1]),
        "bottom": max(b1[3], b2[3]),
        "xheight": f1.metrics["xheight"] * s1,
        "spec": spec,
    }


def optical_table(spec):
    """Per pair: kerning of the font and the optical gap (x-height band, depth capped at 0.2 em) with the spec applied.

    Returns a list of (word, pair, font_kern, gap) in per mille of the em.
    """
    rows = []
    for word, wght, track in (("Danaco", spec.w_first, spec.track_first), ("Nurt", spec.w_second, spec.track_second)):
        face = T.Face(spec.family, {"wght": wght})
        shaped, _ = face.shape(word)
        xh = face.metrics["xheight"]
        for i in range(len(word) - 1):
            a, b = word[i], word[i + 1]
            dx = shaped[i + 1][1] - shaped[i][1] + (track + spec.pair.get(a + b, 0.0)) * face.upem / 1000.0
            gap = T.optical_gap(face.glyph_path(ord(a)), face.glyph_path(ord(b)), dx, -xh, 0, cap=0.20 * face.upem)
            rows.append((word, a + b, face.kern_pair(a, b) * 1000.0 / face.upem, gap * 1000.0 / face.upem))
    return rows


def solve_pairs(spec):
    """Pair adjustments that bring the optical gaps of every word to the mean gap of the word (rounded to 1 per mille)."""
    base = WordmarkSpec(**{**spec.__dict__, "pair": {}})
    rows = optical_table(base)
    out = {}
    for word in ("Danaco", "Nurt"):
        gaps = [r for r in rows if r[0] == word]
        mean = sum(r[3] for r in gaps) / len(gaps)
        for _w, pair, _k, gap in gaps:
            out[pair] = round(mean - gap)
    return out


def letter_path(spec, ch, modified=True):
    """One letter of the second word (weight of Nurt) in cap units: ink left edge at x = 0, baseline y = 0."""
    face = T.Face(spec.family, {"wght": spec.w_second})
    glyph = face.glyph_path(ord(ch))
    gb = glyph.getBounds()
    if modified:
        if ch == "N" and spec.bevel_n > 0:
            glyph = _bevel_tr(glyph, gb.right(), gb.top(), spec.bevel_n)
            glyph = _bevel_bl(glyph, gb.left(), gb.bottom(), spec.bevel_n)
        elif ch == "t" and spec.bevel_t > 0:
            _sl, sr = _stem_columns(glyph)
            glyph = _bevel_tr(glyph, sr, gb.top(), spec.bevel_t)
        elif ch == "r" and spec.bevel_r > 0:
            glyph = _bevel_tr(glyph, gb.right(), gb.top(), spec.bevel_r)
    s = 100.0 / face.metrics["cap"]
    glyph = T.scaled(glyph, s)
    b = T.bounds(glyph)
    return T.translate(glyph, -b[0], 0), b[2] - b[0]


def min_distances(spec):
    """Smallest distance between the outlines of neighbouring letters, in cap units: {pair: distance}."""
    from shapely.geometry import Polygon

    built = build(spec)
    out = {}
    for word, key in (("Danaco", "first"), ("Nurt", "second")):
        polys = [Polygon(c).buffer(0) for c in T.flatten(built[key]) if len(c) > 2]
        shape = polys[0]
        for q in polys[1:]:
            shape = shape.symmetric_difference(q)
        parts = [p for p in (list(shape.geoms) if hasattr(shape, "geoms") else [shape]) if p.area > 1]
        parts.sort(key=lambda p: p.bounds[0])
        for i in range(len(parts) - 1):
            out[word[i : i + 2]] = parts[i].distance(parts[i + 1])
    return out

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
