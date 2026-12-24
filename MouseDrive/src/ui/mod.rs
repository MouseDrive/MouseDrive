#![deny(unsafe_code)]

mod bind_helper;
mod brake_tab;
mod calibration;
mod closing;
#[cfg(windows)]
mod cover;
mod dashboard;
mod diag;
mod editing;
mod fonts;
mod general_tab;
mod graph;
mod keybind;
#[cfg(test)]
mod layout_tests;
mod live_strip;
mod logo;
mod monitor;
mod navigation;
mod notices;
mod overview;
mod pacing;
mod page;
mod param;
mod profiles;
mod repaint;
mod rows;
#[cfg(test)]
mod settings_tests;
mod setup;
mod slider;
mod startup;
mod status_bar;
mod steering_tab;
mod theme;
mod throttle_tab;
#[cfg(feature = "updater")]
mod update_ui;
mod widgets;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use eframe::egui::{
    CentralPanel, Context, Frame, Key, Margin, Modifiers, Panel, RichText, ScrollArea, Ui,
};
#[cfg(target_os = "linux")]
use eframe::egui::{OpenUrl, OutputCommand};
use mousedrive::config::{Config, ConfigError, Tuning};
use mousedrive::control::{Command, KEYBOARD_BINDING, KEYBOARD_TEXT, Shared, Snapshot};
use mousedrive::disk::{DiskWriter, JobState, Pending};
use mousedrive::input::{self, MouseInfo};
use mousedrive::keys::{self, VK_ESCAPE};
use mousedrive::log;
#[cfg(target_os = "linux")]
use mousedrive::platform;
use mousedrive::session::Session;

use self::brake_tab::BrakeTab;
use self::calibration::Calibration;
use self::closing::CloseState;
use self::diag::DiagUi;
use self::editing::{StepRun, shares_keys_with_driving};
pub use self::fonts::install_fonts;
use self::keybind::{KeyBinder, KeyInput, Outcome};
use self::monitor::{Export, Monitor};
use self::notices::{Level, Notice, Notices};
use self::pacing::FramePacer;
use self::profiles::ProfilesUi;
use self::repaint::{Load, RepaintPlan, Shown};
use self::setup::SetupUi;
use self::status_bar::{InputHints, LoopWatch};
use self::theme::Palette;
#[cfg(feature = "updater")]
use self::update_ui::UpdaterUi;
use self::widgets::Cx;
use crate::lang::{Lang, fill, strings};
use crate::lifecycle::ExitRequest;

pub use self::startup::Startup;
use self::startup::{crashed_notice, rolled_back_notice, updated_notice};

const NAV_WIDTH: f32 = 208.0;
const WIDE_LAYOUT: f32 = 940.0;
const SMALL_PAGE: f32 = 575.0;
/// From this height on the title and the brake graph stay in place while the rows scroll.
const PINNED_HEAD: f32 = 600.0;
/// Below this height even the live strip scrolls with the page.
const PINNED_STRIP: f32 = 460.0;
/// The row highlight reaches this far past the text, so it has to be inside the scroll area.
const PAGE_BLEED: i8 = 12;
#[cfg(target_os = "linux")]
const URL_OPENER: &str = "xdg-open";

pub fn keyboard_flags(text: bool, binding: bool) -> u8 {
    let text = if text { KEYBOARD_TEXT } else { 0 };
    let binding = if binding { KEYBOARD_BINDING } else { 0 };
    text | binding
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Overview,
    Steering,
    Throttle,
    Brake,
    General,
    Monitor,
    Setup,
}

struct ConfigWrite {
    config: Config,
    pending: Pending<Result<(), ConfigError>>,
}

/// The settings of a page at their defaults, or nothing when they already are.
fn page_defaults(tab: Tab, t: &Tuning) -> Option<Tuning> {
    let defaults = match tab {
        Tab::Steering => steering_tab::steering_defaults(t),
        Tab::Throttle => throttle_tab::throttle_defaults(t),
        Tab::Brake => brake_tab::brake_defaults(t),
        _ => return None,
    };
    (defaults != *t).then_some(defaults)
}

fn page_body<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .inner_margin(Margin::symmetric(PAGE_BLEED, 0))
        .show(ui, add)
        .inner
}

