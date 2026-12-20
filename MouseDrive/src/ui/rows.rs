#![deny(unsafe_code)]

//! One row per setting, always in the same columns: label, control, value, way back.

use std::f32::consts::TAU;
use std::sync::Arc;

use eframe::egui::layers::ShapeIdx;
use eframe::egui::{
    Align, Atom, ComboBox, DragValue, FontSelection, Galley, Id, Key, Label, Layout, Painter, Pos2,
    Rect, Response, RichText, Role, Sense, Shape, Stroke, StrokeKind, TextWrapMode, Ui, UiBuilder,
    WidgetInfo, WidgetText, pos2, vec2,
};

use super::param::Param;
use super::slider::{HANDLE_RADIUS, slider};
use super::theme;
use super::widgets::Cx;
use crate::lang::fill;

pub const ROW_HEIGHT: f32 = 40.0;
const LABEL_WIDTH: f32 = 216.0;
const VALUE_WIDTH: f32 = 92.0;
const RESET_SIZE: f32 = 32.0;
const GAP: f32 = 12.0;
/// Keeps the handle clear of the value box when the slider is at its end.
const VALUE_GAP: f32 = 22.0;
const FIELD_HEIGHT: f32 = 30.0;
/// Below this the control moves under its label.
const ONE_LINE_ROOM: f32 = 560.0;
const STACKED_CONTROL: f32 = 28.0;
/// The highlight reaches past the text so that the row does not look cramped.
const HIGHLIGHT_LEFT: f32 = 12.0;
const HIGHLIGHT_RIGHT: f32 = 4.0;
const LIST_WIDTH: f32 = 220.0;
const SEGMENT_HEIGHT: f32 = 32.0;
const SEGMENT_PADDING: f32 = 11.0;
const SEGMENT_TEXT: f32 = 14.0;
const SEGMENT_INSET: f32 = 2.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RowState {
    pub changed: bool,
    /// The row holds the keyboard focus.
    pub selected: bool,
}

/// How far a control starts from the left edge of a row this wide.
pub fn control_indent(width: f32) -> f32 {
    if width >= ONE_LINE_ROOM {
        LABEL_WIDTH + GAP
    } else {
        0.0
    }
}

struct Cells {
    row: Rect,
    label: Rect,
    control: Rect,
    value: Rect,
    reset: Rect,
    one_line: bool,
}

impl Cells {
    /// `tall` moves the control under the label when the row is too narrow for both.
    fn allocate(ui: &mut Ui, tall: bool) -> Self {
        let width = ui.available_width();
        let one_line = width >= ONE_LINE_ROOM;
        let stacked = tall && !one_line;
        let height = ROW_HEIGHT + if stacked { STACKED_CONTROL } else { 0.0 };
        let (row, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let line = |left: f32, right: f32| {
            Rect::from_x_y_ranges(left..=right, row.top()..=row.top() + ROW_HEIGHT)
        };
        let reset = line(row.right() - RESET_SIZE, row.right());
        let value = line(reset.left() - GAP - VALUE_WIDTH, reset.left() - GAP);
        let label_right = if one_line {
            row.left() + LABEL_WIDTH
        } else {
            value.left() - GAP
        };
        let control = if one_line {
            line(label_right + GAP, value.left() - VALUE_GAP)
        } else if stacked {
            let top = row.top() + ROW_HEIGHT - 4.0;
            Rect::from_x_y_ranges(row.left()..=value.right(), top..=top + STACKED_CONTROL)
        } else {
            value
        };
        Self {
            row,
            label: line(row.left(), label_right),
            control,
            value,
            reset,
            one_line,
        }
    }

    /// Room for a control that needs no value next to it.
    fn wide(&self) -> Rect {
        if self.one_line {
            self.control.union(self.value)
        } else {
            self.control
        }
    }

    /// A lone control sits under the other controls, or at the right edge in a narrow window.
    fn lone_layout(&self) -> Layout {
        if self.one_line {
            Layout::left_to_right(Align::Center)
        } else {
            Layout::right_to_left(Align::Center)
        }
    }
}

/// The parts every row shares: highlight, label, and a click anywhere that selects the row.
struct Row {
    cells: Cells,
    id: Id,
    highlight: ShapeIdx,
    label: Response,
    area: Response,
}

impl Row {
    fn begin(ui: &mut Ui, (label, tip): (&str, &str), tall: bool) -> Self {
        let cells = Cells::allocate(ui, tall);
        let id = ui.make_persistent_id(label);
        let highlight = ui.painter().add(Shape::Noop);
        let area = ui.interact(cells.row, id.with("row"), Sense::CLICK);
        let text = Label::new(label)
            .wrap_mode(TextWrapMode::Truncate)
            .selectable(false);
        let label = child(ui, cells.label, Layout::left_to_right(Align::Center)).add(text);
        Self {
            cells,
            id,
            highlight,
            label: with_tip(label, tip),
            area,
        }
    }

