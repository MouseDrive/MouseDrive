//! Holds the pointer inside the game window or on one point of it.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, ClipCursor, GetClipCursor, GetCursorInfo, GetCursorPos,
    GetForegroundWindow, GetWindowRect, IsWindowVisible,
};

use crate::platform::{CursorHold, WindowId, inset_clip_rect, pin_rect};

/// Windows keeps the limit after the program that set it has ended.
static HOLDING: AtomicBool = AtomicBool::new(false);

/// Frees the pointer when the program is about to crash.
pub fn release_cursor() {
    if HOLDING.swap(false, Ordering::Relaxed) {
        clip_to(None);
    }
}

/// True when the program in front does not show the pointer. False when in doubt.
pub fn cursor_hidden() -> bool {
    let mut info = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..CURSORINFO::default()
    };
    // SAFETY: `info` yazılabilir yerel bir yapıdır ve boyutu yukarıda verildi.
    let known = unsafe { GetCursorInfo(&mut info) }.is_ok();
    known && (info.flags.0 & CURSOR_SHOWING.0 == 0 || info.hCursor.is_invalid())
}

struct Held {
    window: WindowId,
    area: RECT,
    /// The limit that was set before ours, usually by the game.
    before: Option<RECT>,
}

#[derive(Default)]
pub struct CursorLock {
    held: Option<Held>,
}

impl CursorLock {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, target: Option<(WindowId, CursorHold)>) {
        let wanted = target.and_then(|(id, hold)| Some((id, hold_area(id, hold)?)));
        let Some((window, area)) = wanted else {
            self.release();
            return;
        };
        let current = clip_area();
        let ours = self.held.as_ref().filter(|h| current == Some(h.area));
        if ours.is_some_and(|h| h.area == area) {
            return;
        }
        let before = ours.map_or(current, |h| h.before);
        if clip_to(Some(&area)) {
            HOLDING.store(true, Ordering::Relaxed);
            // Windows cuts the area at the edge of the screen.
            let area = clip_area().unwrap_or(area);
            self.held = Some(Held {
                window,
                area,
                before,
            });
        } else {
            self.release();
        }
    }

    /// Gives the game its own limit back. A limit set by someone else in the meantime stays.
    fn release(&mut self) {
        let Some(held) = self.held.take() else {
            return;
        };
        HOLDING.store(false, Ordering::Relaxed);
        if clip_area().is_some_and(|current| current != held.area) {
            return;
        }
        let before = held.before.filter(|_| in_front(held.window));
        clip_to(before.as_ref());
    }
}

impl Drop for CursorLock {
    fn drop(&mut self) {
        self.release();
    }
}

fn hold_area(id: WindowId, hold: CursorHold) -> Option<RECT> {
    let window = window_area(id)?;
    let (left, top, right, bottom) = match hold {
        CursorHold::Window => window,
        CursorHold::Point => pin_rect(window, pointer()?),
    };
    Some(RECT {
        left,
        top,
        right,
        bottom,
    })
}

fn window_area(id: WindowId) -> Option<(i32, i32, i32, i32)> {
    let window = HWND(id as *mut c_void);
    let mut rect = RECT::default();
    // SAFETY: salt okuma sorguları; `rect` yazılabilir yerel bir yapıdır.
    let known = in_front(id)
        && unsafe { IsWindowVisible(window).as_bool() && GetWindowRect(window, &mut rect).is_ok() };
    known
        .then(|| inset_clip_rect(rect.left, rect.top, rect.right, rect.bottom))
        .flatten()
}

fn in_front(id: WindowId) -> bool {
    // SAFETY: parametresiz salt okuma sorgusu.
    unsafe { GetForegroundWindow() }.0 as usize == id
}

fn pointer() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    // SAFETY: `point` yazılabilir yerel bir yapıdır.
    unsafe { GetCursorPos(&mut point) }.ok()?;
    Some((point.x, point.y))
}

fn clip_area() -> Option<RECT> {
    let mut rect = RECT::default();
    // SAFETY: `rect` yazılabilir yerel bir yapıdır.
    unsafe { GetClipCursor(&mut rect) }.ok()?;
    Some(rect)
}

fn clip_to(area: Option<&RECT>) -> bool {
    // SAFETY: `area` verildiyse çağrı boyunca geçerlidir; verilmezse sınır kalkar.
    unsafe { ClipCursor(area.map(std::ptr::from_ref)) }.is_ok()
}
