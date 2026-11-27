use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;

use windows::Win32::Foundation::{HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics, HICON, IDI_APPLICATION,
    IMAGE_ICON, LR_DEFAULTSIZE, LR_SHARED, LoadImageW, MF_SEPARATOR, MF_STRING, MSG, PostMessageW,
    PostQuitMessage, PostThreadMessageW, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON,
    SM_CYSMICON, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
    TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_LBUTTONDBLCLK,
    WM_LBUTTONUP, WM_NULL, WM_QUIT, WM_RBUTTONUP, WNDCLASSW, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use super::{TrayEvent, TrayLabels, TrayPoll, encode_tip};

const TRAY_UID: u32 = 1;
const WM_APP_TRAY: u32 = WM_APP + 10;
const WM_APP_UPDATE: u32 = WM_APP + 11;

const ID_TOGGLE_WINDOW: usize = 1001;
const ID_TOGGLE_CAPTURE: usize = 1002;
const ID_QUIT: usize = 1003;

struct SharedState {
    labels: Mutex<TrayLabels>,
    on_event: Box<dyn Fn(TrayEvent) + Send + Sync>,
}

struct ThreadCtx {
    shared: Arc<SharedState>,
    icon: HICON,
    taskbar_msg: u32,
}

thread_local! {
    static CTX: RefCell<Option<ThreadCtx>> = const { RefCell::new(None) };
}

pub struct PendingTray {
    rx: mpsc::Receiver<Option<(isize, u32)>>,
    shared: Arc<SharedState>,
    join: Option<JoinHandle<()>>,
}

impl PendingTray {
    pub fn poll(&mut self) -> TrayPoll {
        match self.rx.try_recv() {
            Ok(Some((hwnd, thread_id))) => TrayPoll::Ready(TrayHandle {
                hwnd,
                thread_id,
                shared: Arc::clone(&self.shared),
                join: self.join.take(),
            }),
            Ok(None) | Err(mpsc::TryRecvError::Disconnected) => {
                if let Some(join) = self.join.take() {
                    let _ = join.join();
                }
                TrayPoll::Failed
            }
            Err(mpsc::TryRecvError::Empty) => TrayPoll::Pending,
        }
    }
}

impl Drop for PendingTray {
    fn drop(&mut self) {
        let Some(join) = self.join.take() else {
            return;
        };
        if let Ok(Some((hwnd, thread_id))) = self.rx.recv() {
            let handle = TrayHandle {
                hwnd,
                thread_id,
                shared: Arc::clone(&self.shared),
                join: Some(join),
            };
            drop(handle);
        } else {
            let _ = join.join();
        }
    }
}

pub struct TrayHandle {
    hwnd: isize,
    thread_id: u32,
    shared: Arc<SharedState>,
    join: Option<JoinHandle<()>>,
}

impl TrayHandle {
    pub fn start(
        labels: TrayLabels,
        on_event: impl Fn(TrayEvent) + Send + Sync + 'static,
        on_ready: impl FnOnce() + Send + 'static,
    ) -> Option<PendingTray> {
        let shared = Arc::new(SharedState {
            labels: Mutex::new(labels),
            on_event: Box::new(on_event),
        });
        let (tx, rx) = mpsc::sync_channel::<Option<(isize, u32)>>(1);
        let thread_shared = Arc::clone(&shared);
        let on_ready = Box::new(on_ready);
        let join = std::thread::Builder::new()
            .name("tray".into())
            .spawn(move || thread_main(thread_shared, tx, on_ready))
            .ok()?;
        Some(PendingTray {
            rx,
            shared,
            join: Some(join),
        })
    }

    pub fn update(&self, labels: TrayLabels) {
        {
            let mut guard = self
                .shared
                .labels
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if *guard == labels {
                return;
            }
            *guard = labels;
        }
        // SAFETY: `self.hwnd`, `Drop` edilene kadar yaşayan tepsi thread'ine aittir.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut c_void)),
                WM_APP_UPDATE,
                WPARAM(0),
                LPARAM(0),
            )
        };
    }
}

