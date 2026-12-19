//! Countersteer: the filter answers faster while the hand steers quickly back
//! toward the center and on to the other side.

use super::STEERING_RANGE;

/// Filter time constant at full strength.
pub(super) const FAST_TAU_MS: f64 = 5.0;
const HOLD_MS: f64 = 20.0;
const RELEASE_MS: f64 = 60.0;
/// Small oscillations around the center must not start a correction.
const MIN_DEFLECTION: f64 = 0.02;
/// Hand speeds, in steering ranges per second, where the help begins and is full.
const START_SPEED: f64 = 1.0;
const FULL_SPEED: f64 = 3.0;
/// Windows sends a background program about one mouse message per 8 ms.
const PACKET_MS: f64 = 8.0;
/// Faster mice are averaged over at least this long.
const MIN_SAMPLE_MS: f64 = 4.0;

/// The help grows with hand speed, continues past the center, and fades out.
/// Switching it on or off at once would show up as a jerk in the output speed.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Countersteer {
    strength: f64,
    direction: f64,
    hold_ms: f64,
    hand: HandSpeed,
}

impl Countersteer {
    pub(super) fn active(&self) -> bool {
        self.strength > 0.0
    }

    pub(super) fn is_finite(&self) -> bool {
        self.strength.is_finite() && self.hold_ms.is_finite() && self.hand.is_finite()
    }

    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    /// Returns how much of the tick the filter should spend at `FAST_TAU_MS`.
    /// `motion` is mouse travel only, so spring motion cannot trigger the help.
    pub(super) fn step(&mut self, motion: f64, position: f64, target: f64, dt_ms: f64) -> f64 {
        self.hand.add(motion, dt_ms);
        if motion * self.direction < 0.0 {
            self.strength = 0.0;
        }
        if motion != 0.0 && dt_ms > 0.0 {
            self.follow_hand(motion, position, target);
        }
        self.release(dt_ms)
    }

    fn follow_hand(&mut self, motion: f64, position: f64, target: f64) {
        let returning =
            motion * position < 0.0 && position.abs() >= MIN_DEFLECTION * STEERING_RANGE;
        // After a small turn back the target can still be further out than the output.
        let catching_up = (target - position) * motion > 0.0;
        if !catching_up || !(returning || self.active()) {
            return;
        }
        let speed = self.hand.speed * motion.signum();
        let strength = ((speed - START_SPEED) / (FULL_SPEED - START_SPEED)).clamp(0.0, 1.0);
        if strength > 0.0 && strength >= self.strength {
            self.strength = strength;
            self.direction = motion.signum();
            self.hold_ms = HOLD_MS;
        }
    }

    fn release(&mut self, dt_ms: f64) -> f64 {
        let held_ms = self.hold_ms.min(dt_ms);
        self.hold_ms -= held_ms;
        let before = self.strength;
        let fading_ms = (dt_ms - held_ms).min(before * RELEASE_MS);
        self.strength = (before - (dt_ms - held_ms) / RELEASE_MS).max(0.0);
        before * held_ms + (before + self.strength) / 2.0 * fading_ms
    }
}

/// Hand speed in steering ranges per second, measured between mouse packets so
/// that neither the tick length nor the mouse rate changes the result.
#[derive(Clone, Copy, Debug, Default)]
struct HandSpeed {
    travel: f64,
    elapsed_ms: f64,
    speed: f64,
}

impl HandSpeed {
    fn is_finite(&self) -> bool {
        self.travel.is_finite() && self.elapsed_ms.is_finite() && self.speed.is_finite()
    }

    fn add(&mut self, travel: f64, dt_ms: f64) {
        self.travel += travel;
        // A pause before the move is not part of the move.
        self.elapsed_ms = (self.elapsed_ms + dt_ms).min(dt_ms.max(PACKET_MS));
        if travel != 0.0 && self.elapsed_ms >= MIN_SAMPLE_MS {
            self.speed = self.travel / STEERING_RANGE / (self.elapsed_ms / 1000.0);
            self.travel = 0.0;
            self.elapsed_ms = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Strength after steady packets every `packet_ms` at `speed` ranges per second.
    fn strength(speed: f64, packet_ms: f64, dt_ms: f64) -> f64 {
        let mut c = Countersteer::default();
        c.step(0.0, 5000.0, 5000.0, 50.0);
        let ticks = (packet_ms / dt_ms).round() as usize;
        for i in 1..=(48.0 / dt_ms) as usize {
            let packet = if i % ticks == 0 { packet_ms } else { 0.0 };
            let motion = -speed * STEERING_RANGE * packet / 1000.0;
            c.step(motion, 5000.0, -5000.0, dt_ms);
        }
        c.strength
    }

    #[test]
    fn strength_follows_the_hand_speed_at_every_tick_and_mouse_rate() {
        for packet_ms in [1.0, 2.0, 4.0, 8.0] {
            for dt_ms in [0.5, 1.0, 2.0, 4.0, 8.0] {
                if dt_ms > packet_ms {
                    continue;
                }
                for (speed, expected) in [(0.9, 0.0), (1.5, 0.25), (2.0, 0.5), (4.0, 1.0)] {
                    let got = strength(speed, packet_ms, dt_ms);
                    assert!(
                        (got - expected).abs() < 1e-9,
                        "{speed} ranges/s, {packet_ms} ms packets, {dt_ms} ms ticks: {got}"
                    );
                }
            }
        }
    }

    #[test]
    fn fast_time_stays_within_the_tick() {
        for dt_ms in [0.0, 0.2, 4.0, 20.0, 50.0] {
            let mut c = Countersteer::default();
            let mut total = 0.0;
            for i in 0..200 {
                let motion = if i % 40 < 20 { -900.0 } else { 900.0 };
                let fast_ms = c.step(motion, -motion * 5.0, motion * 5.0, dt_ms);
                assert!((0.0..=dt_ms).contains(&fast_ms), "{fast_ms} of {dt_ms} ms");
                total += fast_ms;
            }
            assert!(c.is_finite());
            assert_eq!(total > 0.0, dt_ms > 0.0);
        }
    }
}
