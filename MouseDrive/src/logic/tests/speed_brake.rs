use super::*;

pub(super) const PROFILE: &str = include_str!("../../../examples/profiles/ACC-Dynamic-Brake.toml");

fn step(s: &mut MouseDriveState, c: &Config, speed: Option<f64>, pressed: bool, dt_ms: f64) -> f64 {
    s.tick_with_speed(
        c,
        TickInput {
            dt_ms,
            brake_pressed: pressed,
            ..Default::default()
        },
        speed,
    );
    s.output_frame(c, 0).brake
}

#[test]
fn speed_limits_only_requested_braking_and_respects_global_scale() {
    let mut c = Config::from_toml_str(PROFILE).unwrap();
    c.tuning.brake_max_output = 0.8;
    c.tuning.steering_layers = Default::default();
    for (kmh, cap) in [
        (0., 0.65),
        (50., 0.7375),
        (100., 0.825),
        (150., 0.9125),
        (200., 1.),
        (320., 1.),
    ] {
        for dt in [1, 2, 4, 5, 10, 20] {
            let mut s = MouseDriveState::new();
            close(step(&mut s, &c, Some(kmh), false, dt as f64), 0.);
            for i in 1..=20 / dt {
                let expected = (f64::from(i * dt) / 10.).min(cap) * 0.8;
                close(step(&mut s, &c, Some(kmh), true, dt as f64), expected);
            }
            close(s.steering_gain(), 1.);
        }
    }
}

#[test]
fn the_default_assist_reaches_the_full_ceiling_at_130_kmh() {
    let mut t = Tuning::default();
    assert_eq!(speed_brake_limit(&t, Some(0.)), None);
    t.brake_speed_assist = true;
    for (kmh, cap) in [(0., 0.85), (65., 0.925), (130., 1.), (200., 1.)] {
        close(speed_brake_limit(&t, Some(kmh)).unwrap(), cap);
    }
}

#[test]
fn deceleration_and_missing_data_never_raise_the_cap_mid_press() {
    let c = Config::from_toml_str(PROFILE).unwrap();
    let mut s = MouseDriveState::new();
    for (speed, expected) in [
        (Some(240.), 1.),
        (Some(100.), 0.825),
        (None, 0.825),
        (Some(f64::NAN), 0.825),
        (Some(210.), 0.825),
        (Some(0.), 0.65),
    ] {
        close(step(&mut s, &c, speed, true, 10.), expected);
    }
    close(step(&mut s, &c, None, false, 4.), 0.65 - 4. / 65.);
    close(step(&mut s, &c, None, true, 10.), 1.);
}

#[test]
fn missing_or_invalid_data_and_disabled_assist_keep_normal_pedal_behavior() {
    let mut c = Config::from_toml_str(PROFILE).unwrap();
    let mut base = c.clone();
    base.tuning.brake_speed_assist = false;
    for speed in [
        None,
        Some(-1.),
        Some(501.),
        Some(f64::NAN),
        Some(f64::INFINITY),
    ] {
        let mut a = MouseDriveState::new();
        let mut b = MouseDriveState::new();
        for i in 0..1200 {
            close(
                step(&mut a, &c, speed, i < 1150, 4.),
                step(&mut b, &base, Some(0.), i < 1150, 4.),
            );
        }
    }
    c.tuning.brake_speed_min_ratio = f64::NAN;
    c.tuning.brake_speed_full_kmh = 0;
    assert_eq!(
        c.validate(),
        ["brake_speed_min_ratio", "brake_speed_full_kmh"]
    );
    close(c.tuning.brake_speed_min_ratio, 0.85);
    assert_eq!(c.tuning.brake_speed_full_kmh, 50);
}

#[test]
fn trail_and_speed_use_the_lower_limit_and_match_the_preview() {
    let mut c = Config::from_toml_str(trail::PROFILE).unwrap();
    c.tuning.steering_layers = Default::default();
    c.tuning.steering_mode = 0;
    c.tuning.mouse_sens = STEERING_RANGE / 10000.;
    c.tuning.brake_speed_assist = true;
    c.tuning.brake_speed_min_ratio = 0.5;
    c.tuning.brake_speed_full_kmh = 100;
    for (counts, expected) in [(2500, 0.75), (5000, 0.55), (10000, 0.2)] {
        let mut s = MouseDriveState::new();
        tick(&mut s, &c, counts, false, 4.);
        close(step(&mut s, &c, Some(50.), true, 10.), expected);
        let chart = crate::preview::brake_timeline_at_speed(
            &c.tuning,
            200.,
            counts as f64 / 10000.,
            Some(50.),
        );
        close(
            chart.points.iter().map(|p| p[1]).fold(0., f64::max),
            expected,
        );
    }
}
