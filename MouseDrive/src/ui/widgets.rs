#![deny(unsafe_code)]

use std::ops::RangeInclusive;

use eframe::egui::{
    Color32, ComboBox, Frame, Grid, Margin, Rect, Response, RichText, Role, Sense, Slider, Stroke,
    StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use mousedrive::config::Config;
use mousedrive::keys::{KeyLabel, VK_LBUTTON, VK_RBUTTON, key_label};

use super::theme::{self, Palette, text_on};
use crate::lang::{Lang, Strings, fill, parse_num};

#[derive(Clone, Copy)]
pub struct Cx {
    pub s: &'static Strings,
    pub lang: Lang,
    pub pal: Palette,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fmt {
    Num(usize),
    Pct { scale: f64, decimals: usize },
}

impl Fmt {
    pub const PCT0: Fmt = Fmt::Pct {
        scale: 1.0,
        decimals: 0,
    };
    pub const PCT1: Fmt = Fmt::Pct {
        scale: 1.0,
        decimals: 1,
    };

    pub fn text(self, lang: Lang, v: f64) -> String {
        match self {
            Fmt::Num(d) => lang.num(v, d),
            Fmt::Pct { scale, decimals } => lang.pct(v * scale, decimals),
        }
    }

    pub fn parse(self, text: &str) -> Option<f64> {
        let n = parse_num(text)?;
        Some(match self {
            Fmt::Num(_) => n,
            Fmt::Pct { scale, .. } => n / (100.0 * scale),
        })
    }

    fn step(self) -> f64 {
        let unit = |d: usize| 10f64.powi(-(d.min(6) as i32));
        match self {
            Fmt::Num(d) => unit(d),
            Fmt::Pct { scale, decimals } => unit(decimals) / (100.0 * scale),
        }
    }
}

pub struct Param<'a> {
    pub label: &'a str,
    pub tip: &'a str,
    pub default: f64,
    pub range: RangeInclusive<f64>,
    pub fmt: Fmt,
}

impl<'a> Param<'a> {
    pub fn new(
        label: &'a str,
        tip: &'a str,
        default: f64,
        range: RangeInclusive<f64>,
        fmt: Fmt,
    ) -> Self {
        Self {
            label,
            tip,
            default,
            range,
            fmt,
        }
    }
}

fn tooltip(cx: &Cx, p: &Param) -> String {
    let range = fill(
        cx.s.tip_range,
        &[
            ("min", &p.fmt.text(cx.lang, *p.range.start())),
            ("max", &p.fmt.text(cx.lang, *p.range.end())),
            ("default", &p.fmt.text(cx.lang, p.default)),
        ],
    );
    format!("{}\n\n{range}", p.tip)
}

pub fn param_row(ui: &mut Ui, cx: &Cx, p: &Param, value: &mut f64) -> bool {
    let tip = tooltip(cx, p);
    let label = ui.label(p.label).on_hover_text(&tip);
    let (fmt, lang) = (p.fmt, cx.lang);
    let slider = Slider::new(value, p.range.clone())
        .step_by(fmt.step())
        .custom_formatter(move |v, _| fmt.text(lang, v))
        .custom_parser(move |t| fmt.parse(t));
    let previous = ui.visuals().selection;
    ui.visuals_mut().selection.bg_fill = theme::ACCENT;
    ui.visuals_mut().selection.stroke.color = theme::BACKGROUND;
    let mut changed = ui
        .add(slider)
        .labelled_by(label.id)
        .on_hover_text(&tip)
        .changed();
    ui.visuals_mut().selection = previous;
    let differs = (*value - p.default).abs() > 1e-9;
    if reset_cell(ui, cx, differs, &p.fmt.text(cx.lang, p.default)) {
        *value = p.default;
        changed = true;
    }
    ui.end_row();
    changed
}

pub fn param_row_i32(ui: &mut Ui, cx: &Cx, p: &Param, value: &mut i32) -> bool {
    let mut v = f64::from(*value);
    let changed = param_row(ui, cx, p, &mut v);
    if changed {
        *value = v.round() as i32;
    }
    changed
}

fn toggle(ui: &mut Ui, value: &mut bool, label: &str) -> Response {
    let (area, mut response) = ui.allocate_exact_size(vec2(42., 32.), Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *value, label));
    let t = ui.ctx().animate_bool(response.id, *value);
    let rail = Rect::from_center_size(area.center(), vec2(38., 21.));
    let p = ui.painter();
    p.rect_filled(
        rail,
        11.,
        if *value { theme::ACCENT } else { theme::BORDER },
    );
    if !*value {
        p.rect_stroke(
            rail,
            11.,
            Stroke::new(1., theme::OUTLINE),
            StrokeKind::Inside,
        );
    }
    if response.hovered() || response.has_focus() {
        p.rect_stroke(
            rail.expand(2.),
            13.,
            Stroke::new(1.5, theme::TEXT),
            StrokeKind::Outside,
        );
    }
    let center = pos2(rail.left() + 10.5 + t * 17., rail.center().y);
    p.circle_filled(
        center,
        7.5,
        if *value {
            theme::BACKGROUND
        } else {
            theme::TEXT
        },
    );
    response
}

