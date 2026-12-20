#![deny(unsafe_code)]

//! The outputs in one line above a tuning page, so that a change shows while it is made.

use eframe::egui::{
    Align2, Color32, FontId, Frame, Margin, Panel, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder,
    pos2, vec2,
};
use mousedrive::config::Config;
use mousedrive::control::Snapshot;
use mousedrive::logic::throttle_cut_factor;

use super::page::MAX_WIDTH;
use super::widgets::{Cx, marker_line, progress_info, signed_pct};
use super::{Tab, theme};

const HEIGHT: f32 = 40.0;
const COLUMN_GAP: f32 = 32.0;
/// Below this a column shows more text than bar, so only the axis of the page stays.
const COLUMN_MIN: f32 = 180.0;
const LABEL_WIDTH: f32 = 76.0;
const VALUE_WIDTH: f32 = 48.0;
const BAR_HEIGHT: f32 = 8.0;
const TICK: f32 = 3.0;

struct Axis {
    tab: Tab,
    name: &'static str,
    tip: &'static str,
    value: f64,
    /// Steering fills from the middle, pedals from the left.
    centered: bool,
    /// Where a limit sits: raw steering, throttle cut or brake floor.
    marker: Option<f64>,
    deadzone: f64,
    color: Color32,
}

fn axes(cx: &Cx, snap: &Snapshot, cfg: &Config) -> [Axis; 3] {
    let (s, t, f) = (cx.s, &cfg.tuning, &snap.frame);
    let cut = || throttle_cut_factor(t, f.steering.abs());
    [
        Axis {
            tab: Tab::Steering,
            name: s.g_steering,
            tip: s.steer_bar_tip,
            value: f.steering,
            centered: true,
            marker: Some(snap.steering_raw),
            deadzone: t.steering_deadzone,
            color: cx.pal.steering,
        },
        Axis {
            tab: Tab::Throttle,
            name: s.g_throttle,
            tip: s.throttle_gauge_tip,
            value: f.throttle,
            centered: false,
            marker: t.throttle_cut_enabled.then(cut),
            deadzone: 0.0,
            color: cx.pal.throttle,
        },
        Axis {
            tab: Tab::Brake,
            name: s.g_brake,
            tip: s.brake_gauge_tip,
            value: f.brake,
            centered: false,
            marker: snap.brake_pressed.then_some(snap.brake_floor),
            deadzone: 0.0,
            color: cx.pal.brake,
        },
    ]
}

/// `margin` lines the strip up with the page below it.
pub fn panel(ui: &mut Ui, cx: &Cx, snap: &Snapshot, cfg: &Config, tab: Tab, margin: i8) {
    Panel::top("live_strip")
        .exact_size(HEIGHT)
        .resizable(false)
        .frame(
            Frame::new()
                .fill(theme::RAIL)
                .inner_margin(Margin::symmetric(margin, 0)),
        )
        .show(ui, |ui| line(ui, cx, snap, cfg, tab));
}

pub fn line(ui: &mut Ui, cx: &Cx, snap: &Snapshot, cfg: &Config, tab: Tab) {
    let width = ui.available_width().min(MAX_WIDTH);
    let (_, area) = ui.allocate_space(vec2(width, HEIGHT));
    let all = axes(cx, snap, cfg);
    let column = (width - 2.0 * COLUMN_GAP) / 3.0;
    let (shown, column): (Vec<&Axis>, f32) = if column < COLUMN_MIN {
        (all.iter().filter(|axis| axis.tab == tab).collect(), width)
    } else {
        (all.iter().collect(), column)
    };
    for (i, axis) in shown.into_iter().enumerate() {
        let left = area.left() + i as f32 * (column + COLUMN_GAP);
        let rect = Rect::from_min_size(pos2(left, area.top()), vec2(column, HEIGHT));
        let mut cell = ui.new_child(UiBuilder::new().max_rect(rect));
        draw(&mut cell, cx, axis, axis.tab == tab);
    }
}

fn draw(ui: &mut Ui, cx: &Cx, axis: &Axis, current: bool) {
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    response.widget_info(|| progress_info(axis.name, axis.value));
    let p = ui.painter();
    let y = rect.center().y;
    let font = FontId::proportional(14.0);
    let ink = if current { theme::TEXT } else { theme::MUTED };
    let name = pos2(rect.left(), y);
    p.text(name, Align2::LEFT_CENTER, axis.name, font.clone(), ink);
    let value = signed_pct(cx.lang, axis.value);
    let end = pos2(rect.right(), y);
    p.text(end, Align2::RIGHT_CENTER, value, font, theme::TEXT);

    let track = Rect::from_min_max(
        pos2(rect.left() + LABEL_WIDTH + 8.0, y - BAR_HEIGHT * 0.5),
        pos2(rect.right() - VALUE_WIDTH - 8.0, y + BAR_HEIGHT * 0.5),
    );
    let x = |v: f64| {
        let share = if axis.centered { (v + 1.0) * 0.5 } else { v };
        track.left() + track.width() * share.clamp(0.0, 1.0) as f32
    };
    p.rect_filled(track, 4.0, theme::BORDER);
    let (from, to) = (x(0.0).min(x(axis.value)), x(0.0).max(x(axis.value)));
    if to - from > 0.5 {
        let filled = Rect::from_x_y_ranges(from..=to, track.y_range());
        p.rect_filled(filled, 4.0, axis.color);
    }
    let edge = Stroke::new(1.0, theme::OUTLINE);
    p.rect_stroke(track, 4.0, edge, StrokeKind::Outside);
    let height = track.y_range().expand(TICK);
    if axis.centered {
        p.vline(x(0.0), height, edge);
    }
    if axis.deadzone > 0.0 {
        p.vline(x(-axis.deadzone), height, edge);
        p.vline(x(axis.deadzone), height, edge);
    }
    if let Some(v) = axis.marker {
        marker_line(p, x(v), height, 1.5);
    }
    response.on_hover_text(axis.tip);
}
