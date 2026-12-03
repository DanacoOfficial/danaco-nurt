# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           design.brand.production.build.kit.spec
# Responsibility:   The decided constructions of the production mark (main drawing and the drawings for 32, 24 and 16
#                   pixels) and the colour tokens of the identity.
# Dependencies:     design.brand.production.build.kit.mark.
# Author:           Danaco Official
# Version:          2026-11-26
# License:          see the LICENSE file or https://www.danaco-group.pl
"""Decided values. Every other module of the build takes its numbers from here."""

import math

from mark import Spec

SLOPE = math.degrees(math.atan2(3.0, 4.0))  # 36.8699 degrees: the arms rise 3 for every 4 units of run

# Main drawing (48 px and larger). Rules: slope 3:4; stroke : stream = 2 : 1 (11 and 5.5 units); the clearance between the chevrons is
# the stream everywhere, which fixes the position of the cuts: x = 49.7, so that every cut passes the axis of the grid by 1.7 units
# (the gold tip enters the mouth of the silver chevron by 3.4 units and the chevrons are no longer separable by a vertical line).
MAIN = Spec(theta=SLOPE, width=11.0, gap=5.5, apex_x=20.0, end_x=49.7, end_round=1.2, inner_round=0.6)

# Drawings for small sizes. The canvas of 96 units is mapped to the pixel size (16 px: 6 units per pixel; 24 px: 4; 32 px: 3),
# so that the cut faces of the chevrons fall on pixel edges: x = 7 and 9 px at 16 px, 11 and 13 px at 24 px, 16 px flush at
# 32 px; the stroke and the stream measure whole or half pixels; the outer apex has the radius of half the stroke; there is
# no nesting, because the nest would be a fraction of a pixel.
S32 = Spec(theta=SLOPE, width=12.0, gap=6.0, apex_x=16.5, end_x=48.0, end_round=0.0, inner_round=0.0)  # 4.0 px, 2.0 px
S24 = Spec(theta=SLOPE, width=14.0, gap=7.0, apex_x=14.4, end_x=44.0, end_round=0.0, inner_round=0.0)  # 3.5 px, 1.75 px
S16 = Spec(theta=SLOPE, width=18.0, gap=9.0, apex_x=15.0, end_x=42.0, end_round=0.0, inner_round=0.0)  # 3.0 px, 1.5 px

DRAWINGS = {"main": MAIN, "s32": S32, "s24": S24, "s16": S16}

# Colour tokens. Dark ground: silver and gold of different lightness; light ground: ink and deep gold.
TOKENS = {
    "graphite": "#0B0C0E",
    "graphite_soft": "#15171A",
    "black_deep": "#050506",
    "silver": "#DDE1E6",
    "gold": "#C9A15A",
    "ink": "#2B2F36",
    "gold_deep": "#A3722A",
    "paper": "#F6F7F8",
    "paper_warm": "#F2EEE6",
    "gold_ground": "#D9BC85",
    "caption": "#7C8390",
}

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
