// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/screen_welcome.rs
// Responsibility:   The Welcome screen of the wizard: what the setup does, the chips of the platform and the failed requirements.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The Welcome screen.
//!
//! A card lists what the setup does, the chips name the platform, the scope and the rights, and a
//! log lists the requirements that this PC does not meet.

use super::super::draw::{Canvas, Run};
use super::super::{shape, widgets};
use super::{W, X, requirement_text};
use crate::model::{LogLine, Scope, Tone};
use crate::ui::App;
use crate::{app, requirements};

/// Width of the text of a row of the card: the card less its borders, its margins and the marker.
const ROW_TEXT_W: f32 = W - 2.0 - 40.0 - 18.0 - 14.0;

impl App {
    /// The Welcome screen. Returns the y of the bottom of the content.
    pub(super) fn screen_welcome(&mut self, c: &mut Canvas<'_>) -> f32 {
        let pal = c.pal;
        let lead = [Run::sans(
            "Command shell and language where every change can be undone.",
            15.0,
            400.0,
            pal.text_soft,
        )];
        let mut y = self.heading(c, "Setup", false, "Install Danaco Nurt", &lead);
        let machine = self.options.scope == Scope::Machine;
        let items = self.welcome_items(c);
        y += marker_card(c, y, &items) + 18.0;
        let mut x = X;
        let chips = [
            format!("Windows {}", requirements::setup_arch()),
            if machine {
                "for all users of this PC".to_string()
            } else {
                "for the current user".to_string()
            },
            if machine {
                "administrator approval needed".to_string()
            } else {
                "no administrator rights needed".to_string()
            },
        ];
        for chip in &chips {
            x += widgets::chip(c, x, y, chip) + 8.0;
        }
        y += 28.0;
        if requirements::blocked(&self.requirements) {
            y = self.failed_requirements(c, y + 18.0);
        }
        y
    }

    /// The three rows of the Welcome card: the program and where it is copied, PATH, and the log
    /// of the changes.
    fn welcome_items(&self, c: &Canvas<'_>) -> [Vec<Run>; 3] {
        let pal = c.pal;
        let machine = self.options.scope == Scope::Machine;
        let copied = match (self.options.docs, machine) {
            (true, true) => " and its documentation are copied to this PC.",
            (true, false) => " and its documentation are copied to your account.",
            (false, true) => " is copied to this PC.",
            (false, false) => " is copied to your account.",
        };
        [
            vec![
                Run::sans(
                    format!("nurt.exe {}", app::VERSION),
                    15.0,
                    600.0,
                    pal.text_strong,
                ),
                Run::sans(copied, 15.0, 400.0, pal.text_body),
            ],
            vec![
                Run::sans("nurt", 15.0, 600.0, pal.text_strong),
                Run::sans(
                    " is added to your PATH, so any terminal can start it.",
                    15.0,
                    400.0,
                    pal.text_body,
                ),
            ],
            vec![
                Run::sans("Every change is logged.", 15.0, 600.0, pal.text_strong),
                Run::sans(
                    " You can undo this setup at any time.",
                    15.0,
                    400.0,
                    pal.text_body,
                ),
            ],
        ]
    }

    /// The log of the requirements that this PC does not meet and the line that the setup cannot
    /// continue. Returns the y of the bottom of the line.
    fn failed_requirements(&self, c: &mut Canvas<'_>, mut y: f32) -> f32 {
        let mut lines = vec![LogLine::command("check", "requirements")];
        for row in self.requirements.iter().filter(|row| !row.ok) {
            lines.push(LogLine::answer(
                requirement_text(row.id, &row.found, &row.required),
                Tone::Alert,
            ));
        }
        let height = 24.0 + 19.0 * lines.len() as f32 + 2.0;
        widgets::log_view(c, c.rect(X, y, W, height), &lines, false);
        y += height;
        c.text(
            X,
            y + 14.0,
            W,
            &[Run::sans(
                "Setup cannot continue on this PC. Nothing was changed.",
                13.0,
                400.0,
                c.pal.alert,
            )],
            19.0,
        );
        y + 14.0 + 19.0
    }
}

/// A card of rows, each with the chevron marker at the left and a line between the rows. Returns
/// the height of the card.
fn marker_card(c: &mut Canvas<'_>, y: f32, items: &[Vec<Run>]) -> f32 {
    let pal = c.pal;
    let heights: Vec<f32> = items
        .iter()
        .map(|runs| c.measure(runs, ROW_TEXT_W, 22.0).y.max(22.0))
        .collect();
    let list_height: f32 = heights.iter().map(|h| h + 16.0).sum::<f32>() + 2.0;
    let card_height = 2.0 + 36.0 + list_height;
    widgets::card(c, c.rect(X, y, W, card_height));
    let mut row = y + 1.0 + 18.0;
    for (index, runs) in items.iter().enumerate() {
        if index > 0 {
            c.painter
                .rect_filled(c.rect(X + 21.0, row, W - 42.0, 1.0), 0.0, c.col(pal.line));
            row += 1.0;
        }
        shape::chevron_marker(&c.painter, c.point(X + 21.0, row + 8.0), c.col(pal.gold));
        c.text(X + 21.0 + 18.0 + 14.0, row + 8.0, ROW_TEXT_W, runs, 22.0);
        row += heights[index] + 16.0;
    }
    card_height
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
