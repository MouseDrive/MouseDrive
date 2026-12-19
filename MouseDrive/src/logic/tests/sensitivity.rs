use super::*;

pub(super) const DYNAMIC: &str = include_str!("../../../examples/profiles/Dynamic.toml");
pub(super) const ACC: &str = include_str!("../../../examples/profiles/ACC-Speed.toml");
pub(super) const BOTH: &str = include_str!("../../../examples/profiles/ACC-Dynamic.toml");

fn drive(state: &mut MouseDriveState, cfg: &Config, counts_x: i64, dt_ms: f64, kmh: Option<f64>) {
    state.tick_with_speed(
        cfg,
        TickInput {
            counts_x,
            dt_ms,
            ..Default::default()
        },
        kmh,
    );
}

#[test]
fn only_requested_layers_are_active() {
    for (profile, mouse, car) in [
        (DYNAMIC, true, false),
        (ACC, false, true),
        (BOTH, true, true),
    ] {
        let mut c = Config::default();
        c.tuning.steering_layers.dynamic_sensitivity = mouse;
        c.tuning.steering_layers.acc_speed = car;
        assert_eq!(c, Config::from_toml_str(profile).unwrap());
    }
    let mut s = MouseDriveState::new();
    let c = Config::default();
    drive(&mut s, &c, 100, 4., Some(300.));
    assert_eq!(s.steering, 300.);
    assert_eq!(s.steering_gain(), 1.);
}

#[test]
fn equal_distances_at_different_speeds_and_tick_rates() {
    let c = Config::from_toml_str(DYNAMIC).unwrap();
    let mut previous = 0.;
    for rate in [1, 3, 6, 12, 24] {
        let mut reference = None;
        for dt in [1, 2, 4, 5, 8, 10] {
            for sign in [-1, 1] {
                let mut s = MouseDriveState::new();
                for _ in 0..960 / (rate * dt) {
                    drive(&mut s, &c, sign * rate * dt, dt as f64, Some(300.));
                }
                let gain = s.steering / (sign as f64 * 2880.);
                assert!((0.60..=1.50).contains(&gain));
                close(gain, *reference.get_or_insert(gain));
            }
        }
        let gain = reference.unwrap();
        assert!(gain > previous);
        println!(
            "960 counts @ {rate} counts/ms: mean {gain:.5}x, raw {:.2}",
            2880. * gain
        );
        previous = gain;
    }
    assert!(previous > 1.);
}

#[test]
fn a_slow_polling_mouse_gets_the_same_gain_at_every_tick_length() {
    // A 125 Hz mouse at 12 counts/ms delivers 96 counts in one tick out of
    // several, so a short tick sees a burst far above the real hand speed.
    // 200 ms stays clear of full lock.
    const REPORT_MS: i64 = 8;
    const TRAVEL_MS: i64 = 200;
    let c = Config::from_toml_str(DYNAMIC).unwrap();
    let mean_gain = |dt: i64| {
        let mut s = MouseDriveState::new();
        for i in 0..TRAVEL_MS / dt {
            let counts = if i * dt % REPORT_MS == 0 { 96 } else { 0 };
            drive(&mut s, &c, counts, dt as f64, None);
        }
        s.steering / (TRAVEL_MS / REPORT_MS * 96) as f64 / c.tuning.mouse_sens
    };
    let reference = mean_gain(4);
    for dt in [1, 2, 8] {
        let gain = mean_gain(dt);
        println!("125 Hz mouse, {dt} ms ticks: {gain:.3}x, 4 ms {reference:.3}x");
        assert!((gain / reference - 1.).abs() < 0.05, "{dt} ms: {gain}");
    }
}

#[test]
fn dpi_compensation_recenter_and_invalid_dt() {
    let c = Config::from_toml_str(DYNAMIC).unwrap();
    let mut scaled = c.clone();
    scaled.mouse_dpi_scale = 0.5;
    let mut a = MouseDriveState::new();
    let mut b = MouseDriveState::new();
    for _ in 0..50 {
        tick(&mut a, &c, 48, false, 4.);
        tick(&mut b, &scaled, 96, false, 4.);
        close(a.steering, b.steering);
    }
    assert!(a.steering_gain() > 1.45);
    for dt in [0., -1., f64::NAN, f64::INFINITY] {
        tick(&mut a, &c, 0, false, dt);
        assert!(!a.repair_non_finite());
    }
    a.reset_steering();
    tick(&mut a, &c, 4, false, 4.);
    assert!(a.steering_gain() < 0.65);
}

