# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           design.brand.production.build.kit.mark
# Responsibility:   Parametric construction of the Danaco Nurt mark: two identical chevrons on a 96 x 96 grid, the second
#                   being the first turned by 180 degrees about the centre; contours, bounding boxes and polygons.
# Dependencies:     design.brand.production.build.kit.geom; shapely for the optional polygon helpers.
# Author:           Danaco Official
# Version:          2026-11-26
# License:          see the LICENSE file or https://www.danaco-group.pl
"""Construction of the mark.

The mark is one chevron and the same chevron turned by 180 degrees about the centre (48, 48) of the grid. The raised
chevron points left (silver, a step back), the lowered one points right (gold, a step forward). The arms rise and fall
at the angle `theta` against the horizontal. The ends of the arms are cut by vertical lines, the outer corner of a
chevron is rounded, the inner corner is sharp. The clear band between the lower arm of the left chevron and the upper
arm of the right chevron, measured across the band, is the stream (`gap`).
"""

import math
from dataclasses import dataclass, replace

from geom import fillet_contour, rotate_about, sample_segments, segments_to_d, transform_segments

GRID = 96.0
CENTRE = (GRID / 2, GRID / 2)


@dataclass(frozen=True)
class Spec:
    theta: float = 36.5
    width: float = 11.0
    gap: float = 5.0
    apex_x: float = 20.0
    end_x: float = 45.5
    end_round: float = 1.3
    inner_round: float = 0.5
    outer_round: float = -1.0
    cut_tilt: float = 0.0

    def with_(self, **kw):
        return replace(self, **kw)


def apex_y(spec):
    """Height of the centre line apex of the raised chevron; fixes the stream width across the two chevrons."""
    th = math.radians(spec.theta)
    s, c = math.sin(th), math.cos(th)
    return (GRID - ((GRID - 2 * spec.apex_x) * s - (spec.width + spec.gap)) / c) / 2


def left_vertices(spec):
    """Six vertices of the raised chevron, clockwise from the end of the upper arm."""
    th = math.radians(spec.theta)
    s, c = math.sin(th), math.cos(th)
    half = spec.width / 2
    xa, ya, xe = spec.apex_x, apex_y(spec), spec.end_x
    tilt = math.tan(math.radians(spec.cut_tilt))

    def edge_end(normal, direction, sign):
        px, py = xa + half * normal[0], ya + half * normal[1]
        # cut line through x = xe at the edge, tilted by cut_tilt (sign: +1 upper arm, -1 lower arm)
        # solve the intersection of the edge line with x = xe + tilt * (y - ya) * sign
        # edge: (px + t dx, py + t dy); cut: x - xe - sign * tilt * (y - ya) = 0
        a = direction[0] - sign * tilt * direction[1]
        b = xe + sign * tilt * (py - ya) - px
        t = b / a
        return px + t * direction[0], py + t * direction[1]

    up, down = (c, -s), (c, s)
    outer_up, outer_down = (-s, -c), (-s, c)
    inner_up, inner_down = (s, c), (s, -c)
    return [
        edge_end(outer_up, up, +1),
        (xa - half / s, ya),
        edge_end(outer_down, down, -1),
        edge_end(inner_down, down, -1),
        (xa + half / s, ya),
        edge_end(inner_up, up, +1),
    ]


def left_segments(spec):
    outer = spec.outer_round if spec.outer_round >= 0 else spec.width / 2
    radii = [spec.end_round, outer, spec.end_round, spec.end_round, spec.inner_round, spec.end_round]
    return fillet_contour(left_vertices(spec), radii)


def right_segments(spec):
    return transform_segments(left_segments(spec), lambda p: rotate_about(p, CENTRE, 180.0))


def paths(spec):
    """Return the two SVG path strings (silver chevron, gold chevron)."""
    return segments_to_d(left_segments(spec)), segments_to_d(right_segments(spec))


def polygons(spec, steps=32):
    from shapely.geometry import Polygon

    return (
        Polygon(sample_segments(left_segments(spec), steps)),
        Polygon(sample_segments(right_segments(spec), steps)),
    )


def bbox(spec):
    a, b = polygons(spec)
    x0, y0, x1, y1 = a.union(b).bounds
    return x0, y0, x1, y1


def stream_width(spec):
    """Smallest distance between the two chevrons, measured on the polygons."""
    a, b = polygons(spec)
    return a.distance(b)


def plain_pair_polygons(spec, steps=32):
    """The plain `<>` pair: the same chevron and its mirror image, on one level, for the distinctness measure."""
    from shapely.affinity import scale as shp_scale
    from shapely.geometry import Polygon

    left = Polygon(sample_segments(left_segments(spec), steps))
    cy = left.centroid.y
    right = shp_scale(left, xfact=-1, yfact=1, origin=(GRID / 2, cy))
    return left, right


def overlap_with_plain_pair(spec):
    """Intersection over union of the mark and the plain `<>` pair after centring both on their bounding boxes."""
    from shapely.affinity import translate
    from shapely.ops import unary_union

    mark = unary_union(polygons(spec))
    pair = unary_union(plain_pair_polygons(spec))
    mx0, my0, mx1, my1 = mark.bounds
    px0, py0, px1, py1 = pair.bounds
    pair = translate(pair, (mx0 + mx1) / 2 - (px0 + px1) / 2, (my0 + my1) / 2 - (py0 + py1) / 2)
    inter = mark.intersection(pair).area
    union = mark.union(pair).area
    return inter / union

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
