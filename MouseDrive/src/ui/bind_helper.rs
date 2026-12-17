#![deny(unsafe_code)]

use eframe::egui::{Button, Context, ProgressBar, RichText, Window};
use mousedrive::bind::{BindPhase, BindTarget};
use mousedrive::control::{Command, Shared, Snapshot};

use super::widgets::Cx;
use crate::lang::{Strings, fill};

fn target_name(t: BindTarget, s: &Strings) -> &'static str {
    match t {
        BindTarget::Steering => s.bind_targets[0],
        BindTarget::Throttle => s.bind_targets[1],
        BindTarget::Brake => s.bind_targets[2],
        BindTarget::Clutch => s.bind_targets[3],
        BindTarget::Handbrake => s.bind_targets[4],
        BindTarget::GearUp => s.bind_targets[5],
        BindTarget::GearDown => s.bind_targets[6],
    }
}

pub fn phase_text(target: BindTarget, phase: BindPhase, s: &Strings) -> (String, Option<f32>) {
    let name = target_name(target, s);
    match phase {
        BindPhase::Countdown(ms) => {
            let secs = (ms / 1000.0).ceil().max(0.0);
            (
                fill(s.bind_countdown, &[("secs", &format!("{secs:.0}"))]),
                None,
            )
        }
        BindPhase::Sweep(p) => (fill(s.bind_sweep, &[("target", name)]), Some(p as f32)),
        BindPhase::Done => (name.to_string(), Some(1.0)),
    }
}

pub fn show(ctx: &Context, cx: &Cx, open: &mut bool, snap: &Snapshot, shared: &Shared) {
    Window::new(cx.s.bind_title)
        .open(open)
        .collapsible(false)
        .vscroll(true)
        .default_width(420.0)
        .show(ctx, |ui| {
            ui.label(cx.s.bind_intro);
            ui.add_space(6.0);
            let busy = snap.binding.is_some();
            ui.horizontal_wrapped(|ui| {
                for target in BindTarget::ALL {
                    if matches!(target, BindTarget::Clutch) && snap.frame.clutch.is_none()
                        || matches!(target, BindTarget::Handbrake) && snap.frame.handbrake.is_none()
                    {
                        continue;
                    }
                    let button = Button::new(target_name(target, cx.s));
                    if ui
                        .add_enabled(!busy && super::setup::can_bind(snap), button)
                        .clicked()
                    {
                        shared.send(Command::StartBind(target));
                    }
                }
            });
            let Some((target, phase)) = snap.binding else {
                return;
            };
            ui.add_space(6.0);
            let (text, progress) = phase_text(target, phase, cx.s);
            ui.label(RichText::new(text).strong());
            if let Some(p) = progress {
                ui.add(ProgressBar::new(p));
            }
            if ui.button(cx.s.btn_cancel).clicked() {
                shared.send(Command::CancelBind);
            }
        });
    if !*open {
        shared.send(Command::CancelBind);
    }
}
