// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/splash.rs
// Responsibility:   Splash of the wizard: the timeline of section 7.2 of the design, drawn in the window of the wizard.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Splash of the wizard.
//!
//! The splash runs 6.2 seconds in the same window: the trace of the stream fades in, the silver
//! chevron steps back and the gold chevron steps forward, a glint passes over the mark, a terminal
//! opens under it and types `nurt> setup {version}` and `nurt> undo`, the terminal closes, the mark
//! moves into the lockup with the name, and the wizard opens. The times and the coordinates are
//! those of the table of the design (960 x 600 points).

use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Vec2, epaint::Vertex, pos2, vec2};

use super::draw::Canvas;
use super::mark::{Art, Image, MARK_CENTER};
use super::motion::{in_out_cubic, lerp, norm, out_back, out_cubic, smoothstep};

#[path = "splash_terminal.rs"]
mod terminal;
use terminal::draw_terminal;

/// Length of the splash in seconds.
pub(crate) const END: f32 = 6.2;

/// Time to which a key or a click jumps: the finished lockup.
pub(crate) const SKIP_TO: f32 = 5.65;

/// The splash cannot be skipped before this time.
pub(crate) const SKIP_AFTER: f32 = 0.4;

/// Time at which the wizard begins to fade in.
pub(crate) const WIZARD_FROM: f32 = 5.85;

/// Opacity of the wizard under the splash.
pub(crate) fn wizard_alpha(t: f32) -> f32 {
    smoothstep(norm(t, WIZARD_FROM, END))
}

/// Opacity of the splash itself.
pub(crate) fn splash_alpha(t: f32) -> f32 {
    1.0 - smoothstep(norm(t, 5.7, 6.0))
}

/// The transform of a group of the splash: `screen = origin + unit * scale + translation`.
#[derive(Clone, Copy)]
struct Place {
    scale: f32,
    translation: Vec2,
}

impl Place {
    /// Screen position of a point of the group given in units.
    fn point(self, origin: Pos2, unit: Vec2) -> Pos2 {
        origin + unit * self.scale + self.translation
    }
}

/// Screen rectangle of an image of a group, moved by `extra` units.
fn image_rect(origin: Pos2, place: Place, image: &Image, extra: Vec2) -> Rect {
    let min = place.point(origin, image.origin + extra);
    let max = place.point(origin, image.origin + extra + image.size);
    Rect::from_min_max(min, max)
}

/// Draws an image into a rectangle with an opacity; nothing when the image is invisible.
fn draw_image(painter: &Painter, image: &Image, rect: Rect, alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    painter.image(
        image.texture.id(),
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE.gamma_multiply(alpha),
    );
}

