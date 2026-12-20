#![deny(unsafe_code)]

use std::collections::VecDeque;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use eframe::egui::{Button, Color32, Rangef, RichText, Ui};
use egui_plot::{Legend, Line, LineStyle, Plot, PlotPoints, VLine};
use mousedrive::config::Tuning;
use mousedrive::control::Shared;
use mousedrive::disk::{DiskWriter, JobState, Pending};
use mousedrive::ioerr::IoFailure;
use mousedrive::telemetry::{KEEP_MS, Marker, Sample};
use mousedrive::{fsutil, log};

use super::profiles::open_in_file_manager;
use super::widgets::Cx;
use crate::lang::fill;

pub const WINDOWS_S: [u32; 3] = [5, 10, 30];
const DEFAULT_WINDOW_S: u32 = 10;
/// Hides the lines between round values and keeps the others faint.
const GRID_SPACING: Rangef = Rangef {
    min: 24.0,
    max: 600.0,
};
const PLOT_HEIGHT: f32 = 320.0;
const COLUMNS: usize = 400;
const LMB_Y: (f64, f64) = (-1.35, -1.15);
const RMB_Y: (f64, f64) = (-1.65, -1.45);
const CSV_COLUMNS: &str = "seq,t_ms,counts_x,steering_raw,steering_out,throttle_pressed,\
throttle_target,throttle_out,brake_pressed,brake_floor,brake_out,brake_phase,capture,marker,\
speed_kmh,steering_gain,clutch_out,handbrake_out";
const EXPORT_PREFIX: &str = "mousedrive-monitor-";

struct CsvMeta<'a> {
    version: &'a str,
    profile: &'a str,
    unsaved: bool,
    tuning_toml: &'a str,
}

pub struct Export<'a> {
    pub disk: &'a DiskWriter,
    pub profile: &'a str,
    pub unsaved: bool,
    pub tuning: &'a Tuning,
}

pub struct Monitor {
    samples: VecDeque<Sample>,
    last_seq: Option<u64>,
    lost: u64,
    gap_end_seq: Option<u64>,
    frozen: bool,
    window_s: u32,
    changed_at_ms: Option<f64>,
    export: Option<Pending<io::Result<PathBuf>>>,
    exported: Option<Result<PathBuf, IoFailure>>,
}

impl Default for Monitor {
    fn default() -> Self {
        Self {
            samples: VecDeque::new(),
            last_seq: None,
            lost: 0,
            gap_end_seq: None,
            frozen: false,
            window_s: DEFAULT_WINDOW_S,
            changed_at_ms: None,
            export: None,
            exported: None,
        }
    }
}

type Plotted = (f32, f32, f32, f32, f32, f32, bool, bool, bool);

fn plotted(s: &Sample) -> Plotted {
    (
        s.steering_raw,
        s.steering_out,
        s.throttle_out,
        s.brake_out,
        s.clutch_out,
        s.handbrake_out,
        s.throttle_pressed,
        s.brake_pressed,
        s.marker != Marker::None,
    )
}

impl Monitor {
    pub fn pull(&mut self, shared: &Shared) {
        if self.frozen {
            return;
        }
        let first_new = self.samples.len();
        let lost = shared.append_monitor(self.last_seq, &mut self.samples);
        if self.samples.len() == first_new {
            return;
        }
        self.record_loss(lost);
        self.settle(first_new);
    }

    fn record_loss(&mut self, lost: u64) {
        if lost == 0 {
            return;
        }
        self.lost = self.lost.saturating_add(lost);
        self.gap_end_seq = self
            .last_seq
            .map(|seq| seq.saturating_add(lost).saturating_add(1));
    }

    fn settle(&mut self, first_new: usize) {
        self.note_changes(first_new);
        let Some(last) = self.samples.back() else {
            return;
        };
        self.last_seq = Some(last.seq);
        let oldest = last.t_ms - KEEP_MS;
        let cut = self.samples.partition_point(|s| s.t_ms < oldest);
        self.samples.drain(..cut);
        self.forget_gap_out_of_view();
    }

    fn note_changes(&mut self, first_new: usize) {
        let recent = self.samples.range(first_new.saturating_sub(1)..);
        let changed = recent
            .clone()
            .zip(recent.skip(1))
            .rev()
            .find(|(a, b)| plotted(a) != plotted(b))
            .map(|(_, b)| b.t_ms);
        if changed.is_some() {
            self.changed_at_ms = changed;
        }
    }

