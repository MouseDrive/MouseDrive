#![deny(unsafe_code)]

use std::ops::RangeInclusive;

use crate::logic::filters::MAX_SMOOTHING_MS;

pub const MOUSE_SENS: RangeInclusive<f64> = 0.5..=10.0;
pub const STEERING_EXPO: RangeInclusive<f64> = 0.5..=3.0;
pub const STEERING_EXPO_LINEAR: RangeInclusive<f64> = 0.0..=1.0;
pub const STEERING_SMOOTHING_MS: RangeInclusive<f64> = 0.0..=MAX_SMOOTHING_MS;
pub const STEERING_ADAPTIVE_MIN_CUTOFF_HZ: RangeInclusive<f64> = 0.5..=30.0;
pub const STEERING_ADAPTIVE_BETA: RangeInclusive<f64> = 0.0..=50.0;
pub const STEERING_DEADZONE: RangeInclusive<f64> = 0.0..=0.5;
pub const STEERING_SATURATION: RangeInclusive<f64> = 0.5..=1.0;
pub const STEERING_SPRING_STRENGTH: RangeInclusive<f64> = 0.0..=1.0;
pub const THROTTLE_CURVE_EXP: RangeInclusive<f64> = 0.5..=4.0;
pub const THROTTLE_MIN_CUT_AT_FULL: RangeInclusive<f64> = 0.3..=0.95;
pub const THROTTLE_CUT_START: RangeInclusive<f64> = 0.0..=0.5;
pub const THROTTLE_CUT_MAX: RangeInclusive<f64> = 0.3..=1.0;
pub const BRAKE_MAX_OUTPUT: RangeInclusive<f64> = 0.1..=1.0;
pub const BRAKE_RELEASE_ACCEL_EXP: RangeInclusive<f64> = 0.5..=4.0;
pub const BRAKE_MIN_RATIO_BASE: RangeInclusive<f64> = 0.0..=1.0;
pub const BRAKE_MIN_RATIO_MAX: RangeInclusive<f64> = 0.0..=1.0;
pub const BRAKE_CURVE_EXP: RangeInclusive<f64> = 0.5..=4.0;
pub const BRAKE_AFTER_RELEASE_HOLD_RATIO: RangeInclusive<f64> = 0.0..=0.5;
pub const CLUTCH_BITE_POINT: RangeInclusive<f64> = 0.0..=0.95;
pub const HANDBRAKE_MAX_OUTPUT: RangeInclusive<f64> = 0.1..=1.0;
pub const MOUSE_DPI_SCALE: RangeInclusive<f64> = 0.5..=2.0;
pub const STEERING_MAX_RATE_PCT_S: RangeInclusive<f64> = 0.0..=10000.0;
pub const STEERING_MODE: RangeInclusive<i32> = 0..=4;
pub const STEERING_RECENTER_MS: RangeInclusive<i32> = 0..=500;
pub const THROTTLE_RAMP_MS: RangeInclusive<i32> = 10..=1000;
pub const THROTTLE_DROP_MS: RangeInclusive<i32> = 5..=200;
pub const BRAKE_FAST_APPLY_MS: RangeInclusive<i32> = 1..=200;
pub const BRAKE_HOLD_MS: RangeInclusive<i32> = 100..=3000;
pub const BRAKE_RELEASE_TOTAL_MS: RangeInclusive<i32> = 200..=5000;
pub const BRAKE_FAST_RELEASE_MS: RangeInclusive<i32> = 10..=500;
pub const BRAKE_TAP_MS: RangeInclusive<i32> = 10..=500;
pub const BRAKE_AFTER_RELEASE_HOLD_MS: RangeInclusive<i32> = 0..=3000;
pub const CLUTCH_RAMP_MS: RangeInclusive<i32> = 1..=1000;
pub const CLUTCH_RELEASE_MS: RangeInclusive<i32> = 1..=2000;
pub const HANDBRAKE_RAMP_MS: RangeInclusive<i32> = 1..=1000;
pub const HANDBRAKE_RELEASE_MS: RangeInclusive<i32> = 1..=1000;
pub const THREAD_INTERVAL_MS: RangeInclusive<i32> = 1..=20;
pub const CAPTURE_TOGGLE_KEY: RangeInclusive<i32> = 1..=255;
pub const VJOY_DEVICE_ID: RangeInclusive<i32> = 1..=16;
pub const GEAR_UP_KEY: RangeInclusive<i32> = 1..=255;
pub const GEAR_DOWN_KEY: RangeInclusive<i32> = 1..=255;
pub const AB_TOGGLE_KEY: RangeInclusive<i32> = 0..=255;
pub const THROTTLE_KEY: RangeInclusive<i32> = 1..=255;
pub const BRAKE_KEY: RangeInclusive<i32> = 1..=255;
pub const RECENTER_KEY: RangeInclusive<i32> = 0..=255;
pub const CLUTCH_KEY: RangeInclusive<i32> = 0..=255;
pub const CLUTCH_BITE_KEY: RangeInclusive<i32> = 0..=255;
pub const HANDBRAKE_KEY: RangeInclusive<i32> = 0..=255;
pub const SOUND_VOLUME: RangeInclusive<i32> = 0..=100;

pub fn span(range: &RangeInclusive<i32>) -> RangeInclusive<f64> {
    f64::from(*range.start())..=f64::from(*range.end())
}
