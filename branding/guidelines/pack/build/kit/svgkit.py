# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           design.brand.production.build.kit.svgkit
# Responsibility:   Writes the SVG files of the identity: the full Danaco header as XML comments, definitions of the gold
#                   foil gradient and of the embossing filter, fills of the colour variants, document assembly.
# Dependencies:     design.brand.production.build.kit.identity.
# Author:           Danaco Official
# Version:          2026-11-26
# License:          see the LICENSE file or https://www.danaco-group.pl
"""SVG documents of the logo variants."""

import os

import identity as I
from geom import fmt

VERSION = "production 1.0.0, 2026-11-26"

GOLD_STOPS = [
    (0.00, "#EBD29B"),
    (0.22, "#CFA45C"),
    (0.45, "#F2DBA6"),
    (0.70, "#B7863F"),
    (1.00, "#D9B672"),
]


def header(module, responsibility, dependencies="none."):
    lines = [
        "Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.",
        "Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl",
        "https://github.com/DanacoOfficial | support@danaco-group.pl",
        "",
        f"Module:           {module}",
        f"Responsibility:   {responsibility}",
        f"Dependencies:     {dependencies}",
        "Author:           Danaco Official",
        f"Version:          {VERSION}",
        "License:          see the LICENSE file or https://www.danaco-group.pl",
    ]
    out = []
    for ln in lines:
        assert "--" not in ln, ln
        out.append(f"<!-- {ln} -->" if ln else "<!-- -->")
    return "\n".join(out) + "\n"


def gold_defs(vb):
    x, y, w, h = vb
    stops = "".join(f'<stop offset="{o}" stop-color="{c}"/>' for o, c in GOLD_STOPS)
    return (
        f'<linearGradient id="gold" gradientUnits="userSpaceOnUse" x1="{fmt(x)}" y1="{fmt(y)}" '
        f'x2="{fmt(x + w)}" y2="{fmt(y + h)}">{stops}</linearGradient>'
    )


SILVER_METAL = [(0.00, "#F7F9FB"), (0.16, "#C3C9D1"), (0.36, "#EEF1F4"), (0.58, "#9AA1AA"), (0.80, "#D8DCE2"), (1.00, "#8A919A")]
GOLD_METAL = [(0.00, "#F6E3B4"), (0.22, "#D6AE66"), (0.46, "#B9893F"), (0.70, "#F0D6A0"), (1.00, "#A9792F")]


def metal_defs(unit):
    """Flat premium metal: brushed silver and polished gold plates with a lit edge (units of the mark scale)."""

    def grad(gid, stops):
        s = "".join(f'<stop offset="{o}" stop-color="{c}"/>' for o, c in stops)
        return f'<linearGradient id="{gid}" x1="0.05" y1="0" x2="0.95" y2="1">{s}</linearGradient>'

    fx, fy = 0.006 / unit, 0.9 / unit
    return (
        grad("silverMetal", SILVER_METAL)
        + grad("goldMetal", GOLD_METAL)
        + '<linearGradient id="edge" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#FFFFFF" stop-opacity="0.9"/>'
        '<stop offset="0.5" stop-color="#FFFFFF" stop-opacity="0.12"/><stop offset="1" stop-color="#000000" stop-opacity="0.38"/></linearGradient>'
        f'<filter id="brush" x="0" y="0" width="1" height="1" color-interpolation-filters="sRGB">'
        f'<feTurbulence type="fractalNoise" baseFrequency="{fmt(fx, 5)} {fmt(fy, 4)}" numOctaves="2" seed="11" result="noise"/>'
        '<feColorMatrix in="noise" type="matrix" values="0.33 0.33 0.33 0 0 0.33 0.33 0.33 0 0 0.33 0.33 0.33 0 0 0 0 0 0 1" result="grey"/>'
        '<feComponentTransfer in="grey" result="grain"><feFuncR type="linear" slope="0.42" intercept="0.80"/>'
        '<feFuncG type="linear" slope="0.42" intercept="0.80"/><feFuncB type="linear" slope="0.42" intercept="0.80"/></feComponentTransfer>'
        '<feBlend in="SourceGraphic" in2="grain" mode="multiply" result="lit"/><feComposite in="lit" in2="SourceGraphic" operator="in"/></filter>'
    )


