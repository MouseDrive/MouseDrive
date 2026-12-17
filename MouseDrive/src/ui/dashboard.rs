#![deny(unsafe_code)]

use eframe::egui::{
    Align, Align2, Color32, FontId, Layout, RichText, Sense, Shape, Stroke, Ui, pos2, vec2,
};
use mousedrive::config::Config;
use mousedrive::control::Snapshot;
use mousedrive::keys::{VK_LBUTTON, VK_RBUTTON};
use mousedrive::logic::throttle_cut_factor;
use mousedrive::output::{BUTTON_GEAR_DOWN, BUTTON_GEAR_UP};

use super::brake_tab::phase_index;
use super::theme;
use super::widgets::{Cx, MouseButton, bar, key_text, keycap, mouse_icon, steering_bar};
use crate::lang::Lang;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    ResetSteering,
    OpenMonitor,
}

pub fn show(ui: &mut Ui, cx: &Cx, snap: &Snapshot, cfg: &Config) -> Option<Action> {
    theme::card(ui, |ui| {
        let action = if ui.available_width() >= 570. {
            ui.columns(2, |cols| {
                let split = cols[0].max_rect().right() + cols[0].spacing().item_spacing.x * 0.5;
                let y = cols[0].cursor().top();
                cols[0].painter().line_segment(
                    [pos2(split, y + 6.), pos2(split, y + 240.)],
                    Stroke::new(1., theme::BORDER),
                );
                wheel(&mut cols[0], cx, snap);
                eframe::egui::Frame::NONE
                    .inner_margin(eframe::egui::Margin {
                        left: 14,
                        right: 4,
                        ..Default::default()
                    })
                    .show(&mut cols[1], |ui| pedals(ui, cx, snap, cfg))
                    .inner
            })
        } else {
            if ui.ctx().content_rect().height() < 460. {
                gauge(ui, cx, snap, cfg, 0);
            } else {
                wheel(ui, cx, snap);
            }
            pedals(ui, cx, snap, cfg)
        };
        if snap.test_counter {
            ui.colored_label(theme::WARN, cx.s.test_counter_on);
        }
        action
    })
}

fn pedals(ui: &mut Ui, cx: &Cx, snap: &Snapshot, cfg: &Config) -> Option<Action> {
    for axis in [1, 2] {
        gauge(ui, cx, snap, cfg, axis);
        ui.add_space(9.);
    }
    extra_pedals(ui, cx, snap, cfg);
    gears(ui, cx, snap, cfg);
    ui.add_space(4.);
    ui.separator();
    ui.horizontal_wrapped(|ui| actions(ui, cx)).inner
}

