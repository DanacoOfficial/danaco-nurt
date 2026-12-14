// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/choices.rs
// Responsibility:   Choices and checks of the design: the radio button drawn as a card and the check with its title, text and tag.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Choices and checks (section 6 of `design/installer/installer.md`).
//!
//! Both describe themselves to the tree of UI Automation with their role, name and state.

use eframe::egui::{Align2, Color32, CursorIcon, Rect, Response, Role, Sense, WidgetInfo, vec2};

use super::draw::{Canvas, Run};
use super::shape::{self, bordered_cut, bordered_rect, fill_cut};
use super::theme::{CUT_X, CUT_Y, MOTION_FAST};
use super::widgets::{dimmed, lerp_u8};

/// A choice (a radio button drawn as a card); returns that it was pressed.
pub(crate) fn choice(
    c: &mut Canvas<'_>,
    id: &str,
    rect: Rect,
    title: &str,
    text: &str,
    tag: &str,
    selected: bool,
    enabled: bool,
) -> Response2 {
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
    response.widget_info(|| {
        WidgetInfo::selected(
            Role::RadioButton,
            enabled,
            selected,
            format!("{title}. {text}"),
        )
    });
    let hover = c.ease((id, "hover"), enabled && response.hovered(), MOTION_FAST);
    let pal = c.pal;
    let faded = if enabled { 1.0 } else { 0.45 };
    let alpha = c.alpha;
    let col = move |color: Color32| dimmed(alpha, faded, color);
    let border = if selected { pal.gold } else { pal.control_edge };
    let inner = Color32::from_rgb(
        lerp_u8(pal.graphite_soft.r(), pal.choice_hover.r(), hover),
        lerp_u8(pal.graphite_soft.g(), pal.choice_hover.g(), hover),
        lerp_u8(pal.graphite_soft.b(), pal.choice_hover.b(), hover),
    );
    bordered_cut(&c.painter, rect, CUT_X, CUT_Y, col(border), col(inner), 1.0);
    shape::chevron_marker(&c.painter, rect.min + vec2(17.0, 15.0), col(border));
    choice_texts(c, rect, title, text, tag, faded);
    if c.live && c.ring && response.has_focus() {
        c.focus_ring(rect, 3.0, Some((CUT_X, CUT_Y)));
    }
    Response2 {
        clicked: enabled && c.live && response.clicked(),
        focused: response.has_focus(),
    }
}

/// The title, the text and the tag of a choice; the tag stands at the right of the title.
fn choice_texts(c: &mut Canvas<'_>, rect: Rect, title: &str, text: &str, tag: &str, faded: f32) {
    let pal = c.pal;
    let width = rect.width() - 17.0 - 18.0 - 14.0 - 16.0 - 8.0;
    let tag_width = if tag.is_empty() {
        0.0
    } else {
        c.measure(
            &[Run::mono(tag, 11.0, 400.0, pal.text_muted)],
            f32::INFINITY,
            16.0,
        )
        .x + 12.0
    };
    let text_x = rect.min.x - c.origin.x + 17.0 + 18.0 + 14.0;
    let top = rect.min.y - c.origin.y - c.dy;
    let title_runs = [Run::sans(title, 15.0, 600.0, pal.text_strong)];
    let body_runs = [Run::sans(text, 13.0, 400.0, pal.text_soft)];
    let mut dummy = 0.0;
    c.text_dim(
        text_x,
        top + 15.0,
        width - tag_width,
        &title_runs,
        22.0,
        faded,
        &mut dummy,
    );
    c.text_dim(
        text_x,
        top + 15.0 + 22.0 + 2.0,
        width - tag_width,
        &body_runs,
        19.0,
        faded,
        &mut dummy,
    );
    if !tag.is_empty() {
        c.text_at(
            Align2::RIGHT_TOP,
            rect.max.x - c.origin.x - 16.0 - 1.0,
            top + 15.0 + 3.0,
            &[Run::mono(tag, 11.0, 400.0, pal.text_muted)],
            16.0,
        );
    }
}

/// Result of a choice.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Response2 {
    /// The choice was pressed.
    pub(crate) clicked: bool,
    /// The choice has the keyboard focus.
    pub(crate) focused: bool,
}

