// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::product
// Responsibility:   Product texts of Danaco Nurt.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Product texts of Danaco Nurt.
//!
//! Every place that names or describes the product derives its text from
//! this module: the description of the package that builds the `nurt`
//! executable, `nurt -V` and `nurt --version`, the first line of
//! `nurt --help`, the first line of the `help` command, the banner of an
//! interactive session and the `NAME` section of the manual page. The texts
//! contain only ASCII characters; the version is passed in by the caller from
//! the package metadata. The drawing of the mark in half blocks is the one
//! part of the banner that is not ASCII; the banner has a second drawing in
//! 7-bit ASCII for terminals without UTF-8.

/// Name of the product.
pub const PRODUCT_NAME: &str = "Danaco Nurt";

/// Name of the executable.
pub const PROGRAM_NAME: &str = "nurt";

/// Canonical description of the product, one sentence without a final period.
///
/// The `description` of the package that builds the `nurt` executable is
/// exactly this sentence, and the first paragraph of `README.md` contains it.
pub const TAGLINE: &str = "Command shell and language where every change can be undone";

/// Copyright line printed by `nurt --version` and by the session banner.
pub const COPYRIGHT_NOTICE: &str =
    "Copyright (c) 2026 Danaco Holding Group Sp. z o.o. All rights reserved.";

/// License line printed by `nurt --version`.
pub const LICENSE_NOTICE: &str = "License: Apache-2.0";

/// Last line of the session banner.
pub const BANNER_HINT: &str = "Type 'help' to get started.";

/// Mark of the product drawn with half blocks, the main drawing of the session
/// banner: 26 columns and 15 rows, that is 26 x 30 pixels. Rows have no trailing
/// space.
pub const BANNER_BLOCKS: [&str; 15] = [
    "           ▄██",
    "        ▄▄████",
    "      ▄██████▀",
    "   ▄██████▀",
    " ▄█████▀▀   ▄▄▄",
    "██████▄     ████▄",
    " ▀██████▄   ▀██████▄",
    "   ▀▀██████▄  ▀██████▄▄",
    "      ▀██████▄   ▀██████▄",
    "         ▀████     ▀██████",
    "           ▀▀▀   ▄▄█████▀",
    "               ▄██████▀",
    "            ▄██████▀",
    "            ████▀▀",
    "            ██▀",
];

/// Role of every cell of [`BANNER_BLOCKS`]: `s` silver, `g` gold, a space for an
/// empty cell. Each row is as long as its row of the drawing.
pub const BANNER_BLOCKS_ROLES: [&str; 15] = [
    "           sss",
    "        ssssss",
    "      ssssssss",
    "   ssssssss",
    " ssssssss   ggg",
    "sssssss     ggggg",
    " ssssssss   gggggggg",
    "   sssssssss  ggggggggg",
    "      ssssssss   gggggggg",
    "         sssss     ggggggg",
    "           sss   gggggggg",
    "               gggggggg",
    "            gggggggg",
    "            gggggg",
    "            ggg",
];

/// Mark of the product drawn with 7-bit ASCII, the drawing of the session banner
/// for a terminal without UTF-8: 24 columns and 14 rows. Rows have no trailing
/// space.
pub const BANNER_ASCII: [&str; 14] = [
    "          +#+",
    "       :+###+",
    "    :+######:",
    "  +######+",
    "+#####+:   +#+:",
    "######+    +####+",
    " :+######: :+#####+:",
    "    :+#####+: :######+:",
    "       +####+    +######",
    "         :+#+   :+#####+",
    "              +######+",
    "           :######+:",
    "           +###+:",
    "           +#+",
];

/// Role of every cell of [`BANNER_ASCII`], with the same meaning as the roles of
/// [`BANNER_BLOCKS`].
pub const BANNER_ASCII_ROLES: [&str; 14] = [
    "          sss",
    "       ssssss",
    "    sssssssss",
    "  ssssssss",
    "ssssssss   gggg",
    "sssssss    gggggg",
    " sssssssss ggggggggg",
    "    sssssssss ggggggggg",
    "       ssssss    ggggggg",
    "         ssss   gggggggg",
    "              gggggggg",
    "           ggggggggg",
    "           gggggg",
    "           ggg",
];

