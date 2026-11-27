#![deny(unsafe_code)]

use std::sync::atomic::Ordering;

use eframe::egui::{Context, Id, Modal, ViewportCommand};

use super::dialog::{self, Buttons, Choice};
use super::theme;
use super::widgets::Cx;
use super::{App, window_hidden};
use crate::lang::{Strings, fill};

const CLOSE_DIALOG_WIDTH: f32 = 400.0;
const SECOND_CLOSE_MS: f64 = 3000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CloseDecision {
    Quit,
    Minimize,
    HideToTray,
    Confirm,
    Wait,
}

fn close_decision(exit_on_close: bool, dirty: bool, waiting: bool) -> CloseDecision {
    match (waiting, exit_on_close, dirty) {
        (true, _, _) => CloseDecision::Wait,
        (false, false, _) => CloseDecision::Minimize,
        (false, true, true) => CloseDecision::Confirm,
        (false, true, false) => CloseDecision::Quit,
    }
}

#[allow(clippy::too_many_arguments)]
fn close_action(
    minimize_to_tray: bool,
    has_tray: bool,
    exit_on_close: bool,
    dirty: bool,
    waiting: bool,
    minimized_at: Option<f64>,
    now_ms: f64,
) -> CloseDecision {
    if waiting {
        return CloseDecision::Wait;
    }
    if minimize_to_tray && has_tray {
        return CloseDecision::HideToTray;
    }
    let effective_exit = exit_on_close && !minimize_to_tray;
    let exit = quits_on_close(effective_exit, minimized_at, now_ms);
    close_decision(exit, dirty, waiting)
}

fn quits_on_close(exit_on_close: bool, minimized_at: Option<f64>, now_ms: f64) -> bool {
    exit_on_close || within_second_close(minimized_at, now_ms)
}

fn within_second_close(minimized_at: Option<f64>, now_ms: f64) -> bool {
    minimized_at.is_some_and(|at| (0.0..=SECOND_CLOSE_MS).contains(&(now_ms - at)))
}

fn external_quit(requested: bool, allowed: bool, waiting: bool) -> bool {
    requested && !allowed && !waiting
}

#[cfg(feature = "updater")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RestartDecision {
    Wait,
    Restart,
    Confirm,
    Hold,
}

#[cfg(feature = "updater")]
fn restart_decision(due: bool, closing: bool, dirty: bool, focused: bool) -> RestartDecision {
    match (due && !closing, focused, dirty) {
        (false, _, _) => RestartDecision::Wait,
        (true, false, _) => RestartDecision::Hold,
        (true, true, true) => RestartDecision::Confirm,
        (true, true, false) => RestartDecision::Restart,
    }
}

