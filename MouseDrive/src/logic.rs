#![deny(unsafe_code)]

mod countersteer;
pub mod filters;
mod sensitivity;

#[cfg(test)]
mod tests;

use crate::config::{BrakeTrailMode, Config, Tuning};
use crate::output::OutputFrame;
use countersteer::Countersteer;
use filters::{OneEuro, SteeringDamper, ema_alpha};

pub const STEERING_RANGE: f64 = 16383.0;

pub const MAX_TICK_DT_MS: f64 = 50.0;

pub const THROTTLE_CUT_REFERENCE: f64 = 0.30;

const THROTTLE_IDLE: f64 = 1e-5;

pub const COUNT_ACCUM_LIMIT: i64 = 1 << 24;

pub fn accumulate_counts(acc: i64, dx: i32) -> i64 {
    acc.saturating_add(i64::from(dx))
        .clamp(-COUNT_ACCUM_LIMIT, COUNT_ACCUM_LIMIT)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SteeringMode {
    Linear,
    Expo,
    Filtered,
    SelfCenter,
    Adaptive,
}

impl SteeringMode {
    pub const ALL: [SteeringMode; 5] = [
        SteeringMode::Linear,
        SteeringMode::Expo,
        SteeringMode::Filtered,
        SteeringMode::SelfCenter,
        SteeringMode::Adaptive,
    ];

    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Expo,
            2 => Self::Filtered,
            3 => Self::SelfCenter,
            4 => Self::Adaptive,
            _ => Self::Linear,
        }
    }

    pub fn to_i32(self) -> i32 {
        match self {
            Self::Linear => 0,
            Self::Expo => 1,
            Self::Filtered => 2,
            Self::SelfCenter => 3,
            Self::Adaptive => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrakeState {
    Idle,
    Press,
    PostHold,
    ReleaseHold,
    Release,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrakePhase {
    Idle,
    Fill,
    Full,
    Decay,
    ShortHold,
    Release,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RampDir {
    Hold,
    Rising,
    Falling,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TickInput {
    pub counts_x: i64,
    pub throttle_pressed: bool,
    pub brake_pressed: bool,
    pub clutch_pressed: bool,
    pub clutch_bite_pressed: bool,
    pub handbrake_pressed: bool,
    pub dt_ms: f64,
}

pub fn throttle_cut_bounds(t: &Tuning) -> (f64, f64) {
    let start = t.throttle_cut_start.clamp(0.0, 0.99);
    let max = t.throttle_cut_max.clamp(start + 0.01, 1.0);
    (start, max)
}

pub fn throttle_cut_factor(t: &Tuning, steer_abs: f64) -> f64 {
    if !t.throttle_cut_enabled {
        return 1.0;
    }
    let (start, max) = throttle_cut_bounds(t);
    let ratio = steer_abs / THROTTLE_CUT_REFERENCE;
    if ratio <= start {
        1.0
    } else if ratio >= max {
        t.throttle_min_cut_at_full
    } else {
        let n = ((ratio - start) / (max - start)).clamp(0.0, 1.0);
        1.0 - n.powf(t.throttle_curve_exp) * (1.0 - t.throttle_min_cut_at_full)
    }
}

pub fn brake_floor(t: &Tuning, steer_abs: f64) -> f64 {
    brake_bounds(t, steer_abs).0
}

/// Fraction of the configured brake ceiling available on a new press.
/// No valid live sample means the normal pedal response applies.
pub fn speed_brake_limit(t: &Tuning, speed_kmh: Option<f64>) -> Option<f64> {
    if !t.brake_speed_assist {
        return None;
    }
    let speed = speed_kmh.filter(|v| (0.0..=500.0).contains(v))?;
    let fraction = (speed / f64::from(t.brake_speed_full_kmh.max(1))).min(1.0);
    Some(t.brake_speed_min_ratio + (1.0 - t.brake_speed_min_ratio) * fraction)
}

// Decay floor and pressure ceiling before the global brake output scale.
fn brake_bounds(t: &Tuning, steer_abs: f64) -> (f64, f64) {
    if !t.brake_trail_enabled {
        return (t.brake_min_ratio_base, 1.0);
    }
    let angle = steer_abs.clamp(0.0, 1.0);
    match t.brake_trail_mode {
        BrakeTrailMode::Floor => {
            let shaped = angle.powf(t.brake_curve_exp);
            let base = t.brake_min_ratio_base;
            (base + (t.brake_min_ratio_max - base) * shaped, 1.0)
        }
        BrakeTrailMode::Limit => {
            let reduction = t.brake_trail_curve.eval(angle);
            let limit = 1.0 - (1.0 - t.brake_trail_limit_at_lock) * reduction;
            (t.brake_min_ratio_base.min(limit), limit)
        }
    }
}

const DEADZONE_MAX_SHARE: f64 = 0.9;

const MODE_BLEND_MS: f64 = 100.0;

const SPRING_STRENGTH_MAX: f64 = 1.0;

#[derive(Clone, Copy, Debug)]
enum BlendStart {
    /// A fixed steering position.
    Position(f64),
    /// A distance from the new response, so the hand keeps its full strength.
    Offset(f64),
}

#[derive(Clone, Copy, Debug)]
struct ModeBlend {
    from: BlendStart,
    elapsed_ms: f64,
    duration_ms: f64,
}

impl ModeBlend {
    fn start(&self, shaped: f64) -> f64 {
        match self.from {
            BlendStart::Position(position) => position,
            BlendStart::Offset(offset) => shaped + offset,
        }
    }

    fn progress(&self) -> f64 {
        self.elapsed_ms / self.duration_ms.max(1.0)
    }

    fn is_finite(&self) -> bool {
        self.start(0.0).is_finite()
            && self.elapsed_ms.is_finite()
            && self.duration_ms.is_finite()
            && self.duration_ms > 0.0
    }
}

fn all_finite(values: &[f64]) -> bool {
    values.iter().all(|v| v.is_finite())
}

pub fn expo_curve(norm: f64, exponent: f64, linear: f64) -> f64 {
    linear * norm + (1.0 - linear) * norm.powf(exponent)
}

fn steering_response(t: &Tuning, mode: SteeringMode, target: f64, sat_range: f64) -> f64 {
    let curve = &t.steering_layers.curve;
    let norm = (target.abs() / sat_range).clamp(0.0, 1.0);
    // A user-defined response replaces expo; never apply both curves.
    let shaped = if !curve.is_identity() {
        curve.eval(norm)
    } else if mode == SteeringMode::Expo || t.steering_layers.expo {
        expo_curve(norm, t.steering_expo, t.steering_expo_linear)
    } else {
        return target;
    };
    target.signum() * shaped * sat_range
}

fn saturation_range(t: &Tuning) -> f64 {
    STEERING_RANGE * t.steering_saturation.clamp(0.5, 1.0)
}

/// Where the settings place the wheel for a raw position, before any filter.
fn steering_target(t: &Tuning, steering: f64) -> f64 {
    let sat_range = saturation_range(t);
    let steering = steering.clamp(-sat_range, sat_range);
    let target = apply_deadzone(steering, t.steering_deadzone, sat_range);
    let mode = SteeringMode::from_i32(t.steering_mode);
    steering_response(t, mode, target, sat_range)
}

fn decay_shape_changed(old: &Tuning, new: &Tuning) -> bool {
    old.brake_posthold_curve != new.brake_posthold_curve
        || old.brake_release_total_ms != new.brake_release_total_ms
        || old.brake_release_accel_exp != new.brake_release_accel_exp
}

fn apply_deadzone(steering: f64, deadzone: f64, sat_range: f64) -> f64 {
    let dz = (deadzone.clamp(0.0, 0.5) * STEERING_RANGE).min(sat_range * DEADZONE_MAX_SHARE);
    let abs = steering.abs();
    if abs <= dz {
        0.0
    } else {
        steering.signum() * (abs - dz) * (sat_range / (sat_range - dz).max(1.0))
    }
}

#[derive(Clone, Debug)]
pub struct MouseDriveState {
    pub steering: f64,
    pub steering_filtered: f64,
    ema_position: f64,
    countersteer: Countersteer,
    pending_rate_pct_s: f64,
    adaptive: OneEuro,
    damper: SteeringDamper,
    sensitivity: sensitivity::Sensitivity,
    mode_blend: Option<ModeBlend>,
    /// Output that is still beyond a lowered saturation, otherwise zero.
    above_saturation: f64,
    pub clipped_ticks: u64,

    pub throttle: f64,
    pub throttle_target: f64,
    pub throttle_phase: f64,
    pub throttle_dir: RampDir,

    pub clutch: f64,
    pub handbrake: f64,

    pub brake: f64,
    pub brake_state: BrakeState,
    pub brake_floor: f64,
    brake_press_limit: f64,
    pub brake_apply_phase: f64,
    pub brake_posthold_phase: f64,
    brake_press_start_ms: f64,
    brake_post_hold_start_ms: f64,
    brake_post_hold_start_value: f64,
    brake_release_hold_start_ms: f64,
    brake_release_hold_value: f64,

    clock_ms: f64,
    pub last_input: TickInput,
}

impl Default for MouseDriveState {
    fn default() -> Self {
        Self::new()
    }
}

impl MouseDriveState {
    pub fn new() -> Self {
        Self {
            steering: 0.0,
            steering_filtered: 0.0,
            ema_position: 0.0,
            countersteer: Countersteer::default(),
            pending_rate_pct_s: 0.0,
            adaptive: OneEuro::default(),
            damper: SteeringDamper::default(),
            sensitivity: sensitivity::Sensitivity::default(),
            mode_blend: None,
            above_saturation: 0.0,
            clipped_ticks: 0,
            throttle: 0.0,
            throttle_target: 0.0,
            throttle_phase: 0.0,
            throttle_dir: RampDir::Hold,
            clutch: 0.0,
            handbrake: 0.0,
            brake: 0.0,
            brake_state: BrakeState::Idle,
            brake_floor: 0.0,
            brake_press_limit: 1.0,
            brake_apply_phase: 0.0,
            brake_posthold_phase: 0.0,
            brake_press_start_ms: 0.0,
            brake_post_hold_start_ms: 0.0,
            brake_post_hold_start_value: 1.0,
            brake_release_hold_start_ms: 0.0,
            brake_release_hold_value: 0.0,
            clock_ms: 0.0,
            last_input: TickInput::default(),
        }
    }

    pub fn tick(&mut self, config: &Config, input: TickInput) {
        self.tick_with_speed(config, input, None);
    }

    pub fn tick_with_speed(&mut self, config: &Config, input: TickInput, speed_kmh: Option<f64>) {
        let dt_ms = if input.dt_ms.is_finite() {
            input.dt_ms.clamp(0.0, MAX_TICK_DT_MS)
        } else {
            0.0
        };
        self.clock_ms += dt_ms;
        self.last_input = input;
        self.update_steering(config, input.counts_x, dt_ms, speed_kmh);
        self.update_throttle(&config.tuning, input.throttle_pressed, dt_ms);
        self.update_brake(&config.tuning, input.brake_pressed, dt_ms, speed_kmh);
        if config.clutch_enabled() {
            self.update_clutch(
                &config.tuning,
                input.clutch_pressed,
                input.clutch_bite_pressed,
                dt_ms,
            );
        } else {
            self.clutch = 0.0;
        }
        if config.handbrake_enabled() {
            self.update_handbrake(&config.tuning, input.handbrake_pressed, dt_ms);
        } else {
            self.handbrake = 0.0;
        }
    }

    pub fn reset(&mut self) {
        *self = Self {
            clipped_ticks: self.clipped_ticks,
            ..Self::new()
        };
    }

    pub fn reset_steering(&mut self) {
        self.sensitivity.reset_mouse();
        self.steering = 0.0;
        self.steering_filtered = 0.0;
        self.ema_position = 0.0;
        self.countersteer.reset();
        self.pending_rate_pct_s = 0.0;
        self.adaptive.reset();
        self.damper.reset();
        self.mode_blend = None;
        self.above_saturation = 0.0;
    }

    pub fn recenter(&mut self, duration_ms: i32) {
        if duration_ms <= 0 || self.steering_filtered.abs() < 1e-6 {
            self.reset_steering();
            return;
        }
        let from = self.steering_filtered;
        self.reset_steering();
        self.steering_filtered = from;
        self.above_saturation = from.abs();
        self.mode_blend = Some(ModeBlend {
            from: BlendStart::Position(from),
            elapsed_ms: 0.0,
            duration_ms: f64::from(duration_ms),
        });
    }

    pub fn repair_non_finite(&mut self) -> bool {
        let steering_ok = all_finite(&[
            self.steering,
            self.steering_filtered,
            self.ema_position,
            self.pending_rate_pct_s,
            self.above_saturation,
        ]) && self.countersteer.is_finite()
            && self.adaptive.is_finite()
            && self.damper.is_finite()
            && self.sensitivity.is_finite()
            && self.mode_blend.is_none_or(|b| b.is_finite());
        if !steering_ok {
            self.sensitivity = Default::default();
            self.reset_steering();
        }
        let throttle_ok = all_finite(&[self.throttle, self.throttle_target, self.throttle_phase]);
        if !throttle_ok {
            self.reset_throttle();
        }
        let aux_ok = all_finite(&[self.clutch, self.handbrake]);
        if !aux_ok {
            self.clutch = 0.0;
            self.handbrake = 0.0;
        }
        let brake_ok = all_finite(&[
            self.brake,
            self.brake_floor,
            self.brake_press_limit,
            self.brake_apply_phase,
            self.brake_posthold_phase,
            self.brake_post_hold_start_value,
            self.brake_release_hold_value,
        ]);
        if !brake_ok {
            self.reset_brake();
        }
        !(steering_ok && throttle_ok && aux_ok && brake_ok)
    }

    fn reset_throttle(&mut self) {
        let fresh = Self::new();
        self.throttle = fresh.throttle;
        self.throttle_target = fresh.throttle_target;
        self.throttle_phase = fresh.throttle_phase;
        self.throttle_dir = fresh.throttle_dir;
    }

    fn reset_brake(&mut self) {
        let fresh = Self::new();
        self.brake = fresh.brake;
        self.brake_state = fresh.brake_state;
        self.brake_floor = fresh.brake_floor;
        self.brake_press_limit = fresh.brake_press_limit;
        self.brake_apply_phase = fresh.brake_apply_phase;
        self.brake_posthold_phase = fresh.brake_posthold_phase;
        self.brake_post_hold_start_value = fresh.brake_post_hold_start_value;
        self.brake_release_hold_value = fresh.brake_release_hold_value;
    }

    pub fn reseed_after_config_change(&mut self, old: &Tuning, new: &Tuning) {
        self.reseed_steering(old, new);
        self.countersteer.reset();
        if old.throttle_rise_curve != new.throttle_rise_curve
            || old.throttle_fall_curve != new.throttle_fall_curve
        {
            self.throttle_dir = RampDir::Hold;
        }
        if old.brake_apply_curve != new.brake_apply_curve && self.brake_state == BrakeState::Press {
            self.brake_apply_phase = new.brake_apply_curve.inverse_eval(self.brake);
        }
        if self.brake_state == BrakeState::PostHold && decay_shape_changed(old, new) {
            self.brake_post_hold_start_ms = self.clock_ms;
            self.brake_post_hold_start_value = self.brake;
        }
    }

    /// Keeps the wheel where it is when its settings change, then fades to the
    /// new response. Without a difference at this position nothing happens.
    fn reseed_steering(&mut self, old: &Tuning, new: &Tuning) {
        let old_mode = SteeringMode::from_i32(old.steering_mode);
        let new_mode = SteeringMode::from_i32(new.steering_mode);
        let old_target = steering_target(old, self.steering);
        let filtered = self.filter_position(old_mode, old_target);
        // A faster filter would release its lag at once; the fade does it instead.
        let kept = (self.filter_lag_ms(new) / self.filter_lag_ms(old)).min(1.0);
        let released = (filtered - old_target) * (1.0 - kept);
        let limit = saturation_range(new);
        let moved = (filtered + (steering_target(new, self.steering) - old_target) - released)
            .clamp(-limit, limit);
        if new_mode != old_mode || moved != filtered {
            self.move_filter(new_mode, moved);
        }

        let (remaining, left_ms) = self.mode_blend.map_or((0.0, 0.0), |b| {
            let left = 1.0 - b.progress();
            ((b.start(filtered) - filtered) * left, b.duration_ms * left)
        });
        let mut shift = moved - filtered;
        if old.steering_layers.damping_ms != new.steering_layers.damping_ms {
            if new.steering_layers.damping_ms == 0 && self.damper.moving() {
                shift -= self.steering_filtered - (filtered + remaining);
            }
            self.damper.reset();
        }
        self.above_saturation = self.steering_filtered.abs();
        if shift == 0.0 {
            return;
        }
        // Each part keeps its own share of the time. A slider that changes in
        // small steps can then neither restart nor stretch a running fade.
        let duration_ms = (remaining.abs() * left_ms + shift.abs() * MODE_BLEND_MS)
            / (remaining.abs() + shift.abs());
        self.mode_blend = Some(ModeBlend {
            from: BlendStart::Offset(remaining - shift),
            elapsed_ms: 0.0,
            duration_ms,
        });
    }

    fn filter_position(&self, mode: SteeringMode, target: f64) -> f64 {
        match mode {
            SteeringMode::Filtered => self.ema_position,
            SteeringMode::Adaptive => {
                self.adaptive.position().unwrap_or(target / STEERING_RANGE) * STEERING_RANGE
            }
            SteeringMode::Linear | SteeringMode::SelfCenter | SteeringMode::Expo => target,
        }
    }

    fn filter_lag_ms(&self, t: &Tuning) -> f64 {
        match SteeringMode::from_i32(t.steering_mode) {
            SteeringMode::Filtered => t.steering_smoothing_ms.max(0.0),
            SteeringMode::Adaptive => self
                .adaptive
                .lag_ms(t.steering_adaptive_min_cutoff_hz, t.steering_adaptive_beta),
            SteeringMode::Linear | SteeringMode::SelfCenter | SteeringMode::Expo => 0.0,
        }
    }

    fn move_filter(&mut self, mode: SteeringMode, position: f64) {
        match mode {
            SteeringMode::Filtered => self.ema_position = position,
            SteeringMode::Adaptive => self.adaptive.move_to(position / STEERING_RANGE),
            SteeringMode::Linear | SteeringMode::SelfCenter | SteeringMode::Expo => {}
        }
    }

    pub fn pedals_idle(&self, input: &TickInput) -> bool {
        self.brake_state == BrakeState::Idle
            && !input.throttle_pressed
            && !input.brake_pressed
            && !input.clutch_pressed
            && !input.clutch_bite_pressed
            && !input.handbrake_pressed
            && self.throttle < THROTTLE_IDLE
            && self.clutch < THROTTLE_IDLE
            && self.handbrake < THROTTLE_IDLE
    }

    pub fn steering_output(&self) -> f64 {
        (self.steering_filtered / STEERING_RANGE).clamp(-1.0, 1.0)
    }

    fn steering_abs(&self) -> f64 {
        self.steering_output().abs()
    }

    pub fn brake_output(&self, t: &Tuning) -> f64 {
        (self.brake * t.brake_max_output).clamp(0.0, 1.0)
    }

    pub fn output_frame(&self, config: &Config, buttons: u32) -> OutputFrame {
        OutputFrame {
            steering: self.steering_output(),
            throttle: self.throttle.clamp(0.0, 1.0),
            brake: self.brake_output(&config.tuning),
            clutch: config
                .clutch_enabled()
                .then_some(self.clutch.clamp(0.0, 1.0)),
            handbrake: config
                .handbrake_enabled()
                .then_some(self.handbrake.clamp(0.0, 1.0)),
            buttons,
        }
    }

    pub fn brake_phase(&self) -> BrakePhase {
        match self.brake_state {
            BrakeState::Idle => BrakePhase::Idle,
            BrakeState::Press if self.brake_apply_phase < 1.0 => BrakePhase::Fill,
            BrakeState::Press => BrakePhase::Full,
            BrakeState::PostHold => BrakePhase::Decay,
            BrakeState::ReleaseHold => BrakePhase::ShortHold,
            BrakeState::Release => BrakePhase::Release,
        }
    }

    pub fn steering_gain(&self) -> f64 {
        self.sensitivity.gain()
    }

    fn update_steering(
        &mut self,
        config: &Config,
        counts: i64,
        dt_ms: f64,
        speed_kmh: Option<f64>,
    ) {
        let t = &config.tuning;
        let sat_range = saturation_range(t);
        let delta = counts as f64 * config.mouse_dpi_scale;
        self.sensitivity
            .update(&t.steering_layers, delta, dt_ms, speed_kmh);
        let raw = delta * t.mouse_sens * self.steering_gain();
        self.steering = (self.steering + raw).clamp(-STEERING_RANGE, STEERING_RANGE);

        let mode = SteeringMode::from_i32(t.steering_mode);
        if self.steering != 0.0
            && (mode == SteeringMode::SelfCenter || t.steering_layers.self_center)
        {
            let k = t.steering_spring_strength.clamp(0.0, SPRING_STRENGTH_MAX);
            let factor = (1.0 - (-k * (dt_ms / 1000.0)).exp()).clamp(0.0, 1.0);
            self.steering -= self.steering * factor;
        }
        if mode != SteeringMode::Adaptive {
            self.adaptive.reset();
        }

        self.steering = self.steering.clamp(-sat_range, sat_range);
        let shaped = steering_target(t, self.steering);
        let fast_ms = if t.steering_layers.countersteer
            && matches!(mode, SteeringMode::Filtered | SteeringMode::Adaptive)
        {
            self.countersteer
                .step(raw, self.steering_filtered, shaped, dt_ms)
        } else {
            self.countersteer.reset();
            0.0
        };
        let filtered = self.filter_steering(mode, t, shaped, sat_range, dt_ms, fast_ms);
        let blended = self.blend_mode_switch(filtered, dt_ms);
        // Saturation is a hard ceiling. After it is lowered, the output may come
        // back from beyond it but never moves further out.
        let limit = sat_range.max(self.above_saturation);
        let goal = self.damper.step(
            self.steering_filtered,
            blended.clamp(-limit, limit),
            dt_ms,
            t.steering_layers.damping_ms,
        );
        self.steering_filtered = self
            .limit_rate(goal, config.steering_max_rate_pct_s, dt_ms)
            .clamp(-limit, limit);
        let reached = self.steering_filtered.abs();
        self.above_saturation = if reached > sat_range { reached } else { 0.0 };
    }

    fn limit_rate(&mut self, goal: f64, max_rate_pct_s: f64, dt_ms: f64) -> f64 {
        // The raw position already includes all counts. If the limit is switched
        // off mid-turn, finish catching up at the last rate instead of jumping.
        let rate = if max_rate_pct_s > 0.0 {
            max_rate_pct_s
        } else {
            self.pending_rate_pct_s
        };
        if rate <= 0.0 {
            return goal;
        }
        let wanted = goal - self.steering_filtered;
        let max_step = rate / 100.0 * STEERING_RANGE * dt_ms / 1000.0;
        if wanted.abs() <= max_step {
            self.pending_rate_pct_s = 0.0;
            return goal;
        }
        self.clipped_ticks += 1;
        self.pending_rate_pct_s = rate;
        self.steering_filtered + wanted.signum() * max_step
    }

    fn blend_mode_switch(&mut self, shaped: f64, dt_ms: f64) -> f64 {
        let Some(blend) = self.mode_blend.as_mut() else {
            return shaped;
        };
        blend.elapsed_ms += dt_ms;
        let k = blend.progress();
        if k >= 1.0 {
            self.mode_blend = None;
            return shaped;
        }
        let from = blend.start(shaped);
        from + (shaped - from) * k
    }

    fn filter_steering(
        &mut self,
        mode: SteeringMode,
        t: &Tuning,
        target: f64,
        sat_range: f64,
        dt_ms: f64,
        fast_ms: f64,
    ) -> f64 {
        match mode {
            SteeringMode::Filtered => {
                let tau = t.steering_smoothing_ms;
                if fast_ms > 0.0 {
                    let fast_alpha = ema_alpha(fast_ms, tau.min(countersteer::FAST_TAU_MS));
                    self.ema_position += (target - self.ema_position) * fast_alpha;
                }
                let alpha = ema_alpha(dt_ms - fast_ms, tau);
                self.ema_position += (target - self.ema_position) * alpha;
                self.ema_position = self.ema_position.clamp(-sat_range, sat_range);
                self.ema_position
            }
            SteeringMode::Adaptive => {
                let y = self.adaptive.filter_with_countersteer(
                    target / STEERING_RANGE,
                    dt_ms / 1000.0,
                    t.steering_adaptive_min_cutoff_hz,
                    t.steering_adaptive_beta,
                    fast_ms / 1000.0,
                );
                y * STEERING_RANGE
            }
            SteeringMode::Linear | SteeringMode::SelfCenter | SteeringMode::Expo => target,
        }
    }

    fn update_throttle(&mut self, t: &Tuning, pressed: bool, dt_ms: f64) {
        self.throttle_target = if pressed {
            throttle_cut_factor(t, self.steering_abs())
        } else {
            0.0
        };
        self.ramp_toward(t, self.throttle_target, dt_ms);
    }

    fn ramp_toward(&mut self, t: &Tuning, desired: f64, dt_ms: f64) {
        const EPS: f64 = 1e-6;

        if desired > self.throttle + EPS {
            let rise = &t.throttle_rise_curve;
            if self.throttle_dir != RampDir::Rising {
                self.throttle_phase = rise.inverse_eval(self.throttle);
                self.throttle_dir = RampDir::Rising;
            }
            self.throttle_phase =
                (self.throttle_phase + dt_ms / f64::from(t.throttle_ramp_ms.max(1))).min(1.0);
            let y = rise.eval(self.throttle_phase);
            self.throttle = if y >= desired {
                self.throttle_phase = rise.inverse_eval(desired);
                desired
            } else {
                y
            };
        } else if desired < self.throttle - EPS {
            let fall = &t.throttle_fall_curve;
            if self.throttle_dir != RampDir::Falling {
                self.throttle_phase = fall.inverse_eval(self.throttle);
                self.throttle_dir = RampDir::Falling;
            }
            self.throttle_phase =
                (self.throttle_phase - dt_ms / f64::from(t.throttle_drop_ms.max(1))).max(0.0);
            let y = fall.eval(self.throttle_phase);
            self.throttle = if y <= desired {
                self.throttle_phase = fall.inverse_eval(desired);
                desired
            } else {
                y
            };
        } else {
            self.throttle = desired;
            self.throttle_dir = RampDir::Hold;
        }
        self.throttle = self.throttle.clamp(0.0, 1.0);
    }

    fn update_brake(&mut self, t: &Tuning, pressed: bool, dt_ms: f64, speed_kmh: Option<f64>) {
        let (floor, limit) = brake_bounds(t, self.steering_abs());
        if pressed {
            // Do not reapply pressure on steering unwind, speed rise or telemetry loss.
            let limit = limit.min(speed_brake_limit(t, speed_kmh).unwrap_or(1.0));
            // Clamp the actual state so a tap or release hold starts here too.
            self.brake_press_limit = self.brake_press_limit.min(limit);
            self.brake_floor = floor.min(self.brake_press_limit);
            self.brake_pressed_tick(t, dt_ms);
            self.brake = self.brake.min(self.brake_press_limit);
        } else {
            self.brake_press_limit = 1.0;
            self.brake_floor = floor;
            self.brake_released_tick(t, dt_ms);
        }
        self.brake = self.brake.clamp(0.0, 1.0);
    }

    fn brake_pressed_tick(&mut self, t: &Tuning, dt_ms: f64) {
        let now = self.clock_ms;
        if matches!(
            self.brake_state,
            BrakeState::Idle | BrakeState::Release | BrakeState::ReleaseHold
        ) {
            self.brake_state = BrakeState::Press;
            self.brake_press_start_ms = now;
            self.brake_apply_phase = t.brake_apply_curve.inverse_eval(self.brake);
        }

        if now - self.brake_press_start_ms < f64::from(t.brake_hold_ms) {
            self.brake_apply_phase =
                (self.brake_apply_phase + dt_ms / f64::from(t.brake_fast_apply_ms.max(1))).min(1.0);
            self.brake = t.brake_apply_curve.eval(self.brake_apply_phase);
            return;
        }

        if self.brake_state == BrakeState::Press {
            self.brake_state = BrakeState::PostHold;
            self.brake_post_hold_start_ms = now;
            self.brake_post_hold_start_value = self.brake;
        }
        let t_rel = now - self.brake_post_hold_start_ms;
        let progress = (t_rel / f64::from(t.brake_release_total_ms.max(1))).clamp(0.0, 1.0);
        let pre = progress.powf(t.brake_release_accel_exp);
        self.brake_posthold_phase = pre;
        let shaped = t.brake_posthold_curve.eval(pre);
        let start = self.brake_post_hold_start_value;
        // A live edit or uneven tick spacing can end fill below the floor.
        self.brake_floor = self.brake_floor.min(start);
        let floor = self.brake_floor;
        self.brake = (start - shaped * (start - floor)).max(floor);
    }

    fn brake_released_tick(&mut self, t: &Tuning, dt_ms: f64) {
        let now = self.clock_ms;
        if matches!(self.brake_state, BrakeState::Press | BrakeState::PostHold) {
            if now - self.brake_press_start_ms < f64::from(t.brake_tap_ms) {
                self.brake_state = BrakeState::Release;
            } else if t.brake_after_release_hold_ratio <= 0.0 || self.brake <= 0.0 {
                // Preserve instant release without blocking pending profiles.
                self.brake_state = BrakeState::Idle;
            } else if t.brake_after_release_hold_ms <= 0 {
                self.brake_state = BrakeState::Release;
            } else {
                self.brake_state = BrakeState::ReleaseHold;
                self.brake_release_hold_start_ms = now;
                self.brake_release_hold_value = self.brake.min(t.brake_after_release_hold_ratio);
                self.brake = self.brake_release_hold_value;
            }
        }

        if self.brake_state == BrakeState::ReleaseHold {
            if t.brake_after_release_hold_ratio <= 0.0 {
                self.brake_state = BrakeState::Idle;
            } else if now - self.brake_release_hold_start_ms
                >= f64::from(t.brake_after_release_hold_ms)
            {
                self.brake_state = BrakeState::Release;
            } else {
                self.brake = self.brake_release_hold_value;
            }
        }

        if self.brake_state == BrakeState::Release {
            self.brake = (self.brake - dt_ms / f64::from(t.brake_fast_release_ms.max(1))).max(0.0);
            if self.brake <= 0.0 {
                self.brake_state = BrakeState::Idle;
            }
        }

        if self.brake_state == BrakeState::Idle {
            self.brake = 0.0;
        }
    }

    fn update_clutch(&mut self, t: &Tuning, pressed: bool, bite: bool, dt_ms: f64) {
        let target = if pressed {
            1.0
        } else if bite {
            t.clutch_bite_point.clamp(0.0, 0.95)
        } else {
            0.0
        };
        self.clutch = linear_ramp(
            self.clutch,
            target,
            dt_ms,
            t.clutch_ramp_ms,
            t.clutch_release_ms,
        )
        .clamp(0.0, 1.0);
    }

    fn update_handbrake(&mut self, t: &Tuning, pressed: bool, dt_ms: f64) {
        let target = if pressed {
            t.handbrake_max_output.clamp(0.1, 1.0)
        } else {
            0.0
        };
        self.handbrake = linear_ramp(
            self.handbrake,
            target,
            dt_ms,
            t.handbrake_ramp_ms,
            t.handbrake_release_ms,
        )
        .clamp(0.0, 1.0);
    }
}

fn linear_ramp(current: f64, target: f64, dt_ms: f64, rise_ms: i32, fall_ms: i32) -> f64 {
    let step = if target > current {
        dt_ms / f64::from(rise_ms.max(1))
    } else if target < current {
        dt_ms / f64::from(fall_ms.max(1))
    } else {
        return target;
    };
    if (target - current).abs() <= step {
        target
    } else {
        current + (target - current).signum() * step
    }
}
