// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/screens.rs
// Responsibility:   Screens of the wizard: Welcome, Licence, Location, Options, Review, Install, Finish, Error, Maintenance and Removed.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Screens of the wizard (section 8 of `design/installer/installer.md`).
//!
//! Every screen is drawn at the coordinates of the design: the content starts at x = 296 (the rail
//! of 248 and the margin of 48) and is 616 points wide; the heading takes the eyebrow, the title and
//! the lead in the sizes of section 5. The texts are English, as the rest of the product.

#[path = "screen_config.rs"]
mod config;
#[path = "screen_finish.rs"]
mod finish;
#[path = "screen_licence.rs"]
mod licence;
#[path = "screen_location.rs"]
mod location;
#[path = "screen_maintenance.rs"]
mod maintenance;
#[path = "screen_options.rs"]
mod options;
#[path = "screen_review.rs"]
mod review;
#[path = "screen_welcome.rs"]
mod welcome;

use eframe::egui::{self, Align2, Key, Rect, Sense, pos2, vec2};

use super::draw::{Canvas, Run};
use super::shape::bordered_cut;
use super::widgets;
use super::{App, RunMode, Screen};
use crate::model::{LogLine, StageState};

/// Left edge of the content.
const X: f32 = 296.0;
/// Width of the content.
const W: f32 = 616.0;
/// Top of the body area.
const TOP: f32 = 44.0;

/// Name of a stage for the line above the log.
pub(crate) fn stage_label(mode: RunMode, stage: &str, state: StageState) -> String {
    if state == StageState::Rollback {
        return "Undoing the changes".to_string();
    }
    match (mode, stage) {
        (RunMode::Install, "verify") => "Verifying SHA-256",
        (RunMode::Install, "extract") => "Extracting",
        (RunMode::Install, "copy") => "Copying files",
        (RunMode::Install, "path") => "Updating PATH",
        (RunMode::Install, "shortcuts") => "Creating shortcuts and profiles",
        (RunMode::Install, "setup-log") => "Writing the setup log",
        (RunMode::Undo, "read") => "Reading the setup log",
        (RunMode::Undo, "remove") => "Removing files",
        (RunMode::Undo, "restore") => "Restoring PATH",
        (RunMode::Undo, "close") => "Closing the setup log",
        (RunMode::Restore, "read") => "Reading the previous version",
        (RunMode::Restore, "swap") => "Swapping the versions",
        (RunMode::Restore, "register") => "Updating Installed apps",
        _ => "Starting",
    }
    .to_string()
}

/// A line of the log as plain text.
pub(crate) fn log_text(line: &LogLine) -> String {
    match line {
        LogLine::Command { name, arg } => {
            if arg.is_empty() {
                format!("nurt> {name}")
            } else {
                format!("nurt> {name} \"{arg}\"")
            }
        }
        LogLine::Answer { text, .. } => format!("  {text}"),
    }
}

/// Size in megabytes as the design writes it: `12 MB`.
fn megabytes(bytes: u64) -> String {
    format!("{} MB", ((bytes as f64) / 1_000_000.0).ceil().max(1.0))
}

/// The eyebrow of a screen of the installation: the number of the step in the flow.
fn flow_label(app: &App) -> String {
    format!("Step {} of {}", app.index + 1, app.steps().len())
}

impl App {
    /// Draws one screen; `current` is false for a screen that is leaving.
    pub(crate) fn draw_screen(&mut self, c: &mut Canvas<'_>, screen: Screen, current: bool) {
        let bottom = match screen {
            Screen::Welcome => self.screen_welcome(c),
            Screen::Licence => self.screen_licence(c),
            Screen::Location => self.screen_location(c),
            Screen::Options => self.screen_options(c),
            Screen::Review => self.screen_review(c),
            Screen::Install => self.screen_install(c),
            Screen::Finish => self.screen_finish(c),
            Screen::Error => self.screen_error(c),
            Screen::Maintenance => self.screen_maintenance(c),
            Screen::Removed => self.screen_removed(c),
        };
        if current {
            c.dy += self.scroll;
            self.draw_scrollbar(c, bottom);
            c.dy -= self.scroll;
        }
    }

