#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod win;

use std::io;
use std::process::{Child, Command};

#[cfg(target_os = "linux")]
pub use linux::{
    CursorLock, DisplayEnv, Environment, MissingLibs, ProcessGuard, SignalEvent, WindowSystem,
    alert, child_command, display_env, environment, environment_summary, foreground_window,
    foreground_window_id, keep_cpu_budget, missing_runtime_libs, monotonic_ns,
    raise_current_thread_priority, running_as_root, setup_process, signal_name, sleep_until_ns,
    tighten_timer_slack, watch_termination_signals, window_exists, window_on_screen,
};
#[cfg(target_os = "linux")]
pub(crate) use linux::{Wake, drain, poll, pollfd};
#[cfg(windows)]
pub use win::{
    CursorLock, TimerResolution as ProcessGuard, alert, attach_parent_console, child_command,
    environment_summary, foreground_window, foreground_window_id, raise_current_thread_priority,
    setup_process, ui_language_id, window_exists, window_on_screen,
};
#[cfg(not(windows))]
pub fn attach_parent_console() {}

pub const APP_ID: &str = "io.github.MouseDrive.MouseDrive";

pub fn spawn_reaped(command: &mut Command) -> io::Result<u32> {
    let child = command.spawn()?;
    let id = child.id();
    reap_in_background(child);
    Ok(id)
}

pub(crate) fn reap_in_background(mut child: Child) {
    let id = child.id();
    let spawned = std::thread::Builder::new()
        .name("reaper".into())
        .spawn(move || {
            if let Err(e) = child.wait() {
                crate::log::warn(&format!("alt süreç {id} beklenemedi: {e}"));
            }
        });
    if let Err(e) = spawned {
        crate::log::warn(&format!(
            "alt süreç {id} için bekleme thread'i başlatılamadı: {e}"
        ));
    }
}

pub type WindowId = usize;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForegroundWindow {
    pub id: WindowId,
    pub own_process: bool,
    pub class_name: String,
    pub process_name: Option<String>,
}

const DISALLOWED_WINDOW_CLASSES: [&str; 13] = [
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Progman",
    "WorkerW",
    "DV2ControlHost",
    "ImmersiveLauncher",
    "MultitaskingViewFrame",
    "TaskSwitcherWnd",
    "XamlExplorerHostIslandWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "NotifyIconOverflowWindow",
    "ForegroundStaging",
    "Shell_InputSwitchTopLevelWindow",
];

const DISALLOWED_SHELL_PROCESSES: [&str; 9] = [
    "startmenuexperiencehost.exe",
    "searchhost.exe",
    "searchapp.exe",
    "searchui.exe",
    "shellexperiencehost.exe",
    "shellhost.exe",
    "lockapp.exe",
    "widgets.exe",
    "textinputhost.exe",
];

pub fn is_cursor_lock_eligible(window: &ForegroundWindow) -> bool {
    if window.id == 0 || window.own_process {
        return false;
    }
    if DISALLOWED_WINDOW_CLASSES
        .iter()
        .any(|class| window.class_name.eq_ignore_ascii_case(class))
    {
        return false;
    }
    if let Some(proc_name) = window.process_name.as_deref()
        && DISALLOWED_SHELL_PROCESSES
            .iter()
            .any(|disallowed| proc_name.eq_ignore_ascii_case(disallowed))
    {
        return false;
    }
    if window
        .class_name
        .eq_ignore_ascii_case("Windows.UI.Core.CoreWindow")
    {
        return window
            .process_name
            .as_deref()
            .is_some_and(|name| !name.eq_ignore_ascii_case("explorer.exe"));
    }
    true
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CursorLockTarget {
    target: Option<WindowId>,
}

impl CursorLockTarget {
    pub fn target(&self) -> Option<WindowId> {
        self.target
    }

    pub fn reset(&mut self) {
        self.target = None;
    }

    pub fn resolve(&mut self, foreground: Option<&ForegroundWindow>) -> Option<WindowId> {
        if let Some(target_id) = self.target {
            return foreground.filter(|w| w.id == target_id).map(|_| target_id);
        }
        let window = foreground?;
        if !is_cursor_lock_eligible(window) {
            return None;
        }
        self.target = Some(window.id);
        Some(window.id)
    }

    pub fn resolve_with(
        &mut self,
        window_exists: impl FnOnce(WindowId) -> bool,
        foreground_id: impl FnOnce() -> Option<WindowId>,
        foreground_window: impl FnOnce() -> Option<ForegroundWindow>,
    ) -> Option<WindowId> {
        if let Some(target_id) = self.target {
            if window_exists(target_id) {
                return (foreground_id() == Some(target_id)).then_some(target_id);
            }
            self.target = None;
        }
        let window = foreground_window()?;
        self.resolve(Some(&window))
    }
}

pub fn inset_clip_rect(
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) -> Option<(i32, i32, i32, i32)> {
    if right <= left || bottom <= top {
        return None;
    }
    let width = right.saturating_sub(left);
    let height = bottom.saturating_sub(top);
    let dx = if width > 16 { 4 } else { 0 };
    let dy = if height > 16 { 4 } else { 0 };
    Some((left + dx, top + dy, right - dx, bottom - dy))
}
