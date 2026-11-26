#![deny(unsafe_code)]

use eframe::egui::{Align, Color32, Frame, Layout, Margin, RichText, Stroke, Ui};
use mousedrive::config::Config;
use mousedrive::control::Snapshot;
use mousedrive::keys::{UNBOUND, VK_LBUTTON, VK_RBUTTON};
use mousedrive::logic::throttle_cut_factor;
use mousedrive::output::{BUTTON_GEAR_DOWN, BUTTON_GEAR_UP};

use super::brake_tab::phase_index;
use super::theme::{self, Text};
use super::widgets::{Cx, bar, key_text, pill, steering_bar};
use crate::lang::{Lang, fill};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    ResetSteering,
    OpenMonitor,
}

pub fn show(ui: &mut Ui, cx: &Cx, snap: &Snapshot, cfg: &Config) -> Option<Action> {
    theme::card(ui, |ui| {
        ui.label(theme::styled(cx.s.live_title, Text::Title));
        theme::hint(ui, cx.s.live_desc);
        ui.add_space(8.0);
        if ui.available_width() >= 560.0 {
            ui.columns(3, |columns| {
                for (i, column) in columns.iter_mut().enumerate() {
                    instrument(column, cx, snap, cfg, i);
                }
            });
        } else {
            for i in 0..3 {
                instrument(ui, cx, snap, cfg, i);
            }
        }
        aux_instruments(ui, cx, snap, cfg, true);
        ui.add_space(12.0);
        pills(ui, cx, snap, cfg);
        if snap.test_counter {
            ui.label(RichText::new(cx.s.test_counter_on).color(ui.visuals().warn_fg_color));
        }
        ui.add_space(6.0);
        actions(ui, cx)
    })
}

pub fn compact(ui: &mut Ui, cx: &Cx, snap: &Snapshot, cfg: &Config) {
    ui.label(theme::bold(cx.s.live_title));
    theme::hint(ui, cx.s.live_desc);
    for i in 0..3 {
        ui.add_space(10.0);
        theme::card(ui, |ui| gauge(ui, cx, snap, cfg, i));
    }
    aux_instruments(ui, cx, snap, cfg, false);
}

struct AuxBar<'a> {
    name: &'a str,
    value: f64,
    marker: Option<f64>,
    color: Color32,
    tip: &'a str,
}

fn aux_instruments(ui: &mut Ui, cx: &Cx, snap: &Snapshot, cfg: &Config, wide: bool) {
    let items: Vec<AuxBar<'_>> = [
        cfg.clutch_enabled().then_some(AuxBar {
            name: cx.s.g_clutch,
            value: snap.frame.clutch.unwrap_or(0.0),
            marker: (cfg.clutch_bite_key != UNBOUND).then_some(cfg.tuning.clutch_bite_point),
            color: cx.pal.clutch,
            tip: cx.s.clutch_gauge_tip,
        }),
        cfg.handbrake_enabled().then_some(AuxBar {
            name: cx.s.g_handbrake,
            value: snap.frame.handbrake.unwrap_or(0.0),
            marker: None,
            color: cx.pal.handbrake,
            tip: cx.s.handbrake_gauge_tip,
        }),
    ]
    .into_iter()
    .flatten()
    .collect();
    if items.is_empty() {
        return;
    }
    ui.add_space(8.0);
    let draw_item = |ui: &mut Ui, item: &AuxBar<'_>| {
        let content = |ui: &mut Ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(item.name)
                        .size(13.0)
                        .strong()
                        .color(theme::MUTED),
                )
                .on_hover_text(item.tip);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(cx.lang.pct(item.value, 0))
                            .monospace()
                            .strong()
                            .color(theme::TEXT),
                    );
                });
            });
            bar(ui, item.name, item.value, item.marker, item.color).on_hover_text(item.tip);
        };
        if wide {
            let width = ui.available_width();
            Frame::new()
                .fill(theme::BACKGROUND)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .corner_radius(2.0)
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width((width - 18.0).max(0.0));
                    content(ui);
                });
        } else {
            theme::card(ui, content);
        }
    };
    if wide && items.len() == 2 && ui.available_width() >= 560.0 {
        ui.columns(2, |columns| {
            for (col, item) in columns.iter_mut().zip(&items) {
                draw_item(col, item);
            }
        });
    } else {
        for item in &items {
            draw_item(ui, item);
        }
    }
}

fn instrument(ui: &mut Ui, cx: &Cx, snap: &Snapshot, cfg: &Config, axis: usize) {
    let width = ui.available_width();
    Frame::new()
        .fill(theme::BACKGROUND)
        .stroke(Stroke::new(1.0_f32, theme::BORDER))
        .corner_radius(theme::CORNER)
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width((width - 22.0).max(0.0));
            gauge(ui, cx, snap, cfg, axis);
        });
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
    ui.label(theme::styled(name, Text::Caption).color(theme::MUTED))
        .on_hover_text(tip);
    ui.label(theme::styled(signed_pct(cx.lang, value), Text::Display).color(theme::TEXT));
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

fn pills(ui: &mut Ui, cx: &Cx, snap: &Snapshot, cfg: &Config) {
    let idle = ui.visuals().widgets.inactive.bg_fill;
    let color = |on: bool, active: Color32| if on { active } else { idle };
    ui.horizontal_wrapped(|ui| {
        let thr_label = if cfg.throttle_key == VK_LBUTTON {
            cx.s.pill_lmb.to_string()
        } else {
            fill(
                cx.s.pill_throttle,
                &[("key", &key_text(cx.s, cfg.throttle_key))],
            )
        };
        let brk_label = if cfg.brake_key == VK_RBUTTON {
            cx.s.pill_rmb.to_string()
        } else {
            fill(cx.s.pill_brake, &[("key", &key_text(cx.s, cfg.brake_key))])
        };
        pill(
            ui,
            &thr_label,
            color(snap.throttle_pressed, cx.pal.throttle),
        );
        pill(ui, &brk_label, color(snap.brake_pressed, cx.pal.brake));
        if cfg.clutch_enabled() {
            pill(
                ui,
                cx.s.pill_clutch,
                color(snap.clutch_pressed, cx.pal.clutch),
            );
        }
        if cfg.handbrake_enabled() {
            pill(
                ui,
                cx.s.pill_handbrake,
                color(snap.handbrake_pressed, cx.pal.handbrake),
            );
        }
        if cfg.gear_keys_enabled {
            let buttons = snap.frame.buttons;
            let up = fill(
                cx.s.pill_gear_up,
                &[("key", &key_text(cx.s, cfg.gear_up_key))],
            );
            let down = fill(
                cx.s.pill_gear_down,
                &[("key", &key_text(cx.s, cfg.gear_down_key))],
            );
            pill(ui, &up, color(buttons & BUTTON_GEAR_UP != 0, cx.pal.accent));
            pill(
                ui,
                &down,
                color(buttons & BUTTON_GEAR_DOWN != 0, cx.pal.accent),
            );
        }
        if snap.brake_pressed || snap.frame.brake > 0.0 {
            let phase = cx.s.phase_names[phase_index(snap.brake_phase)];
            ui.label(format!("{}: {phase}", cx.s.phase_prefix));
        }
    });
}

fn actions(ui: &mut Ui, cx: &Cx) -> Option<Action> {
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        if ui
            .button(cx.s.btn_reset_steering)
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
    });
    action
}
