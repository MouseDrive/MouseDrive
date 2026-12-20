#![deny(unsafe_code)]

use eframe::egui::{
    Color32, Painter, Rangef, Rect, Response, RichText, Role, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, pos2, vec2,
};
use mousedrive::config::Config;
use mousedrive::keys::{KeyLabel, VK_LBUTTON, VK_RBUTTON, key_label};

use super::theme::{self, Palette, text_on};
use crate::lang::{Lang, Strings, fill};

#[derive(Clone, Copy)]
pub struct Cx {
    pub s: &'static Strings,
    pub lang: Lang,
    pub pal: Palette,
}

/// A readout in the connection strip, distinct from clickable controls.
pub fn chip(ui: &mut Ui, text: &str, dot: Option<Color32>) {
    if let Some(color) = dot {
        let (area, p) = ui.allocate_painter(vec2(8., 12.), Sense::hover());
        p.circle_filled(area.rect.center(), 3.5, color);
    }
    ui.label(RichText::new(text).size(13.).color(theme::MUTED));
}

pub fn status_badge(ui: &mut Ui, label: &str, color: Color32) -> Response {
    let (area, p) = ui.allocate_painter(vec2(8., 12.), Sense::hover());
    p.circle_filled(area.rect.center(), 4., color);
    ui.label(label)
}

pub fn keycap(ui: &mut Ui, label: &str, lit: Option<Color32>) -> Response {
    let bg = lit.unwrap_or(theme::RAIL);
    let text = ui.painter().layout_no_wrap(
        label.to_owned(),
        eframe::egui::FontId::monospace(13.),
        text_on(bg),
    );
    let (rect, response) =
        ui.allocate_exact_size(vec2((text.size().x + 14.).max(27.), 25.), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 5., bg);
    p.rect_stroke(
        rect,
        5.,
        Stroke::new(1., lit.unwrap_or(theme::BORDER)),
        StrokeKind::Inside,
    );
    p.galley(rect.center() - text.size() * 0.5, text, text_on(bg));
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, label));
    response
}

pub enum MouseButton {
    Left,
    Middle,
    Right,
}

pub fn mouse_icon(ui: &mut Ui, button: MouseButton, ink: Color32) {
    let (area, p) = ui.allocate_painter(vec2(15., 21.), Sense::hover());
    let rect = area.rect.shrink(0.5);
    p.rect_stroke(rect, 6., Stroke::new(1.4, ink), StrokeKind::Inside);
    let top = rect.top() + 2.75;
    let x = match button {
        MouseButton::Left => rect.left() + 2.4,
        MouseButton::Right => rect.right() - 6.4,
        MouseButton::Middle => {
            p.line_segment(
                [rect.center() - vec2(0., 5.), rect.center() - vec2(0., 1.)],
                Stroke::new(2.2, theme::ACCENT),
            );
            return;
        }
    };
    p.rect_filled(Rect::from_min_size(pos2(x, top), vec2(4., 5.5)), 2., ink);
}

pub(super) fn progress_info(label: &str, value: f64) -> WidgetInfo {
    let mut info = WidgetInfo::labeled(Role::ProgressIndicator, true, label);
    info.value = Some((value * 100.0).round());
    info
}

pub fn signed_pct(lang: Lang, value: f64) -> String {
    let shown = lang.pct(value.abs(), 0);
    let nonzero = shown.chars().any(|c| c.is_ascii_digit() && c != '0');
    if value < 0.0 && nonzero {
        format!("−{shown}")
    } else {
        shown
    }
}

const BAR_MIN_WIDTH: f32 = 40.0;

fn track(p: &Painter, rect: Rect, start: f64, end: f64, color: Color32) {
    let r = rect.shrink(3.);
    p.rect_filled(r, 6., theme::BORDER);
    let x = |v: f64| r.left() + r.width() * v.clamp(0., 1.) as f32;
    if end > start {
        p.rect_filled(
            Rect::from_x_y_ranges(x(start)..=x(end), r.y_range()),
            6.,
            color,
        );
    }
    p.rect_stroke(r, 6., Stroke::new(1., theme::OUTLINE), StrokeKind::Outside);
}

/// A light line with dark edges, so that it shows on every fill.
pub(super) fn marker_line(p: &Painter, x: f32, y: Rangef, width: f32) {
    p.vline(x, y, Stroke::new(width + 2.0, theme::BACKGROUND));
    p.vline(x, y, Stroke::new(width, theme::TEXT));
}

pub fn bar(ui: &mut Ui, label: &str, value: f64, marker: Option<f64>, color: Color32) -> Response {
    let (resp, p) = ui.allocate_painter(
        vec2(ui.available_width().max(BAR_MIN_WIDTH), 20.0),
        Sense::hover(),
    );
    let r = resp.rect;
    track(&p, r, 0.0, value, color);
    if let Some(m) = marker {
        let inner = r.shrink(3.0);
        let x = inner.left() + inner.width() * m.clamp(0.0, 1.0) as f32;
        marker_line(&p, x, r.y_range().expand(2.0), 2.0);
    }
    resp.widget_info(|| progress_info(label, value));
    resp
}

pub fn steering_bar(
    ui: &mut Ui,
    label: &str,
    (out, raw): (f64, f64),
    deadzone: f64,
    color: Color32,
) -> Response {
    let (resp, p) = ui.allocate_painter(
        vec2(ui.available_width().max(BAR_MIN_WIDTH), 20.0),
        Sense::hover(),
    );
    let r = resp.rect;
    let inner = r.shrink(3.0);
    let cx = inner.center().x;
    let half = inner.width() * 0.5;
    let x_at = |v: f64| cx + half * v.clamp(-1.0, 1.0) as f32;
    let end = (out.clamp(-1.0, 1.0) + 1.0) * 0.5;
    track(&p, r, end.min(0.5), end.max(0.5), color);
    if deadzone > 0.0 {
        let band = Rect::from_x_y_ranges(x_at(-deadzone)..=x_at(deadzone), inner.y_range());
        p.rect_stroke(
            band,
            0.0,
            Stroke::new(1.0_f32, theme::MUTED),
            StrokeKind::Inside,
        );
    }
    p.line_segment(
        [pos2(cx, r.top()), pos2(cx, r.bottom())],
        Stroke::new(1.0_f32, theme::TEXT),
    );
    marker_line(&p, x_at(raw), r.y_range().expand(2.0), 1.5);
    resp.widget_info(|| progress_info(label, out));
    resp
}

pub fn key_text(s: &Strings, vk: i32) -> String {
    if vk == VK_LBUTTON {
        return s.pill_lmb.to_string();
    }
    if vk == VK_RBUTTON {
        return s.pill_rmb.to_string();
    }
    match key_label(vk) {
        KeyLabel::Unbound => s.key_none.to_string(),
        KeyLabel::Mouse(n) => fill(s.mouse_button, &[("n", &n.to_string())]),
        KeyLabel::Key(name) => name,
    }
}

pub fn output_name(s: &Strings, cfg: &Config) -> String {
    fill(s.chip_vjoy, &[("id", &cfg.vjoy_device_id.to_string())])
}
