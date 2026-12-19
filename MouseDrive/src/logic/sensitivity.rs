use super::filters::ema_alpha;
use crate::config::SteeringLayers;

// DPI-adjusted counts per millisecond, before the profile's base sensitivity.
const MOUSE: &[(f64, f64)] = &[(0., 0.60), (1., 0.80), (3., 1.), (6., 1.25), (12., 1.50)];
const CAR: &[(f64, f64)] = &[
    (0., 1.),
    (50., 0.95),
    (100., 0.85),
    (150., 0.70),
    (200., 0.60),
    (300., 0.50),
];

// With dynamic mouse gain the original car curve compounds two extremes.
// Keep the combined layer close to the mid-speed response.
const DYNAMIC_CAR: &[(f64, f64)] = &[
    (0., 0.80),
    (50., 0.79),
    (100., 0.78),
    (150., 0.76),
    (200., 0.74),
    (300., 0.72),
];

// Highest speed that counts towards the mouse gain, in counts per millisecond.
const MAX_SPEED: f64 = 24.;
// Shortest time a burst is spread over when MAX_SPEED is applied.
const BURST_MS: f64 = 4.;

fn interpolate(points: &[(f64, f64)], speed: f64) -> f64 {
    let mut left = points[0];
    for &right in &points[1..] {
        if speed <= right.0 {
            let t = (speed - left.0) / (right.0 - left.0);
            return left.1 + t * (right.1 - left.1);
        }
        left = right;
    }
    left.1
}

#[derive(Clone, Debug)]
pub(super) struct Sensitivity {
    mouse_speed: f64,
    mouse_gain: f64,
    car_gain: f64,
}

impl Default for Sensitivity {
    fn default() -> Self {
        Self {
            mouse_speed: 0.,
            mouse_gain: 1.,
            car_gain: 1.,
        }
    }
}

impl Sensitivity {
    pub fn gain(&self) -> f64 {
        self.mouse_gain * self.car_gain
    }

    pub fn is_finite(&self) -> bool {
        self.mouse_speed.is_finite() && self.gain().is_finite()
    }

    pub fn reset_mouse(&mut self) {
        self.mouse_speed = 0.;
        self.mouse_gain = 1.;
    }

    pub fn update(
        &mut self,
        layers: &SteeringLayers,
        delta: f64,
        dt_ms: f64,
        speed_kmh: Option<f64>,
    ) {
        if !layers.dynamic_sensitivity {
            self.reset_mouse();
        } else if dt_ms > 0. {
            // Limit the influence of a single burst on subsequent corrections.
            // The limit is a distance: a report from a slow-polling mouse lands
            // in one short tick, where the same travel reads as a higher speed.
            let limit = MAX_SPEED * (BURST_MS / dt_ms).max(1.);
            let speed = (delta.abs() / dt_ms).min(limit);
            // Average over the motion, so coarser ticks don't apply an end-of-tick
            // gain to the entire movement. The caller bounds dt to 50 ms.
            let steps = dt_ms.ceil() as usize;
            let alpha = if dt_ms == steps as f64 {
                // A whole number of milliseconds always gives 1 ms substeps.
                ema_alpha(1., 24.)
            } else {
                ema_alpha(dt_ms / steps as f64, 24.)
            };
            let mut total = 0.;
            for _ in 0..steps {
                self.mouse_speed += alpha * (speed - self.mouse_speed);
                total += interpolate(MOUSE, self.mouse_speed);
            }
            self.mouse_gain = total / steps as f64;
        }

        if layers.acc_speed {
            let curve = if layers.dynamic_sensitivity {
                DYNAMIC_CAR
            } else {
                CAR
            };
            let target = speed_kmh
                .filter(|v| (0.0..=500.0).contains(v))
                .map_or(1., |v| interpolate(curve, v));
            if self.car_gain != target {
                self.car_gain += ema_alpha(dt_ms, 100.) * (target - self.car_gain);
                if (self.car_gain - target).abs() < 1e-6 {
                    self.car_gain = target;
                }
            }
        } else {
            self.car_gain = 1.;
        }
    }
}