/// The glint: a band of white skewed by -36.87 degrees over a mask of a chevron.
fn draw_glint(
    painter: &Painter,
    mask: &Image,
    origin: Pos2,
    place: Place,
    band_center: f32,
    alpha: f32,
) {
    const COLS: usize = 40;
    const ROWS: usize = 40;
    let mut mesh = Mesh::with_texture(mask.texture.id());
    let value = |unit: Vec2| {
        let yg = unit.y - MARK_CENTER.1;
        let xg = unit.x - band_center + 0.75 * yg;
        0.7 * (1.0 - xg.abs() / 60.0).max(0.0) * alpha
    };
    for row in 0..=ROWS {
        for col in 0..=COLS {
            let (u, v) = (col as f32 / COLS as f32, row as f32 / ROWS as f32);
            let unit = mask.origin + vec2(mask.size.x * u, mask.size.y * v);
            let pos = place.point(origin, unit);
            let a = value(unit).clamp(0.0, 1.0);
            mesh.vertices.push(Vertex {
                pos,
                uv: pos2(u, v),
                color: Color32::WHITE.gamma_multiply(a),
            });
        }
    }
    for row in 0..ROWS {
        for col in 0..COLS {
            let i = (row * (COLS + 1) + col) as u32;
            let n = (COLS + 1) as u32;
            mesh.indices
                .extend_from_slice(&[i, i + 1, i + n, i + 1, i + n + 1, i + n]);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// Draws the trace of the stream: hairlines at the slope 3 : 4 that fade toward the centre, and the pair that drifts.
fn draw_trace(c: &mut Canvas<'_>, t: f32) {
    let opacity = out_cubic(norm(t, 0.0, 0.7));
    if opacity <= 0.0 {
        return;
    }
    draw_hairlines(c, opacity);
    let drift = t * 10.0;
    let silver = c.pal.silver.gamma_multiply(0.35 * 0.9 * opacity);
    let gold = c.pal.gold.gamma_multiply(0.45 * 0.9 * opacity);
    c.painter.line_segment(
        [
            c.point(-200.0 + drift, -150.0 + drift * 0.75),
            c.point(1160.0 + drift, 870.0 + drift * 0.75),
        ],
        eframe::egui::Stroke::new(1.0, c.col(silver)),
    );
    c.painter.line_segment(
        [
            c.point(-200.0 + drift, -144.0 + drift * 0.75),
            c.point(1160.0 + drift, 876.0 + drift * 0.75),
        ],
        eframe::egui::Stroke::new(1.0, c.col(gold)),
    );
}

/// The hairlines of the trace at the slope 3 : 4, fading toward the centre.
fn draw_hairlines(c: &mut Canvas<'_>, opacity: f32) {
    let line = Color32::from_rgb(0x23, 0x26, 0x2B);
    let mask = |x: f32, y: f32| {
        let d = (((x - 480.0) / (0.62 * 960.0)).powi(2) + ((y - 276.0) / (0.62 * 600.0)).powi(2))
            .sqrt()
            .min(1.0);
        if d < 0.45 {
            lerp(0.0, 0.12, d / 0.45)
        } else {
            lerp(0.12, 0.85, (d - 0.45) / 0.55)
        }
    };
    // Lines through (19.2 k, 14.4 k) in the direction (-0.6, 0.8), spaced 24 points apart.
    for k in -40..=60 {
        let base = vec2(19.2 * k as f32, 14.4 * k as f32);
        let direction = vec2(-0.6, 0.8);
        let (mut s0, mut s1) = (f32::MIN, f32::MAX);
        for (axis, low, high) in [(0, 0.0, 960.0), (1, 0.0, 600.0)] {
            let (b, d) = if axis == 0 {
                (base.x, direction.x)
            } else {
                (base.y, direction.y)
            };
            let (a, e) = ((low - b) / d, (high - b) / d);
            s0 = s0.max(a.min(e));
            s1 = s1.min(a.max(e));
        }
        if s0 >= s1 {
            continue;
        }
        let steps = (((s1 - s0) / 12.0).ceil() as usize).max(1);
        for step in 0..steps {
            let (a, b) = (
                s0 + (s1 - s0) * step as f32 / steps as f32,
                s0 + (s1 - s0) * (step + 1) as f32 / steps as f32,
            );
            let (p, q) = (base + direction * a, base + direction * b);
            let mid = (p + q) / 2.0;
            let alpha = mask(mid.x, mid.y) * opacity;
            c.painter.line_segment(
                [c.point(p.x, p.y), c.point(q.x, q.y)],
                eframe::egui::Stroke::new(1.0, c.col(line.gamma_multiply(alpha))),
            );
        }
    }
}

/// Draws the splash at the time `t`; the canvas carries the fade of the splash.
pub(crate) fn draw(c: &mut Canvas<'_>, art: &Art, t: f32, version: &str) {
    c.painter.rect_filled(
        Rect::from_min_size(c.origin, vec2(960.0, 600.0)),
        0.0,
        c.col(c.pal.graphite),
    );
    draw_trace(c, t);

    // The mark: the chevrons step toward each other, then the whole mark moves into the lockup.
    let p = out_back(norm(t, 0.35, 1.65));
    let opacity = ((t - 0.35) / 0.6).clamp(0.0, 1.0);
    let offset = (1.0 - p) * 46.0;
    let m = in_out_cubic(norm(t, 4.9, 5.5));
    let final_translation = vec2(480.0 - 1088.836 * 0.5 / 2.0, 300.0 - MARK_CENTER.1 * 0.5);
    let scale = lerp(1.0, 0.5, m);
    let cx = lerp(480.0, final_translation.x + MARK_CENTER.0 * 0.5, m);
    let cy = lerp(196.0, final_translation.y + MARK_CENTER.1 * 0.5, m);
    let place = Place {
        scale,
        translation: vec2(cx - MARK_CENTER.0 * scale, cy - MARK_CENTER.1 * scale),
    };
    let origin = c.origin;
    draw_image(
        &c.painter,
        &art.metal_back,
        image_rect(origin, place, &art.metal_back, vec2(offset, 0.0)),
        opacity * c.alpha,
    );
    draw_image(
        &c.painter,
        &art.metal_forward,
        image_rect(origin, place, &art.metal_forward, vec2(-offset, 0.0)),
        opacity * c.alpha,
    );
    let g = norm(t, 1.7, 2.3);
    if g > 0.0 && g < 1.0 {
        let band = lerp(-60.0, 260.0, g);
        draw_glint(&c.painter, &art.mask_back, origin, place, band, c.alpha);
        draw_glint(&c.painter, &art.mask_forward, origin, place, band, c.alpha);
    }

    draw_name(c, art, t, final_translation);
    draw_terminal(c, t, version);
}

/// The name beside the mark: the two weights slide in one after the other.
fn draw_name(c: &Canvas<'_>, art: &Art, t: f32, final_translation: Vec2) {
    let origin = c.origin;
    let name_place = Place {
        scale: 0.5,
        translation: final_translation,
    };
    let n1 = out_cubic(norm(t, 5.0, 5.5));
    let n2 = out_cubic(norm(t, 5.15, 5.65));
    draw_image(
        &c.painter,
        &art.name_light,
        image_rect(
            origin,
            name_place,
            &art.name_light,
            vec2(-18.0 * (1.0 - n1), 0.0),
        ),
        n1 * c.alpha,
    );
    draw_image(
        &c.painter,
        &art.name_strong,
        image_rect(
            origin,
            name_place,
            &art.name_strong,
            vec2(-18.0 * (1.0 - n2), 0.0),
        ),
        n2 * c.alpha,
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
