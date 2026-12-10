// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/screen_finish.rs
// Responsibility:   The Finish and Error screens of the wizard: the result of the installation and the report of a stopped setup.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The Finish and Error screens.
//!
//! Finish shows the log of the installation and the two checks of what happens when the window
//! closes; Error shows what stopped the setup, what was undone and where to report it.

use super::super::draw::{Canvas, Run};
use super::super::widgets;
use super::{TOP, W, X, error_texts, flow_label, log_block};
use crate::app;
use crate::model::{FinishEvent, LogLine, Summary, Tone};
use crate::ui::App;

impl App {
    /// The Finish screen. Returns the y of the bottom of the content.
    pub(super) fn screen_finish(&mut self, c: &mut Canvas<'_>) -> f32 {
        let eyebrow = flow_label(self);
        let lead = [Run::sans(
            format!(
                "nurt {} is ready. Open a new terminal to use it.",
                app::VERSION
            ),
            15.0,
            400.0,
            c.pal.text_soft,
        )];
        let mut y = self.seal_heading(c, &eyebrow, "Danaco Nurt is installed", &lead);
        let summary = self.summary.clone().unwrap_or_default();
        y += log_block(c, y, &finish_lines(&summary)) + 14.0;
        self.finish_card(c, y, &summary)
    }

    /// The card of the two checks of Finish: start nurt in a terminal and show the documentation,
    /// which is off when the documentation is not installed. Returns the y of the bottom of the
    /// card.
    fn finish_card(&mut self, c: &mut Canvas<'_>, y: f32, summary: &Summary) -> f32 {
        let card_height = 2.0 + 12.0 + 2.0 * 42.0 + 1.0;
        widgets::card(c, c.rect(X, y, W, card_height));
        let docs = std::path::Path::new(&summary.root)
            .join("doc")
            .join("index.html")
            .is_file();
        let (_, first) = widgets::check(
            c,
            "finish-start",
            X + 21.0,
            y + 1.0 + 6.0,
            W - 42.0,
            "Open a terminal and start nurt",
            false,
            "",
            self.finish_checks[0],
            true,
        );
        if first {
            self.finish_checks[0] = !self.finish_checks[0];
        }
        c.painter.rect_filled(
            c.rect(X + 21.0, y + 1.0 + 6.0 + 42.0, W - 42.0, 1.0),
            0.0,
            c.col(c.pal.line),
        );
        let (_, second) = widgets::check(
            c,
            "finish-docs",
            X + 21.0,
            y + 1.0 + 6.0 + 43.0,
            W - 42.0,
            if docs {
                "Show the documentation"
            } else {
                "Documentation not installed"
            },
            false,
            "",
            self.finish_checks[1] && docs,
            docs,
        );
        if second {
            self.finish_checks[1] = !self.finish_checks[1];
        }
        y + card_height
    }

    /// The Error screen. Returns the y of the bottom of the content.
    pub(super) fn screen_error(&mut self, c: &mut Canvas<'_>) -> f32 {
        let pal = c.pal;
        let failure = self.failure.clone();
        let Some(failure) = failure else { return TOP };
        let (title, safe) = error_texts(&failure.code);
        let nothing = failure.undone == 0;
        // A failed read of the setup log (stage `read`) stops the undo before it changes anything.
        let incomplete = !failure.rolled_back && failure.stage != "read";
        let lead = [
            Run::sans(safe, 15.0, 400.0, pal.text_soft),
            Run::sans(
                if incomplete {
                    " Some changes could not be undone."
                } else if nothing {
                    " Nothing on this PC was changed."
                } else {
                    " The changes made so far were undone."
                },
                15.0,
                600.0,
                pal.text_strong,
            ),
        ];
        let mut y = self.heading(c, "Setup stopped", true, title, &lead);
        y += log_block(c, y, &error_lines(&failure, incomplete, nothing)) + 14.0;
        let note = "Try again. If it fails again, report it at support@danaco-group.pl and include the log.";
        y += c.text(
            X,
            y,
            W,
            &[Run::sans(note, 13.0, 400.0, pal.text_muted)],
            19.0,
        );
        if self.copied.is_some() {
            y += 8.0;
            y += c.text(
                X,
                y,
                W,
                &[Run::sans(
                    "The log was copied to the clipboard.",
                    13.0,
                    400.0,
                    pal.text_soft,
                )],
                19.0,
            );
        }
        y
    }
}

/// The log of Finish: the installed program, the change of PATH and the warnings of the run.
fn finish_lines(summary: &Summary) -> Vec<LogLine> {
    let mut lines = vec![
        LogLine::command("install", &format!("{}\\nurt.exe", summary.bin)),
        LogLine::answer(
            format!(
                "installed nurt {}  -  {} setup log entries",
                summary.version, summary.entries
            ),
            Tone::Ok,
        ),
    ];
    if summary.path_changed {
        lines.push(LogLine::answer(
            format!(
                "added {} to the {} PATH; open a new terminal to use nurt",
                summary.bin, summary.scope
            ),
            Tone::Plain,
        ));
    }
    for warning in &summary.warnings {
        lines.push(LogLine::answer(format!("warning  {warning}"), Tone::Plain));
    }
    lines
}

/// The log of Error: the stage that stopped, the code and the detail of the failure, and what was
/// undone.
fn error_lines(failure: &FinishEvent, incomplete: bool, nothing: bool) -> Vec<LogLine> {
    vec![
        LogLine::command(&failure.stage, ""),
        LogLine::answer(
            if failure.detail.is_empty() {
                failure.code.clone()
            } else {
                format!("{}  {}", failure.code, failure.detail)
            },
            Tone::Alert,
        ),
        LogLine::answer(
            if incomplete {
                "the rollback was incomplete; see the log file of the setup".to_string()
            } else if !failure.rolled_back {
                "the setup log could not be read; nothing was removed".to_string()
            } else if nothing {
                "the setup log is empty".to_string()
            } else {
                format!("entries 1 to {} were undone", failure.undone)
            },
            Tone::Plain,
        ),
    ]
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