    pub fn moving(&self) -> bool {
        let window_ms = f64::from(self.window_s) * 1000.0;
        match (self.frozen, self.changed_at_ms, self.samples.back()) {
            (false, Some(at), Some(last)) => last.t_ms - at <= window_ms,
            _ => false,
        }
    }

    fn forget_gap_out_of_view(&mut self) {
        let first = self.samples.front().map(|s| s.seq);
        if self
            .gap_end_seq
            .is_some_and(|end| first.is_some_and(|seq| seq >= end))
        {
            self.lost = 0;
            self.gap_end_seq = None;
        }
    }

    pub fn release(&mut self) {
        if self.frozen {
            return;
        }
        self.samples = VecDeque::new();
        self.last_seq = None;
        self.lost = 0;
        self.gap_end_seq = None;
        self.changed_at_ms = None;
    }

    pub fn show(&mut self, ui: &mut Ui, cx: &Cx, export: &Export) {
        self.controls(ui, cx, export);
        self.export_result(ui, cx);
        let Some(latest) = self.samples.back().map(|s| s.t_ms) else {
            super::theme::hint(ui, cx.s.monitor_empty);
            return;
        };
        let t0 = latest - f64::from(self.window_s) * 1000.0;
        let start = self.samples.partition_point(|s| s.t_ms < t0);
        let graph = Graph::new(self.samples.range(start..), t0, latest);
        let weak = ui.visuals().weak_text_color();
        Plot::new("input_monitor")
            .height((ui.available_height() - 12.).clamp(200., PLOT_HEIGHT * 1.5))
            .allow_zoom(false)
            .allow_drag(false)
            .allow_scroll(false)
            .allow_boxed_zoom(false)
            .allow_double_click_reset(false)
            .grid_spacing(GRID_SPACING)
            .include_x(-f64::from(self.window_s))
            .include_x(0.0)
            .include_y(LMB_Y.0.min(RMB_Y.0))
            .include_y(1.05)
            .x_axis_label(cx.s.axis_seconds)
            .legend(Legend::default())
            .show(ui, |plot| {
                for line in traces(&graph, cx, weak) {
                    plot.line(line);
                }
                for (time, marker) in graph.markers {
                    if let Some(name) = marker_name(marker, cx) {
                        plot.vline(VLine::new(name, (time - latest) / 1000.0));
                    }
                }
            });
    }

    fn controls(&mut self, ui: &mut Ui, cx: &Cx, export: &Export) {
        ui.horizontal_wrapped(|ui| {
            let label = if self.frozen {
                cx.s.resume
            } else {
                cx.s.freeze
            };
            if super::theme::primary_button(ui, label).clicked() {
                self.frozen = !self.frozen;
            }
            ui.label(cx.s.window_secs);
            for w in WINDOWS_S {
                ui.selectable_value(&mut self.window_s, w, format!("{w} {}", cx.s.axis_seconds));
            }
            let ready = !self.samples.is_empty() && self.export.is_none();
            let save = ui
                .add_enabled(ready, Button::new(cx.s.btn_save_csv))
                .on_hover_text(cx.s.tip_save_csv);
            if save.clicked() {
                self.start_export(export);
            }
            if self.export.is_some() {
                ui.spinner();
                ui.label(RichText::new(cx.s.saving).weak());
            }
        });
        if self.lost > 0 {
            let text = fill(cx.s.monitor_lost, &[("n", &self.lost.to_string())]);
            super::theme::hint(ui, &text);
        }
    }

    pub fn exporting(&self) -> bool {
        self.export.is_some()
    }

    fn start_export(&mut self, export: &Export) {
        let samples = self.samples.clone();
        let profile = export.profile.to_owned();
        let unsaved = export.unsaved;
        let tuning = export.tuning.clone();
        let name = export_file_name(&log::timestamp(SystemTime::now()));
        self.exported = None;
        self.export = Some(export.disk.submit(move || {
            let tuning_toml = tuning.to_toml().unwrap_or_else(|e| {
                log::warn(&format!("profil ayarları CSV başlığına yazılamadı: {e}"));
                String::new()
            });
            let meta = CsvMeta {
                version: env!("CARGO_PKG_VERSION"),
                profile: &profile,
                unsaved,
                tuning_toml: &tuning_toml,
            };
            write_export(&name, &samples, &meta)
        }));
    }

    pub fn collect_export(&mut self) {
        let Some(pending) = &self.export else {
            return;
        };
        self.exported = match pending.state() {
            JobState::Running => return,
            JobState::Done(result) => Some(result.map_err(IoFailure::from)),
            JobState::Lost => Some(Err(IoFailure::from_kind(io::ErrorKind::Interrupted))),
        };
        self.export = None;
    }

