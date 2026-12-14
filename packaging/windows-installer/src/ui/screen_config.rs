// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/screen_config.rs
// Responsibility:   The card of the first configuration on the Options screen: the language, the colours and the notation written to nurt.toml.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The card of the first configuration.
//!
//! A check writes nurt.toml in %APPDATA%\Nurt; while it is on, a row of buttons for every key of
//! the file selects its value and a line explains the selected value.

use super::super::draw::{Canvas, Run};
use super::super::widgets;
use super::{W, X, segment};
use crate::model::Options;
use crate::ui::App;

/// Height of a group of the first configuration.
const CONFIG_ROW_H: f32 = 62.0;

/// A choice of the first configuration: the value written to nurt.toml, the text of its button
/// and the line that explains it below the buttons while it is selected.
type ConfigChoice = (&'static str, &'static str, &'static str);

/// The groups of the first configuration: the label, the key in nurt.toml and the choices; an
/// empty value ends the choices of a group.
const CONFIG_GROUPS: [(&str, &str, [ConfigChoice; 3]); 3] = [
    (
        "Language of the messages",
        "language",
        [
            (
                "en",
                "English",
                "Messages, errors and help of nurt in English.",
            ),
            (
                "pl",
                "Polski",
                "Messages, errors and help of nurt in Polish.",
            ),
            ("", "", ""),
        ],
    ),
    (
        "Colours of the output",
        "color",
        [
            (
                "auto",
                "auto",
                "Colours in a terminal only; files and pipes get plain text.",
            ),
            (
                "always",
                "always",
                "Colours everywhere, also in files and pipes.",
            ),
            ("never", "never", "Plain text everywhere."),
        ],
    ),
    (
        "How programs are written",
        "syntax",
        [
            (
                "a",
                "words",
                "find \"C:\\logs\" glob: \"*.log\"  - arguments follow the command (default)",
            ),
            (
                "b",
                "calls",
                "find(\"C:\\logs\", glob: \"*.log\")  - arguments in parentheses",
            ),
            (
                "c",
                "names",
                "find path=\"C:\\logs\" glob=\"*.log\"  - every argument by name",
            ),
        ],
    ),
];

impl App {
    /// The card of the first configuration: the check that writes nurt.toml and, while it is on,
    /// the groups of its values. Returns the y of the bottom of the card.
    pub(super) fn config_card(&mut self, c: &mut Canvas<'_>, config_top: f32) -> f32 {
        let config_rows = 3.0 * CONFIG_ROW_H;
        let config_height = 2.0
            + 16.0
            + CONFIG_ROW_H
            + if self.options.write_config {
                12.0 + config_rows
            } else {
                0.0
            };
        widgets::card(c, c.rect(X, config_top, W, config_height));
        let (_, toggled) = widgets::check(
            c,
            "option-config",
            X + 21.0,
            config_top + 1.0,
            W - 42.0,
            "Write the first configuration",
            false,
            "Creates nurt.toml in %APPDATA%\\Nurt. An existing file is never changed.",
            self.options.write_config,
            true,
        );
        if toggled {
            self.options.write_config = !self.options.write_config;
        }
        if self.options.write_config {
            let mut line_y = config_top + 1.0 + CONFIG_ROW_H + 8.0;
            for (label, key, choices) in CONFIG_GROUPS {
                self.config_group(c, line_y, label, key, &choices);
                line_y += CONFIG_ROW_H;
            }
        }
        config_top + config_height
    }

    /// A group of the first configuration: the label, a button for every choice and the line that
    /// explains the selected choice.
    fn config_group(
        &mut self,
        c: &mut Canvas<'_>,
        line_y: f32,
        label: &str,
        key: &str,
        choices: &[ConfigChoice],
    ) {
        let pal = c.pal;
        c.text(
            X + 21.0,
            line_y + 9.0,
            220.0,
            &[Run::sans(label, 13.0, 400.0, pal.text_soft)],
            22.0,
        );
        let mut x = X + 21.0 + 240.0;
        for (value, text, _) in choices.iter().filter(|(value, _, _)| !value.is_empty()) {
            let selected = config_value(&self.options, key) == value;
            let width = 76.0;
            if segment(
                c,
                &format!("config-{key}-{value}"),
                c.rect(x, line_y + 2.0, width, 32.0),
                text,
                selected,
                label,
            ) {
                *config_value_mut(&mut self.options, key) = (*value).to_string();
            }
            x += width + 8.0;
        }
        let current = config_value(&self.options, key);
        if let Some((_, _, hint)) = choices.iter().find(|(value, _, _)| current == value) {
            c.text(
                X + 21.0,
                line_y + 40.0,
                W - 42.0,
                &[Run::sans(*hint, 12.0, 400.0, pal.text_soft)],
                18.0,
            );
        }
    }
}

/// The value of the key `key` of the first configuration.
fn config_value<'a>(options: &'a Options, key: &str) -> &'a String {
    match key {
        "language" => &options.config.language,
        "color" => &options.config.color,
        _ => &options.config.syntax,
    }
}

/// The value of the key `key` of the first configuration, to be set.
fn config_value_mut<'a>(options: &'a mut Options, key: &str) -> &'a mut String {
    match key {
        "language" => &mut options.config.language,
        "color" => &mut options.config.color,
        _ => &mut options.config.syntax,
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
