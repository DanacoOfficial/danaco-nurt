// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-contracts/src/product_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (product_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

const ALL_TEXTS: &[&str] = &[
    PRODUCT_NAME,
    PROGRAM_NAME,
    TAGLINE,
    COPYRIGHT_NOTICE,
    LICENSE_NOTICE,
    BANNER_HINT,
];

const BANNER_TEXT: &str = concat!(
    "           ▄██\n",
    "        ▄▄████\n",
    "      ▄██████▀\n",
    "   ▄██████▀                  Danaco Nurt\n",
    " ▄█████▀▀   ▄▄▄\n",
    "██████▄     ████▄            Command shell and language where every change can be undone\n",
    " ▀██████▄   ▀██████▄\n",
    "   ▀▀██████▄  ▀██████▄▄      nurt 1.2.3\n",
    "      ▀██████▄   ▀██████▄\n",
    "         ▀████     ▀██████   Type 'help' to get started.\n",
    "           ▀▀▀   ▄▄█████▀\n",
    "               ▄██████▀      Copyright (c) 2026 Danaco Holding Group Sp. z o.o. All rights reserved.\n",
    "            ▄██████▀\n",
    "            ████▀▀\n",
    "            ██▀"
);

#[test]
fn canonical_sentence_is_exact() {
    assert_eq!(
        TAGLINE,
        "Command shell and language where every change can be undone"
    );
}

#[test]
fn version_texts_are_exact() {
    assert_eq!(version_line("1.2.3"), "nurt 1.2.3");
    assert_eq!(
        long_version("1.2.3", Some(("0123abc", "2026-11-22"))),
        "nurt 1.2.3 (0123abc 2026-11-22)\n\
             Copyright (c) 2026 Danaco Holding Group Sp. z o.o. All rights reserved.\n\
             License: Apache-2.0"
    );
    assert_eq!(
        long_version("1.2.3", None),
        "nurt 1.2.3\n\
             Copyright (c) 2026 Danaco Holding Group Sp. z o.o. All rights reserved.\n\
             License: Apache-2.0"
    );
}

#[test]
fn help_lines_are_exact() {
    assert_eq!(
        help_summary(),
        "Command shell and language where every change can be undone."
    );
    assert_eq!(
        session_help_heading("1.2.3"),
        "Danaco Nurt 1.2.3 - command shell and language where every change can be undone"
    );
}

#[test]
fn banner_is_exact() {
    assert_eq!(banner("1.2.3"), BANNER_TEXT);
}

/// Characters of a drawing with the roles of their cells, as a grid.
fn grid(drawing: BannerDrawing) -> Vec<Vec<(char, char)>> {
    let (glyphs, roles) = drawing.rows();
    let width = drawing.width();
    glyphs
        .iter()
        .zip(roles)
        .map(|(glyphs, roles)| {
            let mut glyphs: Vec<char> = glyphs.chars().collect();
            let mut roles: Vec<char> = roles.chars().collect();
            glyphs.resize(width, ' ');
            roles.resize(width, ' ');
            glyphs.into_iter().zip(roles).collect()
        })
        .collect()
}

const DRAWINGS: [BannerDrawing; 2] = [BannerDrawing::HalfBlocks, BannerDrawing::Ascii];

#[test]
fn drawings_have_the_documented_size_and_no_trailing_space() {
    assert_eq!(BANNER_BLOCKS.len(), 15);
    assert_eq!(BANNER_ASCII.len(), 14);
    for drawing in DRAWINGS {
        let (glyphs, _) = drawing.rows();
        let widest = glyphs.iter().map(|row| row.chars().count()).max();
        assert_eq!(widest, Some(drawing.width()));
        for row in glyphs {
            assert_eq!(*row, row.trim_end(), "{row}");
        }
    }
    assert!(BANNER_ASCII.iter().all(|row| row.is_ascii()));
}

#[test]
fn role_rows_are_as_long_as_glyph_rows_and_every_glyph_has_a_role() {
    for drawing in DRAWINGS {
        let (glyphs, roles) = drawing.rows();
        assert_eq!(glyphs.len(), roles.len());
        for (glyph_row, role_row) in glyphs.iter().zip(roles) {
            assert_eq!(glyph_row.chars().count(), role_row.chars().count());
            for (glyph, role) in glyph_row.chars().zip(role_row.chars()) {
                if glyph == ' ' {
                    assert_eq!(role, ' ', "{glyph_row}");
                } else {
                    assert!(role == 's' || role == 'g', "{glyph_row} {role_row}");
                }
            }
        }
    }
}

/// The character that a half block becomes when the drawing is turned by
/// 180 degrees.
fn turned(glyph: char) -> char {
    match glyph {
        '\u{2580}' => '\u{2584}',
        '\u{2584}' => '\u{2580}',
        other => other,
    }
}

#[test]
fn turning_a_drawing_by_180_degrees_with_the_roles_exchanged_gives_the_same_drawing() {
    for drawing in DRAWINGS {
        let cells = grid(drawing);
        let (height, width) = (cells.len(), drawing.width());
        for (row, line) in cells.iter().enumerate() {
            for (column, (glyph, role)) in line.iter().enumerate() {
                let (other, other_role) = cells[height - 1 - row][width - 1 - column];
                let expected = match role {
                    's' => 'g',
                    'g' => 's',
                    _ => ' ',
                };
                assert_eq!(turned(*glyph), other, "{drawing:?} {row} {column}");
                assert_eq!(expected, other_role, "{drawing:?} {row} {column}");
            }
        }
    }
}

