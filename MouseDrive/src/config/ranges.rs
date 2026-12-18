use std::ops::RangeInclusive;

pub const CLUTCH_BITE_POINT: RangeInclusive<f64> = 0.0..=0.95;
pub const BRAKE_SPEED_MIN_RATIO: RangeInclusive<f64> = 0.30..=1.0;
pub const BRAKE_SPEED_FULL_KMH: RangeInclusive<i32> = 50..=350;
pub const HANDBRAKE_MAX_OUTPUT: RangeInclusive<f64> = 0.1..=1.0;
pub const STEERING_RECENTER_MS: RangeInclusive<i32> = 0..=500;
pub const CLUTCH_RAMP_MS: RangeInclusive<i32> = 1..=1000;
pub const CLUTCH_RELEASE_MS: RangeInclusive<i32> = 1..=2000;
pub const HANDBRAKE_RAMP_MS: RangeInclusive<i32> = 1..=1000;
pub const HANDBRAKE_RELEASE_MS: RangeInclusive<i32> = 1..=1000;
pub const THROTTLE_KEY: RangeInclusive<i32> = 1..=255;
pub const BRAKE_KEY: RangeInclusive<i32> = 1..=255;
pub const RECENTER_KEY: RangeInclusive<i32> = 0..=255;
pub const CLUTCH_KEY: RangeInclusive<i32> = 0..=255;
pub const CLUTCH_BITE_KEY: RangeInclusive<i32> = 0..=255;
pub const HANDBRAKE_KEY: RangeInclusive<i32> = 0..=255;

pub fn span(range: &RangeInclusive<i32>) -> RangeInclusive<f64> {
    f64::from(*range.start())..=f64::from(*range.end())
}
