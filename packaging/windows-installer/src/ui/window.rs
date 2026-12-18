// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/window.rs
// Responsibility:   Frame of the window: the wizard with its screens, rail, footer and dialog, the splash over it and the repaint.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Frame of the window.

use std::time::{Duration, Instant};

use eframe::egui::{self, Rect, vec2};

use super::draw::Canvas;
use super::mark::Art;
use super::theme::{self, Palette, WINDOW_H, WINDOW_W};
use super::{App, Screen, TITLE, chrome, motion, splash};
use crate::app;

impl eframe::App for App {
    /// Colour that clears the window: the deepest black of the palette.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let [r, g, b, _] = self.pal.black_deep.to_array();
        [
            f32::from(r) / 255.0,
            f32::from(g) / 255.0,
            f32::from(b) / 255.0,
            1.0,
        ]
    }

    /// Draws one frame: the wizard, the splash over it, then the action that a press asked for.
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let context = ui.ctx().clone();
        self.refresh_frame(&context);
        let dt = context.input(|input| input.stable_dt).min(0.1);
        self.read_input(&context);
        self.poll();
        if self.screen == Screen::Install {
            self.settle_run(dt);
        }
        let origin = ui.max_rect().min;
        let splash_time = self.splash_time();
        let animating = splash_time.is_some()
            || self.transition.is_some()
            || self.screen == Screen::Install
            || self.dialog.is_some()
            || self.copied.is_some();

        // The wizard is drawn first; the splash is drawn over it while it fades out.
        let wizard_alpha = splash_time.map_or(1.0, |t| {
            if self.startup.animations {
                splash::wizard_alpha(t)
            } else {
                0.0
            }
        });
        if wizard_alpha > 0.0 {
            self.draw_wizard(ui, origin, wizard_alpha, splash_time.is_none());
        }
        if let Some(t) = splash_time {
            self.draw_splash(ui, origin, t);
        }
        if let Some(action) = self.pending.take() {
            self.act(action, &context);
        }
        self.expire_effects();
        if animating {
            context.request_repaint();
        } else {
            context.request_repaint_after(Duration::from_millis(500));
        }
    }
}

impl App {
    /// Keeps what a frame needs up to date: the context, the art for the display scale, the round
    /// corners of the window and the palette of the system.
    fn refresh_frame(&mut self, context: &egui::Context) {
        if self.ctx_handle.is_none() {
            self.ctx_handle = Some(context.clone());
        }
        if self
            .art
            .as_ref()
            .is_none_or(|art| (art.scale - context.pixels_per_point()).abs() > 0.01)
        {
            self.art = Some(Art::new(context, context.pixels_per_point()));
        }
        if !self.corners_set {
            self.corners_set = true;
            crate::sys::round_window_corners(TITLE);
        }
        if self.palette_checked.elapsed() > Duration::from_secs(2) {
            self.pal = Palette::current();
            self.palette_checked = Instant::now();
        }
    }

    /// Draws the splash at the time `t` over the wizard.
    fn draw_splash(&mut self, ui: &mut egui::Ui, origin: egui::Pos2, t: f32) {
        let alpha = if self.startup.animations {
            splash::splash_alpha(t)
        } else {
            1.0
        };
        if alpha > 0.0
            && let Some(art) = self.art.take()
        {
            let painter = ui.painter().clone();
            {
                let mut canvas = Canvas {
                    ui,
                    painter,
                    origin,
                    pal: self.pal,
                    alpha,
                    dy: 0.0,
                    ring: false,
                    live: false,
                };
                splash::draw(&mut canvas, &art, t, app::VERSION);
            }
            self.art = Some(art);
        }
    }

    /// Ends the transition and the note about the copied log after their time.
    fn expire_effects(&mut self) {
        if self
            .transition
            .is_some_and(|transition| transition.started.elapsed() > Duration::from_millis(340))
        {
            self.transition = None;
        }
        if self
            .copied
            .is_some_and(|at| at.elapsed() > Duration::from_secs(2))
        {
            self.copied = None;
        }
    }

