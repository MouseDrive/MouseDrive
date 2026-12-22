use super::*;
use crate::keys::{VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};

pub(super) const CENTER: &str = include_str!("../../../examples/profiles/Smooth-Center.toml");

fn manual() -> Config {
    Config {
        clutch_key: 65,
        clutch_bite_key: 66,
        handbrake_key: 67,
        ..Default::default()
    }
}

fn pedals(state: &mut MouseDriveState, c: &Config, full: bool, bite: bool, hand: bool, dt_ms: f64) {
    state.tick(
        c,
        TickInput {
            clutch_pressed: full,
            clutch_bite_pressed: bite,
            handbrake_pressed: hand,
            dt_ms,
            ..Default::default()
        },
    );
}

#[test]
fn legacy_profiles_keep_bindings_and_optional_axes_stay_off() {
    let cfg = Config::from_toml_str(damping::COMBINED).unwrap();
    assert_eq!(
        (cfg.throttle_key, cfg.brake_key, cfg.recenter_key),
        (VK_LBUTTON, VK_RBUTTON, VK_MBUTTON)
    );
    assert!(!cfg.cursor_lock_enabled);
    assert_eq!(cfg.tuning.steering_recenter_ms, 0);
    let mut state = MouseDriveState::new();
    pedals(&mut state, &manual(), true, false, true, 40.);
    pedals(&mut state, &cfg, false, false, false, 4.);
    let frame = state.output_frame(&cfg, 0);
    assert_eq!((frame.clutch, frame.handbrake), (None, None));
    assert!(state.pedals_idle(&state.last_input));
}

#[test]
fn profile_timing_does_not_overwrite_global_keys_or_steering_layers() {
    let mut cfg = manual();
    cfg.tuning = Tuning::from_toml_str(damping::COMBINED, 4.).unwrap();
    cfg.tuning.steering_recenter_ms = 120;
    cfg.tuning.clutch_bite_point = 0.35;
    cfg.tuning.handbrake_max_output = 0.7;
    cfg.cursor_lock_enabled = true;
    let profile = cfg.tuning.to_toml().unwrap();
    assert!(!profile.contains("clutch_key") && !profile.contains("cursor_lock_enabled"));
    assert_eq!(Tuning::from_toml_str(&profile, 4.).unwrap(), cfg.tuning);
    assert_eq!(
        Config::from_toml_str(&toml::to_string_pretty(&cfg).unwrap()).unwrap(),
        cfg
    );
    let mut invalid = cfg.clone();
    invalid.tuning.clutch_bite_point = f64::NAN;
    invalid.tuning.handbrake_max_output = 2.;
    invalid.tuning.handbrake_release_ms = -1;
    invalid.tuning.steering_recenter_ms = 900;
    assert_eq!(invalid.validate().len(), 4);
    close(invalid.tuning.clutch_bite_point, 0.45);
    close(invalid.tuning.handbrake_max_output, 1.);
    assert_eq!(invalid.tuning.handbrake_release_ms, 1);
    assert_eq!(invalid.tuning.steering_recenter_ms, 500);
}

#[test]
fn auxiliary_axes_follow_elapsed_time_and_prevent_early_profile_switch() {
    let c = manual();
    for ms in [1, 2, 4, 5, 10, 20] {
        let mut state = MouseDriveState::new();
        for i in 1..=200 / ms {
            let time = i * ms;
            let pressed = time <= 80;
            pedals(&mut state, &c, pressed, pressed, pressed, ms as f64);
            let frame = state.output_frame(&c, 0);
            let (clutch, hand) = if pressed {
                (time as f64 / 80., (time as f64 / 40.).min(1.))
            } else {
                (
                    (200 - time) as f64 / 120.,
                    ((140 - time) as f64 / 60.).max(0.),
                )
            };
            close(frame.clutch.unwrap(), clutch);
            close(frame.handbrake.unwrap(), hand);
            assert_eq!(state.pedals_idle(&state.last_input), time == 200);
        }
    }
}

#[test]
fn bite_can_be_held_after_full_clutch_and_axes_reset_independently() {
    let mut c = manual();
    c.tuning.handbrake_max_output = 0.65;
    let mut state = MouseDriveState::new();
    for _ in 0..20 {
        pedals(&mut state, &c, true, true, true, 4.);
    }
    close(state.clutch, 1.);
    close(state.handbrake, 0.65);
    for _ in 0..30 {
        pedals(&mut state, &c, false, true, false, 4.);
    }
    close(state.clutch, 0.45);
    close(state.handbrake, 0.);
    assert!(!state.pedals_idle(&state.last_input));
    state.recenter(0);
    close(state.clutch, 0.45);
    state.reset();
    close(state.clutch, 0.);
    assert!(state.pedals_idle(&state.last_input));
    c.clutch_key = 0;
    assert!(c.clutch_enabled());
}

#[test]
fn smooth_recenter_starts_from_actual_output_and_respects_rate() {
    for sign in [-1, 1] {
        let mut c = Config::from_toml_str(CENTER).unwrap();
        let mut s = MouseDriveState::new();
        tick(&mut s, &c, sign * 5461, false, 4.);
        s.recenter(c.tuning.steering_recenter_ms);
        for i in 1..=25 {
            tick(&mut s, &c, 0, false, 4.);
            close(s.steering_output(), sign as f64 * (1. - i as f64 / 25.));
        }
        tick(&mut s, &c, sign * 5461, false, 4.);
        c.steering_max_rate_pct_s = 100.;
        s.recenter(100);
        for i in 1..=250 {
            tick(&mut s, &c, 0, false, 4.);
            close(s.steering_output(), sign as f64 * (1. - i as f64 / 250.));
        }
        tick(&mut s, &c, sign * 5461, false, 4.);
        s.recenter(0);
        tick(&mut s, &c, 0, false, 4.);
        close(s.steering_output(), 0.);
    }
}

#[test]
fn recenter_resets_old_motion_and_keeps_new_counts() {
    let mut c = Config::from_toml_str(sensitivity::BOTH).unwrap();
    c.tuning.steering_layers.damping_ms = 8;
    let mut state = MouseDriveState::new();
    for _ in 0..30 {
        tick(&mut state, &c, 60, false, 4.);
    }
    let prev = state.steering_output();
    state.recenter(100);
    close(state.steering_output(), prev);
    tick(&mut state, &c, -4, false, 4.);
    assert!(state.steering_gain() < 0.65);
    let new_target = state.steering;
    for _ in 0..60 {
        tick(&mut state, &c, 0, false, 4.);
    }
    assert!(new_target < 0.);
    close(state.steering_filtered, new_target);
}

#[test]
fn smooth_inverse_keeps_the_same_segment_across_knots() {
    let curve = crate::curve::Curve {
        mode: 1,
        points: vec![
            [0., 0.],
            [0.1, 0.0625],
            [0.25, 0.25],
            [0.5, 0.5625],
            [0.75, 0.8125],
            [1., 1.],
        ],
    };
    let mut previous = 0.;
    for i in 0..=10000 {
        let y = i as f64 / 10000.;
        let x = curve.inverse_eval(y);
        assert!(x >= previous && (curve.eval(x) - y).abs() < 1e-7);
        previous = x;
    }
}
