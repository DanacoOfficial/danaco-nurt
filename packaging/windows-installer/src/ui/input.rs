// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/input.rs
// Responsibility:   Input of the wizard: the time and the skip of the splash, and the shortcuts of the keyboard.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Input of the wizard.

use eframe::egui::{self, Key};

use super::{Action, App, Screen, splash};

impl App {
    /// Time of the splash, or `None` when it is over.
    pub(super) fn splash_time(&mut self) -> Option<f32> {
        let started = self.splash_started?;
        if self.splash_done {
            return None;
        }
        let real = started.elapsed().as_secs_f32();
        if !self.startup.animations {
            if real >= 0.7 {
                self.splash_done = true;
                return None;
            }
            return Some(splash::SKIP_TO);
        }
        let t = real + self.splash_offset;
        if t >= splash::END {
            self.splash_done = true;
            return None;
        }
        Some(t)
    }

    /// Skips the splash to the finished lockup.
    fn skip_splash(&mut self) {
        if let Some(started) = self.splash_started {
            let t = started.elapsed().as_secs_f32() + self.splash_offset;
            if (splash::SKIP_AFTER..splash::SKIP_TO).contains(&t) {
                self.splash_offset += splash::SKIP_TO - t;
            }
        }
    }

    /// Reads the keyboard and the pointer for the shortcuts of the wizard.
    pub(super) fn read_input(&mut self, context: &egui::Context) {
        let keys = Keys::read(context);
        if self.splash_started.is_some() && !self.splash_done {
            if keys.anything {
                self.skip_splash();
            }
            return;
        }
        if keys.tab || keys.arrows {
            self.keyboard = true;
        }
        if keys.pointer {
            self.keyboard = false;
        }
        if self.pending.is_some() {
            return;
        }
        if self.dialog.is_some() {
            if keys.escape {
                self.pending = Some(Action::DialogSafe);
            }
            return;
        }
        let focused_text =
            context.memory(|memory| memory.focused().is_some()) && self.screen == Screen::Location;
        let focus_free = context.memory(|memory| memory.focused().is_none());
        self.pending = self.shortcut(&keys, focus_free || focused_text);
    }

    /// The action of a shortcut of the footer: Escape and Alt+C cancel, Alt+N goes on, Alt+B goes
    /// back and Enter goes on when `enter_allowed`.
    fn shortcut(&self, keys: &Keys, enter_allowed: bool) -> Option<Action> {
        let footer = self.footer();
        if keys.escape && footer.cancel.is_some() {
            Some(Action::Cancel)
        } else if keys.alt_n && footer.primary.is_some() {
            Some(Action::Primary)
        } else if keys.alt_b
            && footer
                .secondary
                .as_ref()
                .is_some_and(|(label, _)| label == "Back")
        {
            Some(Action::Secondary)
        } else if keys.alt_c && footer.cancel.is_some() {
            Some(Action::Cancel)
        } else if keys.enter && enter_allowed && footer.primary.is_some() {
            Some(Action::Primary)
        } else {
            None
        }
    }
}

/// The keys and the pointer of a frame that the shortcuts of the wizard read.
struct Keys {
    /// Escape was pressed.
    escape: bool,
    /// Enter was pressed.
    enter: bool,
    /// Alt+N was pressed.
    alt_n: bool,
    /// Alt+B was pressed.
    alt_b: bool,
    /// Alt+C was pressed.
    alt_c: bool,
    /// Tab was pressed.
    tab: bool,
    /// An arrow up or down was pressed.
    arrows: bool,
    /// A button of the pointer was pressed.
    pointer: bool,
    /// Any key or button was pressed.
    anything: bool,
}

impl Keys {
    /// Reads the keys and the pointer of the frame.
    fn read(context: &egui::Context) -> Self {
        context.input(|input| Self {
            escape: input.key_pressed(Key::Escape),
            enter: input.key_pressed(Key::Enter),
            alt_n: input.modifiers.alt && input.key_pressed(Key::N),
            alt_b: input.modifiers.alt && input.key_pressed(Key::B),
            alt_c: input.modifiers.alt && input.key_pressed(Key::C),
            tab: input.key_pressed(Key::Tab),
            arrows: input.key_pressed(Key::ArrowDown) || input.key_pressed(Key::ArrowUp),
            pointer: input.pointer.any_pressed(),
            anything: input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key { pressed: true, .. }
                        | egui::Event::PointerButton { pressed: true, .. }
                )
            }),
        })
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
