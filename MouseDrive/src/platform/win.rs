use std::ffi::{OsStr, c_void};
use std::path::Path;
use std::process::Command;

use windows::Win32::Foundation::{CloseHandle, HWND, RECT};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThread, HIGH_PRIORITY_CLASS, OpenProcess,
    PROCESS_NAME_WIN32, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
    PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_LIMITED_INFORMATION, ProcessPowerThrottling,
    QueryFullProcessImageNameW, SetPriorityClass, SetProcessInformation, SetThreadPriority,
    THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::{
    ClipCursor, GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId,
    IsWindow, IsWindowVisible, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW,
};
use windows::core::{PCWSTR, PWSTR};

use crate::priority::{PrioritySlot, ThreadPriority, log_outcome, win32_error_code};

const BASE_DPI: f32 = 96.0;
const TITLE_BAR_POINTS: f32 = 32.0;

const TIMERR_NOERROR: u32 = 0;

pub struct TimerResolution {
    active: bool,
}

impl TimerResolution {
    pub fn request_1ms() -> Self {
        // SAFETY: basit çağrı; eşleşen timeEndPeriod Drop'ta yapılır.
        let active = unsafe { timeBeginPeriod(1) } == TIMERR_NOERROR;
        Self { active }
    }
}

impl Drop for TimerResolution {
    fn drop(&mut self) {
        if self.active {
            // SAFETY: yalnız başarılı timeBeginPeriod(1) sonrası çağrılır.
            unsafe { timeEndPeriod(1) };
        }
    }
}

fn power_throttling_opt_out() -> PROCESS_POWER_THROTTLING_STATE {
    PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED
            | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
        StateMask: 0,
    }
}

pub fn opt_out_power_throttling() -> bool {
    let state = power_throttling_opt_out();
    // SAFETY: yapı çağrı boyunca yaşar ve boyutu doğru verilir.
    unsafe {
        SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            (&state as *const PROCESS_POWER_THROTTLING_STATE).cast::<c_void>(),
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
    }
    .is_ok()
}

pub fn raise_process_priority() -> bool {
    // SAFETY: yalnız bu sürecin öncelik sınıfı.
    unsafe { SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS) }.is_ok()
}

pub fn raise_current_thread_priority(label: &'static str, slot: &'static PrioritySlot) {
    // SAFETY: yalnız çağıran thread'in önceliği.
    let result = match unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) } {
        Ok(()) => ThreadPriority::High,
        Err(e) => ThreadPriority::Failed(win32_error_code(e.code().0)),
    };
    slot.set(result);
    log_outcome(label, result);
}

pub fn attach_parent_console() {
    // SAFETY: ebeveyn konsol yoksa başarısız olur ve görmezden gelinir;
    // yönlendirilmiş stdout/stderr tanıtıcılarına dokunmaz.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

pub fn alert(title: &str, body: &str) {
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let (title, body) = (wide(title), wide(body));
    // SAFETY: iki metin de sıfır sonlu ve çağrı boyunca yaşar; sahip pencere yok.
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(body.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST,
        );
    }
}

pub fn setup_process() -> TimerResolution {
    if !raise_process_priority() {
        crate::log::warn("HIGH öncelik sınıfı ayarlanamadı");
    }
    if !opt_out_power_throttling() {
        crate::log::warn("güç kısıtlaması opt-out başarısız (eski Windows?)");
    }
    TimerResolution::request_1ms()
}

pub fn ui_language_id() -> u16 {
    // SAFETY: GetUserDefaultUILanguage parametre almaz ve yalnızca bir dil kimliği döndürür.
    unsafe { GetUserDefaultUILanguage() }
}

