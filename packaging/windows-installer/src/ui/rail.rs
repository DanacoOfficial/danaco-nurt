// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/rail.rs
// Responsibility:   Rail of the wizard: the lockup, the steps on one band, the sentence about the setup log, the version line and the trace.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Rail of the wizard.
//!
//! The rail is a stream (section 3 of the design): the steps hang on one band of equal width,
//! passed steps are silver, the step in progress is gold, the steps ahead are quiet.

use eframe::egui::{self, Color32, Rect, Sense, pos2, vec2};

use super::App;
use super::draw::{Canvas, Run};
use super::mark::LOCKUP_BOX;
use super::shape::{clip_convex, cut_polygon, fill};
use super::theme::{RAIL_W, WINDOW_H};

/// The line of a step of the rail.
const STEP_H: f32 = 40.0;

impl App {
    /// The rail: the lockup, the steps, the sentence about the setup log and the version line.
    pub(crate) fn draw_rail(&mut self, c: &mut Canvas<'_>) {
        let pal = c.pal;
        c.painter.rect_filled(
            c.rect(0.0, 0.0, RAIL_W, WINDOW_H),
            0.0,
            c.col(pal.graphite_soft),
        );
        c.painter.rect_filled(
            c.rect(RAIL_W - 1.0, 0.0, 1.0, WINDOW_H),
            0.0,
            c.col(pal.line),
        );
        self.draw_rail_trace(c);
        self.draw_rail_brand(c);
        let steps = self.steps();
        let current = self.index;
        for (index, label) in steps.iter().enumerate() {
            Self::draw_rail_step(c, index, label, current, steps.len());
        }
        Self::draw_rail_notes(c);
    }

    /// The lockup at the top of the rail, named for the screen readers.
    fn draw_rail_brand(&self, c: &mut Canvas<'_>) {
        if let Some(art) = &self.art {
            let size = vec2(150.0, LOCKUP_BOX.3 / LOCKUP_BOX.2 * 150.0);
            c.painter.image(
                art.rail_lockup.texture.id(),
                Rect::from_min_size(c.point(28.0, 28.0), size),
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                c.col(Color32::WHITE),
            );
            if c.live {
                let response = c.ui.interact(
                    Rect::from_min_size(c.point(28.0, 28.0), size),
                    c.ui.scope_id().with("brand"),
                    Sense::hover(),
                );
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Image, true, "Danaco Nurt")
                });
            }
        }
    }

    /// One step of the rail: the band to the next step, the node and the label; passed steps are
    /// silver, the step in progress is gold.
    fn draw_rail_step(c: &mut Canvas<'_>, index: usize, label: &str, current: usize, count: usize) {
        let pal = c.pal;
        let top = 106.0;
        let y = top + STEP_H * index as f32;
        let state = if index < current {
            0
        } else if index == current {
            1
        } else {
            2
        };
        let center = y + STEP_H / 2.0;
        if index + 1 < count {
            let band = if index < current {
                pal.silver
            } else {
                pal.line
            };
            c.painter
                .rect_filled(c.rect(28.0 + 5.0, center, 2.0, STEP_H), 0.0, c.col(band));
        }
        let (border, inner) = match state {
            0 => (pal.silver, pal.silver),
            1 => (pal.gold, pal.gold),
            _ => (pal.control_edge, pal.graphite_soft),
        };
        let node = c.rect(28.0, center - 6.0, 12.0, 12.0);
        let outline = cut_polygon(node, 4.0, 3.0);
        fill(&c.painter, outline.clone(), c.col(border));
        let inset = vec![
            node.shrink(2.0).left_top(),
            node.shrink(2.0).right_top(),
            node.shrink(2.0).right_bottom(),
            node.shrink(2.0).left_bottom(),
        ];
        fill(&c.painter, clip_convex(&inset, &outline), c.col(inner));
        let (color, weight) = match state {
            0 => (pal.text_soft, 400.0),
            1 => (pal.text_strong, 600.0),
            _ => (pal.text_muted, 400.0),
        };
        let runs = [Run::sans(label, 14.0, weight, color)];
        let height = c.measure(&runs, 180.0, 20.0).y;
        c.text(28.0 + 32.0, center - height / 2.0, 180.0, &runs, 20.0);
        if c.live {
            let rect = c.rect(28.0, y, RAIL_W - 56.0, STEP_H);
            let response =
                c.ui.interact(rect, c.ui.scope_id().with(("step", index)), Sense::hover());
            let name = format!("{label}, step {} of {}", index + 1, count);
            response
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, name.clone()));
            if state == 1 {
                c.ui.ctx()
                    .accesskit_node_builder(response.id, |node| node.set_selected(true));
            }
        }
    }

    /// The sentence about the setup log and the version line at the foot of the rail.
    fn draw_rail_notes(c: &mut Canvas<'_>) {
        let pal = c.pal;
        let note = [Run::sans(
            "Every change this setup makes is written to a setup log, so it can be undone.",
            13.0,
            400.0,
            pal.text_soft,
        )];
        let meta = [
            Run::mono(
                format!("nurt {}", crate::app::VERSION),
                12.0,
                400.0,
                pal.text_muted,
            ),
            Run::mono("\n", 12.0, 400.0, pal.text_muted),
            Run::mono(
                format!("Windows {}", crate::requirements::setup_arch()),
                12.0,
                400.0,
                pal.text_muted,
            ),
        ];
        let meta_height = 36.0;
        let note_height = c.measure(&note, RAIL_W - 56.0, 19.0).y;
        let meta_top = WINDOW_H - 24.0 - meta_height;
        c.text(
            28.0,
            meta_top - 14.0 - note_height,
            RAIL_W - 56.0,
            &note,
            19.0,
        );
        c.text(28.0, meta_top, RAIL_W - 56.0, &meta, 18.0);
    }

    /// The hairlines of the trace of the stream in the rail: they fade in from the top to the foot.
    fn draw_rail_trace(&self, c: &mut Canvas<'_>) {
        let line = Color32::from_rgb(0x1D, 0x20, 0x24);
        if c.pal.high_contrast {
            return;
        }
        for k in -20..=30 {
            let base = vec2(19.2 * k as f32, 14.4 * k as f32);
            let direction = vec2(-0.6, 0.8);
            let (mut s0, mut s1) = (f32::MIN, f32::MAX);
            for (low, high, b, d) in [
                (0.0, RAIL_W, base.x, direction.x),
                (0.0, WINDOW_H, base.y, direction.y),
            ] {
                let (a, e) = ((low - b) / d, (high - b) / d);
                s0 = s0.max(a.min(e));
                s1 = s1.min(a.max(e));
            }
            if s0 >= s1 {
                continue;
            }
            let steps = (((s1 - s0) / 20.0).ceil() as usize).max(1);
            for step in 0..steps {
                let (a, b) = (
                    s0 + (s1 - s0) * step as f32 / steps as f32,
                    s0 + (s1 - s0) * (step + 1) as f32 / steps as f32,
                );
                let (p, q) = (base + direction * a, base + direction * b);
                let alpha = (p.y + q.y) / 2.0 / WINDOW_H * 0.9 * 0.9;
                c.painter.line_segment(
                    [c.point(p.x, p.y), c.point(q.x, q.y)],
                    egui::Stroke::new(1.0, c.col(line.gamma_multiply(alpha))),
                );
            }
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
