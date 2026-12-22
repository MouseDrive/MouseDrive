#![deny(unsafe_code)]

#[cfg(test)]
mod tests;

use eframe::egui::{Button, OpenUrl, Response, RichText, Ui};
use mousedrive::config::Config;

use super::page::under;
use super::rows::check_row;
use super::theme::text_on;
use super::widgets::Cx;
use crate::lang::Strings;
use crate::update::{
    FailReason, Manual, RELEASES_PAGE, UpdateChecker, UpdateStatus, is_newer, unix_now,
};

const CHECK_INTERVAL_S: i64 = 86_400;
const RETRY_INTERVAL_S: i64 = 3_600;

pub struct UpdaterUi {
    checker: UpdateChecker,
    /// GitHub was asked and the answer is not in the settings yet.
    unrecorded: bool,
    restart_held: bool,
    restart_asked: bool,
}

struct Offer {
    version: String,
    page: String,
    manual: Option<Manual>,
}

impl UpdaterUi {
    pub fn new(cfg: &Config) -> Self {
        let mut updater = Self {
            checker: UpdateChecker::new(),
            unrecorded: false,
            restart_held: false,
            restart_asked: false,
        };
        if due(cfg, unix_now()) {
            updater.check();
        }
        updater
    }

    fn check(&mut self) {
        self.unrecorded = true;
        self.checker.spawn_check();
    }

    pub fn poll(&mut self, cfg: &mut Config) {
        if !self.unrecorded {
            return;
        }
        let status = self.checker.status();
        if !in_progress(&status) {
            self.unrecorded = false;
            record(cfg, &status, unix_now());
        }
    }

    pub fn restart_due(&self) -> bool {
        !self.restart_held && self.checker.status() == UpdateStatus::ReadyToRestart
    }

    pub fn hold_restart(&mut self) {
        self.restart_held = true;
    }

    pub fn take_restart_request(&mut self) -> bool {
        std::mem::take(&mut self.restart_asked)
    }

    pub fn busy(&self) -> bool {
        self.unrecorded || in_progress(&self.checker.status())
    }

    pub fn installing(&self) -> bool {
        self.checker.status() == UpdateStatus::Updating
    }

    pub fn button(&mut self, ui: &mut Ui, cx: &Cx, cfg: &mut Config) {
        match self.checker.status() {
            UpdateStatus::Available(info) if info.version != cfg.skipped_version => {
                let offer = Offer {
                    manual: self.checker.manual(&info),
                    version: info.version,
                    page: info.html_url,
                };
                self.offer(ui, cx, cfg, offer);
            }
            UpdateStatus::Idle | UpdateStatus::Checking | UpdateStatus::Failed => {
                if let Some(version) = remembered_version(cfg) {
                    let offer = Offer {
                        manual: self.checker.local_block(),
                        version: version.to_string(),
                        page: RELEASES_PAGE.to_string(),
                    };
                    self.offer(ui, cx, cfg, offer);
                }
            }
            UpdateStatus::Updating => {
                ui.spinner();
                ui.label(cx.s.upd_updating);
            }
            UpdateStatus::ReadyToRestart if self.restart_held => {
                let restart = accent_button(ui, cx, cx.s.upd_restart_now);
                if restart.on_hover_text(cx.s.upd_installed).clicked() {
                    self.restart_held = false;
                    self.restart_asked = true;
                }
            }
            UpdateStatus::ReadyToRestart => {
                ui.label(cx.s.upd_restarting);
            }
            UpdateStatus::UpdateFailed { page, reason } => {
                let text = format!("{}: {}", cx.s.upd_update_failed, fail_text(reason, cx.s));
                ui.colored_label(ui.visuals().error_fg_color, text)
                    .on_hover_text(fail_tip(reason, cx.s));
                ui.hyperlink_to(cx.s.upd_download, page);
            }
            UpdateStatus::Available(_) | UpdateStatus::UpToDate => {}
        }
    }

    fn offer(&mut self, ui: &mut Ui, cx: &Cx, cfg: &mut Config, offer: Offer) {
        match offer.manual {
            None => {
                let label = format!("⬆ {} {}", cx.s.upd_update_btn, offer.version);
                let button = accent_button(ui, cx, &label).on_hover_text(cx.s.upd_update_tip);
                if button.clicked() {
                    self.unrecorded = true;
                    self.checker.spawn_update();
                }
            }
            Some(manual) => {
                let label = format!("⬆ {} {}", cx.s.upd_available, offer.version);
                let tip = format!("{}. {}", manual_text(manual, cx.s), cx.s.upd_manual_tip);
                if accent_button(ui, cx, &label).on_hover_text(tip).clicked() {
                    ui.ctx().open_url(OpenUrl::new_tab(offer.page));
                }
            }
        }
        if ui.small_button(cx.s.upd_skip).clicked() {
            cfg.skipped_version = offer.version;
        }
    }

