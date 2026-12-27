//! Finds the window that the pointer may be pinned in.

use crate::platform::WindowId;

/// Checks with a moving mouse and a hidden pointer before a window counts as a game.
/// A video player shows the pointer as soon as the mouse moves, and needs it to move.
const MOVING_CHECKS: u32 = 5;

#[derive(Default)]
pub(super) struct CursorPin {
    window: Option<WindowId>,
    counts_total: i64,
    moving_checks: u32,
}

impl CursorPin {
    /// `front` is the window in front while it hides the pointer.
    pub(super) fn target(
        &mut self,
        front: Option<WindowId>,
        counts_total: i64,
        eligible: impl FnOnce() -> bool,
    ) -> Option<WindowId> {
        let moved = counts_total != self.counts_total;
        self.counts_total = counts_total;
        if front.is_none() || front != self.window {
            self.window = front;
            self.moving_checks = 0;
            return None;
        }
        if self.moving_checks < MOVING_CHECKS && moved {
            self.moving_checks += 1;
            if self.moving_checks == MOVING_CHECKS && !eligible() {
                self.moving_checks = 0;
            }
        }
        front.filter(|_| self.moving_checks == MOVING_CHECKS)
    }
}
