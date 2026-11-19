#![deny(unsafe_code)]

use std::time::Duration;

use eframe::egui::accesskit::Live;
use eframe::egui::{Align2, Area, Context, Frame, Id, Margin, Order, Stroke, Ui, vec2};

use super::icons::{self, Icon};
use super::theme;
use super::widgets::Cx;

const MAX_NOTICES: usize = 5;
const TOAST_BASE_MS: f64 = 6000.0;
const TOAST_PER_CHAR_MS: f64 = 60.0;
const TOAST_MAX_MS: f64 = 20000.0;
const TOAST_WIDTH: f32 = 380.0;
const TOAST_EDGE: f32 = 16.0;
const TOAST_PADDING: i8 = 10;
const TOAST_AREA: &str = "toasts";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub level: Level,
    pub text: String,
    pub link: Option<(&'static str, &'static str)>,
}

impl Notice {
    pub fn new(level: Level, text: impl Into<String>) -> Self {
        Self {
            level,
            text: text.into(),
            link: None,
        }
    }

    pub fn with_link(self, label: &'static str, url: &'static str) -> Self {
        Self {
            link: Some((label, url)),
            ..self
        }
    }
}

pub fn toast_lifetime_ms(text: &str) -> f64 {
    let reading = text.chars().count() as f64 * TOAST_PER_CHAR_MS;
    (TOAST_BASE_MS + reading).min(TOAST_MAX_MS)
}

struct Toast {
    notice: Notice,
    until_ms: Option<f64>,
}

#[derive(Default)]
pub struct Notices {
    items: Vec<Notice>,
    toasts: Vec<Toast>,
}

impl Notices {
    pub fn push(&mut self, notice: Notice) {
        if notice.level == Level::Info {
            self.push_toast(notice);
            return;
        }
        if self.items.contains(&notice) {
            return;
        }
        self.items.push(notice);
        if self.items.len() > MAX_NOTICES {
            self.items.remove(0);
        }
    }

    fn push_toast(&mut self, notice: Notice) {
        if self.toasts.iter().any(|toast| toast.notice == notice) {
            return;
        }
        self.toasts.push(Toast {
            notice,
            until_ms: None,
        });
        if self.toasts.len() > MAX_NOTICES {
            self.toasts.remove(0);
        }
    }

    pub fn toasts(&mut self, ctx: &Context, cx: &Cx, now_ms: f64) {
        if self.toasts.is_empty() {
            return;
        }
        let mut dismissed = None;
        Area::new(Id::unique(TOAST_AREA))
            .anchor(Align2::RIGHT_BOTTOM, vec2(-TOAST_EDGE, -TOAST_EDGE))
            .order(Order::Foreground)
            .show(ctx, |ui| {
                ui.set_max_width(TOAST_WIDTH);
                for (i, toast) in self.toasts.iter_mut().enumerate() {
                    let lifetime = toast_lifetime_ms(&toast.notice.text);
                    let shown = toast_frame().show(ui, |ui| {
                        ui.push_id(i, |ui| toast_body(ui, cx, &toast.notice)).inner
                    });
                    if shown.inner {
                        dismissed = Some(i);
                    }
                    let held = ui.rect_contains_pointer(shown.response.rect);
                    if held || toast.until_ms.is_none() {
                        toast.until_ms = Some(now_ms + lifetime);
                    }
                }
            });
        if let Some(i) = dismissed {
            self.toasts.remove(i);
        }
        self.toasts
            .retain(|toast| toast.until_ms.is_none_or(|until| until > now_ms));
        let next = self
            .toasts
            .iter()
            .filter_map(|toast| toast.until_ms)
            .fold(f64::INFINITY, f64::min);
        if next.is_finite() {
            let wait = Duration::from_secs_f64((next - now_ms).max(0.0) / 1000.0);
            ctx.request_repaint_after(wait);
        }
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.push(Notice::new(Level::Error, text));
    }

    pub fn show(&mut self, ui: &mut Ui, cx: &Cx) {
        let mut dismissed = None;
        for (i, notice) in self.items.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                if notice_row(ui, cx, notice, Live::Off) {
                    dismissed = Some(i);
                }
            });
        }
        if let Some(i) = dismissed {
            self.items.remove(i);
        }
    }
}

fn notice_row(ui: &mut Ui, cx: &Cx, notice: &Notice, live: Live) -> bool {
    let visuals = ui.visuals();
    let (icon, color, label) = match notice.level {
        Level::Info => (Icon::Info, visuals.text_color(), cx.s.lvl_info),
        Level::Warn => (Icon::Warning, visuals.warn_fg_color, cx.s.lvl_warn),
        Level::Error => (Icon::Blocked, visuals.error_fg_color, cx.s.lvl_error),
    };
    icons::show(ui, icon, color, label);
    let text = ui.label(&notice.text);
    if live != Live::Off {
        ui.ctx()
            .accesskit_node_builder(text.id, |node| node.set_live(live));
    }
    if let Some((label, url)) = notice.link {
        ui.hyperlink_to(label, url);
    }
    ui.small_button(cx.s.btn_dismiss).clicked()
}

fn toast_frame() -> Frame {
    Frame::new()
        .fill(theme::ELEVATED)
        .stroke(Stroke::new(1.0_f32, theme::CONTROL_BORDER))
        .corner_radius(theme::CORNER)
        .inner_margin(Margin::same(TOAST_PADDING))
}

fn toast_body(ui: &mut Ui, cx: &Cx, notice: &Notice) -> bool {
    ui.horizontal_wrapped(|ui| notice_row(ui, cx, notice, Live::Polite))
        .inner
}
