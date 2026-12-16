// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/screen_config.rs
// Responsibility:   The card of the first configuration on the Options screen: the language, the colours and the notation written to nurt.toml.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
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

/// Height of the row of the check that writes the first configuration.
const CONFIG_ROW_H: f32 = 62.0;

/// Top of the line that says what a key changes, below the buttons of its group.
const CONFIG_ABOUT_Y: f32 = 40.0;

/// Height of a line of the texts of a group.
const CONFIG_LINE_H: f32 = 18.0;

/// Space below the last line of a group.
const CONFIG_GROUP_GAP: f32 = 16.0;

/// A choice of the first configuration: the value written to nurt.toml, the text of its button
/// and the line that explains it below the buttons while it is selected (`command<TAB>text` shows
/// an example command before the text).
type ConfigChoice = (&'static str, &'static str, &'static str);

/// The groups of the first configuration: the label, the line that says what the key changes, the
/// key in nurt.toml and the choices; an empty value ends the choices of a group.
const CONFIG_GROUPS: [(&str, &str, &str, [ConfigChoice; 3]); 3] = [
    (
        "Language of the messages",
        "The language in which nurt writes its messages, errors and help (output.language).",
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
        "When nurt colours what it prints (output.color).",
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
        "Notation of the programs",
        "nurt reads all three notations; the one selected here is the form in which nurt writes and formats programs (syntax.variant). The same command in this notation:",
        "syntax",
        [
            (
                "a",
                "words",
                "find \"C:\\logs\" glob: \"*.log\"\twords: the arguments follow the command (the default)",
            ),
            (
                "b",
                "calls",
                "find(\"C:\\logs\", glob: \"*.log\")\tcalls: the arguments in parentheses, as in a function call",
            ),
            (
                "c",
                "names",
                "find path=\"C:\\logs\" glob=\"*.log\"\tnames: every argument with its name",
            ),
        ],
    ),
];

impl App {
    /// The card of the first configuration: the check that writes nurt.toml and, while it is on,
    /// the groups of its values. Returns the y of the bottom of the card.
    pub(super) fn config_card(&mut self, c: &mut Canvas<'_>, config_top: f32) -> f32 {
        let heights: Vec<f32> = CONFIG_GROUPS
            .iter()
            .map(|(_, about, key, choices)| {
                config_group_height(c, &self.options, about, key, choices)
            })
            .collect();
        let config_rows: f32 = heights.iter().sum();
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
            "Creates nurt.toml in %APPDATA%\\Nurt; an existing file is never changed. Each value can be changed there later.",
            self.options.write_config,
            true,
        );
        if toggled {
            self.options.write_config = !self.options.write_config;
        }
        if self.options.write_config {
            let mut line_y = config_top + 1.0 + CONFIG_ROW_H + 8.0;
            for ((label, about, key, choices), height) in CONFIG_GROUPS.iter().zip(heights) {
                self.config_group(c, line_y, label, about, key, choices);
                line_y += height;
            }
        }
        config_top + config_height
    }

    /// A group of the first configuration: the label, a button for every choice, the line that
    /// says what the key changes and the line that explains the selected choice.
    fn config_group(
        &mut self,
        c: &mut Canvas<'_>,
        line_y: f32,
        label: &str,
        about: &str,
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
        let about_height = c.text(
            X + 21.0,
            line_y + CONFIG_ABOUT_Y,
            W - 42.0,
            &about_runs(about, pal.text_soft),
            CONFIG_LINE_H,
        );
        if let Some(hint) = selected_hint(&self.options, key, choices) {
            c.text(
                X + 21.0,
                line_y + CONFIG_ABOUT_Y + about_height,
                W - 42.0,
                &hint_runs(hint, pal.text_body, pal.gold),
                CONFIG_LINE_H,
            );
        }
    }
}

/// The runs of the line of the selected value: a hint of the form `command<TAB>text` shows the
/// command in the monospaced face and the text after it; any other hint is plain text.
fn hint_runs(
    hint: &str,
    colour: eframe::egui::Color32,
    command_colour: eframe::egui::Color32,
) -> Vec<Run> {
    match hint.split_once('\t') {
        Some((command, text)) => vec![
            Run::mono(command, 12.0, 400.0, command_colour),
            Run::sans(format!("   {text}"), 12.0, 400.0, colour),
        ],
        None => vec![Run::sans(hint, 12.0, 400.0, colour)],
    }
}

/// The runs of a line of a group: the text in 12 points.
fn about_runs(text: &str, colour: eframe::egui::Color32) -> [Run; 1] {
    [Run::sans(text, 12.0, 400.0, colour)]
}

/// The line that explains the selected value of a group, none when no choice is selected.
fn selected_hint<'a>(options: &Options, key: &str, choices: &'a [ConfigChoice]) -> Option<&'a str> {
    let current = config_value(options, key);
    choices
        .iter()
        .find(|(value, _, _)| !value.is_empty() && current == value)
        .map(|(_, _, hint)| *hint)
}

/// Height of a group: the buttons, the wrapped line that says what the key changes, the wrapped
/// line of the selected value and the space below them.
fn config_group_height(
    c: &Canvas<'_>,
    options: &Options,
    about: &str,
    key: &str,
    choices: &[ConfigChoice],
) -> f32 {
    let pal = c.pal;
    let about_h = c
        .measure(&about_runs(about, pal.text_soft), W - 42.0, CONFIG_LINE_H)
        .y
        .max(CONFIG_LINE_H);
    let hint_h = selected_hint(options, key, choices).map_or(0.0, |hint| {
        c.measure(
            &hint_runs(hint, pal.text_body, pal.gold),
            W - 42.0,
            CONFIG_LINE_H,
        )
        .y
        .max(CONFIG_LINE_H)
    });
    CONFIG_ABOUT_Y + about_h + hint_h + CONFIG_GROUP_GAP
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
