#![deny(unsafe_code)]

use std::ops::RangeInclusive;

use eframe::egui::Ui;
use mousedrive::config::{Tuning, ranges};
use mousedrive::control::Snapshot;
use mousedrive::logic::{BrakePhase, speed_brake_limit};
use mousedrive::preview::{BrakeTimeline, brake_timeline_at_speed, full_press_ms};

use super::graph::Graph;
use super::page::{caption, fold, note, rows};
use super::param::{Fmt, Param};
use super::rows::{RowState, check_row, param_row, param_row_i32};
use super::theme;
use super::throttle_tab::curve_group;
use super::widgets::Cx;
use crate::curve_editor::CurveDisplay;
use crate::lang::fill;

const STEER_BUCKETS: f64 = 50.0;
/// The live car speed comes from shared memory that ACC only offers on Windows.
const SPEED_ASSIST_AVAILABLE: bool = cfg!(windows);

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

/// The part of the timeline that shows the selected setting best. Filling and releasing take
/// milliseconds of a press that lasts seconds, so they get the graph to themselves.
#[derive(Clone, Debug, PartialEq)]
struct View {
    /// The moment that reads as 0 ms.
    origin: f64,
    range: RangeInclusive<f64>,
    phase: Option<BrakePhase>,
}

impl View {
    fn new(timeline: &BrakeTimeline, selected: Option<BrakePhase>) -> Self {
        let span = |phase| timeline.spans.iter().find(|span| span.phase == phase);
        let end = timeline.spans.last().map_or(1.0, |span| span.end_ms);
        // A hold of 0 ms has no place of its own; it belongs to the release then.
        let phase = selected.map(|phase| match phase {
            BrakePhase::ShortHold if span(phase).is_none() => BrakePhase::Release,
            phase => phase,
        });
        let (origin, range) = match phase {
            Some(BrakePhase::Fill) => {
                let filled = span(BrakePhase::Fill).map_or(0.0, |span| span.end_ms);
                (0.0, -20.0..=(filled * 1.6).max(150.0))
            }
            Some(BrakePhase::ShortHold | BrakePhase::Release) => {
                let tail = end - timeline.release_ms;
                (timeline.release_ms, -40.0..=(tail * 1.2).max(260.0))
            }
            _ => (0.0, 0.0..=end.max(1.0)),
        };
        Self {
            origin,
            range,
            phase,
        }
    }
}

#[derive(Default)]
pub struct BrakeTab {
    clock: BrakeClock,
    cache: Option<(Tuning, u32, Option<u32>, BrakeTimeline)>,
    /// What the selected row changes. The graph comes first, so it follows a frame later.
    selected: Option<BrakePhase>,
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

    /// Brake pressure over one long press, with the phase of the selected row marked.
    pub fn graph(&mut self, ui: &mut Ui, cx: &Cx, t: &Tuning, snap: &Snapshot, now_ms: f64) {
        let steer = if t.brake_trail_enabled {
            snap.frame.steering.abs()
        } else {
            0.0
        };
        let live = self.clock.elapsed(now_ms);
        let selected = self.selected;
        let timeline = self.timeline(t, steer, snap.speed_kmh);
        let View {
            origin,
            range,
            phase,
        } = View::new(timeline, selected);
        let (s, lang) = (cx.s, cx.lang);
        let levels = [lang.pct(0.0, 0), lang.pct(1.0, 0)];
        let graph = Graph::new(ui, s.tip_timeline, range, levels);
        for span in &timeline.spans {
            let name = s.phase_names[phase_index(span.phase)];
            let (from, to) = (span.start_ms - origin, span.end_ms - origin);
            graph.stretch(from, to, name, phase == Some(span.phase));
        }
        graph.scale(|ms| {
            let unit = if ms == 0.0 { " ms" } else { "" };
            format!("{}{unit}", lang.num(ms, 0))
        });
        let points: Vec<[f64; 2]> = timeline
            .points
            .iter()
            .map(|&[ms, v]| [ms - origin, v])
            .collect();
        graph.line(&points, cx.pal.brake);
        if let Some(ms) = live {
            graph.marker([ms - origin, snap.frame.brake]);
        }
        graph.response.on_hover_text(s.tip_timeline);
    }

