#![deny(unsafe_code)]

#[cfg(windows)]
#[allow(unsafe_code)]
mod win;

#[cfg(windows)]
pub use win::{PendingTray, TrayHandle};

const TRAY_RETRY_MS: f64 = 5_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    ToggleWindow,
    ShowWindow,
    ToggleCapture,
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayLabels {
    pub tooltip: String,
    pub show: String,
    pub hide: String,
    pub pause_capture: String,
    pub resume_capture: String,
    pub quit: String,
    pub window_hidden: bool,
    pub capture_active: bool,
}

pub enum TrayPoll {
    Pending,
    Ready(TrayHandle),
    Failed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TrayRetry {
    next_retry_ms: Option<f64>,
}

impl TrayRetry {
    pub fn can_try(&self, now_ms: f64) -> bool {
        self.next_retry_ms
            .is_none_or(|until| now_ms >= until || now_ms < until - TRAY_RETRY_MS)
    }

    pub fn record_failure(&mut self, now_ms: f64) {
        self.next_retry_ms = Some(now_ms + TRAY_RETRY_MS);
    }

    pub fn reset(&mut self) {
        self.next_retry_ms = None;
    }
}

#[cfg(not(windows))]
pub struct PendingTray;

#[cfg(not(windows))]
impl PendingTray {
    pub fn poll(&mut self) -> TrayPoll {
        TrayPoll::Failed
    }
}

#[cfg(not(windows))]
pub struct TrayHandle;

#[cfg(not(windows))]
impl TrayHandle {
    pub fn start(
        _labels: TrayLabels,
        _on_event: impl Fn(TrayEvent) + Send + Sync + 'static,
        _on_ready: impl FnOnce() + Send + 'static,
    ) -> Option<PendingTray> {
        None
    }

    pub fn update(&self, _labels: TrayLabels) {}
}

pub fn encode_tip(text: &str) -> [u16; 128] {
    let mut tip = [0u16; 128];
    for (dst, code) in tip[..127].iter_mut().zip(text.encode_utf16()) {
        *dst = code;
    }
    tip
}