fn lost_write() -> ConfigError {
    ConfigError::Io(io::Error::from(io::ErrorKind::Interrupted))
}

pub struct App {
    shared: Arc<Shared>,
    disk: Arc<DiskWriter>,
    config_write: Option<ConfigWrite>,
    session: Session,
    config_path: Option<PathBuf>,
    snap: Snapshot,
    notices: Notices,
    profiles: ProfilesUi,
    setup: SetupUi,
    diag: DiagUi,
    monitor: Monitor,
    bind_helper_open: bool,
    keybind: KeyBinder,
    calibration: Calibration,
    brake: BrakeTab,
    steps: StepRun,
    section: general_tab::Section,
    tab: Tab,
    view: Option<(i32, f64)>,
    close: CloseState,
    mice: Vec<MouseInfo>,
    device_generation: u64,
    hints: InputHints,
    start: Instant,
    #[cfg(feature = "updater")]
    updater: UpdaterUi,
    restart: Arc<AtomicBool>,
    exit_request: Arc<ExitRequest>,
    pacer: FramePacer,
    repaint: RepaintPlan,
    #[cfg(windows)]
    cover: cover::CoverWatch,
    loop_watch: LoopWatch,
    loop_stalled: bool,
}

impl App {
    pub fn new(
        startup: Startup,
        shared: Arc<Shared>,
        disk: Arc<DiskWriter>,
        restart: Arc<AtomicBool>,
        exit_request: Arc<ExitRequest>,
    ) -> Self {
        let Startup {
            config,
            disk: on_disk,
            config_path,
            store,
            notices: startup_notices,
        } = startup;
        let s = strings(Lang::from_i32(config.language));
        let mut notices = Notices::default();
        startup_notices.into_iter().for_each(|n| notices.push(n));
        #[cfg(feature = "updater")]
        let updater = UpdaterUi::new(&config);
        let session = Session::new(config, shared.config_epoch(), on_disk);
        let profiles = ProfilesUi::new(store, Arc::clone(&disk), s, &mut notices);
        let device_generation = input::device_generation();
        Self {
            shared,
            disk,
            config_write: None,
            session,
            config_path,
            snap: Snapshot::default(),
            notices,
            profiles,
            setup: SetupUi::default(),
            diag: DiagUi::default(),
            monitor: Monitor::default(),
            bind_helper_open: false,
            keybind: KeyBinder::default(),
            calibration: Calibration::default(),
            brake: BrakeTab::default(),
            steps: StepRun::default(),
            section: general_tab::Section::default(),
            tab: Tab::Overview,
            view: None,
            close: CloseState::default(),
            mice: input::list_mice(),
            device_generation,
            hints: InputHints::default(),
            start: Instant::now(),
            #[cfg(feature = "updater")]
            updater,
            restart,
            exit_request,
            pacer: FramePacer::default(),
            repaint: RepaintPlan::default(),
            #[cfg(windows)]
            cover: cover::CoverWatch::default(),
            loop_watch: LoopWatch::default(),
            loop_stalled: false,
        }
    }

    /// Lets the window rest while other windows hide it.
    #[cfg(windows)]
    pub fn watch_cover(&mut self, window: &impl raw_window_handle::HasWindowHandle) {
        self.cover = cover::CoverWatch::new(window);
    }

    /// Draws the first movement after a rest at once and not with the next slow frame.
    pub fn wake_on_movement(&self, ctx: &Context) {
        let Some(rings) = self.shared.attach_window() else {
            return;
        };
        if let Err(e) = repaint::wake_on(rings, ctx.clone()) {
            log::warn(&format!(
                "wake thread'i başlatılamadı: {e}; duran direksiyonun ilk hareketi geç çizilebilir"
            ));
        }
    }

    pub fn limit_frame_rate(&mut self) {
        self.pacer = FramePacer::new(repaint::FAST);
    }

    pub fn report_launch_error(&mut self, error: &str) {
        let s = self.cx().s;
        self.notices.push(Notice::new(
            Level::Error,
            fill(s.err_launch, &[("error", error)]),
        ));
    }

    pub fn report_update(&mut self, from: &str) {
        let s = self.cx().s;
        if let Some(notice) = updated_notice(s, from) {
            self.notices.push(notice);
        }
    }

