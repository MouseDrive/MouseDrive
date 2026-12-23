//! Whether other windows hide one of ours completely.

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWINDOWATTRIBUTE, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{GetWindowRgnBox, RGN_ERROR};
use windows::Win32::UI::WindowsAndMessaging::{
    GW_HWNDPREV, GWL_EXSTYLE, GetWindow, GetWindowLongW, IsIconic, IsWindowVisible,
    WINDOW_EX_STYLE, WS_EX_LAYERED, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TRANSPARENT,
};

use crate::platform::WindowId;

/// Styles of windows that may let the ones below show, such as game overlays.
const SEE_THROUGH: WINDOW_EX_STYLE =
    WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 | WS_EX_NOREDIRECTIONBITMAP.0);
/// Ends the walk even if the window order keeps changing under it.
const MAX_WINDOWS_ABOVE: usize = 1024;

/// True when a single window above this one hides all of it. False when anything is in doubt.
pub fn window_covered(id: WindowId) -> bool {
    let own = HWND(id as *mut c_void);
    if !shown(own) {
        return false;
    }
    let Some(frame) = visible_frame(own) else {
        return false;
    };
    std::iter::successors(window_above(own), |window| window_above(*window))
        .take(MAX_WINDOWS_ABOVE)
        .any(|window| hides(window, &frame))
}

fn window_above(window: HWND) -> Option<HWND> {
    // SAFETY: salt okuma sorgusu; kapanmış pencere hata döndürür.
    unsafe { GetWindow(window, GW_HWNDPREV) }.ok()
}

/// The cheap checks come first: most windows above ours are hidden helpers.
fn hides(window: HWND, frame: &RECT) -> bool {
    shown(window)
        && opaque(extended_style(window))
        && visible_frame(window).is_some_and(|outer| contains(&outer, frame))
        && !has_region(window)
        && !cloaked(window)
}

fn shown(window: HWND) -> bool {
    // SAFETY: salt okuma sorguları; geçersiz tutamaç için false dönerler.
    unsafe { IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() }
}

fn extended_style(window: HWND) -> WINDOW_EX_STYLE {
    // SAFETY: salt okuma sorgusu; belleğe yazmaz.
    WINDOW_EX_STYLE(unsafe { GetWindowLongW(window, GWL_EXSTYLE) }.cast_unsigned())
}

fn opaque(style: WINDOW_EX_STYLE) -> bool {
    style.0 & SEE_THROUGH.0 == 0
}

/// A window cut to a shape does not fill its frame.
fn has_region(window: HWND) -> bool {
    let mut bounds = RECT::default();
    // SAFETY: `bounds` çağrı boyunca yaşar; pencerenin bölgesi yoksa RGN_ERROR döner.
    unsafe { GetWindowRgnBox(window, &mut bounds) != RGN_ERROR }
}

/// Drawn nowhere although "visible", for example on another virtual desktop.
fn cloaked(window: HWND) -> bool {
    dwm_attribute::<u32>(window, DWMWA_CLOAKED).is_none_or(|reasons| reasons != 0)
}

/// The frame as drawn, without the invisible resize borders.
fn visible_frame(window: HWND) -> Option<RECT> {
    dwm_attribute::<RECT>(window, DWMWA_EXTENDED_FRAME_BOUNDS).filter(|frame| !empty(frame))
}

/// Types that DWM may fill with any bytes.
trait DwmValue: Default {}
impl DwmValue for u32 {}
impl DwmValue for RECT {}

fn dwm_attribute<T: DwmValue>(window: HWND, attribute: DWMWINDOWATTRIBUTE) -> Option<T> {
    let mut value = T::default();
    // SAFETY: `value` çağrı boyunca yaşar ve boyutu doğru verilir; DwmValue türlerinde
    // her bit dizisi geçerlidir.
    unsafe {
        DwmGetWindowAttribute(
            window,
            attribute,
            (&raw mut value).cast::<c_void>(),
            size_of::<T>() as u32,
        )
    }
    .ok()
    .map(|()| value)
}

fn empty(rect: &RECT) -> bool {
    rect.left >= rect.right || rect.top >= rect.bottom
}

fn contains(outer: &RECT, inner: &RECT) -> bool {
    outer.left <= inner.left
        && outer.top <= inner.top
        && outer.right >= inner.right
        && outer.bottom >= inner.bottom
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{WS_EX_TOPMOST, WS_EX_WINDOWEDGE};

    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn only_a_window_around_the_whole_frame_covers_it() {
        let own = rect(100, 100, 900, 700);
        assert!(contains(&rect(0, 0, 2560, 1600), &own));
        assert!(contains(&own, &own));
        for partial in [
            rect(101, 100, 900, 700),
            rect(100, 101, 900, 700),
            rect(100, 100, 899, 700),
            rect(100, 100, 900, 699),
            rect(2560, 0, 5120, 1600),
        ] {
            assert!(!contains(&partial, &own));
        }
        // A game on the first screen does not reach a window on the second one.
        assert!(!contains(
            &rect(0, 0, 2560, 1600),
            &rect(2600, 100, 3400, 700)
        ));
        assert!(empty(&RECT::default()));
        assert!(!empty(&own));
    }

    #[test]
    fn overlays_do_not_count_as_a_cover() {
        assert!(opaque(WINDOW_EX_STYLE(0)));
        assert!(opaque(WS_EX_TOPMOST | WS_EX_WINDOWEDGE));
        for style in [
            WS_EX_LAYERED,
            WS_EX_TRANSPARENT,
            WS_EX_NOREDIRECTIONBITMAP,
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST,
        ] {
            assert!(!opaque(style));
        }
    }

    #[test]
    fn a_window_that_does_not_exist_is_not_covered() {
        assert!(!window_covered(0));
        assert!(!window_covered(usize::MAX));
    }
}
