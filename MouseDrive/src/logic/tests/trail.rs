use super::*;

pub(super) const PROFILE: &str =
    include_str!("../../../examples/profiles/Adaptive-Expo-Kontra-Trail.toml");

// Use an exact count-to-angle mapping to isolate the brake response.
fn linear_steering() -> Config {
    let mut c = Config::from_toml_str(PROFILE).unwrap();
    c.tuning.steering_mode = SteeringMode::Linear.to_i32();
    c.tuning.steering_layers = Default::default();
    c.tuning.mouse_sens = STEERING_RANGE / 10_000.0;
    assert!(c.validate().is_empty());
    c
}

#[test]
fn legacy_profiles_keep_their_floor_and_disabled_profiles_keep_full_pressure() {
    let legacy = Config::from_toml_str("brake_trail_enabled = true").unwrap();
    assert_eq!(legacy.tuning.brake_trail_mode, BrakeTrailMode::Floor);
    let mut off = linear_steering();
    off.tuning.brake_trail_enabled = false;
    for (c, floor) in [(&legacy, 0.55), (&off, 0.40)] {
        let mut s = pressed(c, 40);
        tick(&mut s, c, 10_000, true, 4.0);
        close(s.brake, 1.0);
        close(s.brake_floor, floor);
        for _ in 0..1100 {
            tick(&mut s, c, 0, true, 4.0);
        }
        close(s.brake, floor);
    }
}

#[test]
fn pressure_limits_match_the_profile_in_both_directions() {
    let c = linear_steering();
    for sign in [-1, 1] {
        let mut s = pressed(&c, 40);
        let mut previous = 0;
        for (counts, limit) in [
            (0, 1.0),
            (1000, 0.95),
            (2500, 0.8),
            (5000, 0.55),
            (7500, 0.35),
            (10000, 0.2),
        ] {
            tick(&mut s, &c, sign * (counts - previous), true, 4.0);
            let frame = s.output_frame(&c, 0);
            println!(
                "steer={:.1}% brake={:.1}% floor={:.1}%",
                frame.steering * 100.0,
                frame.brake * 100.0,
                s.brake_floor * 100.0
            );
            close(frame.brake, limit);
            close(s.brake_floor, limit.min(0.4));
            previous = counts;
        }
    }
}

#[test]
fn unwind_and_recenter_cannot_reapply_pressure_until_a_fresh_press() {
    let c = linear_steering();
    let mut s = pressed(&c, 40);
    tick(&mut s, &c, 5000, true, 4.0);
    tick(&mut s, &c, -5000, true, 4.0);
    close(s.brake, 0.55);
    tick(&mut s, &c, -10000, true, 4.0);
    s.reset_steering();
    for _ in 0..1100 {
        tick(&mut s, &c, 0, true, 4.0);
        close(s.brake, 0.2);
        close(s.brake_floor, 0.2);
    }
    tick(&mut s, &c, 0, false, 4.0);
    assert!(s.pedals_idle(&s.last_input));
    for _ in 0..3 {
        tick(&mut s, &c, 0, true, 4.0);
    }
    close(s.brake, 1.0);
}

#[test]
fn cap_is_applied_during_fill_and_release_continues_from_actual_pressure() {
    let mut c = linear_steering();
    c.tuning.brake_max_output = 0.8;
    c.tuning.brake_after_release_hold_ratio = 0.45;
    let mut s = MouseDriveState::new();
    tick(&mut s, &c, 10000, true, 4.0);
    close(s.brake_output(&c.tuning), 0.16);
    let mut tap = s.clone();
    tick(&mut tap, &c, -10000, false, 4.0);
    close(tap.brake, 0.2 - 4.0 / 65.0);
    for _ in 0..35 {
        tick(&mut s, &c, 0, true, 4.0);
    }
    tick(&mut s, &c, -10000, false, 4.0);
    assert_eq!(s.brake_phase(), BrakePhase::ShortHold);
    close(s.brake_output(&c.tuning), 0.16);
    tick(&mut s, &c, 0, true, 4.0);
    close(s.brake, 0.6);
}