    pub fn report_rollback(&mut self) {
        let s = self.cx().s;
        self.notices.push(rolled_back_notice(s));
    }

    pub fn report_crash(&mut self, report: &Path) {
        let s = self.cx().s;
        self.notices.push(crashed_notice(s, report));
    }

    fn cx(&self) -> Cx {
        let cfg = self.session.config();
        let lang = Lang::from_i32(cfg.language);
        Cx {
            s: strings(lang),
            lang,
            pal: Palette::new(cfg.colorblind_palette),
        }
    }

    fn now_ms(&self) -> f64 {
        self.start.elapsed().as_secs_f64() * 1000.0
    }

    fn pull(&mut self, now_ms: f64) {
        self.snap = self.shared.snapshot();
        let interval_ms = f64::from(self.session.config().thread_interval_ms.clamp(1, 20));
        self.loop_stalled = self.loop_watch.stalled(self.snap.tick, interval_ms, now_ms);
        self.setup.pull(&self.shared);
        self.session.sync_in(&*self.shared);
        #[cfg(feature = "updater")]
        self.updater.poll(self.session.config_mut());
        self.pull_devices();
        self.brake.tick(&self.snap, now_ms);
        if self.tab == Tab::Monitor {
            self.monitor.pull(&self.shared);
        } else {
            self.monitor.release();
        }
    }

    fn pull_devices(&mut self) {
        let generation = input::device_generation();
        if generation != self.device_generation {
            self.device_generation = generation;
            self.mice = input::list_mice();
        }
        let selected = &self.session.config().mouse_device;
        self.hints = if selected.is_empty() {
            InputHints::default()
        } else {
            InputHints::read(selected)
        };
    }

    fn apply_view(&mut self, ctx: &Context) {
        let cfg = self.session.config();
        let wanted = (cfg.language, cfg.ui_zoom);
        let dragging = ctx.input(|i| i.pointer.any_down());
        if self.view == Some(wanted) || (dragging && self.view.is_some()) {
            return;
        }
        theme::apply(ctx, wanted.1);
        self.view = Some(wanted);
    }

    fn poll_keybind(&mut self, ctx: &Context) {
        if !self.keybind.listening() {
            return;
        }
        let (window_escape, now_s) = ctx.input(|i| {
            let escape = i.key_pressed(Key::Escape) || i.key_down(Key::Escape);
            (escape, i.time)
        });
        let input = KeyInput {
            pressed: keys::first_pressed_key(),
            escape: window_escape || keys::is_key_down(VK_ESCAPE),
            now_s,
        };
        if let Some(Outcome::Bound(field, vk)) = self.keybind.poll(input) {
            *field.slot(self.session.config_mut()) = vk;
        }
    }

    fn zoom_keys(&mut self, ctx: &Context) {
        let Some(key) = theme::zoom_shortcut(ctx) else {
            return;
        };
        let cfg = self.session.config_mut();
        cfg.ui_zoom = theme::zoomed(cfg.ui_zoom, key);
        ctx.request_repaint();
    }

