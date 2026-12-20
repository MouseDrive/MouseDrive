#![deny(unsafe_code)]

#[cfg(target_os = "linux")]
mod linux;

#[cfg(windows)]
use std::path::{Path, PathBuf};

use super::theme;
#[cfg(target_os = "linux")]
use eframe::egui::Context;
use eframe::egui::{Align2, DragValue, FontId, OpenUrl, RichText, Ui, vec2};
use mousedrive::control::{Command, SetupInfo, Shared, Snapshot};
use mousedrive::setup::{
    Check, CheckId, CheckState, DeviceState, OpenErrorKind, Owner, SetupReport, format_version,
};
use mousedrive::status::{AppStatus, Connection};

use super::notices::Notices;
use super::widgets::{Cx, bar, steering_bar};
use crate::lang::{Strings, fill};
#[cfg(target_os = "linux")]
pub use linux::binds_keyboard_keys;
#[cfg(target_os = "linux")]
use linux::mouse_blocked;

#[cfg(windows)]
const SETUP_LINK_URL: &str = "https://github.com/BrunnerInnovation/vJoy/releases/tag/v2.2.2.0";
#[cfg(windows)]
const VJOY_CONF_EXE: &str = "vJoyConf.exe";
#[cfg(windows)]
const VJOY_DEFAULT_DIR: &str = r"C:\Program Files\vJoy\x64";

#[cfg(target_os = "linux")]
const SETUP_LINK_URL: &str = "https://github.com/MouseDrive/MouseDrive#linux";

const STEP_INDENT: f32 = 24.0;
const STEP_TITLE: f32 = 18.0;
const SHOW_VERSIONS: bool = cfg!(windows);
const SHOW_DEVICE_NUMBER: bool = cfg!(windows);

#[cfg(target_os = "linux")]
type LiveRows = linux::LiveRows;
#[cfg(windows)]
type LiveRows = ();

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub state: CheckState,
    pub title: String,
    pub detail: String,
    pub fix: Option<String>,
}

pub fn owner_label(o: &Owner) -> String {
    o.name.clone().unwrap_or_else(|| format!("PID {}", o.pid))
}

pub fn check_rows(report: &SetupReport, s: &Strings) -> Vec<Row> {
    report
        .checks()
        .into_iter()
        .filter(|c| SHOW_VERSIONS || c.id != CheckId::Versions)
        .map(|c| row(report, c, s))
        .collect()
}

fn first_problem(rows: &[Row]) -> Option<&Row> {
    rows.iter()
        .find(|r| r.state == CheckState::Fail)
        .or_else(|| rows.iter().find(|r| r.state == CheckState::Warn))
}

pub(super) fn can_bind(snap: &Snapshot) -> bool {
    snap.connection == Connection::Connected
        && matches!(
            snap.status,
            AppStatus::Active | AppStatus::Degraded | AppStatus::Paused
        )
        && snap.session.is_active()
}

type Parts = (String, String, Option<String>);

fn row(r: &SetupReport, c: Check, s: &Strings) -> Row {
    let failed = c.state == CheckState::Fail;
    let (title, detail, fix) = match c.id {
        CheckId::Dll => dll_parts(r, failed, s),
        CheckId::Driver => driver_parts(r, failed, s),
        CheckId::Versions => versions_parts(r, s),
        CheckId::Device => device_parts(r, failed, s),
        CheckId::Axes => axes_parts(r, failed, s),
        CheckId::Buttons => buttons_parts(r, failed, s),
    };
    if c.state == CheckState::NotRun {
        return Row {
            state: c.state,
            title,
            detail: s.chk_not_run.into(),
            fix: None,
        };
    }
    Row {
        state: c.state,
        title,
        detail,
        fix,
    }
}

fn dll_parts(r: &SetupReport, failed: bool, s: &Strings) -> Parts {
    let detail = r
        .dll_error
        .clone()
        .or_else(|| r.dll_path.as_ref().map(|p| p.display().to_string()))
        .unwrap_or_default();
    let fix = if failed {
        Some(s.fix_dll.to_string())
    } else {
        r.alternate_dll
            .as_ref()
            .map(|p| fill(s.fix_alternate_dll, &[("path", &p.display().to_string())]))
    };
    (s.chk_dll.into(), detail, fix)
}