fn wheel(ui: &mut Ui, cx: &Cx, snap: &Snapshot) {
    let value = snap.frame.steering;
    let (resp, p) = ui.allocate_painter(vec2(ui.available_width(), 246.), Sense::hover());
    let r = resp.rect;
    let center = r.center() + vec2(0., 6.);
    // A fixed reference behind the rotating rim. Keep the lattice faint at the edges.
    for row in -6..=6 {
        for col in -12..=12 {
            let offset = vec2(col as f32 * 16., row as f32 * 16.);
            if offset.length_sq() > 126. * 126. && offset.x.abs() < r.width() * 0.5 - 8. {
                let fade = (1. - offset.length_sq() / 53000.).clamp(0., 1.);
                p.circle_filled(
                    center + offset,
                    0.85,
                    theme::MUTED.gamma_multiply(0.23 * fade),
                );
            }
        }
    }
    let scale = (r.width() / 250.).min(0.98);
    let angle = 2.35 * value.clamp(-1., 1.) as f32;
    let accent = cx.pal.accent;
    let radial = |a: f32, r: f32| center + vec2(a.sin(), -a.cos()) * r * scale;
    let arc = |from: f32, to: f32, r: f32, width: f32, color| {
        let points = (0..=72)
            .map(|i| radial(from + (to - from) * i as f32 / 72., r))
            .collect();
        p.add(Shape::line(points, Stroke::new(width * scale, color)));
    };
    p.circle_filled(center, 103. * scale, theme::RAIL);
    arc(-2.35, 2.35, 119., 3., theme::BORDER);
    for i in -20..=20 {
        let a = i as f32 * 2.35 / 20.;
        let major = i % 5 == 0;
        let color = if i == 0 {
            accent
        } else if major {
            theme::MUTED
        } else {
            theme::BORDER
        };
        p.line_segment(
            [radial(a, if major { 105. } else { 110. }), radial(a, 115.)],
            Stroke::new(if major { 2. } else { 1. }, color),
        );
    }
    if angle.abs() > 0.001 {
        arc(0., angle, 119., 4., accent);
    }
    p.circle_filled(
        radial(angle, 119.),
        7.5 * scale,
        accent.gamma_multiply(0.14),
    );
    p.circle_filled(radial(angle, 119.), 3.6 * scale, accent);
    let (sin, cos) = angle.sin_cos();
    let at = |x: f32, y: f32| center + vec2(x * cos - y * sin, x * sin + y * cos) * scale;
    let ring = |r: f32, w: f32, c| {
        p.circle_stroke(center, r * scale, Stroke::new(w * scale, c));
    };
    let poly = |points: &[(f32, f32)], color| {
        p.add(Shape::convex_polygon(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            color,
            Stroke::NONE,
        ));
    };
    let metal = Color32::from_rgb(76, 89, 108);
    p.circle_filled(center, 89. * scale, theme::BACKGROUND);
    for d in [-1., 1.] {
        poly(
            &[
                (d * 91., -21.),
                (d * 22., -20.),
                (d * 22., 27.),
                (d * 86., 11.),
            ],
            metal,
        );
        poly(
            &[
                (d * 91., -17.),
                (d * 22., -17.),
                (d * 22., 22.),
                (d * 86., 9.),
            ],
            theme::ELEVATED,
        );
        for x in [57., 69.] {
            p.circle_filled(at(d * x, -4.), 4.5 * scale, theme::BACKGROUND);
            p.circle_filled(
                at(d * x, -4.),
                2.8 * scale,
                if x == 57. { metal } else { accent },
            );
        }
    }
    poly(&[(-24., 28.), (24., 28.), (13., 91.), (-13., 91.)], metal);
    poly(
        &[(-16., 28.), (16., 28.), (7., 91.), (-7., 91.)],
        theme::ELEVATED,
    );
    // Satin outer edge and inset grips.
    ring(89., 22., metal);
    ring(89., 19., theme::ELEVATED);
    ring(96., 1., theme::BORDER);
    ring(82., 4., theme::RAIL);
    for d in [-1., 1.] {
        arc(angle + d * 1.04, angle + d * 2.10, 89., 20., theme::BORDER);
        for tick in -5..=5 {
            let a = angle + d * (std::f32::consts::FRAC_PI_2 + tick as f32 * 0.071);
            p.line_segment(
                [radial(a, 82.), radial(a + d * 0.012, 87.)],
                Stroke::new(1.3, theme::RAIL),
            );
        }
    }
    arc(angle - 0.056, angle + 0.056, 89., 20., accent);
    p.circle_filled(center, 45. * scale, theme::RAIL);
    ring(45., 2., metal);
    ring(39., 1., theme::BORDER);
    for i in 0..6 {
        let a = angle + std::f32::consts::TAU * i as f32 / 6.;
        p.circle_filled(radial(a, 42.), 1.4 * scale, metal);
    }
    let pct = signed_pct(cx.lang, value);
    p.text(
        center + vec2(0., -7. * scale),
        Align2::CENTER_CENTER,
        &pct,
        FontId::proportional(21. * scale),
        theme::TEXT,
    );
    p.text(
        center + vec2(0., 14. * scale),
        Align2::CENTER_CENTER,
        cx.s.g_steering,
        FontId::proportional(11. * scale),
        theme::MUTED,
    );
    resp.widget_info(|| super::widgets::progress_info(cx.s.g_steering, value));
    resp.on_hover_text(cx.s.home_desc);
}

pub fn inline(ui: &mut Ui, cx: &Cx, snap: &Snapshot, cfg: &Config, tab: super::Tab) {
    let axis = match tab {
        super::Tab::Throttle => 1,
        super::Tab::Brake => 2,
        _ => 0,
    };
    theme::card(ui, |ui| gauge(ui, cx, snap, cfg, axis));
}

pub fn compact(ui: &mut Ui, cx: &Cx, snap: &Snapshot, cfg: &Config) {
    ui.label(RichText::new(cx.s.live_title).size(19.).strong());
    theme::hint(ui, cx.s.live_desc);
    ui.add_space(6.);
    theme::card(ui, |ui| {
        for i in 0..3 {
            if i != 0 {
                ui.add_space(6.);
                ui.separator();
                ui.add_space(6.);
            }
            gauge(ui, cx, snap, cfg, i);
        }
        extra_pedals(ui, cx, snap, cfg);
    });
    ui.add_space(6.);
    ui.label(RichText::new(cx.s.learn_title).size(14.).color(theme::TEXT));
    theme::hint(ui, cx.s.learn_desc);
}

fn extra_pedals(ui: &mut Ui, cx: &Cx, snap: &Snapshot, cfg: &Config) {
    for (enabled, name, value, marker, color, tip) in [
        (
            cfg.clutch_enabled(),
            cx.s.g_clutch,
            snap.frame.clutch,
            Some(cfg.tuning.clutch_bite_point),
            cx.pal.clutch,
            cx.s.clutch_gauge_tip,
        ),
        (
            cfg.handbrake_enabled(),
            cx.s.g_handbrake,
            snap.frame.handbrake,
            None,
            cx.pal.handbrake,
            cx.s.handbrake_gauge_tip,
        ),
    ] {
        if enabled {
            let value = value.unwrap_or(0.);
            ui.horizontal(|ui| {
                ui.label(name).on_hover_text(tip);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.colored_label(color, cx.lang.pct(value, 0));
                });
            });
            bar(ui, name, value, marker, color).on_hover_text(tip);
            ui.add_space(6.);
        }
    }
}

