use super::*;

mod controls;
mod countersteer;
mod damping;
mod pedals;
mod sensitivity;
mod speed_brake;
mod trail;
mod transition;

const ADAPTIVE_EXPO: &str = include_str!("../../examples/profiles/Adaptive-Expo.toml");
const ADAPTIVE_EXPO_KONTRA: &str =
    include_str!("../../examples/profiles/Adaptive-Expo-Kontra.toml");
const CUSTOM_EMA: &str = include_str!("../../examples/profiles/Custom-EMA.toml");

#[test]
fn profile_layers_are_optional_and_round_trip_in_profiles_and_config() {
    for mode in SteeringMode::ALL {
        let profile = format!("steering_mode = {}", mode.to_i32());
        let t = Tuning::from_toml_str(&profile, 4.0).unwrap();
        assert_eq!(t.steering_layers, Default::default());
        assert_eq!(t.steering_mode, mode.to_i32());
    }
    for profile in [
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
    ] {
        let mut t = Tuning::from_toml_str(profile, 4.0).unwrap();
        assert!(t.validate().is_empty());
        assert_ne!(t.steering_layers, Default::default());
        assert_eq!(
            Tuning::from_toml_str(&t.to_toml().unwrap(), 4.0).unwrap(),
            t
        );
        let c = Config::default().with_tuning(t);
        let saved = toml::to_string_pretty(&c).unwrap();
        assert_eq!(Config::from_toml_str(&saved).unwrap(), c);
    }
}

#[test]
fn spring_and_expo_feed_the_adaptive_filter_in_order() {
    let c = Config::from_toml_str(ADAPTIVE_EXPO).unwrap();
    let mut s = MouseDriveState::new();
    let mut reference = OneEuro::default();
    tick(&mut s, &c, 0, false, 4.0);
    reference.seed(0.0);
    for i in 1..=50 {
        tick(&mut s, &c, if i == 1 { 2730 } else { 0 }, false, 4.0);
        let pos = 8190.0 / STEERING_RANGE * (-0.15 * f64::from(i) * 0.004).exp();
        let shaped = 0.25 * pos + 0.75 * pos.powf(1.5);
        close(
            s.steering_output(),
            reference.filter(shaped, 0.004, 5.0, 5.0),
        );
    }
}

#[test]
fn custom_curve_is_symmetric_and_replaces_expo_before_smoothing() {
    let mut c = Config::from_toml_str(CUSTOM_EMA).unwrap();
    c.tuning.steering_layers.expo = true;
    c.tuning.mouse_sens = 1.5;
    for sign in [-1, 1] {
        let mut s = MouseDriveState::new();
        tick(&mut s, &c, sign * 5461, false, 4.0);
        close(
            s.steering_output(),
            sign as f64 * 0.35 * ema_alpha(4.0, 13.9),
        );
    }
    c.tuning.steering_layers.curve.points.clear();
    assert_eq!(c.validate(), ["steering_layers.curve"]);
    assert!(c.tuning.steering_layers.curve.is_identity());
}

#[test]
fn brake_preview_uses_the_requested_final_angle_only_once() {
    let t = Tuning {
        brake_trail_enabled: true,
        ..Tuning::default()
    };
    let expected = crate::preview::brake_timeline(&t, 4600.0, 0.5);
    for profile in [ADAPTIVE_EXPO, CUSTOM_EMA] {
        let mut layered = Tuning::from_toml_str(profile, 4.0).unwrap();
        layered.brake_trail_enabled = true;
        assert_eq!(
            crate::preview::brake_timeline(&layered, 4600.0, 0.5),
            expected
        );
    }
}

#[test]
fn changing_layers_blends_from_the_current_output_and_reset_clears_the_blend() {
    let mut c = Config::default();
    let mut s = MouseDriveState::new();
    tick(&mut s, &c, 2730, false, 4.0);
    let before = s.steering_output();
    let old = c.tuning.clone();
    c.tuning.steering_layers.expo = true;
    s.reseed_after_config_change(&old, &c.tuning);
    tick(&mut s, &c, 0, false, 4.0);
    close(
        s.steering_output(),
        before + (before.powf(1.5) - before) * 0.04,
    );
    s.reset_steering();
    tick(&mut s, &c, 0, false, 4.0);
    close(s.steering_output(), 0.0);
}