fn open_error_kind(r: &SetupReport) -> Option<OpenErrorKind> {
    r.open_error.as_ref().map(|e| e.kind)
}

fn driver_parts(r: &SetupReport, failed: bool, s: &Strings) -> Parts {
    let fix = match open_error_kind(r) {
        Some(OpenErrorKind::ReadOnly) => s.fix_read_only,
        _ => s.fix_driver,
    };
    (
        s.chk_driver.into(),
        r.driver_detail.clone().unwrap_or_default(),
        failed.then(|| fix.into()),
    )
}

fn versions_parts(r: &SetupReport, s: &Strings) -> Parts {
    let (detail, fix) = match r.versions {
        Some(v) if v.matched => (
            fill(s.versions_match, &[("dll", &format_version(v.dll))]),
            None,
        ),
        Some(v) => {
            let args = [
                ("dll", format_version(v.dll)),
                ("driver", format_version(v.driver)),
            ];
            let args: Vec<(&str, &str)> = args.iter().map(|(k, v)| (*k, v.as_str())).collect();
            (
                fill(s.versions_mismatch, &args),
                Some(s.fix_versions.to_string()),
            )
        }
        None => (String::new(), None),
    };
    (s.chk_versions.into(), detail, fix)
}

fn device_parts(r: &SetupReport, failed: bool, s: &Strings) -> Parts {
    let id = r.device_id.to_string();
    let detail = match r.device_state {
        Some(DeviceState::Free | DeviceState::Own) if r.acquired => s.dev_free.to_string(),
        Some(DeviceState::Busy) => r.owner.as_ref().map_or_else(
            || s.dev_busy_unknown.to_string(),
            |o| fill(s.dev_busy, &[("owner", &owner_label(o))]),
        ),
        Some(DeviceState::Missing) => s.dev_missing.to_string(),
        Some(_) => match &r.open_error {
            Some(e) if e.kind == OpenErrorKind::Other => {
                fill(s.dev_create_failed, &[("error", &e.message)])
            }
            _ => s.dev_not_acquired.to_string(),
        },
        None => String::new(),
    };
    let fix = match r.device_state {
        Some(DeviceState::Busy) => Some(s.fix_device_busy.to_string()),
        Some(DeviceState::Missing) => Some(fill(s.fix_device_missing, &[("id", &id)])),
        _ if failed => Some(s.fix_device_acquire.to_string()),
        _ => None,
    };
    (fill(s.chk_device, &[("id", &id)]), detail, fix)
}

fn axes_parts(r: &SetupReport, failed: bool, s: &Strings) -> Parts {
    let missing = r
        .axes
        .map(|a| a.missing_for(r.clutch_required, r.handbrake_required))
        .unwrap_or_default();
    let detail = if missing.is_empty() {
        String::new()
    } else {
        fill(s.axes_missing, &[("axes", &missing.join(", "))])
    };
    let fix = failed.then(|| {
        fill(
            s.fix_axes,
            &[
                ("id", &r.device_id.to_string()),
                ("axes", &missing.join(", ")),
            ],
        )
    });
    (s.chk_axes.into(), detail, fix)
}

fn buttons_parts(r: &SetupReport, failed: bool, s: &Strings) -> Parts {
    let detail = r.buttons.map_or_else(String::new, |n| {
        let (n, need) = (n.to_string(), r.buttons_required.to_string());
        fill(s.buttons_count, &[("n", &n), ("need", &need)])
    });
    (
        s.chk_buttons.into(),
        detail,
        failed.then(|| s.fix_buttons.into()),
    )
}

#[cfg(windows)]
fn mouse_blocked() -> bool {
    false
}

#[cfg(windows)]
fn vjoy_conf_path(dll: Option<&Path>) -> PathBuf {
    dll.and_then(Path::parent)
        .map(|dir| dir.join(VJOY_CONF_EXE))
        .filter(|p| p.exists())
        .unwrap_or_else(|| Path::new(VJOY_DEFAULT_DIR).join(VJOY_CONF_EXE))
}