/// Number of columns of [`BANNER_BLOCKS`].
pub const BANNER_BLOCKS_WIDTH: usize = 26;

/// Number of columns of [`BANNER_ASCII`].
pub const BANNER_ASCII_WIDTH: usize = 24;

/// Number of empty columns between the drawing and the text of the banner.
pub const BANNER_GAP: usize = 3;

/// Rows of the drawing, counted from zero, on which the lines of the banner
/// text stand when the text is beside the drawing.
pub const BANNER_TEXT_ROWS: [usize; 5] = [3, 5, 7, 9, 11];

/// Role of a cell of the banner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BannerRole {
    /// Text without colour.
    Plain,
    /// The left chevron of the mark, the step back.
    Silver,
    /// The right chevron of the mark, the step forward.
    Gold,
    /// The name of the product, set bold where styling is enabled.
    Name,
}

/// Drawing of the mark in the banner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BannerDrawing {
    /// Half blocks, for a UTF-8 terminal.
    HalfBlocks,
    /// 7-bit ASCII, for any other terminal.
    Ascii,
}

/// One line of the banner: its characters, each with its role.
pub type BannerLine = Vec<(char, BannerRole)>;

impl BannerDrawing {
    /// The rows of the drawing and the roles of their cells.
    fn rows(self) -> (&'static [&'static str], &'static [&'static str]) {
        match self {
            Self::HalfBlocks => (&BANNER_BLOCKS, &BANNER_BLOCKS_ROLES),
            Self::Ascii => (&BANNER_ASCII, &BANNER_ASCII_ROLES),
        }
    }

    /// The number of columns of the drawing.
    #[must_use]
    pub const fn width(self) -> usize {
        match self {
            Self::HalfBlocks => BANNER_BLOCKS_WIDTH,
            Self::Ascii => BANNER_ASCII_WIDTH,
        }
    }
}

/// Returns the output of `nurt -V`, the program name and the version.
///
/// # Examples
///
/// ```
/// assert_eq!(nurt_contracts::product::version_line("0.1.0"), "nurt 0.1.0");
/// ```
/// The example shows the use of `version_line`.
#[must_use]
pub fn version_line(version: &str) -> String {
    format!("{PROGRAM_NAME} {version}")
}

/// Returns the output of `nurt --version` as three lines without a final
/// line break.
///
/// The argument `build` holds the commit and the date of the build. A build
/// without repository data, for example from a source package, passes
/// `None`, and the first line then has no parenthesized part.
///
/// # Examples
///
/// ```
/// let text = nurt_contracts::product::long_version("0.1.0", Some(("1a2b3c4", "2026-11-22")));
/// assert!(text.starts_with("nurt 0.1.0 (1a2b3c4 2026-11-22)\n"));
/// ```
/// The example shows the use of `long_version`.
#[must_use]
pub fn long_version(version: &str, build: Option<(&str, &str)>) -> String {
    let first = match build {
        Some((commit, date)) => format!("{} ({commit} {date})", version_line(version)),
        None => version_line(version),
    };
    format!("{first}\n{COPYRIGHT_NOTICE}\n{LICENSE_NOTICE}")
}

/// Returns the first line of `nurt --help`, which is the canonical sentence
/// with a final period.
#[must_use]
pub fn help_summary() -> String {
    format!("{TAGLINE}.")
}

/// Returns the first line of the `help` command of a session, which joins
/// the product name, the version and the canonical sentence.
///
/// # Examples
///
/// ```
/// let line = nurt_contracts::product::session_help_heading("0.1.0");
/// assert!(line.starts_with("Danaco Nurt 0.1.0 - command shell"));
/// ```
/// The example shows the use of `session_help_heading`.
#[must_use]
pub fn session_help_heading(version: &str) -> String {
    format!("{PRODUCT_NAME} {version} - {}", lowercase_first(TAGLINE))
}

