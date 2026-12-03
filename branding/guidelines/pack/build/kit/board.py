# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           design.brand.production.build.kit.board
# Responsibility:   Composition of the approval boards as SVG: text set as outlines (Geist), rectangles, lines, the logo
#                   layouts in every colour variant placed as vector paths, embedded raster images, and PNG output.
# Dependencies:     design.brand.production.build.kit (text, identity, spec, mark, geom, raster); Pillow for PNG data.
# Author:           Danaco Official
# Version:          2026-11-26
# License:          see the LICENSE file or https://www.danaco-group.pl
"""A small SVG board builder. All lettering is converted to curves."""

import base64
import io

import identity as I
import mark as M
import spec as S
import text as T
from geom import fmt, segments_to_d
from raster import svg_to_file

_faces = {}


def face(weight=400, family="Geist"):
    key = (family, weight)
    if key not in _faces:
        _faces[key] = T.Face(family, {"wght": weight})
    return _faces[key]


def text_width(s, size, weight=400, tracking=0.0, family="Geist"):
    f = face(weight, family)
    shaped, adv = f.shape(s)
    return (adv + tracking * len(s) * f.upem / 1000.0) * size / f.upem


def wrap(s, size, width, weight=400, tracking=0.0, family="Geist"):
    words = s.split(" ")
    lines, cur = [], ""
    for w in words:
        trial = (cur + " " + w).strip()
        if text_width(trial, size, weight, tracking, family) <= width or not cur:
            cur = trial
        else:
            lines.append(cur)
            cur = w
    if cur:
        lines.append(cur)
    return lines


