// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/screen_licence.rs
// Responsibility:   The Licence screen of the wizard: the text of the licence in a box that the reader scrolls to the end.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The Licence screen.
//!
//! The text of LICENSE and NOTICE stands in a box of 236 points that the wheel, the keys, the drag
//! and the scroll bar move; the setup continues once the reader reached the end of the text.

use eframe::egui::{self, Key, Rect, Sense, pos2, vec2};

use super::super::draw::{Canvas, Run};
use super::super::shape;
use super::{W, X, flow_label};
use crate::ui::App;

impl App {
    /// The Licence screen: the heading, the box of the text and the note on the progress of
    /// reading. Returns the y of the bottom of the content.
    pub(super) fn screen_licence(&mut self, c: &mut Canvas<'_>) -> f32 {
        let pal = c.pal;
        let lead = [Run::sans(
            "Danaco Nurt is released under the Apache License, Version 2.0. Read the licence to the end to continue.",
            15.0,
            400.0,
            pal.text_soft,
        )];
        let eyebrow = flow_label(self);
        let y = self.heading(c, &eyebrow, false, "Licence", &lead);
        let rect = c.rect(X, y, W, 236.0);
        shape::bordered_rect(
            &c.painter,
            rect,
            c.col(pal.line),
            c.col(pal.graphite_soft),
            1.0,
        );
        let inner = rect.shrink2(vec2(16.0, 14.0));
        let runs = [Run::mono(
            self.licence.text.clone(),
            12.0,
            400.0,
            pal.text_soft,
        )];
        let galley = c.galley(&runs, inner.width() - 12.0, 19.0);
        self.licence.content = galley.size().y;
        let view = 236.0 - 28.0;
        let max = (self.licence.content - view).max(0.0);
        let response = c.interact("licence-text", rect, Sense::click_and_drag());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::ScrollView, true, "Licence text")
        });
        if c.live {
            self.scroll_licence(c, rect, &response, view, max);
            if max > 0.0 {
                self.licence_track(c, rect, inner, view, max);
            }
        }
        if max <= 0.0 || self.licence.scroll >= max - 2.0 {
            self.licence.read = true;
        }
        c.painter
            .with_clip_rect(inner.expand2(vec2(0.0, 0.0)))
            .galley(
                pos2(inner.min.x, inner.min.y - self.licence.scroll),
                galley,
                eframe::egui::Color32::WHITE,
            );
        if max > 0.0 {
            self.licence_thumb(c, rect, inner, view, max);
        }
        if c.live && c.ring && response.has_focus() {
            c.focus_ring(rect, 3.0, None);
        }
        self.licence_note(c, y + 236.0 + 16.0, view)
    }

    /// Moves the licence text by the wheel over the box, the keys and the drag of the pointer.
    fn scroll_licence(
        &mut self,
        c: &mut Canvas<'_>,
        rect: Rect,
        response: &egui::Response,
        view: f32,
        max: f32,
    ) {
        let hovered =
            c.ui.input(|input| input.pointer.hover_pos())
                .is_some_and(|pos| rect.contains(pos));
        let delta = if hovered {
            c.ui.input(|input| input.smooth_scroll_delta.y)
        } else {
            0.0
        };
        let keys = if response.has_focus() || hovered {
            licence_keys(c, view, max)
        } else {
            0.0
        };
        self.licence.scroll = (self.licence.scroll - delta + keys).clamp(0.0, max);
        if response.dragged() {
            self.licence.scroll = (self.licence.scroll - response.drag_delta().y).clamp(0.0, max);
        }
    }

    /// The scroll bar of the licence box: a click above or below the thumb moves by a page, a drag
    /// places the thumb under the pointer.
    fn licence_track(&mut self, c: &mut Canvas<'_>, rect: Rect, inner: Rect, view: f32, max: f32) {
        let track = Rect::from_min_max(pos2(rect.max.x - 18.0, rect.min.y), rect.max);
        let track_response = c.interact("licence-track", track, Sense::click_and_drag());
        track_response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::ScrollBar, true, "Licence scroll bar")
        });
        if let Some(pointer) = track_response.interact_pointer_pos()
            && (track_response.clicked() || track_response.dragged())
        {
            let thumb_h = (view * view / self.licence.content).max(24.0);
            let free = (view - thumb_h).max(1.0);
            if track_response.dragged() {
                let fraction = ((pointer.y - inner.min.y - thumb_h / 2.0) / free).clamp(0.0, 1.0);
                self.licence.scroll = fraction * max;
            } else {
                let thumb_top = inner.min.y + free * self.licence.scroll / max;
                let page = view - 19.0;
                let target = if pointer.y > thumb_top + thumb_h {
                    self.licence.scroll + page
                } else if pointer.y < thumb_top {
                    self.licence.scroll - page
                } else {
                    self.licence.scroll
                };
                self.licence.scroll = target.clamp(0.0, max);
            }
        }
    }

    /// The thumb of the scroll bar of the licence box at the current offset of the text.
    fn licence_thumb(&self, c: &mut Canvas<'_>, rect: Rect, inner: Rect, view: f32, max: f32) {
        let thumb_h = (view * view / self.licence.content).max(24.0);
        let thumb_y = inner.min.y + (view - thumb_h) * self.licence.scroll / max;
        c.painter.rect_filled(
            Rect::from_min_size(pos2(rect.max.x - 11.0, thumb_y), vec2(10.0, thumb_h)),
            0.0,
            c.col(c.pal.control_edge),
        );
    }

    /// The line under the licence box: the tick once the text was read to the end, otherwise the
    /// share of the text already read. Returns the y of the bottom of the line.
    fn licence_note(&self, c: &mut Canvas<'_>, note_y: f32, view: f32) -> f32 {
        let pal = c.pal;
        if self.licence.read {
            shape::tick(
                &c.painter,
                c.point(X + 2.0, note_y + 4.0),
                c.col(pal.silver),
            );
            c.text(
                X + 22.0,
                note_y,
                W - 22.0,
                &[Run::sans(
                    "You have read the licence to the end.",
                    13.0,
                    400.0,
                    pal.text_soft,
                )],
                19.0,
            );
        } else {
            let percent = if self.licence.content > 0.0 {
                ((self.licence.scroll + view) / self.licence.content * 100.0).min(99.0)
            } else {
                0.0
            };
            c.text(
                X,
                note_y,
                W,
                &[Run::sans(
                    format!("Scroll to the end of the licence to continue ({percent:.0} %)."),
                    13.0,
                    400.0,
                    pal.text_muted,
                )],
                19.0,
            );
        }
        note_y + 19.0
    }
}

/// The step of the keys over the licence box: a line for the arrows, a page for Page Up, Page
/// Down and Space, the whole text for Home and End.
fn licence_keys(c: &Canvas<'_>, view: f32, max: f32) -> f32 {
    c.ui.input(|input| {
        let mut step = 0.0;
        if input.key_pressed(Key::ArrowDown) {
            step += 19.0;
        }
        if input.key_pressed(Key::ArrowUp) {
            step -= 19.0;
        }
        if input.key_pressed(Key::PageDown) || input.key_pressed(Key::Space) {
            step += view - 19.0;
        }
        if input.key_pressed(Key::PageUp) {
            step -= view - 19.0;
        }
        if input.key_pressed(Key::End) {
            step += max;
        }
        if input.key_pressed(Key::Home) {
            step -= max;
        }
        step
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