pub struct Env<'a> {
    pub shared: &'a Shared,
    pub snap: &'a Snapshot,
    #[cfg(target_os = "linux")]
    pub keyboard_keys: bool,
    pub device_id: &'a mut i32,
    pub notices: &'a mut Notices,
    pub open_bind_helper: &'a mut bool,
}

#[derive(Default)]
pub struct SetupUi {
    pub open: bool,
    pub info: SetupInfo,
    seen_seq: u64,
    auto_opened: bool,
    #[cfg(target_os = "linux")]
    live: linux::Live,
}

impl SetupUi {
    pub fn pull(&mut self, shared: &Shared) {
        if !self.auto_opened && mouse_blocked() {
            self.open = true;
            self.auto_opened = true;
        }
        let Some(info) = shared.setup_if_newer(self.seen_seq) else {
            return;
        };
        self.seen_seq = info.seq;
        if !self.auto_opened && info.report.has_failures() {
            self.open = true;
            self.auto_opened = true;
        }
        self.info = info;
    }

    pub fn show(&mut self, ui: &mut Ui, cx: &Cx, env: Env) {
        #[cfg(target_os = "linux")]
        {
            let live = self.linux_rows(ui.ctx(), cx.s, env.keyboard_keys);
            self.page(ui, cx, env, &live);
        }
        #[cfg(windows)]
        self.page(ui, cx, env, &());
    }

    #[cfg(target_os = "linux")]
    pub fn leave(&mut self) {
        self.live = linux::Live::default();
    }

    fn page(&self, ui: &mut Ui, cx: &Cx, env: Env, _live: &LiveRows) {
        let Env {
            shared,
            snap,
            device_id,
            notices,
            open_bind_helper,
            ..
        } = env;
        let report = &self.info.report;
        let rows = check_rows(report, cx.s);
        #[cfg(target_os = "linux")]
        let rows: Vec<_> = rows.into_iter().chain(_live.rows.clone()).collect();
        let problem = first_problem(&rows);
        let blocked = problem.is_some_and(|r| r.state == CheckState::Fail);
        let ready = !blocked && can_bind(snap);
        step(ui, 1, cx.s.step_setup, true, |ui| {
            if blocked {
                theme::hint(ui, cx.s.setup_intro);
            }
            if let Some(row) = problem {
                rows_grid(ui, cx, std::slice::from_ref(row));
            }
            if ready && problem.is_none() {
                ui.colored_label(cx.pal.ok, cx.s.setup_ready);
            } else {
                actions(ui, cx, report, shared, notices);
            }
            ui.collapsing(cx.s.setup_checks, |ui| {
                theme::hint(ui, cx.s.step_setup_desc);
                if ready && problem.is_none() {
                    actions(ui, cx, report, shared, notices);
                }
                device_number(ui, cx, device_id);
                rows_grid(ui, cx, &rows);
            });
            #[cfg(target_os = "linux")]
            {
                linux::note(ui, _live.note.as_deref());
                linux::device_list(ui, cx);
                linux::commands(ui, cx, _live);
            }
        });
        step(ui, 2, cx.s.live_title, ready, |ui| {
            if ready && snap.status == AppStatus::Paused {
                theme::hint(ui, cx.s.setup_paused);
                if theme::primary_button(ui, cx.s.setup_start).clicked() {
                    shared.send(Command::SetCapture(true));
                }
            } else if ready {
                live_test(ui, cx, snap);
            } else {
                theme::hint(ui, cx.s.setup_pending);
            }
        });
        step(ui, 3, cx.s.step_bind, ready, |ui| {
            theme::hint(ui, cx.s.step_bind_desc);
            ui.add_enabled_ui(ready, |ui| next_steps(ui, cx, open_bind_helper));
        });
    }

    #[cfg(target_os = "linux")]
    fn linux_rows(&mut self, ctx: &Context, s: &Strings, keyboard_keys: bool) -> linux::LiveRows {
        let report = &self.info.report;
        let node = report.device_node.as_deref().filter(|_| report.acquired);
        self.live.refresh(ctx.input(|i| i.time), node);
        let facts = linux::Facts::read(report, &self.live, keyboard_keys);
        linux::live_rows(&facts, s)
    }
}