    pub fn show(&mut self, ui: &mut Ui, cx: &Cx, t: &mut Tuning, snap: &Snapshot) {
        let (s, d) = (cx.s, Tuning::default());
        let mut marks = Marks(None);
        rows(ui, |ui| {
            main_rows(ui, cx, t, &d, &mut marks);
            assist_rows(ui, cx, t, &d, snap, SPEED_ASSIST_AVAILABLE);
            let changed = advanced_changes(t, &d);
            fold(ui, cx, ("brake_advanced", s.advanced), changed, |ui| {
                full_rows(ui, cx, t, &d, &mut marks);
                decay_rows(ui, cx, t, &d, &mut marks);
                release_rows(ui, cx, t, &d, &mut marks);
                let fill = (s.curve_apply, &mut t.brake_apply_curve);
                curve_group(ui, cx, fill.0, fill.1, CurveDisplay::Normal);
                let decay = (s.curve_decay, &mut t.brake_posthold_curve);
                curve_group(ui, cx, decay.0, decay.1, CurveDisplay::MirrorY);
            });
        });
        if self.selected != marks.0 {
            self.selected = marks.0;
            ui.ctx().request_repaint();
        }
    }
}

/// Collects which phase the selected row belongs to.
struct Marks(Option<BrakePhase>);

impl Marks {
    fn add(&mut self, phase: BrakePhase, row: RowState) {
        if row.selected {
            self.0 = Some(phase);
        }
    }
}

fn advanced_changes(t: &Tuning, d: &Tuning) -> usize {
    let trail = t.brake_trail_enabled;
    [
        t.brake_hold_ms != d.brake_hold_ms,
        t.brake_release_total_ms != d.brake_release_total_ms,
        t.brake_release_accel_exp != d.brake_release_accel_exp,
        t.brake_min_ratio_base != d.brake_min_ratio_base,
        t.brake_trail_enabled != d.brake_trail_enabled,
        trail && t.brake_min_ratio_max != d.brake_min_ratio_max,
        trail && t.brake_curve_exp != d.brake_curve_exp,
        t.brake_after_release_hold_ratio != d.brake_after_release_hold_ratio,
        t.brake_after_release_hold_ms != d.brake_after_release_hold_ms,
        t.brake_tap_ms != d.brake_tap_ms,
        t.brake_apply_curve != d.brake_apply_curve,
        t.brake_posthold_curve != d.brake_posthold_curve,
    ]
    .into_iter()
    .filter(|changed| *changed)
    .count()
}

fn main_rows(ui: &mut Ui, cx: &Cx, t: &mut Tuning, d: &Tuning, marks: &mut Marks) {
    let s = cx.s;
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
        Fmt::Unit(0, "ms"),
    )
    .steps(5.0, 1.0)
    .log();
    let row = param_row_i32(ui, cx, &fill, &mut t.brake_fast_apply_ms);
    marks.add(BrakePhase::Fill, row);
    let release = Param::new(
        s.release_ms,
        s.tip_release_ms,
        f64::from(d.brake_fast_release_ms),
        10.0..=500.0,
        Fmt::Unit(0, "ms"),
    )
    .steps(5.0, 1.0)
    .log();
    let row = param_row_i32(ui, cx, &release, &mut t.brake_fast_release_ms);
    marks.add(BrakePhase::Release, row);
}

/// Without `available` the switch is locked. It still shows the stored value, which a profile
/// keeps for Windows.
pub(super) fn assist_rows(
    ui: &mut Ui,
    cx: &Cx,
    t: &mut Tuning,
    d: &Tuning,
    snap: &Snapshot,
    available: bool,
) {
    let s = cx.s;
    ui.add_enabled_ui(available, |ui| {
        check_row(
            ui,
            cx,
            (s.brake_speed_assist, s.tip_brake_speed_assist),
            &mut t.brake_speed_assist,
            d.brake_speed_assist,
        );
    });
    if !available {
        note(ui, s.brake_speed_windows_only, theme::WARN);
        return;
    }
    if !t.brake_speed_assist {
        return;
    }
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
        Fmt::Unit(0, s.unit_kmh),
    )
    .steps(5.0, 1.0);
    param_row_i32(ui, cx, &full, &mut t.brake_speed_full_kmh);
    let live = snap.speed_kmh.zip(speed_brake_limit(t, snap.speed_kmh));
    let text = live.map_or_else(
        || s.brake_speed_missing.to_string(),
        |(speed, limit)| {
            let limit = cx.lang.pct(limit * t.brake_max_output, 1);
            let speed = cx.lang.num(speed, 0);
            fill(s.brake_speed_live, &[("speed", &speed), ("limit", &limit)])
        },
    );
    note(ui, &text, theme::MUTED);
}

fn full_rows(ui: &mut Ui, cx: &Cx, t: &mut Tuning, d: &Tuning, marks: &mut Marks) {
    let s = cx.s;
    caption(ui, s.phase_names[phase_index(BrakePhase::Full)]);
    let hold = Param::new(
        s.hold_ms,
        s.tip_hold_ms,
        f64::from(d.brake_hold_ms),
        100.0..=3000.0,
        Fmt::Unit(0, "ms"),
    )
    .steps(50.0, 10.0);
    let row = param_row_i32(ui, cx, &hold, &mut t.brake_hold_ms);
    marks.add(BrakePhase::Full, row);
}

