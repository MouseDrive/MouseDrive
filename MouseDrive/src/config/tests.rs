use super::*;
use crate::curve::CurvePreset;

fn round_trip(config: &Config) -> Config {
    Config::from_toml_str(&toml::to_string_pretty(config).unwrap()).unwrap()
}

#[test]
fn default_config_roundtrip() {
    let config = Config::default();
    let loaded = round_trip(&config);
    assert_eq!(loaded.config_version, CURRENT_CONFIG_VERSION);
    assert_eq!(loaded, config);
}

#[test]
fn unknown_fields_are_ignored() {
    let config = Config::from_toml_str(
        r#"
            thread_interval_ms = 8
            unknown_field = "hello"
            another_unknown = 42
        "#,
    )
    .unwrap();
    assert_eq!(config.thread_interval_ms, 8);
    assert_eq!(config.tuning, Tuning::default());
}

#[test]
fn missing_fields_use_defaults() {
    let config = Config::from_toml_str("mouse_sens = 5.0").unwrap();
    assert_eq!(config.tuning.mouse_sens, 5.0);
    assert_eq!(config.thread_interval_ms, 4);
    assert_eq!(config.tuning.brake_hold_ms, 1750);
}

#[test]
fn validate_clamps_out_of_range() {
    let mut config = Config {
        thread_interval_ms: 100,
        ..Config::default()
    };
    config.tuning.mouse_sens = 50.0;
    config.tuning.steering_mode = 99;
    config.tuning.brake_hold_ms = -10;

    assert_eq!(
        config.validate(),
        [
            "thread_interval_ms",
            "mouse_sens",
            "steering_mode",
            "brake_hold_ms"
        ]
    );
    assert_eq!(config.thread_interval_ms, 20);
    assert_eq!(config.tuning.mouse_sens, 10.0);
    assert_eq!(config.tuning.steering_mode, 4);
    assert_eq!(config.tuning.brake_hold_ms, 100);
}

#[test]
fn validate_resets_non_finite_values_to_defaults() {
    let mut config = Config::default();
    config.tuning.mouse_sens = f64::NAN;
    config.tuning.steering_expo = f64::INFINITY;

    assert_eq!(config.validate(), ["mouse_sens", "steering_expo"]);
    assert_eq!(config, Config::default());
}

#[test]
fn update_notes_are_saved_and_invalid_ones_are_dropped() {
    let config = Config {
        last_failed_check: 1_700_000_000,
        available_version: "v0.8.0".to_string(),
        ..Config::default()
    };
    assert_eq!(round_trip(&config), config);

    let mut broken = Config {
        last_failed_check: -1,
        available_version: "8".repeat(33),
        ..Config::default()
    };
    assert_eq!(
        broken.validate(),
        ["last_failed_check", "available_version"]
    );
    assert_eq!(broken, Config::default());
}

#[test]
fn validate_leaves_a_valid_config_unchanged() {
    let mut config = Config::default();
    assert!(config.validate().is_empty());
    assert_eq!(config, Config::default());
}

#[test]
fn curves_survive_a_toml_roundtrip() {
    let mut config = Config::default();
    config.tuning.throttle_rise_curve = Curve::preset(CurvePreset::SCurve);
    config.tuning.brake_posthold_curve = Curve::preset(CurvePreset::Aggressive);
    assert_eq!(round_trip(&config), config);
}

#[test]
fn legacy_config_gets_identity_curves() {
    // Files written before curves existed have none of the curve keys.
    let config = Config::from_toml_str(
        r"
            mouse_sens = 5.0
            throttle_ramp_ms = 100
        ",
    )
    .unwrap();
    let t = &config.tuning;
    for curve in [
        &t.throttle_rise_curve,
        &t.throttle_fall_curve,
        &t.brake_apply_curve,
        &t.brake_posthold_curve,
    ] {
        assert!(curve.is_identity());
    }
}

#[test]
fn validate_repairs_a_broken_curve() {
    let mut config = Config::default();
    config.tuning.throttle_rise_curve.points = vec![[0.0, 0.0], [f64::NAN, 0.5], [1.0, 1.0]];
    assert_eq!(config.validate(), ["throttle_rise_curve"]);
    assert!(config.tuning.throttle_rise_curve.is_identity());
}