#[test]
fn limit_cannot_increase_a_weaker_brake_during_decay() {
    let c = linear_steering();
    let mut s = pressed(&c, 1100);
    close(s.brake, 0.4);
    tick(&mut s, &c, 5000, true, 4.0);
    close(s.brake, 0.4);
    tick(&mut s, &c, 2500, true, 4.0);
    close(s.brake, 0.35);
    tick(&mut s, &c, -7500, true, 4.0);
    close(s.brake, 0.35);
}

#[test]
fn example_uses_the_final_steering_without_changing_gas_or_steering() {
    let base = Config::from_toml_str(ADAPTIVE_EXPO_KONTRA).unwrap();
    let trail = Config::from_toml_str(PROFILE).unwrap();
    let mut a = MouseDriveState::new();
    let mut b = MouseDriveState::new();
    let mut expected = 1.0_f64;
    for i in 1..=300 {
        let dx = match i {
            51..=150 => 40,
            151..=250 => -40,
            _ => 0,
        };
        let input = TickInput {
            counts_x: dx,
            throttle_pressed: true,
            brake_pressed: true,
            dt_ms: 4.0,
            ..Default::default()
        };
        a.tick(&base, input);
        b.tick(&trail, input);
        close(a.steering_output(), b.steering_output());
        close(a.throttle, b.throttle);
        let angle = b.steering_output().abs();
        expected = expected.min(1.0 - 0.8 * trail.tuning.brake_trail_curve.eval(angle));
        close(b.brake, a.brake.min(expected));
        if [50, 100, 150, 200, 250, 300].contains(&i) {
            println!(
                "{} ms | steer={:.2}% | base={:.2}% | trail={:.2}%",
                i * 4,
                b.steering_output() * 100.,
                a.brake * 100.,
                b.brake * 100.
            );
        }
    }
    assert!(b.brake < 0.7);
}

#[test]
fn preview_limits_pressure_at_the_selected_angle_and_respects_output_scale() {
    let mut c = Config::from_toml_str(PROFILE).unwrap();
    c.tuning.brake_max_output = 0.8;
    for (angle, peak) in [(0.0, 0.8), (1.0, 0.16)] {
        let timeline = crate::preview::brake_timeline(&c.tuning, 4500.0, angle);
        close(
            timeline.points.iter().map(|p| p[1]).fold(0.0, f64::max),
            peak,
        );
        close(timeline.points.last().unwrap()[1], 0.0);
    }
}

#[test]
fn malformed_curve_and_out_of_range_limits_are_corrected() {
    let mut c = linear_steering();
    c.tuning.brake_trail_curve.points.clear();
    c.tuning.brake_trail_limit_at_lock = f64::NAN;
    assert_eq!(
        c.validate(),
        ["brake_trail_limit_at_lock", "brake_trail_curve"]
    );
    close(c.tuning.brake_trail_limit_at_lock, 0.2);
    assert!(c.tuning.brake_trail_curve.is_identity());
    for (value, expected) in [(-0.5, 0.0), (1.1, 1.0)] {
        c.tuning.brake_trail_limit_at_lock = value;
        assert_eq!(c.validate(), ["brake_trail_limit_at_lock"]);
        close(c.tuning.brake_trail_limit_at_lock, expected);
    }
}

#[test]
fn pressure_stays_bounded_with_jitter_across_the_supported_loop_rates() {
    let mut c = Config::from_toml_str(PROFILE).unwrap();
    c.steering_max_rate_pct_s = 300.0;
    for dt in [1.0, 2.0, 4.0, 8.0, 10.0, 20.0] {
        let mut s = MouseDriveState::new();
        for i in 0..10_000 {
            let ms = dt * [0.9, 1.1, 1.0][i % 3];
            let dx = if i % 200 < 100 { 120 } else { -120 };
            let held = i % 400 < 350;
            let previous = s.brake;
            let filled = s.brake_apply_phase >= 1.0 && s.last_input.brake_pressed;
            tick(&mut s, &c, dx, held, ms);
            assert!(!s.repair_non_finite());
            assert!((0.0..=1.0).contains(&s.brake));
            if held {
                let (_, cap) = brake_bounds(&c.tuning, s.steering_abs());
                assert!(s.brake <= cap + 1e-12);
                if filled {
                    assert!(s.brake <= previous + 1e-12);
                }
            }
        }
    }
}