pub fn check_row(
    ui: &mut Ui,
    cx: &Cx,
    (label, tip): (&str, &str),
    value: &mut bool,
    default: bool,
) -> bool {
    let l = ui.label(label).on_hover_text(tip);
    let mut changed = toggle(ui, value, label)
        .labelled_by(l.id)
        .on_hover_text(tip)
        .changed();
    let default_text = if default { "✔" } else { "–" };
    if reset_cell(ui, cx, *value != default, default_text) {
        *value = default;
        changed = true;
    }
    ui.end_row();
    changed
}

pub fn combo_row(
    ui: &mut Ui,
    cx: &Cx,
    (label, tip): (&str, &str),
    value: &mut i32,
    names: &[&str],
    default: i32,
) -> bool {
    let name_of = |v: i32| usize::try_from(v).ok().and_then(|i| names.get(i)).copied();
    let l = ui.label(label).on_hover_text(tip);
    let before = *value;
    ComboBox::from_id_salt(label)
        .selected_text(name_of(*value).unwrap_or("?"))
        .show_ui(ui, |ui| {
            for (i, name) in (0..).zip(names) {
                ui.selectable_value(value, i, *name);
            }
        })
        .response
        .labelled_by(l.id)
        .on_hover_text(tip);
    let mut changed = *value != before;
    if reset_cell(ui, cx, *value != default, name_of(default).unwrap_or("?")) {
        *value = default;
        changed = true;
    }
    ui.end_row();
    changed
}

fn reset_cell(ui: &mut Ui, cx: &Cx, differs: bool, default_text: &str) -> bool {
    if !differs {
        ui.label("");
        return false;
    }
    let tip = fill(cx.s.tip_reset_default, &[("v", default_text)]);
    ui.horizontal(|ui| {
        ui.label(RichText::new("•").color(cx.pal.accent))
            .on_hover_text(cx.s.tip_changed);
        let button = ui.small_button("↺").on_hover_text(&tip);
        button.widget_info(|| WidgetInfo::labeled(Role::Button, true, &tip));
        button.clicked()
    })
    .inner
}

pub fn grid(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 26.;
        ui.spacing_mut().slider_width = (ui.available_width() * 0.32).clamp(100.0, 200.0);
        Grid::new(id)
            .num_columns(3)
            .max_col_width((ui.available_width() * 0.44).clamp(120.0, 260.0))
            .spacing([12.0, 8.0])
            .show(ui, add);
    });
}

pub fn section(ui: &mut Ui, title: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(title).strong().size(15.0));
    ui.separator();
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
    Frame::NONE
        .fill(color.gamma_multiply(0.11))
        .corner_radius(16.)
        .inner_margin(Margin::symmetric(11, 5))
        .show(ui, |ui| {
            ui.spacing_mut().interact_size.y = 16.;
            ui.horizontal(|ui| {
                let (area, p) = ui.allocate_painter(vec2(9., 15.), Sense::hover());
                p.circle_filled(area.rect.center(), 3.5, color);
                ui.label(RichText::new(label).strong().size(12.).color(color))
            })
            .inner
        })
        .inner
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

const BAR_MIN_WIDTH: f32 = 40.0;

fn track(p: &eframe::egui::Painter, rect: Rect, start: f64, end: f64, color: Color32) {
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
        p.line_segment(
            [pos2(x, r.top() - 2.0), pos2(x, r.bottom() + 2.0)],
            Stroke::new(2.0_f32, theme::TEXT),
        );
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
    let rx = x_at(raw);
    p.line_segment(
        [pos2(rx, r.top() - 2.0), pos2(rx, r.bottom() + 2.0)],
        Stroke::new(1.5_f32, theme::TEXT),
    );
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