#[test]
fn adaptive_step_time_is_consistent_across_loop_rates() {
    for (dx, expected) in [
        (546, [34, 34, 36, 40, 40, 40]),
        (2730, [18, 18, 20, 24, 20, 20]),
    ] {
        for (dt, t90) in [1, 2, 4, 8, 10, 20].into_iter().zip(expected) {
            let mut c = Config::default();
            c.tuning.steering_mode = SteeringMode::Adaptive.to_i32();
            let mut s = MouseDriveState::new();
            tick(&mut s, &c, 0, false, f64::from(dt));
            let mut elapsed = 0;
            while s.steering_output() < 0.9 * dx as f64 * 3.0 / STEERING_RANGE {
                tick(
                    &mut s,
                    &c,
                    if elapsed == 0 { dx } else { 0 },
                    false,
                    f64::from(dt),
                );
                elapsed += dt;
                assert!(elapsed <= 100);
            }
            assert_eq!(elapsed, t90, "dt={dt}, dx={dx}");
        }
    }
}

#[test]
fn adaptive_filter_matches_legacy_at_four_ms_and_is_continuous_with_jitter() {
    let mut f = OneEuro::default();
    f.seed(0.0);
    let mut y = 0.0;
    let mut v = 0.0;
    let gain = |hz: f64| 1.0 / (1.0 + 1.0 / (std::f64::consts::TAU * hz * 0.004));
    for x in [0.1, 0.1, 0.6, 0.6, -0.8, 0.0, 0.0] {
        v += gain(1.0) * ((x - y) / 0.004 - v);
        y += gain(5.0 + 5.0 * v.abs()) * (x - y);
        let mut late = f;
        close(f.filter(x, 0.004, 5.0, 5.0), y);
        assert!((late.filter(x, 0.004000001, 5.0, 5.0) - y).abs() < 1e-6);
    }
}

fn tick(state: &mut MouseDriveState, cfg: &Config, dx: i64, brake: bool, ms: f64) {
    state.tick(
        cfg,
        TickInput {
            counts_x: dx,
            brake_pressed: brake,
            dt_ms: ms,
            ..TickInput::default()
        },
    );
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-10, "{actual} != {expected}");
}

fn pressed(cfg: &Config, ticks: usize) -> MouseDriveState {
    let mut s = MouseDriveState::new();
    for _ in 0..ticks {
        tick(&mut s, cfg, 0, true, 4.0);
    }
    s
}

#[test]
fn default_long_release_is_idle_immediately_but_tap_still_ramps_down() {
    let c = Config::default();
    let mut s = pressed(&c, 30);
    tick(&mut s, &c, 0, false, 4.0);
    close(s.brake, 0.0);
    assert!(s.pedals_idle(&s.last_input));
    let mut tap = pressed(&c, 29);
    tick(&mut tap, &c, 0, false, 4.0);
    close(tap.brake, 1.0 - 4.0 / 65.0);
    assert_eq!(tap.brake_phase(), BrakePhase::Release);
}

#[test]
fn zero_duration_skips_hold_cap_and_enabled_hold_can_be_interrupted() {
    let mut c = Config::default();
    c.tuning.brake_after_release_hold_ratio = 0.3;
    c.tuning.brake_after_release_hold_ms = 0;
    let mut s = pressed(&c, 30);
    tick(&mut s, &c, 0, false, 4.0);
    close(s.brake, 1.0 - 4.0 / 65.0);
    c.tuning.brake_after_release_hold_ms = 8;
    let mut s = pressed(&c, 30);
    tick(&mut s, &c, 0, false, 4.0);
    tick(&mut s, &c, 0, false, 4.0);
    close(s.brake, 0.3);
    let mut resumed = s.clone();
    tick(&mut resumed, &c, 0, true, 4.0);
    close(resumed.brake, 0.7);
    tick(&mut s, &c, 0, false, 4.0);
    close(s.brake, 0.3 - 4.0 / 65.0);
}

#[test]
fn decay_never_jumps_to_a_floor_above_the_pressure_reached() {
    let mut c = Config::default();
    c.tuning.brake_fast_apply_ms = 200;
    c.tuning.brake_hold_ms = 100;
    c.tuning.brake_min_ratio_base = 0.8;
    let mut s = pressed(&c, 25);
    close(s.brake, 0.5);
    tick(&mut s, &c, 0, true, 4.0);
    close(s.brake, 0.5);
    assert_eq!(c.validate(), ["brake_hold_ms"]);
    assert_eq!(c.tuning.brake_hold_ms, 200);
}