fn reveal(ctx: &Context, tray_hidden: &mut bool) {
    let was_hidden =
        *tray_hidden || window_hidden(ctx) || ctx.input(|i| i.viewport().minimized) == Some(true);
    *tray_hidden = false;
    if was_hidden {
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CloseChoice {
    SaveAndQuit,
    Quit,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CloseReason {
    Quit,
    Restart,
}

fn close_texts(s: &Strings, reason: CloseReason) -> [&'static str; 5] {
    match reason {
        CloseReason::Quit => [
            s.close_title,
            s.close_body,
            s.btn_save_quit,
            s.btn_quit_nosave,
            s.btn_cancel,
        ],
        CloseReason::Restart => [
            s.restart_title,
            s.restart_body,
            s.btn_save_restart,
            s.btn_restart_nosave,
            s.btn_later,
        ],
    }
}

#[derive(Default)]
pub(super) struct CloseState {
    allowed: bool,
    confirm: Option<CloseReason>,
    after_install: Option<CloseReason>,
    minimized_at: Option<f64>,
}

impl CloseState {
    pub(super) fn second_close_armed(&self, now_ms: f64) -> bool {
        within_second_close(self.minimized_at, now_ms)
    }
}

impl App {
    pub(super) fn reveal_window(&mut self, ctx: &Context) {
        self.pending_tray_hide = false;
        reveal(ctx, &mut self.tray_hidden);
    }

    pub(super) fn hide_to_tray(&mut self, ctx: &Context) {
        self.pending_tray_hide = false;
        if self.has_tray() {
            self.tray_hidden = true;
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        } else {
            self.tray_hidden = false;
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
    }

    pub(super) fn request_tray_quit(&mut self, ctx: &Context, cx: &Cx) {
        self.settle_profile_saves(cx.s);
        if self.session.is_dirty() && self.close.after_install.is_none() {
            self.close.confirm = Some(CloseReason::Quit);
            self.reveal_window(ctx);
        } else {
            self.quit(ctx, CloseReason::Quit);
        }
    }

    pub(super) fn handle_close(&mut self, ctx: &Context, cx: &Cx, now_ms: f64) {
        let requested = ctx.input(|i| i.viewport().close_requested());
        let waiting = self.close.after_install.is_some();
        if external_quit(self.exit_request.requested(), self.close.allowed, waiting) {
            self.quit(ctx, CloseReason::Quit);
        } else if requested && !self.close.allowed {
            self.settle_profile_saves(cx.s);
            let cfg = self.session.config();
            match close_action(
                cfg!(windows) && cfg.minimize_to_tray,
                self.has_tray(),
                cfg.exit_on_close,
                self.session.is_dirty(),
                waiting,
                self.close.minimized_at,
                now_ms,
            ) {
                CloseDecision::Quit => self.quit(ctx, CloseReason::Quit),
                CloseDecision::HideToTray => {
                    ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                    self.hide_to_tray(ctx);
                    ctx.request_repaint();
                }
                CloseDecision::Minimize => {
                    ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                    self.close.minimized_at = Some(now_ms);
                    ctx.request_repaint();
                }
                CloseDecision::Confirm => {
                    ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                    self.close.confirm = Some(CloseReason::Quit);
                    self.reveal_window(ctx);
                }
                CloseDecision::Wait => ctx.send_viewport_cmd(ViewportCommand::CancelClose),
            }
        }
        if let Some(reason) = self.close.after_install
            && !self.installing()
        {
            self.quit(ctx, reason);
        }
    }

    pub(super) fn close_dialogs(&mut self, ctx: &Context, cx: &Cx) {
        if let Some(reason) = self.close.confirm {
            self.close_dialog(ctx, cx, reason);
        } else if let Some(reason) = self.close.after_install {
            self.install_wait_dialog(ctx, cx, reason);
        }
    }

    fn close_dialog(&mut self, ctx: &Context, cx: &Cx, reason: CloseReason) {
        let s = cx.s;
        let [title, body, save, discard, cancel] = close_texts(s, reason);
        let name = self.session.config().active_profile.clone();
        let mut choice = None;
        let response = Modal::new(Id::unique("close_dialog")).show(ctx, |ui| {
            ui.set_width(CLOSE_DIALOG_WIDTH);
            ui.label(theme::bold(title));
            ui.label(fill(body, &[("name", &name)]));
            ui.add_space(6.0);
            let buttons = Buttons::confirm(save, cancel).secondary(discard);
            choice = dialog::buttons(ui, &buttons).map(|picked| match picked {
                Choice::Primary => CloseChoice::SaveAndQuit,
                Choice::Secondary => CloseChoice::Quit,
                Choice::Cancel => CloseChoice::Cancel,
            });
        });
        match choice.or(response.should_close().then_some(CloseChoice::Cancel)) {
            None => {}
            Some(CloseChoice::SaveAndQuit) => {
                if self
                    .profiles
                    .save_active_now(s, &mut self.session, &mut self.notices)
                {
                    self.quit(ctx, reason);
                } else {
                    self.cancel_close();
                }
            }
            Some(CloseChoice::Quit) => self.quit(ctx, reason),
            Some(CloseChoice::Cancel) => self.cancel_close(),
        }
    }

    fn install_wait_dialog(&mut self, ctx: &Context, cx: &Cx, reason: CloseReason) {
        let s = cx.s;
        let response = Modal::new(Id::unique("install_wait")).show(ctx, |ui| {
            ui.set_width(CLOSE_DIALOG_WIDTH);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(theme::bold(s.install_wait_title));
            });
            ui.label(s.install_wait_body);
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                let quit = ui.button(s.btn_quit_now).clicked();
                (quit, ui.button(s.btn_keep_open).clicked())
            })
            .inner
        });
        let (quit, keep_open) = response.inner;
        if quit {
            self.close_now(ctx, reason);
        } else if keep_open || response.should_close() {
            self.cancel_close();
        }
    }

    fn settle_profile_saves(&mut self, s: &Strings) {
        self.profiles
            .settle(s, &mut self.session, &mut self.notices);
    }

    fn cancel_close(&mut self) {
        self.close = CloseState::default();
        #[cfg(feature = "updater")]
        if self.updater.restart_due() {
            self.updater.hold_restart();
        }
    }

    fn quit(&mut self, ctx: &Context, reason: CloseReason) {
        if self.installing() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.close = CloseState {
                after_install: Some(reason),
                ..CloseState::default()
            };
            self.reveal_window(ctx);
            return;
        }
        self.close_now(ctx, reason);
    }

    fn close_now(&mut self, ctx: &Context, reason: CloseReason) {
        if reason == CloseReason::Restart {
            self.restart.store(true, Ordering::Release);
        }
        self.close = CloseState {
            allowed: true,
            ..CloseState::default()
        };
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    #[cfg(feature = "updater")]
    pub(super) fn handle_restart(&mut self, ctx: &Context) {
        let closing = self.close.allowed
            || self.close.confirm.is_some()
            || self.close.after_install.is_some()
            || ctx.input(|i| i.viewport().close_requested());
        if self.updater.restart_due() {
            self.settle_profile_saves(self.cx().s);
        }
        let dirty = self.session.is_dirty();
        let asked = self.updater.take_restart_request();
        let focused = asked || ctx.input(|i| i.viewport().focused).unwrap_or(true);
        match restart_decision(self.updater.restart_due(), closing, dirty, focused) {
            RestartDecision::Wait => {}
            RestartDecision::Restart => self.quit(ctx, CloseReason::Restart),
            RestartDecision::Confirm => {
                self.updater.hold_restart();
                self.close.confirm = Some(CloseReason::Restart);
            }
            RestartDecision::Hold => {
                self.updater.hold_restart();
                ctx.request_repaint();
            }
        }
    }

    #[cfg(feature = "updater")]
    fn installing(&self) -> bool {
        self.updater.installing()
    }

    #[cfg(not(feature = "updater"))]
    fn installing(&self) -> bool {
        false
    }
}
