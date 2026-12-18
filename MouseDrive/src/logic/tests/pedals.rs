use super::*;
use crate::curve::{Curve, CurvePreset};

const DT_MS: f64 = 4.0;

#[test]
fn identity_ramp_matches_the_legacy_linear_ramp() {
    let t = Tuning::default();
    let rise = DT_MS / f64::from(t.throttle_ramp_ms);
    let fall = DT_MS / f64::from(t.throttle_drop_ms);
    let mut s = MouseDriveState::new();
    let mut expected: f64 = 0.0;
    for _ in 0..40 {
        s.ramp_toward(&t, 1.0, DT_MS);
        expected = (expected + rise).min(1.0);
        close(s.throttle, expected);
    }
    close(s.throttle, 1.0);
    for _ in 0..40 {
        s.ramp_toward(&t, 0.0, DT_MS);
        expected = (expected - fall).max(0.0);
        close(s.throttle, expected);
    }
    close(s.throttle, 0.0);
}

#[test]
fn ramp_reversal_with_different_curves_is_continuous() {
    let t = Tuning {
        throttle_rise_curve: Curve::preset(CurvePreset::SCurve),
        throttle_fall_curve: Curve::preset(CurvePreset::Aggressive),
        ..Tuning::default()
    };
    let mut s = MouseDriveState::new();
    for _ in 0..10 {
        s.ramp_toward(&t, 1.0, DT_MS);
    }
    let before = s.throttle;
    assert!(before > 0.0 && before < 1.0);
    // A zero-length step only switches the curve; the pedal must not jump.
    s.ramp_toward(&t, 0.0, 0.0);
    assert!(
        (s.throttle - before).abs() < 1e-5,
        "{before} -> {}",
        s.throttle
    );
}

#[test]
fn ramp_never_exceeds_a_moving_ceiling() {
    let t = Tuning {
        throttle_rise_curve: Curve::preset(CurvePreset::SCurve),
        ..Tuning::default()
    };
    let mut s = MouseDriveState::new();
    for i in 0..200 {
        let ceiling = if i % 2 == 0 { 0.6 } else { 0.7 };
        s.ramp_toward(&t, ceiling, DT_MS);
        assert!(
            s.throttle <= ceiling + 1e-9,
            "tick {i}: {} > {ceiling}",
            s.throttle
        );
    }
}

#[test]
fn identity_brake_tap_matches_the_legacy_ramps() {
    let c = Config::default();
    let apply = DT_MS / f64::from(c.tuning.brake_fast_apply_ms);
    let release = DT_MS / f64::from(c.tuning.brake_fast_release_ms);
    let mut s = MouseDriveState::new();
    let mut expected: f64 = 0.0;
    for _ in 0..5 {
        tick(&mut s, &c, 0, true, DT_MS);
        expected = (expected + apply).min(1.0);
        close(s.brake, expected);
    }
    assert_eq!(s.brake_state, BrakeState::Press);
    // Held for 20 ms, which is below the 120 ms tap limit.
    for _ in 0..20 {
        tick(&mut s, &c, 0, false, DT_MS);
        expected = (expected - release).max(0.0);
        close(s.brake, expected);
    }
    assert_eq!(s.brake_state, BrakeState::Idle);
}

#[test]
fn identity_brake_decay_and_release_hold_match_the_legacy_formula() {
    let mut c = Config::default();
    // The release hold was on by default when this behavior was defined.
    c.tuning.brake_after_release_hold_ratio = 0.06;
    let mut s = pressed(&c, 438);
    // 437 intervals of 4 ms: 1748 ms, just inside the 1750 ms hold.
    assert_eq!(s.brake_state, BrakeState::Press);
    close(s.brake, 1.0);

    for k in 0..=100 {
        tick(&mut s, &c, 0, true, DT_MS);
        assert_eq!(s.brake_state, BrakeState::PostHold);
        let progress = f64::from(k) * DT_MS / 2500.0;
        close(s.brake, 1.0 - progress.powf(1.7) * (1.0 - 0.40));
    }

    tick(&mut s, &c, 0, false, DT_MS);
    assert_eq!(s.brake_state, BrakeState::ReleaseHold);
    close(s.brake, 0.06);
    for _ in 0..200 {
        tick(&mut s, &c, 0, false, DT_MS);
    }
    assert_eq!(s.brake_state, BrakeState::Idle);
    assert_eq!(s.brake, 0.0);
}

#[test]
fn steering_mode_conversion() {
    for (value, mode) in [
        (0, SteeringMode::Linear),
        (1, SteeringMode::Expo),
        (2, SteeringMode::Filtered),
        (3, SteeringMode::SelfCenter),
        (4, SteeringMode::Adaptive),
        (99, SteeringMode::Linear),
        (-1, SteeringMode::Linear),
    ] {
        assert_eq!(SteeringMode::from_i32(value), mode, "{value}");
    }
}

#[test]
fn initial_state_is_idle() {
    let s = MouseDriveState::new();
    assert_eq!(s.brake_state, BrakeState::Idle);
    assert_eq!(s.brake, 0.0);
    assert_eq!(s.throttle, 0.0);
    assert_eq!(s.steering, 0.0);
}
