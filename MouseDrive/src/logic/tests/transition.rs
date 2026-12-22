//! Settings that change while the wheel is held away from the center.

use super::*;

const STEPS_MS: [f64; 4] = [0.5, 1.0, 4.0, 8.0];
const FADE_MS: f64 = 100.0;
const PROFILES: [&str; 11] = [
    ADAPTIVE_EXPO,
    ADAPTIVE_EXPO_KONTRA,
    CUSTOM_EMA,
    trail::PROFILE,
    damping::LINEAR,
    damping::COMBINED,
    sensitivity::DYNAMIC,
    sensitivity::ACC,
    sensitivity::BOTH,
    speed_brake::PROFILE,
    controls::CENTER,
];

type Edit = fn(&mut Tuning);

const EDITS: [Edit; 9] = [
    |t| t.steering_saturation = 0.5,
    |t| t.steering_deadzone = 0.1,
    |t| t.steering_expo = 3.0,
    |t| t.steering_expo_linear = 1.0,
    |t| t.steering_layers.expo = false,
    |t| {
        t.steering_layers.curve = crate::curve::Curve {
            mode: 1,
            points: vec![[0.0, 0.0], [0.6, 0.2], [1.0, 1.0]],
        }
    },
    |t| {
        t.steering_mode = SteeringMode::Filtered.to_i32();
        t.steering_expo = 3.0;
    },
    |t| {
        t.steering_mode = SteeringMode::Adaptive.to_i32();
        t.steering_expo_linear = 1.0;
    },
    |t| {
        t.steering_mode = SteeringMode::Linear.to_i32();
        t.steering_saturation = 0.5;
        t.steering_expo = 3.0;
    },
];

fn expo(mode: SteeringMode) -> Config {
    let mut c = Config::default();
    c.tuning.steering_mode = mode.to_i32();
    c.tuning.steering_spring_strength = 0.0;
    c.tuning.steering_layers.expo = true;
    c
}

fn edited(c: &Config, edit: Edit) -> Config {
    let mut c = c.clone();
    edit(&mut c.tuning);
    assert!(c.validate().is_empty());
    c
}

fn held(c: &Config, share: f64) -> MouseDriveState {
    let mut s = MouseDriveState::new();
    s.steering = share * STEERING_RANGE;
    run(&mut s, c, 1000.0, 4.0);
    s
}

fn run(s: &mut MouseDriveState, c: &Config, ms: f64, dt: f64) {
    for _ in 0..(ms / dt).round() as usize {
        tick(s, c, 0, false, dt);
    }
}

fn change(s: &mut MouseDriveState, old: &Config, new: &Config) {
    s.reseed_after_config_change(&old.tuning, &new.tuning);
}

/// Output of a wheel that had these settings all along.
fn settled(c: &Config, steering: f64, dt: f64) -> f64 {
    let mut s = MouseDriveState::new();
    s.steering = steering;
    run(&mut s, c, 1000.0, dt);
    s.steering_output()
}

/// Changes the settings, then checks every tick and the final position.
fn check_fade(mut s: MouseDriveState, old: &Config, new: &Config, dt: f64) {
    let before = s.steering_output();
    let expected = settled(new, s.steering, dt);
    // The spring keeps moving the wheel by itself.
    let spring = 2e-4 * dt;
    let largest = (expected - before).abs() * dt / FADE_MS + spring;
    change(&mut s, old, new);
    let mut previous = before;
    for _ in 0..(1000.0 / dt) as usize {
        tick(&mut s, new, 0, false, dt);
        let step = (s.steering_output() - previous).abs();
        assert!(step <= largest, "{dt} ms: {step} > {largest}");
        previous = s.steering_output();
    }
    let tolerance = if new.tuning.steering_spring_strength == 0.0 {
        1e-10
    } else {
        1e-6
    };
    assert!((previous - expected).abs() < tolerance);
}

#[test]
fn a_profile_change_fades_a_held_wheel_to_the_new_response() {
    let configs = PROFILES.map(|p| Config::from_toml_str(p).unwrap());
    for old in &configs {
        for share in [-0.6, 0.6] {
            let s = held(old, share);
            for new in &configs {
                for dt in STEPS_MS {
                    check_fade(s.clone(), old, new, dt);
                }
            }
        }
    }
}

#[test]
fn every_response_setting_fades_in_both_directions() {
    for mode in SteeringMode::ALL {
        for damping_ms in [0, 16] {
            let mut a = expo(mode);
            a.tuning.steering_layers.damping_ms = damping_ms;
            for edit in EDITS {
                let b = edited(&a, edit);
                for dt in STEPS_MS {
                    for share in [-0.45, 0.58] {
                        check_fade(held(&a, share), &a, &b, dt);
                        check_fade(held(&b, share), &b, &a, dt);
                    }
                }
            }
        }
    }
}

