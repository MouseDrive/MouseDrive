#![deny(unsafe_code)]

#[cfg(target_os = "linux")]
mod linux;

#[cfg(windows)]
use std::path::{Path, PathBuf};

use eframe::egui::{Context, DragValue, Grid, OpenUrl, RichText, Ui, Window};
use mousedrive::control::{Command, SetupInfo, Shared, Snapshot};
use mousedrive::setup::{
    Check, CheckId, CheckState, DeviceState, OpenErrorKind, Owner, SetupReport, format_version,
};

use super::icons::{self, Icon};
use super::notices::Notices;
use super::theme;
use super::widgets::{Cx, bar, steering_bar};
use crate::lang::{Strings, fill};
#[cfg(target_os = "linux")]
pub use linux::binds_keyboard_keys;
#[cfg(target_os = "linux")]
use linux::mouse_blocked;

#[cfg(windows)]
const SETUP_LINK_URL: &str = "https://github.com/jshafer817/vJoy/releases";
#[cfg(windows)]
const VJOY_CONF_EXE: &str = "vJoyConf.exe";
#[cfg(windows)]
const VJOY_DEFAULT_DIR: &str = r"C:\Program Files\vJoy\x64";

#[cfg(target_os = "linux")]
const SETUP_LINK_URL: &str = "https://github.com/MouseDrive/MouseDrive#linux";

const SETUP_WINDOW_WIDTH: f32 = 560.0;
const SETUP_WINDOW_HEIGHT: f32 = 520.0;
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
    let fix = failed.then(|| fill(s.fix_axes, &[("id", &r.device_id.to_string())]));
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

    pub fn show(&mut self, ctx: &Context, cx: &Cx, env: Env) {
        #[cfg(target_os = "linux")]
        {
            let live = self.linux_rows(ctx, cx.s, env.keyboard_keys);
            self.window(ctx, cx, env, &live);
        }
        #[cfg(windows)]
        self.window(ctx, cx, env, &());
    }

    #[cfg_attr(windows, allow(unused_variables))]
    fn window(&mut self, ctx: &Context, cx: &Cx, env: Env, live: &LiveRows) {
        let Env {
            shared,
            snap,
            device_id,
            notices,
            open_bind_helper,
            ..
        } = env;
        let report = &self.info.report;
        let mut open = self.open;
        Window::new(cx.s.setup_title)
            .open(&mut open)
            .collapsible(false)
            .vscroll(true)
            .default_size([SETUP_WINDOW_WIDTH, SETUP_WINDOW_HEIGHT])
            .show(ctx, |ui| {
                ui.label(cx.s.setup_intro);
                ui.add_space(6.0);
                let rows = check_rows(report, cx.s);
                #[cfg(target_os = "linux")]
                let rows: Vec<Row> = rows.into_iter().chain(live.rows.clone()).collect();
                rows_grid(ui, cx, &rows);
                #[cfg(target_os = "linux")]
                {
                    linux::note(ui, live.note.as_deref());
                    linux::device_list(ui, cx);
                }
                ui.add_space(6.0);
                actions(ui, cx, report, shared, notices);
                #[cfg(target_os = "linux")]
                linux::commands(ui, cx, live);
                device_number(ui, cx, device_id);
                ui.separator();
                live_test(ui, cx, snap);
                next_steps(ui, cx, open_bind_helper);
            });
        self.open = open;
        #[cfg(target_os = "linux")]
        if !open {
            self.live = linux::Live::default();
        }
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

fn state_icon(ui: &mut Ui, cx: &Cx, state: CheckState) {
    let v = ui.visuals();
    let (icon, color, label) = match state {
        CheckState::Pass => (Icon::Check, cx.pal.ok, cx.s.row_pass),
        CheckState::Warn => (Icon::Warning, v.warn_fg_color, cx.s.lvl_warn),
        CheckState::Fail => (Icon::Cross, v.error_fg_color, cx.s.row_fail),
        CheckState::NotRun => (Icon::Pending, theme::MUTED, cx.s.row_not_run),
    };
    icons::show(ui, icon, color, label);
}

fn rows_grid(ui: &mut Ui, cx: &Cx, rows: &[Row]) {
    Grid::new("setup_rows")
        .num_columns(2)
        .spacing([10.0, 8.0])
        .show(ui, |ui| {
            for row in rows {
                state_icon(ui, cx, row.state);
                ui.vertical(|ui| {
                    ui.label(theme::bold(&row.title));
                    if !row.detail.is_empty() {
                        ui.label(RichText::new(&row.detail).weak());
                    }
                    if let Some(fix) = &row.fix {
                        ui.label(RichText::new(fix).color(ui.visuals().warn_fg_color));
                    }
                });
                ui.end_row();
            }
        });
}

fn actions(ui: &mut Ui, cx: &Cx, report: &SetupReport, shared: &Shared, notices: &mut Notices) {
    ui.horizontal_wrapped(|ui| {
        if ui.button(cx.s.btn_recheck).clicked() {
            shared.send(Command::Reconnect);
        }
        tool_button(ui, cx, report, notices);
        if ui.button(cx.s.btn_setup_link).clicked() {
            ui.ctx().open_url(OpenUrl::new_tab(SETUP_LINK_URL));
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
        ui.add(
            DragValue::new(device_id)
                .range(mousedrive::config::ranges::VJOY_DEVICE_ID)
                .speed(0.05),
        )
        .labelled_by(label.id);
    });
}

fn live_test(ui: &mut Ui, cx: &Cx, snap: &Snapshot) {
    ui.label(cx.s.setup_live_test);
    let f = &snap.frame;
    steering_bar(
        ui,
        cx.s.g_steering,
        (f.steering, snap.steering_raw),
        0.0,
        cx.pal.accent,
    );
    bar(ui, cx.s.g_throttle, f.throttle, None, cx.pal.throttle);
    bar(ui, cx.s.g_brake, f.brake, None, cx.pal.brake);
}

fn next_steps(ui: &mut Ui, cx: &Cx, open_bind_helper: &mut bool) {
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(cx.s.setup_next_bind);
        if ui.button(cx.s.btn_bind_helper).clicked() {
            *open_bind_helper = true;
        }
    });
    ui.label(RichText::new(cx.s.setup_next_game).weak());
    #[cfg(target_os = "linux")]
    ui.label(RichText::new(cx.s.setup_proton_axes).weak());
}
