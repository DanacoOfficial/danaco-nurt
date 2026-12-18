// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/screen_review.rs
// Responsibility:   The Review and Install screens of the wizard: the plan of the setup log and the progress of the run.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The Review and Install screens.
//!
//! Review shows the scope, the folder and the package, and the entries of the setup log that the
//! installation is going to write; Install shows the chevrons of the progress, the stage and the
//! log of the run.

use eframe::egui::Align2;

use super::super::draw::{Canvas, Run};
use super::super::widgets;
use super::{W, X, flow_label};
use crate::model::Scope;
use crate::ui::{App, RunMode};
use crate::{app, engine};

/// Width of the labels of the card of Review, with the gap before the values.
const LABEL_W: f32 = 150.0;

impl App {
    /// The Review screen. Returns the y of the bottom of the content.
    pub(super) fn screen_review(&mut self, c: &mut Canvas<'_>) -> f32 {
        let pal = c.pal;
        let lead = [Run::sans(
            "These changes will be made and written to the setup log.",
            15.0,
            400.0,
            pal.text_soft,
        )];
        let eyebrow = flow_label(self);
        let mut y = self.heading(c, &eyebrow, false, "Ready to install", &lead);
        let rows = self.review_rows();
        y += label_card(c, y, &rows) + 14.0;
        c.text(
            X,
            y,
            W,
            &[Run::sans("Setup log", 13.0, 400.0, pal.text_muted)],
            19.0,
        );
        self.plan_entries(c, y + 19.0 + 8.0)
    }

    /// The rows of the card of Review: the scope, the folder and the package.
    fn review_rows(&self) -> [(&'static str, String); 3] {
        let bin = crate::location::resolve(&self.options, &self.startup.user);
        [
            (
                "For",
                if self.options.scope == Scope::Machine {
                    "all users of this PC (administrator)".to_string()
                } else {
                    "the current user".to_string()
                },
            ),
            ("Folder", bin.display().to_string()),
            (
                "Package",
                format!(
                    "nurt-{}-{}.zip, checked against checksums.txt",
                    app::VERSION,
                    app::TARGET
                ),
            ),
        ]
    }

    /// The numbered entries of the setup log that the installation is going to write. Returns the
    /// y below the last entry.
    fn plan_entries(&self, c: &mut Canvas<'_>, mut y: f32) -> f32 {
        let pal = c.pal;
        for (index, entry) in engine::plan(&self.options, &self.startup.user)
            .iter()
            .enumerate()
        {
            c.text_at(
                Align2::RIGHT_TOP,
                X + 18.0,
                y,
                &[Run::mono((index + 1).to_string(), 12.0, 400.0, pal.gold)],
                20.0,
            );
            y += c.text(
                X + 30.0,
                y,
                W - 30.0,
                &[Run::mono(entry.clone(), 12.0, 400.0, pal.text_soft)],
                20.0,
            );
        }
        y
    }

    /// The Install screen, also for the undo and the restore. Returns the y of the bottom of the content.
    pub(super) fn screen_install(&mut self, c: &mut Canvas<'_>) -> f32 {
        let pal = c.pal;
        let undo = self.run.mode == RunMode::Undo;
        let restore = self.run.mode == RunMode::Restore;
        let (eyebrow, title) = if undo {
            ("Undo this setup".to_string(), "Removing")
        } else if restore {
            ("Restore the previous version".to_string(), "Restoring")
        } else {
            (flow_label(self), "Installing")
        };
        let lead_text = if self.run.rollback {
            "The changes made so far are being undone."
        } else if undo {
            "Please wait. The setup log is being reversed."
        } else if restore {
            "Please wait. The two versions change places."
        } else {
            "Please wait. You can cancel; the changes made so far will be undone."
        };
        let lead = [Run::sans(lead_text, 15.0, 400.0, pal.text_soft)];
        let y = self.heading(c, &eyebrow, false, title, &lead);
        let chevrons_y = y + 8.0;
        let progress = if undo {
            "Progress of the undo"
        } else if restore {
            "Progress of the restore"
        } else {
            "Progress of the installation"
        };
        widgets::progress_chevrons(c, X, chevrons_y, self.run.shown, progress);
        let line_y = chevrons_y + 22.0 + 8.0;
        let stage = if self.run.end.as_ref().is_some_and(|end| end.ok) {
            "Done".to_string()
        } else if self.run.stage.is_empty() {
            "Starting".to_string()
        } else {
            self.run.stage.clone()
        };
        c.text(
            X,
            line_y,
            W,
            &[Run::sans(stage, 13.0, 400.0, pal.text_soft)],
            22.0,
        );
        let percent = format!("{} %", (self.run.shown * 100.0).round());
        c.text_at(
            Align2::RIGHT_TOP,
            X + W,
            line_y,
            &[Run::mono(percent, 13.0, 600.0, pal.text_strong)],
            22.0,
        );
        let log_y = line_y + 22.0 + 14.0;
        let rect = c.rect(X, log_y, W, 168.0);
        widgets::log_view(c, rect, &self.run.log, true);
        log_y + 168.0
    }
}

/// A card of rows of a label and a value, with a line between the rows. Returns the height of the
/// card.
fn label_card(c: &mut Canvas<'_>, y: f32, rows: &[(&str, String)]) -> f32 {
    let pal = c.pal;
    let heights: Vec<f32> = rows
        .iter()
        .map(|(_, value)| {
            c.measure(
                &[Run::mono(value.clone(), 13.0, 400.0, pal.text_strong)],
                W - 42.0 - LABEL_W,
                20.0,
            )
            .y
            .max(20.0)
                + 14.0
        })
        .collect();
    let card_height = 2.0 + 20.0 + heights.iter().sum::<f32>() + 2.0;
    widgets::card(c, c.rect(X, y, W, card_height));
    let mut row_y = y + 1.0 + 10.0;
    for (index, (label, value)) in rows.iter().enumerate() {
        if index > 0 {
            c.painter
                .rect_filled(c.rect(X + 21.0, row_y, W - 42.0, 1.0), 0.0, c.col(pal.line));
            row_y += 1.0;
        }
        c.text(
            X + 21.0,
            row_y + 7.0,
            140.0,
            &[Run::sans(*label, 14.0, 400.0, pal.text_muted)],
            20.0,
        );
        c.text(
            X + 21.0 + LABEL_W,
            row_y + 7.0,
            W - 42.0 - LABEL_W,
            &[Run::mono(value.clone(), 13.0, 400.0, pal.text_strong)],
            20.0,
        );
        row_y += heights[index];
    }
    card_height
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