// Show the physical button independently of the processed analog output.
fn mouse_input(ui: &mut Ui, label: &str, left: bool, pressed: bool, color: Color32) {
    let ink = if pressed { color } else { theme::MUTED };
    mouse_icon(
        ui,
        if left {
            MouseButton::Left
        } else {
            MouseButton::Right
        },
        ink,
    );
    ui.label(RichText::new(label).size(13.).color(ink));
}

fn gauge(ui: &mut Ui, cx: &Cx, snap: &Snapshot, cfg: &Config, axis: usize) {
    ui.spacing_mut().item_spacing.y = 6.0;
    let f = &snap.frame;
    let t = &cfg.tuning;
    let cut = t
        .throttle_cut_enabled
        .then(|| throttle_cut_factor(t, f.steering.abs()));
    let floor = snap.brake_pressed.then_some(snap.brake_floor);
    let (name, value, color, tip) = match axis {
        0 => (
            cx.s.g_steering,
            f.steering,
            cx.pal.accent,
            cx.s.steer_bar_tip,
        ),
        1 => (
            cx.s.g_throttle,
            f.throttle,
            cx.pal.throttle,
            cx.s.throttle_gauge_tip,
        ),
        _ => (cx.s.g_brake, f.brake, cx.pal.brake, cx.s.brake_gauge_tip),
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(name).size(16.).strong())
            .on_hover_text(tip);
        if axis != 0 && ui.available_width() > 183. {
            let pressed = if axis == 1 {
                snap.throttle_pressed
            } else {
                snap.brake_pressed
            };
            ui.add_space(4.);
            let vk = if axis == 1 {
                cfg.throttle_key
            } else {
                cfg.brake_key
            };
            if vk == VK_LBUTTON || vk == VK_RBUTTON {
                let label = if vk == VK_LBUTTON {
                    cx.s.pill_lmb
                } else {
                    cx.s.pill_rmb
                };
                mouse_input(ui, label, vk == VK_LBUTTON, pressed, color);
            } else {
                keycap(ui, &key_text(cx.s, vk), pressed.then_some(color));
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(signed_pct(cx.lang, value))
                    .size(23.)
                    .strong()
                    .color(color),
            );
        });
    });
    match axis {
        0 => {
            steering_bar(
                ui,
                cx.s.g_steering,
                (f.steering, snap.steering_raw),
                t.steering_deadzone,
                color,
            )
            .on_hover_text(tip);
            ui.horizontal(|ui| {
                ui.label(RichText::new(cx.s.steer_left).small().color(theme::MUTED));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(cx.s.steer_right).small().color(theme::MUTED));
                });
            });
        }
        1 => {
            bar(ui, name, value, cut, color).on_hover_text(tip);
        }
        _ => {
            bar(ui, name, value, floor, color).on_hover_text(tip);
        }
    }
}

fn signed_pct(lang: Lang, value: f64) -> String {
    let shown = lang.pct(value.abs(), 0);
    let nonzero = shown.chars().any(|c| c.is_ascii_digit() && c != '0');
    if value < 0.0 && nonzero {
        format!("−{shown}")
    } else {
        shown
    }
}

fn gears(ui: &mut Ui, cx: &Cx, snap: &Snapshot, cfg: &Config) {
    ui.horizontal_wrapped(|ui| {
        if cfg.gear_keys_enabled {
            for (key, label, button) in [
                (cfg.gear_up_key, cx.s.key_gear_up, BUTTON_GEAR_UP),
                (cfg.gear_down_key, cx.s.key_gear_down, BUTTON_GEAR_DOWN),
            ] {
                let pressed = snap.frame.buttons & button != 0;
                keycap(ui, &key_text(cx.s, key), pressed.then_some(cx.pal.accent));
                ui.label(RichText::new(label).size(14.).color(theme::MUTED));
                ui.add_space(5.);
            }
        }
        if snap.brake_pressed || snap.frame.brake > 0. {
            let phase = cx.s.phase_names[phase_index(snap.brake_phase)];
            ui.label(
                RichText::new(format!("{} · {phase}", cx.s.phase_prefix))
                    .size(13.)
                    .color(cx.pal.brake),
            );
        }
    });
}

fn actions(ui: &mut Ui, cx: &Cx) -> Option<Action> {
    let mut action = None;
    if ui
        .button(RichText::new(cx.s.btn_reset_steering).color(theme::ACCENT))
        .on_hover_text(cx.s.tip_reset_steering)
        .clicked()
    {
        action = Some(Action::ResetSteering);
    }
    if ui
        .button(cx.s.monitor)
        .on_hover_text(cx.s.tip_monitor)
        .clicked()
    {
        action = Some(Action::OpenMonitor);
    }
    action
}
