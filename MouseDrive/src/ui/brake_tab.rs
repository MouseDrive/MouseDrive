#![deny(unsafe_code)]

use eframe::egui::{CollapsingHeader, Color32, RichText, Ui};
use egui_plot::{Line, LineStyle, Plot, PlotPoints, Points, Polygon, VLine};
use mousedrive::config::{Tuning, ranges};
use mousedrive::control::Snapshot;
use mousedrive::curve::Curve;
use mousedrive::logic::{BrakePhase, speed_brake_limit};
use mousedrive::preview::{BrakeTimeline, PhaseSpan, brake_timeline_at_speed, full_press_ms};

use super::theme;
use super::widgets::{Cx, Fmt, Param, check_row, grid, param_row, param_row_i32, section};
use crate::curve_editor::{CurveDisplay, curve_editor};
use crate::lang::fill;

const PLOT_HEIGHT: f32 = 150.0;
const STEER_BUCKETS: f64 = 50.0;
const SPAN_ALPHA: u8 = 36;

pub fn phase_index(p: BrakePhase) -> usize {
    match p {
        BrakePhase::Idle => 0,
        BrakePhase::Fill => 1,
        BrakePhase::Full => 2,
        BrakePhase::Decay => 3,
        BrakePhase::ShortHold => 4,
        BrakePhase::Release => 5,
    }
}

