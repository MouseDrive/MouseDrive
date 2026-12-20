#![deny(unsafe_code)]

use eframe::egui::{Atom, DragValue, RichText, Ui};
use mousedrive::config::{Config, Tuning, ranges};
use mousedrive::ergonomics::{cm_for_full_lock, counts_for_full_lock, sens_for_cm};
use mousedrive::logic::SteeringMode;

use super::page::{caption, fold, quiet_button, rows};
use super::param::{Fmt, Param};
use super::rows::{choice_row, param_row, param_row_i32, value_row};
use super::theme;
use super::widgets::Cx;
use crate::lang::{fill, parse_num};

const SENS_RANGE: std::ops::RangeInclusive<f64> = 0.5..=10.0;
const CM_RANGE: std::ops::RangeInclusive<f64> = 1.0..=100.0;
const RATE_FMT: Fmt = Fmt::Pct {
    scale: 0.01,
    decimals: 0,
    per: "/s",
};

/// Returns true when the mouse DPI is wanted, which is entered on the settings page.
pub fn show(ui: &mut Ui, cx: &Cx, cfg: &mut Config) -> bool {
    let (s, d) = (cx.s, Tuning::default());
    let mut enter_dpi = false;
    rows(ui, |ui| {
        let speed = Param::new(s.sens, s.tip_sens, d.mouse_sens, SENS_RANGE, Fmt::Num(2))
            .steps(0.05, 0.01)
            .log();
        param_row(ui, cx, &speed, &mut cfg.tuning.mouse_sens);
        enter_dpi = travel_row(ui, cx, cfg);
        let t = &mut cfg.tuning;
        let mode = SteeringMode::from_i32(t.steering_mode);
        let modes: Vec<(&str, &str)> = s.mode_names.into_iter().zip(s.mode_desc).collect();
        choice_row(
            ui,
            cx,
            (s.mode, s.mode_desc[mode.to_i32() as usize]),
            &mut t.steering_mode,
            &modes,
            d.steering_mode,
        );
        mode_rows(ui, cx, t, &d, mode);
        let changed = advanced_changes(cfg);
        fold(ui, cx, ("steer_advanced", s.advanced), changed, |ui| {
            shape_rows(ui, cx, &mut cfg.tuning, &d);
            caption(ui, s.shared_note);
            shared_rows(ui, cx, cfg);
        });
    });
    enter_dpi
}

fn advanced_changes(cfg: &Config) -> usize {
    let (t, d) = (&cfg.tuning, Config::default());
    [
        t.steering_deadzone != d.tuning.steering_deadzone,
        t.steering_saturation != d.tuning.steering_saturation,
        t.steering_recenter_ms != d.tuning.steering_recenter_ms,
        cfg.steering_max_rate_pct_s != d.steering_max_rate_pct_s,
        cfg.mouse_dpi_scale != d.mouse_dpi_scale,
    ]
    .into_iter()
    .filter(|changed| *changed)
    .count()
}

/// The steering speed once more, as a distance on the desk.
fn travel_row(ui: &mut Ui, cx: &Cx, cfg: &mut Config) -> bool {
    let (s, lang) = (cx.s, cx.lang);
    let (scale, sat, dpi) = (
        cfg.mouse_dpi_scale,
        cfg.tuning.steering_saturation,
        cfg.mouse_dpi,
    );
    let Some(cm) = cm_for_full_lock(cfg.tuning.mouse_sens, scale, sat, dpi) else {
        let counts = counts_for_full_lock(cfg.tuning.mouse_sens, scale, sat);
        return value_row(ui, (s.cm_input, s.tip_enter_dpi), |ui, _| {
            let button = quiet_button(ui, s.btn_enter_dpi).on_hover_text(s.tip_enter_dpi);
            if let Some(counts) = counts {
                let text = fill(s.counts_per_lock, &[("counts", &lang.num(counts, 0))]);
                ui.label(RichText::new(text).color(theme::MUTED));
            }
            button.clicked()
        });
    };
    let mut value = cm;
    let edited = value_row(ui, (s.cm_input, s.tip_cm_input), |ui, label| {
        let field = DragValue::new(&mut value)
            .range(CM_RANGE)
            .clamp_existing_to_range(false)
            .speed(0.1)
            .update_while_editing(false)
            .prefix(Atom::grow())
            .suffix(" cm")
            .min_size(ui.spacing().interact_size)
            .custom_formatter(move |v, _| lang.num(v, 1))
            .custom_parser(parse_num);
        ui.add(field)
            .labelled_by(label.id)
            .on_hover_text(s.tip_cm_input)
            .changed()
    });
    if let Some(sens) = sens_for_cm(value, scale, sat, dpi).filter(|_| edited) {
        cfg.tuning.mouse_sens = sens.clamp(*SENS_RANGE.start(), *SENS_RANGE.end());
    }
    false
}

