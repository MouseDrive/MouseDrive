# Driving profiles

These profiles show steering, brake and recentring settings that need
MouseDrive 0.8.0 or newer. Copy a TOML file under a new name into the
application's `profiles` folder (**Manage → Open profile folder**), restart
MouseDrive and select it. Keep the original profile for comparison. A setting
that a file does not list takes its default, including the steering speed
(`mouse_sens = 3.0`). The shared mouse settings, such as the DPI, and the
steering speed limit stay as they are.

| Profile | Behavior |
| --- | --- |
| [Smooth-Center](Smooth-Center.toml) | Linear steering with a 100 ms return when you press the recenter key |
| [Dynamic](Dynamic.toml) | Linear steering with smaller corrections at low mouse speed and quicker turns at high mouse speed |
| [ACC-Speed](ACC-Speed.toml) | Linear steering with less sensitivity at high vehicle speeds in Assetto Corsa Competizione on Windows |
| [ACC-Dynamic](ACC-Dynamic.toml) | Dynamic mouse sensitivity with a smaller change in steering gain between slow and fast corners. Without live speed data this settles to Dynamic |
| [ACC-Dynamic-Brake](ACC-Dynamic-Brake.toml) | Same steering as ACC-Dynamic with a speed-dependent ceiling on the driver's brake input |
| [Linear-Damping](Linear-Damping.toml) | Default linear steering with a 16 ms critically damped response |
| [Adaptive-Expo](Adaptive-Expo.toml) | Self-centering, Expo with a 25% linear component, then Adaptive |
| [Adaptive-Expo-Kontra](Adaptive-Expo-Kontra.toml) | Same settings as Adaptive-Expo with faster response to quick steering corrections |
| [Adaptive-Expo-Kontra-Trail](Adaptive-Expo-Kontra-Trail.toml) | Same steering and throttle as Adaptive-Expo-Kontra with a steering-dependent brake ceiling |
| [Adaptive-Expo-Kontra-Trail-Damping](Adaptive-Expo-Kontra-Trail-Damping.toml) | Same settings as Adaptive-Expo-Kontra-Trail plus 8 ms of damping |
| [Adaptive-Expo-Kontra-Trail-Damping-Brake](Adaptive-Expo-Kontra-Trail-Damping-Brake.toml) | Keeps the 8 ms damping and trail curve. ACC speed limits braking only, with no change to steering sensitivity |
| [Custom-EMA](Custom-EMA.toml) | A symmetric custom response followed by 13.9 ms exponential smoothing |

## Controls and optional axes

Under Settings → Keys, bind throttle, brake and recenter. Expand Clutch and
handbrake to assign a full clutch key, a bite-point key or a handbrake key.
The clutch uses vJoy Z or uinput ABS_Z. The handbrake uses vJoy Rx or
uinput ABS_RX. Enable the corresponding axes in vJoy before using them.
Key bindings and the optional Windows cursor lock apply to all profiles.
Bindings default to left click, right click and middle click for throttle,
brake and recenter. Both extra axes are off until bound.

The following settings go at the top of a profile, before any TOML table.
The values shown are the defaults. Ramp times are for full axis travel.

```toml
steering_recenter_ms = 0
clutch_ramp_ms = 80
clutch_release_ms = 120
clutch_bite_point = 0.45
handbrake_ramp_ms = 40
handbrake_release_ms = 60
handbrake_max_output = 1.0
```

Full clutch takes priority over the bite point. A/B and pending profile
changes wait for active pedals to return to zero during capture.
Recenter time is 0–500 ms. Zero resets instantly. A timed return respects
damping and the final rate limit, so the actual time can be longer.
CSV exports append `clutch_out` and `handbrake_out` after `steering_gain`.

## How layers work

The existing `steering_mode` selects a preset. Values 0 through 4 select
Linear, Expo, Smoothed, Self-centering and Adaptive respectively. Profiles
without a `[steering_layers]` table continue to use the preset alone.

- `dynamic_sensitivity = true` scales new motion by 0.60–1.50 based on
  DPI-adjusted counts per millisecond, smoothed over a 24 ms time constant.
- `acc_speed = true` uses the local ACC shared memory on Windows while
  capture is active. With this layer alone, the gain moves from 1.00 at rest
  to 0.60 at 200 km/h and 0.50 at 300 km/h and above. With dynamic mouse
  sensitivity enabled too, the vehicle multiplier is 0.80 at rest, 0.78 at
  100 km/h, 0.74 at 200 km/h and 0.72 from 300 km/h. These values are
  interpolated and smoothed over a 100 ms time constant. Pause, replay, invalid readings and a
  frozen packet ID for 250 ms cause the gain to return smoothly to 1.00.
  On other platforms this layer stays neutral.
