# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           design.brand.production.build.kit.raster
# Responsibility:   Rasterisation of SVG strings to PIL images and files with the rsvg-convert program, and small
#                   image helpers (nearest-neighbour zoom, grey conversion, side-by-side sheets).
# Dependencies:     Pillow; the program rsvg-convert on the PATH (used as an executable only).
# Author:           Danaco Official
# Version:          2026-11-26
# License:          see the LICENSE file or https://www.danaco-group.pl
"""SVG to pixels."""

import io
import os
import subprocess
import tempfile

from PIL import Image

TMP = os.environ.get("TMPDIR", "/tmp")


def svg_to_png_bytes(svg, width=None, height=None, background=None, zoom=None, dpi=None):
    cmd = ["rsvg-convert", "-f", "png"]
    if width:
        cmd += ["-w", str(int(width))]
    if height:
        cmd += ["-h", str(int(height))]
    if zoom:
        cmd += ["-z", str(zoom)]
    if dpi:
        cmd += ["-d", str(dpi), "-p", str(dpi)]
    if background:
        cmd += ["-b", background]
    res = subprocess.run(cmd, input=svg.encode("utf-8"), stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=False)
    if res.returncode != 0:
        raise RuntimeError(res.stderr.decode("utf-8", "replace"))
    return res.stdout


def svg_to_image(svg, width=None, height=None, background=None, zoom=None):
    data = svg_to_png_bytes(svg, width, height, background, zoom)
    return Image.open(io.BytesIO(data)).convert("RGBA")


def svg_to_file(svg, path, width=None, height=None, background=None, zoom=None):
    data = svg_to_png_bytes(svg, width, height, background, zoom)
    with open(path, "wb") as fh:
        fh.write(data)
    return path


def svg_to_pdf(svg, path):
    res = subprocess.run(
        ["rsvg-convert", "-f", "pdf", "-o", path], input=svg.encode("utf-8"), stdout=subprocess.PIPE,
        stderr=subprocess.PIPE, check=False,
    )
    if res.returncode != 0:
        raise RuntimeError(res.stderr.decode("utf-8", "replace"))
    return path


def zoom_nearest(img, factor):
    return img.resize((img.width * factor, img.height * factor), Image.NEAREST)


def over(img, background):
    """Composite an RGBA image over a solid background colour string (#RRGGBB)."""
    from PIL import ImageColor

    bg = Image.new("RGBA", img.size, ImageColor.getrgb(background) + (255,))
    bg.alpha_composite(img)
    return bg

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
