#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod win;

use std::io;
use std::process::{Child, Command};

#[cfg(target_os = "linux")]
pub use linux::{
    CursorLock, DisplayEnv, Environment, MissingLibs, ProcessGuard, SignalEvent, WindowSystem,
    alert, child_command, cursor_hidden, display_env, environment, environment_summary,
    foreground_window, foreground_window_id, keep_cpu_budget, missing_runtime_libs, monotonic_ns,
    raise_current_thread_priority, release_cursor, running_as_root, setup_process, signal_name,
    sleep_until_ns, tighten_timer_slack, watch_termination_signals, window_exists,
};
#[cfg(target_os = "linux")]
pub(crate) use linux::{InputSignal, Wake, drain, poll, pollfd};
#[cfg(windows)]
pub(crate) use win::InputSignal;
#[cfg(windows)]
pub use win::{
    CursorLock, TimerResolution as ProcessGuard, alert, child_command, cursor_hidden,
    environment_summary, foreground_window, foreground_window_id, raise_current_thread_priority,
    release_cursor, setup_process, window_covered, window_exists,
};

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

/// How far the pointer may move while a window holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorHold {
    Window,
    Point,
}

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

const DISALLOWED_SHELL_PROCESSES: [&str; 10] = [
    "explorer.exe",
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
    window.process_name.as_deref().is_some_and(|name| {
        !name.is_empty()
            && !DISALLOWED_SHELL_PROCESSES
                .iter()
                .any(|disallowed| name.eq_ignore_ascii_case(disallowed))
    })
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

/// The one pixel under the pointer, or the nearest one inside the area.
pub fn pin_rect(area: (i32, i32, i32, i32), pointer: (i32, i32)) -> (i32, i32, i32, i32) {
    let (left, top, right, bottom) = area;
    let x = pointer.0.min(right.saturating_sub(1)).max(left);
    let y = pointer.1.min(bottom.saturating_sub(1)).max(top);
    (x, y, x.saturating_add(1), y.saturating_add(1))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn cursor_lock_releases_focus_without_switching_to_another_app() {
        let mut target = CursorLockTarget::default();
        let game = ForegroundWindow {
            id: 10,
            own_process: false,
            class_name: "Window".into(),
            process_name: Some("game.exe".into()),
        };
        for w in [
            ForegroundWindow {
                own_process: true,
                ..game.clone()
            },
            ForegroundWindow {
                process_name: Some("Explorer.EXE".into()),
                ..game.clone()
            },
            ForegroundWindow {
                class_name: "Shell_TrayWnd".into(),
                ..game.clone()
            },
            ForegroundWindow {
                process_name: None,
                ..game.clone()
            },
        ] {
            assert_eq!(target.resolve(Some(&w)), None);
        }
        assert_eq!(target.resolve(Some(&game)), Some(10));
        for id in [None, Some(20), Some(10)] {
            assert_eq!(
                target.resolve_with(|_| true, || id, || unreachable!()),
                id.filter(|&v| v == 10)
            );
        }
        assert_eq!(
            target.resolve_with(|_| false, || unreachable!(), || None),
            None
        );
        assert_eq!(target.target(), None);
        assert_eq!(inset_clip_rect(-800, 0, 0, 600), Some((-796, 4, -4, 596)));
        assert_eq!(inset_clip_rect(0, 0, 0, 5), None);
    }

    #[test]
    fn a_pinned_pointer_stays_where_it_is_but_never_outside_the_window() {
        let area = (-796, 4, -4, 596);
        for (pointer, pinned) in [
            ((-400, 300), (-400, 300)),
            ((-796, 4), (-796, 4)),
            ((50, 700), (-5, 595)),
            ((-2000, -10), (-796, 4)),
        ] {
            let (x, y) = pinned;
            assert_eq!(pin_rect(area, pointer), (x, y, x + 1, y + 1));
        }
    }

    #[test]
    fn input_signal_keeps_one_early_post_and_otherwise_times_out() {
        let signal = InputSignal::new();
        let (short, long) = (Duration::from_millis(5), Duration::from_secs(10));
        assert!(!signal.wait(short).unwrap());
        assert!(!signal.wait(Duration::ZERO).unwrap());
        signal.post();
        signal.post();
        let start = Instant::now();
        assert!(signal.wait(long).unwrap());
        assert!(start.elapsed() < Duration::from_secs(5));
        assert!(!signal.wait(short).unwrap());
    }

    #[test]
    fn input_signal_wakes_a_thread_that_is_already_waiting() {
        let signal = InputSignal::new();
        let start = Instant::now();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(20));
                signal.post();
            });
            assert!(signal.wait(Duration::from_secs(10)).unwrap());
        });
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
