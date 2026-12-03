# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           design.brand.production.build.kit.text
# Responsibility:   Text as outlines: variable-font instances shaped with HarfBuzz, glyph outlines as Skia paths, path
#                   operations for letter modifications, optical-gap measurement and SVG path output.
# Dependencies:     uharfbuzz (Apache-2.0), fontTools (MIT), skia-python (BSD-3-Clause), shapely (BSD-3-Clause), numpy.
# Author:           Danaco Official
# Version:          2026-11-26
# License:          see the LICENSE file or https://www.danaco-group.pl
"""Typesetting of the wordmark and of the text of the boards, always as outlines (curves)."""

import os

import skia
import uharfbuzz as hb
from fontTools.pens.basePen import BasePen

from geom import fmt

# Directory of the variable fonts in the layout of the Google Fonts repository
# (inter/Inter[opsz,wght].ttf, jetbrainsmono/JetBrainsMono[wght].ttf, ...).
FONT_DIR = os.path.join(os.environ.get("NURT_BRAND_FONTS", ""), "")

FILES = {
    "Inter": "inter/Inter[opsz,wght].ttf",
    "Geist": "geist/Geist[wght].ttf",
    "GeistMono": "geistmono/GeistMono[wght].ttf",
    "InstrumentSans": "instrumentsans/InstrumentSans[wdth,wght].ttf",
    "Manrope": "manrope/Manrope[wght].ttf",
    "Outfit": "outfit/Outfit[wght].ttf",
    "Sora": "sora/Sora[wght].ttf",
    "RedHatDisplay": "redhatdisplay/RedHatDisplay[wght].ttf",
    "HankenGrotesk": "hankengrotesk/HankenGrotesk[wght].ttf",
    "PlusJakartaSans": "plusjakartasans/PlusJakartaSans[wght].ttf",
    "AlbertSans": "albertsans/AlbertSans[wght].ttf",
    "Urbanist": "urbanist/Urbanist[wght].ttf",
    "JetBrainsMono": "jetbrainsmono/JetBrainsMono[wght].ttf",
    "SpaceGrotesk": "spacegrotesk/SpaceGrotesk[wght].ttf",
    "Onest": "onest/Onest[wght].ttf",
    "Figtree": "figtree/Figtree[wght].ttf",
    "SchibstedGrotesk": "schibstedgrotesk/SchibstedGrotesk[wght].ttf",
    "FamiljenGrotesk": "familjengrotesk/FamiljenGrotesk[wght].ttf",
    "DMSans": "dmsans/DMSans[opsz,wght].ttf",
    "Lexend": "lexend/Lexend[wght].ttf",
}

_blobs = {}


class SkiaPen(BasePen):
    """fontTools pen that draws into a Skia path (quadratic and cubic segments are kept as such)."""

    def __init__(self, glyph_set=None):
        super().__init__(glyph_set)
        self.path = skia.Path()

    def _moveTo(self, pt):
        self.path.moveTo(*pt)

    def _lineTo(self, pt):
        self.path.lineTo(*pt)

    def _curveToOne(self, p1, p2, p3):
        self.path.cubicTo(*p1, *p2, *p3)

    def _qCurveToOne(self, p1, p2):
        self.path.quadTo(*p1, *p2)

    def _closePath(self):
        self.path.close()

    def _endPath(self):
        pass


class Face:
    """One instance of a typeface at fixed variation values, shaped with HarfBuzz."""

    def __init__(self, family, variations=None, features=None):
        path = FONT_DIR + FILES[family]
        if path not in _blobs:
            _blobs[path] = hb.Blob.from_file_path(path)
        self.family = family
        self.hbface = hb.Face(_blobs[path])
        self.font = hb.Font(self.hbface)
        self.variations = dict(variations or {})
        axes = {a.tag: a for a in self.hbface.axis_infos} if self.hbface.axis_infos else {}
        clean = {}
        for tag, val in self.variations.items():
            if tag in axes:
                clean[tag] = max(axes[tag].min_value, min(axes[tag].max_value, val))
        self.font.set_variations(clean)
        self.upem = self.hbface.upem
        self.features = features or {"kern": True, "liga": False}
        self._glyph_cache = {}
        self.metrics = self._metrics()

    def _metrics(self):
        ext = self.font.get_font_extents("ltr")
        cap = self._measure("H")
        xh = self._measure("x")
        return {"ascender": ext.ascender, "descender": ext.descender, "cap": cap, "xheight": xh}

    def _measure(self, ch):
        path = self.glyph_path(ord(ch))
        b = path.getBounds()
        return -b.top() if b.top() < 0 else b.bottom() - b.top()

    def glyph_id(self, cp):
        return self.font.get_nominal_glyph(cp)

    def glyph_path(self, cp):
        """Outline of one character in font units, y downwards, origin on the baseline at x = 0."""
        if cp in self._glyph_cache:
            return skia.Path(self._glyph_cache[cp])
        gid = self.glyph_id(cp)
        pen = SkiaPen()
        self.font.draw_glyph_with_pen(gid, pen)
        path = pen.path
        path.transform(skia.Matrix.Scale(1, -1))
        self._glyph_cache[cp] = path
        return skia.Path(path)

    def advance(self, cp):
        return self.font.get_glyph_h_advance(self.glyph_id(cp))

    def shape(self, text):
        """Return a list of (codepoint, x_position, path) in font units, with the kerning of the font."""
        buf = hb.Buffer()
        buf.add_str(text)
        buf.guess_segment_properties()
        hb.shape(self.font, buf, self.features)
        out = []
        x = 0
        for info, pos in zip(buf.glyph_infos, buf.glyph_positions):
            cp = ord(text[info.cluster])
            out.append([cp, x + pos.x_offset, info.codepoint])
            x += pos.x_advance
        return out, x

    def kern_pair(self, a, b):
        """Kerning of the pair in font units (shaped advance of the pair minus the sum of the single advances)."""
        pair, _ = self.shape(a + b)
        return pair[1][1] - self.advance(ord(a))