#[test]
fn the_fade_ends_exactly_on_the_new_response() {
    let a = expo(SteeringMode::Linear);
    let b = edited(&a, |t| t.steering_expo = 3.0);
    for dt in STEPS_MS {
        let mut s = held(&a, 0.58);
        change(&mut s, &a, &b);
        run(&mut s, &b, FADE_MS - dt - FADE_MS % dt, dt);
        assert_ne!(s.steering_output(), settled(&b, s.steering, dt));
        run(&mut s, &b, 2.0 * dt, dt);
        assert_eq!(s.steering_output(), settled(&b, s.steering, dt));
    }
}

#[test]
fn the_hand_keeps_its_full_strength_during_the_fade() {
    let a = expo(SteeringMode::Linear);
    let edits: [Edit; 3] = [
        |t| t.steering_expo = 3.0,
        |t| t.steering_layers.expo = false,
        |t| {
            t.steering_mode = SteeringMode::SelfCenter.to_i32();
            t.steering_expo = 2.0;
        },
    ];
    for edit in edits {
        let b = edited(&a, edit);
        for dt in STEPS_MS {
            let mut still = held(&a, 0.58);
            change(&mut still, &a, &b);
            tick(&mut still, &b, 0, false, dt);
            let mut moved = still.clone();
            tick(&mut still, &b, 0, false, dt);
            tick(&mut moved, &b, -200, false, dt);
            close(
                moved.steering_output() - still.steering_output(),
                settled(&b, moved.steering, dt) - settled(&b, still.steering, dt),
            );
        }
    }
}

#[test]
fn a_faster_filter_does_not_release_its_lag_at_once() {
    let mut a = expo(SteeringMode::Filtered);
    a.tuning.steering_smoothing_ms = 100.0;
    for edit in [(|t| t.steering_smoothing_ms = 0.0) as Edit, |t| {
        t.steering_mode = SteeringMode::Linear.to_i32()
    }] {
        let b = edited(&a, edit);
        for dt in STEPS_MS {
            let mut s = MouseDriveState::new();
            for _ in 0..(100.0 / dt) as usize {
                tick(&mut s, &a, (20.0 * dt) as i64, false, dt);
            }
            let before = s.steering_output();
            let lag = settled(&b, s.steering, dt) - before;
            assert!(lag > 0.1);
            change(&mut s, &a, &b);
            tick(&mut s, &b, 0, false, dt);
            close(s.steering_output(), before + lag * dt / FADE_MS);
        }
    }
}

#[test]
fn dragging_a_slider_does_not_leave_the_wheel_behind() {
    for (dt, ticks_per_change) in [(0.5, 1), (0.5, 32), (1.0, 16), (4.0, 1), (4.0, 4), (8.0, 2)] {
        let mut c = expo(SteeringMode::Linear);
        let mut s = held(&c, 0.58);
        let changes = (1000.0 / dt) as usize / ticks_per_change;
        let mut slowest = 0.0_f64;
        for _ in 0..changes {
            let mut next = c.clone();
            next.tuning.steering_expo += 1.5 / changes as f64;
            let moved = settled(&next, s.steering, dt) - settled(&c, s.steering, dt);
            change(&mut s, &c, &next);
            c = next;
            for _ in 0..ticks_per_change {
                tick(&mut s, &c, 0, false, dt);
            }
            let lag = (s.steering_output() - settled(&c, s.steering, dt)).abs();
            let per_ms = moved.abs() / (ticks_per_change as f64 * dt);
            slowest = slowest.max(lag / per_ms);
        }
        assert!(slowest < FADE_MS, "{dt} ms: {slowest} ms behind");
        run(&mut s, &c, FADE_MS + dt, dt);
        assert_eq!(s.steering_output(), settled(&c, s.steering, dt));
    }
}

#[test]
fn small_changes_do_not_restart_a_large_fade() {
    let a = expo(SteeringMode::Linear);
    for dt in STEPS_MS {
        let mut c = edited(&a, |t| t.steering_expo = 3.0);
        let mut s = held(&a, 0.58);
        change(&mut s, &a, &c);
        for _ in 0..(1.1 * FADE_MS / dt) as usize {
            tick(&mut s, &c, 0, false, dt);
            let mut next = c.clone();
            next.tuning.steering_expo += 1e-5;
            change(&mut s, &c, &next);
            c = next;
        }
        let left = (s.steering_output() - settled(&c, s.steering, dt)).abs();
        assert!(left < 1e-3, "{dt} ms: {left}");
    }
}

#[test]
fn switching_back_during_the_fade_returns_without_a_jump() {
    for mode in SteeringMode::ALL {
        let a = expo(mode);
        let b = edited(&a, |t| t.steering_expo = 3.0);
        for dt in STEPS_MS {
            let mut s = held(&a, 0.58);
            let before = s.steering_output();
            let largest = (before - settled(&b, s.steering, dt)).abs() * dt / FADE_MS + 1e-9;
            let mut previous = before;
            for (from, to, ms) in [
                (&a, &b, 48.0),
                (&b, &a, 24.0),
                (&a, &b, 40.0),
                (&b, &a, 1000.0),
            ] {
                change(&mut s, from, to);
                for _ in 0..(ms / dt) as usize {
                    tick(&mut s, to, 0, false, dt);
                    let step = (s.steering_output() - previous).abs();
                    assert!(step <= 2.0 * largest, "{mode:?} {dt} ms: {step}");
                    previous = s.steering_output();
                }
            }
            close(previous, before);
        }
    }
}

