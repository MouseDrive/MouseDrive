//! The slower loop while paused, through the whole control tick.

use super::setting_change_tests::Rig;
use super::{Command, KEYBOARD_BINDING, Options, pace};
use crate::bind::BindTarget;
use crate::config::Config;

const NORMAL_MS: f64 = 4.0;
const PAUSED_MS: f64 = 16.0;

fn config(interval_ms: i32) -> Config {
    Config {
        thread_interval_ms: interval_ms,
        ..Config::default()
    }
}

fn paused_rig(config: &Config) -> Rig {
    let mut rig = Rig::new(config);
    rig.shared.send(Command::SetCapture(false));
    rig.tick();
    rig
}

/// Presses the capture key for one tick and releases it.
fn press_capture_key(rig: &mut Rig) {
    rig.io.key = Some(rig.shared.config().1.capture_toggle_key);
    rig.paced_tick();
    rig.io.key = None;
}

#[test]
fn only_a_real_pause_slows_the_loop() {
    let mut rig = Rig::new(&config(4));
    assert_eq!(rig.engine.interval_ms(), NORMAL_MS);
    press_capture_key(&mut rig);
    assert_eq!(rig.engine.interval_ms(), PAUSED_MS);

    rig.shared.send(Command::StartBind(BindTarget::Steering));
    rig.tick();
    assert_eq!(rig.engine.interval_ms(), NORMAL_MS);
    rig.shared.send(Command::CancelBind);
    rig.tick();
    assert_eq!(rig.engine.interval_ms(), PAUSED_MS);

    rig.shared.set_gui_keyboard(KEYBOARD_BINDING);
    rig.io.foreground = true;
    rig.tick();
    assert_eq!(rig.engine.interval_ms(), NORMAL_MS);

    let test_counter = true;
    let mut counting = Rig::with_options(&config(4), Options { test_counter });
    counting.shared.send(Command::SetCapture(false));
    counting.tick();
    assert_eq!(counting.engine.interval_ms(), NORMAL_MS);
}

#[test]
fn a_longer_interval_that_the_user_chose_stays() {
    assert_eq!(paused_rig(&config(20)).engine.interval_ms(), 20.0);
    assert_eq!(paused_rig(&config(1)).engine.interval_ms(), PAUSED_MS);
}

#[test]
fn starting_with_the_key_is_back_at_the_normal_pace_from_the_first_step() {
    let mut slow = paused_rig(&config(4));
    let mut rig = paused_rig(&config(4));
    (0..5).for_each(|_| slow.paced_tick());
    (0..5).for_each(|_| rig.tick_after(NORMAL_MS));
    for rig in [&mut slow, &mut rig] {
        rig.io.left = true;
        rig.io.key = Some(rig.shared.config().1.capture_toggle_key);
    }
    slow.paced_tick();
    rig.tick_after(NORMAL_MS);
    assert!(slow.shared.snapshot().capture);
    let now_ms = slow.now_ms;
    assert_eq!(
        pace(now_ms, slow.engine.interval_ms(), now_ms),
        (now_ms + NORMAL_MS, NORMAL_MS)
    );
    // The time spent paused does not press the throttle further.
    let throttle = |rig: &Rig| rig.shared.snapshot().frame.throttle;
    assert!(throttle(&rig) > 0.0);
    assert_eq!(throttle(&slow), throttle(&rig));
}

#[test]
fn changing_the_pace_never_looks_like_a_slow_loop() {
    for interval_ms in [1, 4, 20] {
        let mut rig = Rig::new(&config(interval_ms));
        for _ in 0..4 {
            for _ in 0..700 {
                rig.paced_tick();
                let snap = rig.shared.snapshot();
                assert!(!snap.health.slow_loop(), "{:?}", snap.health);
                assert_eq!(snap.target_hz, 1000.0 / rig.engine.interval_ms());
            }
            let (snap, hz) = (rig.shared.snapshot(), 1000.0 / rig.engine.interval_ms());
            if interval_ms > 1 {
                assert!(
                    (snap.loop_summary.hz - hz).abs() < 1.0,
                    "{}",
                    snap.loop_summary.hz
                );
            }
            let before_ms = rig.engine.interval_ms();
            press_capture_key(&mut rig);
            let restarted = rig.shared.snapshot().loop_summary.samples == 0;
            assert_eq!(restarted, rig.engine.interval_ms() != before_ms);
        }
    }
}
