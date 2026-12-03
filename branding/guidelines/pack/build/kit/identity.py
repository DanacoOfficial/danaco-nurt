# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           design.brand.production.build.kit.identity
# Responsibility:   The single source of the decided identity values of Danaco Nurt: mark constructions, wordmark
#                   specification, layouts of the lockups, colour variants, backgrounds and minimum sizes; builds the
#                   geometry of every layout as absolute coordinates.
# Dependencies:     design.brand.production.build.kit (geom, mark, spec, text, wordmark, colour); skia-python.
# Author:           Danaco Official
# Version:          2026-11-26
# License:          see the LICENSE file or https://www.danaco-group.pl
"""Decided values and layout geometry. Units of the lockups: cap height of the wordmark = 100."""

import mark as M
import spec as S
import text as T
import wordmark as W
from geom import segments_to_d, transform_segments

TOKENS = S.TOKENS

WORDMARK = W.WordmarkSpec(
    family="Geist",
    w_first=400,
    w_second=700,
    track_first=22.0,
    track_second=-4.0,
    pair={"Da": -10, "an": 4, "na": -4, "ac": 12, "co": -2, "Nu": 6, "ur": 6, "rt": 34},
    word_gap=40.0,
    bevel_n=100.0,
    bevel_t=100.0,
    bevel_r=100.0,
)

# Layout rules in cap units (cap height of the wordmark = 100).
HORIZONTAL = {"mark_height": 220.0, "gap": 75.0, "mark_shift": 3.0}
COMPACT = {"mark_height": 200.0, "gap": 68.0, "mark_shift": 3.0}
VERTICAL = {"mark_height": 380.0, "gap": 95.0}

# Variants: fills of the roles L (left chevron), R (right chevron), T1 (Danaco), T2 (Nurt).
VARIANTS = {
    "color-dark": {"L": TOKENS["silver"], "R": TOKENS["gold"], "T1": "#C9CED5", "T2": "#F6F7F8", "ground": TOKENS["graphite"]},
    "color-light": {"L": TOKENS["ink"], "R": TOKENS["gold_deep"], "T1": "#4A515C", "T2": "#0B0C0E", "ground": TOKENS["paper"]},
    "black": {"L": "#000000", "R": "#000000", "T1": "#000000", "T2": "#000000", "ground": "#FFFFFF"},
    "white": {"L": "#FFFFFF", "R": "#FFFFFF", "T1": "#FFFFFF", "T2": "#FFFFFF", "ground": "#0B0C0E"},
    "grey": {"L": "#2F2F2F", "R": "#777777", "T1": "#5C5C5C", "T2": "#141414", "ground": "#FFFFFF"},
    "grey-dark": {"L": "#E1E1E1", "R": "#A4A4A4", "T1": "#CDCDCD", "T2": "#F4F4F4", "ground": "#0B0C0E"},
    "gold": {"L": "url(#gold)", "R": "url(#gold)", "T1": "url(#gold)", "T2": "url(#gold)", "ground": TOKENS["graphite"]},
    "metal": {"L": "url(#silverMetal)", "R": "url(#goldMetal)", "T1": "#C9CED5", "T2": "#F6F7F8", "ground": TOKENS["graphite"]},
    "emboss-light": {"ground": "#E9EBEE", "fill": "#E9EBEE"},
    "emboss-dark": {"ground": "#16181C", "fill": "#16181C"},
}

LAYOUTS = ("horizontal", "vertical", "mark", "wordmark", "compact")

# Minimum sizes (digital in pixels, print in millimetres), derived in build_core from the geometry.
MIN_SIZES = {
    "mark": {"digital_px": 16, "print_mm": 6.0, "note": "drawing for 16 px up to 31 px, drawing for 24 px from 24 px, main drawing from 48 px"},
    "horizontal": {"digital_px": 96, "print_mm": 28.0, "note": "width"},
    "vertical": {"digital_px": 64, "print_mm": 20.0, "note": "width"},
    "compact": {"digital_px": 56, "print_mm": 20.0, "note": "width"},
    "wordmark": {"digital_px": 72, "print_mm": 22.0, "note": "width"},
}