    /// The eyebrow, the title and the lead. Returns the y where the content begins.
    fn heading(
        &self,
        c: &mut Canvas<'_>,
        eyebrow: &str,
        alert: bool,
        title: &str,
        lead: &[Run],
    ) -> f32 {
        let pal = c.pal;
        let color = if alert { pal.alert } else { pal.gold };
        c.text(
            X,
            TOP + 6.0,
            W,
            &[Run::sans(eyebrow.to_uppercase(), 12.0, 500.0, color).tracking(100.0)],
            16.0,
        );
        let title_y = TOP + 6.0 + 16.0 + 10.0;
        c.text(
            X,
            title_y,
            W,
            &[Run::sans(title, 30.0, 600.0, pal.text_strong).tracking(-12.0)],
            36.0,
        );
        let lead_y = title_y + 36.0 + 8.0;
        let lead_height = if lead.is_empty() {
            0.0
        } else {
            c.text(X, lead_y, 540.0, lead, 22.0)
        };
        lead_y + lead_height + 24.0
    }

    /// The heading with the mark at the left of the title (Finish and Removed). Returns the y where the content begins.
    fn seal_heading(&self, c: &mut Canvas<'_>, eyebrow: &str, title: &str, lead: &[Run]) -> f32 {
        let pal = c.pal;
        c.text(
            X,
            TOP + 6.0,
            W,
            &[Run::sans(eyebrow.to_uppercase(), 12.0, 500.0, pal.gold).tracking(100.0)],
            16.0,
        );
        let block_y = TOP + 6.0 + 16.0 + 10.0;
        if let Some(art) = &self.art {
            let rect = Rect::from_min_size(c.point(X, block_y + 3.0), vec2(56.0, 56.0));
            c.painter.image(
                art.seal.texture.id(),
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                c.col(eframe::egui::Color32::WHITE),
            );
        }
        c.text(
            X + 56.0 + 16.0,
            block_y,
            W - 72.0,
            &[Run::sans(title, 30.0, 600.0, pal.text_strong).tracking(-12.0)],
            36.0,
        );
        c.text(X + 56.0 + 16.0, block_y + 36.0 + 4.0, W - 72.0, lead, 22.0);
        block_y + 62.0 + 20.0
    }
}

/// The choice that the arrow keys select from the focused choice `index` of `len`, with the wrap
/// from the last choice to the first; none when no arrow key was pressed.
fn arrow_step(c: &Canvas<'_>, index: usize, len: usize) -> Option<usize> {
    let (down, up) = c.ui.input(|input| {
        (
            input.key_pressed(Key::ArrowDown),
            input.key_pressed(Key::ArrowUp),
        )
    });
    (down || up).then(|| (index + usize::from(down) + len - usize::from(up)) % len)
}

/// A log of the height of its lines at `y`. Returns the height of the log.
fn log_block(c: &mut Canvas<'_>, y: f32, lines: &[LogLine]) -> f32 {
    let pal = c.pal;
    let heights: f32 = lines
        .iter()
        .map(|line| c.measure(&widgets::log_runs(line, &pal), W - 30.0, 19.0).y)
        .sum();
    let height = 24.0 + 2.0 + heights;
    widgets::log_view(c, c.rect(X, y, W, height), lines, false);
    height
}

/// A segment of a choice among a few values; returns that it was pressed.
fn segment(
    c: &mut Canvas<'_>,
    id: &str,
    rect: Rect,
    text: &str,
    selected: bool,
    group: &str,
) -> bool {
    let pal = c.pal;
    let response = c.interact(id, rect, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::RadioButton,
            true,
            selected,
            format!("{group}: {text}"),
        )
    });
    let hover = c.ease((id, "hover"), response.hovered(), 0.12);
    let border = if selected { pal.gold } else { pal.control_edge };
    let inner = if hover > 0.5 {
        pal.graphite_soft
    } else {
        pal.graphite
    };
    bordered_cut(&c.painter, rect, 8.0, 6.0, c.col(border), c.col(inner), 1.0);
    c.text_at(
        Align2::CENTER_CENTER,
        rect.center().x - c.origin.x,
        rect.center().y - c.origin.y - c.dy,
        &[Run::mono(
            text,
            12.0,
            if selected { 700.0 } else { 400.0 },
            if selected {
                pal.text_strong
            } else {
                pal.text_soft
            },
        )],
        16.0,
    );
    if c.live && c.ring && response.has_focus() {
        c.focus_ring(rect, 3.0, Some((8.0, 6.0)));
    }
    c.live && response.clicked()
}

