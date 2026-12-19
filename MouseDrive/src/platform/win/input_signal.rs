use std::io;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::sync::OnceLock;
use std::time::Duration;

use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateEventW, CreateWaitableTimerExW, INFINITE,
    SetEvent, SetWaitableTimer, TIMER_ALL_ACCESS, WaitForMultipleObjects,
};

const TIMER_UNIT_NS: u128 = 100;

struct Handles {
    event: OwnedHandle,
    timer: OwnedHandle,
}

/// Wakes one waiting thread as soon as new input is posted. A post made while
/// nobody waits is kept, so the next wait returns at once.
pub(crate) struct InputSignal(OnceLock<Option<Handles>>);

impl InputSignal {
    pub(crate) const fn new() -> Self {
        Self(OnceLock::new())
    }

    pub(crate) fn post(&self) {
        if let Some(handles) = self.handles() {
            // SAFETY: olay tutamacı self yaşadığı sürece açıktır.
            let _ = unsafe { SetEvent(raw(&handles.event)) };
        }
    }

    /// True when input ended the wait, false when the time ran out. Only one
    /// thread may wait: the timer is shared by all callers.
    pub(crate) fn wait(&self, timeout: Duration) -> io::Result<bool> {
        let handles = self
            .handles()
            .ok_or_else(|| io::Error::other("olay ya da zamanlayıcı oluşturulamadı"))?;
        let units = i64::try_from(timeout.as_nanos() / TIMER_UNIT_NS).unwrap_or(i64::MAX);
        // Negative means relative; zero would be an absolute time in the past.
        let due = -units.max(1);
        let (event, timer) = (raw(&handles.event), raw(&handles.timer));
        // SAFETY: tutamaçlar açık; due çağrı boyunca yaşar ve geri çağrı verilmez.
        unsafe { SetWaitableTimer(timer, &due, 0, None, None, false) }?;
        // SAFETY: iki tutamaç da self yaşadığı sürece açıktır.
        let result = unsafe { WaitForMultipleObjects(&[event, timer], false, INFINITE) };
        match result.0.wrapping_sub(WAIT_OBJECT_0.0) {
            0 => Ok(true),
            1 => Ok(false),
            _ => Err(io::Error::last_os_error()),
        }
    }

    fn handles(&self) -> Option<&Handles> {
        self.0.get_or_init(|| create().ok()).as_ref()
    }
}

fn create() -> windows::core::Result<Handles> {
    // SAFETY: adsız, kendiliğinden sıfırlanan olay; dönen tutamaç hemen sahiplenilir.
    let event = owned(unsafe { CreateEventW(None, false, false, None) }?);
    // Before Windows 10 1803 there is no high-resolution timer. The ordinary
    // one follows the 1 ms period requested at startup.
    let timer = create_timer(CREATE_WAITABLE_TIMER_HIGH_RESOLUTION).or_else(|_| create_timer(0))?;
    Ok(Handles { event, timer })
}

fn create_timer(flags: u32) -> windows::core::Result<OwnedHandle> {
    // SAFETY: adsız zamanlayıcı; dönen tutamaç hemen sahiplenilir.
    unsafe { CreateWaitableTimerExW(None, None, flags, TIMER_ALL_ACCESS.0) }.map(owned)
}

fn owned(handle: HANDLE) -> OwnedHandle {
    // SAFETY: çağıranlar yalnız yeni oluşturulmuş, başka sahibi olmayan tutamaç verir.
    unsafe { OwnedHandle::from_raw_handle(handle.0) }
}

fn raw(handle: &OwnedHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle())
}