impl Drop for TrayHandle {
    fn drop(&mut self) {
        // SAFETY: tepsi penceresinden simgesini temizce kaldırıp mesaj döngüsünden çıkmasını ister.
        let posted = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut c_void)),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            )
        };
        if posted.is_err() && self.thread_id != 0 {
            // SAFETY: pencere yıkımı zaten başladıysa GetMessageW'yi sonlandırmak için yedek çağrı.
            let _ = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn thread_main(
    shared: Arc<SharedState>,
    ready: mpsc::SyncSender<Option<(isize, u32)>>,
    on_ready: Box<dyn FnOnce() + Send>,
) {
    let icon = load_tray_icon();
    // SAFETY: statik ASCII/geniş karakter dizge sabiti.
    let taskbar_msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    CTX.with(|slot| {
        *slot.borrow_mut() = Some(ThreadCtx {
            shared,
            icon,
            taskbar_msg,
        });
    });

    let Some(hwnd) = create_window() else {
        let _ = ready.send(None);
        on_ready();
        CTX.with(|slot| *slot.borrow_mut() = None);
        return;
    };
    if !notify(hwnd, NIM_ADD) {
        // SAFETY: pencere bu thread üzerinde oluşturuldu ve hiç gösterilmedi.
        let _ = unsafe { DestroyWindow(hwnd) };
        let _ = ready.send(None);
        on_ready();
        CTX.with(|slot| *slot.borrow_mut() = None);
        return;
    }

    // SAFETY: geçerli tepsi thread'inin kimliğini okur.
    let thread_id = unsafe { GetCurrentThreadId() };
    let _ = ready.send(Some((hwnd.0 as isize, thread_id)));
    on_ready();

    let mut msg = MSG::default();
    // SAFETY: tepsi thread'i için standart Win32 mesaj döngüsü.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    notify(hwnd, NIM_DELETE);
    CTX.with(|slot| *slot.borrow_mut() = None);
}

fn load_tray_icon() -> HICON {
    // SAFETY: salt okuma sorgusu.
    let (cx, cy) = unsafe { (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON)) };
    let (w, h, flags) = if cx > 0 && cy > 0 {
        (cx, cy, LR_SHARED)
    } else {
        (0, 0, LR_DEFAULTSIZE | LR_SHARED)
    };
    // SAFETY: `LoadImageW`, `LR_SHARED` ile süreç içi paylaşılan kaynak ikonunu
    // ya da varsayılan sistem uygulama ikonunu yükler.
    unsafe {
        if let Ok(module) = GetModuleHandleW(None)
            && let Ok(handle) = LoadImageW(
                Some(HINSTANCE(module.0)),
                PCWSTR(std::ptr::without_provenance(1)),
                IMAGE_ICON,
                w,
                h,
                flags,
            )
        {
            return HICON(handle.0);
        }
        LoadImageW(None, IDI_APPLICATION, IMAGE_ICON, w, h, flags)
            .map_or(HICON::default(), |h: HANDLE| HICON(h.0))
    }
}

fn create_window() -> Option<HWND> {
    let class_name = w!("MouseDriveTray");
    // SAFETY: thread'e yerel gizli pencere sınıfını kaydeder ve gizli tepsi penceresini oluşturur.
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassW(&wc);
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(wc.hInstance),
            None,
        )
        .ok()
    }
}

fn notify(hwnd: HWND, action: windows::Win32::UI::Shell::NOTIFY_ICON_MESSAGE) -> bool {
    CTX.with(|slot| {
        let borrow = slot.borrow();
        let Some(ctx) = borrow.as_ref() else {
            return false;
        };
        let tip = ctx
            .shared
            .labels
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .tooltip
            .clone();
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_UID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_APP_TRAY,
            hIcon: ctx.icon,
            szTip: encode_tip(&tip),
            ..Default::default()
        };
        // SAFETY: `nid.cbSize` değeri `NOTIFYICONDATAW` ile eşleşir ve `nid` çağrı boyunca yaşar.
        unsafe { Shell_NotifyIconW(action, &nid) }.as_bool()
    })
}

fn emit(event: TrayEvent) {
    CTX.with(|slot| {
        let borrow = slot.borrow();
        if let Some(ctx) = borrow.as_ref() {
            (ctx.shared.on_event)(event);
        }
    });
}

fn show_context_menu(hwnd: HWND) {
    let labels = CTX.with(|slot| {
        slot.borrow().as_ref().map(|ctx| {
            ctx.shared
                .labels
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone()
        })
    });
    let Some(labels) = labels else {
        return;
    };
    let toggle_win_text = if labels.window_hidden {
        labels.show
    } else {
        labels.hide
    };
    let toggle_cap_text = if labels.capture_active {
        labels.pause_capture
    } else {
        labels.resume_capture
    };
    let to_wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let win_w = to_wide(&toggle_win_text);
    let cap_w = to_wide(&toggle_cap_text);
    let quit_w = to_wide(&labels.quit);

    // SAFETY: geçici bir Win32 açılır menü oluşturur, imleç konumunda gösterir ve hemen yok eder.
    let selected = unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let _ = AppendMenuW(menu, MF_STRING, ID_TOGGLE_WINDOW, PCWSTR(win_w.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, ID_TOGGLE_CAPTURE, PCWSTR(cap_w.as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, ID_QUIT, PCWSTR(quit_w.as_ptr()));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            None,
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        cmd.0 as usize
    };
    match selected {
        ID_TOGGLE_WINDOW => emit(TrayEvent::ToggleWindow),
        ID_TOGGLE_CAPTURE => emit(TrayEvent::ToggleCapture),
        ID_QUIT => emit(TrayEvent::Quit),
        _ => {}
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let taskbar_msg = CTX.with(|slot| slot.borrow().as_ref().map_or(0, |c| c.taskbar_msg));
    if taskbar_msg != 0 && msg == taskbar_msg {
        notify(hwnd, NIM_ADD);
        return LRESULT(0);
    }
    match msg {
        WM_APP_TRAY => {
            let event = (lparam.0 as u32) & 0xFFFF;
            match event {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => emit(TrayEvent::ShowWindow),
                WM_RBUTTONUP | WM_CONTEXTMENU => show_context_menu(hwnd),
                _ => {}
            }
            return LRESULT(0);
        }
        WM_APP_UPDATE => {
            notify(hwnd, NIM_MODIFY);
            return LRESULT(0);
        }
        WM_CLOSE => {
            notify(hwnd, NIM_DELETE);
            // SAFETY: yalnız kendi tepsi penceremizi yok eder ve döngüsünü sonlandırır.
            unsafe {
                let _ = DestroyWindow(hwnd);
                PostQuitMessage(0);
            }
            return LRESULT(0);
        }
        _ => {}
    }
    // SAFETY: işlenmeyen pencere iletilerini Windows'un varsayılan işleyicisine aktarır.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