/// The folder of `nurt.exe` for a folder that the user picked.
fn folder_from_picked(picked: &std::path::Path) -> String {
    let leaf = picked
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let path = if leaf == "bin" {
        picked.to_path_buf()
    } else if leaf == "nurt" {
        picked.join("bin")
    } else {
        picked.join("Nurt").join("bin")
    };
    path.display().to_string()
}

/// Title and the safe sentence of the error screen for a code of the engine.
fn error_texts(code: &str) -> (&'static str, &'static str) {
    match code {
        "payload-corrupt" | "payload-missing" => (
            "The package does not match its checksum",
            "The archive in this setup is not the one that was published, so it was not installed.",
        ),
        "access-denied" => (
            "Windows denied access to a folder",
            "Setup could not write where it was asked to.",
        ),
        "in-use" => (
            "A file of nurt is in use",
            "Close every terminal that runs nurt and try again.",
        ),
        "no-space" => (
            "There is not enough space on the disk",
            "The files did not fit on the disk that was chosen.",
        ),
        "invalid-path" => (
            "The folder is not valid",
            "Windows does not accept the folder that was chosen.",
        ),
        "elevation-declined" => (
            "Administrator approval was declined",
            "Windows did not allow the setup to change this PC for all users.",
        ),
        "elevation-failed" | "worker-exited" => (
            "The setup could not get administrator rights",
            "Windows did not start the part of the setup that needs them.",
        ),
        "registry" => (
            "Windows did not accept a registry change",
            "Setup could not write to the registry.",
        ),
        "setup-log-unreadable" => (
            "The setup log cannot be read",
            "Without the setup log the setup does not know what to undo.",
        ),
        "no-previous-version" => (
            "There is no previous version to restore",
            "The folder backup holds no version with a readable setup log.",
        ),
        _ => (
            "The setup could not finish",
            "Something stopped the setup before it was done.",
        ),
    }
}

/// The line of the log for a requirement that this PC does not meet.
fn requirement_text(id: &str, found: &str, required: &str) -> String {
    match id {
        "windows" => format!(
            "Windows 10 version 1809 or later is required (found {})",
            if found.is_empty() { "unknown" } else { found }
        ),
        "architecture" => format!("this setup is for {required}, this PC is {found}"),
        "space" => {
            let (free, need): (u64, u64) =
                (found.parse().unwrap_or(0), required.parse().unwrap_or(0));
            format!(
                "not enough free space: {} free, {} needed",
                megabytes(free),
                megabytes(need)
            )
        }
        _ => "this setup was built without the program archive".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::model::Tone;

    /// A size is rounded up to whole megabytes, at least one.
    #[test]
    fn sizes_are_written_in_megabytes() {
        assert_eq!(megabytes(12_400_000), "13 MB");
        assert_eq!(megabytes(1), "1 MB");
    }

    /// A picked folder named bin is kept, one named Nurt gets bin, any other gets Nurt\bin.
    #[test]
    fn a_picked_folder_becomes_the_folder_of_the_program() {
        assert_eq!(
            folder_from_picked(std::path::Path::new("D:\\Tools")),
            "D:\\Tools\\Nurt\\bin"
        );
        assert_eq!(
            folder_from_picked(std::path::Path::new("D:\\Tools\\Nurt")),
            "D:\\Tools\\Nurt\\bin"
        );
        assert_eq!(
            folder_from_picked(std::path::Path::new("D:\\Tools\\bin")),
            "D:\\Tools\\bin"
        );
    }

    /// A command and an answer of the log become the plain lines of the copied log.
    #[test]
    fn the_log_is_plain_text() {
        assert_eq!(
            log_text(&LogLine::command("verify", "sha256")),
            "nurt> verify \"sha256\""
        );
        assert_eq!(log_text(&LogLine::answer("ok", Tone::Ok)), "  ok");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