pub fn window_on_screen(pos: [f32; 2], size: [f32; 2]) -> bool {
    // SAFETY: GetDpiForSystem parametre almaz ve yalnızca sistem DPI değerini döndürür.
    let scale = unsafe { GetDpiForSystem() } as f32 / BASE_DPI;
    let px = |points: f32| (points * scale).round() as i32;
    let title_bar = RECT {
        left: px(pos[0]),
        top: px(pos[1]),
        right: px(pos[0] + size[0]),
        bottom: px(pos[1] + TITLE_BAR_POINTS),
    };
    // SAFETY: title_bar çağrı boyunca yaşayan geçerli bir RECT; MonitorFromRect onu yalnızca okur.
    let monitor = unsafe { MonitorFromRect(&title_bar, MONITOR_DEFAULTTONULL) };
    !monitor.is_invalid()
}

pub fn environment_summary() -> String {
    format!("windows {}", std::env::consts::ARCH)
}

pub fn child_command(program: impl AsRef<OsStr>) -> Command {
    Command::new(program)
}

fn window_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: buf yazılabilir ve kapasitesi karakter cinsinden verilir.
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    let len = usize::try_from(len).unwrap_or(0).min(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

fn process_file_name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    // SAFETY: yalnız sorgu hakkıyla açılır ve hemen kapatılır.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    // SAFETY: buf `len` karakter yazılabilir; tutamaç çağrı sonunda kapatılır.
    let ok = unsafe {
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        ok
    }
    .is_ok();
    if !ok {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())]);
    Path::new(&full)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

fn visible_foreground_hwnd() -> Option<HWND> {
    // SAFETY: salt okuma sorguları.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() || !IsWindowVisible(hwnd).as_bool() {
            return None;
        }
        Some(hwnd)
    }
}

pub fn foreground_window_id() -> Option<super::WindowId> {
    visible_foreground_hwnd().map(|hwnd| hwnd.0 as usize)
}

pub fn window_exists(id: super::WindowId) -> bool {
    if id == 0 {
        return false;
    }
    let hwnd = HWND(id as *mut c_void);
    // SAFETY: IsWindow geçersiz tutamaçlar için de güvenli bir salt okuma sorgusudur.
    unsafe { IsWindow(Some(hwnd)).as_bool() }
}

pub fn foreground_window() -> Option<super::ForegroundWindow> {
    let hwnd = visible_foreground_hwnd()?;
    // SAFETY: salt okuma sorguları; pid yerel bir değişkene yazılır.
    let (pid, own_process) = unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let own = pid != 0 && pid == GetCurrentProcessId();
        (pid, own)
    };
    let class_name = window_class_name(hwnd);
    let process_name = if own_process {
        None
    } else {
        process_file_name(pid)
    };
    Some(super::ForegroundWindow {
        id: hwnd.0 as usize,
        own_process,
        class_name,
        process_name,
    })
}

#[derive(Default)]
pub struct CursorLock {
    active: bool,
}

impl CursorLock {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, target: Option<super::WindowId>) {
        let Some(id) = target else {
            self.release();
            return;
        };
        let hwnd = HWND(id as *mut c_void);
        // SAFETY: yalnız hedef pencerenin hâlâ önde ve görünür olduğunu doğrulayıp
        // pencere dikdörtgenini okur; başarısız olursa varsa eski kilidi bırakır.
        let clip = unsafe {
            let mut rect = RECT::default();
            (GetForegroundWindow() == hwnd
                && IsWindowVisible(hwnd).as_bool()
                && GetWindowRect(hwnd, &mut rect).is_ok())
            .then_some(rect)
            .and_then(|r| super::inset_clip_rect(r.left, r.top, r.right, r.bottom))
            .map(|(left, top, right, bottom)| RECT {
                left,
                top,
                right,
                bottom,
            })
        };
        let Some(rect) = clip else {
            self.release();
            return;
        };
        // SAFETY: `rect` çağrı boyunca geçerlidir ve yukarıda doğrulanmıştır.
        if unsafe { ClipCursor(Some(&rect)) }.is_ok() {
            self.active = true;
        } else {
            self.release();
        }
    }

    fn release(&mut self) {
        if self.active {
            // SAFETY: daha önce aktif ettiğimiz imleç sınırını serbest bırakır.
            let _ = unsafe { ClipCursor(None) };
            self.active = false;
        }
    }
}

impl Drop for CursorLock {
    fn drop(&mut self) {
        self.release();
    }
}
