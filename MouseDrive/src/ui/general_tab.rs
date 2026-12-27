#![deny(unsafe_code)]

use eframe::egui::{Atom, Button, ComboBox, DragValue, OpenUrl, Ui};
use mousedrive::config::{Config, MOUSE_DPI_RANGE, Tuning, UI_ZOOM_RANGE, ranges};
use mousedrive::control::{Command, Shared, Snapshot};
use mousedrive::input::{self, DeviceFilter, MouseInfo};
use mousedrive::status::Cue;

use super::calibration::Calibration;
use super::keybind::{KeyBinder, KeyField, key_row};
use super::page::{caption, fold, note, quiet_button, rows, under};
use super::param::{Fmt, Param};
use super::rows::{
    check_row, choice_row, combo_row, custom_row, param_row, param_row_i32, tabs, value_row,
};
use super::theme;
#[cfg(feature = "updater")]
use super::update_ui::UpdaterUi;
use super::widgets::Cx;
use crate::lang::{Lang, fill};

const GAME_GUIDE_URL: &str = "https://github.com/MouseDrive/MouseDrive#in-game-settings";
pub const LOOP_INTERVALS_MS: [i32; 6] = [1, 2, 4, 5, 8, 10];
const MOUSE_COMBO_WIDTH: f32 = 320.0;
const VOLUME_FMT: Fmt = Fmt::Pct {
    scale: 0.01,
    decimals: 0,
    per: "",
};
const SHOW_VJOY_DEVICE: bool = cfg!(windows);
const SHOW_CURSOR_LOCK: bool = cfg!(windows);

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    #[default]
    View,
    Connection,
    Keys,
    Sound,
    Game,
}

pub struct Env<'a> {
    pub section: &'a mut Section,
    pub snap: &'a Snapshot,
    pub shared: &'a Shared,
    pub mice: &'a mut Vec<MouseInfo>,
    pub keybind: &'a mut KeyBinder,
    pub calibration: &'a mut Calibration,
    #[cfg(feature = "updater")]
    pub updater: &'a mut UpdaterUi,
}

impl Section {
    const ALL: [Section; 5] = [
        Section::View,
        Section::Connection,
        Section::Keys,
        Section::Sound,
        Section::Game,
    ];
}

pub fn show(ui: &mut Ui, cx: &Cx, cfg: &mut Config, env: Env) {
    pick_section(ui, cx, env.section);
    ui.add_space(8.0);
    if *env.section != Section::Keys && env.keybind.listening() {
        *env.keybind = KeyBinder::default();
    }
    rows(ui, |ui| match *env.section {
        Section::View => {
            view(ui, cx, cfg);
            #[cfg(feature = "updater")]
            env.updater.section(ui, cx, cfg);
        }
        Section::Keys => keys(ui, cx, cfg, env.keybind),
        Section::Sound => feedback(ui, cx, cfg, env.shared),
        Section::Game => game(ui, cx),
        Section::Connection => {
            caption(ui, cx.s.sec_mouse);
            mouse(ui, cx, cfg, env.mice, env.calibration, env.snap);
            caption(ui, cx.s.sec_output);
            output(ui, cx, cfg, env.snap);
        }
    });
}

fn pick_section(ui: &mut Ui, cx: &Cx, section: &mut Section) {
    let s = cx.s;
    let names = [
        s.sec_view,
        s.connection_tools,
        s.sec_keys,
        s.feedback_title,
        s.sec_game,
    ];
    let current = Section::ALL.iter().position(|item| item == section);
    let mut chosen = current.unwrap_or_default();
    tabs(ui, &mut chosen, &names);
    if let Some(item) = Section::ALL.get(chosen) {
        *section = *item;
    }
}

pub fn loop_label(ms: i32) -> String {
    format!("{} Hz ({ms} ms)", 1000 / ms.max(1))
}

