<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           branding/guidelines/README.md -->
<!-- Responsibility:   Inventory of the identity guidelines and the commands that write them. -->
<!-- Dependencies:     the files of this folder. -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.12, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Identity guidelines

This folder holds the two editions of the identity guidelines of Danaco Nurt and the scripts that write them. Each edition is reproduced byte for byte from the files of this folder.

| Edition | File | Describes | Written by |
|---|---|---|---|
| 0.1.1 (current) | `guidelines-0.1.1.pdf`, 31 pages of 1600 x 900 | the production identity 1.0.0, shipped since release 0.1.1 | `book_production.py` from `pack/` |
| 0.1.0 (earlier) | `guidelines-0.1.0.pdf`, 26 pages of 1280 x 720 | the identity of release 0.1.0 | `book.py` with `build.py`, `letters.py` and `lockup.py` |

## Inventory

| Path | Content |
|---|---|
| `book.py` | entry point for both editions (`--edition 0.1.0` or `0.1.1`); draws edition 0.1.0 itself and runs `book_production.py` for edition 0.1.1 |
| `book_production.py` | pages of edition 0.1.1 as SVG boards of the kit, joined into one PDF |
| `build.py`, `letters.py`, `lockup.py` | construction of the mark, the drawn letters and the lockups of the identity of release 0.1.0, used by edition 0.1.0 |
| `raster/social-card.png`, `render/nurt-hero.png` | images of the identity of release 0.1.0 shown in edition 0.1.0 |
| `pack/build/kit/` | the kit of the production identity: geometry, mark, wordmark, text as outlines, boards, rasterisation |
| `pack/icons/`, `pack/mockups/` | the images of the production identity shown in edition 0.1.1 that exist only in the pack: the application icons and the mockups |
| `../raster/`, `../render/`, `../boards/`, `../icons/` | the other images shown in edition 0.1.1 (backgrounds, emboss lockups, social card, renders, board before/after, Linux and web icons); the repository keeps each of them once, and `book_production.py` reads them there (table `SHARED`) when the pack does not hold them |

## Writing the guidelines

Edition 0.1.1 needs Python 3.13 with Pillow, fontTools, uharfbuzz, skia-python, shapely and numpy, the program `rsvg-convert`, and the variable fonts Geist, Geist Mono, Inter and JetBrains Mono in the layout of the Google Fonts repository (`geist/Geist[wght].ttf`, `geistmono/GeistMono[wght].ttf`, `inter/Inter[opsz,wght].ttf`, `jetbrainsmono/JetBrainsMono[wght].ttf`) in the directory named by `NURT_BRAND_FONTS`:

```sh
NURT_BRAND_FONTS=FONT_DIRECTORY python3 -I branding/guidelines/book.py --edition 0.1.1 --pack branding/guidelines/pack --python PYTHON
```

`PYTHON` is the interpreter of the environment with the packages above. Edition 0.1.0 needs Python with fontTools, the program `rsvg-convert`, and in `FONT_DIRECTORY` the files `InterDisplay-Regular.otf`, `InterDisplay-SemiBold.otf`, `InterDisplay-Bold.otf`, `Inter-Regular.otf`, `Inter-SemiBold.otf`, `JetBrainsMono-Regular.ttf` and `JetBrainsMono-Bold.ttf`:

```sh
python3 -I branding/guidelines/book.py --edition 0.1.0 --fonts FONT_DIRECTORY --hero branding/guidelines/render/nurt-hero.png
```

Each command writes `guidelines-EDITION.pdf` in this folder unless `--out` is given. The text of every page is converted to outlines, so the PDF does not depend on installed fonts; two runs on the same sources and font versions write the same bytes.

The fonts are licensed under the SIL Open Font License 1.1 and are not part of this repository.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
