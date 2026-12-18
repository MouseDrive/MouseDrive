use super::*;

fn all_presets() -> [Curve; 4] {
    [
        CurvePreset::Linear,
        CurvePreset::SCurve,
        CurvePreset::Aggressive,
        CurvePreset::Progressive,
    ]
    .map(Curve::preset)
}

fn linear(points: Vec<[f64; 2]>) -> Curve {
    Curve { mode: 0, points }
}

#[test]
fn identity_eval_and_inverse() {
    let c = Curve::default();
    for i in 0..=100 {
        let t = f64::from(i) / 100.0;
        assert!((c.eval(t) - t).abs() < 1e-12);
        assert!((c.inverse_eval(t) - t).abs() < 1e-12);
    }
}

#[test]
fn endpoints_are_exact_and_input_is_clamped_in_both_modes() {
    for mut c in all_presets() {
        for mode in 0..=1 {
            c.mode = mode;
            assert_eq!(c.eval(0.0), 0.0);
            assert_eq!(c.eval(1.0), 1.0);
            assert_eq!(c.eval(-5.0), 0.0);
            assert_eq!(c.eval(5.0), 1.0);
        }
    }
}

#[test]
fn linear_midpoint() {
    let c = linear(vec![[0.0, 0.0], [0.5, 0.2], [1.0, 1.0]]);
    assert!((c.eval(0.25) - 0.1).abs() < 1e-12);
    assert!((c.eval(0.75) - 0.6).abs() < 1e-12);
}

#[test]
fn smooth_is_monotone() {
    for mut c in all_presets() {
        c.mode = 1;
        let mut prev = c.eval(0.0);
        for i in 1..=1000 {
            let t = f64::from(i) / 1000.0;
            let v = c.eval(t);
            assert!(v >= prev - 1e-12, "t={t} v={v} prev={prev}");
            prev = v;
        }
    }
}

#[test]
fn inverse_roundtrip_both_modes() {
    for mut c in all_presets() {
        for mode in 0..=1 {
            c.mode = mode;
            for i in 0..=100 {
                let v = f64::from(i) / 100.0;
                let t = c.inverse_eval(v);
                let back = c.eval(t);
                assert!(
                    (back - v).abs() < 1e-6,
                    "mode={mode} v={v} t={t} eval={back}"
                );
            }
        }
    }
}

#[test]
fn inverse_roundtrip_steep_curve() {
    // The steepest segment that validation allows has a slope of about 50.
    let mut c = Curve {
        mode: 1,
        points: vec![[0.0, 0.0], [0.02, 0.99], [0.5, 0.995], [1.0, 1.0]],
    };
    assert_eq!(c.validate(), 0);
    for mode in 0..=1 {
        c.mode = mode;
        for i in 0..=200 {
            let v = f64::from(i) / 200.0;
            let back = c.eval(c.inverse_eval(v));
            assert!((back - v).abs() < 1e-6, "mode={mode} v={v} eval={back}");
        }
    }
}

#[test]
fn unvalidated_oversized_curve_does_not_panic() {
    let points = (0..=11).map(|i| [f64::from(i) / 11.0; 2]).collect();
    let c = Curve { mode: 1, points };
    assert!(c.points.len() > MAX_POINTS);
    for i in 0..=100 {
        let v = c.eval(f64::from(i) / 100.0);
        assert!(v.is_finite());
        assert!(c.inverse_eval(v).is_finite());
    }
}

#[test]
fn validate_nan_resets_to_identity() {
    let mut c = linear(vec![[0.0, 0.0], [f64::NAN, 0.5], [1.0, 1.0]]);
    assert!(c.validate() >= 1);
    assert!(c.is_identity());
}

#[test]
fn validate_too_few_points_resets() {
    let mut c = linear(vec![[0.5, 0.5]]);
    c.validate();
    assert!(c.is_identity());
}

#[test]
fn validate_caps_point_count() {
    let mut c = linear((0..=15).map(|i| [f64::from(i) / 15.0; 2]).collect());
    c.validate();
    assert!(c.points.len() <= MAX_POINTS);
}

#[test]
fn validate_sorts_and_pins_endpoints() {
    let mut c = linear(vec![[0.1, 0.2], [0.9, 0.8], [0.5, 0.5]]);
    assert!(c.validate() >= 1);
    assert_eq!(c.points[0], [0.0, 0.0]);
    assert_eq!(*c.points.last().unwrap(), [1.0, 1.0]);
    assert!(c.points.windows(2).all(|w| w[0][0] < w[1][0]));
}

#[test]
fn validate_repairs_decreasing_v() {
    let mut c = linear(vec![[0.0, 0.0], [0.3, 0.8], [0.6, 0.2], [1.0, 1.0]]);
    assert!(c.validate() >= 1);
    assert!(
        c.points.windows(2).all(|w| w[0][1] < w[1][1]),
        "{:?}",
        c.points
    );
}

#[test]
fn validate_leaves_presets_unchanged() {
    for mut c in all_presets() {
        assert_eq!(c.validate(), 0, "{:?}", c.points);
    }
}

#[test]
fn validate_clamps_mode() {
    let mut c = Curve {
        mode: 99,
        ..Curve::default()
    };
    assert_eq!(c.validate(), 1);
    assert_eq!(c.mode, 1);
}

#[test]
fn toml_roundtrip() {
    let c = Curve::preset(CurvePreset::SCurve);
    let text = toml::to_string(&c).unwrap();
    assert_eq!(toml::from_str::<Curve>(&text).unwrap(), c);
}