    fn reset(&self, ui: &Ui, cx: &Cx, differs: bool, default_text: &str) -> Option<Response> {
        let tip = fill(cx.s.tip_reset_default, &[("v", default_text)]);
        let size = vec2(RESET_SIZE, RESET_SIZE);
        let rect = Rect::from_center_size(self.cells.reset.center(), size);
        differs.then(|| icon_button(ui, rect, self.id.with("reset"), &tip, reset_icon))
    }

    /// Marks the row when one of its parts has the focus and brings it into view when it arrives.
    /// The mark outlives the focus of the window, so that the brake graph does not change its
    /// range each time the game comes to the front.
    fn end(self, ui: &Ui, parts: &[&Response]) -> bool {
        if parts.iter().any(|part| part.gained_focus()) && !ui.input(|i| i.pointer.any_down()) {
            ui.scroll_to_rect(self.cells.row, None);
        }
        let selected = ui.memory(|m| parts.iter().any(|part| m.has_focus(part.id)));
        if selected {
            let row = self.cells.row;
            let reach = Rect::from_min_max(
                pos2(row.left() - HIGHLIGHT_LEFT, row.top()),
                pos2(row.right() + HIGHLIGHT_RIGHT, row.bottom()),
            );
            let shape = Shape::rect_filled(reach, 8.0, theme::SURFACE);
            ui.painter().set(self.highlight, shape);
        }
        selected
    }
}

fn child(ui: &mut Ui, rect: Rect, layout: Layout) -> Ui {
    ui.new_child(UiBuilder::new().max_rect(rect).layout(layout))
}

fn with_tip(response: Response, tip: &str) -> Response {
    if tip.is_empty() {
        response
    } else {
        response.on_hover_text(tip)
    }
}

fn clicked(response: &Option<Response>) -> bool {
    response.as_ref().is_some_and(Response::clicked)
}

fn tooltip(cx: &Cx, p: &Param) -> String {
    let range = fill(
        cx.s.tip_range,
        &[
            ("min", &p.text(cx.lang, *p.range.start())),
            ("max", &p.text(cx.lang, *p.range.end())),
            ("default", &p.text(cx.lang, p.default)),
        ],
    );
    format!("{}\n\n{range}", p.tip)
}

pub fn param_row(ui: &mut Ui, cx: &Cx, p: &Param, value: &mut f64) -> RowState {
    let before = *value;
    let tip = tooltip(cx, p);
    let row = Row::begin(ui, (p.label, &tip), true);
    // The handle sticks out by its radius, so the rail itself lines up with the column.
    let area = row.cells.control.expand2(vec2(HANDLE_RADIUS, 0.0));
    let id = row.id.with("slider");
    let handle = slider(ui, area, row.cells.row, id, p, value)
        .labelled_by(row.label.id)
        .on_hover_text(&tip);
    let field = value_field(ui, cx, &row.cells, p, value)
        .labelled_by(row.label.id)
        .on_hover_text(&tip);
    let reset = row.reset(ui, cx, p.differs(*value), &p.text(cx.lang, p.default));
    if clicked(&reset) {
        *value = p.default;
    }
    // Typing a number and taking the default both leave the arrows on the slider.
    let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if row.area.clicked() || clicked(&reset) || entered {
        handle.request_focus();
    }
    let parts: Vec<&Response> = [&handle, &field].into_iter().chain(&reset).collect();
    let selected = row.end(ui, &parts);
    RowState {
        changed: *value != before,
        selected,
    }
}

pub fn param_row_i32(ui: &mut Ui, cx: &Cx, p: &Param, value: &mut i32) -> RowState {
    let mut v = f64::from(*value);
    let state = param_row(ui, cx, p, &mut v);
    if state.changed {
        *value = v.round() as i32;
    }
    state
}

/// The number with its unit; Enter takes what was typed and Escape brings the old one back.
fn value_field(ui: &mut Ui, cx: &Cx, cells: &Cells, p: &Param, value: &mut f64) -> Response {
    let rect = Rect::from_center_size(cells.value.center(), vec2(VALUE_WIDTH, FIELD_HEIGHT));
    let mut slot = child(ui, rect, Layout::right_to_left(Align::Center));
    field_style(&mut slot);
    let editing = slot.memory(|m| m.has_focus(slot.next_auto_id()));
    let word = p.word_for(*value).filter(|_| !editing).map(str::to_string);
    let (fmt, lang) = (p.fmt, cx.lang);
    let (before, after) = match word {
        Some(_) => ("", String::new()),
        None => fmt.affixes(lang),
    };
    let mut typed = *value;
    let field = DragValue::new(&mut typed)
        .range(p.range.clone())
        .speed(if editing { p.step } else { p.step * 0.2 })
        .update_while_editing(false)
        // The growing part comes first and pushes the number to the right.
        .prefix((Atom::grow(), before))
        .suffix(after)
        .min_size(rect.size())
        .custom_formatter(move |v, _| word.clone().unwrap_or_else(|| fmt.number(lang, v)))
        .custom_parser(move |text| fmt.parse(text));
    let response = slot.add(field);
    if response.changed() {
        *value = p.shown(typed);
    }
    response
}

fn field_style(ui: &mut Ui) {
    ui.spacing_mut().button_padding = vec2(9.0, 4.0);
    ui.spacing_mut().interact_size = vec2(VALUE_WIDTH, FIELD_HEIGHT);
}

pub fn check_row(
    ui: &mut Ui,
    cx: &Cx,
    (label, tip): (&str, &str),
    value: &mut bool,
    default: bool,
) -> RowState {
    let before = *value;
    let row = Row::begin(ui, (label, tip), false);
    let mut slot = child(ui, row.cells.control, row.cells.lone_layout());
    let switch = with_tip(
        toggle(&mut slot, value, label).labelled_by(row.label.id),
        tip,
    );
    if row.area.clicked() {
        *value = !*value;
        switch.request_focus();
    }
    let default_text = if default {
        cx.s.switch_on
    } else {
        cx.s.switch_off
    };
    let reset = row.reset(ui, cx, *value != default, default_text);
    if clicked(&reset) {
        *value = default;
        switch.request_focus();
    }
    let parts: Vec<&Response> = [&switch].into_iter().chain(&reset).collect();
    let selected = row.end(ui, &parts);
    RowState {
        changed: *value != before,
        selected,
    }
}

/// One segment per option, or a list when the segments do not fit. Options are (name, tip).
pub fn choice_row(
    ui: &mut Ui,
    cx: &Cx,
    (label, tip): (&str, &str),
    value: &mut i32,
    options: &[(&str, &str)],
    default: i32,
) -> RowState {
    let before = *value;
    let row = Row::begin(ui, (label, tip), true);
    let area = row.cells.wide();
    let mut slot = child(ui, area, Layout::left_to_right(Align::Center));
    let controls = if segments_width(&slot, options) <= area.width() {
        segments(&mut slot, value, options)
    } else {
        let names: Vec<(i32, &str)> = (0..).zip(options.iter().map(|(name, _)| *name)).collect();
        let list = dropdown(&mut slot, value, &names, area.width().min(LIST_WIDTH));
        vec![list.labelled_by(row.label.id)]
    };
    let name = usize::try_from(default)
        .ok()
        .and_then(|i| options.get(i))
        .map_or("?", |(name, _)| *name);
    let reset = row.reset(ui, cx, *value != default, name);
    if clicked(&reset) {
        *value = default;
    }
    let parts: Vec<&Response> = controls.iter().chain(&reset).collect();
    let selected = row.end(ui, &parts);
    RowState {
        changed: *value != before,
        selected,
    }
}

/// Segments that switch between the parts of a page, or a list when they do not fit.
pub fn tabs(ui: &mut Ui, index: &mut usize, names: &[&str]) {
    let mut value = *index as i32;
    let options: Vec<(&str, &str)> = names.iter().map(|name| (*name, "")).collect();
    if segments_width(ui, &options) <= ui.available_width() {
        segments(ui, &mut value, &options);
    } else {
        let options: Vec<(i32, &str)> = (0..).zip(names.iter().copied()).collect();
        dropdown(ui, &mut value, &options, LIST_WIDTH);
    }
    *index = usize::try_from(value).unwrap_or_default();
}

/// A choice from a list. Options are (value, name).
pub fn combo_row(
    ui: &mut Ui,
    cx: &Cx,
    (label, tip): (&str, &str),
    value: &mut i32,
    options: &[(i32, &str)],
    default: i32,
) -> RowState {
    let before = *value;
    let row = Row::begin(ui, (label, tip), true);
    let area = row.cells.wide();
    let mut slot = child(ui, area, Layout::left_to_right(Align::Center));
    let list = dropdown(&mut slot, value, options, area.width().min(LIST_WIDTH));
    let list = with_tip(list.labelled_by(row.label.id), tip);
    let reset = row.reset(ui, cx, *value != default, name_of(options, default));
    if clicked(&reset) {
        *value = default;
    }
    let parts: Vec<&Response> = [&list].into_iter().chain(&reset).collect();
    let selected = row.end(ui, &parts);
    RowState {
        changed: *value != before,
        selected,
    }
}

/// A labelled row whose control the caller draws. The label's response names that control.
pub fn custom_row<R>(
    ui: &mut Ui,
    (label, tip): (&str, &str),
    add: impl FnOnce(&mut Ui, &Response) -> R,
) -> R {
    let row = Row::begin(ui, (label, tip), true);
    let mut slot = child(ui, row.cells.wide(), Layout::left_to_right(Align::Center));
    add(&mut slot, &row.label)
}

/// A labelled row with only a value, in the value column; the caller draws it.
pub fn value_row<R>(
    ui: &mut Ui,
    (label, tip): (&str, &str),
    add: impl FnOnce(&mut Ui, &Response) -> R,
) -> R {
    let row = Row::begin(ui, (label, tip), false);
    let layout = Layout::right_to_left(Align::Center);
    let mut slot = child(ui, row.cells.wide(), layout);
    field_style(&mut slot);
    add(&mut slot, &row.label)
}

fn name_of<'a>(options: &[(i32, &'a str)], value: i32) -> &'a str {
    options
        .iter()
        .find(|(v, _)| *v == value)
        .map_or("?", |(_, name)| *name)
}