def emboss_defs(variant, d):
    dark = variant == "emboss-dark"
    sh_op, hl_op = (0.95, 0.30) if dark else (0.55, 1.0)
    sh_col = "#000000" if dark else "#6B7480"
    s = d * 0.8
    return (
        f'<filter id="emboss" x="-6%" y="-12%" width="112%" height="124%" color-interpolation-filters="sRGB">'
        f'<feGaussianBlur in="SourceAlpha" stdDeviation="{fmt(s)}" result="blur"/>'
        f'<feOffset in="blur" dx="{fmt(d)}" dy="{fmt(d)}" result="shadowOffset"/>'
        f'<feFlood flood-color="{sh_col}" flood-opacity="{sh_op}"/>'
        f'<feComposite in2="shadowOffset" operator="in" result="shadow"/>'
        f'<feOffset in="blur" dx="{fmt(-d)}" dy="{fmt(-d)}" result="lightOffset"/>'
        f'<feFlood flood-color="#FFFFFF" flood-opacity="{hl_op}"/>'
        f'<feComposite in2="lightOffset" operator="in" result="light"/>'
        f'<feMerge><feMergeNode in="shadow"/><feMergeNode in="light"/><feMergeNode in="SourceGraphic"/></feMerge>'
        f"</filter>"
        f'<linearGradient id="plateau" x1="0" y1="0" x2="1" y2="1">'
        f'<stop offset="0" stop-color="{"#23262C" if dark else "#F1F2F4"}"/>'
        f'<stop offset="1" stop-color="{"#16181C" if dark else "#E4E6EA"}"/></linearGradient>'
    )


def document(items, vb, variant, title, desc, module, responsibility, padding=0.0, emboss_d=2.0, unit=1.0):
    x, y, w, h = vb
    spec = I.VARIANTS[variant]
    pad = padding
    vbx, vby, vbw, vbh = x - pad, y - pad, w + 2 * pad, h + 2 * pad
    defs = ""
    body = ""
    if variant == "gold":
        defs = gold_defs((vbx, vby, vbw, vbh))
        body = "".join(f'<path fill="url(#gold)" d="{d}"/>' for d, _ in items)
    elif variant == "metal":
        defs = metal_defs(unit)
        sw = fmt(0.55 * unit)
        parts = []
        for d, role in items:
            if role in ("L", "R"):
                parts.append(f'<path fill="{spec[role]}" filter="url(#brush)" stroke="url(#edge)" stroke-width="{sw}" stroke-linejoin="round" d="{d}"/>')
            else:
                parts.append(f'<path fill="{spec[role]}" d="{d}"/>')
        body = "".join(parts)
    elif variant.startswith("emboss"):
        defs = emboss_defs(variant, emboss_d)
        ground = f'<rect x="{fmt(vbx)}" y="{fmt(vby)}" width="{fmt(vbw)}" height="{fmt(vbh)}" fill="{spec["ground"]}"/>'
        paths = "".join(f'<path d="{d}"/>' for d, _ in items)
        body = ground + f'<g fill="url(#plateau)" filter="url(#emboss)">{paths}</g>'
    else:
        body = "".join(f'<path fill="{spec[role]}" d="{d}"/>' for d, role in items)
    defs_el = f"<defs>{defs}</defs>" if defs else ""
    return (
        header(module, responsibility)
        + f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{fmt(vbx)} {fmt(vby)} {fmt(vbw)} {fmt(vbh)}" role="img" '
        f'aria-label="{title}"><title>{title}</title><desc>{desc}</desc>{defs_el}{body}</svg>\n'
    )


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as fh:
        fh.write(text)
    return path

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
