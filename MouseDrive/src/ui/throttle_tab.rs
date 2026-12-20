#![deny(unsafe_code)]

use eframe::egui::{Align2, Ui};
use mousedrive::config::Tuning;
use mousedrive::curve::Curve;
use mousedrive::logic::throttle_cut_factor;
use mousedrive::preview::{cut_curve, cut_summary};

use super::graph::Graph;
use super::page::{block, caption, fold, note, rows};
use super::param::{Fmt, Param};
use super::rows::{check_row, param_row, param_row_i32};
use super::theme;
use super::widgets::Cx;
use crate::curve_editor::{CurveDisplay, curve_editor};
use crate::lang::fill;

const CUT_FMT: Fmt = Fmt::Pct {
    scale: mousedrive::logic::THROTTLE_CUT_REFERENCE,
    decimals: 1,
    per: "",
};
/// Half and a tenth of a percent of steering, in the units of the setting.
const CUT_STEP: f64 = 0.005 / mousedrive::logic::THROTTLE_CUT_REFERENCE;
const CUT_FINE: f64 = 0.001 / mousedrive::logic::THROTTLE_CUT_REFERENCE;
const PLOT_STEPS: usize = 80;

pub fn show(ui: &mut Ui, cx: &Cx, t: &mut Tuning, steer_abs: f64) {
    let (s, d) = (cx.s, Tuning::default());
    rows(ui, |ui| {
        ramp_rows(ui, cx, t, &d);
        check_row(
            ui,
            cx,
            (s.cut_enabled, s.tip_cut_enabled),
            &mut t.throttle_cut_enabled,
            d.throttle_cut_enabled,
        );
        note(ui, &summary(cx, t), theme::MUTED);
        if t.throttle_cut_enabled {
            cut_graph(ui, cx, t, steer_abs);
        }
        fold(
            ui,
            cx,
            ("thr_advanced", s.advanced),
            advanced_changes(t, &d),
            |ui| {
                if t.throttle_cut_enabled {
                    caption(ui, s.cut_enabled);
                    cut_rows(ui, cx, t, &d);
                }
                curves(ui, cx, t);
            },
        );
    });
}

fn advanced_changes(t: &Tuning, d: &Tuning) -> usize {
    let cut = t.throttle_cut_enabled;
    [
        cut && t.throttle_cut_start != d.throttle_cut_start,
        cut && t.throttle_cut_max != d.throttle_cut_max,
        cut && t.throttle_min_cut_at_full != d.throttle_min_cut_at_full,
        cut && t.throttle_curve_exp != d.throttle_curve_exp,
        t.throttle_rise_curve != d.throttle_rise_curve,
        t.throttle_fall_curve != d.throttle_fall_curve,
    ]
    .into_iter()
    .filter(|changed| *changed)
    .count()
}

fn curves(ui: &mut Ui, cx: &Cx, t: &mut Tuning) {
    let s = cx.s;
    for (title, curve, display) in [
        (
            s.curve_rise,
            &mut t.throttle_rise_curve,
            CurveDisplay::Normal,
        ),
        (
            s.curve_fall,
            &mut t.throttle_fall_curve,
            CurveDisplay::MirrorX,
        ),
    ] {
        curve_group(ui, cx, title, curve, display);
    }
}

pub fn curve_group(ui: &mut Ui, cx: &Cx, title: &str, curve: &mut Curve, display: CurveDisplay) {
    block(ui, title, |ui| {
        curve_editor(ui, title, curve, display, cx.s, cx.lang);
    });
}

pub fn summary(cx: &Cx, t: &Tuning) -> String {
    let Some(c) = cut_summary(t) else {
        return cx.s.cut_off.to_string();
    };
    let pct = |v: f64| cx.lang.pct(v, 1);
    fill(
        cx.s.cut_summary,
        &[
            ("start", &pct(c.start)),
            ("end", &pct(c.floor_at)),
            ("floor", &cx.lang.pct(c.floor, 0)),
        ],
    )
}

