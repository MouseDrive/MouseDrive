#![deny(unsafe_code)]
//! Draws less often while other windows hide ours completely.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use eframe::egui::Context;
use mousedrive::log;
use mousedrive::platform::{self, WindowId};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// How soon the window is drawn again after the one above it goes away.
const RECHECK: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(super) struct CoverWatch {
    window: Option<WindowId>,
    watching: Arc<AtomicBool>,
}

impl CoverWatch {
    pub(super) fn new(window: &impl HasWindowHandle) -> Self {
        let handle = window.window_handle().map(|handle| handle.as_raw());
        let window = match handle {
            Ok(RawWindowHandle::Win32(handle)) => Some(handle.hwnd.get().cast_unsigned()),
            _ => None,
        };
        if window.is_none() {
            log::warn("pencere tanıtıcısı alınamadı; örtülü pencere de aynı sıklıkta çizilecek");
        }
        Self {
            window,
            ..Self::default()
        }
    }

    /// While this is true, a thread waits for the window to show and then repaints it.
    pub(super) fn covered(&self, ctx: &Context) -> bool {
        self.window
            .is_some_and(|window| platform::window_covered(window) && self.watch(window, ctx))
    }

    fn watch(&self, window: WindowId, ctx: &Context) -> bool {
        if self.watching.swap(true, Ordering::AcqRel) {
            return true;
        }
        let (watching, ctx) = (Arc::clone(&self.watching), ctx.clone());
        let spawned = std::thread::Builder::new()
            .name("cover".into())
            .spawn(move || {
                while platform::window_covered(window) {
                    std::thread::sleep(RECHECK);
                }
                watching.store(false, Ordering::Release);
                ctx.request_repaint();
            });
        if let Err(e) = &spawned {
            self.watching.store(false, Ordering::Release);
            log::warn(&format!("cover thread'i başlatılamadı: {e}"));
        }
        spawned.is_ok()
    }
}