fn mode_rows(ui: &mut Ui, cx: &Cx, t: &mut Tuning, d: &Tuning, mode: SteeringMode) {
    let s = cx.s;
    match mode {
        SteeringMode::Linear => {}
        SteeringMode::Expo => {
            let p = Param::new(s.expo, s.tip_expo, d.steering_expo, 0.5..=3.0, Fmt::Num(2))
                .steps(0.05, 0.01);
            param_row(ui, cx, &p, &mut t.steering_expo);
            let linear = Param::new(
                s.expo_linear,
                s.tip_expo_linear,
                d.steering_expo_linear,
                0.0..=1.0,
                Fmt::PCT0,
            );
            param_row(ui, cx, &linear, &mut t.steering_expo_linear);
        }
        SteeringMode::Filtered => {
            let p = Param::new(
                s.smoothing,
                s.tip_smoothing,
                d.steering_smoothing_ms,
                0.0..=200.0,
                Fmt::Unit(1, "ms"),
            )
            .steps(1.0, 0.1)
            .zero(s.switch_off);
            param_row(ui, cx, &p, &mut t.steering_smoothing_ms);
        }
        SteeringMode::SelfCenter => {
            let p = Param::new(
                s.spring,
                s.tip_spring,
                d.steering_spring_strength,
                0.0..=1.0,
                Fmt::Unit(2, "/s"),
            );
            param_row(ui, cx, &p, &mut t.steering_spring_strength);
        }
        SteeringMode::Adaptive => {
            let cutoff = Param::new(
                s.adaptive_cutoff,
                s.tip_adaptive_cutoff,
                d.steering_adaptive_min_cutoff_hz,
                0.5..=30.0,
                Fmt::Unit(1, "Hz"),
            )
            .steps(0.5, 0.1)
            .log();
            param_row(ui, cx, &cutoff, &mut t.steering_adaptive_min_cutoff_hz);
            let beta = Param::new(
                s.adaptive_beta,
                s.tip_adaptive_beta,
                d.steering_adaptive_beta,
                0.0..=50.0,
                Fmt::Num(1),
            )
            .steps(0.5, 0.1);
            param_row(ui, cx, &beta, &mut t.steering_adaptive_beta);
        }
    }
}

fn shape_rows(ui: &mut Ui, cx: &Cx, t: &mut Tuning, d: &Tuning) {
    let s = cx.s;
    let dz = Param::new(
        s.deadzone,
        s.tip_deadzone,
        d.steering_deadzone,
        0.0..=0.5,
        Fmt::PCT1,
    )
    .steps(0.005, 0.001);
    param_row(ui, cx, &dz, &mut t.steering_deadzone);
    let sat = Param::new(
        s.saturation,
        s.tip_saturation,
        d.steering_saturation,
        0.5..=1.0,
        Fmt::PCT0,
    );
    param_row(ui, cx, &sat, &mut t.steering_saturation);
    let recenter = Param::new(
        s.recenter_ms,
        s.tip_recenter_ms,
        f64::from(d.steering_recenter_ms),
        ranges::span(&ranges::STEERING_RECENTER_MS),
        Fmt::Unit(0, "ms"),
    )
    .steps(10.0, 1.0);
    param_row_i32(ui, cx, &recenter, &mut t.steering_recenter_ms);
}

fn shared_rows(ui: &mut Ui, cx: &Cx, cfg: &mut Config) {
    let (s, d) = (cx.s, Config::default());
    let rate = Param::new(
        s.max_rate,
        s.tip_max_rate,
        d.steering_max_rate_pct_s,
        0.0..=10000.0,
        RATE_FMT,
    )
    .steps(100.0, 10.0)
    .zero(s.no_limit);
    param_row(ui, cx, &rate, &mut cfg.steering_max_rate_pct_s);
    let scale = Param::new(
        s.dpi_scale,
        s.tip_dpi_scale,
        d.mouse_dpi_scale,
        0.5..=2.0,
        Fmt::Num(2),
    )
    .steps(0.05, 0.01)
    .log();
    param_row(ui, cx, &scale, &mut cfg.mouse_dpi_scale);
}

pub fn steering_defaults(t: &Tuning) -> Tuning {
    let d = Tuning::default();
    Tuning {
        mouse_sens: d.mouse_sens,
        steering_mode: d.steering_mode,
        steering_expo: d.steering_expo,
        steering_expo_linear: d.steering_expo_linear,
        steering_smoothing_ms: d.steering_smoothing_ms,
        steering_adaptive_min_cutoff_hz: d.steering_adaptive_min_cutoff_hz,
        steering_adaptive_beta: d.steering_adaptive_beta,
        steering_deadzone: d.steering_deadzone,
        steering_saturation: d.steering_saturation,
        steering_spring_strength: d.steering_spring_strength,
        steering_recenter_ms: d.steering_recenter_ms,
        ..t.clone()
    }
}