#[test]
fn each_chevron_is_one_connected_shape() {
    for drawing in DRAWINGS {
        let cells = grid(drawing);
        for role in ['s', 'g'] {
            let members: Vec<(usize, usize)> = cells
                .iter()
                .enumerate()
                .flat_map(|(row, line)| {
                    line.iter()
                        .enumerate()
                        .filter(move |(_, (_, own))| *own == role)
                        .map(move |(column, _)| (row, column))
                })
                .collect();
            let mut seen = vec![members[0]];
            let mut open = vec![members[0]];
            while let Some((row, column)) = open.pop() {
                let next: Vec<(usize, usize)> = members
                    .iter()
                    .copied()
                    .filter(|(r, c)| {
                        r.abs_diff(row) + c.abs_diff(column) == 1 && !seen.contains(&(*r, *c))
                    })
                    .collect();
                seen.extend(next.iter().copied());
                open.extend(next);
            }
            assert_eq!(seen.len(), members.len(), "{drawing:?} {role}");
        }
    }
}

#[test]
fn chevrons_are_separated_by_a_clear_cell_in_every_row_where_both_occur() {
    for drawing in DRAWINGS {
        for line in grid(drawing) {
            let last_silver = line.iter().rposition(|(_, role)| *role == 's');
            let first_gold = line.iter().position(|(_, role)| *role == 'g');
            if let (Some(silver), Some(gold)) = (last_silver, first_gold) {
                assert!(gold > silver + 1, "{drawing:?} {line:?}");
            }
        }
    }
}

/// The text of a line of the banner.
fn plain(line: &BannerLine) -> String {
    line.iter().map(|(glyph, _)| *glyph).collect()
}

#[test]
fn text_stands_beside_the_drawing_on_a_wide_terminal() {
    let longest = banner_text("1.2.3")
        .iter()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0);
    for drawing in DRAWINGS {
        let lines = banner_lines(
            "1.2.3",
            drawing,
            Some(drawing.width() + BANNER_GAP + longest),
        );
        let text = banner_text("1.2.3");
        assert_eq!(lines.len(), drawing.rows().0.len());
        for (index, row) in BANNER_TEXT_ROWS.iter().enumerate() {
            let line = plain(&lines[*row]);
            let start = drawing.width() + BANNER_GAP;
            assert_eq!(line.chars().skip(start).collect::<String>(), text[index]);
            assert!(line.chars().take(start).any(|glyph| glyph != ' '));
        }
        assert_eq!(
            lines[BANNER_TEXT_ROWS[0]].last().map(|cell| cell.1),
            Some(BannerRole::Name)
        );
        assert!(
            lines
                .iter()
                .all(|line| plain(line) == plain(line).trim_end())
        );
    }
}

#[test]
fn text_goes_below_the_drawing_on_a_terminal_that_is_too_narrow_for_both() {
    let width = BANNER_BLOCKS_WIDTH + BANNER_GAP + 70;
    let lines = banner_lines("1.2.3", BannerDrawing::HalfBlocks, Some(width));
    assert_eq!(lines.len(), BANNER_BLOCKS.len() + 1 + 5);
    assert!(lines[BANNER_BLOCKS.len()].is_empty());
    assert_eq!(plain(&lines[BANNER_BLOCKS.len() + 1]), "Danaco Nurt");
    assert_eq!(plain(&lines[BANNER_BLOCKS.len() + 3]), "nurt 1.2.3");
    let at_drawing = banner_lines(
        "1.2.3",
        BannerDrawing::HalfBlocks,
        Some(BANNER_BLOCKS_WIDTH),
    );
    assert_eq!(at_drawing.len(), lines.len());
}

#[test]
fn drawing_is_left_out_on_a_terminal_narrower_than_the_drawing() {
    let lines = banner_lines(
        "1.2.3",
        BannerDrawing::HalfBlocks,
        Some(BANNER_BLOCKS_WIDTH - 1),
    );
    let text: Vec<String> = lines.iter().map(plain).collect();
    assert_eq!(text, banner_text("1.2.3"));
    assert_eq!(lines[0][0].1, BannerRole::Name);
    assert_eq!(lines[1][0].1, BannerRole::Plain);
}

#[test]
fn banner_text_is_built_from_the_product_constants() {
    let text = banner_text("1.2.3");
    assert_eq!(text[0], PRODUCT_NAME);
    assert_eq!(text[1], TAGLINE);
    assert_eq!(text[2], version_line("1.2.3"));
    assert_eq!(text[3], BANNER_HINT);
    assert_eq!(text[4], COPYRIGHT_NOTICE);
}

#[test]
fn manual_page_name_is_exact() {
    assert_eq!(
        man_name(),
        "nurt - command shell and language where every change can be undone"
    );
}

#[test]
fn texts_are_ascii_without_audience_suffix() {
    let derived = [
        version_line("1.2.3"),
        long_version("1.2.3", Some(("0123abc", "2026-11-22"))),
        help_summary(),
        session_help_heading("1.2.3"),
        banner_text("1.2.3").join("\n"),
        man_name(),
    ];
    for text in ALL_TEXTS
        .iter()
        .copied()
        .chain(derived.iter().map(String::as_str))
    {
        assert!(text.is_ascii(), "{text:?} is not ASCII");
        assert!(
            !text.contains("people and AI agents"),
            "{text:?} carries the audience suffix"
        );
    }
}

#[test]
fn lowercase_first_handles_empty_text() {
    assert_eq!(lowercase_first(""), "");
    assert_eq!(lowercase_first("Ab"), "ab");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