fn state_icon(ui: &Ui, cx: &Cx, state: CheckState) -> RichText {
    let v = ui.visuals();
    match state {
        CheckState::Pass => RichText::new("✔").color(cx.pal.ok),
        CheckState::Warn => RichText::new("⚠").color(v.warn_fg_color),
        CheckState::Fail => RichText::new("✖").color(v.error_fg_color),
        CheckState::NotRun => RichText::new("–").color(v.weak_text_color()),
    }
    .strong()
}

fn rows_grid(ui: &mut Ui, cx: &Cx, rows: &[Row]) {
    for row in rows {
        ui.horizontal_top(|ui| {
            ui.label(state_icon(ui, cx, row.state));
            ui.vertical(|ui| {
                ui.strong(&row.title);
                if !row.detail.is_empty() {
                    theme::hint(ui, &row.detail);
                }
                if let Some(fix) = &row.fix {
                    ui.label(RichText::new(fix).color(theme::WARN));
                }
            });
        });
    }
}

fn step(ui: &mut Ui, number: u8, title: &str, active: bool, add: impl FnOnce(&mut Ui)) {
    if number > 1 {
        ui.add_space(8.);
        ui.separator();
        ui.add_space(8.);
    }
    let color = if active { theme::ACCENT } else { theme::MUTED };
    ui.horizontal_top(|ui| {
        let size = vec2(STEP_INDENT, ui.spacing().interact_size.y);
        let (_, area) = ui.allocate_space(size);
        let number = number.to_string();
        let font = FontId::proportional(STEP_TITLE);
        ui.painter()
            .text(area.left_center(), Align2::LEFT_CENTER, number, font, color);
        ui.vertical(|ui| {
            ui.horizontal_wrapped(|ui| ui.label(RichText::new(title).size(STEP_TITLE)));
            add(ui);
        });
    });
}

fn actions(ui: &mut Ui, cx: &Cx, report: &SetupReport, shared: &Shared, notices: &mut Notices) {
    ui.horizontal_wrapped(|ui| {
        let missing = report.dll_path.is_none() || report.dll_error.is_some();
        if !missing {
            tool_button(ui, cx, report, notices);
        }
        if (cfg!(target_os = "linux") || missing || report.has_warnings())
            && theme::primary_button(ui, cx.s.btn_setup_link).clicked()
        {
            ui.ctx().open_url(OpenUrl::new_tab(SETUP_LINK_URL));
        }
        if ui.button(cx.s.btn_recheck).clicked() {
            shared.send(Command::Reconnect);
        }
    });
}

#[cfg(windows)]
fn tool_button(ui: &mut Ui, cx: &Cx, report: &SetupReport, notices: &mut Notices) {
    if ui.button(cx.s.btn_setup_tool).clicked() {
        setup_tool(ui, cx, report, notices);
    }
}

#[cfg(target_os = "linux")]
fn tool_button(_ui: &mut Ui, _cx: &Cx, _report: &SetupReport, _notices: &mut Notices) {}

#[cfg(windows)]
fn setup_tool(_ui: &Ui, cx: &Cx, report: &SetupReport, notices: &mut Notices) {
    let exe = vjoy_conf_path(report.dll_path.as_deref());
    if let Err(e) = std::process::Command::new(&exe).spawn() {
        notices.error(fill(
            cx.s.err_launch,
            &[("error", &format!("{}: {e}", exe.display()))],
        ));
    }
}

fn device_number(ui: &mut Ui, cx: &Cx, device_id: &mut i32) {
    if !SHOW_DEVICE_NUMBER {
        return;
    }
    ui.horizontal(|ui| {
        let label = ui
            .label(cx.s.device_number)
            .on_hover_text(cx.s.tip_vjoy_device);
        ui.add(DragValue::new(device_id).range(1..=16).speed(0.05))
            .labelled_by(label.id);
    });
}

