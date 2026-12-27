use std::time::Duration;

use crate::input::{self, DeviceFilter, InputCounters, Motion, MouseButton};
use crate::keys;
use crate::output::OutputBackend;
use crate::platform::{CursorHold, WindowId};
use crate::priority::Priorities;
use crate::setup::SetupReport;
use crate::sound::SoundPlayer;
use crate::status::{Cue, SessionState};

#[cfg(target_os = "linux")]
use crate::uinput as backend;
#[cfg(windows)]
use crate::vjoy as backend;

pub(crate) trait ControlIo {
    /// Sleeps for `sleep_ms` or until mouse input; true when input came first.
    fn wait_input(&mut self, sleep_ms: f64) -> bool;
    fn take_motion(&mut self) -> Motion;
    fn now_ns(&self) -> u64;
    fn buttons(&self) -> (bool, bool);
    fn take_buttons(&mut self) -> (bool, bool);
    fn take_middle_click(&mut self) -> bool;
    fn force_release(&mut self, button: MouseButton) -> bool;
    fn clear_input(&mut self);
    fn input_counters(&self) -> InputCounters;
    fn device_filter(&self) -> DeviceFilter;
    fn registration_ok(&self) -> bool;
    fn request_register(&mut self);
    fn refresh_filter(&mut self);
    fn apply_input_settings(&mut self, input_sink: bool, device_path: &str);

    fn key_down(&self, vk: i32) -> bool;
    fn buttons_swapped(&self) -> bool;
    fn app_foreground(&self) -> bool;
    fn foreground_window(&self) -> Option<crate::platform::ForegroundWindow>;
    fn foreground_window_id(&self) -> Option<WindowId>;
    fn window_exists(&self, id: WindowId) -> bool;
    fn input_desktop_active(&self) -> bool;
    fn session(&self) -> SessionState;

    fn priorities(&self) -> Priorities;
    fn keep_cpu_budget(&mut self);

    fn device_events(&self) -> (u64, u64);
    fn connect(
        &mut self,
        device_id: u32,
        buttons_required: i32,
        clutch_required: bool,
        handbrake_required: bool,
    ) -> (SetupReport, Option<Box<dyn OutputBackend>>);
    fn cursor_hidden(&self) -> bool;
    fn set_cursor_lock(&mut self, target: Option<(WindowId, CursorHold)>);

    fn play(&mut self, cue: Cue, volume_pct: u8);
}

pub(crate) struct SystemIo {
    sound: Option<SoundPlayer>,
    cursor_lock: crate::platform::CursorLock,
    wait_failed: bool,
}

impl SystemIo {
    pub(crate) fn new() -> Self {
        let sound = SoundPlayer::start()
            .inspect_err(|e| crate::log::warn(&format!("ses thread'i başlatılamadı: {e}")))
            .ok();
        #[cfg(target_os = "linux")]
        keys::linux::watch_session();
        Self {
            sound,
            cursor_lock: crate::platform::CursorLock::new(),
            wait_failed: false,
        }
    }
}

impl ControlIo for SystemIo {
    fn wait_input(&mut self, sleep_ms: f64) -> bool {
        let timeout = Duration::from_secs_f64(sleep_ms / 1000.0);
        input::wait(timeout).unwrap_or_else(|e| {
            if !self.wait_failed {
                self.wait_failed = true;
                crate::log::warn(&format!(
                    "fare girdisi beklenemiyor, sabit aralıklı döngüye geçildi: {e}"
                ));
            }
            std::thread::sleep(timeout);
            false
        })
    }

    fn take_motion(&mut self) -> Motion {
        input::take_motion()
    }

    fn now_ns(&self) -> u64 {
        input::now_ns()
    }

    fn buttons(&self) -> (bool, bool) {
        input::buttons()
    }

    fn take_buttons(&mut self) -> (bool, bool) {
        input::take_buttons()
    }

    fn take_middle_click(&mut self) -> bool {
        input::take_middle_click()
    }

    fn force_release(&mut self, button: MouseButton) -> bool {
        input::force_release(button)
    }

    fn clear_input(&mut self) {
        input::clear();
    }

    fn input_counters(&self) -> InputCounters {
        input::counters()
    }

    fn device_filter(&self) -> DeviceFilter {
        input::device_filter()
    }

    fn registration_ok(&self) -> bool {
        input::registration_ok()
    }

    fn request_register(&mut self) {
        input::request_register();
    }

    fn refresh_filter(&mut self) {
        input::refresh_filter();
    }

    fn apply_input_settings(&mut self, input_sink: bool, device_path: &str) {
        input::set_input_sink(input_sink);
        input::set_device_filter(device_path);
    }

    fn key_down(&self, vk: i32) -> bool {
        keys::is_key_down(vk)
    }

    fn buttons_swapped(&self) -> bool {
        keys::buttons_swapped()
    }

    fn app_foreground(&self) -> bool {
        keys::app_is_foreground()
    }

    fn foreground_window(&self) -> Option<crate::platform::ForegroundWindow> {
        crate::platform::foreground_window()
    }

    fn foreground_window_id(&self) -> Option<crate::platform::WindowId> {
        crate::platform::foreground_window_id()
    }

    fn window_exists(&self, id: crate::platform::WindowId) -> bool {
        crate::platform::window_exists(id)
    }

    fn input_desktop_active(&self) -> bool {
        keys::input_desktop_active()
    }

    fn session(&self) -> SessionState {
        keys::session_state()
    }

    fn priorities(&self) -> Priorities {
        Priorities {
            control: super::CONTROL_PRIORITY.get(),
            input: input::thread_priority(),
        }
    }

    fn keep_cpu_budget(&mut self) {
        #[cfg(target_os = "linux")]
        crate::platform::keep_cpu_budget();
    }

    fn device_events(&self) -> (u64, u64) {
        backend::device_events()
    }

    fn connect(
        &mut self,
        device_id: u32,
        buttons_required: i32,
        clutch_required: bool,
        handbrake_required: bool,
    ) -> (SetupReport, Option<Box<dyn OutputBackend>>) {
        let (report, device) = backend::probe(
            device_id,
            buttons_required,
            clutch_required,
            handbrake_required,
        );
        (
            report,
            device.map(|d| Box::new(d) as Box<dyn OutputBackend>),
        )
    }

    fn play(&mut self, cue: Cue, volume_pct: u8) {
        if let Some(sound) = &self.sound {
            sound.play(cue, volume_pct);
        }
    }

    fn cursor_hidden(&self) -> bool {
        crate::platform::cursor_hidden()
    }

    fn set_cursor_lock(&mut self, target: Option<(WindowId, CursorHold)>) {
        self.cursor_lock.set(target);
    }
}