    /// Draws the wizard: the screens, the footer, the caption bar, the rail, the dialog and the
    /// border of the window.
    fn draw_wizard(
        &mut self,
        ui: &mut egui::Ui,
        origin: egui::Pos2,
        alpha: f32,
        interactive: bool,
    ) {
        let painter = ui.painter().clone();
        let live = interactive && self.dialog.is_none();
        let ring = self.keyboard;
        let pal = self.pal;
        let body = chrome::body_rect().translate(origin.to_vec2());
        {
            let canvas = Canvas {
                ui,
                painter: painter.clone(),
                origin,
                pal,
                alpha,
                dy: 0.0,
                ring,
                live,
            };
            canvas.painter.rect_filled(
                Rect::from_min_size(origin, vec2(WINDOW_W, WINDOW_H)),
                0.0,
                canvas.col(pal.graphite),
            );
        }
        self.draw_screens(ui, painter.with_clip_rect(body), origin, alpha, ring, live);
        if live {
            self.scroll_wheel(ui, body);
        }
        self.draw_frame(ui, painter.clone(), origin, alpha, ring, live);
        if let Some(dialog) = self.dialog {
            let mut canvas = Canvas {
                ui,
                painter: painter.clone(),
                origin,
                pal,
                alpha,
                dy: 0.0,
                ring,
                live: interactive,
            };
            self.draw_dialog(&mut canvas, &dialog);
        }
        // The border of the window.
        painter.rect_stroke(
            Rect::from_min_size(origin, vec2(WINDOW_W, WINDOW_H)),
            0.0,
            egui::Stroke::new(1.0, pal.line.gamma_multiply(alpha)),
            egui::StrokeKind::Inside,
        );
    }

    /// The screens, clipped to the body area; during a transition the screen that leaves fades out
    /// while the new one fades in.
    fn draw_screens(
        &mut self,
        ui: &mut egui::Ui,
        clipped: egui::Painter,
        origin: egui::Pos2,
        alpha: f32,
        ring: bool,
        live: bool,
    ) {
        let transition = self.transition;
        let pal = self.pal;
        if let Some(transition) = transition {
            let k = if self.startup.animations && !pal.high_contrast {
                motion::interface(motion::norm(
                    transition.started.elapsed().as_secs_f32(),
                    0.0,
                    theme::MOTION_SLOW,
                ))
            } else {
                1.0
            };
            {
                let mut canvas = Canvas {
                    ui,
                    painter: clipped.clone(),
                    origin,
                    pal,
                    alpha: alpha * (1.0 - k),
                    dy: 8.0 * k,
                    ring: false,
                    live: false,
                };
                self.draw_screen(&mut canvas, transition.from, false);
            }
            let mut canvas = Canvas {
                ui,
                painter: clipped,
                origin,
                pal,
                alpha: alpha * k,
                dy: 8.0 * (1.0 - k) - self.scroll,
                ring,
                live,
            };
            self.draw_screen(&mut canvas, self.screen, true);
        } else {
            let mut canvas = Canvas {
                ui,
                painter: clipped,
                origin,
                pal,
                alpha,
                dy: -self.scroll,
                ring,
                live,
            };
            self.draw_screen(&mut canvas, self.screen, true);
        }
    }

    /// Scrolls the screen with the wheel while the pointer is over the body area, and with Page Up,
    /// Page Down, Home and End unless a text field holds the keys or the screen is the Licence,
    /// whose box takes those keys.
    fn scroll_wheel(&mut self, ui: &mut egui::Ui, body: Rect) {
        if self.max_scroll <= 0.0 {
            return;
        }
        let delta = ui.input(|input| input.smooth_scroll_delta.y);
        if delta != 0.0
            && ui
                .input(|input| input.pointer.hover_pos())
                .is_some_and(|pos| body.contains(pos))
        {
            self.scroll = (self.scroll - delta).clamp(0.0, self.max_scroll);
        }
        if self.screen == Screen::Licence || ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let page = (body.height() - 40.0).max(40.0);
        let step = ui.input(|input| {
            if input.key_pressed(egui::Key::PageDown) {
                page
            } else if input.key_pressed(egui::Key::PageUp) {
                -page
            } else if input.key_pressed(egui::Key::End) {
                f32::INFINITY
            } else if input.key_pressed(egui::Key::Home) {
                f32::NEG_INFINITY
            } else {
                0.0
            }
        });
        if step != 0.0 {
            self.scroll = (self.scroll + step).clamp(0.0, self.max_scroll);
        }
    }

    /// The footer, the caption bar and the rail over the screens.
    fn draw_frame(
        &mut self,
        ui: &mut egui::Ui,
        painter: egui::Painter,
        origin: egui::Pos2,
        alpha: f32,
        ring: bool,
        live: bool,
    ) {
        let pal = self.pal;
        let mut canvas = Canvas {
            ui,
            painter: painter.clone(),
            origin,
            pal,
            alpha,
            dy: 0.0,
            ring,
            live,
        };
        canvas.painter.rect_filled(
            canvas.rect(
                theme::RAIL_W,
                theme::WINDOW_H - theme::FOOTER_H,
                theme::WINDOW_W - theme::RAIL_W,
                theme::FOOTER_H,
            ),
            0.0,
            canvas.col(pal.graphite),
        );
        canvas.painter.rect_filled(
            canvas.rect(
                theme::RAIL_W,
                0.0,
                theme::WINDOW_W - theme::RAIL_W,
                theme::CAPTION_H,
            ),
            0.0,
            canvas.col(pal.graphite),
        );
        self.draw_footer(&mut canvas);
        self.draw_caption(&mut canvas);
        self.draw_rail(&mut canvas);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