#[test]
fn output_rate_is_bounded_in_every_mode_even_with_deadzone_and_variable_ticks() {
    for mode in SteeringMode::ALL {
        let mut c = Config {
            steering_max_rate_pct_s: 100.0,
            ..Config::default()
        };
        c.tuning.steering_mode = mode.to_i32();
        c.tuning.steering_deadzone = 0.1;
        let mut s = MouseDriveState::new();
        for i in 0..600 {
            let ms = [4.0, 1.0, 8.0, 12.0][i % 4];
            let old = s.steering_output();
            let dx = match i {
                0 => 5461,
                200 => -10922,
                _ => 0,
            };
            tick(&mut s, &c, dx, false, ms);
            assert!(
                (s.steering_output() - old).abs() <= ms / 1000.0 + 1e-12,
                "{mode:?} tick {i}"
            );
        }
        assert!(s.clipped_ticks > 0);
        if mode != SteeringMode::SelfCenter {
            close(s.steering_output(), -1.0);
        }
    }
}

#[test]
fn expo_cannot_exceed_output_rate_near_lock() {
    let mut c = Config {
        steering_max_rate_pct_s: 100.0,
        ..Config::default()
    };
    c.tuning.steering_mode = SteeringMode::Expo.to_i32();
    let mut s = MouseDriveState::new();
    for i in 0..250 {
        let old = s.steering_output();
        tick(&mut s, &c, if i == 0 { 5461 } else { 0 }, false, 4.0);
        assert!(s.steering_output() - old <= 0.004 + 1e-12);
    }
    close(s.steering_output(), 1.0);
}

#[test]
fn disabling_limit_drains_existing_travel_then_releases_new_motion() {
    let mut c = Config {
        steering_max_rate_pct_s: 100.0,
        ..Config::default()
    };
    let mut s = MouseDriveState::new();
    tick(&mut s, &c, 5461, false, 4.0);
    c.steering_max_rate_pct_s = 0.0;
    tick(&mut s, &c, 0, false, 4.0);
    close(s.steering_output(), 0.008);
    for _ in 0..249 {
        tick(&mut s, &c, 0, false, 4.0);
    }
    close(s.steering_output(), 1.0);
    tick(&mut s, &c, -5461, false, 4.0);
    close(s.steering_output(), 0.0);
}

#[test]
fn recenter_clears_pending_travel_and_pedals_follow_the_final_output() {
    let mut c = Config {
        steering_max_rate_pct_s: 100.0,
        ..Config::default()
    };
    c.tuning.brake_trail_enabled = true;
    let mut s = MouseDriveState::new();
    s.tick(
        &c,
        TickInput {
            counts_x: 5461,
            throttle_pressed: true,
            dt_ms: 4.0,
            ..TickInput::default()
        },
    );
    close(s.throttle_target, 1.0);
    close(s.brake_floor, brake_floor(&c.tuning, 0.004));
    s.reset_steering();
    c.steering_max_rate_pct_s = 0.0;
    tick(&mut s, &c, -5461, false, 4.0);
    close(s.steering_output(), -1.0);
}

fn steering_at_rest(c: &Config, dx: i64) -> MouseDriveState {
    let mut s = MouseDriveState::new();
    tick(&mut s, c, 0, false, 4.0);
    tick(&mut s, c, dx, false, 4.0);
    for _ in 0..249 {
        tick(&mut s, c, 0, false, 4.0);
    }
    s
}

// Start at approximately 25% steering, then give a single opposite input.
// Times include the first sample containing the reversal.
fn correction_times(c: &Config, sign: i64, dt: i32) -> (i32, i32) {
    let mut s = steering_at_rest(c, sign * 1365);
    let before = s.steering_output().abs();
    let mut crossing = None;
    for i in 1..=200 {
        tick(
            &mut s,
            c,
            if i == 1 { -sign * 2730 } else { 0 },
            false,
            dt.into(),
        );
        let position = s.steering_output() * sign as f64;
        if position <= 0.0 {
            crossing.get_or_insert(i * dt);
        }
        // A step can land exactly on the 90% threshold. Do not add a whole
        // tick to the timing because of floating-point rounding at that point.
        if position <= -0.8 * before + 1e-12 {
            return (crossing.unwrap(), i * dt);
        }
    }
    panic!("target was not reached");
}