fn output(ui: &mut Ui, cx: &Cx, cfg: &mut Config, snap: &Snapshot) {
    let (s, d) = (cx.s, Config::default());
    let labels = LOOP_INTERVALS_MS.map(loop_label);
    let options: Vec<(i32, &str)> = LOOP_INTERVALS_MS
        .into_iter()
        .zip(labels.iter().map(String::as_str))
        .collect();
    combo_row(
        ui,
        cx,
        (s.loop_rate, s.tip_loop_rate),
        &mut cfg.thread_interval_ms,
        &options,
        d.thread_interval_ms,
    );
    let summary = &snap.loop_summary;
    let paused = !snap.capture && snap.binding.is_none();
    let measured = fill(
        if paused {
            s.loop_measured_paused
        } else {
            s.loop_measured
        },
        &[
            ("hz", &cx.lang.num(summary.hz, 0)),
            ("p99", &cx.lang.num(summary.p99_ms, 2)),
        ],
    );
    note(ui, &measured, theme::MUTED);
    if SHOW_VJOY_DEVICE {
        let device = Param::new(
            s.vjoy_device,
            s.tip_vjoy_device,
            f64::from(d.vjoy_device_id),
            1.0..=16.0,
            Fmt::Num(0),
        );
        param_row_i32(ui, cx, &device, &mut cfg.vjoy_device_id);
    }
}

fn mouse(
    ui: &mut Ui,
    cx: &Cx,
    cfg: &mut Config,
    mice: &mut Vec<MouseInfo>,
    calibration: &mut Calibration,
    snap: &Snapshot,
) {
    let (s, d) = (cx.s, Config::default());
    mouse_picker(ui, cx, &mut cfg.mouse_device, mice);
    if snap.device_filter == DeviceFilter::SelectedMissing {
        note(ui, s.det_mouse_missing, theme::WARN);
        if under(ui, |ui| ui.button(s.act_use_all_mice).clicked()) {
            cfg.mouse_device.clear();
        }
    }
    dpi_row(ui, cx, &mut cfg.mouse_dpi, calibration);
    check_row(
        ui,
        cx,
        (s.input_sink, s.tip_input_sink),
        &mut cfg.input_sink_enabled,
        d.input_sink_enabled,
    );
    if !cfg.input_sink_enabled {
        note(ui, s.input_sink_off_warn, theme::ERROR);
    }
    if SHOW_CURSOR_LOCK {
        check_row(
            ui,
            cx,
            (s.cursor_lock, s.tip_cursor_lock),
            &mut cfg.cursor_lock_enabled,
            d.cursor_lock_enabled,
        );
        check_row(
            ui,
            cx,
            (s.cursor_pin, s.tip_cursor_pin),
            &mut cfg.cursor_pin_enabled,
            d.cursor_pin_enabled,
        );
    }
}

fn dpi_row(ui: &mut Ui, cx: &Cx, dpi: &mut i32, calibration: &mut Calibration) {
    let s = cx.s;
    let unknown = s.dpi_unknown;
    value_row(ui, (s.mouse_dpi, s.tip_mouse_dpi), |ui, label| {
        let field = DragValue::new(dpi)
            .range(0..=*MOUSE_DPI_RANGE.end())
            .speed(10.0)
            .update_while_editing(false)
            .prefix(Atom::grow())
            .min_size(ui.spacing().interact_size)
            .custom_formatter(move |v, _| {
                if v < 1.0 {
                    unknown.to_string()
                } else {
                    format!("{v:.0}")
                }
            });
        let field = ui.add(field).labelled_by(label.id);
        if field.on_hover_text(s.tip_mouse_dpi).changed() {
            *dpi = normalize_dpi(*dpi);
        }
        if quiet_button(ui, s.btn_measure).clicked() {
            calibration.open();
        }
    });
}

pub fn normalize_dpi(dpi: i32) -> i32 {
    if dpi <= 0 {
        0
    } else {
        dpi.clamp(*MOUSE_DPI_RANGE.start(), *MOUSE_DPI_RANGE.end())
    }
}

