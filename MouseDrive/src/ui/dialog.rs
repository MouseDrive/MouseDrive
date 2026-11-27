#![deny(unsafe_code)]

use eframe::egui::{Button, Key, Response, Ui};

use super::theme;

const SEEN_SALT: &str = "dialog_buttons_seen";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Primary,
    Secondary,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Primary,
    Cancel,
    Keep,
}

pub struct Buttons<'a> {
    pub primary: &'a str,
    pub enabled: bool,
    pub destructive: bool,
    pub secondary: Option<&'a str>,
    pub cancel: &'a str,
    pub focus: Focus,
    pub enter: bool,
}

impl<'a> Buttons<'a> {
    pub fn confirm(primary: &'a str, cancel: &'a str) -> Self {
        Self {
            primary,
            enabled: true,
            destructive: false,
            secondary: None,
            cancel,
            focus: Focus::Primary,
            enter: true,
        }
    }

    pub fn destructive(primary: &'a str, cancel: &'a str) -> Self {
        Self {
            destructive: true,
            focus: Focus::Cancel,
            ..Self::confirm(primary, cancel)
        }
    }

    pub fn secondary(self, label: &'a str) -> Self {
        Self {
            secondary: Some(label),
            ..self
        }
    }

    pub fn enabled(self, enabled: bool) -> Self {
        Self { enabled, ..self }
    }

    pub fn focus(self, focus: Focus) -> Self {
        Self { focus, ..self }
    }

    pub fn without_enter(self) -> Self {
        Self {
            enter: false,
            ..self
        }
    }
}

fn just_opened(ui: &Ui) -> bool {
    let id = ui.scope_id().with(SEEN_SALT);
    let frame = ui.ctx().cumulative_frame_nr();
    let last: Option<u64> = ui.data_mut(|data| {
        let last = data.get_temp(id);
        data.insert_temp(id, frame);
        last
    });
    last.is_none_or(|last| frame.saturating_sub(last) > 1)
}

fn primary_button(ui: &mut Ui, buttons: &Buttons) -> Response {
    let button = if buttons.destructive {
        Button::new(theme::bold(buttons.primary).color(theme::TEXT)).fill(theme::PRIMARY)
    } else {
        Button::new(buttons.primary)
    };
    ui.add_enabled(buttons.enabled, button)
}

fn cancel_button(ui: &mut Ui, buttons: &Buttons) -> Response {
    let button = Button::new(buttons.cancel);
    if buttons.destructive {
        ui.add(button.fill(theme::ELEVATED))
    } else {
        ui.add(button)
    }
}

pub fn buttons(ui: &mut Ui, buttons: &Buttons) -> Option<Choice> {
    let opened = just_opened(ui);
    ui.horizontal_wrapped(|ui| {
        let primary = primary_button(ui, buttons);
        let secondary = buttons.secondary.map(|label| ui.button(label));
        let cancel = cancel_button(ui, buttons);
        if opened {
            match buttons.focus {
                Focus::Primary => primary.request_focus(),
                Focus::Cancel => cancel.request_focus(),
                Focus::Keep => {}
            }
        }
        let focused = primary.has_focus()
            || cancel.has_focus()
            || secondary.as_ref().is_some_and(Response::has_focus);
        let enter = buttons.enter && !opened && !focused && ui.input(|i| i.key_pressed(Key::Enter));
        if primary.clicked() || (enter && buttons.enabled) {
            Some(Choice::Primary)
        } else if secondary.is_some_and(|response| response.clicked()) {
            Some(Choice::Secondary)
        } else if cancel.clicked() {
            Some(Choice::Cancel)
        } else {
            None
        }
    })
    .inner
}

pub fn resolve(choice: Option<Choice>, should_close: bool) -> Option<Choice> {
    choice.or(should_close.then_some(Choice::Cancel))
}