#[test]
fn countersteer_response_times() {
    for mode in [SteeringMode::Filtered, SteeringMode::Adaptive] {
        let mut base = Config::default();
        base.tuning.steering_mode = mode.to_i32();
        let mut fast = base.clone();
        fast.tuning.steering_layers.countersteer = true;
        for dt in [1, 2, 4, 8, 10, 20] {
            let normal = correction_times(&base, 1, dt);
            let corrected = correction_times(&fast, 1, dt);
            println!("{mode:?} {dt} ms | center, 90% | {normal:?} -> {corrected:?}");
            assert_eq!(corrected, correction_times(&fast, -1, dt));
            // Coarse sampling can put both threshold crossings in the same tick.
            assert!(corrected.0 <= normal.0 && corrected.1 <= normal.1);
            if dt == 4 {
                assert_eq!(corrected, (4, 12));
                assert!(corrected.0 < normal.0 && corrected.1 < normal.1);
            }
        }
    }
}

#[test]
fn countersteer_profile_only_changes_the_optional_flag() {
    let mut a = Config::from_toml_str(ADAPTIVE_EXPO).unwrap();
    let b = Config::from_toml_str(ADAPTIVE_EXPO_KONTRA).unwrap();
    assert!(!a.tuning.steering_layers.countersteer);
    a.tuning.steering_layers.countersteer = true;
    assert_eq!(a, b);
}

#[test]
fn countersteer_profile_reverses_sooner_in_a_continuous_turn() {
    let base = Config::from_toml_str(ADAPTIVE_EXPO).unwrap();
    let fast = Config::from_toml_str(ADAPTIVE_EXPO_KONTRA).unwrap();
    let mut a = MouseDriveState::new();
    let mut b = MouseDriveState::new();
    for i in 0..=50 {
        let dx = if i == 0 { 0 } else { 20 };
        tick(&mut a, &base, dx, false, 4.0);
        tick(&mut b, &fast, dx, false, 4.0);
        close(a.steering_output(), b.steering_output());
    }
    let mut crossing = [None; 2];
    for i in 1..=25 {
        tick(&mut a, &base, -80, false, 4.0);
        tick(&mut b, &fast, -80, false, 4.0);
        close(a.steering, b.steering);
        for (time, state) in crossing.iter_mut().zip([&a, &b]) {
            if state.steering_output() <= 0.0 {
                time.get_or_insert(i * 4);
            }
        }
    }
    let [normal, corrected] = crossing.map(Option::unwrap);
    println!("Adaptive-Expo center, 4 ms | {normal} -> {corrected} ms");
    assert!(corrected < normal);
}

#[test]
fn countersteer_does_not_accelerate_a_still_outward_target_or_slow_a_fast_filter() {
    let mut c = Config::default();
    c.tuning.steering_mode = SteeringMode::Filtered.to_i32();
    c.tuning.steering_layers.countersteer = true;
    let mut s = MouseDriveState::new();
    tick(&mut s, &c, 1365, false, 4.0);
    tick(&mut s, &c, -100, false, 4.0);
    assert!(!s.countersteer.active());
    for tau in [0.0, 2.0, 5.0] {
        c.tuning.steering_smoothing_ms = tau;
        let mut fast = steering_at_rest(&c, 1365);
        let mut normal = fast.clone();
        tick(&mut fast, &c, -2730, false, 4.0);
        let mut base = c.clone();
        base.tuning.steering_layers.countersteer = false;
        tick(&mut normal, &base, -2730, false, 4.0);
        close(fast.steering_output(), normal.steering_output());
    }
}

#[test]
fn small_slow_and_outward_inputs_do_not_trigger_countersteer() {
    for mode in SteeringMode::ALL {
        let mut c = Config::default();
        c.tuning.steering_mode = mode.to_i32();
        c.tuning.steering_layers.self_center = true;
        let mut fast = c.clone();
        fast.tuning.steering_layers.countersteer = true;
        let mut a = MouseDriveState::new();
        let mut b = MouseDriveState::new();
        for (dx, ms) in [
            (0, 4.0),
            (50, 4.0),
            (-50, 4.0),
            (1365, 4.0),
            (0, 50.0),
            (0, 50.0),
            (-1, 1.0),
            (-40, 20.0),
            (100, 4.0),
            (0, 4.0),
        ] {
            tick(&mut a, &c, dx, false, ms);
            tick(&mut b, &fast, dx, false, ms);
            close(a.steering_output(), b.steering_output());
            assert!(!b.countersteer.active());
        }
    }
}