#[test]
fn a_change_the_wheel_cannot_feel_leaves_the_output_untouched() {
    let edits: [Edit; 4] = [
        |t| t.mouse_sens = 5.0,
        |t| t.brake_hold_ms += 100,
        |t| t.throttle_ramp_ms += 40,
        |t| t.steering_recenter_ms = 200,
    ];
    let hand = |i: i64| (i * 7) % 90 - 20;
    for profile in [ADAPTIVE_EXPO, CUSTOM_EMA, damping::LINEAR, sensitivity::ACC] {
        let old = Config::from_toml_str(profile).unwrap();
        for edit in edits {
            let new = edited(&old, edit);
            let mut changed = MouseDriveState::new();
            (0..60).for_each(|i| tick(&mut changed, &old, hand(i), false, 4.0));
            let mut untouched = changed.clone();
            change(&mut changed, &old, &new);
            for i in 0..60 {
                tick(&mut changed, &new, hand(i), false, 4.0);
                tick(&mut untouched, &new, hand(i), false, 4.0);
                assert_eq!(changed.steering_filtered, untouched.steering_filtered);
            }
        }
    }
}

#[test]
fn a_centered_wheel_starts_with_the_new_settings_at_once() {
    let configs = PROFILES.map(|p| Config::from_toml_str(p).unwrap());
    for old in &configs {
        for new in &configs {
            let mut s = MouseDriveState::new();
            let mut fresh = MouseDriveState::new();
            (0..5).for_each(|_| tick(&mut s, old, 0, false, 4.0));
            (0..5).for_each(|_| tick(&mut fresh, new, 0, false, 4.0));
            change(&mut s, old, new);
            for _ in 0..40 {
                tick(&mut s, new, 30, false, 4.0);
                tick(&mut fresh, new, 30, false, 4.0);
                assert_eq!(s.steering_filtered, fresh.steering_filtered);
            }
        }
    }
}

#[test]
fn recenter_and_pause_take_over_from_a_running_fade() {
    let a = expo(SteeringMode::Linear);
    let b = edited(&a, |t| {
        t.steering_saturation = 0.5;
        t.steering_expo = 3.0;
    });
    for dt in STEPS_MS {
        let mut s = held(&a, 0.9);
        change(&mut s, &a, &b);
        run(&mut s, &b, 24.0, dt);
        let from = s.steering_output();
        assert!(from > 0.5);

        let mut paused = s.clone();
        paused.reset();
        tick(&mut paused, &b, 0, false, dt);
        assert_eq!(paused.steering_output(), 0.0);

        s.recenter(200);
        for i in 1..=(200.0 / dt) as usize {
            tick(&mut s, &b, 0, false, dt);
            close(s.steering_output(), from * (1.0 - i as f64 * dt / 200.0));
        }
    }
}

#[test]
fn a_change_during_recentering_keeps_the_way_to_the_center() {
    let a = expo(SteeringMode::Linear);
    let b = edited(&a, |t| t.steering_expo = 3.0);
    for dt in STEPS_MS {
        let mut s = held(&a, 0.58);
        let from = s.steering_output();
        s.recenter(200);
        run(&mut s, &a, 80.0, dt);
        change(&mut s, &a, &b);
        for i in 1..=(120.0 / dt) as usize {
            tick(&mut s, &b, 0, false, dt);
            close(
                s.steering_output(),
                from * (1.0 - (80.0 + i as f64 * dt) / 200.0),
            );
        }

        // The hand has already moved, so both curves give different positions.
        s = held(&a, 0.58);
        s.recenter(200);
        tick(&mut s, &a, -1500, false, dt);
        run(&mut s, &a, 80.0, dt);
        let largest = from * dt / 100.0 + 1e-9;
        let mut previous = s.steering_output();
        change(&mut s, &a, &b);
        for _ in 0..(200.0 / dt) as usize {
            tick(&mut s, &b, 0, false, dt);
            assert!((s.steering_output() - previous).abs() <= largest);
            previous = s.steering_output();
        }
        assert_eq!(previous, settled(&b, s.steering, dt));
    }
}

#[test]
fn the_speed_limit_still_holds_during_the_fade() {
    let mut a = expo(SteeringMode::Linear);
    a.steering_max_rate_pct_s = 100.0;
    let b = edited(&a, |t| {
        t.steering_saturation = 0.5;
        t.steering_expo = 3.0;
    });
    for dt in STEPS_MS {
        let mut s = held(&a, 0.9);
        change(&mut s, &a, &b);
        let mut previous = s.steering_output();
        for _ in 0..(1000.0 / dt) as usize {
            tick(&mut s, &b, 0, false, dt);
            let step = (s.steering_output() - previous).abs();
            assert!(step <= 0.001 * dt + 1e-12, "{dt} ms: {step}");
            previous = s.steering_output();
        }
        close(previous, settled(&b, s.steering, dt));
    }
}
