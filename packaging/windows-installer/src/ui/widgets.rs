// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/widgets.rs
// Responsibility:   Components of the design: buttons, cards, the field of a folder, the progress of chevrons, the log and the chips.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Components of the design (section 6 of `design/installer/installer.md`).
//!
//! Every component is cut at the slope 3 : 4 where the design cuts it, uses only the tokens of
//! the palette and describes itself to the tree of UI Automation (role, name, state), so that a
//! reader of the screen announces the same things that the eye reads.

use eframe::egui::{
    self, Color32, CursorIcon, Rect, Role, Sense, TextEdit, WidgetInfo, pos2, vec2,
};

use super::draw::{Canvas, Run};
use super::shape::{self, bordered_cut, bordered_rect, fill_cut};
use super::theme::{self, CUT_X, CUT_Y, MOTION_FAST};
use crate::model::{LogLine, Tone};

pub(crate) use super::choices::{check, choice};

/// Kind of a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ButtonKind {
    /// The default action: gold.
    Primary,
    /// An edge of `control-edge` on graphite.
    Secondary,
    /// No border, soft text.
    Ghost,
}

/// Width that a button needs for its label.
pub(crate) fn button_width(c: &Canvas<'_>, label: &str, kind: ButtonKind, shield: bool) -> f32 {
    let runs = [Run::sans(label, 14.0, 600.0, c.pal.text_strong).tracking(5.0)];
    let text = c.measure(&runs, f32::INFINITY, 20.0).x;
    let padding = if kind == ButtonKind::Ghost {
        28.0
    } else {
        44.0
    };
    let glyph = if shield { 14.0 + 8.0 } else { 0.0 };
    let width = text + glyph + padding;
    if kind == ButtonKind::Ghost {
        width
    } else {
        width.max(104.0)
    }
}

/// A button of the footer or of a dialog; returns that it was pressed.
pub(crate) fn button(
    c: &mut Canvas<'_>,
    id: &str,
    rect: Rect,
    label: &str,
    kind: ButtonKind,
    shield: bool,
    enabled: bool,
) -> bool {
    let response = button_response(c, id, rect, label, enabled);
    let hover = c.ease((id, "hover"), enabled && response.hovered(), MOTION_FAST);
    let pressed = enabled && response.is_pointer_button_down_on();
    let shifted = if pressed {
        rect.translate(vec2(0.0, 1.0))
    } else {
        rect
    };
    let faded = if enabled { 1.0 } else { 0.4 };
    let label_color = button_face(c, shifted, kind, faded, hover);
    button_label(c, shifted, label, label_color, shield, faded);
    if c.live && c.ring && response.has_focus() {
        c.focus_ring(
            shifted,
            3.0,
            if kind == ButtonKind::Ghost {
                None
            } else {
                Some((CUT_X, CUT_Y))
            },
        );
    }
    enabled && c.live && response.clicked()
}