    fn export_result(&self, ui: &mut Ui, cx: &Cx) {
        match &self.exported {
            None => {}
            Some(Ok(path)) => saved_line(ui, cx, path),
            Some(Err(error)) => {
                let text = fill(cx.s.csv_failed, &[("error", &cx.s.io_failure(*error))]);
                ui.label(RichText::new(text).color(ui.visuals().error_fg_color));
            }
        }
    }
}

fn saved_line(ui: &mut Ui, cx: &Cx, path: &Path) {
    ui.horizontal_wrapped(|ui| {
        let shown = path.display().to_string();
        ui.label(RichText::new(fill(cx.s.csv_saved, &[("path", &shown)])).weak());
        if let Some(dir) = path.parent()
            && ui.small_button(cx.s.btn_open_folder_short).clicked()
            && let Err(e) = open_in_file_manager(dir)
        {
            log::warn(&format!("klasör açılamadı ({}): {e}", dir.display()));
        }
    });
}

fn write_export(name: &str, samples: &VecDeque<Sample>, meta: &CsvMeta) -> io::Result<PathBuf> {
    let dir = log::log_dir().ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(name);
    let result = fsutil::write_new_with(&path, None, |file| {
        let mut out = BufWriter::with_capacity(64 * 1024, file);
        write_csv(&mut out, samples, meta)?;
        out.flush()
    });
    match result {
        Ok(()) => {
            log::info(&format!(
                "input monitor CSV olarak kaydedildi: {}",
                path.display()
            ));
            Ok(path)
        }
        Err(e) => {
            log::error(&format!(
                "input monitor CSV kaydedilemedi ({}): {e}",
                path.display()
            ));
            Err(e)
        }
    }
}

fn export_file_name(timestamp: &str) -> String {
    let safe: String = timestamp
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    format!("{EXPORT_PREFIX}{safe}.csv")
}

fn flag(value: bool) -> u8 {
    u8::from(value)
}

fn marker_label(marker: Marker) -> &'static str {
    match marker {
        Marker::None => "",
        Marker::CaptureOn => "CaptureOn",
        Marker::CaptureOff => "CaptureOff",
        Marker::ProfileChanged => "ProfileChanged",
    }
}

