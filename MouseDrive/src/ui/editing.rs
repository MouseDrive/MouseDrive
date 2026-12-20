#![deny(unsafe_code)]

//! When an edit counts as finished, and which keys the settings pages use themselves.

use mousedrive::config::{Config, Tuning};

use super::keybind::KeyField;

/// Keyboard and wheel steps closer together than this become one undo entry.
const QUIET_MS: f64 = 600.0;

/// Tab, Enter, Space, Page Up, Page Down, the arrows and Delete.
const UI_KEYS: [i32; 10] = [0x09, 0x0D, 0x20, 0x21, 0x22, 0x25, 0x26, 0x27, 0x28, 0x2E];

/// True when a key that moves or steps a setting is also bound to driving.
pub fn shares_keys_with_driving(cfg: &Config) -> bool {
    KeyField::ALL
        .iter()
        .any(|field| UI_KEYS.contains(&field.value(cfg)))
}

/// Joins edits that have no release event of their own into one run.
#[derive(Default)]
pub struct StepRun {
    seen: Option<Tuning>,
    open_until_ms: f64,
}

impl StepRun {
    /// Call once per frame. `held` means a pointer button or a text field already ends the edit.
    pub fn is_open(&mut self, tuning: &Tuning, held: bool, now_ms: f64) -> bool {
        let changed = self.seen.as_ref().is_some_and(|seen| seen != tuning);
        if changed || self.seen.is_none() {
            self.seen = Some(tuning.clone());
        }
        if changed {
            self.open_until_ms = if held { now_ms } else { now_ms + QUIET_MS };
        }
        now_ms < self.open_until_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tuning(mouse_sens: f64) -> Tuning {
        Tuning {
            mouse_sens,
            ..Tuning::default()
        }
    }

    #[test]
    fn steps_keep_a_run_open_until_the_pause() {
        let mut run = StepRun::default();
        assert!(!run.is_open(&tuning(3.0), false, 0.0));
        assert!(run.is_open(&tuning(3.05), false, 100.0));
        assert!(run.is_open(&tuning(3.1), false, 500.0));
        assert!(run.is_open(&tuning(3.1), false, 1099.0));
        assert!(!run.is_open(&tuning(3.1), false, 1100.0));
    }

    #[test]
    fn a_held_edit_ends_with_its_own_release() {
        let mut run = StepRun::default();
        assert!(!run.is_open(&tuning(3.0), false, 0.0));
        assert!(!run.is_open(&tuning(4.0), true, 100.0));
        assert!(!run.is_open(&tuning(4.0), false, 116.0));
    }

    #[test]
    fn only_keys_used_by_the_settings_pages_are_shared() {
        let mut cfg = Config::default();
        assert!(!shares_keys_with_driving(&cfg));
        cfg.gear_up_key = 0x26;
        assert!(shares_keys_with_driving(&cfg));
        cfg.gear_up_key = 0x57;
        cfg.handbrake_key = 0x20;
        assert!(shares_keys_with_driving(&cfg));
    }
}