#[test]
fn speed_curve_is_continuous_and_only_changes_new_motion() {
    let c = Config::from_toml_str(ACC).unwrap();
    for (kmh, gain) in [
        (0., 1.),
        (50., 0.95),
        (100., 0.85),
        (125., 0.775),
        (150., 0.7),
        (200., 0.6),
        (300., 0.5),
        (350., 0.5),
    ] {
        let mut s = MouseDriveState::new();
        tick(&mut s, &c, 100, false, 4.);
        for _ in 0..400 {
            drive(&mut s, &c, 0, 4., Some(kmh));
            close(s.steering, 300.);
            close(s.steering_filtered, 300.);
        }
        drive(&mut s, &c, -100, 4., Some(kmh));
        close(s.steering_gain(), gain);
        close(s.steering, 300. * (1. - gain));
        println!(
            "{kmh} km/h: {gain:.3}x, 100 counts -> {:.2}",
            300. - s.steering
        );
    }
}

#[test]
fn loss_or_bad_speed_fades_to_base_without_moving_the_wheel() {
    let c = Config::from_toml_str(ACC).unwrap();
    for missing in [
        None,
        Some(-1.),
        Some(501.),
        Some(f64::NAN),
        Some(f64::INFINITY),
    ] {
        let mut s = MouseDriveState::new();
        tick(&mut s, &c, 100, false, 4.);
        for _ in 0..32 {
            drive(&mut s, &c, 0, 50., Some(200.));
        }
        close(s.steering_gain(), 0.6);
        for i in 1..=32 {
            let previous = s.steering_gain();
            drive(&mut s, &c, 0, 50., missing);
            assert!((previous..=1.).contains(&s.steering_gain()));
            close(s.steering, 300.);
            if missing.is_none() && [2, 6, 10].contains(&i) {
                println!("loss +{} ms: {:.5}x", i * 50, s.steering_gain());
            }
        }
        close(s.steering_gain(), 1.);
    }
}

#[test]
fn dynamic_car_gain_balances_low_and_high_speeds_without_changing_mouse_only() {
    let c = Config::from_toml_str(BOTH).unwrap();
    let mouse = Config::from_toml_str(DYNAMIC).unwrap();
    for (kmh, target) in [
        (0., 0.80),
        (50., 0.79),
        (100., 0.78),
        (125., 0.77),
        (150., 0.76),
        (200., 0.74),
        (250., 0.73),
        (300., 0.72),
        (450., 0.72),
    ] {
        for dt in [1, 4, 10] {
            for rate in [-12, -3, 1, 6] {
                let mut a = MouseDriveState::new();
                let mut b = MouseDriveState::new();
                for _ in 0..1600 / dt {
                    drive(&mut a, &c, 0, dt as f64, Some(kmh));
                }
                for _ in 0..100 / dt {
                    drive(&mut a, &c, rate * dt, dt as f64, Some(kmh));
                    drive(&mut b, &mouse, rate * dt, dt as f64, None);
                    close(a.steering_gain(), b.steering_gain() * target);
                }
                close(a.steering, b.steering * target);
                let position = a.steering;
                for _ in 0..32 {
                    drive(&mut a, &c, 0, 50., None);
                    drive(&mut b, &mouse, 0, 50., None);
                }
                close(a.steering, position);
                close(a.steering_gain(), b.steering_gain());
            }
        }
    }
}

#[test]
fn gains_multiply_and_respect_saturation_and_rate_limit() {
    let mut c = Config::from_toml_str(BOTH).unwrap();
    c.steering_max_rate_pct_s = 100.;
    c.tuning.steering_saturation = 0.5;
    let mut s = MouseDriveState::new();
    let mut mouse = MouseDriveState::new();
    for _ in 0..400 {
        drive(&mut s, &c, 0, 4., Some(200.));
    }
    for _ in 0..100 {
        let prev = s.steering_filtered;
        drive(&mut s, &c, 96, 4., Some(200.));
        tick(&mut mouse, &c, 96, false, 4.);
        close(s.steering_gain(), mouse.steering_gain() * 0.74);
        assert!(s.steering_filtered - prev <= STEERING_RANGE * 0.004 + 1e-9);
    }
    close(s.steering, STEERING_RANGE * 0.5);
    drive(&mut s, &Config::default(), 0, 4., Some(200.));
    close(s.steering_gain(), 1.);
}