impl Canvas<'_> {
    /// Draws a paragraph that is dimmed by `factor`; returns the height in `height`.
    pub(crate) fn text_dim(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        runs: &[Run],
        line_height: f32,
        factor: f32,
        height: &mut f32,
    ) {
        if (factor - 1.0).abs() < 1e-3 {
            *height = self.text(x, y, width, runs, line_height);
            return;
        }
        let dimmed: Vec<Run> = runs
            .iter()
            .map(|run| Run {
                color: run.color.gamma_multiply(factor),
                ..run.clone()
            })
            .collect();
        *height = self.text(x, y, width, &dimmed, line_height);
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "the position, the label and the state of a check are separate values of the design"
)]
/// A check; the box is at `(x, y)` of the design and the text goes to its right. Returns the height of the
/// row and whether it was pressed.
pub(crate) fn check(
    c: &mut Canvas<'_>,
    id: &str,
    x: f32,
    y: f32,
    width: f32,
    title: &str,
    new: bool,
    text: &str,
    checked: bool,
    enabled: bool,
) -> (f32, bool) {
    let pal = c.pal;
    let text_width = width - 32.0;
    let title_runs = [Run::sans(title, 15.0, 400.0, pal.text_strong)];
    let body_runs = [Run::sans(text, 13.0, 400.0, pal.text_muted)];
    let title_height = c.measure(&title_runs, text_width, 22.0).y;
    let body_height = if text.is_empty() {
        0.0
    } else {
        c.measure(&body_runs, text_width, 19.0).y
    };
    let height = 20.0 + title_height + body_height;
    let rect = c.rect(x, y, width, height);
    let response = check_response(c, id, rect, title, text, checked, enabled);
    let faded = if enabled { 1.0 } else { 0.55 };
    let box_rect = c.rect(x, y + 11.0, 20.0, 20.0);
    check_box(c, box_rect, checked, faded);
    let mut used = 0.0;
    c.text_dim(
        x + 32.0,
        y + 10.0,
        text_width,
        &title_runs,
        22.0,
        faded,
        &mut used,
    );
    if new {
        new_tag(c, x, y, &title_runs, faded);
    }
    if !text.is_empty() {
        c.text_dim(
            x + 32.0,
            y + 10.0 + title_height,
            text_width,
            &body_runs,
            19.0,
            faded,
            &mut used,
        );
    }
    if c.live && c.ring && response.has_focus() {
        c.focus_ring(rect, 2.0, None);
    }
    (height, enabled && c.live && response.clicked())
}

/// Interaction of a check, with its role, its state and its name for UI Automation.
fn check_response(
    c: &mut Canvas<'_>,
    id: &str,
    rect: Rect,
    title: &str,
    text: &str,
    checked: bool,
    enabled: bool,
) -> Response {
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
    response.widget_info(|| {
        WidgetInfo::selected(
            Role::CheckBox,
            enabled,
            checked,
            if text.is_empty() {
                title.to_string()
            } else {
                format!("{title}. {text}")
            },
        )
    });
    response
}

/// The box of a check: gold with a tick when it is checked.
fn check_box(c: &Canvas<'_>, box_rect: Rect, checked: bool, faded: f32) {
    let pal = c.pal;
    let alpha = c.alpha;
    let col = move |color: Color32| dimmed(alpha, faded, color);
    let fill = if checked { pal.gold } else { pal.control_edge };
    fill_cut(&c.painter, box_rect, 6.0, 4.5, col(fill));
    fill_cut(
        &c.painter,
        box_rect.shrink(1.0),
        5.0,
        3.75,
        col(if checked { pal.gold } else { pal.graphite }),
    );
    if checked {
        shape::tick(&c.painter, box_rect.min + vec2(4.0, 4.0), col(pal.on_gold));
    }
}

/// The tag NEW after the title of a check.
fn new_tag(c: &mut Canvas<'_>, x: f32, y: f32, title_runs: &[Run], faded: f32) {
    let pal = c.pal;
    let alpha = c.alpha;
    let col = move |color: Color32| dimmed(alpha, faded, color);
    let new_runs = [Run::mono("NEW", 10.0, 400.0, pal.gold).tracking(60.0)];
    let title_w = c.measure(title_runs, f32::INFINITY, 22.0).x;
    let tag_w = c.measure(&new_runs, f32::INFINITY, 14.0).x + 12.0;
    let tag = c.rect(x + 32.0 + title_w + 8.0, y + 10.0 + 4.0, tag_w, 14.0);
    bordered_rect(
        &c.painter,
        tag,
        col(pal.gold_deep),
        col(pal.graphite_soft),
        1.0,
    );
    c.text_at(
        Align2::CENTER_CENTER,
        tag.center().x - c.origin.x,
        tag.center().y - c.origin.y - c.dy,
        &new_runs.map(|run| Run {
            color: run.color.gamma_multiply(faded),
            ..run
        }),
        12.0,
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
