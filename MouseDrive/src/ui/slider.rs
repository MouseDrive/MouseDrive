#![deny(unsafe_code)]

//! A slider that does not jump when grabbed and takes the keyboard, the wheel and screen readers.

use eframe::egui::accesskit::{Action, ActionData};
use eframe::egui::emath::smart_aim::best_in_range_f64;
use eframe::egui::{
    Color32, Event, EventFilter, Id, Key, MouseWheelUnit, Rect, Response, Sense, Shape, Stroke, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};

use super::param::{PAGE_STEPS, Param};
use super::theme;

pub const HANDLE_RADIUS: f32 = 8.0;
const RAIL_HEIGHT: f32 = 3.0;
const DEFAULT_MARK: Vec2 = vec2(2.0, 10.0);
/// Pressing this close to the handle takes hold of it instead of moving it.
const GRAB_RADIUS: f32 = 10.0;
/// A wheel that was scrolling the page keeps doing so until it rests this long.
const WHEEL_REST_S: f64 = 0.3;
/// The page must not glide on after the wheel has stepped a value.
const WHEEL_GLIDE_S: f64 = 0.5;
const TOUCHPAD_POINTS_PER_STEP: f32 = 30.0;

#[derive(Clone, Copy)]
struct Grab {
    offset: f32,
    from_x: f32,
    moving: bool,
}

#[derive(Clone, Copy)]
struct Wheel {
    page_at: f64,
    stepped_at: f64,
    rest: f32,
}

impl Default for Wheel {
    fn default() -> Self {
        Self {
            page_at: f64::NEG_INFINITY,
            stepped_at: f64::NEG_INFINITY,
            rest: 0.0,
        }
    }
}

/// `row` is the area in which the wheel steps the value while the slider is selected.
pub fn slider(ui: &Ui, rect: Rect, row: Rect, id: Id, p: &Param, value: &mut f64) -> Response {
    let mut response = ui.interact(rect, id, Sense::click_and_drag());
    let before = *value;
    let rail = Rect::from_center_size(
        rect.center(),
        vec2(rect.width() - 2.0 * HANDLE_RADIUS, RAIL_HEIGHT),
    );
    if response.double_clicked() {
        *value = p.default;
    } else {
        drag(ui, &response, rail, p, value);
    }
    if response.has_focus() {
        keys(ui, id, p, value);
        wheel(ui, id, row, p, value);
    }
    screen_reader(ui, id, p, value);
    if *value != before {
        response.mark_changed();
    }
    describe(ui, &response, p, *value);
    if ui.is_rect_visible(rect) {
        paint(ui, &response, rail, p, *value);
    }
    response
}

fn drag(ui: &Ui, response: &Response, rail: Rect, p: &Param, value: &mut f64) {
    let (pressed, down) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
    if !down || !response.is_pointer_button_down_on() {
        return;
    }
    let Some(pointer) = response.interact_pointer_pos() else {
        return;
    };
    let grab = if pressed {
        response.request_focus();
        let handle_x = rail.left() + rail.width() * p.fraction(*value) as f32;
        let offset = pointer.x - handle_x;
        let held = offset.abs() <= GRAB_RADIUS;
        Some(Grab {
            offset: if held { offset } else { 0.0 },
            from_x: pointer.x,
            moving: !held,
        })
    } else {
        ui.data(|d| d.get_temp::<Grab>(response.id))
    };
    let Some(grab) = grab else {
        return;
    };
    let moving = grab.moving || (pointer.x - grab.from_x).abs() >= 1.0;
    ui.data_mut(|d| d.insert_temp(response.id, Grab { moving, ..grab }));
    if !moving {
        return;
    }
    // Any value within the pixel is as good as another, so take the roundest one.
    let half_pixel = 0.5 / ui.pixels_per_point();
    let at = |x: f32| p.at_fraction(f64::from((x - rail.left()) / rail.width()));
    let x = pointer.x - grab.offset;
    let aimed = best_in_range_f64(at(x - half_pixel), at(x + half_pixel));
    *value = p.snapped(aimed, p.fine);
}

fn keys(ui: &Ui, id: Id, p: &Param, value: &mut f64) {
    let filter = EventFilter {
        horizontal_arrows: true,
        ..Default::default()
    };
    ui.memory_mut(|m| m.set_focus_lock_filter(id, filter));
    let pressed: Vec<(Key, bool)> = ui.input(|i| {
        i.events
            .iter()
            .filter_map(|event| match event {
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if !modifiers.command && !modifiers.ctrl && !modifiers.alt => {
                    Some((*key, modifiers.shift))
                }
                _ => None,
            })
            .collect()
    });
    for (key, shift) in pressed {
        let step = if shift { p.fine } else { p.step };
        *value = match key {
            Key::ArrowRight => p.snapped(*value + step, step),
            Key::ArrowLeft => p.snapped(*value - step, step),
            Key::PageUp => p.snapped(*value + PAGE_STEPS * p.step, p.step),
            Key::PageDown => p.snapped(*value - PAGE_STEPS * p.step, p.step),
            Key::Delete => p.default,
            _ => continue,
        };
    }
}

