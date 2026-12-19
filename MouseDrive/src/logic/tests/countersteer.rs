use super::*;

const PACKET_MS: f64 = 8.0;

fn config(mode: SteeringMode, countersteer: bool) -> Config {
    let mut c = Config::default();
    c.tuning.steering_mode = mode.to_i32();
    c.tuning.steering_layers.countersteer = countersteer;
    c
}

/// Hold `sign * amplitude`, then swing smoothly to the other side in `stroke_ms`.
/// The mouse reports every 8 ms. Returns the output after each report.
fn swing(c: &Config, sign: f64, amplitude: f64, stroke_ms: f64, dt: f64) -> Vec<f64> {
    let counts_per_range = STEERING_RANGE / c.tuning.mouse_sens;
    let mut s = steering_at_rest(c, (sign * amplitude * counts_per_range).round() as i64);
    let mut sent = (sign * amplitude * counts_per_range).round() as i64;
    let mut out = vec![s.steering_output() * sign];
    let packets = ((stroke_ms + 200.0) / PACKET_MS) as usize;
    let ticks = (PACKET_MS / dt) as usize;
    for i in 1..=packets {
        let phase = (i as f64 * PACKET_MS / stroke_ms).min(1.0);
        let hand = sign * amplitude * (std::f64::consts::PI * phase).cos();
        let counts = (hand * counts_per_range).round() as i64;
        for k in 1..=ticks {
            let dx = if k == ticks { counts - sent } else { 0 };
            tick(&mut s, c, dx, false, dt);
        }
        sent = counts;
        out.push(s.steering_output() * sign);
    }
    out
}

/// Largest loss of output speed that is made up again later, as a share of the peak.
fn deepest_dip(positions: &[f64]) -> f64 {
    let speeds: Vec<f64> = positions.windows(2).map(|w| w[0] - w[1]).collect();
    let fastest = |part: &[f64]| part.iter().copied().fold(0.0, f64::max);
    (1..speeds.len() - 1)
        .map(|i| fastest(&speeds[..i]).min(fastest(&speeds[i + 1..])) - speeds[i])
        .fold(0.0, f64::max)
        / fastest(&speeds)
}

fn center_ms(positions: &[f64]) -> f64 {
    let i = positions.iter().position(|p| *p <= 0.0).unwrap();
    (i as f64 - positions[i] / (positions[i] - positions[i - 1])) * PACKET_MS
}

#[test]
fn a_swing_through_the_center_stays_smooth_and_early() {
    for mode in [SteeringMode::Filtered, SteeringMode::Adaptive] {
        let normal = config(mode, false);
        let fast = config(mode, true);
        for dt in [1.0, 4.0, 8.0] {
            let (mut dip, mut lead) = (0.0_f64, 0.0_f64);
            for amplitude in [0.15, 0.30, 0.45, 0.70] {
                for stroke_ms in [150.0, 250.0, 400.0, 600.0, 900.0] {
                    for sign in [1.0, -1.0] {
                        let base = swing(&normal, sign, amplitude, stroke_ms, dt);
                        let out = swing(&fast, sign, amplitude, stroke_ms, dt);
                        dip = dip.max(deepest_dip(&out));
                        let earlier = center_ms(&base) - center_ms(&out);
                        assert!(earlier > -1e-6, "{mode:?} {amplitude} {stroke_ms} ms");
                        lead = lead.max(earlier);
                    }
                }
            }
            println!(
                "{mode:?} {dt} ms | dip {:.1}% | {lead:.1} ms earlier",
                dip * 100.0
            );
            assert!(dip < 0.06, "{mode:?} {dt} ms: speed dips by {dip:.2}");
            assert!(lead > 3.0);
        }
    }
}