fn mouse_picker(ui: &mut Ui, cx: &Cx, device: &mut String, mice: &mut Vec<MouseInfo>) {
    let s = cx.s;
    let selected = mouse_label(device, mice, s.all_mice);
    custom_row(ui, (s.mouse_device, &selected), |ui, label| {
        ComboBox::from_id_salt("mouse_device")
            .selected_text(&selected)
            .width(ui.available_width().min(MOUSE_COMBO_WIDTH))
            .truncate()
            .show_ui(ui, |ui| {
                ui.selectable_value(device, String::new(), s.all_mice);
                for m in mice.iter() {
                    ui.selectable_value(device, m.path.clone(), &m.label);
                }
            })
            .response
            .labelled_by(label.id)
            .on_hover_text(&selected);
    });
    under(ui, |ui| {
        if ui.button(s.btn_use_last_mouse).clicked()
            && let Some(path) = input::last_moved_device()
        {
            *device = path;
            *mice = input::list_mice();
        }
        if quiet_button(ui, s.btn_refresh).clicked() {
            *mice = input::list_mice();
            input::refresh_filter();
        }
    });
}

pub fn mouse_label(device: &str, mice: &[MouseInfo], all: &str) -> String {
    if device.is_empty() {
        return all.to_string();
    }
    mice.iter()
        .find(|m| m.path.eq_ignore_ascii_case(device))
        .map_or_else(|| input::label_for(device, None), |m| m.label.clone())
}

fn keys(ui: &mut Ui, cx: &Cx, cfg: &mut Config, binder: &mut KeyBinder) {
    let (s, d) = (cx.s, Config::default());
    key_row(ui, cx, binder, KeyField::Capture, cfg, false);
    key_row(ui, cx, binder, KeyField::Throttle, cfg, false);
    key_row(ui, cx, binder, KeyField::Brake, cfg, false);
    key_row(ui, cx, binder, KeyField::Recenter, cfg, true);
    key_row(ui, cx, binder, KeyField::Ab, cfg, true);
    check_row(
        ui,
        cx,
        (s.gear_keys, s.tip_gear_keys),
        &mut cfg.gear_keys_enabled,
        d.gear_keys_enabled,
    );
    if cfg.gear_keys_enabled {
        key_row(ui, cx, binder, KeyField::GearUp, cfg, false);
        key_row(ui, cx, binder, KeyField::GearDown, cfg, false);
    }
    if binder.timed_out() {
        note(ui, s.key_timed_out, theme::WARN);
    }
    let changed = extra_changes(cfg);
    fold(
        ui,
        cx,
        ("extra_axes_keys", s.sec_extra_axes),
        changed,
        |ui| {
            key_row(ui, cx, binder, KeyField::Clutch, cfg, true);
            key_row(ui, cx, binder, KeyField::ClutchBite, cfg, true);
            key_row(ui, cx, binder, KeyField::Handbrake, cfg, true);
            clutch_rows(ui, cx, &mut cfg.tuning);
            handbrake_rows(ui, cx, &mut cfg.tuning);
        },
    );
}

fn extra_changes(cfg: &Config) -> usize {
    let d = Config::default();
    let (t, dt) = (&cfg.tuning, &d.tuning);
    [
        cfg.clutch_key != d.clutch_key,
        cfg.clutch_bite_key != d.clutch_bite_key,
        cfg.handbrake_key != d.handbrake_key,
        t.clutch_ramp_ms != dt.clutch_ramp_ms,
        t.clutch_release_ms != dt.clutch_release_ms,
        t.clutch_bite_point != dt.clutch_bite_point,
        t.handbrake_ramp_ms != dt.handbrake_ramp_ms,
        t.handbrake_release_ms != dt.handbrake_release_ms,
        t.handbrake_max_output != dt.handbrake_max_output,
    ]
    .into_iter()
    .filter(|changed| *changed)
    .count()
}

fn clutch_rows(ui: &mut Ui, cx: &Cx, t: &mut Tuning) {
    let (s, d) = (cx.s, Tuning::default());
    let ramp = Param::new(
        s.clutch_ramp_ms,
        s.tip_clutch_ramp_ms,
        f64::from(d.clutch_ramp_ms),
        ranges::span(&ranges::CLUTCH_RAMP_MS),
        Fmt::Unit(0, "ms"),
    )
    .steps(5.0, 1.0)
    .log();
    param_row_i32(ui, cx, &ramp, &mut t.clutch_ramp_ms);
    let release = Param::new(
        s.clutch_release_ms,
        s.tip_clutch_release_ms,
        f64::from(d.clutch_release_ms),
        ranges::span(&ranges::CLUTCH_RELEASE_MS),
        Fmt::Unit(0, "ms"),
    )
    .steps(5.0, 1.0)
    .log();
    param_row_i32(ui, cx, &release, &mut t.clutch_release_ms);
    let bite = Param::new(
        s.clutch_bite_point,
        s.tip_clutch_bite_point,
        d.clutch_bite_point,
        ranges::CLUTCH_BITE_POINT,
        Fmt::PCT0,
    );
    param_row(ui, cx, &bite, &mut t.clutch_bite_point);
}

