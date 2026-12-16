// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/chrome.rs
// Responsibility:   Frame of the wizard: the caption bar, the footer with the actions, the dialog and the scrollbar.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Frame of the wizard.
//!
//! The caption bar replaces the one of the system; it drags the window and holds Minimize and Close.

use eframe::egui::{self, CursorIcon, Rect, Sense, ViewportCommand, pos2, vec2};

use super::draw::{Canvas, Run};
use super::shape::{self, bordered_cut, rect_xywh};
use super::theme::{
    CAPTION_H, CUT_X, CUT_Y, FOOTER_H, MARGIN, MOTION_BASE, RAIL_W, WINDOW_H, WINDOW_W,
};
use super::widgets::{self, ButtonKind};
use super::{Action, App, Dialog, DialogKind};

impl App {
    /// The caption bar: the area that drags the window and the buttons Minimize and Close.
    pub(crate) fn draw_caption(&mut self, c: &mut Canvas<'_>) {
        let pal = c.pal;
        let drag = c.rect(RAIL_W, 0.0, WINDOW_W - RAIL_W - 92.0, CAPTION_H);
        let response = c.interact("caption-drag", drag, Sense::click_and_drag());
        if c.live && response.drag_started_by(egui::PointerButton::Primary) {
            c.ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        for (index, (name, close)) in [("Minimize", false), ("Close setup", true)]
            .into_iter()
            .enumerate()
        {
            let x = WINDOW_W - 92.0 + 46.0 * index as f32;
            let rect = c.rect(x, 6.0, 46.0, 32.0);
            let response = c.interact(name, rect, Sense::click());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
            let hover = c.ease((name, "hover"), response.hovered(), 0.12);
            if hover > 0.0 {
                c.painter
                    .rect_filled(rect, 0.0, c.col(pal.line.gamma_multiply(hover)));
            }
            let glyph = if hover > 0.5 {
                pal.text_strong
            } else {
                pal.text_soft
            };
            shape::caption_glyph(
                &c.painter,
                rect.center() - vec2(6.0, 6.0),
                close,
                c.col(glyph),
            );
            if c.live && c.ring && response.has_focus() {
                c.painter.rect_stroke(
                    rect.shrink(2.0),
                    0.0,
                    egui::Stroke::new(2.0, c.col(pal.gold)),
                    egui::StrokeKind::Inside,
                );
            }
            if c.live && response.clicked() {
                self.pending = Some(if close {
                    Action::Close
                } else {
                    Action::Minimize
                });
            }
        }
    }

    /// The footer: Cancel at the left, then the secondary and the primary action at the right.
    pub(crate) fn draw_footer(&mut self, c: &mut Canvas<'_>) {
        let pal = c.pal;
        let y = WINDOW_H - FOOTER_H;
        c.painter.rect_filled(
            c.rect(RAIL_W, y, WINDOW_W - RAIL_W, 1.0),
            0.0,
            c.col(pal.line),
        );
        let config = self.footer();
        let left = RAIL_W + MARGIN;
        let right = WINDOW_W - MARGIN;
        let top = y + (FOOTER_H - 40.0) / 2.0;
        if let Some(cancel) = &config.cancel {
            self.footer_cancel(c, cancel, left, top);
        }
        let mut edge = right;
        if let Some((label, enabled, shield)) = &config.primary {
            let width = widgets::button_width(c, label, ButtonKind::Primary, *shield);
            edge -= width;
            if widgets::button(
                c,
                "footer-primary",
                c.rect(edge, top, width, 40.0),
                label,
                ButtonKind::Primary,
                *shield,
                *enabled,
            ) {
                self.pending = Some(Action::Primary);
            }
            edge -= 12.0;
        }
        if let Some((label, ghost)) = &config.secondary {
            let kind = if *ghost {
                ButtonKind::Ghost
            } else {
                ButtonKind::Secondary
            };
            let width = widgets::button_width(c, label, kind, false);
            edge -= width;
            if widgets::button(
                c,
                "footer-secondary",
                c.rect(edge, top, width, 40.0),
                label,
                kind,
                false,
                true,
            ) {
                self.pending = Some(Action::Secondary);
            }
        }
    }

    /// The scrollbar of a screen whose content is longer than the area: 10 points of `control-edge`.
    pub(crate) fn draw_scrollbar(&mut self, c: &mut Canvas<'_>, content_bottom: f32) {
        let view_top = CAPTION_H;
        let view_h = WINDOW_H - FOOTER_H - CAPTION_H;
        let content_h = (content_bottom + 16.0 - view_top).max(view_h);
        self.max_scroll = (content_h - view_h).max(0.0);
        self.scroll = self.scroll.clamp(0.0, self.max_scroll);
        if self.max_scroll <= 0.0 {
            return;
        }
        let track = c.rect(WINDOW_W - MARGIN - 10.0, view_top, 10.0, view_h);
        let thumb_h = (view_h * view_h / content_h).max(32.0);
        let thumb_y = view_top + (view_h - thumb_h) * self.scroll / self.max_scroll;
        let thumb =
            Rect::from_min_size(pos2(track.min.x, c.origin.y + thumb_y), vec2(10.0, thumb_h));
        // A click on the track above or below the thumb moves the screen by a page.
        let track_area = c.rect(WINDOW_W - MARGIN - 14.0, view_top, 18.0, view_h);
        let track_response = c.ui.interact(
            track_area,
            c.ui.scope_id().with("scroll-track"),
            Sense::click(),
        );
        if c.live
            && track_response.clicked()
            && let Some(pos) = track_response.interact_pointer_pos()
        {
            let page = (view_h - 40.0).max(40.0);
            let target = if pos.y < thumb.min.y {
                self.scroll - page
            } else if pos.y > thumb.max.y {
                self.scroll + page
            } else {
                self.scroll
            };
            self.scroll = target.clamp(0.0, self.max_scroll);
        }
        let response = c.ui.interact(
            thumb.expand2(vec2(4.0, 0.0)),
            c.ui.scope_id().with("scroll-thumb"),
            Sense::drag(),
        );
        if c.live && response.dragged() {
            let delta = response.drag_delta().y;
            self.scroll = (self.scroll + delta * (self.max_scroll / (view_h - thumb_h).max(1.0)))
                .clamp(0.0, self.max_scroll);
        }
        if c.live && response.hovered() {
            c.ui.ctx().set_cursor_icon(CursorIcon::Default);
        }
        c.painter.rect_filled(thumb, 0.0, c.col(c.pal.control_edge));
    }

    /// The dialog over a scrim: 440 points wide, gold border, the cut of the design.
    pub(crate) fn draw_dialog(&mut self, c: &mut Canvas<'_>, dialog: &Dialog) {
        let pal = c.pal;
        let opened = dialog.opened.elapsed().as_secs_f32();
        let k = if pal.high_contrast || !self.startup.animations {
            1.0
        } else {
            super::motion::norm(opened, 0.0, MOTION_BASE)
        };
        let eased = super::motion::interface(k);
        c.painter.rect_filled(
            c.rect(0.0, 0.0, WINDOW_W, WINDOW_H),
            0.0,
            pal.black_deep.gamma_multiply(0.72 * eased),
        );
        let (title, text, safe, danger) = dialog_texts(dialog.kind);
        let body_runs = [Run::sans(text, 15.0, 400.0, pal.text_soft)];
        let text_height = c.measure(&body_runs, 440.0 - 56.0, 22.0).y;
        let height = 26.0 + 26.0 + 8.0 + text_height + 22.0 + 40.0 + 22.0;
        let x = (WINDOW_W - 440.0) / 2.0;
        let y = (WINDOW_H - height) / 2.0 + 8.0 * (1.0 - eased);
        c.alpha *= eased;
        let rect = c.rect(x, y, 440.0, height);
        bordered_cut(
            &c.painter,
            rect,
            CUT_X,
            CUT_Y,
            c.col(pal.gold),
            c.col(pal.graphite_soft),
            1.0,
        );
        c.text(
            x + 28.0,
            y + 26.0,
            440.0 - 56.0,
            &[Run::sans(title, 20.0, 600.0, pal.text_strong)],
            26.0,
        );
        c.text(
            x + 28.0,
            y + 26.0 + 26.0 + 8.0,
            440.0 - 56.0,
            &body_runs,
            22.0,
        );
        self.dialog_buttons(c, x, y + height, safe, danger);
    }

    /// The two buttons of the dialog: the safe action, which takes the focus, and the other action.
    fn dialog_buttons(
        &mut self,
        c: &mut Canvas<'_>,
        x: f32,
        bottom: f32,
        safe: &str,
        danger: &str,
    ) {
        let top = bottom - 22.0 - 40.0;
        let primary_width = widgets::button_width(c, danger, ButtonKind::Primary, false);
        let safe_width = widgets::button_width(c, safe, ButtonKind::Secondary, false);
        let primary_x = x + 440.0 - 28.0 - primary_width;
        let safe_x = primary_x - 12.0 - safe_width;
        if self.dialog_focus_pending {
            c.ui.ctx()
                .memory_mut(|memory| memory.request_focus(c.ui.scope_id().with("dialog-safe")));
            self.dialog_focus_pending = false;
        }
        if widgets::button(
            c,
            "dialog-safe",
            c.rect(safe_x, top, safe_width, 40.0),
            safe,
            ButtonKind::Secondary,
            false,
            true,
        ) {
            self.pending = Some(Action::DialogSafe);
        }
        if widgets::button(
            c,
            "dialog-danger",
            c.rect(primary_x, top, primary_width, 40.0),
            danger,
            ButtonKind::Primary,
            false,
            true,
        ) {
            self.pending = Some(Action::DialogConfirm);
        }
    }

    /// The button Cancel at the left of the footer.
    fn footer_cancel(&mut self, c: &mut Canvas<'_>, cancel: &str, left: f32, top: f32) {
        let width = widgets::button_width(c, cancel, ButtonKind::Ghost, false);
        if widgets::button(
            c,
            "footer-cancel",
            c.rect(left, top, width, 40.0),
            cancel,
            ButtonKind::Ghost,
            false,
            true,
        ) {
            self.pending = Some(Action::Cancel);
        }
    }
}

/// Title, text, the safe action and the other action of a dialog (section 8.10 of the design).
pub(crate) fn dialog_texts(
    kind: DialogKind,
) -> (&'static str, &'static str, &'static str, &'static str) {
    match kind {
        DialogKind::CancelInstall => (
            "Cancel the setup?",
            "The changes made so far will be undone.",
            "Continue setup",
            "Cancel and undo",
        ),
        DialogKind::CancelUndo => (
            "Cancel the setup?",
            "The entries already reversed stay undone; run the setup again to finish.",
            "Continue setup",
            "Stop",
        ),
        DialogKind::Close => (
            "Close the setup?",
            "Nothing has been changed on this PC.",
            "Stay",
            "Close",
        ),
        DialogKind::ConfirmUndo => (
            "Undo this setup?",
            "The program, the shortcuts and the other changes that this setup made are removed.",
            "Keep Danaco Nurt",
            "Undo setup",
        ),
    }
}

/// A rectangle of the body area of a screen in the design.
pub(crate) fn body_rect() -> Rect {
    rect_xywh(
        RAIL_W,
        CAPTION_H,
        WINDOW_W - RAIL_W,
        WINDOW_H - FOOTER_H - CAPTION_H,
    )
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