    fn shortcuts(&mut self, ctx: &Context, cx: &Cx) {
        if ctx.text_edit_focused() || self.keybind.listening() {
            return;
        }
        self.zoom_keys(ctx);
        let redo = ctx.input_mut(|i| {
            i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
                || i.consume_key(Modifiers::COMMAND, Key::Y)
        });
        let undo = !redo && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z));
        let save = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S));
        if redo {
            self.session.redo();
        }
        if undo {
            self.session.undo();
        }
        if save && self.session.is_dirty() {
            self.profiles
                .save_active(cx.s, &self.session, &mut self.notices);
        }
    }

    fn top_panel(&mut self, ui: &mut Ui, cx: &Cx, now_ms: f64) {
        Panel::top("top")
            .frame(
                Frame::new()
                    .fill(theme::RAIL)
                    .inner_margin(Margin::symmetric(22, 11)),
            )
            .show(ui, |ui| {
                let compact = ui.available_width() < 640.;
                ScrollArea::vertical()
                    .id_salt("header_scroll")
                    .max_height(ui.ctx().content_rect().height() * 0.32)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if let Some(action) = status_bar::controls(
                                ui,
                                cx,
                                &self.snap,
                                self.session.config(),
                                self.tab == Tab::Setup,
                            ) {
                                self.run_status_action(action);
                            }
                            #[cfg(feature = "updater")]
                            self.updater.button(ui, cx, self.session.config_mut());
                            ui.add_space(8.);
                            let mut env = profiles::Env {
                                session: &mut self.session,
                                shared: &self.shared,
                                snap: &self.snap,
                                notices: &mut self.notices,
                            };
                            if compact {
                                self.profiles.compact(ui, cx, &mut env);
                            } else {
                                self.profiles.bar(ui, cx, &mut env);
                            }
                        });
                        if let Some(action) = status_bar::alerts(
                            ui,
                            cx,
                            &self.snap,
                            &self.setup.info,
                            self.session.config(),
                            self.loop_stalled,
                            &self.hints,
                        ) {
                            self.run_status_action(action);
                        }
                        if self.close.second_close_armed(now_ms) {
                            let warn = ui.visuals().warn_fg_color;
                            ui.label(RichText::new(cx.s.close_again_hint).color(warn));
                        }
                        self.notices.show(ui, cx);
                    });
            });
    }

    fn run_status_action(&mut self, action: status_bar::Action) {
        use status_bar::Action;
        match action {
            Action::OpenSetup => self.tab = Tab::Setup,
            Action::Reconnect => self.shared.send(Command::Reconnect),
            Action::CancelBind => self.shared.send(Command::CancelBind),
            Action::Start => self.shared.send(Command::SetCapture(true)),
            Action::Pause => self.shared.send(Command::SetCapture(false)),
            Action::EnableSink => self.session.config_mut().input_sink_enabled = true,
            Action::UseAllMice => self.session.config_mut().mouse_device.clear(),
            Action::Details => self.diag.open = !self.diag.open,
            Action::SaveMovedMouse => {
                if let Some(moved) = &self.hints.moved {
                    self.session.config_mut().mouse_device = moved.new.clone();
                }
            }
        }
    }

    fn bottom_panel(&mut self, ui: &mut Ui, cx: &Cx, now_ms: f64) {
        Panel::bottom("diag")
            .frame(
                Frame::new()
                    .fill(theme::RAIL)
                    .inner_margin(Margin::symmetric(22, 4)),
            )
            .show(ui, |ui| {
                ui.spacing_mut().interact_size.y = 26.;
                let facts = (&self.snap, &self.setup.info, self.session.config());
                ScrollArea::vertical()
                    .id_salt("health_scroll")
                    .max_height(ui.ctx().content_rect().height() * 0.35)
                    .auto_shrink([false, true])
                    .show(ui, |ui| self.diag.show(ui, cx, facts, now_ms));
            });
    }

    fn side_panel(&mut self, ui: &mut Ui, cx: &Cx) {
        if ui.available_width() < WIDE_LAYOUT {
            return;
        }
        Panel::left("navigation")
            .exact_size(NAV_WIDTH)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(theme::RAIL)
                    .inner_margin(Margin::symmetric(14, 16)),
            )
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt("nav_scroll")
                    .show(ui, |ui| self.navigation(ui, cx, false));
            });
    }

    fn tab_content(&mut self, ui: &mut Ui, cx: &Cx) {
        let steer_abs = self.snap.frame.steering.abs();
        match self.tab {
            Tab::Setup => {
                let env = setup::Env {
                    shared: &self.shared,
                    snap: &self.snap,
                    #[cfg(target_os = "linux")]
                    keyboard_keys: setup::binds_keyboard_keys(self.session.config()),
                    device_id: &mut self.session.config_mut().vjoy_device_id,
                    notices: &mut self.notices,
                    open_bind_helper: &mut self.bind_helper_open,
                };
                self.setup.show(ui, cx, env);
            }
            Tab::Overview => self.overview(ui, cx),
            Tab::Monitor => {
                let cfg = self.session.config();
                let export = Export {
                    disk: &self.disk,
                    profile: &cfg.active_profile,
                    unsaved: self.session.is_dirty(),
                    tuning: &cfg.tuning,
                };
                self.monitor.show(ui, cx, &export);
            }
            Tab::Steering => {
                if steering_tab::show(ui, cx, self.session.config_mut()) {
                    self.section = general_tab::Section::Connection;
                    self.tab = Tab::General;
                }
            }
            Tab::Throttle => {
                throttle_tab::show(ui, cx, &mut self.session.config_mut().tuning, steer_abs)
            }
            Tab::Brake => {
                let tuning = &mut self.session.config_mut().tuning;
                self.brake.show(ui, cx, tuning, &self.snap);
            }
            Tab::General => {
                let env = general_tab::Env {
                    section: &mut self.section,
                    snap: &self.snap,
                    shared: &self.shared,
                    mice: &mut self.mice,
                    keybind: &mut self.keybind,
                    calibration: &mut self.calibration,
                    #[cfg(feature = "updater")]
                    updater: &mut self.updater,
                };
                general_tab::show(ui, cx, self.session.config_mut(), env);
            }
        }
    }

    fn page_head(&mut self, ui: &mut Ui, cx: &Cx, now_ms: f64) {
        let s = cx.s;
        let (title, tip) = match self.tab {
            Tab::Setup => (s.getting_started, ""),
            Tab::Overview => (s.home_title, s.home_desc),
            Tab::Steering => (s.tab_steering, s.steering_intro),
            Tab::Throttle => (s.tab_throttle, s.throttle_intro),
            Tab::Brake => (s.tab_brake, s.brake_intro),
            Tab::General => (s.nav_settings, s.general_intro),
            Tab::Monitor => (s.nav_monitor, s.monitor_intro),
        };
        let defaults = page_defaults(self.tab, &self.session.config().tuning);
        let reset = defaults.is_some().then_some(s.btn_tab_defaults);
        if page::head(ui, title, tip, reset)
            && let Some(tuning) = defaults
        {
            self.session.config_mut().tuning = tuning;
        }
        if self.tab == Tab::Brake {
            let tuning = &self.session.config().tuning;
            self.brake.graph(ui, cx, tuning, &self.snap, now_ms);
        }
    }

    fn central_panel(&mut self, ui: &mut Ui, cx: &Cx, now_ms: f64) {
        let window = ui.ctx().content_rect();
        let small = ui.available_width() < SMALL_PAGE;
        let outer = if small {
            Margin::symmetric(0, 8)
        } else {
            Margin::symmetric(10, 16)
        };
        let strip_on_top = window.height() >= PINNED_STRIP;
        if self.tab.tuning() && strip_on_top {
            let margin = outer.left + PAGE_BLEED;
            let cfg = self.session.config();
            live_strip::panel(ui, cx, &self.snap, cfg, self.tab, margin);
        }
        CentralPanel::default()
            .frame(Frame::new().fill(theme::BACKGROUND).inner_margin(outer))
            .show(ui, |ui| {
                if window.width() < WIDE_LAYOUT {
                    page_body(ui, |ui| self.navigation(ui, cx, true));
                    ui.add_space(6.0);
                }
                let limit = self.tab.tuning() || self.tab == Tab::General;
                let max_width = if limit {
                    page::MAX_WIDTH
                } else {
                    f32::INFINITY
                };
                let pinned = window.height() >= PINNED_HEAD;
                if pinned {
                    page_body(ui, |ui| {
                        ui.set_max_width(max_width.min(ui.available_width()));
                        self.page_head(ui, cx, now_ms);
                    });
                }
                ScrollArea::new([small, true])
                    .id_salt(format!("workspace_scroll_{:?}", self.tab))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        page_body(ui, |ui| {
                            ui.set_max_width(max_width.min(ui.available_width()));
                            if self.tab.tuning() && !strip_on_top {
                                let cfg = self.session.config();
                                live_strip::line(ui, cx, &self.snap, cfg, self.tab);
                            }
                            if !pinned {
                                self.page_head(ui, cx, now_ms);
                            }
                            ui.push_id(format!("page_{:?}", self.tab), |ui| {
                                self.tab_content(ui, cx)
                            });
                        });
                    });
            });
    }

    fn render_panels(&mut self, ui: &mut Ui, cx: &Cx, now_ms: f64) {
        if std::mem::take(&mut self.setup.open) {
            self.tab = Tab::Setup;
        }
        self.side_panel(ui, cx);
        self.top_panel(ui, cx, now_ms);
        self.bottom_panel(ui, cx, now_ms);
        #[cfg(target_os = "linux")]
        if self.tab != Tab::Setup {
            self.setup.leave();
        }
        if self.tab != Tab::General && self.keybind.listening() {
            self.keybind = KeyBinder::default();
        }
        self.central_panel(ui, cx, now_ms);
    }

    fn run_dashboard_action(&mut self, action: dashboard::Action) {
        use dashboard::Action;
        match action {
            Action::ResetSteering => self.shared.send(Command::ResetSteering),
            Action::OpenMonitor => self.tab = Tab::Monitor,
        }
    }

    fn windows(&mut self, ctx: &Context, cx: &Cx, now_ms: f64) {
        if self.bind_helper_open {
            bind_helper::show(
                ctx,
                cx,
                &mut self.bind_helper_open,
                &self.snap,
                &self.shared,
            );
        }
        if self.calibration.is_open() {
            let dpi = &mut self.session.config_mut().mouse_dpi;
            let counts_total = self.snap.counts_total;
            self.calibration.show(ctx, cx, counts_total, now_ms, dpi);
        }
        let mut env = profiles::Env {
            session: &mut self.session,
            shared: &self.shared,
            snap: &self.snap,
            notices: &mut self.notices,
        };
        self.profiles.dialogs(ctx, cx, &mut env);
    }

    fn keyboard_state(&self, ctx: &Context) -> u8 {
        let shared_keys =
            ctx.egui_wants_keyboard_input() && shares_keys_with_driving(self.session.config());
        let text = ctx.text_edit_focused() || shared_keys;
        keyboard_flags(text, self.keybind.listening())
    }

    /// True while an edit is still going on, so that it ends up as a single undo entry.
    fn is_editing(&mut self, ctx: &Context, now_ms: f64) -> bool {
        let (down, released) = ctx.input(|i| (i.pointer.any_down(), i.pointer.any_released()));
        let held = ctx.text_edit_focused() || down;
        let tuning = &self.session.config().tuning;
        let stepping = self.steps.is_open(tuning, held || released, now_ms);
        !window_hidden(ctx) && (held || stepping)
    }

    fn push(&mut self, ctx: &Context, now_ms: f64) {
        self.shared.set_gui_keyboard(self.keyboard_state(ctx));
        let interacting = self.is_editing(ctx, now_ms);
        self.session.sync_out(&*self.shared, interacting);
        self.write_disk(now_ms, interacting);
    }

    fn write_disk(&mut self, now_ms: f64, interacting: bool) {
        if self.config_write.is_some() {
            return;
        }
        let Some(path) = self.config_path.clone() else {
            return;
        };
        let Some(config) = self.session.disk_write_due(now_ms, interacting) else {
            return;
        };
        let written = config.clone();
        let pending = self.disk.submit(move || {
            let result = written.save_to_file(&path);
            if let Err(e) = &result {
                log::error(&format!("config yazılamadı: {e}"));
            }
            result
        });
        self.config_write = Some(ConfigWrite { config, pending });
    }

    fn collect_writes(&mut self, cx: &Cx, now_ms: f64) {
        self.profiles
            .poll(cx.s, &mut self.session, &mut self.notices);
        self.monitor.collect_export();
        let Some(write) = self.config_write.take() else {
            return;
        };
        let result = match write.pending.state() {
            JobState::Running => {
                self.config_write = Some(write);
                return;
            }
            JobState::Done(result) => result,
            JobState::Lost => Err(lost_write()),
        };
        match result {
            Ok(()) => self.session.disk_written(write.config),
            Err(e) => {
                self.session.disk_write_failed(now_ms);
                self.notices.error(fill(
                    cx.s.err_config_save,
                    &[("error", &cx.s.config_error(&e))],
                ));
            }
        }
    }

    fn finish_writes(&mut self) {
        let s = self.cx().s;
        self.profiles
            .settle(s, &mut self.session, &mut self.notices);
        if let Some(write) = self.config_write.take() {
            match write.pending.wait().unwrap_or_else(|| Err(lost_write())) {
                Ok(()) => self.session.disk_written(write.config),
                Err(e) => log::error(&format!("çıkışta bekleyen config yazımı başarısız: {e}")),
            }
        }
        if let (Some(path), Some(config)) =
            (self.config_path.clone(), self.session.disk_write_needed())
        {
            let written = config.clone();
            match self.disk.run(move || config.save_to_file(&path)) {
                Some(Ok(())) => self.session.disk_written(written),
                Some(Err(e)) => log::error(&format!("çıkışta config yazılamadı: {e}")),
                None => log::error("çıkışta config yazılamadı: disk işi yarıda kaldı"),
            }
        }
        self.disk.flush();
    }

    fn busy(&self) -> bool {
        #[cfg(feature = "updater")]
        let updating = self.updater.busy();
        #[cfg(not(feature = "updater"))]
        let updating = false;
        updating
            || self.keybind.listening()
            || self.snap.binding.is_some()
            || self.calibration.is_measuring()
            || self.profiles.is_saving()
            || self.config_write.is_some()
            || self.monitor.exporting()
    }

    fn animating(&self) -> bool {
        match self.tab {
            Tab::Monitor => self.monitor.moving(),
            Tab::Brake => self.snap.brake_pressed,
            _ => false,
        }
    }

    fn schedule_repaint(&mut self, ctx: &Context, now_ms: f64) {
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
        let busy = self.busy();
        #[cfg(windows)]
        let covered = !focused && !busy && self.cover.covered(ctx);
        #[cfg(not(windows))]
        let covered = false;
        let load = Load {
            focused,
            busy,
            covered,
            animating: self.animating(),
        };
        let after = self.repaint.next(Shown::of(&self.snap), now_ms, load);
        ctx.request_repaint_after(after);
        self.shared
            .rest_window(repaint::rests(after).then_some(self.snap.tick));
    }
}

