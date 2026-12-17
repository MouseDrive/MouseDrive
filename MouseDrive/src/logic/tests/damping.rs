use super::*;

pub(super) const LINEAR: &str = include_str!("../../../examples/profiles/Linear-Damping.toml");
pub(super) const COMBINED: &str =
    include_str!("../../../examples/profiles/Adaptive-Expo-Kontra-Trail-Damping.toml");

#[test]
fn samples_change_only_damping_and_old_profiles_bypass_it() {
    for (mut base, profile, ms) in [
        (Config::default(), LINEAR, 16),
        (Config::from_toml_str(trail::PROFILE).unwrap(), COMBINED, 8),
    ] {
        assert_eq!(base.tuning.steering_layers.damping_ms, 0);
        base.tuning.steering_layers.damping_ms = ms;
        assert_eq!(base, Config::from_toml_str(profile).unwrap());
    }
    let mut c = Config::default();
    for (setting, expected) in [(-1, 0), (201, 200)] {
        c.tuning.steering_layers.damping_ms = setting;
        assert_eq!(c.validate(), ["steering_layers.damping_ms"]);
        assert_eq!(c.tuning.steering_layers.damping_ms, expected);
    }
}

#[test]
fn stationary_target_reaches_ninety_percent_at_the_configured_time() {
    let mut c = Config::from_toml_str(LINEAR).unwrap();
    for sign in [-1, 1] {
        for (ms, intervals) in [
            (1, vec![1.0]),
            (16, vec![4.0; 4]),
            (16, vec![1.25, 2.0, 8.25, 4.5]),
            (16, vec![16.0]),
            (40, vec![20.0; 2]),
            (200, vec![50.0; 4]),
        ] {
            c.tuning.steering_layers.damping_ms = ms;
            let mut s = MouseDriveState::new();
            for (i, dt) in intervals.into_iter().enumerate() {
                tick(&mut s, &c, if i == 0 { sign * 5461 } else { 0 }, false, dt);
            }
            close(s.steering_output(), sign as f64 * 0.9);
        }
    }
}

#[test]
fn reversing_and_shortening_a_turn_cannot_carry_the_wheel_past_the_new_target() {
    let c = Config::from_toml_str(LINEAR).unwrap();
    let mut s = MouseDriveState::new();
    tick(&mut s, &c, 5461, false, 4.0);
    let start = s.steering_output();
    for dx in [-4000, -5461, -10922] {
        let mut changed = s.clone();
        let target = (5461 + dx) as f64 / 5461.0;
        let mut previous = start;
        for i in 0..100 {
            tick(&mut changed, &c, if i == 0 { dx } else { 0 }, false, 4.0);
            let current = changed.steering_output();
            assert!(current >= previous.min(target) - 1e-12);
            assert!(current <= previous.max(target) + 1e-12);
            if i == 0 {
                assert!((current - target).abs() < (start - target).abs());
            }
            previous = current;
        }
        close(previous, target);
    }
}

#[test]
fn reset_and_zero_time_do_not_leak_motion_into_the_next_turn() {
    let c = Config::from_toml_str(LINEAR).unwrap();
    let mut s = MouseDriveState::new();
    tick(&mut s, &c, 2730, false, 4.0);
    let before = s.steering_output();
    for dt in [0.0, -2.0, f64::NAN] {
        tick(&mut s, &c, 0, false, dt);
        close(s.steering_output(), before);
    }
    s.reset_steering();
    tick(&mut s, &c, 0, false, 4.0);
    close(s.steering_output(), 0.0);
    tick(&mut s, &c, 2730, false, 4.0);
    close(s.steering_output(), before);
    s.reset();
    tick(&mut s, &c, -2730, false, 4.0);
    close(s.steering_output(), -before);
}

#[test]
fn disabling_damping_blends_in_motion_but_has_no_delay_at_rest() {
    let c = Config::from_toml_str(LINEAR).unwrap();
    let base = Config::default();
    let mut s = MouseDriveState::new();
    tick(&mut s, &c, 5461, false, 4.0);
    let before = s.steering_output();
    s.reseed_after_config_change(&c.tuning, &base.tuning);
    tick(&mut s, &base, 0, false, 4.0);
    close(s.steering_output(), before + (1.0 - before) * 0.04);
    for _ in 0..24 {
        tick(&mut s, &base, 0, false, 4.0);
    }
    close(s.steering_output(), 1.0);

    let mut still = steering_at_rest(&c, 5461);
    still.reseed_after_config_change(&c.tuning, &base.tuning);
    tick(&mut still, &base, -5461, false, 4.0);
    close(still.steering_output(), 0.0);
}

#[test]
fn speed_limit_and_pedals_use_the_actual_damped_angle() {
    let mut c = Config::from_toml_str(LINEAR).unwrap();
    c.tuning.brake_trail_enabled = true;
    c.tuning.brake_trail_mode = BrakeTrailMode::Limit;
    c.steering_max_rate_pct_s = 100.0;
    let mut s = MouseDriveState::new();
    for i in 0..50 {
        s.tick(
            &c,
            TickInput {
                counts_x: if i == 0 { 5461 } else { 0 },
                throttle_pressed: true,
                brake_pressed: true,
                dt_ms: 4.0,
                ..Default::default()
            },
        );
    }
    close(s.steering_output(), 0.2);
    close(s.throttle_target, throttle_cut_factor(&c.tuning, 0.2));
    close(s.brake, 0.84);
    tick(&mut s, &c, -10922, true, 4.0);
    close(s.steering_output(), 0.196);
    close(s.brake, 0.84);
}

