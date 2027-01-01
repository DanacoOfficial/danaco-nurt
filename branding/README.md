<!-- Copyright (c) 2026 Dariusz Naharnowicz | Danaco. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           branding/README.md -->
<!-- Responsibility:   Inventory of the branding folder and the rules of use of the Danaco Nurt identity. -->
<!-- Dependencies:     identity.md and the files of this folder. -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.17, 2026-11-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Danaco Nurt identity

This folder holds the identity 1.1.0 of Danaco Nurt: the mark, the wordmark, the lockups, the grounds, the application icons, the renders, the approval boards, the print specification, the reference drawings of the terminal banner, the values of the interface, the films and the guidelines. The drawings are those of the production identity 1.0.0, accepted on 2026-11-26 and shipped with release 0.1.1; the identity 1.1.0 changes none of them and adds the interface, motion, the films and the gold for small text on light grounds. The assets are produced from the design pack of Danaco Official and are not regenerated in this repository. `identity.md` is the specification: decisions, values, construction, rules of use.

## The mark

Two identical chevrons on a grid of 96 x 96 units. The left chevron is silver and points back, the right chevron is gold and points forward; the right one is the left one turned by 180 degrees about the centre of the grid. A step and its undo are one figure. The channel between the two parallel arms is the stream (in Polish, *nurt*).

| Role | Value |
|---|---|
| Silver | `#DDE1E6` (221, 225, 230), 256-colour palette index 254 |
| Gold | `#C9A15A` (201, 161, 90), palette index 179 |
| Gold on light grounds: the mark, lines and titles from 24 px | `#A3722A` |
| Gold on light grounds: smaller text | `#8A5E1F` |
| Ink on light grounds | `#2B2F36` |
| Graphite | `#0B0C0E` |
| Cyan of code: the strings and the pipe `\|>` | `#4FD1F5`, palette index 81 |

## Inventory

| Path | Content |
|---|---|
| `svg/` | mark, drawings for 16, 24 and 32 pixels, wordmark, lockups (horizontal, vertical, compact), grounds and stream tiles |
| `raster/` | PNG copies of the vector files, `social-card.png` and `social-card@2x.png` |
| `icons/macos/` | `nurt.icns` |
| `icons/windows/` | `nurt.ico` (embedded in `nurt.exe`), `nurt-tile-150.png`, `nurt-tile-44.png` |
| `icons/linux/hicolor/` | `NxN/apps/nurt.png` for 16, 22, 24, 32, 48, 64, 96, 128, 192, 256 and 512, `scalable/apps/nurt.svg`, `symbolic/apps/nurt-symbolic.svg` |
| `icons/web/` | `favicon.ico`, `favicon.svg`, `apple-touch-icon.png`, `icon-192.png`, `icon-512.png`, `icon-maskable-512.png`, `site.webmanifest` |
| `render/` | 3D renders and `render-metadata.json` |
| `boards/` | the five approval boards |
| `video/` | four films and two animations with posters, subtitles, previews and the sources of the films |
| `print/` | print specification (`print-spec.pdf`), print colour values and print geometry values; Pantone numbers are candidates until the first print |
| `terminal/` | reference drawings of the start banner in half blocks and in ASCII, with ANSI colour samples |
| `tokens.css`, `identity.json` | colour tokens, the values of the interface in the dark and the light theme, and the decided values as data |
| `guidelines/` | the identity guidelines, edition 0.1.16 (current) in English and in Polish and the editions 0.1.1 and 0.1.0, and the scripts and sources that write them; see `guidelines/README.md` |

## Rules of use

1. Use the supplied files; do not redraw or retype the mark or the name.
2. Dark ground: `color-dark` or `white`; light ground: `color-light` or `black`; foil: `gold`; large screen formats: `metal`.
3. Clear space: the cap height of the wordmark in lockups, a quarter of the box height around the mark alone.
4. Below 48 pixels use the drawings for 32, 24 and 16 pixels; never scale the main drawing below 48 pixels.
5. The silver chevron is always left and raised, the gold chevron right and lowered; the tones are never swapped.
6. On light grounds the gold of the mark, of lines and of titles from 24 px is the deep gold `#A3722A`; gold text below 24 px is `#8A5E1F`. The light gold is never text on a light ground.
7. Cyan is a colour of code: the strings and the pipe `|>`. It is never a colour of the logo, of a button or of a link.
8. The tile of 150 pixels for Windows is used only with a dark ground declared in a manifest; without a manifest it is not shipped.

## Use of the name and the mark

The name Danaco Nurt and the marks in this folder are trademarks of Dariusz Naharnowicz; the name Danaco belongs to Danaco Holding Group Sp. z o.o. The Danaco Nurt License permits the use of the names only to state truthfully that the program is used or distributed; see `docs/site/compatibility.md` for the use of the name.

Binary files (PNG, ICO, ICNS, PDF) carry no header. The JSON, the web manifest and the reference drawings in `terminal/` are data files that must stay byte exact and carry no header.

<!-- Copyright (c) 2026 Dariusz Naharnowicz | Danaco. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