fn live_test(ui: &mut Ui, cx: &Cx, snap: &Snapshot) {
    ui.label(cx.s.setup_live_test);
    let f = &snap.frame;
    let axis = |ui: &mut Ui, i| match i {
        0 => {
            ui.label(cx.s.g_steering);
            steering_bar(
                ui,
                cx.s.g_steering,
                (f.steering, snap.steering_raw),
                0.,
                cx.pal.steering,
            );
        }
        1 => {
            ui.label(cx.s.g_throttle);
            bar(ui, cx.s.g_throttle, f.throttle, None, cx.pal.throttle);
        }
        _ => {
            ui.label(cx.s.g_brake);
            bar(ui, cx.s.g_brake, f.brake, None, cx.pal.brake);
        }
    };
    if ui.available_width() >= 490. {
        ui.columns(3, |cols| {
            for (i, col) in cols.iter_mut().enumerate() {
                axis(col, i);
            }
        });
    } else {
        for i in 0..3 {
            axis(ui, i);
        }
    }
    for (name, value, color) in [
        (cx.s.g_clutch, f.clutch, cx.pal.clutch),
        (cx.s.g_handbrake, f.handbrake, cx.pal.handbrake),
    ] {
        if let Some(value) = value {
            ui.label(name);
            bar(ui, name, value, None, color);
        }
    }
}

fn next_steps(ui: &mut Ui, cx: &Cx, open_bind_helper: &mut bool) {
    ui.horizontal_wrapped(|ui| {
        if super::theme::primary_button(ui, cx.s.btn_bind_helper)
            .on_hover_text(cx.s.setup_next_bind)
            .clicked()
        {
            *open_bind_helper = true;
        }
    });
    theme::hint(ui, cx.s.setup_next_game);
    #[cfg(target_os = "linux")]
    ui.label(RichText::new(cx.s.setup_proton_axes).weak());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::{Lang, strings};
    use mousedrive::setup::{AxisCaps, Versions};

    #[test]
    fn missing_axis_precedes_warning_and_survives_translation() {
        let mut report = SetupReport {
            dll_path: Some("vJoyInterface.dll".into()),
            driver_enabled: Some(true),
            versions: Some(Versions {
                dll: 0x222,
                driver: 0x219,
                matched: false,
            }),
            device_state: Some(DeviceState::Own),
            acquired: true,
            axes: Some(AxisCaps {
                x: true,
                y: true,
                rz: false,
                z: false,
                rx: false,
            }),
            ..SetupReport::default()
        };
        for lang in Lang::ALL {
            let rows = check_rows(&report, strings(lang));
            let problem = first_problem(&rows).unwrap();
            assert_eq!(problem.state, CheckState::Fail);
            assert!(problem.detail.contains("Rz"));
        }
        report.axes.as_mut().unwrap().rz = true;
        report.versions = None;
        assert!(first_problem(&check_rows(&report, strings(Lang::Tr))).is_none());
        report.clutch_required = true;
        report.handbrake_required = true;
        for lang in Lang::ALL {
            let rows = check_rows(&report, strings(lang));
            let problem = first_problem(&rows).unwrap();
            assert!(problem.detail.contains("Z, Rx"));
            assert!(problem.fix.as_ref().unwrap().contains("Z, Rx"));
        }
    }

    #[test]
    fn binding_requires_a_connected_and_available_device() {
        let mut snap = Snapshot {
            connection: Connection::Connected,
            status: AppStatus::Active,
            ..Snapshot::default()
        };
        assert!(can_bind(&snap));
        snap.status = AppStatus::Paused;
        assert!(can_bind(&snap));
        snap.status = AppStatus::Binding;
        assert!(!can_bind(&snap));
        snap.status = AppStatus::Active;
        snap.connection = Connection::Lost;
        assert!(!can_bind(&snap));
    }

    #[cfg(windows)]
    #[test]
    fn download_matches_the_documented_driver() {
        assert!(include_str!("../../../README.md").contains(SETUP_LINK_URL));
        for lang in Lang::ALL {
            assert!(strings(lang).btn_setup_link.contains("2.2.2.0"));
        }
    }
}