#[cfg(target_os = "linux")]
fn open_requested_urls(ctx: &Context, opener: &str) {
    let unopened: Vec<OutputCommand> = take_url_commands(ctx)
        .into_iter()
        .filter(|open| !open_url(opener, &open.url))
        .map(OutputCommand::OpenUrl)
        .collect();
    if !unopened.is_empty() {
        ctx.output_mut(|output| output.commands.extend(unopened));
    }
}

#[cfg(target_os = "linux")]
fn open_url(opener: &str, url: &str) -> bool {
    match platform::spawn_reaped(platform::child_command(opener).arg(url)) {
        Ok(_) => true,
        Err(e) => {
            log::warn(&format!(
                "bağlantı {opener} ile açılamadı ({url}): {e}; eframe'e bırakıldı"
            ));
            false
        }
    }
}

#[cfg(target_os = "linux")]
fn take_url_commands(ctx: &Context) -> Vec<OpenUrl> {
    ctx.output_mut(|output| {
        let (urls, rest) = std::mem::take(&mut output.commands)
            .into_iter()
            .partition::<Vec<_>, _>(|command| matches!(command, OutputCommand::OpenUrl(_)));
        output.commands = rest;
        urls.into_iter()
            .filter_map(|command| match command {
                OutputCommand::OpenUrl(open) => Some(open),
                _ => None,
            })
            .collect()
    })
}

fn window_hidden(ctx: &Context) -> bool {
    ctx.input(|i| i.viewport().visible()) == Some(false)
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.pacer.pace();
        let now_ms = self.now_ms();
        #[cfg(target_os = "linux")]
        mousedrive::keys::set_app_focused(ctx.input(|i| i.viewport().focused).unwrap_or(true));
        self.pull(now_ms);
        self.apply_view(ctx);
        let cx = self.cx();
        self.collect_writes(&cx, now_ms);
        self.poll_keybind(ctx);
        self.handle_close(ctx, &cx, now_ms);
        #[cfg(feature = "updater")]
        self.handle_restart(ctx);
        if window_hidden(ctx) {
            self.push(ctx, now_ms);
            self.schedule_repaint(ctx, now_ms);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now_ms = self.now_ms();
        let cx = self.cx();
        self.shortcuts(&ctx, &cx);
        self.render_panels(ui, &cx, now_ms);
        self.windows(&ctx, &cx, now_ms);
        self.close_dialogs(&ctx, &cx);
        self.push(&ctx, now_ms);
        #[cfg(target_os = "linux")]
        open_requested_urls(&ctx, URL_OPENER);
        self.schedule_repaint(&ctx, now_ms);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.finish_writes();
    }
}