_cache = {}


def wordmark():
    if "wm" not in _cache:
        _cache["wm"] = W.build(WORDMARK)
    return _cache["wm"]


def mark_items(spec, x, y_centre, height, x_is_left=True):
    """Absolute-coordinate path data of the two chevrons of a drawing, the box of the mark scaled to `height`.

    x is the left edge of the mark box, y_centre the vertical position of the centre of rotation of the mark.
    Returns (d_left, d_right, width_of_box).
    """
    x0, y0, x1, y1 = M.bbox(spec)
    s = height / (y1 - y0)

    def fn(p):
        return ((p[0] - x0) * s + x, (p[1] - M.CENTRE[1]) * s + y_centre)

    left = transform_segments(M.left_segments(spec), fn)
    right = transform_segments(M.right_segments(spec), fn)
    return segments_to_d(left, 2), segments_to_d(right, 2), (x1 - x0) * s


def _wm_items(dx, dy, which=("first", "second")):
    wm = wordmark()
    out = []
    for key, role in (("first", "T1"), ("second", "T2")):
        if key in which:
            out.append((T.path_to_d(wm[key], places=2, dx=dx, dy=dy), role))
    return out


def layout(name):
    """Return (items, viewbox) of a layout; items = list of (path data, role); viewbox = (x, y, w, h)."""
    wm = wordmark()
    top, bottom = wm["top"], wm["bottom"]
    if name == "wordmark":
        items = _wm_items(0, 0)
        return items, (0.0, top, wm["width"], bottom - top)
    if name == "mark":
        return mark_layout()
    if name == "horizontal":
        r = HORIZONTAL
        yc = -50.0 + r["mark_shift"]
        d1, d2, mw = mark_items(S.MAIN, 0.0, yc, r["mark_height"])
        tx = mw + r["gap"]
        items = [(d1, "L"), (d2, "R")] + _wm_items(tx, 0.0)
        y_top = min(yc - r["mark_height"] / 2, top)
        y_bot = max(yc + r["mark_height"] / 2, bottom)
        return items, (0.0, y_top, tx + wm["width"], y_bot - y_top)
    if name == "compact":
        r = COMPACT
        yc = -50.0 + r["mark_shift"]
        d1, d2, mw = mark_items(S.MAIN, 0.0, yc, r["mark_height"])
        tx = mw + r["gap"]
        second_left = wm["x_second"][0]
        items = [(d1, "L"), (d2, "R")] + _wm_items(tx - second_left, 0.0, ("second",))
        width = tx + (wm["x_second"][1] - second_left)
        y_top = min(yc - r["mark_height"] / 2, top)
        y_bot = max(yc + r["mark_height"] / 2, bottom)
        return items, (0.0, y_top, width, y_bot - y_top)
    if name == "vertical":
        r = VERTICAL
        width = wm["width"]
        d1, d2, mw = mark_items(S.MAIN, 0.0, 0.0, r["mark_height"])
        x_mark = (width - mw) / 2
        d1, d2, mw = mark_items(S.MAIN, x_mark, r["mark_height"] / 2, r["mark_height"])
        base = r["mark_height"] + r["gap"] + 100.0
        items = [(d1, "L"), (d2, "R")] + _wm_items(0.0, base)
        return items, (0.0, 0.0, width, base + wm["bottom"])
    raise ValueError(name)


def mark_layout(spec=None, height=96.0):
    """The mark alone on its 96 x 96 canvas (viewBox 0 0 96 96)."""
    spec = spec or S.MAIN
    x0, y0, x1, y1 = M.bbox(spec)
    d1 = segments_to_d(M.left_segments(spec), 3)
    d2 = segments_to_d(M.right_segments(spec), 3)
    return [(d1, "L"), (d2, "R")], (0.0, 0.0, 96.0, 96.0)

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