/// Interaction of a button, with its role, its state and its name for UI Automation.
fn button_response(
    c: &mut Canvas<'_>,
    id: &str,
    rect: Rect,
    label: &str,
    enabled: bool,
) -> egui::Response {
    let response = c.interact(
        id,
        rect,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled && c.live && response.hovered() {
        c.ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    response
}

/// Draws the face of a button of a kind, mixed toward its hover colours by `hover`; returns the
/// colour of its label.
fn button_face(c: &Canvas<'_>, shifted: Rect, kind: ButtonKind, faded: f32, hover: f32) -> Color32 {
    let pal = c.pal;
    let alpha = c.alpha;
    let col = move |color: Color32| dimmed(alpha, faded, color);
    let mix = |from: Color32, to: Color32| {
        Color32::from_rgb(
            lerp_u8(from.r(), to.r(), hover),
            lerp_u8(from.g(), to.g(), hover),
            lerp_u8(from.b(), to.b(), hover),
        )
    };
    match kind {
        ButtonKind::Primary => {
            fill_cut(
                &c.painter,
                shifted,
                CUT_X,
                CUT_Y,
                col(mix(pal.gold, pal.gold_hover)),
            );
            pal.on_gold
        }
        ButtonKind::Secondary => {
            bordered_cut(
                &c.painter,
                shifted,
                CUT_X,
                CUT_Y,
                col(pal.control_edge),
                col(mix(pal.graphite, pal.graphite_soft)),
                1.0,
            );
            pal.text_strong
        }
        ButtonKind::Ghost => {
            c.painter.rect_filled(
                shifted,
                0.0,
                col(mix(pal.graphite, pal.graphite_soft)).gamma_multiply(hover),
            );
            mix(pal.text_soft, pal.text_strong)
        }
    }
}

/// The label of a button, centred, with the shield before it when the action needs elevation.
fn button_label(
    c: &mut Canvas<'_>,
    shifted: Rect,
    label: &str,
    label_color: Color32,
    shield: bool,
    faded: f32,
) {
    let runs = [Run::sans(label, 14.0, 600.0, label_color).tracking(5.0)];
    let galley = c.galley(&runs, f32::INFINITY, 20.0);
    let glyph = if shield { 22.0 } else { 0.0 };
    let total = galley.size().x + glyph;
    let start = shifted.center().x - total / 2.0;
    if shield {
        shape::shield(
            &c.painter,
            pos2(start, shifted.center().y - 8.0),
            dimmed(c.alpha, faded, label_color),
        );
    }
    c.painter.galley(
        pos2(start + glyph, shifted.center().y - galley.size().y / 2.0),
        galley,
        Color32::WHITE,
    );
}

/// Colour of a part of a component: dimmed by `faded` and by the opacity `alpha` of the canvas.
pub(super) fn dimmed(alpha: f32, faded: f32, color: Color32) -> Color32 {
    if alpha >= 0.999 {
        color.gamma_multiply(faded)
    } else {
        color.gamma_multiply(alpha * faded)
    }
}

/// A value between two colour channels at `t` from 0 to 1.
pub(super) fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0)).round() as u8
}

/// A card: a surface of `graphite-soft` with a border of `line` that follows the cut.
pub(crate) fn card(c: &Canvas<'_>, rect: Rect) {
    bordered_cut(
        &c.painter,
        rect,
        CUT_X,
        CUT_Y,
        c.col(c.pal.line),
        c.col(c.pal.graphite_soft),
        1.0,
    );
}

/// A chip of the welcome screen; returns its width.
pub(crate) fn chip(c: &mut Canvas<'_>, x: f32, y: f32, text: &str) -> f32 {
    let runs = [Run::mono(text, 12.0, 400.0, c.pal.text_soft)];
    let width = c.measure(&runs, f32::INFINITY, 16.0).x + 20.0 + 2.0;
    let rect = c.rect(x, y, width, 28.0);
    bordered_rect(
        &c.painter,
        rect,
        c.col(c.pal.line),
        c.col(c.pal.graphite),
        1.0,
    );
    c.text(x + 11.0, y + 6.0, width, &runs, 16.0);
    width
}

/// The field of a path: a border that is gold when the field has the focus and `alert` when the value is invalid.
/// Returns the response of the text edit.
pub(crate) fn path_field(
    c: &mut Canvas<'_>,
    id: &str,
    rect: Rect,
    value: &mut String,
    invalid: bool,
    label: &str,
) -> egui::Response {
    let pal = c.pal;
    let edit_id = c.ui.scope_id().with(id);
    let focused = c.ui.ctx().memory(|memory| memory.has_focus(edit_id));
    let border = if invalid {
        pal.alert
    } else if focused {
        pal.gold
    } else {
        pal.control_edge
    };
    bordered_rect(
        &c.painter,
        rect,
        c.col(border),
        c.col(pal.graphite_soft),
        1.0,
    );
    let inner = rect.shrink2(vec2(12.0, 0.0)).shrink2(vec2(0.0, 1.0));
    let mut response = None;
    if c.live {
        c.ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            let visuals = ui.visuals_mut();
            visuals.selection.bg_fill = pal.gold.gamma_multiply(0.35);
            visuals.selection.stroke = egui::Stroke::new(1.0, pal.text_strong);
            visuals.text_cursor.stroke = egui::Stroke::new(1.5, pal.gold);
            let edit = TextEdit::singleline(value)
                .id(edit_id)
                .font(theme::mono(13.0))
                .text_color(pal.text_strong)
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .align(egui::Align2::LEFT_CENTER)
                .desired_width(inner.width());
            let output = ui.add_sized(inner.size(), edit);
            output.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, label));
            response = Some(output);
        });
    }
    response.unwrap_or_else(|| c.interact(id, rect, Sense::hover()))
}

