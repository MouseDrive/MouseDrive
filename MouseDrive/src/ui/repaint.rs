#![deny(unsafe_code)]

use std::io;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use eframe::egui::Context;
use mousedrive::bind::{BindPhase, BindTarget};
use mousedrive::control::{AbSide, Snapshot};
use mousedrive::input::DeviceFilter;
use mousedrive::logic::BrakePhase;
use mousedrive::output::OutputFrame;
use mousedrive::status::{AppStatus, Connection, SessionState};

pub(super) const FAST: Duration = Duration::from_millis(16);
const IDLE: Duration = Duration::from_millis(150);
const BACKGROUND: Duration = Duration::from_millis(250);
const COVERED: Duration = Duration::from_secs(1);
const HOLD_MS: f64 = 300.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Shown {
    status: AppStatus,
    connection: Connection,
    capture: bool,
    binding: Option<(BindTarget, BindPhase)>,
    ab_side: Option<AbSide>,
    pending_apply: bool,
    frame: OutputFrame,
    steering_raw: f64,
    throttle_target: f64,
    throttle_pressed: bool,
    brake_pressed: bool,
    clutch_pressed: bool,
    handbrake_pressed: bool,
    brake_floor: f64,
    brake_phase: BrakePhase,
    counts_total: i64,
    device_filter: DeviceFilter,
    registration_ok: bool,
    session: SessionState,
    drops_since_center: u64,
}

impl Shown {
    pub(super) fn of(snap: &Snapshot) -> Self {
        Self {
            status: snap.status,
            connection: snap.connection,
            capture: snap.capture,
            binding: snap.binding,
            ab_side: snap.ab_side,
            pending_apply: snap.pending_apply,
            frame: snap.frame,
            steering_raw: snap.steering_raw,
            throttle_target: snap.throttle_target,
            throttle_pressed: snap.throttle_pressed,
            brake_pressed: snap.brake_pressed,
            clutch_pressed: snap.clutch_pressed,
            handbrake_pressed: snap.handbrake_pressed,
            brake_floor: snap.brake_floor,
            brake_phase: snap.brake_phase,
            counts_total: snap.counts_total,
            device_filter: snap.device_filter,
            registration_ok: snap.registration_ok,
            session: snap.session,
            drops_since_center: snap.drops_since_center,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Load {
    pub focused: bool,
    pub busy: bool,
    /// Other windows hide this one completely.
    pub covered: bool,
    pub animating: bool,
}

fn repaint_after(load: Load) -> Duration {
    match load {
        Load { busy: true, .. } => FAST,
        Load {
            focused: true,
            animating: true,
            ..
        } => FAST,
        Load { focused: true, .. } => IDLE,
        Load { covered: true, .. } => COVERED,
        _ => BACKGROUND,
    }
}

/// The slow pace of a window in front, which the first movement has to interrupt.
/// Behind other windows the slow pace is there to leave the processor to the game.
pub(super) fn rests(after: Duration) -> bool {
    after == IDLE
}

/// Repaints from a thread of its own, because the control loop must not wait for the window.
pub(super) fn wake_on(rings: Receiver<()>, ctx: Context) -> io::Result<()> {
    std::thread::Builder::new()
        .name("wake".into())
        .spawn(move || rings.iter().for_each(|()| ctx.request_repaint()))
        .map(drop)
}

#[derive(Debug, Default)]
pub(super) struct RepaintPlan {
    shown: Option<Shown>,
    changed_at_ms: Option<f64>,
}

impl RepaintPlan {
    pub(super) fn next(&mut self, shown: Shown, now_ms: f64, load: Load) -> Duration {
        if self.shown != Some(shown) {
            self.shown = Some(shown);
            self.changed_at_ms = Some(now_ms);
        }
        let recent = self
            .changed_at_ms
            .is_some_and(|at| (0.0..=HOLD_MS).contains(&(now_ms - at)));
        repaint_after(Load {
            animating: load.animating || recent,
            ..load
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{channel, sync_channel};

    use eframe::egui::RawInput;

    use super::*;

    const HIDDEN: Load = Load {
        focused: false,
        busy: false,
        covered: true,
        animating: false,
    };

    #[test]
    fn only_a_covered_window_without_focus_or_work_rests() {
        assert_eq!(repaint_after(HIDDEN), COVERED);
        let animating = true;
        assert_eq!(
            repaint_after(Load {
                animating,
                ..HIDDEN
            }),
            COVERED
        );
        let covered = false;
        assert_eq!(repaint_after(Load { covered, ..HIDDEN }), BACKGROUND);
        let busy = true;
        assert_eq!(repaint_after(Load { busy, ..HIDDEN }), FAST);
        let focused = true;
        assert_eq!(repaint_after(Load { focused, ..HIDDEN }), IDLE);
    }

    #[test]
    fn a_change_does_not_wake_a_covered_window() {
        let mut plan = RepaintPlan::default();
        let snap = Snapshot::default();
        assert_eq!(plan.next(Shown::of(&snap), 0.0, HIDDEN), COVERED);
        let moved = Snapshot {
            counts_total: 1,
            ..snap
        };
        assert_eq!(plan.next(Shown::of(&moved), 10.0, HIDDEN), COVERED);
        let focused = true;
        let front = Load { focused, ..HIDDEN };
        assert_eq!(plan.next(Shown::of(&moved), 20.0, front), FAST);
        assert_eq!(
            plan.next(Shown::of(&moved), 20.0 + 2.0 * HOLD_MS, front),
            IDLE
        );
    }

    #[test]
    fn only_a_still_window_in_front_waits_for_movement() {
        let mut plan = RepaintPlan::default();
        let shown = Shown::of(&Snapshot::default());
        let front = Load {
            focused: true,
            ..Load::default()
        };
        assert!(!rests(plan.next(shown, 0.0, front)), "just changed");
        assert!(rests(plan.next(shown, 2.0 * HOLD_MS, front)));
        assert!(!rests(plan.next(shown, 2.0 * HOLD_MS, HIDDEN)));
        assert!(!rests(plan.next(shown, 2.0 * HOLD_MS, Load::default())));
    }

    #[test]
    fn a_wake_up_ends_each_rest_at_once() {
        const PATIENCE: Duration = Duration::from_secs(10);
        let ctx = Context::default();
        let (asked, requests) = channel();
        ctx.set_request_repaint_callback(move |info| {
            let _ = asked.send(info.delay);
        });
        let (bell, rings) = sync_channel(1);
        wake_on(rings, ctx.clone()).expect("the thread starts");
        for _ in 0..2 {
            // egui asks for a few frames of its own at the start and after each wake-up.
            loop {
                let mut frame = ctx.run_ui(RawInput::default(), |_| {});
                frame.textures_delta.clear();
                if requests.try_iter().count() == 0 {
                    break;
                }
            }
            ctx.request_repaint_after(IDLE);
            assert_eq!(requests.recv_timeout(PATIENCE), Ok(IDLE));
            bell.send(()).expect("the thread listens");
            assert_eq!(requests.recv_timeout(PATIENCE), Ok(Duration::ZERO));
        }
    }
}
