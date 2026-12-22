use std::f64::consts::TAU;

pub const MAX_SMOOTHING_MS: f64 = 200.0;

/// Critically damped steering. Position comes from the last actual output,
/// so the spring cannot move ahead of a rate-limited wheel.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct SteeringDamper {
    velocity: f64,
}

impl SteeringDamper {
    pub(super) fn moving(&self) -> bool {
        self.velocity.abs() > 1e-9
    }

    pub(super) fn is_finite(&self) -> bool {
        self.velocity.is_finite()
    }

    pub(super) fn reset(&mut self) {
        self.velocity = 0.0;
    }

    pub(super) fn step(&mut self, position: f64, target: f64, dt_ms: f64, t90_ms: i32) -> f64 {
        if t90_ms <= 0 {
            self.reset();
            return target;
        }
        if dt_ms <= 0.0 {
            return position;
        }
        // Zero distance also clamps any remaining velocity to zero.
        if target == position {
            self.reset();
            return target;
        }

        // (1 + u) exp(-u) = 0.1 at u = omega * t90.
        const T90_FACTOR: f64 = 3.889_720_169_867_429;
        let omega = T90_FACTOR / f64::from(t90_ms);
        let distance = target - position;
        // After a reversal or a closer target, keep only velocity that can
        // approach the new goal monotonically, without crossing it.
        let bound = omega * distance;
        let speed = self.velocity.clamp(bound.min(0.0), bound.max(0.0));
        let drift = (speed - bound) * dt_ms;
        let decay = (-omega * dt_ms).exp();
        self.velocity = (speed - omega * drift) * decay;
        target + (drift - distance) * decay
    }
}

pub fn ema_alpha(dt_ms: f64, tau_ms: f64) -> f64 {
    if tau_ms <= 0.0 {
        return 1.0;
    }
    if dt_ms <= 0.0 {
        return 0.0;
    }
    1.0 - (-dt_ms / tau_ms).exp()
}

pub fn tau_from_legacy_alpha(alpha: f64, interval_ms: f64) -> f64 {
    if !alpha.is_finite() || alpha >= 1.0 {
        return 0.0;
    }
    if alpha <= 0.0 {
        return MAX_SMOOTHING_MS;
    }
    (-interval_ms.max(1.0) / (1.0 - alpha).ln()).clamp(0.0, MAX_SMOOTHING_MS)
}

const DERIVATIVE_CUTOFF_HZ: f64 = 1.0;
// The original adaptive presets were tuned at 250 Hz. Measure the residual
// against that fixed interval so faster input polling cannot amplify it.
const REFERENCE_S: f64 = 0.004;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OneEuro {
    x_hat: f64,
    dx_hat: f64,
    initialized: bool,
}

impl OneEuro {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn seed(&mut self, x: f64) {
        *self = Self {
            x_hat: x,
            dx_hat: 0.0,
            initialized: true,
        };
    }

    pub(super) fn position(&self) -> Option<f64> {
        self.initialized.then_some(self.x_hat)
    }

    /// Moves the output without changing the measured speed.
    pub(super) fn move_to(&mut self, x: f64) {
        self.x_hat = x;
        self.initialized = true;
    }

    /// Time constant at the current speed.
    pub(super) fn lag_ms(&self, min_cutoff_hz: f64, beta: f64) -> f64 {
        1000.0 / (TAU * self.cutoff_hz(min_cutoff_hz, beta))
    }

    fn cutoff_hz(&self, min_cutoff_hz: f64, beta: f64) -> f64 {
        min_cutoff_hz.max(1e-3) + beta.max(0.0) * self.dx_hat.abs()
    }

    pub fn is_finite(&self) -> bool {
        self.x_hat.is_finite() && self.dx_hat.is_finite()
    }

    pub fn filter(&mut self, x: f64, dt_s: f64, min_cutoff_hz: f64, beta: f64) -> f64 {
        self.filter_with_countersteer(x, dt_s, min_cutoff_hz, beta, 0.0)
    }

    pub(super) fn filter_with_countersteer(
        &mut self,
        x: f64,
        dt_s: f64,
        min_cutoff_hz: f64,
        beta: f64,
        mut fast_s: f64,
    ) -> f64 {
        if !self.initialized {
            self.seed(x);
            return x;
        }
        if !dt_s.is_finite() || dt_s <= 0.0 || (x == self.x_hat && self.dx_hat == 0.0) {
            return self.x_hat;
        }
        // During a long tick, update the adaptive cutoff as the output catches
        // up. Only the filter advances; the mouse delta is accumulated once.
        let mut remaining = dt_s.min(super::MAX_TICK_DT_MS / 1000.0);
        while remaining > 0.0 {
            let mut step = remaining.min(REFERENCE_S);
            if fast_s > 0.0 {
                step = step.min(fast_s);
            }
            remaining -= step;
            let derivative_alpha = smoothing_factor(step, DERIVATIVE_CUTOFF_HZ);
            let speed = (x - self.x_hat) / REFERENCE_S;
            self.dx_hat += derivative_alpha * (speed - self.dx_hat);
            let cutoff = self.cutoff_hz(min_cutoff_hz, beta);
            let mut alpha = smoothing_factor(step, cutoff);
            if fast_s > 0.0 {
                alpha = alpha.max(ema_alpha(step * 1000.0, super::countersteer::FAST_TAU_MS));
                fast_s -= step;
            }
            self.x_hat += alpha * (x - self.x_hat);
        }
        self.x_hat
    }
}

fn smoothing_factor(dt_s: f64, cutoff_hz: f64) -> f64 {
    // Match the legacy pole at 4 ms and scale its decay to fractional steps.
    let r = TAU * cutoff_hz * REFERENCE_S;
    if dt_s == REFERENCE_S {
        return r / (1.0 + r);
    }
    -(-r.ln_1p() * (dt_s / REFERENCE_S)).exp_m1()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stationary_damper_discards_velocity_before_the_next_move() {
        let mut damper = SteeringDamper::default();
        let at = damper.step(0., 100., 4., 16);
        assert!(damper.moving());
        assert_eq!(damper.step(at, at, 4., 16), at);
        assert!(!damper.moving());
        assert_eq!(
            damper.step(at, 100., 4., 16),
            SteeringDamper::default().step(at, 100., 4., 16)
        );
    }

    #[test]
    fn adaptive_filter_keeps_decaying_velocity_at_matching_position() {
        let mut filter = OneEuro::default();
        filter.seed(0.);
        let pos = filter.filter(0.7, 0.004, 1., 0.5);
        let speed = filter.dx_hat;
        assert_eq!(filter.filter(pos, 0.004, 1., 0.5), pos);
        assert!(filter.dx_hat > 0. && filter.dx_hat < speed);
    }
}
