#![deny(unsafe_code)]

use eframe::egui::{CollapsingHeader, Ui};
use mousedrive::bind::{BindPhase, BindTarget};

use super::icons::{self, Icon};
use super::theme::Text;
use super::widgets::Cx;
use super::{App, Tab, dashboard, theme};

const STEP_COLUMNS_WIDTH: f32 = 720.0;
const STEP_COUNT: usize = 3;
const BIND_COMPLETE_AT: f64 = 0.9;

pub type Binding = Option<(BindTarget, BindPhase)>;

pub fn bind_completed(before: Binding, now: Binding) -> bool {
    let finished = match before {
        Some((_, BindPhase::Done)) => true,
        Some((_, BindPhase::Sweep(progress))) => progress >= BIND_COMPLETE_AT,
        Some((_, BindPhase::Countdown(_))) | None => false,
    };
    finished && now.is_none()
}

impl App {
    pub(super) fn note_bind(&mut self, before: Binding) {
        if bind_completed(before, self.snap.binding) && !self.session.config().onboarding_bound {
            self.session.config_mut().onboarding_bound = true;
        }
    }

    fn steps_done(&self) -> [bool; STEP_COUNT] {
        let setup = &self.setup.info;
        [
            setup.seq > 0 && !setup.report.has_failures(),
            self.session.config().onboarding_bound,
            false,
        ]
    }

    fn step(&mut self, ui: &mut Ui, cx: &Cx, i: usize, done: bool) {
        let steps = [
            (cx.s.step_setup, cx.s.step_setup_desc),
            (cx.s.step_bind, cx.s.step_bind_desc),
            (cx.s.step_tune, cx.s.step_tune_desc),
        ];
        let (title, detail) = steps[i];
        ui.horizontal(|ui| {
            if done {
                icons::show(ui, Icon::Check, cx.pal.ok, cx.s.step_done);
            } else {
                ui.label(theme::bold(format!("{:02}", i + 1)).color(theme::ACCENT));
            }
            if ui.button(title).clicked() {
                match i {
                    0 => self.setup.open = true,
                    1 => self.bind_helper_open = true,
                    _ => self.tab = Tab::Steering,
                }
            }
        });
        theme::hint(ui, detail);
    }

    fn steps(&mut self, ui: &mut Ui, cx: &Cx, done: [bool; STEP_COUNT]) {
        if ui.available_width() >= STEP_COLUMNS_WIDTH {
            ui.columns(STEP_COUNT, |columns| {
                for (i, column) in columns.iter_mut().enumerate() {
                    self.step(column, cx, i, done[i]);
                }
            });
        } else {
            for (i, done) in done.into_iter().enumerate() {
                self.step(ui, cx, i, done);
            }
        }
    }

    pub(super) fn overview(&mut self, ui: &mut Ui, cx: &Cx) {
        if let Some(action) = dashboard::show(ui, cx, &self.snap, self.session.config()) {
            self.run_dashboard_action(action);
        }
        ui.add_space(12.0);
        let done = self.steps_done();
        let title = theme::styled(cx.s.getting_started, Text::Title);
        theme::card(ui, |ui| {
            if done[0] && done[1] {
                CollapsingHeader::new(title)
                    .id_salt("getting_started")
                    .default_open(false)
                    .show(ui, |ui| self.steps(ui, cx, done));
            } else {
                ui.label(title);
                self.steps(ui, cx, done);
            }
        });
        ui.add_space(12.0);
        theme::card(ui, |ui| {
            ui.label(theme::bold(cx.s.learn_title));
            theme::hint(ui, cx.s.learn_desc);
            theme::hint(ui, cx.s.live_shortcuts);
        });
    }
}