fn wheel(ui: &Ui, id: Id, row: Rect, p: &Param, value: &mut f64) {
    let (turned, shift, now) = ui.input(|i| {
        let turned: Vec<f32> = i.events.iter().filter_map(wheel_turn).collect();
        (turned, i.modifiers.shift, i.time)
    });
    let mut state: Wheel = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    if !ui.rect_contains_pointer(row) || now - state.page_at < WHEEL_REST_S {
        if !turned.is_empty() {
            let page = Wheel {
                page_at: now,
                ..Wheel::default()
            };
            ui.data_mut(|d| d.insert_temp(id, page));
        }
        return;
    }
    if !turned.is_empty() {
        let total = state.rest + turned.iter().sum::<f32>();
        let steps = total.trunc();
        let step = if shift { p.fine } else { p.step };
        if steps != 0.0 {
            *value = p.snapped(*value + f64::from(steps) * step, step);
        }
        state = Wheel {
            stepped_at: now,
            rest: total - steps,
            ..state
        };
        ui.data_mut(|d| d.insert_temp(id, state));
    }
    if now - state.stepped_at < WHEEL_GLIDE_S {
        ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
    }
}

/// Steps asked for by one wheel event; zooming with Ctrl is not one of them.
fn wheel_turn(event: &Event) -> Option<f32> {
    match event {
        Event::MouseWheel {
            unit,
            delta,
            modifiers,
            ..
        } if !modifiers.command && !modifiers.ctrl => {
            let along = if delta.y == 0.0 { delta.x } else { delta.y };
            Some(match unit {
                MouseWheelUnit::Point => along / TOUCHPAD_POINTS_PER_STEP,
                MouseWheelUnit::Line | MouseWheelUnit::Page => along,
            })
        }
        _ => None,
    }
}

fn screen_reader(ui: &Ui, id: Id, p: &Param, value: &mut f64) {
    let (steps, wanted) = ui.input(|i| {
        let count = |action| i.num_accesskit_action_requests(id, action) as f64;
        let wanted = i
            .accesskit_action_requests(id, Action::SetValue)
            .filter_map(|request| match request.data {
                Some(ActionData::NumericValue(v)) if v.is_finite() => Some(v),
                _ => None,
            })
            .last();
        (count(Action::Increment) - count(Action::Decrement), wanted)
    });
    if steps != 0.0 {
        *value = p.snapped(*value + steps * p.step, p.step);
    }
    if let Some(v) = wanted {
        *value = p.shown(v);
    }
}

fn describe(ui: &Ui, response: &Response, p: &Param, value: f64) {
    response.widget_info(|| WidgetInfo::slider(ui.is_enabled(), value, p.label));
    ui.ctx().accesskit_node_builder(response.id, |node| {
        let (min, max) = (*p.range.start(), *p.range.end());
        node.set_min_numeric_value(min);
        node.set_max_numeric_value(max);
        node.set_numeric_value_step(p.step);
        node.add_action(Action::SetValue);
        if value < max {
            node.add_action(Action::Increment);
        }
        if value > min {
            node.add_action(Action::Decrement);
        }
    });
}

fn paint(ui: &Ui, response: &Response, rail: Rect, p: &Param, value: f64) {
    let x = |v: f64| rail.left() + rail.width() * p.fraction(v) as f32;
    let painter = ui.painter();
    let radius = RAIL_HEIGHT * 0.5;
    painter.rect_filled(rail, radius, theme::OUTLINE);
    let filled = Rect::from_min_max(rail.min, pos2(x(value), rail.bottom()));
    painter.rect_filled(filled, radius, theme::ACCENT);
    let mark = Rect::from_center_size(pos2(x(p.default), rail.center().y), DEFAULT_MARK);
    painter.rect_filled(mark, 1.0, theme::MUTED);
    let fill: Color32 = if response.has_focus() {
        theme::ACCENT
    } else if response.hovered() {
        theme::BORDER
    } else {
        theme::ELEVATED
    };
    painter.add(Shape::Circle(eframe::egui::epaint::CircleShape {
        center: pos2(x(value), rail.center().y),
        radius: HANDLE_RADIUS - 0.75,
        fill,
        stroke: Stroke::new(1.5, theme::TEXT),
    }));
}
