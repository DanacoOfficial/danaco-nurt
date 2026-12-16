// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/screen_options.rs
// Responsibility:   The Options screen of the wizard: the options of the installation and the first configuration of the program.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The Options screen.
//!
//! The first card holds a check for every option of the installation and the check of the
//! package, which is always on; the second card writes the first nurt.toml with the language, the
//! colours and the notation of the programs.

use super::super::draw::{Canvas, Run};
use super::super::widgets;
use super::{W, X, flow_label};
use crate::model::{Options, Scope};
use crate::paths;
use crate::ui::App;

/// Title of the check of the package, which is always on.
const VERIFY_TITLE: &str = "Verify the package against checksums.txt";
/// Text of the check of the package.
const VERIFY_TEXT: &str =
    "Always on. The SHA-256 digest of the package is checked before anything is installed.";

/// The rows of the card of the options: the key, the title, the mark of a new option and the text;
/// the rows with an empty text take a text that the state of the computer selects.
const OPTION_ROWS: [(&str, &str, bool, &str); 10] = [
    (
        "path",
        "Add nurt to PATH",
        false,
        "Any new terminal can start nurt.",
    ),
    ("docs", "Install the offline documentation", false, ""),
    (
        "shortcut",
        "Start Menu shortcut",
        true,
        "Opens a terminal with nurt. To pin it to the taskbar, use Pin to taskbar in the Start menu: Windows does not let a setup do it.",
    ),
    (
        "terminal",
        "Windows Terminal profile",
        true,
        "Adds a profile named Danaco Nurt, in the colours of nurt.",
    ),
    ("default", "Make it the default profile", false, ""),
    (
        "desktop",
        "Desktop shortcut",
        false,
        "A shortcut named Danaco Nurt on the desktop.",
    ),
    (
        "quick",
        "Quick Launch shortcut",
        false,
        "A shortcut in the Quick Launch folder of your account.",
    ),
    (
        "completion",
        "Tab completion in PowerShell",
        false,
        "Completes the commands of nurt with the Tab key.",
    ),
    (
        "names",
        "Use nurt in place of cmd, PowerShell, bash and Node.js",
        true,
        "For a computer from which you want to remove those programs. The commands cmd, powershell, pwsh, bash, sh, node, npm and npx, a double click on a .bat, .cmd or .ps1 file and every program that opens a command prompt then start nurt, not the real program. Leave it off when you use those programs, installers or build tools on this computer: they would all run through nurt.",
    ),
    ("ifeo", "Replace cmd.exe (IFEO)", true, ""),
];

/// A row of the card of the options.
struct OptionRow {
    /// Key of the option.
    id: &'static str,
    /// Title of the check.
    title: &'static str,
    /// The option is new in this version.
    new: bool,
    /// Text below the title.
    text: &'static str,
    /// The user can change the option.
    enabled: bool,
}

impl App {
    /// The Options screen. Returns the y of the bottom of the content.
    pub(super) fn screen_options(&mut self, c: &mut Canvas<'_>) -> f32 {
        let lead = [Run::sans(
            "Everything here can be changed later by running the setup again.",
            15.0,
            400.0,
            c.pal.text_soft,
        )];
        let eyebrow = flow_label(self);
        let y = self.heading(c, &eyebrow, false, "Options", &lead);
        let wt = paths::terminal_installed(&self.startup.user);
        let docs_possible = crate::model::Layout::of(
            &crate::location::resolve(&self.options, &self.startup.user),
            true,
        )
        .docs;
        let rows = self.option_rows(wt, docs_possible);
        let bottom = self.options_card(c, y, &rows, wt, docs_possible);
        self.config_card(c, bottom + 14.0)
    }

    /// The rows of the card of the options, with the texts that the state of the computer selects.
    fn option_rows(&self, wt: bool, docs_possible: bool) -> Vec<OptionRow> {
        let machine = self.options.scope == Scope::Machine;
        let mut rows: Vec<OptionRow> = OPTION_ROWS
            .iter()
            .map(|&(id, title, new, text)| OptionRow {
                id,
                title,
                new,
                text,
                enabled: true,
            })
            .collect();
        for row in &mut rows {
            let (text, enabled) = match row.id {
                "docs" if docs_possible => (
                    "About 200 HTML pages in the doc folder next to bin. The program does not need them.",
                    true,
                ),
                "docs" => ("Available when the folder of nurt.exe is named bin.", false),
                "default" if wt => (
                    "Windows Terminal opens the Danaco Nurt profile first.",
                    self.options.terminal_profile,
                ),
                "default" => ("Windows Terminal is not installed for your account.", false),
                "ifeo" if machine => (
                    "Also catches the programs that start cmd.exe of Windows by its full path: Windows then starts nurt in place of every cmd.exe. Security tools can report this setting (the Debugger value of Image File Execution Options). Off by default.",
                    self.options.interpreters,
                ),
                "ifeo" => (
                    "Needs the choice \"For all users of this PC\" and the option above (nurt in place of cmd, PowerShell, bash and Node.js). Off by default.",
                    false,
                ),
                _ => continue,
            };
            row.text = text;
            row.enabled = enabled;
        }
        rows
    }

