// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/screen_location.rs
// Responsibility:   The Location screen of the wizard: the scope of the installation and the folder of nurt.exe.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The Location screen.
//!
//! Two choices select the scope (the account or every user of the PC); the field and the Browse
//! button select the folder of nurt.exe, and the line below them reports the check of the folder.

use super::super::draw::{Canvas, Run};
use super::super::widgets::{self, ButtonKind};
use super::{W, X, arrow_step, flow_label, folder_from_picked, megabytes};
use crate::model::{Issue, Scope};
use crate::ui::App;

impl App {
    /// The Location screen. Returns the y of the bottom of the content.
    pub(super) fn screen_location(&mut self, c: &mut Canvas<'_>) -> f32 {
        let pal = c.pal;
        let lead = [Run::sans(
            "Choose who can use nurt and where its files go.",
            15.0,
            400.0,
            pal.text_soft,
        )];
        let eyebrow = flow_label(self);
        let mut y = self.heading(c, &eyebrow, false, "Where to install", &lead);
        y = self.scope_choices(c, y) + 18.0;
        c.text(
            X,
            y,
            W,
            &[Run::sans("Folder of nurt.exe", 13.0, 400.0, pal.text_soft)],
            22.0,
        );
        self.folder_field(c, y + 22.0 + 6.0)
    }

    /// The two choices of the scope; the arrow keys move between them. A new scope clears the
    /// folder, so that the default folder of the scope applies. Returns the y below the choices.
    fn scope_choices(&mut self, c: &mut Canvas<'_>, mut y: f32) -> f32 {
        let scopes = [
            (
                Scope::User,
                "Only for me",
                "No administrator rights needed. Recommended.",
                "user",
            ),
            (
                Scope::Machine,
                "For all users of this PC",
                "Changes the PATH of the machine. Windows asks for administrator approval.",
                "machine",
            ),
        ];
        let mut chosen = None;
        for (index, (scope, title, text, tag)) in scopes.iter().enumerate() {
            let selected = self.options.scope == *scope;
            let outcome = widgets::choice(
                c,
                &format!("scope-{tag}"),
                c.rect(X, y, W, 73.0),
                title,
                text,
                tag,
                selected,
                true,
            );
            if outcome.clicked {
                chosen = Some(*scope);
            }
            if outcome.focused
                && c.live
                && let Some(next) = arrow_step(c, index, scopes.len())
            {
                chosen = Some(scopes[next].0);
                let id = c.ui.scope_id().with(format!("scope-{}", scopes[next].3));
                c.ui.ctx().memory_mut(|memory| memory.request_focus(id));
            }
            y += 73.0 + 10.0;
        }
        if let Some(scope) = chosen
            && scope != self.options.scope
        {
            self.options.scope = scope;
            self.options.dir = String::new();
            self.refresh_location(true);
        }
        y
    }

    /// The field of the folder, the Browse button and the line of the check of the folder.
    /// Returns the y of the bottom of the line.
    fn folder_field(&mut self, c: &mut Canvas<'_>, mut y: f32) -> f32 {
        let pal = c.pal;
        let browse_width = widgets::button_width(c, "Browse", ButtonKind::Secondary, false);
        let input_rect = c.rect(X, y, W - 10.0 - browse_width, 40.0);
        let mut text = if self.options.dir.is_empty() {
            self.location.dir.clone()
        } else {
            self.options.dir.clone()
        };
        let shown = text.clone();
        let invalid = self.location.issue.is_some();
        let response = widgets::path_field(
            c,
            "folder",
            input_rect,
            &mut text,
            invalid,
            "Folder of nurt.exe",
        );
        if c.live && response.changed() && text != shown {
            self.options.dir = text;
            self.refresh_location(true);
        }
        if widgets::button(
            c,
            "browse",
            c.rect(X + W - browse_width, y, browse_width, 40.0),
            "Browse",
            ButtonKind::Secondary,
            false,
            true,
        ) {
            let start = self.location.dir.clone();
            if let Some(picked) = crate::sys::pick_folder("Choose the folder of nurt.exe", &start) {
                self.options.dir = folder_from_picked(&picked);
                self.refresh_location(true);
            }
        }
        y += 40.0 + 6.0;
        let hint = self.location_hint();
        let color = if invalid { pal.alert } else { pal.text_muted };
        c.text(X, y, W, &[Run::sans(hint, 13.0, 400.0, color)], 18.0);
        y + 18.0
    }

    /// The line of the check of the folder: the problem found, or the space needed and the rights
    /// that the scope asks for.
    fn location_hint(&self) -> String {
        match self.location.issue {
            Some(Issue::NotFullPath) => "Enter a full path, for example C:\\Tools\\Nurt\\bin.".to_string(),
            Some(Issue::OutsideProgramFiles) => "For all users the folder must be inside C:\\Program Files: every account runs nurt.exe from it.".to_string(),
            Some(Issue::IsFile) => "This path is a file. Enter the path of a folder.".to_string(),
            Some(Issue::NotWritable) => "Setup cannot write to this folder. Choose another folder.".to_string(),
            Some(Issue::NoSpace) => format!("There is not enough free space on this disk: {} needed.", megabytes(self.location.required)),
            None => format!(
                "About {} needed. {}",
                megabytes(self.location.required),
                if self.options.scope == Scope::Machine { "Windows asks for administrator approval when the install starts." } else { "No administrator rights needed." }
            ),
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
