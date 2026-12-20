#![deny(unsafe_code)]

//! What surrounds the rows of a page: its title, group names, folded groups and notes.

use std::f32::consts::TAU;
use std::sync::Arc;

use eframe::egui::collapsing_header::CollapsingState;
use eframe::egui::{
    Align, Align2, Button, Color32, FontId, Label, Layout, Response, RichText, Role, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use super::rows::{ROW_HEIGHT, control_indent};
use super::theme;
use super::widgets::Cx;
use crate::lang::fill;

/// Rows stop growing here so that a value stays close to its label.
pub const MAX_WIDTH: f32 = 924.0;
const FOLD_INDENT: f32 = 20.0;
const SMALL_TEXT: f32 = 13.0;
const BLOCK_SPACE: f32 = 12.0;
const BLOCK_GAPS: Vec2 = vec2(10.0, 8.0);
const FOLD_SPACE: f32 = 8.0;

/// The title, and a way to reset the page while something on it was changed.
pub fn head(ui: &mut Ui, title: &str, tip: &str, reset: Option<&str>) -> bool {
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
    let clicked = ui
        .allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
            let clicked = reset.is_some_and(|label| quiet_button(ui, label).clicked());
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let text = RichText::new(title).heading().color(theme::TEXT);
                let title = ui.add(Label::new(text).truncate());
                if !tip.is_empty() {
                    title.on_hover_text(tip);
                }
            });
            clicked
        })
        .inner;
    ui.add_space(6.0);
    clicked
}

/// A button for the less common choice: it only gets a surface under the pointer.
pub fn quiet_button(ui: &mut Ui, label: &str) -> Response {
    quiet(ui, |ui| ui.add(Button::new(label)))
}

/// Draws the buttons added inside like `quiet_button`.
pub fn quiet<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let style = Arc::clone(ui.style());
    let visuals = ui.visuals_mut();
    visuals.override_text_color = None;
    visuals.widgets.open.fg_stroke.color = theme::TEXT;
    let resting = &mut visuals.widgets.inactive;
    resting.weak_bg_fill = Color32::TRANSPARENT;
    resting.bg_stroke = Stroke::NONE;
    resting.fg_stroke.color = theme::MUTED;
    let result = add(ui);
    ui.set_style(style);
    result
}

/// Rows of one group, without gaps between them.
pub fn rows(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        add(ui);
    });
}

/// Names the rows below it.
pub fn caption(ui: &mut Ui, text: &str) {
    ui.add_space(14.0);
    ui.label(RichText::new(text).size(SMALL_TEXT).color(theme::MUTED));
    ui.add_space(4.0);
}

/// Lines that belong to the row above, starting where its control starts.
pub fn under<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let indent = control_indent(ui.available_width());
    ui.horizontal_top(|ui| {
        ui.add_space(indent);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let result = ui.horizontal_wrapped(add).inner;
            ui.add_space(6.0);
            result
        })
        .inner
    })
    .inner
}

pub fn note(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let text = RichText::new(text).size(SMALL_TEXT).color(color);
    under(ui, |ui| ui.label(text))
}

/// A tall control. Its label stands in the label column, like the label of a row.
pub fn block<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let indent = control_indent(ui.available_width());
    let height = ui.spacing().interact_size.y;
    ui.add_space(BLOCK_SPACE);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let size = vec2(indent, height);
        ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_width(indent);
            ui.add(Label::new(label).extend());
        });
        if indent == 0.0 {
            ui.end_row();
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = BLOCK_GAPS;
            add(ui)
        })
        .inner
    })
    .inner
}

/// Rows that stay out of the way until asked for. `changed` tells how many of them are not at
/// their default, so that a changed setting is never hidden silently.
pub fn fold(
    ui: &mut Ui,
    cx: &Cx,
    (salt, title): (&str, &str),
    changed: usize,
    add: impl FnOnce(&mut Ui),
) {
    ui.add_space(FOLD_SPACE);
    let id = ui.make_persistent_id(salt);
    let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, false);
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), ROW_HEIGHT));
    let response = ui.interact(rect, id, Sense::click());
    if response.clicked() {
        state.toggle(ui);
    }
    let count = if changed > 0 {
        fill(cx.s.advanced_changed, &[("n", &changed.to_string())])
    } else {
        String::new()
    };
    response.widget_info(|| {
        let name = format!("{title} {count}");
        WidgetInfo::labeled(Role::DisclosureTriangle, ui.is_enabled(), name.trim_end())
    });
    let open = state.is_open();
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_expanded(open));
    paint_fold(ui, &response, (title, &count), state.openness(ui.ctx()));
    state.show_body_unindented(ui, add);
}

fn paint_fold(ui: &Ui, response: &Response, (title, count): (&str, &str), openness: f32) {
    let rect = response.rect;
    let p = ui.painter();
    if response.has_focus() {
        let ring = Stroke::new(1.5, theme::ACCENT);
        let around = rect.shrink2(vec2(-3.0, 4.0));
        p.rect_stroke(around, 8.0, ring, StrokeKind::Inside);
    }
    let ink = if response.hovered() || response.has_focus() {
        theme::ACCENT
    } else {
        theme::TEXT
    };
    // Points right while closed and down while open.
    let across = Vec2::angled((openness - 1.0) * TAU * 0.25);
    let down = Vec2::angled(openness * TAU * 0.25);
    let center = pos2(rect.left() + 6.0, rect.center().y);
    let triangle = [(-4.5, -2.5), (4.5, -2.5), (0.0, 3.0)]
        .map(|(x, y)| center + across * x + down * y)
        .to_vec();
    p.add(Shape::convex_polygon(triangle, ink, Stroke::NONE));
    let text = p.text(
        pos2(rect.left() + FOLD_INDENT, rect.center().y),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(15.0),
        ink,
    );
    p.text(
        pos2(text.right() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        count,
        FontId::proportional(SMALL_TEXT),
        theme::MUTED,
    );
}
