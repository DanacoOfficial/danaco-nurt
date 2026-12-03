# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           design.brand.production.build.kit.geom
# Responsibility:   Plane geometry for the Danaco Nurt production mark: contours with circular fillets drawn as cubic
#                   Bezier curves, SVG path strings, sampling to polygons and rasterisation masks for measurements.
# Dependencies:     Python standard library; numpy; shapely (BSD-3-Clause).
# Author:           Danaco Official
# Version:          2026-11-26
# License:          see the LICENSE file or https://www.danaco-group.pl
"""Contours made of straight edges and circular fillets, kept as cubic Bezier curves."""

import math


def fmt(value, places=3):
    """Format a number for SVG output without trailing zeros."""
    text = f"{value:.{places}f}".rstrip("0").rstrip(".")
    return "0" if text in ("-0", "") else text


def pt(p, places=3):
    return f"{fmt(p[0], places)} {fmt(p[1], places)}"


def fillet_contour(vertices, radii):
    """Return a closed contour as a list of segments.

    The result starts with ("M", p) and then holds ("L", p) and ("C", c1, c2, p) entries; the contour is closed.
    A vertex with radius 0 stays sharp. A fillet is a circular arc tangent to both edges, drawn with one cubic curve
    (the control handle is 4/3 * tan(turn / 4) * radius, the standard circular-arc approximation).
    """
    count = len(vertices)
    corners = []
    for i, (x, y) in enumerate(vertices):
        px, py = vertices[i - 1]
        nx, ny = vertices[(i + 1) % count]
        a = (px - x, py - y)
        b = (nx - x, ny - y)
        la, lb = math.hypot(*a), math.hypot(*b)
        a = (a[0] / la, a[1] / la)
        b = (b[0] / lb, b[1] / lb)
        r = radii[i]
        if r <= 0:
            corners.append(((x, y), None))
            continue
        interior = math.acos(max(-1.0, min(1.0, a[0] * b[0] + a[1] * b[1])))
        dist = r / math.tan(interior / 2)
        t1 = (x + a[0] * dist, y + a[1] * dist)
        t2 = (x + b[0] * dist, y + b[1] * dist)
        turn = math.pi - interior
        handle = 4.0 / 3.0 * math.tan(turn / 4.0) * r
        c1 = (t1[0] - a[0] * handle, t1[1] - a[1] * handle)
        c2 = (t2[0] - b[0] * handle, t2[1] - b[1] * handle)
        corners.append(((x, y), (t1, c1, c2, t2)))
    segments = []
    first = corners[0]
    start = first[1][3] if first[1] else first[0]
    segments.append(("M", start))
    for i in range(1, count + 1):
        p, fil = corners[i % count]
        if fil:
            t1, c1, c2, t2 = fil
            segments.append(("L", t1))
            segments.append(("C", c1, c2, t2))
        else:
            segments.append(("L", p))
    return segments


def segments_to_d(segments, places=3):
    out = []
    for seg in segments:
        if seg[0] == "M":
            out.append("M" + pt(seg[1], places))
        elif seg[0] == "L":
            out.append("L" + pt(seg[1], places))
        else:
            out.append("C" + pt(seg[1], places) + " " + pt(seg[2], places) + " " + pt(seg[3], places))
    out.append("Z")
    return "".join(out)


def transform_segments(segments, fn):
    """Apply a point mapping to every point of a segment list."""
    out = []
    for seg in segments:
        out.append((seg[0],) + tuple(fn(p) for p in seg[1:]))
    return out


def sample_segments(segments, steps=24):
    """Sample a segment list to a polygon (list of points)."""
    pts = []
    cur = None
    for seg in segments:
        if seg[0] == "M":
            cur = seg[1]
            pts.append(cur)
        elif seg[0] == "L":
            cur = seg[1]
            pts.append(cur)
        else:
            c1, c2, p = seg[1], seg[2], seg[3]
            for k in range(1, steps + 1):
                t = k / steps
                u = 1 - t
                x = u ** 3 * cur[0] + 3 * u * u * t * c1[0] + 3 * u * t * t * c2[0] + t ** 3 * p[0]
                y = u ** 3 * cur[1] + 3 * u * u * t * c1[1] + 3 * u * t * t * c2[1] + t ** 3 * p[1]
                pts.append((x, y))
            cur = p
    return pts


def rotate_about(p, centre, degrees):
    a = math.radians(degrees)
    ca, sa = math.cos(a), math.sin(a)
    x, y = p[0] - centre[0], p[1] - centre[1]
    return (centre[0] + x * ca - y * sa, centre[1] + x * sa + y * ca)

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