fn handbrake_rows(ui: &mut Ui, cx: &Cx, t: &mut Tuning) {
    let (s, d) = (cx.s, Tuning::default());
    let ramp = Param::new(
        s.handbrake_ramp_ms,
        s.tip_handbrake_ramp_ms,
        f64::from(d.handbrake_ramp_ms),
        ranges::span(&ranges::HANDBRAKE_RAMP_MS),
        Fmt::Unit(0, "ms"),
    )
    .steps(5.0, 1.0)
    .log();
    param_row_i32(ui, cx, &ramp, &mut t.handbrake_ramp_ms);
    let release = Param::new(
        s.handbrake_release_ms,
        s.tip_handbrake_release_ms,
        f64::from(d.handbrake_release_ms),
        ranges::span(&ranges::HANDBRAKE_RELEASE_MS),
        Fmt::Unit(0, "ms"),
    )
    .steps(5.0, 1.0)
    .log();
    param_row_i32(ui, cx, &release, &mut t.handbrake_release_ms);
    let max = Param::new(
        s.handbrake_max,
        s.tip_handbrake_max,
        d.handbrake_max_output,
        ranges::HANDBRAKE_MAX_OUTPUT,
        Fmt::PCT0,
    );
    param_row(ui, cx, &max, &mut t.handbrake_max_output);
}

fn feedback(ui: &mut Ui, cx: &Cx, cfg: &mut Config, shared: &Shared) {
    let (s, d) = (cx.s, Config::default());
    check_row(
        ui,
        cx,
        (s.sounds, s.sounds),
        &mut cfg.sounds_enabled,
        d.sounds_enabled,
    );
    if !cfg.sounds_enabled {
        return;
    }
    let volume = Param::new(
        s.volume,
        s.sounds,
        f64::from(d.sound_volume),
        0.0..=100.0,
        VOLUME_FMT,
    )
    .steps(5.0, 1.0);
    param_row_i32(ui, cx, &volume, &mut cfg.sound_volume);
    if under(ui, |ui| ui.button(s.btn_test_sound).clicked()) {
        shared.send(Command::PlayCue(Cue::CaptureOn));
    }
}

fn view(ui: &mut Ui, cx: &Cx, cfg: &mut Config) {
    let (s, d) = (cx.s, Config::default());
    let languages = Lang::ALL.map(|lang| (lang.label(), ""));
    choice_row(
        ui,
        cx,
        (s.language, ""),
        &mut cfg.language,
        &languages,
        d.language,
    );
    check_row(
        ui,
        cx,
        (s.colorblind, s.tip_colorblind),
        &mut cfg.colorblind_palette,
        d.colorblind_palette,
    );
    let zoom =
        Param::new(s.ui_zoom, s.ui_zoom, d.ui_zoom, UI_ZOOM_RANGE, Fmt::PCT0).steps(0.05, 0.01);
    param_row(ui, cx, &zoom, &mut cfg.ui_zoom);
    let exit = (s.exit_on_close, s.tip_exit_on_close);
    check_row(ui, cx, exit, &mut cfg.exit_on_close, d.exit_on_close);
}

fn game(ui: &mut Ui, cx: &Cx) {
    let s = cx.s;
    ui.spacing_mut().item_spacing.y = 8.0;
    ui.add_space(6.0);
    for item in s.game_checklist {
        ui.label(format!("• {item}"));
    }
    ui.add_space(4.0);
    if ui.add(Button::new(s.btn_game_guide)).clicked() {
        ui.ctx().open_url(OpenUrl::new_tab(GAME_GUIDE_URL));
    }
}