fn decay_rows(ui: &mut Ui, cx: &Cx, t: &mut Tuning, d: &Tuning, marks: &mut Marks) {
    let s = cx.s;
    caption(ui, s.phase_names[phase_index(BrakePhase::Decay)]);
    let ms = Param::new(
        s.decay_ms,
        s.tip_decay_ms,
        f64::from(d.brake_release_total_ms),
        200.0..=5000.0,
        Fmt::Unit(0, "ms"),
    )
    .steps(50.0, 10.0);
    let mut mark = |row| marks.add(BrakePhase::Decay, row);
    mark(param_row_i32(ui, cx, &ms, &mut t.brake_release_total_ms));
    let exp = Param::new(
        s.decay_exp,
        s.tip_decay_exp,
        d.brake_release_accel_exp,
        0.5..=4.0,
        Fmt::Num(2),
    )
    .steps(0.05, 0.01);
    mark(param_row(ui, cx, &exp, &mut t.brake_release_accel_exp));
    let base = Param::new(
        s.floor_base,
        s.tip_floor_base,
        d.brake_min_ratio_base,
        0.0..=1.0,
        Fmt::PCT0,
    );
    mark(param_row(ui, cx, &base, &mut t.brake_min_ratio_base));
    mark(check_row(
        ui,
        cx,
        (s.trail, s.tip_trail),
        &mut t.brake_trail_enabled,
        d.brake_trail_enabled,
    ));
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
    mark(param_row(ui, cx, &max, &mut t.brake_min_ratio_max));
    let exp = Param::new(
        s.floor_exp,
        s.tip_floor_exp,
        d.brake_curve_exp,
        0.5..=4.0,
        Fmt::Num(2),
    )
    .steps(0.05, 0.01);
    mark(param_row(ui, cx, &exp, &mut t.brake_curve_exp));
}

fn release_rows(ui: &mut Ui, cx: &Cx, t: &mut Tuning, d: &Tuning, marks: &mut Marks) {
    let s = cx.s;
    caption(ui, s.phase_names[phase_index(BrakePhase::Release)]);
    let mut mark = |row| marks.add(BrakePhase::ShortHold, row);
    let ratio = Param::new(
        s.post_hold_ratio,
        s.tip_post_hold_ratio,
        d.brake_after_release_hold_ratio,
        0.0..=0.5,
        Fmt::PCT0,
    );
    let value = &mut t.brake_after_release_hold_ratio;
    mark(param_row(ui, cx, &ratio, value));
    let ms = Param::new(
        s.post_hold_ms,
        s.tip_post_hold_ms,
        f64::from(d.brake_after_release_hold_ms),
        0.0..=3000.0,
        Fmt::Unit(0, "ms"),
    )
    .steps(50.0, 10.0)
    .zero(s.switch_off);
    let value = &mut t.brake_after_release_hold_ms;
    mark(param_row_i32(ui, cx, &ms, value));
    let tap = Param::new(
        s.tap_ms,
        s.tip_tap_ms,
        f64::from(d.brake_tap_ms),
        10.0..=500.0,
        Fmt::Unit(0, "ms"),
    )
    .steps(5.0, 1.0)
    .log();
    mark(param_row_i32(ui, cx, &tap, &mut t.brake_tap_ms));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn timeline(t: &Tuning) -> BrakeTimeline {
        brake_timeline_at_speed(t, full_press_ms(t), 0.0, None)
    }

    #[test]
    fn a_short_phase_fills_the_graph_while_its_row_is_selected() {
        let t = Tuning::default();
        let timeline = timeline(&t);
        let share = |view: &View, ms: f64| ms / (view.range.end() - view.range.start());
        let whole = View::new(&timeline, None);
        let fill = f64::from(t.brake_fast_apply_ms);
        assert!(share(&whole, fill) < 0.01);
        let zoomed = View::new(&timeline, Some(BrakePhase::Fill));
        assert!(share(&zoomed, fill) > 0.05);
        let release = View::new(&timeline, Some(BrakePhase::Release));
        assert_eq!(release.origin, timeline.release_ms);
        assert!(share(&release, f64::from(t.brake_fast_release_ms)) > 0.15);
        let decay = View::new(&timeline, Some(BrakePhase::Decay));
        assert_eq!(decay.range, whole.range);
    }

    #[test]
    fn a_missing_short_hold_points_at_the_release() {
        let t = Tuning {
            brake_after_release_hold_ms: 0,
            ..Tuning::default()
        };
        let view = View::new(&timeline(&t), Some(BrakePhase::ShortHold));
        assert_eq!(view.phase, Some(BrakePhase::Release));
    }
}