/// Returns the lines of the banner text: the name of the product, the
/// canonical sentence, the version line, the hint and the copyright line.
#[must_use]
pub fn banner_text(version: &str) -> [String; 5] {
    [
        PRODUCT_NAME.to_owned(),
        TAGLINE.to_owned(),
        version_line(version),
        BANNER_HINT.to_owned(),
        COPYRIGHT_NOTICE.to_owned(),
    ]
}

/// Returns the lines of the banner of an interactive session for a drawing
/// and a terminal width in columns; `None` means that the width is not
/// limited.
///
/// Wide enough for the drawing, the gap and the longest text line, the text
/// stands beside the drawing on the rows of [`BANNER_TEXT_ROWS`]. A narrower
/// terminal gets the text below the drawing after one empty line, and a
/// terminal narrower than the drawing gets the text alone. Lines have no
/// trailing space.
#[must_use]
pub fn banner_lines(
    version: &str,
    drawing: BannerDrawing,
    width: Option<usize>,
) -> Vec<BannerLine> {
    let text = banner_text(version);
    let text_width = text
        .iter()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0);
    let drawing_width = drawing.width();
    let text_line = |line: &str, index: usize| -> BannerLine {
        let role = if index == 0 {
            BannerRole::Name
        } else {
            BannerRole::Plain
        };
        line.chars().map(|glyph| (glyph, role)).collect()
    };
    let beside = width.is_none_or(|columns| columns >= drawing_width + BANNER_GAP + text_width);
    if beside {
        let (glyphs, roles) = drawing.rows();
        return glyphs
            .iter()
            .zip(roles)
            .enumerate()
            .map(|(row, (glyphs, roles))| {
                let mut line: BannerLine = glyphs
                    .chars()
                    .zip(roles.chars())
                    .map(|(glyph, role)| (glyph, role_of(role)))
                    .collect();
                if let Some(index) = BANNER_TEXT_ROWS.iter().position(|at| *at == row) {
                    while line.len() < drawing_width + BANNER_GAP {
                        line.push((' ', BannerRole::Plain));
                    }
                    if let Some(entry) = text.get(index) {
                        line.extend(text_line(entry, index));
                    }
                }
                line
            })
            .collect();
    }
    let mut lines: Vec<BannerLine> = Vec::new();
    if width.is_some_and(|columns| columns >= drawing_width) {
        let (glyphs, roles) = drawing.rows();
        lines.extend(glyphs.iter().zip(roles).map(|(glyphs, roles)| {
            glyphs
                .chars()
                .zip(roles.chars())
                .map(|(glyph, role)| (glyph, role_of(role)))
                .collect()
        }));
        lines.push(Vec::new());
    }
    lines.extend(
        text.iter()
            .enumerate()
            .map(|(index, line)| text_line(line, index)),
    );
    lines
}

/// The role that a letter of a role row stands for.
fn role_of(letter: char) -> BannerRole {
    match letter {
        's' => BannerRole::Silver,
        'g' => BannerRole::Gold,
        _ => BannerRole::Plain,
    }
}

/// Returns the banner of an interactive session without a final line break
/// and without colour: the mark in half blocks with the text beside it.
///
/// The banner is written only to an interactive terminal; scripts, pipes and
/// `serve --stdio` receive nothing.
#[must_use]
pub fn banner(version: &str) -> String {
    banner_lines(version, BannerDrawing::HalfBlocks, None)
        .iter()
        .map(|line| line.iter().map(|(glyph, _)| *glyph).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Returns the line of the `NAME` section of the manual page, which joins
/// the program name and the canonical sentence.
#[must_use]
pub fn man_name() -> String {
    format!("{PROGRAM_NAME} - {}", lowercase_first(TAGLINE))
}

/// Returns the text with its first character in lower case; the product texts
/// are ASCII, so one character is one byte.
fn lowercase_first(text: &str) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) => first.to_ascii_lowercase().to_string() + characters.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
#[path = "tests/product.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
