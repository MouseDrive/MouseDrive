//! Tells a resting window that the output has started to move.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

use crate::output::OutputFrame;

/// No window rests. The control loop counts its ticks from 1.
const NOT_RESTING: u64 = 0;

#[derive(Default)]
pub(super) struct RestingView {
    /// The tick that the window shows while it rests.
    shown_tick: AtomicU64,
    bell: OnceLock<SyncSender<()>>,
}

impl RestingView {
    /// Only the first caller gets the wake-ups.
    pub(super) fn attach(&self) -> Option<Receiver<()>> {
        let (bell, rings) = sync_channel(1);
        self.bell.set(bell).ok().map(|()| rings)
    }

    pub(super) fn rest(&self, shown_tick: Option<u64>) {
        self.shown_tick
            .store(shown_tick.unwrap_or(NOT_RESTING), Ordering::Release);
    }

    /// Rings once for each rest. The control loop calls this, so it never waits.
    pub(super) fn output_moved(&self, moved_tick: u64) {
        let shown = self.shown_tick.load(Ordering::Acquire);
        if shown == NOT_RESTING || moved_tick <= shown {
            return;
        }
        let woken = self.shown_tick.compare_exchange(
            shown,
            NOT_RESTING,
            Ordering::AcqRel,
            Ordering::Relaxed,
        );
        if woken.is_ok()
            && let Some(bell) = self.bell.get()
        {
            // A full channel already holds a wake-up.
            let _ = bell.try_send(());
        }
    }
}

/// Remembers the tick in which the output last changed.
#[derive(Default)]
pub(super) struct Movement {
    frame: Option<OutputFrame>,
    tick: u64,
}

impl Movement {
    pub(super) fn follow(&mut self, frame: &OutputFrame, tick: u64) -> u64 {
        if self.frame != Some(*frame) {
            self.frame = Some(*frame);
            self.tick = tick;
        }
        self.tick
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::Receiver;

    use super::super::Command;
    use super::super::setting_change_tests::Rig;
    use crate::config::Config;
    use crate::output::OutputFrame;

    const LONGEST_SETTLE_TICKS: usize = 5000;
    const FLICK_COUNTS: i64 = 400;

    fn shown(rig: &Rig) -> (OutputFrame, u64) {
        let snap = rig.shared.snapshot();
        (snap.frame, snap.tick)
    }

    /// The wheel stands still at the centre.
    fn centered(config: &Config) -> (Rig, Receiver<()>) {
        let mut rig = Rig::new(config);
        let rings = rig.shared.attach_window().expect("the first window");
        rig.shared.send(Command::ResetSteering);
        let settled = (0..LONGEST_SETTLE_TICKS).any(|_| rig.tick() == 0.0);
        assert!(settled, "the wheel returns to the centre");
        rig.tick();
        (rig, rings)
    }

    fn run(rig: &mut Rig, ticks: usize) {
        for _ in 0..ticks {
            rig.tick();
        }
    }

    fn rest(rig: &Rig) {
        rig.shared.rest_window(Some(shown(rig).1));
    }

    #[test]
    fn the_first_movement_wakes_the_window_in_every_steering_mode() {
        for mode in 0..=4 {
            let mut config = Config::default();
            config.tuning.steering_mode = mode;
            let (mut rig, rings) = centered(&config);
            rest(&rig);
            run(&mut rig, 50);
            assert!(rings.try_recv().is_err(), "mode {mode}: nothing moved");

            rig.io.counts = FLICK_COUNTS;
            let moved = (0..5).any(|_| rig.tick() != 0.0);
            assert!(moved, "mode {mode}: the wheel leaves the centre");
            assert!(rings.try_recv().is_ok(), "mode {mode}: no wake-up");
        }
    }

    #[test]
    fn the_pedals_wake_the_window_too() {
        let (mut rig, rings) = centered(&Config::default());
        rest(&rig);
        rig.io.left = true;
        run(&mut rig, 5);
        assert_ne!(shown(&rig).0, OutputFrame::NEUTRAL);
        assert!(rings.try_recv().is_ok());
    }

    #[test]
    fn a_window_that_draws_by_itself_is_left_alone() {
        let (mut rig, rings) = centered(&Config::default());
        rig.io.counts = FLICK_COUNTS;
        rig.tick();
        assert!(rings.try_recv().is_err(), "it does not rest yet");

        rest(&rig);
        rig.shared.rest_window(None);
        rig.io.counts = FLICK_COUNTS;
        rig.tick();
        assert!(rings.try_recv().is_err(), "it draws again");
    }

    #[test]
    fn one_rest_brings_one_wake_up() {
        let (mut rig, rings) = centered(&Config::default());
        rest(&rig);
        for _ in 0..20 {
            rig.io.counts = FLICK_COUNTS;
            rig.tick();
        }
        assert_eq!(rings.try_iter().count(), 1);
        rig.io.counts = FLICK_COUNTS;
        rig.tick();
        assert!(rings.try_recv().is_err());
    }

    #[test]
    fn a_movement_while_the_window_was_drawing_is_not_lost() {
        let (mut rig, rings) = centered(&Config::default());
        let (_, drawn_tick) = shown(&rig);
        rig.io.counts = FLICK_COUNTS;
        rig.tick();
        rig.shared.rest_window(Some(drawn_tick));
        rig.tick();
        assert!(rings.try_recv().is_ok());
    }

    #[test]
    fn only_one_window_can_wait() {
        let rig = Rig::new(&Config::default());
        assert!(rig.shared.attach_window().is_some());
        assert!(rig.shared.attach_window().is_none());
    }
}