fn dropdown(ui: &mut Ui, value: &mut i32, options: &[(i32, &str)], width: f32) -> Response {
    ComboBox::from_id_salt("list")
        .selected_text(name_of(options, *value))
        .width(width)
        .truncate()
        .show_ui(ui, |ui| {
            for (v, name) in options {
                ui.selectable_value(value, *v, *name);
            }
        })
        .response
}

fn segment_text(ui: &Ui, name: &str) -> Arc<Galley> {
    WidgetText::from(RichText::new(name).size(SEGMENT_TEXT)).into_galley(
        ui,
        Some(TextWrapMode::Extend),
        f32::INFINITY,
        FontSelection::Default,
    )
}

fn segment_width(text: &Galley) -> f32 {
    (text.size().x + 2.0 * SEGMENT_PADDING).ceil()
}

fn segments_width(ui: &Ui, options: &[(&str, &str)]) -> f32 {
    let names: f32 = options
        .iter()
        .map(|(name, _)| segment_width(&segment_text(ui, name)))
        .sum();
    names + 2.0 * SEGMENT_INSET
}

fn segments(ui: &mut Ui, value: &mut i32, options: &[(&str, &str)]) -> Vec<Response> {
    let size = vec2(segments_width(ui, options), SEGMENT_HEIGHT);
    let (frame, _) = ui.allocate_exact_size(size, Sense::hover());
    let edge = Stroke::new(1.0, theme::OUTLINE);
    ui.painter()
        .rect_stroke(frame, 8.0, edge, StrokeKind::Inside);
    let mut left = frame.left() + SEGMENT_INSET;
    let mut responses = Vec::with_capacity(options.len());
    for (v, (name, tip)) in (0..).zip(options) {
        let text = segment_text(ui, name);
        let width = segment_width(&text);
        let rect = Rect::from_min_size(
            pos2(left, frame.top() + SEGMENT_INSET),
            vec2(width, SEGMENT_HEIGHT - 2.0 * SEGMENT_INSET),
        );
        left += width;
        responses.push(segment(ui, rect, v, value, (*name, *tip), text));
    }
    responses
}