    /// The card of the options with the check of the package at the end. Returns the y of the
    /// bottom of the card.
    fn options_card(
        &mut self,
        c: &mut Canvas<'_>,
        y: f32,
        rows: &[OptionRow],
        wt: bool,
        docs_possible: bool,
    ) -> f32 {
        let pal = c.pal;
        // Measure the card first, so that the border is drawn below the checks.
        let total = options_height(c, rows);
        widgets::card(c, c.rect(X, y, W, total));
        let mut row_y = y + 1.0 + 8.0;
        for (index, row) in rows.iter().enumerate() {
            if index > 0 {
                c.painter
                    .rect_filled(c.rect(X + 21.0, row_y, W - 42.0, 1.0), 0.0, c.col(pal.line));
                row_y += 1.0;
            }
            let is_checked = option_checked(row.id, &self.options, docs_possible, wt);
            let (height, pressed) = widgets::check(
                c,
                &format!("option-{}", row.id),
                X + 21.0,
                row_y,
                W - 42.0,
                row.title,
                row.new,
                row.text,
                is_checked,
                row.enabled,
            );
            if pressed {
                toggle_option(row.id, &mut self.options);
            }
            row_y += height;
        }
        c.painter
            .rect_filled(c.rect(X + 21.0, row_y, W - 42.0, 1.0), 0.0, c.col(pal.line));
        row_y += 1.0;
        let (height, _) = widgets::check(
            c,
            "option-verify",
            X + 21.0,
            row_y,
            W - 42.0,
            VERIFY_TITLE,
            false,
            VERIFY_TEXT,
            true,
            false,
        );
        row_y + height + 8.0 + 1.0
    }
}

/// Height of the card of the options: the rows, the check of the package, the lines between them
/// and the borders.
fn options_height(c: &Canvas<'_>, rows: &[OptionRow]) -> f32 {
    let pal = c.pal;
    let mut heights = Vec::new();
    for row in rows {
        let title = [Run::sans(row.title, 15.0, 400.0, pal.text_strong)];
        let body = [Run::sans(row.text, 13.0, 400.0, pal.text_muted)];
        heights.push(
            20.0 + c.measure(&title, W - 40.0 - 32.0, 22.0).y
                + c.measure(&body, W - 40.0 - 32.0, 19.0).y,
        );
    }
    let verify_title = [Run::sans(VERIFY_TITLE, 15.0, 400.0, pal.text_strong)];
    let verify_height = 20.0
        + c.measure(&verify_title, W - 72.0, 22.0).y
        + c.measure(
            &[Run::sans(VERIFY_TEXT, 13.0, 400.0, pal.text_muted)],
            W - 72.0,
            19.0,
        )
        .y;
    heights.iter().sum::<f32>() + verify_height + rows.len() as f32 + 16.0 + 2.0
}

/// Whether the check of the option `id` is on; an option that this computer cannot use is off.
fn option_checked(id: &str, options: &Options, docs_possible: bool, wt: bool) -> bool {
    match id {
        "path" => options.path,
        "docs" => options.docs && docs_possible,
        "shortcut" => options.start_menu,
        "terminal" => options.terminal_profile,
        "default" => options.terminal_default && options.terminal_profile && wt,
        "desktop" => options.desktop,
        "quick" => options.quick_launch,
        "names" => options.interpreters,
        "ifeo" => options.replaces_cmd(),
        _ => options.completions,
    }
}

/// Switches the option `id`; switching off the profile or the interpreters also switches off the
/// options that depend on them.
fn toggle_option(id: &str, options: &mut Options) {
    match id {
        "path" => options.path = !options.path,
        "docs" => options.docs = !options.docs,
        "shortcut" => options.start_menu = !options.start_menu,
        "terminal" => {
            options.terminal_profile = !options.terminal_profile;
            if !options.terminal_profile {
                options.terminal_default = false;
            }
        }
        "default" => options.terminal_default = !options.terminal_default,
        "desktop" => options.desktop = !options.desktop,
        "quick" => options.quick_launch = !options.quick_launch,
        "names" => {
            options.interpreters = !options.interpreters;
            if !options.interpreters {
                options.replace_cmd = false;
            }
        }
        "ifeo" => options.replace_cmd = !options.replace_cmd,
        _ => options.completions = !options.completions,
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