fn plot_x_max(t: &Tuning) -> f64 {
    cut_summary(t).map_or(0.35, |c| (c.floor_at * 1.5).clamp(0.1, 1.0))
}

fn cut_graph(ui: &mut Ui, cx: &Cx, t: &Tuning, steer_abs: f64) {
    let x_max = plot_x_max(t);
    let steer = steer_abs.min(x_max);
    let pct = |v: f64| cx.lang.pct(v, 0);
    let graph = Graph::new(ui, &summary(cx, t), 0.0..=x_max, [pct(0.0), pct(1.0)]);
    graph.scale(pct);
    graph.axis_name(Align2::RIGHT_BOTTOM, cx.s.axis_steering_pct);
    graph.axis_name(Align2::LEFT_TOP, cx.s.axis_max_throttle);
    graph.line(&cut_curve(t, x_max, PLOT_STEPS), cx.pal.throttle);
    graph.marker([steer, throttle_cut_factor(t, steer_abs)]);
}

fn ramp_rows(ui: &mut Ui, cx: &Cx, t: &mut Tuning, d: &Tuning) {
    let s = cx.s;
    let ramp = Param::new(
        s.ramp,
        s.tip_ramp,
        f64::from(d.throttle_ramp_ms),
        10.0..=1000.0,
        Fmt::Unit(0, "ms"),
    )
    .steps(5.0, 1.0)
    .log();
    param_row_i32(ui, cx, &ramp, &mut t.throttle_ramp_ms);
    let drop = Param::new(
        s.drop,
        s.tip_drop,
        f64::from(d.throttle_drop_ms),
        5.0..=200.0,
        Fmt::Unit(0, "ms"),
    )
    .steps(5.0, 1.0)
    .log();
    param_row_i32(ui, cx, &drop, &mut t.throttle_drop_ms);
}

fn cut_rows(ui: &mut Ui, cx: &Cx, t: &mut Tuning, d: &Tuning) {
    let s = cx.s;
    let start = Param::new(
        s.cut_start,
        s.tip_cut_start,
        d.throttle_cut_start,
        0.0..=0.5,
        CUT_FMT,
    )
    .steps(CUT_STEP, CUT_FINE);
    param_row(ui, cx, &start, &mut t.throttle_cut_start);
    let end = Param::new(
        s.cut_end,
        s.tip_cut_end,
        d.throttle_cut_max,
        0.3..=1.0,
        CUT_FMT,
    )
    .steps(CUT_STEP, CUT_FINE);
    param_row(ui, cx, &end, &mut t.throttle_cut_max);
    let floor = Param::new(
        s.cut_floor,
        s.tip_cut_floor,
        d.throttle_min_cut_at_full,
        0.3..=0.95,
        Fmt::PCT0,
    );
    param_row(ui, cx, &floor, &mut t.throttle_min_cut_at_full);
    let exp = Param::new(
        s.cut_exp,
        s.tip_cut_exp,
        d.throttle_curve_exp,
        0.5..=4.0,
        Fmt::Num(2),
    )
    .steps(0.05, 0.01);
    param_row(ui, cx, &exp, &mut t.throttle_curve_exp);
}

pub fn throttle_defaults(t: &Tuning) -> Tuning {
    let d = Tuning::default();
    Tuning {
        throttle_cut_enabled: d.throttle_cut_enabled,
        throttle_curve_exp: d.throttle_curve_exp,
        throttle_min_cut_at_full: d.throttle_min_cut_at_full,
        throttle_cut_start: d.throttle_cut_start,
        throttle_cut_max: d.throttle_cut_max,
        throttle_ramp_ms: d.throttle_ramp_ms,
        throttle_drop_ms: d.throttle_drop_ms,
        throttle_rise_curve: d.throttle_rise_curve,
        throttle_fall_curve: d.throttle_fall_curve,
        ..t.clone()
    }
}
