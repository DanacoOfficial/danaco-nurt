// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/splash_terminal.rs
// Responsibility:   Terminal of the splash: the frame, the typed rows `nurt> setup {version}` and `nurt> undo`, and the cursor.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Terminal of the splash.

use eframe::egui::Color32;

use crate::ui::draw::{Canvas, Run};
use crate::ui::motion::{norm, out_cubic};
use crate::ui::theme::Palette;

/// The lines that the terminal types: the start, the number of characters per second and the segments.
struct Typed {
    start: f32,
    per_second: f32,
    segments: Vec<(&'static str, String)>,
}

/// The rows that the terminal of the splash types, with their start and their speed.
fn rows(version: &str) -> Vec<Typed> {
    vec![
        Typed {
            start: 2.4,
            per_second: 38.0,
            segments: vec![
                ("gold", "nurt".into()),
                ("silver", "> ".into()),
                ("command", "setup".into()),
                ("body", format!(" {version}")),
            ],
        },
        Typed {
            start: 3.05,
            per_second: 70.0,
            segments: vec![("soft", "  every change of this setup is logged".into())],
        },
        Typed {
            start: 3.9,
            per_second: 28.0,
            segments: vec![
                ("gold", "nurt".into()),
                ("silver", "> ".into()),
                ("command", "undo".into()),
            ],
        },
        Typed {
            start: 4.4,
            per_second: 90.0,
            segments: vec![
                ("silver", "  ready".into()),
                ("soft", "  -  nothing has been changed yet".into()),
            ],
        },
    ]
}

/// Number of the characters of a typed row.
fn total_chars(row: &Typed) -> usize {
    row.segments
        .iter()
        .map(|(_, text)| text.chars().count())
        .sum()
}

/// The terminal under the mark: the frame and the typed text.
pub(super) fn draw_terminal(c: &mut Canvas<'_>, t: f32, version: &str) {
    let term_in = out_cubic(norm(t, 2.0, 2.45));
    let term_out = norm(t, 4.75, 5.15);
    let opacity = term_in * (1.0 - term_out);
    if opacity <= 0.0 {
        return;
    }
    let shift = 14.0 * (1.0 - term_in) + 10.0 * term_out;
    let pal = c.pal;
    let saved = c.dy;
    c.dy += shift;
    let saved_alpha = c.alpha;
    c.alpha *= opacity;
    draw_terminal_frame(c);
    let baselines = [410.0, 438.0, 474.0, 502.0];
    let (active, active_count, typing) = type_rows(c, t, version, &baselines);
    let blink = ((t * 2.2).floor() as i64) % 2 == 0;
    if t > 2.45 && t < 4.85 && (typing || blink) {
        c.painter.rect_filled(
            c.rect(
                214.0 + 9.0 * active_count as f32,
                baselines[active] - 14.0,
                9.0,
                19.0,
            ),
            0.0,
            c.col(pal.gold),
        );
    }
    c.alpha = saved_alpha;
    c.dy = saved;
}

/// The frame of the terminal of the splash.
fn draw_terminal_frame(c: &mut Canvas<'_>) {
    c.painter.rect_filled(
        c.rect(190.0, 372.0, 580.0, 164.0),
        0.0,
        c.col(Color32::from_rgb(0x1F, 0x22, 0x26)),
    );
    c.painter.rect_filled(
        c.rect(191.0, 373.0, 578.0, 162.0),
        0.0,
        c.col(Color32::from_rgb(0x0E, 0x10, 0x13)),
    );
}

/// Types the rows of the terminal up to the time `t`; returns the row of the cursor, the number
/// of its typed characters and whether that row is still being typed.
fn type_rows(
    c: &mut Canvas<'_>,
    t: f32,
    version: &str,
    baselines: &[f32; 4],
) -> (usize, usize, bool) {
    let pal = c.pal;
    let rows = rows(version);
    let (mut active, mut active_count, mut typing) = (0usize, 0usize, false);
    for (index, row) in rows.iter().enumerate() {
        let typed = if t < row.start {
            0
        } else {
            (((t - row.start) * row.per_second).floor() as usize).min(total_chars(row))
        };
        let runs = typed_runs(row, typed, &pal);
        if !runs.is_empty() {
            c.text(214.0, baselines[index] - 15.0, f32::INFINITY, &runs, 19.0);
        }
        if typed > 0 {
            active = index;
            active_count = typed;
            typing = typed < total_chars(row);
        }
    }
    (active, active_count, typing)
}

/// The coloured runs of the first `typed` characters of a row.
fn typed_runs(row: &Typed, typed: usize, pal: &Palette) -> Vec<Run> {
    let mut left = typed;
    let mut runs: Vec<Run> = Vec::new();
    for (kind, text) in &row.segments {
        let take = text.chars().count().min(left);
        left -= take;
        if take == 0 {
            continue;
        }
        let slice: String = text.chars().take(take).collect();
        let (color, weight) = match *kind {
            "gold" => (pal.gold, 400.0),
            "silver" => (pal.silver, 400.0),
            "command" => (pal.gold, 700.0),
            "body" => (pal.text_body, 400.0),
            _ => (pal.text_soft, 400.0),
        };
        runs.push(Run::mono(slice, 15.0, weight, color));
    }
    runs
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