    pub fn section(&mut self, ui: &mut Ui, cx: &Cx, cfg: &mut Config) {
        let default = Config::default().auto_check_updates;
        let label = (cx.s.upd_auto_check, cx.s.upd_auto_check);
        check_row(ui, cx, label, &mut cfg.auto_check_updates, default);
        let status = self.checker.status();
        let can_check = !self.busy() && status != UpdateStatus::ReadyToRestart;
        under(ui, |ui| {
            if ui
                .add_enabled(can_check, Button::new(cx.s.upd_check_now))
                .clicked()
            {
                self.check();
            }
            let manual = match &status {
                UpdateStatus::Available(info) => self.checker.manual(info),
                _ => None,
            };
            if let Some(text) = status_text(&status, manual, cx.s) {
                ui.label(RichText::new(text).weak());
            }
        });
    }
}

fn accent_button(ui: &mut Ui, cx: &Cx, label: &str) -> Response {
    let bg = cx.pal.update;
    let text = RichText::new(label).color(text_on(bg)).strong();
    ui.add(Button::new(text).fill(bg))
}

fn in_progress(status: &UpdateStatus) -> bool {
    matches!(status, UpdateStatus::Checking | UpdateStatus::Updating)
}

fn due(cfg: &Config, now: i64) -> bool {
    let passed = |since: i64, wait: i64| now < since || now - since >= wait;
    cfg.auto_check_updates
        && passed(cfg.last_update_check, CHECK_INTERVAL_S)
        && passed(cfg.last_failed_check, RETRY_INTERVAL_S)
}

fn record(cfg: &mut Config, status: &UpdateStatus, now: i64) {
    match status {
        UpdateStatus::Available(info) => cfg.available_version.clone_from(&info.version),
        UpdateStatus::UpToDate => cfg.available_version.clear(),
        UpdateStatus::Failed => {
            cfg.last_failed_check = now;
            return;
        }
        _ => return,
    }
    cfg.last_update_check = now;
    cfg.last_failed_check = 0;
}

/// What an earlier check found. It only names the update; installing asks GitHub again.
fn remembered_version(cfg: &Config) -> Option<&str> {
    let version = cfg.available_version.as_str();
    (is_newer(version) && version != cfg.skipped_version).then_some(version)
}

pub fn status_text(status: &UpdateStatus, manual: Option<Manual>, s: &Strings) -> Option<String> {
    let text = match status {
        UpdateStatus::Idle => return None,
        UpdateStatus::Checking => s.upd_checking,
        UpdateStatus::UpToDate => s.upd_up_to_date,
        UpdateStatus::Failed => s.upd_failed,
        UpdateStatus::Available(info) => {
            let available = format!("{} {}", s.upd_available, info.version);
            return Some(match manual {
                Some(manual) => format!("{available} ({})", manual_text(manual, s)),
                None => available,
            });
        }
        UpdateStatus::Updating => s.upd_updating,
        UpdateStatus::ReadyToRestart => s.upd_installed,
        UpdateStatus::UpdateFailed { reason, .. } => {
            return Some(format!(
                "{}: {}",
                s.upd_update_failed,
                fail_text(*reason, s)
            ));
        }
    };
    Some(text.to_string())
}

pub fn manual_text(manual: Manual, s: &Strings) -> &'static str {
    match manual {
        Manual::PackageManager => s.upd_manual_package,
        Manual::AppImage => s.upd_manual_appimage,
        Manual::NoBuild => s.upd_manual_no_build,
    }
}

pub fn fail_text(reason: FailReason, s: &Strings) -> &'static str {
    match reason {
        FailReason::Network => s.upd_fail_network,
        FailReason::Verify => s.upd_fail_verify,
        FailReason::NotWritable => s.upd_fail_not_writable,
        FailReason::SelfTest => s.upd_fail_self_test,
        FailReason::Replace => s.upd_fail_replace,
        FailReason::Restore => s.upd_fail_restore,
        FailReason::Other => s.upd_fail_other,
    }
}

pub fn fail_tip(reason: FailReason, s: &Strings) -> &'static str {
    match reason {
        FailReason::Restore => s.upd_fail_restore_tip,
        _ => s.upd_fail_tip,
    }
}
