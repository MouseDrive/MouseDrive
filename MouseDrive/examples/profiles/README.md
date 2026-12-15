# Steering profiles

These profiles use the new steering layers in the local build. Copy a TOML file
under a new name into the application's `profiles` folder and select it in
MouseDrive. Keep the original profile for comparison. The examples use default
pedal settings and leave the shared mouse settings and steering speed limit alone.

| Profile | Steering |
| --- | --- |
| [Adaptive-Expo](Adaptive-Expo.toml) | Self-centering, Expo with a 25% linear component, then Adaptive |
| [Adaptive-Expo-Kontra](Adaptive-Expo-Kontra.toml) | Same settings as Adaptive-Expo with faster response to quick steering corrections |
| [Custom-EMA](Custom-EMA.toml) | A symmetric custom response followed by 13.9 ms exponential smoothing |

## How layers work

The existing `steering_mode` selects a preset. Values 0 through 4 select
Linear, Expo, Smoothed, Self-centering and Adaptive respectively. Profiles
without a `[steering_layers]` table continue to use the preset alone.

- `self_center = true` adds the spring before deadzone and response shaping.
- `expo = true` adds the existing Expo response before filtering.
- `countersteer = true` temporarily reduces smoothing in Smoothed or Adaptive
  mode when a fast mouse movement opposes the current output and moves the
  target back toward or across center. It defaults to off. The existing
  output rate limit still applies.
- `[steering_layers.curve]` uses the pedal curve format. Each point gives
  input magnitude and output magnitude relative to the steering ceiling.
  Mode 0 connects the points with lines. Mode 1 uses smooth interpolation.
  A custom curve replaces Expo on both sides of center. The default two-point
  diagonal leaves the preset and Expo setting in control.

The app applies each stage once. The speed limit acts on the final steering
output before the pedal calculations. Lowering the steering ceiling can still
clamp the output immediately. Switching the limiter off during catch-up keeps
the previous rate until the output reaches the target.

The steering page controls the original preset. Extra layers are profile-only
and survive changes to the preset and resets of that page. To remove them,
load an unmodified profile or remove both steering layer tables from the TOML
file while the application is closed.