def path_to_d(path, places=3, scale=1.0, dx=0.0, dy=0.0):
    """SVG path data of a Skia path, with a uniform scale and a translation applied."""

    def p(pt):
        return f"{fmt(pt.x() * scale + dx, places)} {fmt(pt.y() * scale + dy, places)}"

    out = []
    it = skia.Path.Iter(path, False)
    while True:
        verb, pts = it.next()
        if verb == skia.Path.kMove_Verb:
            out.append("M" + p(pts[0]))
        elif verb == skia.Path.kLine_Verb:
            out.append("L" + p(pts[1]))
        elif verb == skia.Path.kQuad_Verb:
            out.append("Q" + p(pts[1]) + " " + p(pts[2]))
        elif verb == skia.Path.kConic_Verb:
            out.append("Q" + p(pts[1]) + " " + p(pts[2]))
        elif verb == skia.Path.kCubic_Verb:
            out.append("C" + p(pts[1]) + " " + p(pts[2]) + " " + p(pts[3]))
        elif verb == skia.Path.kClose_Verb:
            out.append("Z")
        elif verb == skia.Path.kDone_Verb:
            break
    return "".join(out)


def polygon_path(points):
    path = skia.Path()
    path.moveTo(*points[0])
    for p in points[1:]:
        path.lineTo(*p)
    path.close()
    return path


def intersect(a, b):
    return skia.Op(a, b, skia.PathOp.kIntersect_PathOp)


def subtract(a, b):
    return skia.Op(a, b, skia.PathOp.kDifference_PathOp)


def union(a, b):
    return skia.Op(a, b, skia.PathOp.kUnion_PathOp)


def translate(path, dx, dy):
    p = skia.Path(path)
    p.transform(skia.Matrix.Translate(dx, dy))
    return p


def scaled(path, sx, sy=None):
    p = skia.Path(path)
    p.transform(skia.Matrix.Scale(sx, sy if sy is not None else sx))
    return p


def bounds(path):
    b = path.computeTightBounds()
    return b.left(), b.top(), b.right(), b.bottom()


def flatten(path, tol=0.25):
    """Polylines of a Skia path (list of lists of points), curves sampled."""
    contours = []
    cur = []
    it = skia.Path.Iter(path, False)
    last = None
    while True:
        verb, pts = it.next()
        if verb == skia.Path.kMove_Verb:
            if cur:
                contours.append(cur)
            cur = [(pts[0].x(), pts[0].y())]
            last = pts[0]
        elif verb == skia.Path.kLine_Verb:
            cur.append((pts[1].x(), pts[1].y()))
        elif verb == skia.Path.kQuad_Verb:
            for k in range(1, 13):
                t = k / 12
                u = 1 - t
                x = u * u * pts[0].x() + 2 * u * t * pts[1].x() + t * t * pts[2].x()
                y = u * u * pts[0].y() + 2 * u * t * pts[1].y() + t * t * pts[2].y()
                cur.append((x, y))
        elif verb == skia.Path.kCubic_Verb:
            for k in range(1, 17):
                t = k / 16
                u = 1 - t
                x = u ** 3 * pts[0].x() + 3 * u * u * t * pts[1].x() + 3 * u * t * t * pts[2].x() + t ** 3 * pts[3].x()
                y = u ** 3 * pts[0].y() + 3 * u * u * t * pts[1].y() + 3 * u * t * t * pts[2].y() + t ** 3 * pts[3].y()
                cur.append((x, y))
        elif verb == skia.Path.kClose_Verb:
            if cur:
                contours.append(cur)
                cur = []
        elif verb == skia.Path.kDone_Verb:
            break
    if cur:
        contours.append(cur)
    return contours


def profile(path, y0, y1, steps=48):
    """Left and right ink profile of a path between two heights: lists of (y, xmin, xmax) with None where there is no ink."""
    from shapely.geometry import LineString, Polygon
    from shapely.ops import unary_union

    polys = []
    for c in flatten(path):
        if len(c) >= 3:
            polys.append(Polygon(c).buffer(0))
    if not polys:
        return []
    # even-odd of the contours: symmetric difference handles counters
    shape = polys[0]
    for q in polys[1:]:
        shape = shape.symmetric_difference(q)
    left, right = shape.bounds[0] - 5, shape.bounds[2] + 5
    out = []
    for k in range(steps):
        y = y0 + (y1 - y0) * (k + 0.5) / steps
        seg = shape.intersection(LineString([(left, y), (right, y)]))
        if seg.is_empty:
            out.append((y, None, None))
        else:
            b = seg.bounds
            out.append((y, b[0], b[2]))
    return out


def optical_gap(left_path, right_path, right_dx, y0, y1, cap=None, steps=48):
    """Mean horizontal clearance between two glyphs over the band y0..y1 (rows with ink in both; others count as cap)."""
    pl = profile(left_path, y0, y1, steps)
    pr = profile(right_path, y0, y1, steps)
    total = 0.0
    n = 0
    for (y, _, xr), (_, xl, _) in zip(pl, pr):
        if xr is None or xl is None:
            g = cap
        else:
            g = (xl + right_dx) - xr
            if cap is not None:
                g = min(g, cap)
        if g is None:
            continue
        total += g
        n += 1
    return total / n if n else float("nan")

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
