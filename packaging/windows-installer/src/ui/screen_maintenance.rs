// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/screen_maintenance.rs
// Responsibility:   The Maintenance and Removed screens of the wizard: the choice between repair, update and undo, and the result of the undo.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The Maintenance and Removed screens.
//!
//! Maintenance opens when the setup finds an installation on disk and offers to repair or update
//! it, to restore the previous version that the last update kept, or to undo the setup; Removed
//! shows the entries of the setup log that the undo reversed, or the version that Restore put back.

use super::super::draw::{Canvas, Run};
use super::super::widgets;
use super::{TOP, W, X, arrow_step, log_block};
use crate::model::{Existing, LogLine, Scope, Tone};
use crate::ui::{App, Maintenance, RunMode};
use crate::{app, payload};

impl App {
    /// The Maintenance screen. Returns the y of the bottom of the content.
    pub(super) fn screen_maintenance(&mut self, c: &mut Canvas<'_>) -> f32 {
        let pal = c.pal;
        let Some(existing) = self.existing.clone() else {
            return TOP;
        };
        let for_whom = if existing.scope == Scope::Machine {
            "all users of this PC"
        } else {
            "the current user"
        };
        let mut lead_text =
            format!("This setup found an installation made for {for_whom}. Choose what to do.");
        if existing.version != app::VERSION {
            lead_text.push_str(&format!(" This setup installs {}.", app::VERSION));
        }
        let lead = [Run::sans(lead_text, 15.0, 400.0, pal.text_soft)];
        let title = format!("Danaco Nurt {} is installed", existing.version);
        let y = self.heading(c, "Maintenance", false, &title, &lead);
        let y = self.maintenance_choices(c, y, &maintenance_entries(&existing)) + 4.0;
        let note = [
            Run::sans(
                "Your own files, your configuration in ",
                13.0,
                400.0,
                pal.text_muted,
            ),
            Run::mono("%APPDATA%\\nurt", 12.0, 400.0, pal.text_body),
            Run::sans(
                " and the operation log of nurt are never touched by this setup.",
                13.0,
                400.0,
                pal.text_muted,
            ),
        ];
        y + c.text(X, y, W, &note, 19.0)
    }

    /// The choices of Maintenance; the arrow keys move between them. Returns the y below the
    /// choices.
    fn maintenance_choices(
        &mut self,
        c: &mut Canvas<'_>,
        mut y: f32,
        entries: &[(Maintenance, String, String)],
    ) -> f32 {
        for (index, (kind, title, text)) in entries.iter().enumerate() {
            let selected = self.maintenance == *kind;
            let outcome = widgets::choice(
                c,
                &format!("maintenance-{index}"),
                c.rect(X, y, W, 73.0),
                title,
                text,
                "",
                selected,
                true,
            );
            if outcome.clicked {
                self.maintenance = *kind;
            }
            if outcome.focused
                && c.live
                && let Some(next) = arrow_step(c, index, entries.len())
            {
                self.maintenance = entries[next].0;
                let id = c.ui.scope_id().with(format!("maintenance-{next}"));
                c.ui.ctx().memory_mut(|memory| memory.request_focus(id));
            }
            y += 73.0 + 10.0;
        }
        y
    }

    /// The Removed screen, or the screen of a finished Restore. Returns the y of the bottom of the
    /// content.
    pub(super) fn screen_removed(&mut self, c: &mut Canvas<'_>) -> f32 {
        if self.run.mode == RunMode::Restore {
            return self.screen_restored(c);
        }
        let pal = c.pal;
        let summary = self.summary.clone().unwrap_or_default();
        let count = summary.entries.saturating_sub(1);
        let lead = [Run::sans(
            format!("The setup log entries 1 to {count} were undone."),
            15.0,
            400.0,
            pal.text_soft,
        )];
        let mut y = self.seal_heading(c, "Done", "Danaco Nurt was removed", &lead);
        let mut lines = vec![LogLine::command("undo", "setup")];
        for undone in &summary.undone {
            if undone.text == "close the setup log" {
                continue;
            }
            lines.push(LogLine::answer(
                format!("undone {}  {}", undone.n, undone.text),
                Tone::Plain,
            ));
        }
        for warning in &summary.warnings {
            lines.push(LogLine::answer(format!("warning  {warning}"), Tone::Alert));
        }
        lines.push(LogLine::answer(
            "restored the state before the setup",
            Tone::Ok,
        ));
        y += log_block(c, y, &lines) + 14.0;
        y + c.text(
            X,
            y,
            W,
            &[Run::sans(
                "Run this setup again at any time to install nurt again.",
                13.0,
                400.0,
                pal.text_muted,
            )],
            19.0,
        )
    }

    /// The screen of a finished Restore: the version that came back and the one kept in its place.
    /// Returns the y of the bottom of the content.
    fn screen_restored(&mut self, c: &mut Canvas<'_>) -> f32 {
        let pal = c.pal;
        let summary = self.summary.clone().unwrap_or_default();
        let kept = self
            .existing
            .as_ref()
            .map(|existing| existing.previous.clone())
            .unwrap_or_default();
        let lead = [Run::sans(
            format!(
                "nurt {} is back. Open a new terminal to use it.",
                summary.version
            ),
            15.0,
            400.0,
            pal.text_soft,
        )];
        let title = format!("Danaco Nurt {} is restored", summary.version);
        let mut y = self.seal_heading(c, "Done", &title, &lead);
        let mut lines = vec![
            LogLine::command("restore", &format!("{}\\backup", summary.root)),
            LogLine::answer(
                format!("restored nurt {} in {}", summary.version, summary.root),
                Tone::Ok,
            ),
        ];
        if !kept.is_empty() {
            lines.push(LogLine::answer(
                format!("kept nurt {kept} in {}\\backup", summary.root),
                Tone::Plain,
            ));
        }
        for warning in &summary.warnings {
            lines.push(LogLine::answer(format!("warning  {warning}"), Tone::Alert));
        }
        y += log_block(c, y, &lines) + 14.0;
        y + c.text(
            X,
            y,
            W,
            &[Run::sans(
                "Run this setup again to restore the other version or to update.",
                13.0,
                400.0,
                pal.text_muted,
            )],
            19.0,
        )
    }
}

/// The choices of Maintenance: repair, or update when the versions differ (not in the uninstaller,
/// which carries no program archive); restore of the previous version when the last update kept
/// one; and undo.
fn maintenance_entries(existing: &Existing) -> Vec<(Maintenance, String, String)> {
    let differs = existing.version != app::VERSION;
    let repair_title = if differs { "Update" } else { "Repair" };
    let repair_text = if differs {
        format!(
            "Install {} over {} and check every file against checksums.txt.",
            app::VERSION,
            existing.version
        )
    } else {
        "Install the same version again and check every file against checksums.txt.".to_string()
    };
    let undo_text = format!(
        "Reverse the setup log entries 1 to {} and remove nurt from {}.",
        existing.entries.saturating_sub(1),
        if existing.scope == Scope::Machine {
            "this PC"
        } else {
            "this account"
        }
    );
    // The uninstaller carries no program archive, so it offers no repair and no update.
    let mut entries = Vec::new();
    if payload::present() {
        entries.push((Maintenance::Repair, repair_title.to_string(), repair_text));
    }
    if !existing.previous.is_empty() {
        entries.push((
            Maintenance::Restore,
            format!("Restore {}", existing.previous),
            format!(
                "Put back {} that the last update kept in backup; {} takes its place there.",
                existing.previous, existing.version
            ),
        ));
    }
    entries.push((Maintenance::Undo, "Undo this setup".to_string(), undo_text));
    entries
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