fn segment(
    ui: &Ui,
    rect: Rect,
    v: i32,
    value: &mut i32,
    (name, tip): (&str, &str),
    text: Arc<Galley>,
) -> Response {
    let response = ui.interact(rect, ui.scope_id().with(("segment", v)), Sense::click());
    if response.clicked() {
        *value = v;
    }
    let on = *value == v;
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), on, name));
    let p = ui.painter();
    if on {
        p.rect_filled(rect, 6.0, theme::SELECTED);
    }
    if on || response.has_focus() {
        let width = if response.has_focus() { 2.0 } else { 1.0 };
        let ring = Stroke::new(width, theme::ACCENT);
        p.rect_stroke(rect, 6.0, ring, StrokeKind::Inside);
    }
    let ink = if on || response.hovered() || response.has_focus() {
        theme::TEXT
    } else {
        theme::MUTED
    };
    p.galley_with_override_text_color(rect.center() - text.size() * 0.5, text, ink);
    with_tip(response, tip)
}

pub fn toggle(ui: &mut Ui, value: &mut bool, label: &str) -> Response {
    let (area, mut response) = ui.allocate_exact_size(vec2(42., 32.), Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *value, label));
    let t = ui.ctx().animate_bool(response.id, *value);
    let rail = Rect::from_center_size(area.center(), vec2(42., 24.));
    let (fill, knob) = if *value {
        (theme::ACCENT, theme::BACKGROUND)
    } else {
        (theme::ELEVATED, theme::TEXT)
    };
    let p = ui.painter();
    p.rect_filled(rail, 12., fill);
    if !*value {
        let edge = Stroke::new(1., theme::OUTLINE);
        p.rect_stroke(rail, 12., edge, StrokeKind::Inside);
    }
    if response.hovered() || response.has_focus() {
        let ring = Stroke::new(1.5, theme::TEXT);
        p.rect_stroke(rail.expand(2.), 14., ring, StrokeKind::Outside);
    }
    let center = pos2(rail.left() + 12. + t * 18., rail.center().y);
    p.circle_filled(center, 8., knob);
    response
}