/// The progress of 28 chevrons, with the value in percent for a reader of the screen.
pub(crate) fn progress_chevrons(c: &mut Canvas<'_>, x: f32, y: f32, fraction: f32, label: &str) {
    const COUNT: usize = 28;
    let pal = c.pal;
    let filled = (fraction.clamp(0.0, 1.0) * COUNT as f32).floor() as usize;
    for index in 0..COUNT {
        let color = if index < filled {
            pal.gold
        } else if index == filled && fraction < 1.0 {
            pal.silver
        } else {
            pal.line
        };
        shape::chevron_progress(
            &c.painter,
            c.point(x + index as f32 * 17.0, y),
            c.col(color),
        );
    }
    let rect = c.rect(x, y, COUNT as f32 * 14.0 + (COUNT as f32 - 1.0) * 3.0, 22.0);
    if c.live {
        let response =
            c.ui.interact(rect, c.ui.scope_id().with("progress"), Sense::hover());
        let percent = (fraction * 100.0).round();
        response.widget_info(|| {
            let mut info = WidgetInfo::new(Role::ProgressIndicator);
            info.label = Some(label.to_string());
            info.value = Some(f64::from(percent));
            info
        });
    }
}

/// The log: Geist Mono on `black-deep`, at most 8 lines, the newest at the bottom. Returns nothing; the lines are
/// the entries of the run.
pub(crate) fn log_view(c: &mut Canvas<'_>, rect: Rect, lines: &[LogLine], fixed_height: bool) {
    let pal = c.pal;
    bordered_rect(
        &c.painter,
        rect,
        c.col(pal.line),
        c.col(pal.black_deep),
        1.0,
    );
    let rows = if fixed_height { 8 } else { 64 };
    let start = lines.len().saturating_sub(rows);
    let visible = &lines[start..];
    let x = rect.min.x - c.origin.x + 14.0;
    let width = rect.width() - 28.0;
    let top = rect.min.y - c.origin.y - c.dy + 12.0;
    let bottom = rect.max.y - c.origin.y - c.dy - 12.0;
    let mut y = if fixed_height {
        bottom - visible.len() as f32 * 19.0
    } else {
        top
    };
    for line in visible {
        let runs = log_runs(line, &pal);
        if fixed_height {
            let galley = c.galley(&runs, f32::INFINITY, 19.0);
            c.painter.with_clip_rect(rect.shrink(1.0)).galley(
                c.point(x, y),
                galley,
                Color32::WHITE,
            );
            y += 19.0;
        } else {
            y += c.text(x, y, width, &runs, 19.0);
        }
    }
    if c.live {
        let response =
            c.ui.interact(rect, c.ui.scope_id().with("log"), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, "Log"));
        c.ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_live(egui::accesskit::Live::Polite)
        });
    }
}

/// The runs of a line of the log, in the syntax of the terminal of `nurt`.
pub(crate) fn log_runs(line: &LogLine, pal: &super::theme::Palette) -> Vec<Run> {
    match line {
        LogLine::Command { name, arg } => {
            let mut runs = vec![
                Run::mono("nurt", 12.0, 400.0, pal.gold),
                Run::mono("> ", 12.0, 400.0, pal.text_soft),
                Run::mono(name.clone(), 12.0, 700.0, pal.gold),
            ];
            if !arg.is_empty() {
                runs.push(Run::mono(" ", 12.0, 400.0, pal.text_soft));
                runs.push(Run::mono(format!("\"{arg}\""), 12.0, 400.0, pal.cyan));
            }
            runs
        }
        LogLine::Answer { text, tone } => {
            let color = match tone {
                Tone::Plain => pal.text_soft,
                Tone::Ok => pal.silver,
                Tone::Alert => pal.alert,
            };
            vec![Run::mono(format!("  {text}"), 12.0, 400.0, color)]
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