fn phase_tint(p: BrakePhase) -> Color32 {
    let color = match p {
        BrakePhase::Idle => theme::BORDER,
        BrakePhase::Fill => theme::ACCENT,
        BrakePhase::Full => theme::WARN,
        BrakePhase::Decay => theme::PRIMARY,
        BrakePhase::ShortHold => theme::MUTED,
        BrakePhase::Release => theme::TEXT,
    };
    let [r, g, b, _] = color.to_array();
    Color32::from_rgba_unmultiplied(r, g, b, SPAN_ALPHA)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BrakeClock {
    since: Option<f64>,
}

impl BrakeClock {
    pub fn update(&mut self, pressed: bool, now_ms: f64) {
        self.since = match (pressed, self.since) {
            (true, None) => Some(now_ms),
            (true, since) => since,
            (false, _) => None,
        };
    }

    pub fn elapsed(&self, now_ms: f64) -> Option<f64> {
        self.since.map(|s| (now_ms - s).max(0.0))
    }
}

#[derive(Default)]
pub struct BrakeTab {
    clock: BrakeClock,
    cache: Option<(Tuning, u32, Option<u32>, BrakeTimeline)>,
}

impl BrakeTab {
    pub fn tick(&mut self, snap: &Snapshot, now_ms: f64) {
        self.clock.update(snap.brake_pressed, now_ms);
    }

    fn timeline(&mut self, t: &Tuning, steer_abs: f64, speed_kmh: Option<f64>) -> &BrakeTimeline {
        let bucket = (steer_abs.clamp(0.0, 1.0) * STEER_BUCKETS).round() as u32;
        let speed = speed_brake_limit(t, speed_kmh)
            .and(speed_kmh)
            .map(|v| v.min(f64::from(t.brake_speed_full_kmh)).round() as u32);
        let fresh = matches!(&self.cache, Some((ct, cb, cs, _)) if ct == t && *cb == bucket && *cs == speed);
        if !fresh {
            self.cache = None;
        }
        let (_, _, _, timeline) = self.cache.get_or_insert_with(|| {
            let steer = f64::from(bucket) / STEER_BUCKETS;
            (
                t.clone(),
                bucket,
                speed,
                brake_timeline_at_speed(t, full_press_ms(t), steer, speed.map(f64::from)),
            )
        });
        timeline
    }

    pub fn show(&mut self, ui: &mut Ui, cx: &Cx, t: &mut Tuning, snap: &Snapshot, now_ms: f64) {
        let (s, d) = (cx.s, Tuning::default());
        theme::card(ui, |ui| {
            response(ui, cx, t, &d);
            if t.brake_speed_assist {
                if let (Some(speed), Some(limit)) =
                    (snap.speed_kmh, speed_brake_limit(t, snap.speed_kmh))
                {
                    let text = fill(
                        s.brake_speed_live,
                        &[
                            ("speed", &cx.lang.num(speed, 0)),
                            ("limit", &cx.lang.pct(limit * t.brake_max_output, 1)),
                        ],
                    );
                    theme::hint(ui, &text);
                } else {
                    theme::hint(ui, s.brake_speed_missing);
                }
            }
        });

        theme::card(ui, |ui| {
            CollapsingHeader::new(s.brake_preview)
                .id_salt("brake_preview")
                .default_open(true)
                .show(ui, |ui| self.plot(ui, cx, t, snap, now_ms));
        });

        theme::card(ui, |ui| {
            CollapsingHeader::new(s.advanced_controls)
                .id_salt("brake_advanced")
                .show(ui, |ui| {
                    theme::hint(ui, s.advanced_hint);
                    fill_and_full(ui, cx, t, &d);
                    decay(ui, cx, t, &d);
                    after_release(ui, cx, t, &d);
                });
        });
        ui.add_space(8.0);
        if ui.button(s.btn_tab_defaults).clicked() {
            *t = brake_defaults(t);
        }
    }

    fn plot(&mut self, ui: &mut Ui, cx: &Cx, t: &Tuning, snap: &Snapshot, now_ms: f64) {
        let steer = if t.brake_trail_enabled {
            snap.frame.steering.abs()
        } else {
            0.0
        };
        let live = self.clock.elapsed(now_ms).map(|ms| [ms, snap.frame.brake]);
        let timeline = self.timeline(t, steer, snap.speed_kmh);
        ui.label(RichText::new(cx.s.timeline).strong())
            .on_hover_text(cx.s.tip_timeline);
        let lang = cx.lang;
        Plot::new("brake_timeline")
            .height(PLOT_HEIGHT)
            .allow_zoom(false)
            .allow_drag(false)
            .allow_scroll(false)
            .allow_boxed_zoom(false)
            .allow_double_click_reset(false)
            .include_y(0.0)
            .include_y(1.0)
            .x_axis_label(cx.s.axis_ms)
            .y_axis_label(cx.s.axis_brake_pct)
            .y_axis_formatter(move |m, _| lang.pct(m.value, 0))
            .show(ui, |plot| {
                for span in &timeline.spans {
                    plot.polygon(span_polygon(span, cx));
                }
                let points = PlotPoints::new(timeline.points.clone());
                let style = LineStyle::dashed_loose();
                plot.line(
                    Line::new("", points)
                        .color(cx.pal.brake)
                        .width(2.0_f32)
                        .style(style),
                );
                plot.vline(VLine::new(cx.s.release_marker, timeline.release_ms));
                if let Some(point) = live {
                    let marker = Points::new(cx.s.now_marker, vec![point])
                        .radius(4.0_f32)
                        .color(cx.pal.accent);
                    plot.points(marker);
                }
            });
        ui.horizontal_wrapped(|ui| {
            for span in &timeline.spans {
                let label = cx.s.phase_names[phase_index(span.phase)];
                ui.label(RichText::new(label).small().color(theme::MUTED))
                    .on_hover_text(format!(
                        "{} – {} {}",
                        lang.num(span.start_ms, 0),
                        lang.num(span.end_ms, 0),
                        cx.s.axis_ms
                    ));
            }
        });
    }
}

fn span_polygon<'a>(span: &PhaseSpan, cx: &Cx) -> Polygon<'a> {
    let (a, b) = (span.start_ms, span.end_ms);
    let corners = vec![[a, 0.0], [b, 0.0], [b, 1.0], [a, 1.0]];
    let tint = phase_tint(span.phase);
    Polygon::new(
        cx.s.phase_names[phase_index(span.phase)],
        PlotPoints::new(corners),
    )
    .fill_color(tint)
    .stroke((0.0, tint))
}

fn response(ui: &mut Ui, cx: &Cx, t: &mut Tuning, d: &Tuning) {
    let s = cx.s;
    ui.label(RichText::new(s.brake_response).strong())
        .on_hover_text(s.brake_help);
    grid(ui, "brake_response", |ui| {
        let ceiling = Param::new(
            s.brake_ceiling,
            s.tip_brake_ceiling,
            d.brake_max_output,
            0.1..=1.0,
            Fmt::PCT0,
        );
        param_row(ui, cx, &ceiling, &mut t.brake_max_output);
        let fill = Param::new(
            s.fill_ms,
            s.tip_fill_ms,
            f64::from(d.brake_fast_apply_ms),
            1.0..=200.0,
            Fmt::Num(0),
        );
        param_row_i32(ui, cx, &fill, &mut t.brake_fast_apply_ms);
        let release = Param::new(
            s.release_ms,
            s.tip_release_ms,
            f64::from(d.brake_fast_release_ms),
            10.0..=500.0,
            Fmt::Num(0),
        );
        param_row_i32(ui, cx, &release, &mut t.brake_fast_release_ms);
        check_row(
            ui,
            cx,
            (s.brake_speed_assist, s.tip_brake_speed_assist),
            &mut t.brake_speed_assist,
            d.brake_speed_assist,
        );
        if t.brake_speed_assist {
            let minimum = Param::new(
                s.brake_speed_min,
                s.tip_brake_speed_assist,
                d.brake_speed_min_ratio,
                ranges::BRAKE_SPEED_MIN_RATIO,
                Fmt::PCT0,
            );
            param_row(ui, cx, &minimum, &mut t.brake_speed_min_ratio);
            let full = Param::new(
                s.brake_speed_full,
                s.tip_brake_speed_assist,
                f64::from(d.brake_speed_full_kmh),
                ranges::span(&ranges::BRAKE_SPEED_FULL_KMH),
                Fmt::Num(0),
            );
            param_row_i32(ui, cx, &full, &mut t.brake_speed_full_kmh);
        }
    });
}

fn advanced_curve(
    ui: &mut Ui,
    cx: &Cx,
    id: &str,
    (title, curve): (&str, &mut Curve),
    display: CurveDisplay,
) {
    CollapsingHeader::new(cx.s.advanced)
        .id_salt(id)
        .show(ui, |ui| {
            curve_editor(ui, title, curve, display, cx.s, cx.lang);
        });
}

fn fill_and_full(ui: &mut Ui, cx: &Cx, t: &mut Tuning, d: &Tuning) {
    let s = cx.s;
    section(ui, s.phase_heads[0]);
    advanced_curve(
        ui,
        cx,
        "brake_fill_adv",
        (s.curve_apply, &mut t.brake_apply_curve),
        CurveDisplay::Normal,
    );
    section(ui, s.phase_heads[1]);
    grid(ui, "brake_full", |ui| {
        let p = Param::new(
            s.hold_ms,
            s.tip_hold_ms,
            f64::from(d.brake_hold_ms),
            100.0..=3000.0,
            Fmt::Num(0),
        );
        param_row_i32(ui, cx, &p, &mut t.brake_hold_ms);
    });
}

fn decay(ui: &mut Ui, cx: &Cx, t: &mut Tuning, d: &Tuning) {
    let s = cx.s;
    section(ui, s.phase_heads[2]);
    grid(ui, "brake_decay", |ui| {
        let ms = Param::new(
            s.decay_ms,
            s.tip_decay_ms,
            f64::from(d.brake_release_total_ms),
            200.0..=5000.0,
            Fmt::Num(0),
        );
        param_row_i32(ui, cx, &ms, &mut t.brake_release_total_ms);
        let exp = Param::new(
            s.decay_exp,
            s.tip_decay_exp,
            d.brake_release_accel_exp,
            0.5..=4.0,
            Fmt::Num(2),
        );
        param_row(ui, cx, &exp, &mut t.brake_release_accel_exp);
        let base = Param::new(
            s.floor_base,
            s.tip_floor_base,
            d.brake_min_ratio_base,
            0.0..=1.0,
            Fmt::PCT0,
        );
        param_row(ui, cx, &base, &mut t.brake_min_ratio_base);
        trail_rows(ui, cx, t, d);
    });
    advanced_curve(
        ui,
        cx,
        "brake_decay_adv",
        (s.curve_decay, &mut t.brake_posthold_curve),
        CurveDisplay::MirrorY,
    );
}

fn trail_rows(ui: &mut Ui, cx: &Cx, t: &mut Tuning, d: &Tuning) {
    let s = cx.s;
    check_row(
        ui,
        cx,
        (s.trail, s.tip_trail),
        &mut t.brake_trail_enabled,
        d.brake_trail_enabled,
    );
    if !t.brake_trail_enabled {
        return;
    }
    let max = Param::new(
        s.floor_max,
        s.tip_floor_max,
        d.brake_min_ratio_max,
        0.0..=1.0,
        Fmt::PCT0,
    );
    param_row(ui, cx, &max, &mut t.brake_min_ratio_max);
    let exp = Param::new(
        s.floor_exp,
        s.tip_floor_exp,
        d.brake_curve_exp,
        0.5..=4.0,
        Fmt::Num(2),
    );
    param_row(ui, cx, &exp, &mut t.brake_curve_exp);
}

fn after_release(ui: &mut Ui, cx: &Cx, t: &mut Tuning, d: &Tuning) {
    let s = cx.s;
    section(ui, s.phase_heads[3]);
    grid(ui, "brake_short_hold", |ui| {
        let ratio = Param::new(
            s.post_hold_ratio,
            s.tip_post_hold_ratio,
            d.brake_after_release_hold_ratio,
            0.0..=0.5,
            Fmt::PCT0,
        );
        param_row(ui, cx, &ratio, &mut t.brake_after_release_hold_ratio);
        let ms = Param::new(
            s.post_hold_ms,
            s.tip_post_hold_ms,
            f64::from(d.brake_after_release_hold_ms),
            0.0..=3000.0,
            Fmt::Num(0),
        );
        param_row_i32(ui, cx, &ms, &mut t.brake_after_release_hold_ms);
        let tap = Param::new(
            s.tap_ms,
            s.tip_tap_ms,
            f64::from(d.brake_tap_ms),
            10.0..=500.0,
            Fmt::Num(0),
        );
        param_row_i32(ui, cx, &tap, &mut t.brake_tap_ms);
    });
}

pub fn brake_defaults(t: &Tuning) -> Tuning {
    let d = Tuning::default();
    Tuning {
        brake_max_output: d.brake_max_output,
        brake_speed_assist: d.brake_speed_assist,
        brake_speed_min_ratio: d.brake_speed_min_ratio,
        brake_speed_full_kmh: d.brake_speed_full_kmh,
        brake_fast_apply_ms: d.brake_fast_apply_ms,
        brake_hold_ms: d.brake_hold_ms,
        brake_release_total_ms: d.brake_release_total_ms,
        brake_release_accel_exp: d.brake_release_accel_exp,
        brake_fast_release_ms: d.brake_fast_release_ms,
        brake_tap_ms: d.brake_tap_ms,
        brake_min_ratio_base: d.brake_min_ratio_base,
        brake_min_ratio_max: d.brake_min_ratio_max,
        brake_curve_exp: d.brake_curve_exp,
        brake_trail_enabled: d.brake_trail_enabled,
        brake_after_release_hold_ratio: d.brake_after_release_hold_ratio,
        brake_after_release_hold_ms: d.brake_after_release_hold_ms,
        brake_apply_curve: d.brake_apply_curve,
        brake_posthold_curve: d.brake_posthold_curve,
        ..t.clone()
    }
}