#[test]
fn damping_with_jitter_respects_limits_in_all_five_modes() {
    for mode in SteeringMode::ALL {
        let mut c = Config::from_toml_str(LINEAR).unwrap();
        c.tuning.steering_mode = mode.to_i32();
        c.tuning.steering_saturation = 0.75;
        c.tuning.steering_layers.countersteer = true;
        c.steering_max_rate_pct_s = 300.0;
        let mut s = MouseDriveState::new();
        for i in 0..10_000 {
            let dt = [1.0, 3.98, 4.02, 8.0, 20.0, 100.0][i % 6];
            let previous = s.steering_output();
            tick(&mut s, &c, if i % 30 < 15 { 700 } else { -700 }, false, dt);
            assert!(!s.repair_non_finite());
            assert!(s.steering_output().abs() <= 0.75);
            assert!(
                (s.steering_output() - previous).abs() <= 0.003 * dt.min(MAX_TICK_DT_MS) + 1e-12
            );
        }
    }
}

fn ripple(c: &Config) -> f64 {
    let mut s = MouseDriveState::new();
    let (mut lo, mut hi) = (1.0_f64, -1.0_f64);
    for i in 0..500 {
        tick(&mut s, c, if i % 2 == 0 { 8 } else { -8 }, false, 4.0);
        if i >= 250 {
            lo = lo.min(s.steering_output());
            hi = hi.max(s.steering_output());
        }
    }
    hi - lo
}

#[test]
fn damping_step_ripple_and_reversal_measurements() {
    let base = Config::default();
    let c = Config::from_toml_str(LINEAR).unwrap();
    let mut s = MouseDriveState::new();
    for i in 1..=8 {
        tick(&mut s, &c, if i == 1 { 5461 } else { 0 }, false, 4.0);
        println!("{} ms | step {:.4}%", i * 4, s.steering_output() * 100.0);
    }
    let off = ripple(&base);
    let on = ripple(&c);
    println!(
        "125 Hz peak-to-peak: {:.6} -> {:.6} percentage points",
        off * 100.0,
        on * 100.0
    );
    assert!(on < off * 0.2);
    for mode in [
        SteeringMode::Linear,
        SteeringMode::Filtered,
        SteeringMode::Adaptive,
    ] {
        let mut cfg = Config::default();
        cfg.tuning.steering_mode = mode.to_i32();
        for ms in [0, 8, 12, 16, 24] {
            cfg.tuning.steering_layers.damping_ms = ms;
            let times = correction_times(&cfg, 1, 4);
            println!("{mode:?} {ms} ms | center, 90% | {times:?}");
            assert_eq!(times, correction_times(&cfg, -1, 4));
            if mode == SteeringMode::Linear {
                assert_eq!(times.1, ms.max(4));
            }
        }
    }
}

#[test]
fn continuous_reversal_with_adaptive_countersteer_and_trail() {
    let mut c = Config::from_toml_str(trail::PROFILE).unwrap();
    for (ms, expected) in [(0, 56), (8, 56), (12, 60), (16, 60), (24, 64)] {
        c.tuning.steering_layers.damping_ms = ms;
        let mut s = MouseDriveState::new();
        tick(&mut s, &c, 0, true, 4.0);
        for _ in 0..50 {
            tick(&mut s, &c, 20, true, 4.0);
        }
        let at_turn = s.steering_output();
        let mut crossing = None;
        for i in 1..=25 {
            tick(&mut s, &c, -80, true, 4.0);
            if s.steering_output() <= 0.0 {
                crossing.get_or_insert(i * 4);
            }
        }
        println!(
            "Combined damping {ms} ms | center {} ms | angle at turn {:.4}% | ripple {:.8} pp",
            crossing.unwrap(),
            at_turn * 100.0,
            ripple(&c) * 100.0
        );
        assert_eq!(crossing, Some(expected));
    }
}

#[test]
fn saturated_output_and_recenter_do_not_store_hidden_travel() {
    let mut c = Config::from_toml_str(LINEAR).unwrap();
    let mut s = steering_at_rest(&c, 5461);
    c.tuning.steering_saturation = 0.5;
    tick(&mut s, &c, 0, false, 4.0);
    close(s.steering_output(), 0.5);
    c.tuning.steering_saturation = 1.0;
    tick(&mut s, &c, 0, false, 4.0);
    close(s.steering_output(), 0.5);
    s.reset_steering();
    tick(&mut s, &c, 0, false, 4.0);
    close(s.steering_output(), 0.0);
}

#[test]
fn damping_does_not_change_a_brake_preview_for_a_fixed_angle() {
    let base = Config::from_toml_str(trail::PROFILE).unwrap();
    let combined = Config::from_toml_str(COMBINED).unwrap();
    let preview = |c: &Config| crate::preview::brake_timeline(&c.tuning, 4500.0, 0.55);
    assert_eq!(preview(&base), preview(&combined));
}