/// A quiet button with a drawn icon; `name` is its tooltip and what a screen reader says.
pub fn icon_button(
    ui: &Ui,
    rect: Rect,
    id: Id,
    name: &str,
    icon: fn(&Painter, Pos2, Stroke),
) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), name));
    let lit = response.hovered() || response.has_focus();
    let p = ui.painter();
    if lit {
        p.rect_filled(rect, 8.0, theme::ELEVATED);
    }
    if response.has_focus() {
        let ring = Stroke::new(1.5, theme::ACCENT);
        p.rect_stroke(rect, 8.0, ring, StrokeKind::Inside);
    }
    let ink = if lit { theme::TEXT } else { theme::MUTED };
    icon(p, rect.center(), Stroke::new(1.6, ink));
    response.on_hover_text(name)
}

/// An open circle with an arrow back to where it started.
fn reset_icon(p: &Painter, center: Pos2, stroke: Stroke) {
    let (from, turn) = (-0.443 * TAU, 0.912 * TAU);
    let circle = (0..=24)
        .map(|i| {
            let a = from + turn * i as f32 / 24.0;
            center + 5.2 * vec2(a.cos(), a.sin())
        })
        .collect();
    let at = |x: f32, y: f32| center + vec2(x, y);
    let arrow = vec![at(-5.0, -5.4), at(-5.0, -1.6), at(-1.2, -1.6)];
    p.add(Shape::line(circle, stroke));
    p.add(Shape::line(arrow, stroke));
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Context, Event, Key, Modifiers, RawInput};

    #[test]
    fn switch_accepts_keyboard_activation_and_reports_the_change() {
        let ctx = Context::default();
        let mut value = false;
        for press in [false, true] {
            let mut input = RawInput::default();
            if press {
                input.events.push(Event::Key {
                    key: Key::Space,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                });
            }
            let mut changed = false;
            let mut frame = ctx.run_ui(input, |ui| {
                let response = toggle(ui, &mut value, "Switch");
                if !press {
                    response.request_focus();
                }
                changed |= response.changed();
            });
            frame.textures_delta.clear();
            assert_eq!(changed, press);
            assert_eq!(value, press);
        }
    }
}
