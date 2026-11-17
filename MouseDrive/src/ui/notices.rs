#![deny(unsafe_code)]

use eframe::egui::Ui;

use super::icons::{self, Icon};
use super::widgets::Cx;

const MAX_NOTICES: usize = 5;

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

#[derive(Default)]
pub struct Notices {
    items: Vec<Notice>,
}

impl Notices {
    pub fn push(&mut self, notice: Notice) {
        if self.items.contains(&notice) {
            return;
        }
        self.items.push(notice);
        if self.items.len() > MAX_NOTICES {
            self.items.remove(0);
        }
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.push(Notice::new(Level::Error, text));
    }

    pub fn show(&mut self, ui: &mut Ui, cx: &Cx) {
        let mut dismissed = None;
        for (i, notice) in self.items.iter().enumerate() {
            let visuals = ui.visuals();
            let (icon, color, label) = match notice.level {
                Level::Info => (Icon::Info, visuals.text_color(), cx.s.lvl_info),
                Level::Warn => (Icon::Warning, visuals.warn_fg_color, cx.s.lvl_warn),
                Level::Error => (Icon::Blocked, visuals.error_fg_color, cx.s.lvl_error),
            };
            ui.horizontal_wrapped(|ui| {
                icons::show(ui, icon, color, label);
                ui.label(&notice.text);
                if let Some((label, url)) = notice.link {
                    ui.hyperlink_to(label, url);
                }
                if ui.small_button(cx.s.btn_dismiss).clicked() {
                    dismissed = Some(i);
                }
            });
        }
        if let Some(i) = dismissed {
            self.items.remove(i);
        }
    }
}