fn write_csv<'a>(
    out: &mut impl Write,
    samples: impl IntoIterator<Item = &'a Sample>,
    meta: &CsvMeta,
) -> io::Result<()> {
    let unsaved = if meta.unsaved {
        " (unsaved changes)"
    } else {
        ""
    };
    write!(
        out,
        "# MouseDrive v{} input monitor\n# profile: {}{unsaved}\n# profile settings:\n",
        meta.version, meta.profile
    )?;
    for line in meta.tuning_toml.lines() {
        writeln!(out, "# {line}")?;
    }
    writeln!(out, "{CSV_COLUMNS}")?;
    for s in samples {
        write!(
            out,
            "{},{},{},{},{},{},{},{},{},{},{},{:?},{},{},",
            s.seq,
            s.t_ms,
            s.counts_x,
            s.steering_raw,
            s.steering_out,
            flag(s.throttle_pressed),
            s.throttle_target,
            s.throttle_out,
            flag(s.brake_pressed),
            s.brake_floor,
            s.brake_out,
            s.brake_phase,
            flag(s.capture),
            marker_label(s.marker),
        )?;
        if let Some(speed) = s.speed_kmh {
            write!(out, "{speed}")?;
        }
        writeln!(
            out,
            ",{},{},{}",
            s.steering_gain, s.clutch_out, s.handbrake_out
        )?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Channel {
    Raw,
    Steering,
    Throttle,
    Brake,
    ThrottleButton,
    BrakeButton,
    Clutch,
    Handbrake,
}

type Values = [f32; 8];

impl Channel {
    fn values(s: &Sample) -> Values {
        [
            s.steering_raw,
            s.steering_out,
            s.throttle_out,
            s.brake_out,
            flag(s.throttle_pressed) as f32,
            flag(s.brake_pressed) as f32,
            s.clutch_out,
            s.handbrake_out,
        ]
    }
}

struct Graph {
    columns: Vec<Option<(Values, Values)>>,
    markers: Vec<(f64, Marker)>,
    has_clutch: bool,
    has_handbrake: bool,
    t0: f64,
    t1: f64,
}

impl Graph {
    fn new<'a>(samples: impl Iterator<Item = &'a Sample>, t0: f64, t1: f64) -> Self {
        let mut graph = Self {
            columns: vec![None; COLUMNS],
            markers: Vec::new(),
            has_clutch: false,
            has_handbrake: false,
            t0,
            t1,
        };
        if t1 <= t0 {
            return graph;
        }
        let scale = COLUMNS as f64 / (t1 - t0);
        for s in samples.filter(|s| s.t_ms >= t0 && s.t_ms <= t1) {
            if s.marker != Marker::None {
                graph.markers.push((s.t_ms, s.marker));
            }
            graph.has_clutch |= s.clutch_out > 0.0;
            graph.has_handbrake |= s.handbrake_out > 0.0;
            let column = (((s.t_ms - t0) * scale) as usize).min(COLUMNS - 1);
            let values = Channel::values(s);
            match &mut graph.columns[column] {
                None => graph.columns[column] = Some((values, values)),
                Some((lo, hi)) => {
                    for (i, v) in values.into_iter().enumerate() {
                        lo[i] = lo[i].min(v);
                        hi[i] = hi[i].max(v);
                    }
                }
            }
        }
        graph
    }

    fn trace<'a>(&self, channel: Channel) -> PlotPoints<'a> {
        let (off, on) = match channel {
            Channel::ThrottleButton => LMB_Y,
            Channel::BrakeButton => RMB_Y,
            _ => (0., 1.),
        };
        let i = channel as usize;
        let width = (self.t1 - self.t0) / COLUMNS as f64;
        let mut points = Vec::with_capacity(2 * COLUMNS);
        for (col, bounds) in self.columns.iter().enumerate() {
            if let Some((lo, hi)) = bounds {
                let x = (self.t0 + (col as f64 + 0.5) * width - self.t1) / 1000.0;
                points.push([x, off + f64::from(lo[i]) * (on - off)]);
                points.push([x, off + f64::from(hi[i]) * (on - off)]);
            }
        }
        PlotPoints::new(points)
    }
}

fn traces<'a>(graph: &Graph, cx: &Cx, weak: Color32) -> Vec<Line<'a>> {
    let s = cx.s;
    let mut lines = vec![
        Line::new(s.tr_steer_raw, graph.trace(Channel::Raw)).color(weak),
        Line::new(s.tr_steer_out, graph.trace(Channel::Steering))
            .color(cx.pal.steering)
            .width(1.5_f32),
        Line::new(s.tr_throttle, graph.trace(Channel::Throttle))
            .color(cx.pal.throttle)
            .width(1.5_f32),
        Line::new(s.tr_brake, graph.trace(Channel::Brake))
            .color(cx.pal.brake)
            .width(1.5_f32)
            .style(LineStyle::dashed_loose()),
        Line::new(s.tr_lmb, graph.trace(Channel::ThrottleButton)).color(cx.pal.throttle),
        Line::new(s.tr_rmb, graph.trace(Channel::BrakeButton))
            .color(cx.pal.brake)
            .style(LineStyle::dashed_loose()),
    ];
    if graph.has_clutch {
        lines.push(
            Line::new(s.tr_clutch, graph.trace(Channel::Clutch))
                .color(cx.pal.clutch)
                .width(1.5_f32),
        );
    }
    if graph.has_handbrake {
        lines.push(
            Line::new(s.tr_handbrake, graph.trace(Channel::Handbrake))
                .color(cx.pal.handbrake)
                .width(1.5_f32)
                .style(LineStyle::dashed_loose()),
        );
    }
    lines
}

fn marker_name(marker: Marker, cx: &Cx) -> Option<&'static str> {
    match marker {
        Marker::None => None,
        Marker::CaptureOn => Some(cx.s.mk_capture_on),
        Marker::CaptureOff => Some(cx.s.mk_capture_off),
        Marker::ProfileChanged => Some(cx.s.mk_profile),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combined_columns_match_individual_traces_including_spikes_and_gaps() {
        use mousedrive::telemetry::decimate_min_max;
        let rows: Vec<_> = (-1..=1001)
            .map(|i| Sample {
                t_ms: i as f64,
                steering_raw: i as f32 / 500. - 1.,
                steering_out: if i == 7 { -1. } else { 0.25 },
                throttle_pressed: i == 8,
                brake_pressed: i % 7 == 0,
                throttle_out: (i % 11) as f32 / 11.,
                brake_out: (i % 5) as f32 / 5.,
                clutch_out: if i == 1000 { 1. } else { 0. },
                handbrake_out: if i == 0 { 1. } else { 0. },
                marker: if i == 0 || i == 1000 {
                    Marker::CaptureOn
                } else {
                    Marker::None
                },
                ..Default::default()
            })
            .filter(|s| !(250.0..=500.0).contains(&s.t_ms))
            .collect();
        let graph = Graph::new(rows.iter(), 0., 1000.);
        assert!(graph.has_clutch && graph.has_handbrake);
        assert_eq!(
            graph.markers,
            [(0., Marker::CaptureOn), (1000., Marker::CaptureOn)]
        );
        for i in 0..8 {
            let expected = decimate_min_max(&rows, 0., 1000., COLUMNS, |s| Channel::values(s)[i]);
            for (column, expected) in graph.columns.iter().zip(expected) {
                assert_eq!(column.map(|(low, high)| (low[i], high[i])), expected);
            }
        }
        let inner = Graph::new(rows.iter(), 1., 999.);
        assert!(!inner.has_clutch && !inner.has_handbrake && inner.markers.is_empty());
    }

    #[test]
    fn history_trims_only_expired_rows_and_keeps_frozen_exports_in_order() {
        let mut monitor = Monitor::default();
        monitor.samples.reserve(5);
        for i in 0..50 {
            let start = monitor.samples.len();
            monitor.samples.push_back(Sample {
                seq: i,
                t_ms: i as f64 * 10000.,
                brake_pressed: i % 2 == 0,
                ..Default::default()
            });
            monitor.settle(start);
        }
        assert!(monitor.moving());
        assert_eq!(monitor.changed_at_ms, Some(490000.));
        monitor.frozen = true;
        monitor.release();
        assert!(!monitor.moving());
        assert!(monitor.samples.iter().map(|s| s.seq).eq(46..50));
        let saved = monitor.samples.clone();
        monitor.frozen = false;
        monitor.record_loss(3);
        monitor.samples.push_back(Sample {
            seq: 53,
            t_ms: 500000.,
            ..Default::default()
        });
        monitor.settle(4);
        assert_eq!(monitor.lost, 3);
        monitor.samples.push_back(Sample {
            seq: 54,
            t_ms: 530000.,
            ..Default::default()
        });
        monitor.settle(4);
        assert_eq!(monitor.lost, 0);
        monitor.release();
        assert!(monitor.samples.is_empty());
        let meta = CsvMeta {
            version: "test",
            profile: "P",
            unsaved: true,
            tuning_toml: "a\nb",
        };
        let mut bytes = Vec::new();
        write_csv(&mut bytes, &saved, &meta).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("# profile: P (unsaved changes)\n# profile settings:\n# a\n# b\n"));
        assert!(
            text.lines()
                .skip(6)
                .map(|line| line.split(',').next().unwrap())
                .eq(["46", "47", "48", "49"])
        );
    }

    #[test]
    fn csv_propagates_write_errors_and_keeps_marker_labels() {
        let meta = CsvMeta {
            version: "1",
            profile: "P",
            unsaved: false,
            tuning_toml: "",
        };
        let rows = [
            Marker::CaptureOn,
            Marker::CaptureOff,
            Marker::ProfileChanged,
        ]
        .map(|marker| Sample {
            marker,
            ..Default::default()
        });
        let mut short = [0; 200];
        assert_eq!(
            write_csv(&mut short.as_mut_slice(), &rows, &meta)
                .unwrap_err()
                .kind(),
            io::ErrorKind::WriteZero
        );
        let mut bytes = Vec::new();
        write_csv(&mut bytes, &rows, &meta).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        for s in rows {
            assert!(text.contains(&format!(",{:?},,", s.marker)));
        }
    }

    #[test]
    fn csv_distinguishes_missing_speed_from_a_stopped_car() {
        let rows = [
            Sample::default(),
            Sample {
                speed_kmh: Some(0.),
                steering_gain: 0.8,
                ..Default::default()
            },
            Sample {
                speed_kmh: Some(200.),
                clutch_out: 0.45,
                handbrake_out: 1.,
                steering_gain: 0.6,
                ..Default::default()
            },
        ];
        let meta = CsvMeta {
            version: "test",
            profile: "test",
            unsaved: false,
            tuning_toml: "",
        };
        let mut bytes = Vec::new();
        write_csv(&mut bytes, &rows, &meta).unwrap();
        let csv = String::from_utf8(bytes).unwrap();
        let mut data = csv.lines().filter(|line| !line.starts_with('#'));
        let header = data.next().unwrap();
        assert!(header.ends_with("marker,speed_kmh,steering_gain,clutch_out,handbrake_out"));
        for suffix in [",,1,0,0", ",0,0.8,0,0", ",200,0.6,0.45,1"] {
            let row = data.next().unwrap();
            assert_eq!(row.split(',').count(), header.split(',').count());
            assert!(row.ends_with(suffix));
        }
    }
}