#[test]
fn countersteer_needs_the_same_hand_speed_at_every_tick_length() {
    let mut c = Config::default();
    c.tuning.steering_mode = SteeringMode::Filtered.to_i32();
    c.tuning.steering_layers.countersteer = true;
    // The threshold is about 5.5 counts/ms at the default sensitivity.
    for (counts_per_ms, triggers) in [(4, false), (8, true)] {
        for dt in [0.5, 1.0, 2.0, 4.0] {
            let mut s = steering_at_rest(&c, 1365);
            for _ in 0..(16.0 / dt) as usize {
                let dx = -(f64::from(counts_per_ms) * dt) as i64;
                tick(&mut s, &c, dx, false, dt);
            }
            assert_eq!(
                s.countersteer.active(),
                triggers,
                "{counts_per_ms} counts/ms, {dt} ms ticks"
            );
        }
    }
}

#[test]
fn countersteer_fades_out_and_cancels_on_opposite_input_or_reset() {
    let mut c = Config::default();
    c.tuning.steering_mode = SteeringMode::Filtered.to_i32();
    c.tuning.steering_layers.countersteer = true;
    let mut s = steering_at_rest(&c, 1365);
    let before = s.steering_output();
    tick(&mut s, &c, -1365, false, 4.0);
    assert!(s.countersteer.active());
    let mut changed = s.clone();
    tick(&mut changed, &c, 50, false, 4.0);
    assert!(!changed.countersteer.active());
    let mut reset = s.clone();
    reset.reset_steering();
    assert!(!reset.countersteer.active());
    tick(&mut s, &c, 0, false, 20.0);
    // 20 ms at full strength, then 4 ms of a 60 ms linear fade.
    let fast_ms: f64 = 20.0 + 4.0 * (1.0 - 2.0 / 60.0);
    close(
        s.steering_output(),
        before * (-fast_ms / 5.0 - (24.0 - fast_ms) / 13.9).exp(),
    );
    assert!(s.countersteer.active());
    tick(&mut s, &c, 0, false, 50.0);
    assert!(s.countersteer.active());
    tick(&mut s, &c, 0, false, 7.0);
    assert!(!s.countersteer.active());
}

#[test]
fn countersteer_respects_output_limit_and_does_not_change_the_goal() {
    for mode in SteeringMode::ALL {
        let mut c = Config {
            steering_max_rate_pct_s: 100.0,
            ..Config::default()
        };
        c.tuning.steering_mode = mode.to_i32();
        c.tuning.steering_layers.countersteer = true;
        let mut s = steering_at_rest(&c, 1365);
        let previous = s.steering_output();
        let mut normal = s.clone();
        tick(&mut s, &c, -2730, false, 4.0);
        c.tuning.steering_layers.countersteer = false;
        tick(&mut normal, &c, -2730, false, 4.0);
        close(s.steering, normal.steering);
        close(previous - s.steering_output(), 0.004);
        if !matches!(mode, SteeringMode::Filtered | SteeringMode::Adaptive) {
            assert!(!s.countersteer.active());
        }
    }
}

#[test]
fn countersteer_keeps_both_filters_bounded_during_repeated_reversals() {
    for profile in [ADAPTIVE_EXPO_KONTRA, CUSTOM_EMA] {
        let mut c = Config::from_toml_str(profile).unwrap();
        c.tuning.steering_layers.countersteer = true;
        c.steering_max_rate_pct_s = 300.0;
        let mut s = MouseDriveState::new();
        let mut active = 0;
        for i in 0..25_000 {
            let dt = [1.0, 3.99, 4.01, 8.0, 16.0, 20.0, 80.0][i % 7];
            let dx = match i % 40 {
                0 => 2730,
                10 => -5460,
                20 => 2730,
                _ => 0,
            };
            let old = s.steering_output();
            tick(&mut s, &c, dx, false, dt);
            assert!(!s.repair_non_finite());
            assert!(s.steering_output().abs() <= 1.0);
            assert!((s.steering_output() - old).abs() <= 0.003 * dt.min(MAX_TICK_DT_MS) + 1e-12);
            if s.countersteer.active() {
                active += 1;
            }
        }
        assert!(active > 0);
    }
}

#[test]
fn countersteer_toggle_clears_the_window_without_restarting_the_filter() {
    let mut c = Config::from_toml_str(ADAPTIVE_EXPO_KONTRA).unwrap();
    let mut s = steering_at_rest(&c, 2730);
    tick(&mut s, &c, -2730, false, 4.0);
    assert!(s.countersteer.active());
    let filter = s.adaptive;
    let old = c.tuning.clone();
    c.tuning.steering_layers.countersteer = false;
    s.reseed_after_config_change(&old, &c.tuning);
    assert!(!s.countersteer.active());
    assert!(s.mode_blend.is_none());
    assert_eq!(filter, s.adaptive);
}