class Board:
    def __init__(self, width, height, background="#0B0C0E"):
        self.w, self.h = width, height
        self.bg = background
        self.parts = [f'<rect width="{width}" height="{height}" fill="{background}"/>']
        self.defs = []

    def set_height(self, height):
        """Crop or extend the board; the ground rectangle follows."""
        self.h = int(height)
        self.parts[0] = f'<rect width="{self.w}" height="{self.h}" fill="{self.bg}"/>'

    # primitives -------------------------------------------------------------------------------------------
    def rect(self, x, y, w, h, fill="none", stroke=None, sw=1, rx=0, opacity=None, extra=""):
        st = f' stroke="{stroke}" stroke-width="{sw}"' if stroke else ""
        op = f' fill-opacity="{opacity}"' if opacity is not None else ""
        self.parts.append(f'<rect x="{fmt(x)}" y="{fmt(y)}" width="{fmt(w)}" height="{fmt(h)}" rx="{fmt(rx)}" fill="{fill}"{op}{st} {extra}/>')

    def line(self, x1, y1, x2, y2, stroke="#2A2D33", sw=1, dash=None, opacity=None):
        d = f' stroke-dasharray="{dash}"' if dash else ""
        o = f' stroke-opacity="{opacity}"' if opacity is not None else ""
        self.parts.append(f'<line x1="{fmt(x1)}" y1="{fmt(y1)}" x2="{fmt(x2)}" y2="{fmt(y2)}" stroke="{stroke}" stroke-width="{sw}"{d}{o}/>')

    def circle(self, cx, cy, r, fill="none", stroke=None, sw=1):
        st = f' stroke="{stroke}" stroke-width="{sw}"' if stroke else ""
        self.parts.append(f'<circle cx="{fmt(cx)}" cy="{fmt(cy)}" r="{fmt(r)}" fill="{fill}"{st}/>')

    def raw(self, svg):
        self.parts.append(svg)

    def add_defs(self, svg):
        self.defs.append(svg)

    def text(self, x, y, s, size=16, fill="#DDE1E6", weight=400, anchor="start", tracking=0.0, family="Geist"):
        if not s:
            return 0.0
        f = face(weight, family)
        w = text_width(s, size, weight, tracking, family)
        off = {"start": 0.0, "middle": -w / 2, "end": -w}[anchor]
        shaped, _ = f.shape(s)
        sc = size / f.upem
        d = []
        extra = 0.0
        for i, (cp, gx, _gid) in enumerate(shaped):
            if s[i] != " ":
                d.append(T.path_to_d(f.glyph_path(cp), places=2, scale=sc, dx=x + off + (gx + extra) * sc, dy=y))
            extra += tracking * f.upem / 1000.0
        self.parts.append(f'<path fill="{fill}" d="{"".join(d)}"/>')
        return w

    def paragraph(self, x, y, s, size=15, width=400, fill="#9AA1AA", weight=400, leading=1.45, tracking=0.0):
        lines = wrap(s, size, width, weight, tracking)
        for i, ln in enumerate(lines):
            self.text(x, y + i * size * leading, ln, size, fill, weight, tracking=tracking)
        return len(lines) * size * leading

    def heading(self, x, y, number, title, sub=None, color="#F6F7F8", accent="#C9A15A"):
        self.text(x, y, number, 14, accent, 500, tracking=60)
        self.text(x + 46, y, title, 14, color, 500, tracking=30)
        if sub:
            self.text(x, y + 30, sub, 26, color, 500, tracking=-10)

    # logo placement -----------------------------------------------------------------------------------
    def logo(self, layout, variant, x, y, width=None, height=None, defs_suffix="", fills=None, attrs="", extra_transform="", box=None):
        """Place a layout (vector) with its top left at (x, y); the size follows `width` or `height`, or `box` = (w, h) to fit.

        fills overrides the fills per role; attrs is added to every path (stroke, filter); extra_transform is applied around
        the centre of the placed logo (stretch, rotation).
        """
        if layout == "mark":
            items, vb = I.mark_layout()
        else:
            items, vb = I.layout(layout)
        vx, vy, vw, vh = vb
        if box is not None:
            s = min(box[0] / vw, box[1] / vh)
        elif width is not None:
            s = width / vw
        else:
            s = height / vh
        spec = I.VARIANTS[variant]
        gid = f"{variant}{defs_suffix}{len(self.defs)}"
        if fills is None:
            if variant == "gold":
                from svgkit import GOLD_STOPS

                stops = "".join(f'<stop offset="{o}" stop-color="{c}"/>' for o, c in GOLD_STOPS)
                self.add_defs(
                    f'<linearGradient id="g{gid}" gradientUnits="userSpaceOnUse" x1="{fmt(vx)}" y1="{fmt(vy)}" x2="{fmt(vx + vw)}" y2="{fmt(vy + vh)}">{stops}</linearGradient>'
                )
                fills = {r: f"url(#g{gid})" for r in ("L", "R", "T1", "T2")}
            elif variant == "metal":
                from svgkit import GOLD_METAL, SILVER_METAL

                def grad(name, stops):
                    s_ = "".join(f'<stop offset="{o}" stop-color="{c}"/>' for o, c in stops)
                    return f'<linearGradient id="{name}{gid}" x1="0.05" y1="0" x2="0.95" y2="1">{s_}</linearGradient>'

                self.add_defs(grad("s", SILVER_METAL) + grad("o", GOLD_METAL))
                fills = {"L": f"url(#s{gid})", "R": f"url(#o{gid})", "T1": "#C9CED5", "T2": "#F6F7F8"}
            else:
                fills = {r: spec[r] for r in ("L", "R", "T1", "T2")}
        body = [f'<path fill="{fills[r]}" {attrs} d="{d}"/>' for d, r in items]
        w_px, h_px = vw * s, vh * s
        inner = f'<g transform="translate({fmt(x - vx * s)} {fmt(y - vy * s)}) scale({fmt(s, 5)})">{"".join(body)}</g>'
        if extra_transform:
            cx, cy = x + w_px / 2, y + h_px / 2
            inner = f'<g transform="translate({fmt(cx)} {fmt(cy)}) {extra_transform} translate({fmt(-cx)} {fmt(-cy)})">{inner}</g>'
        self.parts.append(inner)
        return w_px, h_px

    def mark_drawing(self, spec, x, y, height, left="#DDE1E6", right="#C9A15A"):
        """Place a mark drawing (a Spec) with its box top left at (x, y)."""
        x0, y0, x1, y1 = M.bbox(spec)
        s = height / (y1 - y0)
        d1 = segments_to_d(M.left_segments(spec), 3)
        d2 = segments_to_d(M.right_segments(spec), 3)
        self.parts.append(
            f'<g transform="translate({fmt(x - x0 * s)} {fmt(y - y0 * s)}) scale({fmt(s, 5)})"><path fill="{left}" d="{d1}"/><path fill="{right}" d="{d2}"/></g>'
        )
        return (x1 - x0) * s, height

    def image(self, path_or_image, x, y, w=None, h=None, clip_radius=0, opacity=1.0):
        from PIL import Image

        if isinstance(path_or_image, str):
            im = Image.open(path_or_image)
        else:
            im = path_or_image
        im = im.convert("RGBA")
        if not w and not h:
            w, h = im.size
        if w and not h:
            h = w * im.height / im.width
        if h and not w:
            w = h * im.width / im.height
        buf = io.BytesIO()
        im.save(buf, format="PNG", optimize=False)
        b64 = base64.b64encode(buf.getvalue()).decode("ascii")
        cid = f"clip{len(self.defs)}"
        clip = ""
        if clip_radius:
            self.add_defs(f'<clipPath id="{cid}"><rect x="{fmt(x)}" y="{fmt(y)}" width="{fmt(w)}" height="{fmt(h)}" rx="{fmt(clip_radius)}"/></clipPath>')
            clip = f' clip-path="url(#{cid})"'
        op = f' opacity="{opacity}"' if opacity != 1.0 else ""
        self.parts.append(
            f'<image x="{fmt(x)}" y="{fmt(y)}" width="{fmt(w)}" height="{fmt(h)}" preserveAspectRatio="xMidYMid slice"{clip}{op} href="data:image/png;base64,{b64}"/>'
        )
        return w, h

    # output ---------------------------------------------------------------------------------------------
    def svg(self):
        defs = f"<defs>{''.join(self.defs)}</defs>" if self.defs else ""
        return (
            f'<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{self.w}" height="{self.h}" '
            f'viewBox="0 0 {self.w} {self.h}">{defs}{"".join(self.parts)}</svg>'
        )

    def save(self, path):
        svg_to_file(self.svg(), path, width=self.w, height=self.h)
        return path

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