- `self_center = true` adds the spring before deadzone and response shaping.
- `expo = true` adds the existing Expo response before filtering.
- `damping_ms` sets the time for the damping stage to cover 90% of a step
  from rest. Use an integer from 1 to 200, or 0 to bypass it (the default).
  Damping follows response shaping, filtering and mode blending. It uses the
  last output as its starting position and cannot override the speed limit.
  Combining it with another filter can delay quick corrections.
- `countersteer = true` temporarily reduces smoothing in Smoothed or Adaptive
  mode when a fast mouse movement opposes the current output and moves the
  target back toward or across center. It defaults to off. The existing
  output rate limit still applies.
- `[steering_layers.curve]` uses the pedal curve format. Each point gives
  input magnitude and output magnitude relative to the steering ceiling.
  Mode 0 connects the points with lines. Mode 1 uses smooth interpolation.
  A custom curve replaces Expo on both sides of center. The default two-point
  diagonal leaves the preset and Expo setting in control.

Both sensitivity settings default to off. They multiply only new mouse
motion, before the spring and response curve. With variable sensitivity,
moving the mouse back the same distance at another speed may not center
the wheel. Use recenter if needed. Compare Dynamic, ACC-Speed and ACC-Dynamic
with Default. Monitor CSV exports include `speed_kmh` (blank if unavailable)
and `steering_gain` (combined multiplier, excluding base sensitivity).

The app applies each stage once. The speed limit acts on the final steering
output before the pedal calculations. When a setting changes, the output moves
to the new response within 100 ms. This includes a lower steering ceiling.
Damping and the speed limit can make it take longer. Switching the limiter off
during catch-up keeps the previous rate until the output reaches the target.

The steering page controls the original preset. Extra layers are profile-only
and survive changes to the preset and resets of that page. To remove them,
load an unmodified profile or remove both steering layer tables from the TOML
file while the application is closed.

## Speed-based brake assist

Select **ACC-Dynamic-Brake** or **Adaptive-Expo-Kontra-Trail-Damping-Brake**, or enable **Speed-based brake assist (ACC)**
on the Brake page. This option is off by default. It uses the Windows ACC
speed feed even when speed-sensitive steering is disabled. It only limits
brake input that you request. It does not detect wheel lock or initiate braking.

The following settings go before the first TOML table.

```toml
brake_speed_assist = true
brake_speed_min_ratio = 0.65
brake_speed_full_kmh = 200
```

These are the values of both example profiles. The Brake page starts at 85% and
130 km/h.

The available fraction of the brake ceiling increases linearly from 65% at
rest to 82.5% at 100 km/h and 100% at 200 km/h. Adjust the starting fraction
from 30% to 100% and the full-pressure speed from 50 to 350 km/h. A global
brake ceiling of 80% gives at most 66% output at 100 km/h with these settings.
The lower of the speed and trail limits applies before this global scaling.

During a single press the limit can only fall. Increasing speed or losing
telemetry cannot raise it. Release and press again to start with a fresh
limit. Without valid speed a new press follows the normal brake profile.
The timing and decay settings can still reduce actual pressure below this
ceiling. The preview assumes constant speed and steering for a new press.

## Trail braking

With `brake_trail_enabled = true`, the default `brake_trail_mode = "floor"`
keeps the original steering-dependent decay floor. The Trail example uses
`brake_trail_mode = "limit"`. Turning the wheel lowers the brake ceiling,
using the final steering output. The lowest ceiling remains in effect until
the button is released. Press again to request more brake after unwinding.

`brake_trail_limit_at_lock` is the fraction left at full lock before the global
brake scale. Points in `[brake_trail_curve]` map absolute steering to the
fraction of the available reduction. The example leaves 55% at half lock
and 20% at full lock. Omitting the curve gives a linear reduction. The brake
preview assumes a fixed angle and cannot show the history of a live turn.

The mode, the limit and the curve are set only in the file. On the Brake page,
**Raise the floor in corners (trail)** turns either mode on or off. The sliders
**Decay floor, full lock** and **Floor curve exponent** belong to the floor mode
and have no effect in limit mode. Resetting the Brake page turns trail braking
off but keeps the limit settings in the profile.
